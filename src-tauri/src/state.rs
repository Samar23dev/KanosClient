use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use tokio::sync::Mutex as TokioMutex;
use tokio_util::sync::CancellationToken;

use crate::db::types::ConnectionConfig;
use crate::db::DatabaseDriver;
use crate::error::{KanosError, KanosResult};
use crate::ssh::tunnel::TunnelHandle;

/// Per-connection session state. Wrapped in Arc<TokioMutex> so it can be
/// held across async await points in Tauri commands without violating Send.
pub struct SessionState {
    pub driver: Box<dyn DatabaseDriver + Send + Sync>,
    pub tunnel: Option<TunnelHandle>,
    pub config: ConnectionConfig,
}

/// Shareable session handle (cloneable reference to a locked session)
pub type SessionHandle = Arc<TokioMutex<SessionState>>;

/// Global application state managed by Tauri.
pub struct AppState {
    /// session_id → Arc<TokioMutex<SessionState>>
    pub sessions: Mutex<HashMap<String, SessionHandle>>,
    /// query_id → CancellationToken for active running queries
    pub cancellations: Mutex<HashMap<String, CancellationToken>>,
    /// Local SQLite app database
    pub app_db: Mutex<rusqlite::Connection>,
}

impl AppState {
    /// Ephemeral state for tests/embedding; never reads the user's home directory.
    /// The desktop application must use `new_at` from Tauri's setup callback.
    #[allow(dead_code)]
    pub fn new() -> KanosResult<Self> {
        Self::from_db(rusqlite::Connection::open_in_memory()?)
    }

    /// Open app.db inside the platform app-data directory supplied by Tauri.
    /// Startup errors are fatal to initialization, not a fallback to ephemeral storage.
    pub fn new_at(app_data_dir: &std::path::Path) -> KanosResult<Self> {
        let db = open_app_db(app_data_dir)?;
        let state = Self::from_db(db)?;
        secure_db_files(app_data_dir)?;
        Ok(state)
    }

    fn from_db(mut db: rusqlite::Connection) -> KanosResult<Self> {
        run_migrations(&mut db)?;
        Ok(Self {
            sessions: Mutex::new(HashMap::new()),
            cancellations: Mutex::new(HashMap::new()),
            app_db: Mutex::new(db),
        })
    }

    /// Register a cancellation token for a running query
    pub fn register_cancellation(&self, query_id: &str) -> CancellationToken {
        let token = CancellationToken::new();
        if let Ok(mut map) = self.cancellations.lock() {
            map.insert(query_id.to_string(), token.clone());
        }
        token
    }

    /// Remove a cancellation token when a query finishes
    pub fn remove_cancellation(&self, query_id: &str) {
        if let Ok(mut map) = self.cancellations.lock() {
            map.remove(query_id);
        }
    }

    /// Request cancellation of a query by its ID
    pub fn cancel_query(&self, query_id: &str) -> bool {
        if let Ok(map) = self.cancellations.lock() {
            if let Some(token) = map.get(query_id) {
                token.cancel();
                return true;
            }
        }
        false
    }

    /// Add a session. Returns the new SessionHandle.
    #[allow(dead_code)]
    pub fn add_session(
        &self,
        session_id: String,
        driver: Box<dyn DatabaseDriver + Send + Sync>,
        tunnel: Option<TunnelHandle>,
        config: ConnectionConfig,
    ) -> KanosResult<()> {
        let mut sessions = self
            .sessions
            .lock()
            .map_err(|_| KanosError::Internal("Session lock poisoned".to_string()))?;
        let handle = Arc::new(TokioMutex::new(SessionState {
            driver,
            tunnel,
            config,
        }));
        sessions.insert(session_id, handle);
        Ok(())
    }

    /// Get a cloned Arc handle for a session (cheap, doesn't lock the session itself).
    pub fn get_session(&self, session_id: &str) -> KanosResult<SessionHandle> {
        let sessions = self
            .sessions
            .lock()
            .map_err(|_| KanosError::Internal("Session lock poisoned".to_string()))?;
        sessions
            .get(session_id)
            .cloned()
            .ok_or_else(|| KanosError::NotFound(format!("Session '{}' not found", session_id)))
    }

    /// Remove a session and return its tunnel handle for cleanup.
    pub fn remove_session(&self, session_id: &str) -> KanosResult<Option<SessionHandle>> {
        let mut sessions = self
            .sessions
            .lock()
            .map_err(|_| KanosError::Internal("Session lock poisoned".to_string()))?;
        Ok(sessions.remove(session_id))
    }
}

fn open_app_db(dir: &std::path::Path) -> KanosResult<rusqlite::Connection> {
    let mut builder = std::fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(dir)?;
    private_path(dir, true)?;
    secure_db_files(dir)?;

    let path = dir.join("app.db");
    let mut options = std::fs::OpenOptions::new();
    options.read(true).write(true).create(true).truncate(false);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    // Create with private permissions before SQLite can write anything.
    options.open(&path)?;
    private_path(&path, false)?;
    let db = rusqlite::Connection::open(path)?;
    db.busy_timeout(std::time::Duration::from_secs(5))?;
    Ok(db)
}

fn private_path(path: &std::path::Path, directory: bool) -> KanosResult<()> {
    let metadata = std::fs::symlink_metadata(path)?;
    if metadata.file_type().is_symlink()
        || (directory && !metadata.is_dir())
        || (!directory && !metadata.is_file())
    {
        return Err(KanosError::IoError(
            "App storage must be a regular file/directory, not a symlink".into(),
        ));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(
            path,
            std::fs::Permissions::from_mode(if directory { 0o700 } else { 0o600 }),
        )?;
    }
    Ok(())
}

fn secure_db_files(dir: &std::path::Path) -> KanosResult<()> {
    for name in ["app.db", "app.db-wal", "app.db-shm", "app.db-journal"] {
        let path = dir.join(name);
        match std::fs::symlink_metadata(&path) {
            Ok(_) => private_path(&path, false)?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
    }
    Ok(())
}

/// One policy for migration, writes and defensive reads. Work on JSON rather
/// than typed config so older/unknown endpoint metadata survives the migration.
/// URLs are intentionally not stored: users must reenter them or use structured
/// fields. Never echo invalid JSON (which may contain credentials) in errors.
pub(crate) fn redact_config_json(json: &str) -> Result<String, String> {
    fn scrub(value: &mut serde_json::Value) {
        match value {
            serde_json::Value::Object(fields) => {
                for key in [
                    "password",
                    "passphrase",
                    "bastion_password",
                    "bastion_passphrase",
                    "connection_url",
                ] {
                    fields.remove(key);
                }
                for child in fields.values_mut() {
                    scrub(child);
                }
            }
            serde_json::Value::Array(values) => values.iter_mut().for_each(scrub),
            _ => {}
        }
    }
    let mut value: serde_json::Value = serde_json::from_str(json)
        .map_err(|_| "Invalid saved connection JSON; cannot safely redact".to_string())?;
    if !value.is_object() {
        return Err("Saved connection JSON must be an object".into());
    }
    scrub(&mut value);
    serde_json::to_string(&value).map_err(|_| "Cannot serialize redacted connection".into())
}

const SCHEMA_VERSION: i64 = 2;

fn run_migrations(db: &mut rusqlite::Connection) -> KanosResult<()> {
    // secure_delete overwrites deleted SQLite cells, not old WAL frames, copies,
    // filesystem snapshots or backups. Those require separate operator cleanup.
    db.execute_batch("PRAGMA foreign_keys=ON; PRAGMA secure_delete=ON;")?;
    let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let version: i64 = tx.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    if version > SCHEMA_VERSION {
        return Err(KanosError::Internal(
            "App DB schema is newer than this application".into(),
        ));
    }
    if version < 1 {
        tx.execute_batch(
            r#"
        CREATE TABLE IF NOT EXISTS saved_connections (
            id          TEXT PRIMARY KEY,
            name        TEXT NOT NULL,
            config_json TEXT NOT NULL,
            created_at  INTEGER NOT NULL,
            updated_at  INTEGER NOT NULL
        );

        CREATE TABLE IF NOT EXISTS query_history (
            id               TEXT PRIMARY KEY,
            connection_id    TEXT,
            sql              TEXT NOT NULL,
            execution_time_ms INTEGER,
            executed_at      INTEGER NOT NULL,
            had_error        INTEGER NOT NULL DEFAULT 0,
            error_msg        TEXT
        );

        CREATE TABLE IF NOT EXISTS open_tabs (
            id            TEXT PRIMARY KEY,
            connection_id TEXT,
            tab_type      TEXT NOT NULL DEFAULT 'query',
            title         TEXT NOT NULL,
            content       TEXT,
            position      INTEGER NOT NULL DEFAULT 0,
            is_active     INTEGER NOT NULL DEFAULT 0,
            created_at    INTEGER NOT NULL,
            updated_at    INTEGER NOT NULL
        );

        CREATE TABLE IF NOT EXISTS settings (
            key   TEXT PRIMARY KEY,
            value TEXT NOT NULL
        );

        CREATE TABLE IF NOT EXISTS saved_queries (
            id            TEXT PRIMARY KEY,
            connection_id TEXT,
            title         TEXT NOT NULL,
            sql           TEXT NOT NULL,
            created_at    INTEGER NOT NULL,
            updated_at    INTEGER NOT NULL
        );

        CREATE INDEX IF NOT EXISTS idx_saved_queries_conn
            ON saved_queries(connection_id, updated_at DESC);

        CREATE INDEX IF NOT EXISTS idx_history_connection
            ON query_history(connection_id, executed_at DESC);

        CREATE INDEX IF NOT EXISTS idx_tabs_connection
            ON open_tabs(connection_id, position);
        PRAGMA user_version=1;
        "#,
        )?;
    }
    // Also scrub on subsequent startups: never trust rows imported by older builds.
    let rows = {
        let mut stmt = tx.prepare("SELECT id, config_json FROM saved_connections")?;
        let rows = stmt.query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?;
        rows.collect::<Result<Vec<_>, _>>()?
    };
    for (id, json) in rows {
        let safe = redact_config_json(&json).map_err(KanosError::ParseError)?;
        if safe != json {
            tx.execute(
                "UPDATE saved_connections SET config_json=?1 WHERE id=?2",
                rusqlite::params![safe, id],
            )?;
        }
    }
    if version < 2 {
        // Keep the most recently updated active tab in each connection, including
        // the unassigned (NULL) group, before installing the uniqueness guards.
        tx.execute_batch(
            r#"
            UPDATE open_tabs SET is_active=0 WHERE is_active<>0 AND id NOT IN (
                SELECT winner.id FROM open_tabs AS winner WHERE winner.is_active<>0
                AND NOT EXISTS (
                    SELECT 1 FROM open_tabs AS newer
                    WHERE newer.connection_id IS winner.connection_id AND newer.is_active<>0
                    AND (newer.updated_at>winner.updated_at OR
                         (newer.updated_at=winner.updated_at AND newer.id>winner.id))
                )
            );
            CREATE UNIQUE INDEX IF NOT EXISTS idx_tabs_one_active
                ON open_tabs(connection_id) WHERE is_active<>0 AND connection_id IS NOT NULL;
            CREATE UNIQUE INDEX IF NOT EXISTS idx_tabs_one_active_unassigned
                ON open_tabs((1)) WHERE is_active<>0 AND connection_id IS NULL;
            PRAGMA user_version=2;
        "#,
        )?;
    }
    tx.commit()?;
    db.execute_batch("PRAGMA journal_mode=WAL;")?;
    // Best effort is not enough: a busy checkpoint must fail initialization rather
    // than claim old WAL frames were truncated. Backups still need manual cleanup.
    let busy: i64 = db.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |row| row.get(0))?;
    if busy != 0 {
        return Err(KanosError::Internal(
            "App DB checkpoint busy; close other instances and retry".into(),
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn memory() -> rusqlite::Connection {
        rusqlite::Connection::open_in_memory().unwrap()
    }

    fn insert_config(db: &rusqlite::Connection, id: &str, json: &str) {
        db.execute(
            "INSERT INTO saved_connections VALUES (?1, 'legacy', ?2, 1, 2)",
            rusqlite::params![id, json],
        )
        .unwrap();
    }

    #[test]
    fn migrations_are_versioned_idempotent_and_private_to_memory() {
        let mut db = memory();
        run_migrations(&mut db).unwrap();
        run_migrations(&mut db).unwrap();
        assert_eq!(
            db.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            SCHEMA_VERSION
        );
        assert_eq!(
            db.query_row("PRAGMA secure_delete", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            1
        );
        for table in [
            "saved_connections",
            "query_history",
            "open_tabs",
            "settings",
        ] {
            db.prepare(&format!("SELECT * FROM {table}")).unwrap();
        }
        let state = AppState::new().unwrap();
        assert_eq!(state.app_db.lock().unwrap().path(), Some(""));
    }

    #[test]
    fn unversioned_legacy_rows_are_scrubbed_without_losing_structured_metadata() {
        let mut db = memory();
        run_migrations(&mut db).unwrap();
        db.execute_batch("PRAGMA user_version=0;").unwrap();
        insert_config(
            &db,
            "old",
            r#"{"password":"DB_SECRET","connection_url":"mongodb://user:URL_SECRET@remote/db","host":"remote","port":27017,"database":"db","username":"user","future_metadata":{"value":42},"ssh":{"host":"jump","private_key":"/key","password":"SSH_SECRET","passphrase":"KEY_SECRET","bastion_password":"BASTION_SECRET","bastion_passphrase":"BASTION_KEY_SECRET"}}"#,
        );
        run_migrations(&mut db).unwrap();
        let json: String = db
            .query_row("SELECT config_json FROM saved_connections", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert!(!json.contains("SECRET"));
        let value: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(value["host"], "remote");
        assert_eq!(value["port"], 27017);
        assert_eq!(value["database"], "db");
        assert_eq!(value["username"], "user");
        assert_eq!(value["ssh"]["private_key"], "/key");
        assert_eq!(value["future_metadata"]["value"], 42);
        assert!(value.get("connection_url").is_none());
        // Imported legacy rows are scrubbed even when the version is current.
        insert_config(&db, "imported", r#"{"password":"IMPORTED_SECRET"}"#);
        run_migrations(&mut db).unwrap();
        assert_eq!(
            db.query_row(
                "SELECT config_json FROM saved_connections WHERE id='imported'",
                [],
                |r| r.get::<_, String>(0)
            )
            .unwrap(),
            "{}"
        );
    }

    #[test]
    fn invalid_json_rolls_back_migration_and_does_not_echo_credentials() {
        let mut db = memory();
        run_migrations(&mut db).unwrap();
        db.execute_batch("PRAGMA user_version=1;").unwrap();
        let original = r#"{"password":"SECRET"}"#;
        insert_config(&db, "a", original);
        insert_config(&db, "z", "SECRET invalid JSON");
        let error = run_migrations(&mut db).unwrap_err().to_string();
        assert!(!error.contains("SECRET"));
        assert_eq!(
            db.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            1
        );
        assert_eq!(
            db.query_row(
                "SELECT config_json FROM saved_connections WHERE id='a'",
                [],
                |r| r.get::<_, String>(0)
            )
            .unwrap(),
            original
        );
    }

    #[test]
    fn newer_schema_is_rejected_without_mutation() {
        let mut db = memory();
        db.execute_batch("PRAGMA user_version=999;").unwrap();
        assert!(run_migrations(&mut db).is_err());
        assert_eq!(
            db.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            999
        );
    }

    #[test]
    fn legacy_duplicate_active_tabs_are_normalized_including_null_groups() {
        let mut db = memory();
        run_migrations(&mut db).unwrap();
        db.execute_batch("DROP INDEX idx_tabs_one_active; DROP INDEX idx_tabs_one_active_unassigned; PRAGMA user_version=1;").unwrap();
        for (id, connection, time) in [
            ("a", Some("c"), 1),
            ("b", Some("c"), 2),
            ("x", None, 1),
            ("y", None, 2),
        ] {
            db.execute("INSERT INTO open_tabs (id, connection_id, title, is_active, created_at, updated_at) VALUES (?1, ?2, 'tab', 1, 1, ?3)", rusqlite::params![id, connection, time]).unwrap();
        }
        run_migrations(&mut db).unwrap();
        let winners: String = db.query_row("SELECT group_concat(id) FROM (SELECT id FROM open_tabs WHERE is_active=1 ORDER BY id)", [], |r| r.get(0)).unwrap();
        assert_eq!(winners, "b,y");
        assert!(db
            .execute("UPDATE open_tabs SET is_active=1 WHERE id='a'", [])
            .is_err());
        assert!(db
            .execute("UPDATE open_tabs SET is_active=1 WHERE id='x'", [])
            .is_err());
    }

    #[cfg(unix)]
    #[test]
    fn platform_directory_and_database_have_private_permissions() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("kanos-state-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&dir).unwrap();
        let path = dir.join("app.db");
        std::fs::File::create(&path).unwrap();
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
        let state = AppState::new_at(&dir).unwrap();
        assert_eq!(
            std::fs::metadata(&dir).unwrap().permissions().mode() & 0o777,
            0o700
        );
        assert_eq!(
            std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        // Exercise WAL creation after initialization, not just the main DB file.
        state
            .app_db
            .lock()
            .unwrap()
            .execute("INSERT INTO settings VALUES ('test', 'value')", [])
            .unwrap();
        for name in ["app.db-wal", "app.db-shm"] {
            assert_eq!(
                std::fs::metadata(dir.join(name))
                    .unwrap()
                    .permissions()
                    .mode()
                    & 0o777,
                0o600
            );
        }
        drop(state);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn storage_creation_errors_are_propagated() {
        let dir = std::env::temp_dir().join(format!("kanos-state-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&dir).unwrap();
        let file = dir.join("not-a-directory");
        std::fs::File::create(&file).unwrap();
        assert!(AppState::new_at(&file).is_err());
        assert!(AppState::new_at(&file.join("child")).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn storage_rejects_symlink_directory_database_and_sidecars() {
        use std::os::unix::fs::symlink;
        let dir = std::env::temp_dir().join(format!("kanos-state-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&dir).unwrap();
        let target = dir.join("target");
        std::fs::File::create(&target).unwrap();
        for name in ["app.db", "app.db-wal", "app.db-shm", "app.db-journal"] {
            let link = dir.join(name);
            symlink(&target, &link).unwrap();
            assert!(AppState::new_at(&dir).is_err());
            std::fs::remove_file(link).unwrap();
        }
        let link = dir.with_extension("symlink");
        symlink(&dir, &link).unwrap();
        assert!(AppState::new_at(&link).is_err());
        std::fs::remove_file(link).unwrap();
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn redaction_rejects_nonobject_json_without_returning_its_contents() {
        for json in ["null", "[]", "\"SECRET\"", "SECRET"] {
            let error = redact_config_json(json).unwrap_err();
            assert!(!error.contains("SECRET"));
        }
    }
}
