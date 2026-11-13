use async_trait::async_trait;
use rusqlite::{params_from_iter, types::Value, Connection, OpenFlags};
use std::time::{Duration, Instant};

use super::types::*;
use super::DatabaseDriver;
use crate::error::{KanosError, KanosResult};

pub struct SqliteDriver {
    config: ConnectionConfig,
    conn: Option<std::sync::Arc<tokio::sync::Mutex<Connection>>>,
}

impl SqliteDriver {
    pub fn new(config: ConnectionConfig) -> Self {
        Self { config, conn: None }
    }

    fn path(&self) -> String {
        self.config
            .host
            .clone()
            .or_else(|| self.config.database.clone())
            .unwrap_or_else(|| ":memory:".to_string())
    }

    async fn with_conn<T, F>(&self, work: F) -> KanosResult<T>
    where
        T: Send + 'static,
        F: FnOnce(&mut Connection) -> KanosResult<T> + Send + 'static,
    {
        let conn = self
            .conn
            .clone()
            .ok_or_else(|| KanosError::ConnectionFailed("Not connected".to_string()))?;
        tokio::task::spawn_blocking(move || work(&mut conn.blocking_lock()))
            .await
            .map_err(|e| KanosError::Internal(e.to_string()))?
    }

    fn open(path: &str, read_only: bool, create: bool) -> KanosResult<Connection> {
        // Do not enable URI parsing: a path must not override the requested access mode.
        let mut flags = OpenFlags::SQLITE_OPEN_NO_MUTEX;
        flags |= if read_only {
            OpenFlags::SQLITE_OPEN_READ_ONLY
        } else {
            OpenFlags::SQLITE_OPEN_READ_WRITE
        };
        if create && !read_only {
            flags |= OpenFlags::SQLITE_OPEN_CREATE;
        }
        let c = Connection::open_with_flags(path, flags)
            .map_err(|e| KanosError::ConnectionFailed(e.to_string()))?;
        c.busy_timeout(Duration::from_secs(5))
            .map_err(|e| KanosError::ConnectionFailed(e.to_string()))?;
        Ok(c)
    }

    async fn list_entities(
        &self,
        schema: String,
        entity_type: EntityType,
    ) -> KanosResult<Vec<TableOrView>> {
        let schema_ref = quote_identifier(&schema)?;
        self.with_conn(move |c| {
            let mut stmt = c
                .prepare(&format!(
                    "SELECT name FROM {schema_ref}.sqlite_master \
                     WHERE type = ?1 AND substr(name, 1, 7) != 'sqlite_' ORDER BY name"
                ))
                .map_err(query_error)?;
            let kind = if entity_type == EntityType::Table {
                "table"
            } else {
                "view"
            };
            let rows = stmt
                .query_map([kind], |r| {
                    Ok(TableOrView {
                        schema: Some(schema.clone()),
                        name: r.get(0)?,
                        entity_type: entity_type.clone(),
                        row_count: None,
                        engine: None,
                    })
                })
                .map_err(query_error)?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
                .map_err(query_error)
        })
        .await
    }

    fn rusqlite_val_to_json(v: Value) -> serde_json::Value {
        match v {
            Value::Null => serde_json::Value::Null,
            // JSON numbers cross a JavaScript IPC boundary. Keep unsafe integers
            // as decimal strings without changing the type of TEXT or REAL cells.
            Value::Integer(i) if !(-9_007_199_254_740_991..=9_007_199_254_740_991).contains(&i) => {
                serde_json::json!({ "$kanos_type": "integer", "value": i.to_string() })
            }
            Value::Integer(i) => serde_json::json!(i),
            Value::Real(f) => serde_json::Number::from_f64(f)
                .map(serde_json::Value::Number)
                .unwrap_or(serde_json::Value::Null),
            Value::Text(s) => serde_json::Value::String(s),
            Value::Blob(b) => {
                let hex: String = b.iter().map(|byte| format!("{:02x}", byte)).collect();
                serde_json::json!({ "$kanos_type": "blob", "hex": hex })
            }
        }
    }
}

fn query_error(e: rusqlite::Error) -> KanosError {
    KanosError::QueryFailed(e.to_string())
}

fn invalid(message: &str) -> KanosError {
    KanosError::QueryFailed(message.to_string())
}

fn quote_identifier(name: &str) -> KanosResult<String> {
    if name.is_empty() || name.contains('\0') {
        return Err(invalid(
            "SQLite identifiers must be nonempty and contain no NUL bytes",
        ));
    }
    Ok(format!("\"{}\"", name.replace('"', "\"\"")))
}

fn table_reference(table: &str, schema: Option<&str>) -> KanosResult<String> {
    Ok(format!(
        "{}.{}",
        quote_identifier(schema.unwrap_or("main"))?,
        quote_identifier(table)?
    ))
}

fn bind_value(value: &serde_json::Value) -> KanosResult<Value> {
    Ok(match value {
        serde_json::Value::Null => Value::Null,
        serde_json::Value::Bool(b) => Value::Integer(i64::from(*b)),
        serde_json::Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                Value::Integer(i)
            } else if n.is_u64() {
                return Err(invalid("Integer is outside SQLite's signed 64-bit range"));
            } else {
                Value::Real(n.as_f64().ok_or_else(|| invalid("Invalid SQLite number"))?)
            }
        }
        serde_json::Value::String(s) => Value::Text(s.clone()),
        serde_json::Value::Object(object) if object.contains_key("$kanos_type") => {
            return Err(invalid(
                "Tagged SQLite cells cannot be bound as values or selectors; use SQL for exact typed values",
            ));
        }
        other => Value::Text(other.to_string()),
    })
}

// Step every statement to completion, including writes with RETURNING. Do not discard
// conversion/step errors, and obtain metadata even when the result contains no rows.
fn run_statement(
    c: &Connection,
    stmt: &mut rusqlite::Statement<'_>,
    values: &[Value],
) -> KanosResult<QueryResult> {
    let start = Instant::now();
    let readonly = stmt.readonly();
    let before = c.total_changes();
    let mut rows = Vec::new();
    {
        let mut cursor = stmt.query(params_from_iter(values)).map_err(query_error)?;
        while let Some(row) = cursor.next().map_err(query_error)? {
            let mut values = Vec::with_capacity(row.as_ref().column_count());
            for i in 0..row.as_ref().column_count() {
                values.push(SqliteDriver::rusqlite_val_to_json(
                    row.get::<_, Value>(i).map_err(query_error)?,
                ));
            }
            rows.push(values);
        }
    }
    let fields = stmt
        .column_names()
        .into_iter()
        .map(|name| QueryField {
            name: name.to_string(),
            data_type: None,
        })
        .collect();
    // sqlite3_changes retains the preceding DML count after DDL. A total_changes
    // delta prevents reporting that stale count for CREATE/transaction statements.
    let affected_rows = if readonly {
        None
    } else {
        Some(if c.total_changes() != before {
            c.changes()
        } else {
            0
        })
    };
    Ok(QueryResult {
        fields,
        row_count: rows.len(),
        rows,
        affected_rows,
        execution_time_ms: start.elapsed().as_millis() as u64,
    })
}

fn filter_clause(filters: &[TableFilter], values: &mut Vec<Value>) -> KanosResult<String> {
    let mut parts = Vec::new();
    for (i, filter) in filters.iter().enumerate() {
        let col = quote_identifier(&filter.field)?;
        let predicate = match filter.operator {
            FilterOperator::IsNull => format!("{col} IS NULL"),
            FilterOperator::IsNotNull => format!("{col} IS NOT NULL"),
            _ => {
                let value = filter
                    .value
                    .as_ref()
                    .ok_or_else(|| invalid("Filter value is required"))?;
                match filter.operator {
                    FilterOperator::Equals | FilterOperator::NotEquals if value.is_null() => {
                        format!(
                            "{col} IS {}NULL",
                            if filter.operator == FilterOperator::NotEquals {
                                "NOT "
                            } else {
                                ""
                            }
                        )
                    }
                    FilterOperator::In | FilterOperator::NotIn => {
                        let items = value
                            .as_array()
                            .ok_or_else(|| invalid("IN/NOT IN requires an array"))?;
                        if items.is_empty() {
                            if filter.operator == FilterOperator::In {
                                "0"
                            } else {
                                "1"
                            }
                            .to_string()
                        } else {
                            let placeholders = vec!["?"; items.len()].join(", ");
                            for item in items {
                                values.push(bind_value(item)?);
                            }
                            // Bound NULL members intentionally retain SQLite's three-valued
                            // IN/NOT IN semantics, rather than silently removing NULLs.
                            format!("{col} {} ({placeholders})", filter.operator.to_sql())
                        }
                    }
                    _ => {
                        values.push(bind_value(value)?);
                        format!("{col} {} ?", filter.operator.to_sql())
                    }
                }
            }
        };
        parts.push(format!("({predicate})"));
        if i + 1 < filters.len() {
            parts.push(match filter.connector {
                Some(FilterConnector::Or) => "OR".to_string(),
                _ => "AND".to_string(),
            });
        }
    }
    Ok(if parts.is_empty() {
        String::new()
    } else {
        format!("WHERE {}", parts.join(" "))
    })
}

fn selector_clause(selectors: &[PkSelector], values: &mut Vec<Value>) -> KanosResult<String> {
    if selectors.is_empty() {
        return Err(invalid(
            "UPDATE/DELETE requires a nonempty primary-key selector",
        ));
    }
    let mut parts = Vec::new();
    for selector in selectors {
        let column = quote_identifier(&selector.column)?;
        values.push(bind_value(&selector.value)?);
        // IS is null-safe equality in SQLite, including nullable composite keys.
        parts.push(format!("{column} IS ?"));
    }
    Ok(parts.join(" AND "))
}

#[async_trait]
impl DatabaseDriver for SqliteDriver {
    async fn connect(&mut self) -> KanosResult<()> {
        let path = self.path();
        let read_only = self.config.read_only_mode;
        let conn = tokio::task::spawn_blocking(move || {
            let c = Self::open(&path, read_only, true)?;
            c.execute_batch("PRAGMA foreign_keys=ON;")
                .map_err(|e| KanosError::ConnectionFailed(e.to_string()))?;
            if !read_only {
                c.execute_batch("PRAGMA journal_mode=WAL;")
                    .map_err(|e| KanosError::ConnectionFailed(e.to_string()))?;
            }
            Ok::<_, KanosError>(c)
        })
        .await
        .map_err(|e| KanosError::Internal(e.to_string()))??;
        self.conn = Some(std::sync::Arc::new(tokio::sync::Mutex::new(conn)));
        Ok(())
    }

    async fn disconnect(&mut self) -> KanosResult<()> {
        self.conn = None;
        Ok(())
    }

    async fn test_connection(&self) -> KanosResult<ServerInfo> {
        let path = self.path();
        let read_only = self.config.read_only_mode;
        let version = tokio::task::spawn_blocking(move || {
            // A connection test must not create a missing on-disk database.
            let c = Self::open(&path, read_only, false)?;
            c.query_row("SELECT sqlite_version()", [], |r| r.get::<_, String>(0))
                .map_err(|e| KanosError::ConnectionFailed(e.to_string()))
        })
        .await
        .map_err(|e| KanosError::Internal(e.to_string()))??;
        Ok(ServerInfo {
            version_string: format!("SQLite {version}"),
            default_schema: Some("main".to_string()),
            connection_type: ConnectionType::Sqlite,
        })
    }

    async fn list_databases(&self) -> KanosResult<Vec<String>> {
        self.with_conn(|c| {
            let mut stmt = c.prepare("PRAGMA database_list").map_err(query_error)?;
            let rows = stmt.query_map([], |r| r.get(1)).map_err(query_error)?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
                .map_err(query_error)
        })
        .await
    }

    async fn list_tables(
        &self,
        database: Option<&str>,
        schema: Option<&str>,
    ) -> KanosResult<Vec<TableOrView>> {
        self.list_entities(
            schema.or(database).unwrap_or("main").to_string(),
            EntityType::Table,
        )
        .await
    }

    async fn list_views(&self, schema: Option<&str>) -> KanosResult<Vec<TableOrView>> {
        self.list_entities(schema.unwrap_or("main").to_string(), EntityType::View)
            .await
    }

    async fn list_columns(
        &self,
        table: &str,
        schema: Option<&str>,
    ) -> KanosResult<Vec<TableColumn>> {
        let table = table.to_string();
        let schema = schema.unwrap_or("main").to_string();
        self.with_conn(move |c| {
            let mut stmt = c.prepare(
                "SELECT cid, name, type, \"notnull\", dflt_value, hidden FROM pragma_table_xinfo(?1, ?2) WHERE hidden != 1 ORDER BY cid"
            ).map_err(query_error)?;
            let rows = stmt.query_map([&table, &schema], |r| {
                let default: Option<String> = r.get(4)?;
                Ok(TableColumn {
                    column_name: r.get(1)?,
                    data_type: r.get(2)?,
                    nullable: r.get::<_, i32>(3)? == 0,
                    generated: matches!(r.get::<_, i32>(5)?, 2 | 3),
                    has_default: default.is_some(),
                    default_value: default,
                    ordinal_position: r.get(0)?,
                    schema_name: Some(schema.clone()),
                    table_name: Some(table.clone()),
                    enum_values: None,
                })
            }).map_err(query_error)?;
            rows.collect::<rusqlite::Result<Vec<_>>>().map_err(query_error)
        }).await
    }

    async fn list_indexes(
        &self,
        table: &str,
        schema: Option<&str>,
    ) -> KanosResult<Vec<TableIndex>> {
        let table = table.to_string();
        let schema = schema.unwrap_or("main").to_string();
        self.with_conn(move |c| {
            let mut stmt = c
                .prepare(
                    "SELECT name, \"unique\", origin FROM pragma_index_list(?1, ?2) ORDER BY seq",
                )
                .map_err(query_error)?;
            let rows = stmt
                .query_map([&table, &schema], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, bool>(1)?,
                        r.get::<_, String>(2)?,
                    ))
                })
                .map_err(query_error)?;
            let entries = rows
                .collect::<rusqlite::Result<Vec<_>>>()
                .map_err(query_error)?;
            let mut indexes = Vec::new();
            for (name, unique, origin) in entries {
                // Expression indexes have NULL names, represented explicitly rather
                // than dropping the entire index on a String conversion failure.
                let mut info = c
                    .prepare("SELECT seqno, name FROM pragma_index_info(?1, ?2) ORDER BY seqno")
                    .map_err(query_error)?;
                let columns = info
                    .query_map([&name, &schema], |r| {
                        Ok(IndexColumn {
                            name: r
                                .get::<_, Option<String>>(1)?
                                .unwrap_or_else(|| "<expression>".to_string()),
                            ordinal_position: r.get(0)?,
                        })
                    })
                    .map_err(query_error)?
                    .collect::<rusqlite::Result<Vec<_>>>()
                    .map_err(query_error)?;
                indexes.push(TableIndex {
                    name,
                    table: table.clone(),
                    schema: Some(schema.clone()),
                    columns,
                    unique,
                    primary: origin == "pk",
                });
            }
            Ok(indexes)
        })
        .await
    }

    async fn list_routines(&self, _schema: Option<&str>) -> KanosResult<Vec<Routine>> {
        Ok(vec![])
    }

    async fn get_primary_keys(
        &self,
        table: &str,
        schema: Option<&str>,
    ) -> KanosResult<Vec<String>> {
        let table = table.to_string();
        let schema = schema.unwrap_or("main").to_string();
        self.with_conn(move |c| {
            let mut stmt = c
                .prepare("SELECT name FROM pragma_table_info(?1, ?2) WHERE pk > 0 ORDER BY pk")
                .map_err(query_error)?;
            let rows = stmt
                .query_map([&table, &schema], |r| r.get(0))
                .map_err(query_error)?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
                .map_err(query_error)
        })
        .await
    }

    async fn list_relations(
        &self,
        table: &str,
        schema: Option<&str>,
    ) -> KanosResult<Vec<TableRelation>> {
        let table = table.to_string();
        let schema = schema.unwrap_or("main").to_string();
        self.with_conn(move |c| {
            let mut stmt = c
                .prepare("SELECT \"table\", \"from\", \"to\" FROM pragma_foreign_key_list(?1, ?2)")
                .map_err(query_error)?;
            let rows = stmt
                .query_map([&table, &schema], |r| {
                    Ok(TableRelation {
                        constraint_name: None,
                        from_table: table.clone(),
                        from_column: r.get(1)?,
                        to_table: r.get(0)?,
                        to_column: r.get(2)?,
                        schema: Some(schema.clone()),
                    })
                })
                .map_err(query_error)?;
            let mut relations = Vec::new();
            for rel in rows {
                relations.push(rel.map_err(query_error)?);
            }
            Ok(relations)
        })
        .await
    }

    async fn execute_query(&self, sql: &str) -> KanosResult<Vec<QueryResult>> {
        if sql.contains('\0') {
            return Err(invalid("SQL must not contain NUL bytes"));
        }
        let sql = sql.to_string();
        let read_only = self.config.read_only_mode;
        self.with_conn(move |c| {
            let mut results = Vec::new();
            // Batch uses SQLite's native prepare tail, including trigger bodies,
            // comments and quoted semicolons. Prepare each statement after the
            // preceding one executes so scripts may create objects they later use.
            let mut batch = rusqlite::Batch::new(c, &sql);
            while let Some(mut stmt) = batch.next().map_err(query_error)? {
                if read_only && !stmt.readonly() {
                    return Err(invalid("Connection is read-only"));
                }
                results.push(run_statement(c, &mut stmt, &[])?);
            }
            Ok(results)
        })
        .await
    }

    async fn select_top(&self, params: SelectTopParams) -> KanosResult<QueryResult> {
        if params.limit < 0 || params.offset < 0 {
            return Err(invalid("Pagination limit and offset must be nonnegative"));
        }
        let table = table_reference(&params.table, params.schema.as_deref())?;
        let columns = match &params.select_columns {
            None => "*".to_string(),
            Some(columns) if columns.is_empty() => {
                return Err(invalid("Selected columns must not be empty"))
            }
            Some(columns) => columns
                .iter()
                .map(|c| quote_identifier(c))
                .collect::<KanosResult<Vec<_>>>()?
                .join(", "),
        };
        let mut values = Vec::new();
        let filters = filter_clause(&params.filters, &mut values)?;
        let mut order = Vec::new();
        for item in &params.order_by {
            order.push(format!(
                "{} {}",
                quote_identifier(&item.field)?,
                match item.direction {
                    SortDirection::Asc => "ASC",
                    SortDirection::Desc => "DESC",
                }
            ));
        }
        let order = if order.is_empty() {
            String::new()
        } else {
            format!("ORDER BY {}", order.join(", "))
        };
        let sql = format!("SELECT {columns} FROM {table} {filters} {order} LIMIT ? OFFSET ?");
        values.push(Value::Integer(params.limit));
        values.push(Value::Integer(params.offset));
        self.with_conn(move |c| {
            let mut stmt = c.prepare(&sql).map_err(query_error)?;
            run_statement(c, &mut stmt, &values)
        })
        .await
    }

    async fn apply_changes(
        &self,
        changes: TableChanges,
        table: &str,
        schema: Option<&str>,
    ) -> KanosResult<u64> {
        if self.config.read_only_mode {
            return Err(invalid("Connection is read-only"));
        }
        let table = table_reference(table, schema)?;
        // Validate selectors before starting any part of the batch.
        for update in &changes.updates {
            selector_clause(&update.primary_keys, &mut Vec::new())?;
        }
        for delete in &changes.deletes {
            selector_clause(&delete.primary_keys, &mut Vec::new())?;
        }
        self.with_conn(move |c| {
            let tx = c.transaction().map_err(query_error)?;
            // SQLite rejects explicit INSERT/UPDATE assignments to generated columns
            // while preparing the statements, including updates that match no rows.
            // Leave this enforcement to the engine so it stays schema-accurate.
            let mut total = 0;
            for insert in &changes.inserts {
                for row in &insert.data {
                    let mut columns = Vec::new();
                    let mut values = Vec::new();
                    // Derive column and value together; never rely on independent
                    // HashMap key/value iteration for the binding order.
                    for (column, value) in row {
                        columns.push(quote_identifier(column)?);
                        values.push(bind_value(value)?);
                    }
                    let sql = if columns.is_empty() {
                        format!("INSERT INTO {table} DEFAULT VALUES")
                    } else {
                        format!(
                            "INSERT INTO {table} ({}) VALUES ({})",
                            columns.join(", "),
                            vec!["?"; values.len()].join(", ")
                        )
                    };
                    total += tx
                        .execute(&sql, params_from_iter(&values))
                        .map_err(query_error)? as u64;
                }
            }
            for update in &changes.updates {
                let mut values = vec![bind_value(&update.value)?];
                let selector = selector_clause(&update.primary_keys, &mut values)?;
                let sql = format!(
                    "UPDATE {table} SET {} = ? WHERE {selector}",
                    quote_identifier(&update.column)?
                );
                total += tx
                    .execute(&sql, params_from_iter(&values))
                    .map_err(query_error)? as u64;
            }
            for delete in &changes.deletes {
                let mut values = Vec::new();
                let selector = selector_clause(&delete.primary_keys, &mut values)?;
                let sql = format!("DELETE FROM {table} WHERE {selector}");
                total += tx
                    .execute(&sql, params_from_iter(&values))
                    .map_err(query_error)? as u64;
            }
            // Transaction::drop rolls back on every error path, including commit
            // failure (e.g. a deferred foreign-key constraint).
            tx.commit().map_err(query_error)?;
            Ok(total)
        })
        .await
    }

    fn supported_features(&self) -> SupportedFeatures {
        SupportedFeatures {
            custom_routines: false,
            partitions: false,
            backups: true,
            transactions: true,
            schemas: true,
            export: true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::collections::HashMap;

    async fn memory() -> SqliteDriver {
        let mut driver = SqliteDriver::new(ConnectionConfig {
            connection_type: ConnectionType::Sqlite,
            host: Some(":memory:".to_string()),
            ..Default::default()
        });
        driver.connect().await.unwrap();
        driver
    }

    fn changes() -> TableChanges {
        TableChanges {
            inserts: vec![],
            updates: vec![],
            deletes: vec![],
        }
    }

    fn params(table: &str) -> SelectTopParams {
        SelectTopParams {
            table: table.to_string(),
            schema: None,
            offset: 0,
            limit: 100,
            order_by: vec![],
            filters: vec![],
            select_columns: None,
        }
    }

    fn filter(field: &str, operator: FilterOperator, value: serde_json::Value) -> TableFilter {
        TableFilter {
            field: field.to_string(),
            operator,
            value: Some(value),
            connector: None,
        }
    }

    fn insert(table: &str, rows: Vec<HashMap<String, serde_json::Value>>) -> TableChanges {
        TableChanges {
            inserts: vec![TableInsert {
                table: table.to_string(),
                schema: None,
                data: rows,
            }],
            ..changes()
        }
    }

    fn row(entries: &[(&str, serde_json::Value)]) -> HashMap<String, serde_json::Value> {
        entries
            .iter()
            .map(|(k, v)| (k.to_string(), v.clone()))
            .collect()
    }

    #[tokio::test]
    async fn metadata_and_attached_schemas() {
        let d = memory().await;
        d.execute_query(
            r#"
            CREATE TABLE "odd'table" (a TEXT DEFAULT 'hi', b INTEGER NOT NULL, PRIMARY KEY(b, a));
            CREATE INDEX "i'expr" ON "odd'table" (lower(a));
            CREATE VIEW v AS SELECT a FROM "odd'table";
            ATTACH ':memory:' AS "other";
            CREATE TABLE other.t (id INTEGER PRIMARY KEY, value TEXT);
            CREATE INDEX other.idx ON t(value);
            CREATE VIEW other.v AS SELECT id FROM t;
        "#,
        )
        .await
        .unwrap();
        assert_eq!(d.list_databases().await.unwrap(), vec!["main", "other"]);
        let tables = d.list_tables(None, None).await.unwrap();
        assert_eq!(tables.len(), 1);
        assert_eq!(tables[0].name, "odd'table");
        assert_eq!(d.list_views(None).await.unwrap()[0].name, "v");
        let cols = d.list_columns("odd'table", None).await.unwrap();
        assert_eq!(cols.len(), 2);
        assert!(cols[0].has_default);
        assert!(!cols[1].nullable);
        assert_eq!(
            d.get_primary_keys("odd'table", None).await.unwrap(),
            vec!["b", "a"]
        );
        let indexes = d.list_indexes("odd'table", None).await.unwrap();
        assert!(indexes
            .iter()
            .any(|i| i.primary && i.unique && i.columns[0].name == "b"));
        assert!(indexes
            .iter()
            .any(|i| i.name == "i'expr" && i.columns[0].name == "<expression>"));
        assert_eq!(
            d.list_tables(None, Some("other")).await.unwrap()[0]
                .schema
                .as_deref(),
            Some("other")
        );
        assert_eq!(d.list_views(Some("other")).await.unwrap().len(), 1);
        assert_eq!(d.list_columns("t", Some("other")).await.unwrap().len(), 2);
        assert_eq!(
            d.list_indexes("t", Some("other")).await.unwrap()[0].name,
            "idx"
        );
        assert_eq!(
            d.get_primary_keys("t", Some("other")).await.unwrap(),
            vec!["id"]
        );
        let mut p = params("t");
        p.schema = Some("other".to_string());
        assert_eq!(
            d.apply_changes(
                insert("t", vec![row(&[("id", json!(1))])]),
                "t",
                Some("other")
            )
            .await
            .unwrap(),
            1
        );
        assert_eq!(d.select_top(p).await.unwrap().row_count, 1);
        assert!(d.list_tables(None, Some("not_a_schema")).await.is_err());
    }

    #[tokio::test]
    async fn scripts_triggers_empty_columns_and_affected_rows() {
        let d = memory().await;
        let results = d.execute_query(r#"
            -- ; comment
            CREATE TABLE t (id INTEGER PRIMARY KEY, value TEXT);
            CREATE TABLE audit (value TEXT);
            CREATE TRIGGER tr AFTER INSERT ON t BEGIN
                INSERT INTO audit VALUES ('first;value');
                INSERT INTO audit VALUES (CASE WHEN NEW.value IS NULL THEN 'null;value' ELSE NEW.value END);
            END;
            INSERT INTO t(value) VALUES ('a;b'), ('it''s;quoted');
            /* ; */ SELECT value AS "quoted;column" FROM t ORDER BY id;
            SELECT id, value FROM t WHERE 0;
            UPDATE t SET value = 'updated;' WHERE id = 1 RETURNING id;
            CREATE TABLE after_dml (id);
            UPDATE t SET value = 'none' WHERE id = -1;
            SELECT count(*) FROM audit;
        "#).await.unwrap();
        assert_eq!(results.len(), 10);
        assert_eq!(results[3].affected_rows, Some(2));
        assert_eq!(results[4].fields[0].name, "quoted;column");
        assert_eq!(results[4].rows[0], vec![json!("a;b")]);
        assert_eq!(results[5].row_count, 0);
        assert_eq!(results[5].fields.len(), 2);
        assert_eq!(results[6].affected_rows, Some(1));
        assert_eq!(results[6].rows, vec![vec![json!(1)]]);
        assert_eq!(results[7].affected_rows, Some(0));
        assert_eq!(results[8].affected_rows, Some(0));
        assert_eq!(results[9].rows, vec![vec![json!(4)]]);
        assert!(d
            .execute_query("; -- only a comment;\n /* ; */")
            .await
            .unwrap()
            .is_empty());
        assert!(d
            .execute_query("SELECT 1; SELECT missing FROM t;")
            .await
            .is_err());
        assert!(d
            .execute_query("INSERT INTO t(id) VALUES (1);")
            .await
            .is_err());
        // A step-time expression error after a valid row must not be filtered out.
        assert!(d
            .execute_query("SELECT 1 UNION ALL SELECT abs(-9223372036854775808)")
            .await
            .is_err());
        assert!(d.execute_query("SELECT 1\0; DROP TABLE t").await.is_err());
    }

    #[tokio::test]
    async fn crud_bound_values_quoted_identifiers_and_null_keys() {
        let d = memory().await;
        d.execute_query(r#"CREATE TABLE "t"";name" ("k""ey" TEXT, "v'alue" TEXT DEFAULT 'default', flag INTEGER)"#).await.unwrap();
        let table = "t\";name";
        let key = "k\"ey";
        let value = "v'alue";
        let payload = "O'Reilly; DROP TABLE anything; --\0suffix";
        assert_eq!(
            d.apply_changes(
                insert(
                    table,
                    vec![
                        row(&[
                            (key, json!(payload)),
                            (value, json!(payload)),
                            ("flag", json!(true))
                        ]),
                        row(&[
                            (key, json!(null)),
                            (value, json!("nullable")),
                            ("flag", json!(false))
                        ]),
                        HashMap::new(),
                    ]
                ),
                table,
                None
            )
            .await
            .unwrap(),
            3
        );
        let mut p = params(table);
        p.select_columns = Some(vec![value.to_string(), "flag".to_string()]);
        p.filters = vec![filter(key, FilterOperator::Equals, json!(payload))];
        assert_eq!(
            d.select_top(p).await.unwrap().rows,
            vec![vec![json!(payload), json!(1)]]
        );
        let mut batch = changes();
        batch.updates.push(TableUpdate {
            table: table.to_string(),
            schema: None,
            column: value.to_string(),
            primary_keys: vec![PkSelector {
                column: key.to_string(),
                value: json!(null),
            }],
            value: json!("changed'\0;"),
            column_type: None,
        });
        assert_eq!(d.apply_changes(batch, table, None).await.unwrap(), 2);
        let mut batch = changes();
        batch.deletes.push(TableDelete {
            table: table.to_string(),
            schema: None,
            primary_keys: vec![PkSelector {
                column: key.to_string(),
                value: json!(payload),
            }],
        });
        assert_eq!(d.apply_changes(batch, table, None).await.unwrap(), 1);
        assert_eq!(d.select_top(params(table)).await.unwrap().row_count, 2);
        assert!(d.select_top(params("bad\0name")).await.is_err());
    }

    #[tokio::test]
    async fn filters_pagination_and_projection() {
        let d = memory().await;
        d.execute_query("CREATE TABLE t (id INTEGER, value TEXT); INSERT INTO t VALUES (1, 'a'), (2, 'b'), (3, NULL), (4, 'a');").await.unwrap();
        let mut p = params("t");
        p.filters = vec![
            filter("value", FilterOperator::Equals, json!("a")),
            filter("id", FilterOperator::Equals, json!(2)),
        ];
        p.filters[0].connector = Some(FilterConnector::Or);
        p.order_by = vec![OrderBy {
            field: "id".to_string(),
            direction: SortDirection::Desc,
        }];
        p.select_columns = Some(vec!["id".to_string()]);
        p.offset = 1;
        p.limit = 1;
        assert_eq!(d.select_top(p).await.unwrap().rows, vec![vec![json!(2)]]);
        let mut p = params("t");
        p.filters = vec![
            filter("id", FilterOperator::Equals, json!(1)),
            filter("id", FilterOperator::Equals, json!(2)),
            filter("value", FilterOperator::Equals, json!("a")),
        ];
        p.filters[0].connector = Some(FilterConnector::Or);
        p.filters[1].connector = Some(FilterConnector::And);
        // Connectors belong to the preceding filter; SQL AND binds before OR.
        assert_eq!(d.select_top(p).await.unwrap().row_count, 1);
        let cases = vec![
            (FilterOperator::Equals, json!(null), 1),
            (FilterOperator::NotEquals, json!(null), 3),
            (FilterOperator::IsNull, json!("ignored"), 1),
            (FilterOperator::IsNotNull, json!(null), 3),
            (FilterOperator::In, json!(["a", "b"]), 3),
            (FilterOperator::NotIn, json!(["a"]), 1),
            (FilterOperator::In, json!(["a", null]), 2),
            (FilterOperator::NotIn, json!(["a", null]), 0),
            (FilterOperator::In, json!([]), 0),
            (FilterOperator::NotIn, json!([]), 4),
            (FilterOperator::Like, json!("a%"), 2),
            (FilterOperator::NotLike, json!("a%"), 1),
            (FilterOperator::Equals, json!("a' OR 1=1 --"), 0),
        ];
        for (operator, value, expected) in cases {
            let mut p = params("t");
            p.filters = vec![filter("value", operator, value)];
            assert_eq!(d.select_top(p).await.unwrap().row_count, expected);
        }
        let mut p = params("t");
        p.filters = vec![
            filter("id", FilterOperator::GreaterThan, json!(1)),
            filter("id", FilterOperator::LessThanOrEqual, json!(3)),
        ];
        assert_eq!(d.select_top(p).await.unwrap().row_count, 2);
        for (limit, offset) in [(-1, 0), (1, -1)] {
            let mut p = params("t");
            p.limit = limit;
            p.offset = offset;
            assert!(d.select_top(p).await.is_err());
        }
        let mut p = params("t");
        p.limit = 0;
        let empty = d.select_top(p).await.unwrap();
        assert_eq!(empty.row_count, 0);
        assert_eq!(empty.fields.len(), 2);
        let mut p = params("t");
        p.offset = i64::MAX;
        assert_eq!(d.select_top(p).await.unwrap().row_count, 0);
        let mut p = params("t");
        p.select_columns = Some(vec![]);
        assert!(d.select_top(p).await.is_err());
        let mut p = params("t");
        p.filters = vec![filter("id", FilterOperator::In, json!(1))];
        assert!(d.select_top(p).await.is_err());
        let mut p = params("t");
        p.filters = vec![filter("id", FilterOperator::Equals, json!(1))];
        p.filters[0].value = None;
        assert!(d.select_top(p).await.is_err());
    }

    #[tokio::test]
    async fn rollback_on_statement_and_commit_failure() {
        let d = memory().await;
        d.execute_query("CREATE TABLE t (id INTEGER PRIMARY KEY); CREATE TABLE child (parent INTEGER REFERENCES t(id) DEFERRABLE INITIALLY DEFERRED);").await.unwrap();
        assert!(d
            .apply_changes(
                insert(
                    "t",
                    vec![row(&[("id", json!(1))]), row(&[("id", json!(1))])]
                ),
                "t",
                None
            )
            .await
            .is_err());
        assert_eq!(d.select_top(params("t")).await.unwrap().row_count, 0);
        assert!(d
            .apply_changes(
                insert("child", vec![row(&[("parent", json!(42))])]),
                "child",
                None
            )
            .await
            .is_err());
        assert_eq!(d.select_top(params("child")).await.unwrap().row_count, 0);
        // Both failures must leave the connection out of a transaction and usable.
        assert_eq!(
            d.apply_changes(insert("t", vec![row(&[("id", json!(42))])]), "t", None)
                .await
                .unwrap(),
            1
        );
        assert_eq!(
            d.apply_changes(
                insert("child", vec![row(&[("parent", json!(42))])]),
                "child",
                None
            )
            .await
            .unwrap(),
            1
        );
        // Value validation failures also drop/roll back an already started transaction.
        assert!(d
            .apply_changes(
                insert(
                    "t",
                    vec![row(&[("id", json!(43))]), row(&[("id", json!(u64::MAX))])]
                ),
                "t",
                None
            )
            .await
            .is_err());
        assert_eq!(d.select_top(params("t")).await.unwrap().row_count, 1);
    }

    #[tokio::test]
    async fn rejects_empty_mutation_selectors_without_partial_writes() {
        let d = memory().await;
        d.execute_query("CREATE TABLE t (id INTEGER PRIMARY KEY)")
            .await
            .unwrap();
        let mut batch = insert("t", vec![row(&[("id", json!(1))])]);
        batch.updates.push(TableUpdate {
            table: "t".to_string(),
            schema: None,
            column: "id".to_string(),
            primary_keys: vec![],
            value: json!(2),
            column_type: None,
        });
        assert!(d.apply_changes(batch, "t", None).await.is_err());
        let mut batch = insert("t", vec![row(&[("id", json!(1))])]);
        batch.deletes.push(TableDelete {
            table: "t".to_string(),
            schema: None,
            primary_keys: vec![],
        });
        assert!(d.apply_changes(batch, "t", None).await.is_err());
        assert_eq!(d.select_top(params("t")).await.unwrap().row_count, 0);
        assert_eq!(
            d.apply_changes(insert("t", vec![row(&[("id", json!(1))])]), "t", None)
                .await
                .unwrap(),
            1
        );
    }

    #[tokio::test]
    async fn blob_and_text_keys_are_distinct_and_tagged_selectors_are_rejected() {
        let d = memory().await;
        d.execute_query("CREATE TABLE t (key PRIMARY KEY, value TEXT); INSERT INTO t VALUES (x'61', 'blob'), ('61', 'text');").await.unwrap();
        let result = d
            .execute_query("SELECT key, value FROM t ORDER BY value")
            .await
            .unwrap()
            .remove(0);
        let blob = json!({ "$kanos_type": "blob", "hex": "61" });
        assert_eq!(
            result.rows,
            vec![
                vec![blob.clone(), json!("blob")],
                vec![json!("61"), json!("text")]
            ]
        );
        let mut p = params("t");
        p.order_by = vec![OrderBy {
            field: "value".to_string(),
            direction: SortDirection::Asc,
        }];
        assert_eq!(d.select_top(p).await.unwrap().rows, result.rows);

        let mut batch = changes();
        batch.updates.push(TableUpdate {
            table: "t".to_string(),
            schema: None,
            column: "value".to_string(),
            primary_keys: vec![PkSelector {
                column: "key".to_string(),
                value: blob.clone(),
            }],
            value: json!("wrong row"),
            column_type: None,
        });
        assert!(d
            .apply_changes(batch, "t", None)
            .await
            .unwrap_err()
            .to_string()
            .contains("Tagged SQLite"));
        let mut batch = changes();
        batch.deletes.push(TableDelete {
            table: "t".to_string(),
            schema: None,
            primary_keys: vec![PkSelector {
                column: "key".to_string(),
                value: blob.clone(),
            }],
        });
        assert!(d.apply_changes(batch, "t", None).await.is_err());
        // Tagged write values and filter values must not silently become JSON TEXT.
        assert!(d
            .apply_changes(
                insert(
                    "t",
                    vec![row(&[("key", json!("new")), ("value", blob.clone())])]
                ),
                "t",
                None
            )
            .await
            .is_err());
        let mut p = params("t");
        p.filters = vec![filter("key", FilterOperator::Equals, blob.clone())];
        assert!(d.select_top(p).await.is_err());
        let mut p = params("t");
        p.filters = vec![filter("key", FilterOperator::In, json!([blob]))];
        assert!(d.select_top(p).await.is_err());
        assert_eq!(
            d.execute_query("SELECT key, value FROM t ORDER BY value")
                .await
                .unwrap()[0]
                .rows,
            result.rows
        );

        // A normal TEXT key remains editable and cannot match a BLOB key.
        let mut batch = changes();
        batch.deletes.push(TableDelete {
            table: "t".to_string(),
            schema: None,
            primary_keys: vec![PkSelector {
                column: "key".to_string(),
                value: json!("61"),
            }],
        });
        assert_eq!(d.apply_changes(batch, "t", None).await.unwrap(), 1);
        assert_eq!(
            d.select_top(params("t")).await.unwrap().rows,
            vec![result.rows[0].clone()]
        );
        assert!(bind_value(&json!({ "$kanos_type": "unknown", "value": "61" })).is_err());
        assert!(bind_value(&json!({ "$kanos_type": null })).is_err());
    }

    #[tokio::test]
    async fn unsafe_integers_are_lossless_tagged_cells() {
        let d = memory().await;
        let result = d.execute_query("SELECT 9007199254740991, -9007199254740991, 9007199254740992, -9007199254740992, 9007199254740993, 9223372036854775807, -9223372036854775808;").await.unwrap().remove(0);
        let integer = |value: &str| json!({ "$kanos_type": "integer", "value": value });
        assert_eq!(
            result.rows[0],
            vec![
                json!(9_007_199_254_740_991_i64),
                json!(-9_007_199_254_740_991_i64),
                integer("9007199254740992"),
                integer("-9007199254740992"),
                integer("9007199254740993"),
                integer("9223372036854775807"),
                integer("-9223372036854775808"),
            ]
        );
        let restored: QueryResult =
            serde_json::from_str(&serde_json::to_string(&result).unwrap()).unwrap();
        assert_eq!(restored.rows, result.rows);
        for value in &result.rows[0][2..] {
            assert!(bind_value(value).is_err());
        }

        d.execute_query("CREATE TABLE t (id INTEGER PRIMARY KEY, value TEXT); INSERT INTO t VALUES (9007199254740992, 'even'), (9007199254740993, 'odd');").await.unwrap();
        let mut p = params("t");
        p.order_by = vec![OrderBy {
            field: "id".to_string(),
            direction: SortDirection::Asc,
        }];
        let before = d.select_top(p).await.unwrap();
        assert_eq!(
            before.rows,
            vec![
                vec![integer("9007199254740992"), json!("even")],
                vec![integer("9007199254740993"), json!("odd")]
            ]
        );
        let mut batch = changes();
        batch.updates.push(TableUpdate {
            table: "t".to_string(),
            schema: None,
            column: "value".to_string(),
            primary_keys: vec![PkSelector {
                column: "id".to_string(),
                value: before.rows[1][0].clone(),
            }],
            value: json!("rounded"),
            column_type: None,
        });
        assert!(d.apply_changes(batch, "t", None).await.is_err());
        let mut batch = changes();
        batch.deletes.push(TableDelete {
            table: "t".to_string(),
            schema: None,
            primary_keys: vec![PkSelector {
                column: "id".to_string(),
                value: before.rows[1][0].clone(),
            }],
        });
        assert!(d.apply_changes(batch, "t", None).await.is_err());
        assert_eq!(
            d.execute_query("SELECT id, value FROM t ORDER BY id")
                .await
                .unwrap()[0]
                .rows,
            before.rows
        );
    }

    #[tokio::test]
    async fn runtime_storage_types_are_not_inferred_from_column_affinity() {
        let d = memory().await;
        d.execute_query("CREATE TABLE t (id INTEGER, value INTEGER); INSERT INTO t VALUES (1, x'61'), (2, '61x'), (3, 9007199254740993), (4, 1.5), (5, NULL), (6, x''), (7, 9007199254740992.0);").await.unwrap();
        let mut p = params("t");
        p.select_columns = Some(vec!["value".to_string()]);
        p.order_by = vec![OrderBy {
            field: "id".to_string(),
            direction: SortDirection::Asc,
        }];
        // INTEGER affinity converts an exactly integral REAL to INTEGER at storage
        // time. All tags follow that actual storage type, not the SQL literal.
        assert_eq!(
            d.select_top(p).await.unwrap().rows,
            vec![
                vec![json!({ "$kanos_type": "blob", "hex": "61" })],
                vec![json!("61x")],
                vec![json!({ "$kanos_type": "integer", "value": "9007199254740993" })],
                vec![json!(1.5)],
                vec![json!(null)],
                vec![json!({ "$kanos_type": "blob", "hex": "" })],
                vec![json!({ "$kanos_type": "integer", "value": "9007199254740992" })],
            ]
        );
        let real = d.execute_query("SELECT 9007199254740992.0").await.unwrap();
        assert!(real[0].rows[0][0].is_number());
        let text = d
            .execute_query("SELECT '9007199254740993', '{\"$kanos_type\":\"blob\",\"hex\":\"61\"}'")
            .await
            .unwrap();
        assert_eq!(
            text[0].rows[0],
            vec![
                json!("9007199254740993"),
                json!("{\"$kanos_type\":\"blob\",\"hex\":\"61\"}")
            ]
        );
    }

    #[tokio::test]
    async fn generated_metadata_and_engine_enforced_mutations() {
        let d = memory().await;
        d.execute_query("ATTACH ':memory:' AS generated; CREATE TABLE generated.t (id INTEGER PRIMARY KEY, base INTEGER, virtual_value INTEGER GENERATED ALWAYS AS (base * 2) VIRTUAL, stored_value INTEGER GENERATED ALWAYS AS (base + 1) STORED); INSERT INTO generated.t(id, base) VALUES (1, 10);").await.unwrap();
        let columns = d.list_columns("t", Some("generated")).await.unwrap();
        assert_eq!(
            columns
                .iter()
                .map(|c| (c.column_name.as_str(), c.generated))
                .collect::<Vec<_>>(),
            vec![
                ("id", false),
                ("base", false),
                ("virtual_value", true),
                ("stored_value", true),
            ]
        );
        let mut legacy = serde_json::to_value(&columns[2]).unwrap();
        assert_eq!(legacy["generated"], json!(true));
        legacy.as_object_mut().unwrap().remove("generated");
        assert!(
            !serde_json::from_value::<TableColumn>(legacy)
                .unwrap()
                .generated
        );

        for column in ["virtual_value", "stored_value"] {
            let batch = insert(
                "t",
                vec![
                    row(&[("id", json!(2)), ("base", json!(20))]),
                    row(&[("id", json!(3)), (column, json!(123))]),
                ],
            );
            assert!(d
                .apply_changes(batch, "t", Some("generated"))
                .await
                .unwrap_err()
                .to_string()
                .contains("generated column"));
            let mut batch = insert("t", vec![row(&[("id", json!(2)), ("base", json!(20))])]);
            batch.updates.push(TableUpdate {
                table: "t".to_string(),
                schema: Some("generated".to_string()),
                column: column.to_string(),
                primary_keys: vec![PkSelector {
                    column: "id".to_string(),
                    value: json!(999),
                }],
                value: json!(123),
                column_type: None,
            });
            // No matching rows still must not make a generated assignment valid.
            assert!(d
                .apply_changes(batch, "t", Some("generated"))
                .await
                .unwrap_err()
                .to_string()
                .contains("generated column"));
            assert_eq!(
                d.execute_query("SELECT * FROM generated.t").await.unwrap()[0].rows,
                vec![vec![json!(1), json!(10), json!(20), json!(11)]]
            );
        }
        let mut batch = changes();
        batch.updates.push(TableUpdate {
            table: "t".to_string(),
            schema: Some("generated".to_string()),
            column: "base".to_string(),
            primary_keys: vec![PkSelector {
                column: "id".to_string(),
                value: json!(1),
            }],
            value: json!(15),
            column_type: None,
        });
        assert_eq!(
            d.apply_changes(batch, "t", Some("generated"))
                .await
                .unwrap(),
            1
        );
        assert_eq!(
            d.execute_query("SELECT * FROM generated.t").await.unwrap()[0].rows,
            vec![vec![json!(1), json!(15), json!(30), json!(16)]]
        );
    }

    #[tokio::test]
    async fn readonly_memory_and_noncreating_connection_test() {
        let mut d = SqliteDriver::new(ConnectionConfig {
            connection_type: ConnectionType::Sqlite,
            host: Some(":memory:".to_string()),
            read_only_mode: true,
            ..Default::default()
        });
        assert!(d
            .test_connection()
            .await
            .unwrap()
            .version_string
            .starts_with("SQLite "));
        d.connect().await.unwrap();
        assert_eq!(
            d.execute_query("SELECT 'read;only'").await.unwrap()[0].rows,
            vec![vec![json!("read;only")]]
        );
        assert!(d.execute_query("CREATE TABLE t(id)").await.is_err());
        assert!(d.apply_changes(changes(), "t", None).await.is_err());
        // Bypass the driver's statement guard to verify SQLite's actual open mode.
        assert!(d
            .with_conn(|c| c.execute("CREATE TABLE t(id)", []).map_err(query_error))
            .await
            .is_err());
        // Even changing query_only cannot override SQLITE_OPEN_READ_ONLY.
        assert!(d
            .execute_query("PRAGMA query_only=OFF; CREATE TABLE t(id)")
            .await
            .is_err());
        d.disconnect().await.unwrap();
        assert!(d.execute_query("SELECT 1").await.is_err());

        let missing =
            std::env::temp_dir().join(format!("kanos-sqlite-missing-{}.db", uuid::Uuid::new_v4()));
        let mut d = SqliteDriver::new(ConnectionConfig {
            connection_type: ConnectionType::Sqlite,
            host: Some(missing.to_string_lossy().into_owned()),
            ..Default::default()
        });
        assert!(d.test_connection().await.is_err());
        assert!(!missing.exists());
        d.config.read_only_mode = true;
        assert!(d.test_connection().await.is_err());
        assert!(d.connect().await.is_err());
        assert!(!missing.exists());
    }
}
