use chrono::Utc;
use tauri::State;
use uuid::Uuid;

use crate::db::types::{ConnectionConfig, HistoryEntry, OpenTab, SavedConnection, SavedQuery};
use crate::state::{redact_config_json, AppState};

// ============================================================
// Saved Connections
// ============================================================

#[tauri::command]
pub fn save_connection(
    state: State<'_, AppState>,
    config: ConnectionConfig,
) -> Result<String, String> {
    let db = state
        .app_db
        .lock()
        .map_err(|_| "DB lock poisoned".to_string())?;
    save_connection_db(&db, config)
}

fn save_connection_db(
    db: &rusqlite::Connection,
    mut config: ConnectionConfig,
) -> Result<String, String> {
    if config
        .connection_url
        .as_deref()
        .is_some_and(|url| !url.trim().is_empty())
    {
        return Err("Connection URLs are not persisted. Enter the endpoint using structured host/port/database fields before saving; URLs and credentials must be reentered when reconnecting.".into());
    }
    let id = config
        .id
        .clone()
        .unwrap_or_else(|| Uuid::new_v4().to_string());
    config.id = Some(id.clone());

    let name = config
        .name
        .clone()
        .unwrap_or_else(|| format!("{} connection", config.connection_type));

    let config_json = redact_config_json(
        &serde_json::to_string(&config).map_err(|_| "Cannot serialize connection".to_string())?,
    )?;

    let now = Utc::now().timestamp();

    db.execute(
        "INSERT INTO saved_connections (id, name, config_json, created_at, updated_at) \
         VALUES (?1, ?2, ?3, ?4, ?5) \
         ON CONFLICT(id) DO UPDATE SET \
           name = excluded.name, \
           config_json = excluded.config_json, \
           updated_at = excluded.updated_at",
        rusqlite::params![id, name, config_json, now, now],
    )
    .map_err(|e| format!("DB error: {}", e))?;

    Ok(id)
}

#[tauri::command]
pub fn list_connections(state: State<'_, AppState>) -> Result<Vec<SavedConnection>, String> {
    let db = state
        .app_db
        .lock()
        .map_err(|_| "DB lock poisoned".to_string())?;
    list_connections_db(&db)
}

fn list_connections_db(db: &rusqlite::Connection) -> Result<Vec<SavedConnection>, String> {
    let mut stmt = db
        .prepare("SELECT id, name, config_json, created_at, updated_at FROM saved_connections ORDER BY updated_at DESC")
        .map_err(|e| format!("DB error: {}", e))?;

    let connections: Vec<SavedConnection> = stmt
        .query_map([], connection_row)
        .map_err(|e| format!("DB error: {}", e))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("DB row error: {}", e))?;

    connections.into_iter().map(redact_connection).collect()
}

#[tauri::command]
pub fn get_connection(state: State<'_, AppState>, id: String) -> Result<SavedConnection, String> {
    let db = state
        .app_db
        .lock()
        .map_err(|_| "DB lock poisoned".to_string())?;
    get_connection_db(&db, &id)
}

fn get_connection_db(db: &rusqlite::Connection, id: &str) -> Result<SavedConnection, String> {
    let saved = db.query_row(
        "SELECT id, name, config_json, created_at, updated_at FROM saved_connections WHERE id = ?1",
        rusqlite::params![id],
        |row| {
            connection_row(row)
        },
    )
    .map_err(|e| format!("Cannot read saved connection: {}", e))?;
    redact_connection(saved)
}

#[tauri::command]
pub fn delete_connection(state: State<'_, AppState>, id: String) -> Result<(), String> {
    let mut db = state
        .app_db
        .lock()
        .map_err(|_| "DB lock poisoned".to_string())?;
    delete_connection_db(&mut db, &id)
}

fn delete_connection_db(db: &mut rusqlite::Connection, id: &str) -> Result<(), String> {
    let tx = db
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(|e| format!("DB error: {}", e))?;
    for table in ["query_history", "open_tabs", "saved_connections"] {
        let column = if table == "saved_connections" {
            "id"
        } else {
            "connection_id"
        };
        tx.execute(
            &format!("DELETE FROM {} WHERE {} = ?1", table, column),
            rusqlite::params![id],
        )
        .map_err(|e| format!("DB error: {}", e))?;
    }
    tx.commit().map_err(|e| format!("DB error: {}", e))?;

    Ok(())
}

// ============================================================
// Query History
// ============================================================

#[tauri::command]
pub fn add_history_entry(
    state: State<'_, AppState>,
    mut entry: HistoryEntry,
) -> Result<String, String> {
    let db = state
        .app_db
        .lock()
        .map_err(|_| "DB lock poisoned".to_string())?;

    let id = entry
        .id
        .clone()
        .unwrap_or_else(|| Uuid::new_v4().to_string());
    entry.id = Some(id.clone());

    db.execute(
        "INSERT INTO query_history (id, connection_id, sql, execution_time_ms, executed_at, had_error, error_msg) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        rusqlite::params![
            id,
            entry.connection_id,
            entry.sql,
            entry.execution_time_ms,
            entry.executed_at,
            entry.had_error as i32,
            entry.error_msg,
        ],
    )
    .map_err(|e| format!("DB error: {}", e))?;

    Ok(id)
}

#[tauri::command]
pub fn list_history(
    state: State<'_, AppState>,
    connection_id: Option<String>,
    limit: Option<i64>,
) -> Result<Vec<HistoryEntry>, String> {
    let db = state
        .app_db
        .lock()
        .map_err(|_| "DB lock poisoned".to_string())?;
    list_history_db(&db, connection_id, limit)
}

fn list_history_db(
    db: &rusqlite::Connection,
    connection_id: Option<String>,
    limit: Option<i64>,
) -> Result<Vec<HistoryEntry>, String> {
    let max_rows = limit.unwrap_or(100).clamp(1, 1000);

    let (sql, params): (String, Vec<Box<dyn rusqlite::ToSql>>) = match &connection_id {
        Some(cid) => (
            "SELECT id, connection_id, sql, execution_time_ms, executed_at, had_error, error_msg \
             FROM query_history WHERE connection_id = ?1 ORDER BY executed_at DESC LIMIT ?2"
                .to_string(),
            vec![
                Box::new(cid.clone()) as Box<dyn rusqlite::ToSql>,
                Box::new(max_rows),
            ],
        ),
        None => (
            "SELECT id, connection_id, sql, execution_time_ms, executed_at, had_error, error_msg \
             FROM query_history ORDER BY executed_at DESC LIMIT ?1"
                .to_string(),
            vec![Box::new(max_rows) as Box<dyn rusqlite::ToSql>],
        ),
    };

    let mut stmt = db.prepare(&sql).map_err(|e| format!("DB error: {}", e))?;
    let param_refs: Vec<&dyn rusqlite::ToSql> = params.iter().map(|p| p.as_ref()).collect();

    let entries: Vec<HistoryEntry> = stmt
        .query_map(param_refs.as_slice(), |row| {
            Ok(HistoryEntry {
                id: row.get(0)?,
                connection_id: row.get(1)?,
                sql: row.get(2)?,
                execution_time_ms: row.get(3)?,
                executed_at: row.get(4)?,
                had_error: row.get::<_, i32>(5)? != 0,
                error_msg: row.get(6)?,
            })
        })
        .map_err(|e| format!("DB error: {}", e))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("DB row error: {}", e))?;

    Ok(entries)
}

#[tauri::command]
pub fn clear_history(
    state: State<'_, AppState>,
    connection_id: Option<String>,
) -> Result<(), String> {
    let db = state
        .app_db
        .lock()
        .map_err(|_| "DB lock poisoned".to_string())?;

    match connection_id {
        Some(cid) => {
            db.execute(
                "DELETE FROM query_history WHERE connection_id = ?1",
                rusqlite::params![cid],
            )
            .map_err(|e| format!("DB error: {}", e))?;
        }
        None => {
            db.execute("DELETE FROM query_history", [])
                .map_err(|e| format!("DB error: {}", e))?;
        }
    }
    Ok(())
}

// ============================================================
// Open Tabs
// ============================================================

#[tauri::command]
pub fn upsert_tab(state: State<'_, AppState>, tab: OpenTab) -> Result<(), String> {
    let mut db = state
        .app_db
        .lock()
        .map_err(|_| "DB lock poisoned".to_string())?;
    upsert_tab_db(&mut db, tab)
}

fn upsert_tab_db(db: &mut rusqlite::Connection, tab: OpenTab) -> Result<(), String> {
    let tx = db
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(|e| format!("DB error: {}", e))?;
    if tab.is_active {
        tx.execute(
            "UPDATE open_tabs SET is_active=0 WHERE connection_id IS ?1 AND is_active<>0",
            rusqlite::params![tab.connection_id],
        )
        .map_err(|e| format!("DB error: {}", e))?;
    }
    let now = Utc::now().timestamp();

    tx.execute(
        "INSERT INTO open_tabs (id, connection_id, tab_type, title, content, position, is_active, created_at, updated_at) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9) \
         ON CONFLICT(id) DO UPDATE SET \
           connection_id = excluded.connection_id, \
           tab_type = excluded.tab_type, \
           title = excluded.title, \
           content = excluded.content, \
           position = excluded.position, \
           is_active = excluded.is_active, \
           updated_at = excluded.updated_at",
        rusqlite::params![
            tab.id,
            tab.connection_id,
            tab.tab_type,
            tab.title,
            tab.content,
            tab.position,
            tab.is_active as i32,
            tab.created_at,
            now,
        ],
    )
    .map_err(|e| format!("DB error: {}", e))?;

    tx.commit().map_err(|e| format!("DB error: {}", e))?;

    Ok(())
}

#[tauri::command]
pub fn list_tabs(
    state: State<'_, AppState>,
    connection_id: String,
) -> Result<Vec<OpenTab>, String> {
    let db = state
        .app_db
        .lock()
        .map_err(|_| "DB lock poisoned".to_string())?;
    list_tabs_db(&db, connection_id)
}

fn list_tabs_db(db: &rusqlite::Connection, connection_id: String) -> Result<Vec<OpenTab>, String> {
    let mut stmt = db
        .prepare(
            "SELECT id, connection_id, tab_type, title, content, position, is_active, created_at, updated_at \
             FROM open_tabs WHERE connection_id = ?1 ORDER BY position ASC",
        )
        .map_err(|e| format!("DB error: {}", e))?;

    let tabs: Vec<OpenTab> = stmt
        .query_map(rusqlite::params![connection_id], |row| {
            Ok(OpenTab {
                id: row.get(0)?,
                connection_id: row.get(1)?,
                tab_type: row.get(2)?,
                title: row.get(3)?,
                content: row.get(4)?,
                position: row.get(5)?,
                is_active: row.get::<_, i32>(6)? != 0,
                created_at: row.get(7)?,
                updated_at: row.get(8)?,
            })
        })
        .map_err(|e| format!("DB error: {}", e))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("DB row error: {}", e))?;

    Ok(tabs)
}

#[tauri::command]
pub fn delete_tab(state: State<'_, AppState>, id: String) -> Result<(), String> {
    let db = state
        .app_db
        .lock()
        .map_err(|_| "DB lock poisoned".to_string())?;

    db.execute("DELETE FROM open_tabs WHERE id = ?1", rusqlite::params![id])
        .map_err(|e| format!("DB error: {}", e))?;

    Ok(())
}

// ============================================================
// Settings
// ============================================================

#[tauri::command]
pub fn get_setting(state: State<'_, AppState>, key: String) -> Result<Option<String>, String> {
    let db = state
        .app_db
        .lock()
        .map_err(|_| "DB lock poisoned".to_string())?;

    let result = db.query_row(
        "SELECT value FROM settings WHERE key = ?1",
        rusqlite::params![key],
        |row| row.get::<_, String>(0),
    );

    match result {
        Ok(v) => Ok(Some(v)),
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
        Err(e) => Err(format!("DB error: {}", e)),
    }
}

#[tauri::command]
pub fn set_setting(state: State<'_, AppState>, key: String, value: String) -> Result<(), String> {
    let db = state
        .app_db
        .lock()
        .map_err(|_| "DB lock poisoned".to_string())?;

    db.execute(
        "INSERT INTO settings (key, value) VALUES (?1, ?2) \
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        rusqlite::params![key, value],
    )
    .map_err(|e| format!("DB error: {}", e))?;

    Ok(())
}

// ============================================================
// Saved Queries
// ============================================================

#[tauri::command]
pub fn save_query(
    state: State<'_, AppState>,
    id: Option<String>,
    connection_id: Option<String>,
    title: String,
    sql: String,
) -> Result<String, String> {
    let db = state
        .app_db
        .lock()
        .map_err(|_| "DB lock poisoned".to_string())?;

    let qid = id.unwrap_or_else(|| Uuid::new_v4().to_string());
    let now = Utc::now().timestamp();

    db.execute(
        "INSERT INTO saved_queries (id, connection_id, title, sql, created_at, updated_at) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6) \
         ON CONFLICT(id) DO UPDATE SET \
           connection_id = excluded.connection_id, \
           title = excluded.title, \
           sql = excluded.sql, \
           updated_at = excluded.updated_at",
        rusqlite::params![qid, connection_id, title, sql, now, now],
    )
    .map_err(|e| format!("DB error: {}", e))?;

    Ok(qid)
}

#[tauri::command]
pub fn list_saved_queries(
    state: State<'_, AppState>,
    connection_id: Option<String>,
) -> Result<Vec<SavedQuery>, String> {
    let db = state
        .app_db
        .lock()
        .map_err(|_| "DB lock poisoned".to_string())?;

    let mut stmt = match connection_id {
        Some(_) => db
            .prepare(
                "SELECT id, connection_id, title, sql, created_at, updated_at \
                 FROM saved_queries \
                 WHERE connection_id IS NULL OR connection_id = ?1 \
                 ORDER BY updated_at DESC",
            )
            .map_err(|e| format!("DB error: {}", e))?,
        None => db
            .prepare(
                "SELECT id, connection_id, title, sql, created_at, updated_at \
                 FROM saved_queries \
                 ORDER BY updated_at DESC",
            )
            .map_err(|e| format!("DB error: {}", e))?,
    };

    let params: Vec<&dyn rusqlite::ToSql> = match &connection_id {
        Some(cid) => vec![cid],
        None => vec![],
    };

    let rows = stmt
        .query_map(rusqlite::params_from_iter(params), |row| {
            Ok(SavedQuery {
                id: row.get(0)?,
                connection_id: row.get(1)?,
                title: row.get(2)?,
                sql: row.get(3)?,
                created_at: row.get(4)?,
                updated_at: row.get(5)?,
            })
        })
        .map_err(|e| format!("DB error: {}", e))?;

    let mut list = Vec::new();
    for r in rows {
        list.push(r.map_err(|e| format!("DB error: {}", e))?);
    }
    Ok(list)
}

#[tauri::command]
pub fn delete_saved_query(state: State<'_, AppState>, id: String) -> Result<(), String> {
    let db = state
        .app_db
        .lock()
        .map_err(|_| "DB lock poisoned".to_string())?;

    db.execute(
        "DELETE FROM saved_queries WHERE id = ?1",
        rusqlite::params![id],
    )
    .map_err(|e| format!("DB error: {}", e))?;

    Ok(())
}

fn connection_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<SavedConnection> {
    Ok(SavedConnection {
        id: row.get(0)?,
        name: row.get(1)?,
        config_json: row.get(2)?,
        created_at: row.get(3)?,
        updated_at: row.get(4)?,
    })
}

fn redact_connection(mut saved: SavedConnection) -> Result<SavedConnection, String> {
    saved.config_json = redact_config_json(&saved.config_json)?;
    Ok(saved)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::types::SshConfig;

    fn memory() -> rusqlite::Connection {
        AppState::new().unwrap().app_db.into_inner().unwrap()
    }

    fn tab(id: &str, connection: Option<&str>, active: bool) -> OpenTab {
        OpenTab {
            id: id.into(),
            connection_id: connection.map(str::to_string),
            tab_type: "query".into(),
            title: "query".into(),
            content: Some("SELECT 1".into()),
            position: 0,
            is_active: active,
            created_at: 1,
            updated_at: 1,
        }
    }

    fn history(db: &rusqlite::Connection, connection: &str, count: i64) {
        for i in 0..count {
            db.execute("INSERT INTO query_history (id, connection_id, sql, executed_at) VALUES (?1, ?2, 'SELECT 1', ?3)", rusqlite::params![format!("{connection}-{i}"), connection, i]).unwrap();
        }
    }

    #[test]
    fn save_redacts_only_persisted_copy_and_upserts_stable_id() {
        let db = memory();
        let mut config = ConnectionConfig {
            host: Some("db.example".into()),
            password: Some("DB_SECRET".into()),
            ssh: Some(SshConfig {
                host: Some("jump.example".into()),
                private_key: Some("/identity".into()),
                password: Some("SSH_SECRET".into()),
                passphrase: Some("KEY_SECRET".into()),
                bastion_password: Some("BASTION_SECRET".into()),
                bastion_passphrase: Some("BASTION_KEY_SECRET".into()),
                ..Default::default()
            }),
            ..Default::default()
        };
        let id = save_connection_db(&db, config.clone()).unwrap();
        assert_eq!(config.password.as_deref(), Some("DB_SECRET"));
        assert_eq!(
            config.ssh.as_ref().unwrap().passphrase.as_deref(),
            Some("KEY_SECRET")
        );
        let raw: String = db
            .query_row(
                "SELECT config_json FROM saved_connections WHERE id=?1",
                [&id],
                |row| row.get(0),
            )
            .unwrap();
        assert!(!raw.contains("SECRET"));
        assert!(!raw.contains("connection_url"));
        let saved = get_connection_db(&db, &id).unwrap();
        assert!(!saved.config_json.contains("SECRET"));
        let restored: ConnectionConfig = serde_json::from_str(&saved.config_json).unwrap();
        assert_eq!(restored.id.as_deref(), Some(id.as_str()));
        assert_eq!(restored.host, config.host);
        assert_eq!(
            restored.ssh.unwrap().private_key.as_deref(),
            Some("/identity")
        );
        config.id = Some(id.clone());
        config.name = Some("renamed".into());
        assert_eq!(save_connection_db(&db, config).unwrap(), id);
        let rows = list_connections_db(&db).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].name, "renamed");
        assert_eq!(rows[0].created_at, saved.created_at);
        assert!(get_connection_db(&db, "missing").is_err());
    }

    #[test]
    fn urls_are_explicitly_rejected_not_silently_replaced_with_default_host() {
        let db = memory();
        let config = ConnectionConfig {
            connection_url: Some("mongodb://user:SECRET@real-endpoint/db".into()),
            ..Default::default()
        };
        let error = save_connection_db(&db, config).unwrap_err();
        assert!(error.contains("structured"));
        assert!(!error.contains("SECRET"));
        assert!(list_connections_db(&db).unwrap().is_empty());
    }

    #[test]
    fn legacy_reads_redact_without_requiring_startup_migration() {
        let db = memory();
        db.execute("INSERT INTO saved_connections VALUES ('old', 'old', ?1, 1, 1)",
            [r#"{"host":"remote","password":"DB_SECRET","connection_url":"mongodb://SECRET@remote","ssh":{"password":"SSH_SECRET","passphrase":"KEY_SECRET","bastion_password":"BASTION_SECRET","bastion_passphrase":"BASTION_KEY_SECRET"}}"#]).unwrap();
        assert!(!get_connection_db(&db, "old")
            .unwrap()
            .config_json
            .contains("SECRET"));
        assert!(!list_connections_db(&db).unwrap()[0]
            .config_json
            .contains("SECRET"));
        db.execute(
            "UPDATE saved_connections SET config_json='SECRET invalid'",
            [],
        )
        .unwrap();
        assert!(!get_connection_db(&db, "old")
            .err()
            .unwrap()
            .contains("SECRET"));
        assert!(list_connections_db(&db).is_err());
    }

    #[test]
    fn tab_upsert_moves_connection_changes_type_and_keeps_one_active() {
        let mut db = memory();
        upsert_tab_db(&mut db, tab("a", Some("c1"), true)).unwrap();
        upsert_tab_db(&mut db, tab("b", Some("c1"), true)).unwrap();
        upsert_tab_db(&mut db, tab("c", Some("c2"), true)).unwrap();
        assert_eq!(
            list_tabs_db(&db, "c1".into())
                .unwrap()
                .iter()
                .filter(|t| t.is_active)
                .count(),
            1
        );
        let mut moved = tab("b", Some("c2"), true);
        moved.tab_type = "table".into();
        moved.created_at = 999;
        upsert_tab_db(&mut db, moved).unwrap();
        let tabs = list_tabs_db(&db, "c2".into()).unwrap();
        let moved = tabs.iter().find(|t| t.id == "b").unwrap();
        assert_eq!(moved.tab_type, "table");
        assert_eq!(moved.created_at, 1);
        assert_eq!(tabs.iter().filter(|t| t.is_active).count(), 1);
        upsert_tab_db(&mut db, tab("n1", None, true)).unwrap();
        upsert_tab_db(&mut db, tab("n2", None, true)).unwrap();
        assert_eq!(
            db.query_row(
                "SELECT count(*) FROM open_tabs WHERE connection_id IS NULL AND is_active<>0",
                [],
                |r| r.get::<_, i64>(0)
            )
            .unwrap(),
            1
        );
    }

    #[test]
    fn failed_tab_upsert_rolls_back_active_tab_change() {
        let mut db = memory();
        upsert_tab_db(&mut db, tab("a", Some("c"), true)).unwrap();
        db.execute_batch("CREATE TRIGGER fail_tab BEFORE INSERT ON open_tabs WHEN NEW.id='bad' BEGIN SELECT RAISE(ABORT, 'blocked'); END;").unwrap();
        assert!(upsert_tab_db(&mut db, tab("bad", Some("c"), true)).is_err());
        let tabs = list_tabs_db(&db, "c".into()).unwrap();
        assert_eq!(tabs.len(), 1);
        assert!(tabs[0].is_active);
    }

    #[test]
    fn delete_cascades_atomically_and_preserves_other_connections() {
        let mut db = memory();
        for id in ["c", "other"] {
            save_connection_db(
                &db,
                ConnectionConfig {
                    id: Some(id.into()),
                    ..Default::default()
                },
            )
            .unwrap();
            upsert_tab_db(&mut db, tab(id, Some(id), true)).unwrap();
            history(&db, id, 1);
        }
        db.execute_batch("CREATE TRIGGER fail_delete BEFORE DELETE ON saved_connections BEGIN SELECT RAISE(ABORT, 'blocked'); END;").unwrap();
        assert!(delete_connection_db(&mut db, "c").is_err());
        assert_eq!(
            list_history_db(&db, Some("c".into()), None).unwrap().len(),
            1
        );
        assert_eq!(list_tabs_db(&db, "c".into()).unwrap().len(), 1);
        db.execute_batch("DROP TRIGGER fail_delete;").unwrap();
        delete_connection_db(&mut db, "c").unwrap();
        assert!(get_connection_db(&db, "c").is_err());
        assert!(list_history_db(&db, Some("c".into()), None)
            .unwrap()
            .is_empty());
        assert!(list_tabs_db(&db, "c".into()).unwrap().is_empty());
        assert_eq!(list_connections_db(&db).unwrap().len(), 1);
        assert_eq!(list_history_db(&db, None, None).unwrap().len(), 1);
        assert_eq!(list_tabs_db(&db, "other".into()).unwrap().len(), 1);
    }

    #[test]
    fn history_limits_are_bounded_and_sorted() {
        let db = memory();
        history(&db, "c", 1005);
        assert_eq!(list_history_db(&db, None, None).unwrap().len(), 100);
        for limit in [-1, 0, i64::MIN] {
            let rows = list_history_db(&db, Some("c".into()), Some(limit)).unwrap();
            assert_eq!(rows.len(), 1);
            assert_eq!(rows[0].executed_at, 1004);
        }
        assert_eq!(
            list_history_db(&db, None, Some(i64::MAX)).unwrap().len(),
            1000
        );
    }

    #[test]
    fn row_conversion_errors_are_not_silently_dropped() {
        let mut db = memory();
        save_connection_db(&db, ConnectionConfig::default()).unwrap();
        db.execute("UPDATE saved_connections SET created_at='invalid'", [])
            .unwrap();
        assert!(list_connections_db(&db).is_err());
        history(&db, "c", 1);
        db.execute("UPDATE query_history SET executed_at='invalid'", [])
            .unwrap();
        assert!(list_history_db(&db, None, None).is_err());
        upsert_tab_db(&mut db, tab("a", Some("c"), true)).unwrap();
        db.execute("UPDATE open_tabs SET position='invalid'", [])
            .unwrap();
        assert!(list_tabs_db(&db, "c".into()).is_err());
    }
}
