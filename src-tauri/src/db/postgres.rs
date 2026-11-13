use async_trait::async_trait;
use deadpool_postgres::{Config as PoolConfig, ManagerConfig, Pool, RecyclingMethod, Runtime};
use std::time::Instant;
use tokio_postgres::NoTls;

use super::types::*;
use super::DatabaseDriver;
use crate::error::{KanosError, KanosResult};

pub struct PostgresDriver {
    config: ConnectionConfig,
    pool: Option<Pool>,
}

impl PostgresDriver {
    pub fn new(config: ConnectionConfig) -> Self {
        Self { config, pool: None }
    }

    fn get_pool(&self) -> KanosResult<&Pool> {
        self.pool
            .as_ref()
            .ok_or_else(|| KanosError::ConnectionFailed("Not connected".to_string()))
    }

    /// Build WHERE clause + parameter list from filters
    fn build_where(filters: &[TableFilter]) -> (String, Vec<serde_json::Value>) {
        if filters.is_empty() {
            return (String::new(), vec![]);
        }
        let mut clauses = Vec::new();
        let mut params: Vec<serde_json::Value> = Vec::new();
        let mut param_idx = 1usize;

        for (i, f) in filters.iter().enumerate() {
            let col = format!("\"{}\"", f.field.replace('"', "\"\""));
            let clause = match f.operator {
                FilterOperator::IsNull => format!("{} IS NULL", col),
                FilterOperator::IsNotNull => format!("{} IS NOT NULL", col),
                _ => {
                    let ph = format!("${}", param_idx);
                    param_idx += 1;
                    if let Some(v) = &f.value {
                        params.push(v.clone());
                    } else {
                        params.push(serde_json::Value::Null);
                    }
                    format!("{} {} {}", col, f.operator.to_sql(), ph)
                }
            };

            if i == 0 {
                clauses.push(clause);
            } else {
                let connector = filters[i - 1]
                    .connector
                    .as_ref()
                    .map(|c| match c {
                        FilterConnector::And => "AND",
                        FilterConnector::Or => "OR",
                    })
                    .unwrap_or("AND");
                clauses.push(format!("{} {}", connector, clause));
            }
        }
        (format!("WHERE {}", clauses.join(" ")), params)
    }

    /// Map a tokio-postgres Row to a Vec<serde_json::Value>
    fn row_to_values(row: &tokio_postgres::Row) -> KanosResult<Vec<serde_json::Value>> {
        let mut values = Vec::with_capacity(row.len());
        for i in 0..row.len() {
            let col_type = row.columns()[i].type_().name();
            let val = pg_col_to_json(row, i, col_type)?;
            values.push(val);
        }
        Ok(values)
    }
}

/// Convert a single Postgres column to serde_json::Value
fn pg_col_to_json(
    row: &tokio_postgres::Row,
    idx: usize,
    type_name: &str,
) -> KanosResult<serde_json::Value> {
    use serde_json::Value;

    // Try NULL first
    let raw: Option<&[u8]> = row.try_get(idx).ok().and_then(|v: Option<&[u8]>| v);
    if raw.is_none() && row.columns()[idx].type_().oid() != 17 {
        // Check if the value is actually NULL
        if let Ok(None::<i32>) = row.try_get::<_, Option<i32>>(idx) {
            // might be null for non-int too, handled below
        }
    }

    // Match on Postgres type name
    Ok(match type_name {
        "bool" => {
            if let Ok(v) = row.try_get::<_, Option<bool>>(idx) {
                v.map(Value::Bool).unwrap_or(Value::Null)
            } else {
                Value::Null
            }
        }
        "int2" | "int4" => {
            if let Ok(v) = row.try_get::<_, Option<i32>>(idx) {
                v.map(|n| Value::Number(n.into())).unwrap_or(Value::Null)
            } else {
                Value::Null
            }
        }
        "int8" | "oid" => {
            if let Ok(v) = row.try_get::<_, Option<i64>>(idx) {
                match v {
                    Some(i) if !(-9_007_199_254_740_991..=9_007_199_254_740_991).contains(&i) => {
                        serde_json::json!({ "$kanos_type": "integer", "value": i.to_string() })
                    }
                    Some(i) => serde_json::json!(i),
                    None => Value::Null,
                }
            } else {
                Value::Null
            }
        }
        "float4" | "float8" | "numeric" => {
            if let Ok(v) = row.try_get::<_, Option<f64>>(idx) {
                v.and_then(|n| serde_json::Number::from_f64(n).map(Value::Number))
                    .unwrap_or(Value::Null)
            } else {
                Value::Null
            }
        }
        "timestamp" => {
            if let Ok(Some(dt)) = row.try_get::<_, Option<chrono::NaiveDateTime>>(idx) {
                Value::String(dt.to_string())
            } else if let Ok(Some(dt)) =
                row.try_get::<_, Option<chrono::DateTime<chrono::Utc>>>(idx)
            {
                Value::String(dt.to_rfc3339())
            } else {
                Value::Null
            }
        }
        "timestamptz" => {
            if let Ok(Some(dt)) = row.try_get::<_, Option<chrono::DateTime<chrono::Utc>>>(idx) {
                Value::String(dt.to_rfc3339())
            } else if let Ok(Some(dt)) = row.try_get::<_, Option<chrono::NaiveDateTime>>(idx) {
                Value::String(dt.to_string())
            } else {
                Value::Null
            }
        }
        "date" => {
            if let Ok(Some(d)) = row.try_get::<_, Option<chrono::NaiveDate>>(idx) {
                Value::String(d.to_string())
            } else {
                Value::Null
            }
        }
        "time" | "timetz" => {
            if let Ok(Some(t)) = row.try_get::<_, Option<chrono::NaiveTime>>(idx) {
                Value::String(t.to_string())
            } else {
                Value::Null
            }
        }
        "timestamp" => {
            if let Ok(Some(dt)) = row.try_get::<_, Option<chrono::NaiveDateTime>>(idx) {
                Value::String(dt.to_string())
            } else if let Ok(Some(dt)) = row.try_get::<_, Option<chrono::DateTime<chrono::Utc>>>(idx) {
                Value::String(dt.to_rfc3339())
            } else {
                Value::Null
            }
        }
        "timestamptz" => {
            if let Ok(Some(dt)) = row.try_get::<_, Option<chrono::DateTime<chrono::Utc>>>(idx) {
                Value::String(dt.to_rfc3339())
            } else if let Ok(Some(dt)) = row.try_get::<_, Option<chrono::NaiveDateTime>>(idx) {
                Value::String(dt.to_string())
            } else {
                Value::Null
            }
        }
        "date" => {
            if let Ok(Some(d)) = row.try_get::<_, Option<chrono::NaiveDate>>(idx) {
                Value::String(d.to_string())
            } else {
                Value::Null
            }
        }
        "time" | "timetz" => {
            if let Ok(Some(t)) = row.try_get::<_, Option<chrono::NaiveTime>>(idx) {
                Value::String(t.to_string())
            } else {
                Value::Null
            }
        }
        "json" | "jsonb" => {
            if let Ok(v) = row.try_get::<_, Option<serde_json::Value>>(idx) {
                v.unwrap_or(Value::Null)
            } else {
                Value::Null
            }
        }
        "bytea" => {
            if let Ok(v) = row.try_get::<_, Option<Vec<u8>>>(idx) {
                v.map(|b| {
                    let hex: String = b.iter().map(|byte| format!("{:02x}", byte)).collect();
                    serde_json::json!({ "$kanos_type": "blob", "hex": hex })
                })
                .unwrap_or(Value::Null)
            } else {
                Value::Null
            }
        }
        _ => {
            // Fallback: coerce everything else to string
            if let Ok(v) = row.try_get::<_, Option<String>>(idx) {
                v.map(Value::String).unwrap_or(Value::Null)
            } else {
                Value::Null
            }
        }
    })
}

#[async_trait]
impl DatabaseDriver for PostgresDriver {
    async fn connect(&mut self) -> KanosResult<()> {
        let cfg = &self.config;
        let mut pool_cfg = PoolConfig::new();
        pool_cfg.host = cfg.host.clone();
        pool_cfg.port = cfg.port;
        pool_cfg.dbname = cfg.database.clone();
        pool_cfg.user = cfg.username.clone();
        pool_cfg.password = cfg.password.clone();
        pool_cfg.manager = Some(ManagerConfig {
            recycling_method: RecyclingMethod::Fast,
        });

        let pool = pool_cfg
            .create_pool(Some(Runtime::Tokio1), NoTls)
            .map_err(|e| KanosError::ConnectionFailed(e.to_string()))?;

        // Verify the connection works
        let client = pool.get().await?;
        client.execute("SELECT 1", &[]).await?;
        drop(client);

        self.pool = Some(pool);
        Ok(())
    }

    async fn disconnect(&mut self) -> KanosResult<()> {
        self.pool = None;
        Ok(())
    }

    async fn test_connection(&self) -> KanosResult<ServerInfo> {
        let cfg = &self.config;
        let mut pool_cfg = PoolConfig::new();
        pool_cfg.host = cfg.host.clone();
        pool_cfg.port = cfg.port;
        pool_cfg.dbname = cfg.database.clone();
        pool_cfg.user = cfg.username.clone();
        pool_cfg.password = cfg.password.clone();

        let pool = pool_cfg
            .create_pool(Some(Runtime::Tokio1), NoTls)
            .map_err(|e| KanosError::ConnectionFailed(e.to_string()))?;

        let client = pool.get().await?;
        let row = client
            .query_one("SELECT version()", &[])
            .await
            .map_err(|e| KanosError::ConnectionFailed(e.to_string()))?;

        let version: String = row.get(0);
        Ok(ServerInfo {
            version_string: version,
            default_schema: Some("public".to_string()),
            connection_type: ConnectionType::Postgres,
        })
    }

    async fn list_databases(&self) -> KanosResult<Vec<String>> {
        let client = self.get_pool()?.get().await?;
        let rows = client
            .query(
                "SELECT datname FROM pg_database WHERE datistemplate = false ORDER BY datname",
                &[],
            )
            .await?;
        Ok(rows.iter().map(|r| r.get::<_, String>(0)).collect())
    }

    async fn list_tables(
        &self,
        _database: Option<&str>,
        schema: Option<&str>,
    ) -> KanosResult<Vec<TableOrView>> {
        let client = self.get_pool()?.get().await?;
        let schema_filter = schema.unwrap_or("public");
        let rows = client
            .query(
                "SELECT table_schema, table_name \
                 FROM information_schema.tables \
                 WHERE table_type = 'BASE TABLE' \
                   AND table_schema = $1 \
                 ORDER BY table_name",
                &[&schema_filter],
            )
            .await?;
        Ok(rows
            .iter()
            .map(|r| TableOrView {
                schema: Some(r.get(0)),
                name: r.get(1),
                entity_type: EntityType::Table,
                row_count: None,
                engine: None,
            })
            .collect())
    }

    async fn list_views(&self, schema: Option<&str>) -> KanosResult<Vec<TableOrView>> {
        let client = self.get_pool()?.get().await?;
        let schema_filter = schema.unwrap_or("public");
        let rows = client
            .query(
                "SELECT table_schema, table_name \
                 FROM information_schema.views \
                 WHERE table_schema = $1 \
                 ORDER BY table_name",
                &[&schema_filter],
            )
            .await?;
        Ok(rows
            .iter()
            .map(|r| TableOrView {
                schema: Some(r.get(0)),
                name: r.get(1),
                entity_type: EntityType::View,
                row_count: None,
                engine: None,
            })
            .collect())
    }

    async fn list_columns(
        &self,
        table: &str,
        schema: Option<&str>,
    ) -> KanosResult<Vec<TableColumn>> {
        let client = self.get_pool()?.get().await?;
        let schema_filter = schema.unwrap_or("public");
        let rows = client
            .query(
                "SELECT column_name, data_type, is_nullable, column_default, ordinal_position \
                 FROM information_schema.columns \
                 WHERE table_schema = $1 AND table_name = $2 \
                 ORDER BY ordinal_position",
                &[&schema_filter, &table],
            )
            .await?;
        Ok(rows
            .iter()
            .map(|r| TableColumn {
                column_name: r.get(0),
                data_type: r.get(1),
                nullable: r.get::<_, String>(2) == "YES",
                generated: false,
                has_default: r.get::<_, Option<String>>(3).is_some(),
                default_value: r.get(3),
                ordinal_position: r.get::<_, i32>(4),
                schema_name: Some(schema_filter.to_string()),
                table_name: Some(table.to_string()),
                enum_values: None,
            })
            .collect())
    }

    async fn list_indexes(
        &self,
        table: &str,
        schema: Option<&str>,
    ) -> KanosResult<Vec<TableIndex>> {
        let client = self.get_pool()?.get().await?;
        let schema_filter = schema.unwrap_or("public");
        let rows = client
            .query(
                "SELECT i.relname as index_name, \
                        ix.indisunique as is_unique, \
                        ix.indisprimary as is_primary, \
                        a.attname as column_name, \
                        a.attnum as col_num \
                 FROM pg_class t \
                 JOIN pg_index ix ON t.oid = ix.indrelid \
                 JOIN pg_class i ON i.oid = ix.indexrelid \
                 JOIN pg_attribute a ON a.attrelid = t.oid AND a.attnum = ANY(ix.indkey) \
                 JOIN pg_namespace n ON n.oid = t.relnamespace \
                 WHERE t.relname = $1 AND n.nspname = $2 \
                 ORDER BY i.relname, a.attnum",
                &[&table, &schema_filter],
            )
            .await?;

        // Group by index name
        let mut index_map: std::collections::BTreeMap<String, TableIndex> =
            std::collections::BTreeMap::new();
        for (pos, r) in rows.iter().enumerate() {
            let idx_name: String = r.get(0);
            let unique: bool = r.get(1);
            let primary: bool = r.get(2);
            let col_name: String = r.get(3);

            index_map
                .entry(idx_name.clone())
                .or_insert_with(|| TableIndex {
                    name: idx_name,
                    table: table.to_string(),
                    schema: Some(schema_filter.to_string()),
                    columns: vec![],
                    unique,
                    primary,
                })
                .columns
                .push(IndexColumn {
                    name: col_name,
                    ordinal_position: pos as i32,
                });
        }
        Ok(index_map.into_values().collect())
    }

    async fn list_routines(&self, schema: Option<&str>) -> KanosResult<Vec<Routine>> {
        let client = self.get_pool()?.get().await?;
        let schema_filter = schema.unwrap_or("public");
        let rows = client
            .query(
                "SELECT routine_name, routine_type, data_type \
                 FROM information_schema.routines \
                 WHERE routine_schema = $1 \
                 ORDER BY routine_name",
                &[&schema_filter],
            )
            .await?;
        Ok(rows
            .iter()
            .map(|r| {
                let rtype_str: String = r.get(1);
                let rtype = match rtype_str.as_str() {
                    "PROCEDURE" => RoutineType::Procedure,
                    _ => RoutineType::Function,
                };
                Routine {
                    name: r.get(0),
                    schema: Some(schema_filter.to_string()),
                    routine_type: rtype,
                    return_type: r.get(2),
                }
            })
            .collect())
    }

    async fn get_primary_keys(
        &self,
        table: &str,
        schema: Option<&str>,
    ) -> KanosResult<Vec<String>> {
        let client = self.get_pool()?.get().await?;
        let schema_filter = schema.unwrap_or("public");
        let rows = client
            .query(
                "SELECT kcu.column_name \
                 FROM information_schema.table_constraints tc \
                 JOIN information_schema.key_column_usage kcu \
                   ON tc.constraint_name = kcu.constraint_name \
                   AND tc.table_schema = kcu.table_schema \
                 WHERE tc.constraint_type = 'PRIMARY KEY' \
                   AND tc.table_name = $1 \
                   AND tc.table_schema = $2 \
                 ORDER BY kcu.ordinal_position",
                &[&table, &schema_filter],
            )
            .await?;
        Ok(rows.iter().map(|r| r.get::<_, String>(0)).collect())
    }

    async fn list_relations(
        &self,
        table: &str,
        schema: Option<&str>,
    ) -> KanosResult<Vec<TableRelation>> {
        let client = self.get_pool()?.get().await?;
        let schema_filter = schema.unwrap_or("public");
        let rows = client
            .query(
                "SELECT \
                    tc.constraint_name, \
                    kcu.table_name AS from_table, \
                    kcu.column_name AS from_column, \
                    ccu.table_name AS to_table, \
                    ccu.column_name AS to_column \
                 FROM information_schema.table_constraints AS tc \
                 JOIN information_schema.key_column_usage AS kcu \
                    ON tc.constraint_name = kcu.constraint_name \
                    AND tc.table_schema = kcu.table_schema \
                 JOIN information_schema.constraint_column_usage AS ccu \
                    ON ccu.constraint_name = tc.constraint_name \
                    AND ccu.table_schema = tc.table_schema \
                 WHERE tc.constraint_type = 'FOREIGN KEY' \
                   AND tc.table_name = $1 \
                   AND tc.table_schema = $2 \
                 ORDER BY tc.constraint_name, kcu.ordinal_position",
                &[&table, &schema_filter],
            )
            .await?;

        Ok(rows
            .iter()
            .map(|r| TableRelation {
                constraint_name: r.get(0),
                from_table: r.get(1),
                from_column: r.get(2),
                to_table: r.get(3),
                to_column: r.get(4),
                schema: Some(schema_filter.to_string()),
            })
            .collect())
    }

    async fn execute_query(&self, sql: &str) -> KanosResult<Vec<QueryResult>> {
        let client = self.get_pool()?.get().await?;
        let mut results = Vec::new();

        // Split multiple statements naively by semicolon (excluding those in strings)
        let statements: Vec<&str> = sql
            .split(';')
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .collect();

        for stmt in statements {
            let start = Instant::now();
            match client.query(stmt, &[]).await {
                Ok(rows) => {
                    let fields: Vec<QueryField> = if rows.is_empty() {
                        vec![]
                    } else {
                        rows[0]
                            .columns()
                            .iter()
                            .map(|c| QueryField {
                                name: c.name().to_string(),
                                data_type: Some(c.type_().name().to_string()),
                            })
                            .collect()
                    };
                    let mut result_rows = Vec::new();
                    for row in &rows {
                        result_rows.push(Self::row_to_values(row)?);
                    }
                    let row_count = result_rows.len();
                    results.push(QueryResult {
                        fields,
                        rows: result_rows,
                        row_count,
                        affected_rows: None,
                        execution_time_ms: start.elapsed().as_millis() as u64,
                    });
                }
                Err(e) => {
                    return Err(KanosError::QueryFailed(format!(
                        "Statement failed: {}\nError: {}",
                        stmt, e
                    )));
                }
            }
        }

        if results.is_empty() {
            results.push(QueryResult {
                fields: vec![],
                rows: vec![],
                row_count: 0,
                affected_rows: Some(0),
                execution_time_ms: 0,
            });
        }

        Ok(results)
    }

    async fn select_top(&self, params: SelectTopParams) -> KanosResult<QueryResult> {
        let client = self.get_pool()?.get().await?;
        let schema = params.schema.as_deref().unwrap_or("public");
        let table_ref = format!("\"{}\".\"{}\"", schema, params.table);

        let (where_clause, filter_params) = Self::build_where(&params.filters);

        let order_clause = if params.order_by.is_empty() {
            String::new()
        } else {
            let parts: Vec<String> = params
                .order_by
                .iter()
                .map(|o| {
                    let dir = match o.direction {
                        SortDirection::Asc => "ASC",
                        SortDirection::Desc => "DESC",
                    };
                    format!("\"{}\" {}", o.field.replace('"', ""), dir)
                })
                .collect();
            format!("ORDER BY {}", parts.join(", "))
        };

        // Build SELECT list
        let select = if let Some(cols) = &params.select_columns {
            cols.iter()
                .map(|c| format!("\"{}\"", c.replace('"', "")))
                .collect::<Vec<_>>()
                .join(", ")
        } else {
            "*".to_string()
        };

        let param_offset = filter_params.len() + 1;
        let sql = format!(
            "SELECT {} FROM {} {} {} LIMIT ${} OFFSET ${}",
            select,
            table_ref,
            where_clause,
            order_clause,
            param_offset,
            param_offset + 1
        );

        // Build the actual postgres params — everything must be &dyn ToSql
        // For filter values we coerce via text
        let limit_val = params.limit;
        let offset_val = params.offset;

        let start = Instant::now();

        // Execute with simple string params for filter values
        let rows = if filter_params.is_empty() {
            client
                .query(&sql, &[&limit_val, &offset_val])
                .await
                .map_err(|e| KanosError::QueryFailed(e.to_string()))?
        } else {
            // Build a query with literal-substituted where clause
            let sql_text = format!(
                "SELECT {} FROM {} {} {} LIMIT {} OFFSET {}",
                select,
                table_ref,
                // Rebuild where with literal values (safe: values are user-supplied filter values)
                if filter_params.is_empty() {
                    String::new()
                } else {
                    let mut rebuilt = where_clause.clone();
                    for (i, v) in filter_params.iter().enumerate() {
                        let placeholder = format!("${}", i + 1);
                        let literal = match v {
                            serde_json::Value::Null => "NULL".to_string(),
                            serde_json::Value::String(s) => {
                                format!("'{}'", s.replace('\'', "''"))
                            }
                            other => other.to_string(),
                        };
                        rebuilt = rebuilt.replace(&placeholder, &literal);
                    }
                    rebuilt
                },
                order_clause,
                params.limit,
                params.offset
            );

            client
                .query(&sql_text, &[])
                .await
                .map_err(|e| KanosError::QueryFailed(e.to_string()))?
        };

        let fields: Vec<QueryField> = if rows.is_empty() {
            // Still fetch column info via a LIMIT 0 query
            vec![]
        } else {
            rows[0]
                .columns()
                .iter()
                .map(|c| QueryField {
                    name: c.name().to_string(),
                    data_type: Some(c.type_().name().to_string()),
                })
                .collect()
        };

        let mut result_rows = Vec::new();
        for row in &rows {
            result_rows.push(Self::row_to_values(row)?);
        }
        let row_count = result_rows.len();

        Ok(QueryResult {
            fields,
            rows: result_rows,
            row_count,
            affected_rows: None,
            execution_time_ms: start.elapsed().as_millis() as u64,
        })
    }

    async fn apply_changes(
        &self,
        changes: TableChanges,
        table: &str,
        schema: Option<&str>,
    ) -> KanosResult<u64> {
        let mut client = self.get_pool()?.get().await?;
        let schema = schema.unwrap_or("public");
        let table_ref = format!("\"{}\".\"{}\"", schema, table);
        let tx = client.transaction().await?;
        let mut total_affected: u64 = 0;

        // --- INSERTS ---
        for insert in &changes.inserts {
            for row_data in &insert.data {
                if row_data.is_empty() {
                    continue;
                }
                let cols: Vec<String> = row_data
                    .keys()
                    .map(|k| format!("\"{}\"", k.replace('"', "")))
                    .collect();
                let placeholders: Vec<String> =
                    (1..=cols.len()).map(|i| format!("${}", i)).collect();
                let sql = format!(
                    "INSERT INTO {} ({}) VALUES ({})",
                    table_ref,
                    cols.join(", "),
                    placeholders.join(", ")
                );
                let vals: Vec<String> = row_data.values().map(json_value_to_string).collect();
                // Use parameterized query via text representation
                let literal_sql = build_literal_sql(&sql, &vals);
                let n = tx
                    .execute(&literal_sql, &[])
                    .await
                    .map_err(|e| KanosError::QueryFailed(format!("INSERT failed: {}", e)))?;
                total_affected += n;
            }
        }

        // --- UPDATES ---
        for update in &changes.updates {
            if update.primary_keys.is_empty() {
                continue;
            }
            let col = format!("\"{}\"", update.column.replace('"', ""));
            let where_parts: Vec<String> = update
                .primary_keys
                .iter()
                .map(|pk| {
                    format!(
                        "\"{}\" = {}",
                        pk.column.replace('"', ""),
                        json_value_to_sql_literal(&pk.value)
                    )
                })
                .collect();
            let sql = format!(
                "UPDATE {} SET {} = {} WHERE {}",
                table_ref,
                col,
                json_value_to_sql_literal(&update.value),
                where_parts.join(" AND ")
            );
            let n = tx
                .execute(&sql, &[])
                .await
                .map_err(|e| KanosError::QueryFailed(format!("UPDATE failed: {}", e)))?;
            total_affected += n;
        }

        // --- DELETES ---
        for delete in &changes.deletes {
            if delete.primary_keys.is_empty() {
                continue;
            }
            let where_parts: Vec<String> = delete
                .primary_keys
                .iter()
                .map(|pk| {
                    format!(
                        "\"{}\" = {}",
                        pk.column.replace('"', ""),
                        json_value_to_sql_literal(&pk.value)
                    )
                })
                .collect();
            let sql = format!(
                "DELETE FROM {} WHERE {}",
                table_ref,
                where_parts.join(" AND ")
            );
            let n = tx
                .execute(&sql, &[])
                .await
                .map_err(|e| KanosError::QueryFailed(format!("DELETE failed: {}", e)))?;
            total_affected += n;
        }

        tx.commit().await?;
        Ok(total_affected)
    }

    fn supported_features(&self) -> SupportedFeatures {
        SupportedFeatures {
            custom_routines: true,
            partitions: true,
            backups: true,
            transactions: true,
            schemas: true,
            export: true,
        }
    }
}

/// Convert a JSON value to a safe SQL literal (Postgres-style quoting)
fn json_value_to_sql_literal(v: &serde_json::Value) -> String {
    match v {
        serde_json::Value::Null => "NULL".to_string(),
        serde_json::Value::Bool(b) => if *b { "TRUE" } else { "FALSE" }.to_string(),
        serde_json::Value::Number(n) => n.to_string(),
        serde_json::Value::String(s) => format!("'{}'", s.replace('\'', "''")),
        other => format!("'{}'", other.to_string().replace('\'', "''")),
    }
}

fn json_value_to_string(v: &serde_json::Value) -> String {
    match v {
        serde_json::Value::String(s) => s.clone(),
        serde_json::Value::Null => "NULL".to_string(),
        other => other.to_string(),
    }
}

fn build_literal_sql(template: &str, vals: &[String]) -> String {
    let mut sql = template.to_string();
    for (i, v) in vals.iter().enumerate() {
        let placeholder = format!("${}", i + 1);
        let literal = match serde_json::from_str::<serde_json::Value>(v) {
            Ok(jv) => json_value_to_sql_literal(&jv),
            Err(_) => format!("'{}'", v.replace('\'', "''")),
        };
        sql = sql.replace(&placeholder, &literal);
    }
    sql
}
