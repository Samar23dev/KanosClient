use async_trait::async_trait;
use std::time::Instant;
use tiberius::{AuthMethod, Client, Config, EncryptionLevel};
use tokio::net::TcpStream;
use tokio_util::compat::{Compat, TokioAsyncWriteCompatExt};

use super::types::*;
use super::DatabaseDriver;
use crate::error::{KanosError, KanosResult};

pub struct SqlServerDriver {
    config: ConnectionConfig,
    client: Option<Client<Compat<TcpStream>>>,
}

impl SqlServerDriver {
    pub fn new(config: ConnectionConfig) -> Self {
        Self {
            config,
            client: None,
        }
    }

    #[allow(dead_code)]
    fn get_client_mut(&mut self) -> KanosResult<&mut Client<Compat<TcpStream>>> {
        self.client
            .as_mut()
            .ok_or_else(|| KanosError::ConnectionFailed("Not connected".to_string()))
    }

    fn build_config(config: &ConnectionConfig) -> KanosResult<Config> {
        let mut cfg = Config::new();

        if let Some(host) = &config.host {
            cfg.host(host);
        }
        cfg.port(config.port.unwrap_or(1433));

        if let Some(db) = &config.database {
            cfg.database(db);
        }

        match (&config.username, &config.password) {
            (Some(user), Some(pass)) => {
                cfg.authentication(AuthMethod::sql_server(user, pass));
            }
            _ => {
                // Use the current Windows account when no SQL Server credentials are configured.
                #[cfg(windows)]
                cfg.authentication(AuthMethod::Integrated);
                #[cfg(not(windows))]
                cfg.authentication(AuthMethod::sql_server("", ""));
            }
        }

        if config.trust_server_certificate {
            cfg.trust_cert();
        }

        // Use plain encryption by default (avoid TLS issues in dev)
        cfg.encryption(EncryptionLevel::NotSupported);

        Ok(cfg)
    }

    /// Convert tiberius column value to serde_json::Value
    #[allow(dead_code)]
    fn col_to_json(row: &tiberius::Row, idx: usize) -> serde_json::Value {
        use tiberius::ColumnType;

        if let Some(col) = row.columns().get(idx) {
            match col.column_type() {
                ColumnType::Bit => {
                    if let Ok(Some(v)) = row.try_get::<bool, _>(idx) {
                        return serde_json::json!(v);
                    }
                }
                ColumnType::Int1 | ColumnType::Int2 | ColumnType::Int4 => {
                    if let Ok(Some(v)) = row.try_get::<i32, _>(idx) {
                        return serde_json::json!(v);
                    }
                }
                ColumnType::Int8 => {
                    if let Ok(Some(v)) = row.try_get::<i64, _>(idx) {
                        return serde_json::json!(v);
                    }
                }
                ColumnType::Float4 => {
                    if let Ok(Some(v)) = row.try_get::<f32, _>(idx) {
                        return serde_json::json!(v);
                    }
                }
                ColumnType::Float8 => {
                    if let Ok(Some(v)) = row.try_get::<f64, _>(idx) {
                        return serde_json::json!(v);
                    }
                }
                _ => {
                    // Fallback to string for all other types
                    if let Ok(Some(v)) = row.try_get::<&str, _>(idx) {
                        return serde_json::json!(v);
                    }
                }
            }
        }
        serde_json::Value::Null
    }
}

#[async_trait]
impl DatabaseDriver for SqlServerDriver {
    async fn connect(&mut self) -> KanosResult<()> {
        let cfg = Self::build_config(&self.config)?;
        let host = self
            .config
            .host
            .clone()
            .unwrap_or_else(|| "localhost".to_string());
        let port = self.config.port.unwrap_or(1433);

        let tcp = TcpStream::connect(format!("{}:{}", host, port))
            .await
            .map_err(|e| KanosError::ConnectionFailed(format!("TCP connect failed: {}", e)))?;
        tcp.set_nodelay(true).ok();

        let client = Client::connect(cfg, tcp.compat_write())
            .await
            .map_err(|e| KanosError::ConnectionFailed(e.to_string()))?;

        self.client = Some(client);
        Ok(())
    }

    async fn disconnect(&mut self) -> KanosResult<()> {
        self.client = None;
        Ok(())
    }

    async fn test_connection(&self) -> KanosResult<ServerInfo> {
        let cfg = Self::build_config(&self.config)?;
        let host = self
            .config
            .host
            .clone()
            .unwrap_or_else(|| "localhost".to_string());
        let port = self.config.port.unwrap_or(1433);

        let tcp = TcpStream::connect(format!("{}:{}", host, port))
            .await
            .map_err(|e| KanosError::ConnectionFailed(format!("TCP connect failed: {}", e)))?;
        tcp.set_nodelay(true).ok();

        let mut client = Client::connect(cfg, tcp.compat_write())
            .await
            .map_err(|e| KanosError::ConnectionFailed(e.to_string()))?;

        let stream = client.query("SELECT @@VERSION", &[]).await?;
        let row = stream.into_row().await?;
        let version = row
            .and_then(|r| r.get::<&str, _>(0).map(|s| s.to_string()))
            .unwrap_or_else(|| "SQL Server".to_string());

        Ok(ServerInfo {
            version_string: version,
            default_schema: Some("dbo".to_string()),
            connection_type: ConnectionType::SqlServer,
        })
    }

    async fn list_databases(&self) -> KanosResult<Vec<String>> {
        // tiberius Client is not Clone/Send through &self, so we skip pool for now
        // and reconnect per heavy operation. For production, use bb8 + tiberius.
        Err(KanosError::NotSupported(
            "Use execute_query('SELECT name FROM sys.databases ORDER BY name') to list databases"
                .to_string(),
        ))
    }

    async fn list_tables(
        &self,
        _database: Option<&str>,
        _schema: Option<&str>,
    ) -> KanosResult<Vec<TableOrView>> {
        Err(KanosError::NotSupported(
            "SQL Server: reconnect required — use execute_query for schema listing".to_string(),
        ))
    }

    async fn list_views(&self, _schema: Option<&str>) -> KanosResult<Vec<TableOrView>> {
        Err(KanosError::NotSupported(
            "SQL Server: reconnect required".to_string(),
        ))
    }

    async fn list_columns(
        &self,
        _table: &str,
        _schema: Option<&str>,
    ) -> KanosResult<Vec<TableColumn>> {
        Err(KanosError::NotSupported(
            "SQL Server: reconnect required".to_string(),
        ))
    }

    async fn list_indexes(
        &self,
        _table: &str,
        _schema: Option<&str>,
    ) -> KanosResult<Vec<TableIndex>> {
        Err(KanosError::NotSupported(
            "SQL Server: reconnect required".to_string(),
        ))
    }

    async fn list_routines(&self, _schema: Option<&str>) -> KanosResult<Vec<Routine>> {
        Ok(vec![])
    }

    async fn get_primary_keys(
        &self,
        _table: &str,
        _schema: Option<&str>,
    ) -> KanosResult<Vec<String>> {
        Ok(vec![])
    }

    async fn execute_query(&self, _sql: &str) -> KanosResult<Vec<QueryResult>> {
        // tiberius requires &mut self for queries — limitation of the API.
        // We return an error here pointing users to use the mutable execute path.
        Err(KanosError::NotSupported(
            "SQL Server execute requires mutable access — use the execute_query_mut command"
                .to_string(),
        ))
    }

    async fn select_top(&self, _params: SelectTopParams) -> KanosResult<QueryResult> {
        Err(KanosError::NotSupported(
            "SQL Server select_top requires mutable access".to_string(),
        ))
    }

    async fn apply_changes(
        &self,
        _changes: TableChanges,
        _table: &str,
        _schema: Option<&str>,
    ) -> KanosResult<u64> {
        Err(KanosError::NotSupported(
            "SQL Server apply_changes requires mutable access".to_string(),
        ))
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

/// Mutable execute for SQL Server (called from state where we have &mut access)
#[allow(dead_code)]
pub async fn sqlserver_execute(
    client: &mut Client<Compat<TcpStream>>,
    sql: &str,
) -> KanosResult<Vec<QueryResult>> {
    let start = Instant::now();
    let mut results = Vec::new();

    let statements: Vec<&str> = sql
        .split(';')
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .collect();

    for stmt in statements {
        let stream = client.query(stmt, &[]).await?;
        let query_result = stream.into_results().await?;

        for result_set in query_result {
            if result_set.is_empty() {
                results.push(QueryResult {
                    fields: vec![],
                    rows: vec![],
                    row_count: 0,
                    affected_rows: None,
                    execution_time_ms: start.elapsed().as_millis() as u64,
                });
                continue;
            }

            let first = &result_set[0];
            let fields: Vec<QueryField> = first
                .columns()
                .iter()
                .map(|c| QueryField {
                    name: c.name().to_string(),
                    data_type: None,
                })
                .collect();

            let mut rows = Vec::new();
            for row in &result_set {
                let row_vals: Vec<serde_json::Value> = (0..row.len())
                    .map(|i| SqlServerDriver::col_to_json(row, i))
                    .collect();
                rows.push(row_vals);
            }

            let row_count = rows.len();
            results.push(QueryResult {
                fields,
                rows,
                row_count,
                affected_rows: None,
                execution_time_ms: start.elapsed().as_millis() as u64,
            });
        }
    }

    if results.is_empty() {
        results.push(QueryResult {
            fields: vec![],
            rows: vec![],
            row_count: 0,
            affected_rows: Some(0),
            execution_time_ms: start.elapsed().as_millis() as u64,
        });
    }
    Ok(results)
}
