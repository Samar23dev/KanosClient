use async_trait::async_trait;
use redis::aio::ConnectionManager;
use redis::{cmd, AsyncCommands, Client as RedisClient};
use std::time::Instant;

use super::types::*;
use super::DatabaseDriver;
use crate::error::{KanosError, KanosResult};

pub struct RedisDriver {
    config: ConnectionConfig,
    conn: Option<ConnectionManager>,
}

impl RedisDriver {
    pub fn new(config: ConnectionConfig) -> Self {
        Self { config, conn: None }
    }

    fn get_conn(&mut self) -> KanosResult<&mut ConnectionManager> {
        self.conn
            .as_mut()
            .ok_or_else(|| KanosError::ConnectionFailed("Not connected".to_string()))
    }

    fn build_url(config: &ConnectionConfig) -> String {
        if let Some(url) = &config.connection_url {
            return url.clone();
        }
        let host = config.host.as_deref().unwrap_or("127.0.0.1");
        let port = config.port.unwrap_or(6379);
        let db = config.redis_db_index.unwrap_or(0);

        match &config.password {
            Some(pass) if !pass.is_empty() => {
                format!("redis://:{}@{}:{}/{}", pass, host, port, db)
            }
            _ => format!("redis://{}:{}/{}", host, port, db),
        }
    }

    /// Parse a Redis CLI-style command string into command + args
    fn parse_redis_command(input: &str) -> Option<(String, Vec<String>)> {
        let parts: Vec<String> = shell_split(input);
        if parts.is_empty() {
            return None;
        }
        let command = parts[0].to_uppercase();
        let args = parts[1..].to_vec();
        Some((command, args))
    }
}

/// Simple shell-style argument splitter (handles quoted strings)
fn shell_split(s: &str) -> Vec<String> {
    let mut result = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;
    let mut quote_char = '"';

    for ch in s.chars() {
        if in_quotes {
            if ch == quote_char {
                in_quotes = false;
            } else {
                current.push(ch);
            }
        } else if ch == '"' || ch == '\'' {
            in_quotes = true;
            quote_char = ch;
        } else if ch.is_whitespace() {
            if !current.is_empty() {
                result.push(current.clone());
                current.clear();
            }
        } else {
            current.push(ch);
        }
    }
    if !current.is_empty() {
        result.push(current);
    }
    result
}

/// Convert a redis::Value to serde_json::Value
fn redis_to_json(v: redis::Value) -> serde_json::Value {
    match v {
        redis::Value::Nil => serde_json::Value::Null,
        redis::Value::Int(i) => serde_json::json!(i),
        redis::Value::BulkString(b) => String::from_utf8(b)
            .map(serde_json::Value::String)
            .unwrap_or(serde_json::Value::Null),
        redis::Value::SimpleString(s) => serde_json::Value::String(s),
        redis::Value::Array(arr) => {
            serde_json::Value::Array(arr.into_iter().map(redis_to_json).collect())
        }
        redis::Value::Map(m) => {
            let mut map = serde_json::Map::new();
            for (k, v) in m {
                let key = match k {
                    redis::Value::BulkString(b) => String::from_utf8(b).unwrap_or_default(),
                    redis::Value::SimpleString(s) => s,
                    other => format!("{:?}", other),
                };
                map.insert(key, redis_to_json(v));
            }
            serde_json::Value::Object(map)
        }
        redis::Value::Boolean(b) => serde_json::Value::Bool(b),
        redis::Value::Double(d) => serde_json::Number::from_f64(d)
            .map(serde_json::Value::Number)
            .unwrap_or(serde_json::Value::Null),
        redis::Value::BigNumber(n) => serde_json::Value::String(n.to_string()),
        redis::Value::VerbatimString { text, .. } => serde_json::Value::String(text),
        redis::Value::Push { data, .. } => {
            serde_json::Value::Array(data.into_iter().map(redis_to_json).collect())
        }
        redis::Value::Okay => serde_json::Value::String("OK".to_string()),
        // Cover all remaining variants
        _ => serde_json::Value::String("[unsupported]".to_string()),
    }
}

#[async_trait]
impl DatabaseDriver for RedisDriver {
    async fn connect(&mut self) -> KanosResult<()> {
        let url = Self::build_url(&self.config);
        let client = RedisClient::open(url.as_str())
            .map_err(|e| KanosError::ConnectionFailed(e.to_string()))?;
        let conn = ConnectionManager::new(client)
            .await
            .map_err(|e| KanosError::ConnectionFailed(e.to_string()))?;
        self.conn = Some(conn);
        Ok(())
    }

    async fn disconnect(&mut self) -> KanosResult<()> {
        self.conn = None;
        Ok(())
    }

    async fn test_connection(&self) -> KanosResult<ServerInfo> {
        let url = Self::build_url(&self.config);
        let client = RedisClient::open(url.as_str())
            .map_err(|e| KanosError::ConnectionFailed(e.to_string()))?;
        let mut conn = client
            .get_multiplexed_async_connection()
            .await
            .map_err(|e| KanosError::ConnectionFailed(e.to_string()))?;

        // PING
        let pong: String = redis::cmd("PING")
            .query_async(&mut conn)
            .await
            .map_err(|e| KanosError::ConnectionFailed(e.to_string()))?;

        // Get version from INFO server
        let info: String = redis::cmd("INFO")
            .arg("server")
            .query_async(&mut conn)
            .await
            .unwrap_or_default();

        let version = info
            .lines()
            .find(|l| l.starts_with("redis_version:"))
            .and_then(|l| l.split(':').nth(1))
            .map(|v| format!("Redis {}", v.trim()))
            .unwrap_or_else(|| "Redis".to_string());

        Ok(ServerInfo {
            version_string: version,
            default_schema: None,
            connection_type: ConnectionType::Redis,
        })
    }

    async fn list_databases(&self) -> KanosResult<Vec<String>> {
        let url = Self::build_url(&self.config);
        let client = RedisClient::open(url.as_str())
            .map_err(|e| KanosError::ConnectionFailed(e.to_string()))?;
        let mut conn = client
            .get_multiplexed_async_connection()
            .await
            .map_err(|e| KanosError::ConnectionFailed(e.to_string()))?;

        let info: String = redis::cmd("INFO")
            .arg("keyspace")
            .query_async(&mut conn)
            .await
            .unwrap_or_default();

        // Parse "db0:keys=5,expires=0,avg_ttl=0" lines
        let dbs: Vec<String> = info
            .lines()
            .filter(|l| l.starts_with("db"))
            .filter_map(|l| l.split(':').next().map(|s| s.to_string()))
            .collect();

        if dbs.is_empty() {
            Ok(vec!["db0".to_string()])
        } else {
            Ok(dbs)
        }
    }

    async fn list_tables(
        &self,
        _database: Option<&str>,
        _schema: Option<&str>,
    ) -> KanosResult<Vec<TableOrView>> {
        // Return top-level key groups as "tables"
        let url = Self::build_url(&self.config);
        let client = RedisClient::open(url.as_str())
            .map_err(|e| KanosError::ConnectionFailed(e.to_string()))?;
        let mut conn = client
            .get_multiplexed_async_connection()
            .await
            .map_err(|e| KanosError::ConnectionFailed(e.to_string()))?;

        // SCAN for up to 200 keys
        let keys: Vec<String> = redis::cmd("SCAN")
            .arg("0")
            .arg("COUNT")
            .arg("200")
            .query_async::<(String, Vec<String>)>(&mut conn)
            .await
            .map(|(_, keys)| keys)
            .unwrap_or_default();

        // Group by prefix (before first ':')
        let mut groups: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
        for key in &keys {
            if let Some(prefix) = key.split(':').next() {
                groups.insert(prefix.to_string());
            } else {
                groups.insert(key.clone());
            }
        }

        Ok(groups
            .into_iter()
            .map(|name| TableOrView {
                schema: None,
                name,
                entity_type: EntityType::Table,
                row_count: None,
                engine: Some("Redis".to_string()),
            })
            .collect())
    }

    async fn list_views(&self, _schema: Option<&str>) -> KanosResult<Vec<TableOrView>> {
        Ok(vec![])
    }

    async fn list_columns(
        &self,
        key: &str,
        _schema: Option<&str>,
    ) -> KanosResult<Vec<TableColumn>> {
        // Return synthetic columns based on the key type
        Ok(vec![
            TableColumn {
                column_name: "key".to_string(),
                data_type: "string".to_string(),
                nullable: false,
                generated: false,
                has_default: false,
                default_value: None,
                ordinal_position: 0,
                schema_name: None,
                table_name: Some(key.to_string()),
                enum_values: None,
            },
            TableColumn {
                column_name: "value".to_string(),
                data_type: "string".to_string(),
                nullable: true,
                generated: false,
                has_default: false,
                default_value: None,
                ordinal_position: 1,
                schema_name: None,
                table_name: Some(key.to_string()),
                enum_values: None,
            },
        ])
    }

    async fn list_indexes(
        &self,
        _table: &str,
        _schema: Option<&str>,
    ) -> KanosResult<Vec<TableIndex>> {
        Ok(vec![])
    }

    async fn list_routines(&self, _schema: Option<&str>) -> KanosResult<Vec<Routine>> {
        Ok(vec![])
    }

    async fn get_primary_keys(
        &self,
        _table: &str,
        _schema: Option<&str>,
    ) -> KanosResult<Vec<String>> {
        Ok(vec!["key".to_string()])
    }

    async fn execute_query(&self, sql: &str) -> KanosResult<Vec<QueryResult>> {
        let url = Self::build_url(&self.config);
        let client = RedisClient::open(url.as_str())
            .map_err(|e| KanosError::ConnectionFailed(e.to_string()))?;
        let mut conn = client
            .get_multiplexed_async_connection()
            .await
            .map_err(|e| KanosError::ConnectionFailed(e.to_string()))?;

        let (command, args) = Self::parse_redis_command(sql.trim())
            .ok_or_else(|| KanosError::ParseError("Empty command".to_string()))?;

        let start = Instant::now();
        let mut redis_cmd = redis::cmd(&command);
        for arg in &args {
            redis_cmd.arg(arg);
        }

        let result: redis::Value = redis_cmd
            .query_async(&mut conn)
            .await
            .map_err(|e| KanosError::QueryFailed(e.to_string()))?;

        let json_result = redis_to_json(result);

        // Format result as a QueryResult with a single "result" column
        let row = vec![json_result];
        let elapsed = start.elapsed().as_millis() as u64;

        Ok(vec![QueryResult {
            fields: vec![QueryField {
                name: "result".to_string(),
                data_type: Some("mixed".to_string()),
            }],
            rows: vec![row],
            row_count: 1,
            affected_rows: None,
            execution_time_ms: elapsed,
        }])
    }

    async fn select_top(&self, params: SelectTopParams) -> KanosResult<QueryResult> {
        // For Redis: SCAN with MATCH pattern for the key group
        let url = Self::build_url(&self.config);
        let client = RedisClient::open(url.as_str())
            .map_err(|e| KanosError::ConnectionFailed(e.to_string()))?;
        let mut conn = client
            .get_multiplexed_async_connection()
            .await
            .map_err(|e| KanosError::ConnectionFailed(e.to_string()))?;

        let pattern = format!("{}*", params.table);
        let (_, keys): (String, Vec<String>) = redis::cmd("SCAN")
            .arg("0")
            .arg("MATCH")
            .arg(&pattern)
            .arg("COUNT")
            .arg(params.limit.to_string())
            .query_async(&mut conn)
            .await
            .map_err(|e| KanosError::QueryFailed(e.to_string()))?;

        let mut rows = Vec::new();
        for key in &keys {
            let val: redis::Value = redis::cmd("GET")
                .arg(key)
                .query_async(&mut conn)
                .await
                .unwrap_or(redis::Value::Nil);
            rows.push(vec![
                serde_json::Value::String(key.clone()),
                redis_to_json(val),
            ]);
        }

        let row_count = rows.len();
        Ok(QueryResult {
            fields: vec![
                QueryField {
                    name: "key".to_string(),
                    data_type: Some("string".to_string()),
                },
                QueryField {
                    name: "value".to_string(),
                    data_type: Some("string".to_string()),
                },
            ],
            rows,
            row_count,
            affected_rows: None,
            execution_time_ms: 0,
        })
    }

    async fn apply_changes(
        &self,
        changes: TableChanges,
        _table: &str,
        _schema: Option<&str>,
    ) -> KanosResult<u64> {
        let url = Self::build_url(&self.config);
        let client = RedisClient::open(url.as_str())
            .map_err(|e| KanosError::ConnectionFailed(e.to_string()))?;
        let mut conn = client
            .get_multiplexed_async_connection()
            .await
            .map_err(|e| KanosError::ConnectionFailed(e.to_string()))?;

        let mut total: u64 = 0;

        for insert in &changes.inserts {
            for row_data in &insert.data {
                if let (Some(k), Some(v)) = (row_data.get("key"), row_data.get("value")) {
                    let key_str = match k {
                        serde_json::Value::String(s) => s.clone(),
                        other => other.to_string(),
                    };
                    let val_str = match v {
                        serde_json::Value::String(s) => s.clone(),
                        other => other.to_string(),
                    };
                    let _: () = redis::cmd("SET")
                        .arg(&key_str)
                        .arg(&val_str)
                        .query_async(&mut conn)
                        .await
                        .map_err(|e| KanosError::QueryFailed(e.to_string()))?;
                    total += 1;
                }
            }
        }

        for update in &changes.updates {
            for pk in &update.primary_keys {
                if pk.column == "key" {
                    let key_str = match &pk.value {
                        serde_json::Value::String(s) => s.clone(),
                        other => other.to_string(),
                    };
                    let val_str = match &update.value {
                        serde_json::Value::String(s) => s.clone(),
                        other => update.value.to_string(),
                    };
                    let _: () = redis::cmd("SET")
                        .arg(&key_str)
                        .arg(&val_str)
                        .query_async(&mut conn)
                        .await
                        .map_err(|e| KanosError::QueryFailed(e.to_string()))?;
                    total += 1;
                }
            }
        }

        for delete in &changes.deletes {
            for pk in &delete.primary_keys {
                if pk.column == "key" {
                    let key_str = match &pk.value {
                        serde_json::Value::String(s) => s.clone(),
                        other => other.to_string(),
                    };
                    let _: i64 = redis::cmd("DEL")
                        .arg(&key_str)
                        .query_async(&mut conn)
                        .await
                        .map_err(|e| KanosError::QueryFailed(e.to_string()))?;
                    total += 1;
                }
            }
        }

        Ok(total)
    }

    fn supported_features(&self) -> SupportedFeatures {
        SupportedFeatures {
            custom_routines: false,
            partitions: false,
            backups: false,
            transactions: false,
            schemas: false,
            export: true,
        }
    }
}
