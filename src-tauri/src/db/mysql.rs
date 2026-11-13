use async_trait::async_trait;
use sqlx::mysql::{MySqlConnectOptions, MySqlPool, MySqlPoolOptions, MySqlRow};
use sqlx::{Column, Row, TypeInfo};
use std::time::Instant;

use super::types::*;
use super::DatabaseDriver;
use crate::error::{KanosError, KanosResult};

pub struct MysqlDriver {
    config: ConnectionConfig,
    pool: Option<MySqlPool>,
    is_mariadb: bool,
}

impl MysqlDriver {
    pub fn new(config: ConnectionConfig) -> Self {
        Self {
            config,
            pool: None,
            is_mariadb: false,
        }
    }

    fn get_pool(&self) -> KanosResult<&MySqlPool> {
        self.pool
            .as_ref()
            .ok_or_else(|| KanosError::ConnectionFailed("Not connected".to_string()))
    }

    fn build_connect_opts(config: &ConnectionConfig) -> KanosResult<MySqlConnectOptions> {
        let mut opts = MySqlConnectOptions::new();

        if let Some(host) = &config.host {
            opts = opts.host(host);
        }
        if let Some(port) = config.port {
            opts = opts.port(port);
        }
        if let Some(user) = &config.username {
            opts = opts.username(user);
        }
        if let Some(pass) = &config.password {
            opts = opts.password(pass);
        }
        if let Some(db) = &config.database {
            opts = opts.database(db);
        }

        Ok(opts)
    }

    /// Map a MySqlRow to Vec<serde_json::Value>
    fn row_to_values(row: &MySqlRow) -> KanosResult<Vec<serde_json::Value>> {
        let mut values = Vec::with_capacity(row.len());
        for col in row.columns() {
            let type_name = col.type_info().name().to_lowercase();
            let val: serde_json::Value = mysql_col_to_json(row, col.ordinal(), &type_name);
            values.push(val);
        }
        Ok(values)
    }
}

fn mysql_col_to_json(row: &MySqlRow, idx: usize, type_name: &str) -> serde_json::Value {
    use serde_json::Value;

    match type_name {
        t if t.contains("tinyint(1)") || t == "boolean" || t == "bool" => {
            if let Ok(v) = row.try_get::<Option<bool>, _>(idx) {
                v.map(Value::Bool).unwrap_or(Value::Null)
            } else {
                Value::Null
            }
        }
        t if t.contains("int") || t.contains("year") => {
            if let Ok(v) = row.try_get::<Option<i64>, _>(idx) {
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
        t if t.contains("float")
            || t.contains("double")
            || t.contains("decimal")
            || t.contains("numeric") =>
        {
            if let Ok(v) = row.try_get::<Option<f64>, _>(idx) {
                v.and_then(|n| serde_json::Number::from_f64(n).map(Value::Number))
                    .unwrap_or(Value::Null)
            } else {
                Value::Null
            }
        }
        t if t.contains("blob") || t.contains("binary") || t.contains("varbinary") => {
            if let Ok(v) = row.try_get::<Option<Vec<u8>>, _>(idx) {
                v.map(|b| serde_json::json!({ "$kanos_type": "blob", "hex": hex::encode(b) }))
                    .unwrap_or(Value::Null)
            } else {
                Value::Null
            }
        }
        t if t.contains("json") => {
            if let Ok(v) = row.try_get::<Option<serde_json::Value>, _>(idx) {
                v.unwrap_or(Value::Null)
            } else {
                Value::Null
            }
        }
        _ => {
            if let Ok(v) = row.try_get::<Option<String>, _>(idx) {
                v.map(Value::String).unwrap_or(Value::Null)
            } else {
                Value::Null
            }
        }
    }
}

#[async_trait]
impl DatabaseDriver for MysqlDriver {
    async fn connect(&mut self) -> KanosResult<()> {
        let opts = Self::build_connect_opts(&self.config)?;
        let pool = MySqlPoolOptions::new()
            .max_connections(5)
            .connect_with(opts)
            .await
            .map_err(|e| KanosError::ConnectionFailed(e.to_string()))?;

        // Detect MariaDB
        let row: (String,) = sqlx::query_as("SELECT VERSION()")
            .fetch_one(&pool)
            .await
            .map_err(|e| KanosError::ConnectionFailed(e.to_string()))?;
        self.is_mariadb = row.0.to_lowercase().contains("mariadb");

        self.pool = Some(pool);
        Ok(())
    }

    async fn disconnect(&mut self) -> KanosResult<()> {
        if let Some(pool) = self.pool.take() {
            pool.close().await;
        }
        Ok(())
    }

    async fn test_connection(&self) -> KanosResult<ServerInfo> {
        let opts = Self::build_connect_opts(&self.config)?;
        let pool = MySqlPoolOptions::new()
            .max_connections(1)
            .connect_with(opts)
            .await
            .map_err(|e| KanosError::ConnectionFailed(e.to_string()))?;

        let row: (String,) = sqlx::query_as("SELECT VERSION()")
            .fetch_one(&pool)
            .await
            .map_err(|e| KanosError::ConnectionFailed(e.to_string()))?;

        let conn_type = if row.0.to_lowercase().contains("mariadb") {
            ConnectionType::Mariadb
        } else {
            ConnectionType::Mysql
        };

        Ok(ServerInfo {
            version_string: row.0,
            default_schema: self.config.database.clone(),
            connection_type: conn_type,
        })
    }

    async fn list_databases(&self) -> KanosResult<Vec<String>> {
        let pool = self.get_pool()?;
        let rows: Vec<(String,)> = sqlx::query_as("SHOW DATABASES").fetch_all(pool).await?;
        Ok(rows.into_iter().map(|(db,)| db).collect())
    }

    async fn list_tables(
        &self,
        database: Option<&str>,
        _schema: Option<&str>,
    ) -> KanosResult<Vec<TableOrView>> {
        let pool = self.get_pool()?;
        let db = database
            .or(self.config.database.as_deref())
            .ok_or_else(|| KanosError::NotFound("No database selected".to_string()))?;

        let rows: Vec<(String, String)> = sqlx::query_as(
            "SELECT TABLE_NAME, TABLE_TYPE \
             FROM information_schema.TABLES \
             WHERE TABLE_SCHEMA = ? AND TABLE_TYPE = 'BASE TABLE' \
             ORDER BY TABLE_NAME",
        )
        .bind(db)
        .fetch_all(pool)
        .await?;

        Ok(rows
            .into_iter()
            .map(|(name, _)| TableOrView {
                schema: Some(db.to_string()),
                name,
                entity_type: EntityType::Table,
                row_count: None,
                engine: None,
            })
            .collect())
    }

    async fn list_views(&self, schema: Option<&str>) -> KanosResult<Vec<TableOrView>> {
        let pool = self.get_pool()?;
        let db = schema
            .or(self.config.database.as_deref())
            .ok_or_else(|| KanosError::NotFound("No database selected".to_string()))?;

        let rows: Vec<(String,)> = sqlx::query_as(
            "SELECT TABLE_NAME \
             FROM information_schema.TABLES \
             WHERE TABLE_SCHEMA = ? AND TABLE_TYPE = 'VIEW' \
             ORDER BY TABLE_NAME",
        )
        .bind(db)
        .fetch_all(pool)
        .await?;

        Ok(rows
            .into_iter()
            .map(|(name,)| TableOrView {
                schema: Some(db.to_string()),
                name,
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
        let pool = self.get_pool()?;
        let db = schema
            .or(self.config.database.as_deref())
            .ok_or_else(|| KanosError::NotFound("No database selected".to_string()))?;

        let rows: Vec<(String, String, String, Option<String>, i32)> = sqlx::query_as(
            "SELECT COLUMN_NAME, DATA_TYPE, IS_NULLABLE, COLUMN_DEFAULT, ORDINAL_POSITION \
             FROM information_schema.COLUMNS \
             WHERE TABLE_SCHEMA = ? AND TABLE_NAME = ? \
             ORDER BY ORDINAL_POSITION",
        )
        .bind(db)
        .bind(table)
        .fetch_all(pool)
        .await?;

        Ok(rows
            .into_iter()
            .map(
                |(col_name, data_type, nullable, default, pos)| TableColumn {
                    column_name: col_name,
                    data_type,
                    nullable: nullable == "YES",
                    generated: false,
                    has_default: default.is_some(),
                    default_value: default,
                    ordinal_position: pos,
                    schema_name: Some(db.to_string()),
                    table_name: Some(table.to_string()),
                    enum_values: None,
                },
            )
            .collect())
    }

    async fn list_indexes(
        &self,
        table: &str,
        schema: Option<&str>,
    ) -> KanosResult<Vec<TableIndex>> {
        let pool = self.get_pool()?;
        let db = schema
            .or(self.config.database.as_deref())
            .ok_or_else(|| KanosError::NotFound("No database selected".to_string()))?;

        let sql = format!(
            "SHOW INDEX FROM `{}`.`{}`",
            db.replace('`', ""),
            table.replace('`', "")
        );
        let rows = sqlx::query(&sql).fetch_all(pool).await?;

        let mut index_map: std::collections::BTreeMap<String, TableIndex> =
            std::collections::BTreeMap::new();

        for row in &rows {
            let key_name: String = row.try_get("Key_name").unwrap_or_default();
            let col_name: String = row.try_get("Column_name").unwrap_or_default();
            let non_unique: i8 = row.try_get("Non_unique").unwrap_or(1);
            let seq_in_idx: i32 = row.try_get::<i32, _>("Seq_in_index").unwrap_or(0);
            let is_primary = key_name == "PRIMARY";

            index_map
                .entry(key_name.clone())
                .or_insert_with(|| TableIndex {
                    name: key_name,
                    table: table.to_string(),
                    schema: Some(db.to_string()),
                    columns: vec![],
                    unique: non_unique == 0,
                    primary: is_primary,
                })
                .columns
                .push(IndexColumn {
                    name: col_name,
                    ordinal_position: seq_in_idx,
                });
        }
        Ok(index_map.into_values().collect())
    }

    async fn list_routines(&self, schema: Option<&str>) -> KanosResult<Vec<Routine>> {
        let pool = self.get_pool()?;
        let db = schema
            .or(self.config.database.as_deref())
            .ok_or_else(|| KanosError::NotFound("No database selected".to_string()))?;

        let rows: Vec<(String, String, Option<String>)> = sqlx::query_as(
            "SELECT ROUTINE_NAME, ROUTINE_TYPE, DATA_TYPE \
             FROM information_schema.ROUTINES \
             WHERE ROUTINE_SCHEMA = ? \
             ORDER BY ROUTINE_NAME",
        )
        .bind(db)
        .fetch_all(pool)
        .await?;

        Ok(rows
            .into_iter()
            .map(|(name, rtype, ret_type)| Routine {
                name,
                schema: Some(db.to_string()),
                routine_type: if rtype == "PROCEDURE" {
                    RoutineType::Procedure
                } else {
                    RoutineType::Function
                },
                return_type: ret_type,
            })
            .collect())
    }

    async fn get_primary_keys(
        &self,
        table: &str,
        schema: Option<&str>,
    ) -> KanosResult<Vec<String>> {
        let pool = self.get_pool()?;
        let db = schema
            .or(self.config.database.as_deref())
            .ok_or_else(|| KanosError::NotFound("No database selected".to_string()))?;

        let rows: Vec<(String,)> = sqlx::query_as(
            "SELECT COLUMN_NAME \
             FROM information_schema.KEY_COLUMN_USAGE \
             WHERE TABLE_SCHEMA = ? AND TABLE_NAME = ? AND CONSTRAINT_NAME = 'PRIMARY' \
             ORDER BY ORDINAL_POSITION",
        )
        .bind(db)
        .bind(table)
        .fetch_all(pool)
        .await?;

        Ok(rows.into_iter().map(|(c,)| c).collect())
    }

    async fn list_relations(
        &self,
        table: &str,
        schema: Option<&str>,
    ) -> KanosResult<Vec<TableRelation>> {
        let pool = self.get_pool()?;
        let db = schema
            .or(self.config.database.as_deref())
            .ok_or_else(|| KanosError::NotFound("No database selected".to_string()))?;

        let rows = sqlx::query(
            "SELECT \
                CONSTRAINT_NAME, \
                TABLE_NAME, \
                COLUMN_NAME, \
                REFERENCED_TABLE_NAME, \
                REFERENCED_COLUMN_NAME \
             FROM information_schema.KEY_COLUMN_USAGE \
             WHERE TABLE_SCHEMA = ? \
               AND TABLE_NAME = ? \
               AND REFERENCED_TABLE_NAME IS NOT NULL \
             ORDER BY CONSTRAINT_NAME, ORDINAL_POSITION",
        )
        .bind(db)
        .bind(table)
        .fetch_all(pool)
        .await?;

        let mut relations = Vec::new();
        for r in rows {
            let constraint: Option<String> = r.try_get(0).ok();
            let from_table: String = r.try_get(1).unwrap_or_else(|_| table.to_string());
            let from_column: String = r.try_get(2).unwrap_or_default();
            let to_table: String = r.try_get(3).unwrap_or_default();
            let to_column: String = r.try_get(4).unwrap_or_default();

            relations.push(TableRelation {
                constraint_name: constraint,
                from_table,
                from_column,
                to_table,
                to_column,
                schema: Some(db.to_string()),
            });
        }

        Ok(relations)
    }

    async fn execute_query(&self, sql: &str) -> KanosResult<Vec<QueryResult>> {
        let pool = self.get_pool()?;
        let start = Instant::now();

        let statements: Vec<&str> = sql
            .split(';')
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .collect();

        let mut results = Vec::new();
        for stmt in statements {
            let rows = sqlx::query(stmt)
                .fetch_all(pool)
                .await
                .map_err(|e| KanosError::QueryFailed(format!("{}: {}", stmt, e)))?;

            let fields: Vec<QueryField> = if rows.is_empty() {
                vec![]
            } else {
                rows[0]
                    .columns()
                    .iter()
                    .map(|c| QueryField {
                        name: c.name().to_string(),
                        data_type: Some(c.type_info().name().to_string()),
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
        let pool = self.get_pool()?;
        let db = params
            .schema
            .as_deref()
            .or(self.config.database.as_deref())
            .ok_or_else(|| KanosError::NotFound("No database selected".to_string()))?;

        let table_ref = format!(
            "`{}`.`{}`",
            db.replace('`', ""),
            params.table.replace('`', "")
        );

        let where_clause = if params.filters.is_empty() {
            String::new()
        } else {
            let parts: Vec<String> = params
                .filters
                .iter()
                .map(|f| {
                    let col = format!("`{}`", f.field.replace('`', ""));
                    match f.operator {
                        FilterOperator::IsNull => format!("{} IS NULL", col),
                        FilterOperator::IsNotNull => format!("{} IS NOT NULL", col),
                        _ => {
                            let val = f
                                .value
                                .as_ref()
                                .map(|v| match v {
                                    serde_json::Value::String(s) => {
                                        format!("'{}'", s.replace('\'', "\\'"))
                                    }
                                    other => other.to_string(),
                                })
                                .unwrap_or("NULL".to_string());
                            format!("{} {} {}", col, f.operator.to_sql(), val)
                        }
                    }
                })
                .collect();
            format!("WHERE {}", parts.join(" AND "))
        };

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
                    format!("`{}` {}", o.field.replace('`', ""), dir)
                })
                .collect();
            format!("ORDER BY {}", parts.join(", "))
        };

        let sql = format!(
            "SELECT * FROM {} {} {} LIMIT {} OFFSET {}",
            table_ref, where_clause, order_clause, params.limit, params.offset
        );

        let start = Instant::now();
        let rows = sqlx::query(&sql)
            .fetch_all(pool)
            .await
            .map_err(|e| KanosError::QueryFailed(e.to_string()))?;

        let fields: Vec<QueryField> = if rows.is_empty() {
            vec![]
        } else {
            rows[0]
                .columns()
                .iter()
                .map(|c| QueryField {
                    name: c.name().to_string(),
                    data_type: Some(c.type_info().name().to_string()),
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
        let pool = self.get_pool()?;
        let db = schema
            .or(self.config.database.as_deref())
            .ok_or_else(|| KanosError::NotFound("No database selected".to_string()))?;
        let table_ref = format!("`{}`.`{}`", db.replace('`', ""), table.replace('`', ""));

        let mut tx = pool.begin().await?;
        let mut total_affected: u64 = 0;

        for insert in &changes.inserts {
            for row_data in &insert.data {
                if row_data.is_empty() {
                    continue;
                }
                let cols: Vec<String> = row_data
                    .keys()
                    .map(|k| format!("`{}`", k.replace('`', "")))
                    .collect();
                let vals: Vec<String> = row_data.values().map(json_to_mysql_literal).collect();
                let sql = format!(
                    "INSERT INTO {} ({}) VALUES ({})",
                    table_ref,
                    cols.join(", "),
                    vals.join(", ")
                );
                let res = sqlx::query(&sql)
                    .execute(&mut *tx)
                    .await
                    .map_err(|e| KanosError::QueryFailed(format!("INSERT: {}", e)))?;
                total_affected += res.rows_affected();
            }
        }

        for update in &changes.updates {
            if update.primary_keys.is_empty() {
                continue;
            }
            let col = format!("`{}`", update.column.replace('`', ""));
            let val = json_to_mysql_literal(&update.value);
            let where_parts: Vec<String> = update
                .primary_keys
                .iter()
                .map(|pk| {
                    format!(
                        "`{}` = {}",
                        pk.column.replace('`', ""),
                        json_to_mysql_literal(&pk.value)
                    )
                })
                .collect();
            let sql = format!(
                "UPDATE {} SET {} = {} WHERE {}",
                table_ref,
                col,
                val,
                where_parts.join(" AND ")
            );
            let res = sqlx::query(&sql)
                .execute(&mut *tx)
                .await
                .map_err(|e| KanosError::QueryFailed(format!("UPDATE: {}", e)))?;
            total_affected += res.rows_affected();
        }

        for delete in &changes.deletes {
            if delete.primary_keys.is_empty() {
                continue;
            }
            let where_parts: Vec<String> = delete
                .primary_keys
                .iter()
                .map(|pk| {
                    format!(
                        "`{}` = {}",
                        pk.column.replace('`', ""),
                        json_to_mysql_literal(&pk.value)
                    )
                })
                .collect();
            let sql = format!(
                "DELETE FROM {} WHERE {}",
                table_ref,
                where_parts.join(" AND ")
            );
            let res = sqlx::query(&sql)
                .execute(&mut *tx)
                .await
                .map_err(|e| KanosError::QueryFailed(format!("DELETE: {}", e)))?;
            total_affected += res.rows_affected();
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

fn json_to_mysql_literal(v: &serde_json::Value) -> String {
    match v {
        serde_json::Value::Null => "NULL".to_string(),
        serde_json::Value::Bool(b) => if *b { "1" } else { "0" }.to_string(),
        serde_json::Value::Number(n) => n.to_string(),
        serde_json::Value::String(s) => format!("'{}'", s.replace('\'', "\\'")),
        other => format!("'{}'", other.to_string().replace('\'', "\\'")),
    }
}

// Needed by hex encoding for binary blobs
mod hex {
    pub fn encode(bytes: Vec<u8>) -> String {
        bytes.iter().map(|b| format!("{:02x}", b)).collect()
    }
}
