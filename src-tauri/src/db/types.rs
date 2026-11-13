/// Core data types for KanosClient.
/// All types derive Serialize + Deserialize so they can cross the Tauri IPC boundary.
/// Ported from Beekeeper Studio's models.ts and types.ts.
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

// ---------------------------------------------------------------------------
// Connection configuration
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum ConnectionType {
    Postgres,
    Mysql,
    Mariadb,
    Sqlite,
    SqlServer,
    Redis,
    Mongodb,
}

impl std::fmt::Display for ConnectionType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ConnectionType::Postgres => write!(f, "PostgreSQL"),
            ConnectionType::Mysql => write!(f, "MySQL"),
            ConnectionType::Mariadb => write!(f, "MariaDB"),
            ConnectionType::Sqlite => write!(f, "SQLite"),
            ConnectionType::SqlServer => write!(f, "SQL Server"),
            ConnectionType::Redis => write!(f, "Redis"),
            ConnectionType::Mongodb => write!(f, "MongoDB"),
        }
    }
}

/// SSH tunnel configuration — mirrors Beekeeper's IDbConnectionServerSSHConfig
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SshConfig {
    pub host: Option<String>,
    pub port: Option<u16>,
    pub username: Option<String>,
    pub password: Option<String>,
    /// Path to private key file
    pub private_key: Option<String>,
    pub passphrase: Option<String>,
    /// Ordered list of identity files to try
    pub identity_files: Vec<String>,
    pub identities_only: bool,
    pub use_agent: bool,
    pub keepalive_interval: Option<u64>,
    // Bastion/jump host fields
    pub bastion_host: Option<String>,
    pub bastion_port: Option<u16>,
    pub bastion_user: Option<String>,
    pub bastion_password: Option<String>,
    pub bastion_private_key: Option<String>,
    pub bastion_passphrase: Option<String>,
    pub bastion_identity_files: Vec<String>,
    pub use_bastion: bool,
}

/// TLS/SSL configuration
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct TlsConfig {
    pub enabled: bool,
    pub ca_file: Option<String>,
    pub cert_file: Option<String>,
    pub key_file: Option<String>,
    pub reject_unauthorized: bool,
}

/// Full connection configuration — mirrors Beekeeper's IDbConnectionServerConfig
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConnectionConfig {
    /// Optional saved ID (UUID). None for unsaved connections.
    pub id: Option<String>,
    /// Human-readable name for saved connections
    pub name: Option<String>,
    pub connection_type: ConnectionType,
    pub host: Option<String>,
    pub port: Option<u16>,
    pub database: Option<String>,
    pub username: Option<String>,
    pub password: Option<String>,
    pub socket_path: Option<String>,
    pub socket_path_enabled: bool,
    pub read_only_mode: bool,
    pub trust_server_certificate: bool,
    pub ssh: Option<SshConfig>,
    pub tls: Option<TlsConfig>,
    /// MongoDB-specific: full connection string (overrides host/port if set)
    pub connection_url: Option<String>,
    /// Redis-specific: database index (0–15)
    pub redis_db_index: Option<u8>,
}

impl Default for ConnectionConfig {
    fn default() -> Self {
        Self {
            id: None,
            name: None,
            connection_type: ConnectionType::Postgres,
            host: Some("localhost".to_string()),
            port: None,
            database: None,
            username: None,
            password: None,
            socket_path: None,
            socket_path_enabled: false,
            read_only_mode: false,
            trust_server_certificate: false,
            ssh: None,
            tls: None,
            connection_url: None,
            redis_db_index: None,
        }
    }
}

// ---------------------------------------------------------------------------
// Schema / metadata types — mirrors Beekeeper's models.ts
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum EntityType {
    Table,
    View,
    MaterializedView,
    Routine,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TableOrView {
    pub schema: Option<String>,
    pub name: String,
    pub entity_type: EntityType,
    pub row_count: Option<i64>,
    pub engine: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TableColumn {
    pub column_name: String,
    pub data_type: String,
    pub nullable: bool,
    /// Computed by the database and not directly writable.
    #[serde(default)]
    pub generated: bool,
    pub has_default: bool,
    pub default_value: Option<String>,
    pub ordinal_position: i32,
    pub schema_name: Option<String>,
    pub table_name: Option<String>,
    /// For enum columns
    pub enum_values: Option<Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IndexColumn {
    pub name: String,
    pub ordinal_position: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TableIndex {
    pub name: String,
    pub table: String,
    pub schema: Option<String>,
    pub columns: Vec<IndexColumn>,
    pub unique: bool,
    pub primary: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TableRelation {
    pub constraint_name: Option<String>,
    pub from_table: String,
    pub from_column: String,
    pub to_table: String,
    pub to_column: String,
    pub schema: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum RoutineType {
    Function,
    Procedure,
    Aggregate,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Routine {
    pub name: String,
    pub schema: Option<String>,
    pub routine_type: RoutineType,
    pub return_type: Option<String>,
}

// ---------------------------------------------------------------------------
// Query result types
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QueryField {
    pub name: String,
    pub data_type: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QueryResult {
    pub fields: Vec<QueryField>,
    /// Each row is a list of JSON values matching the fields order
    pub rows: Vec<Vec<serde_json::Value>>,
    pub row_count: usize,
    pub affected_rows: Option<u64>,
    pub execution_time_ms: u64,
}

// ---------------------------------------------------------------------------
// Filter / query building types
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum FilterOperator {
    Equals,
    NotEquals,
    Like,
    NotLike,
    LessThan,
    LessThanOrEqual,
    GreaterThan,
    GreaterThanOrEqual,
    In,
    NotIn,
    IsNull,
    IsNotNull,
}

impl FilterOperator {
    pub fn to_sql(&self) -> &str {
        match self {
            FilterOperator::Equals => "=",
            FilterOperator::NotEquals => "!=",
            FilterOperator::Like => "LIKE",
            FilterOperator::NotLike => "NOT LIKE",
            FilterOperator::LessThan => "<",
            FilterOperator::LessThanOrEqual => "<=",
            FilterOperator::GreaterThan => ">",
            FilterOperator::GreaterThanOrEqual => ">=",
            FilterOperator::In => "IN",
            FilterOperator::NotIn => "NOT IN",
            FilterOperator::IsNull => "IS NULL",
            FilterOperator::IsNotNull => "IS NOT NULL",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum FilterConnector {
    And,
    Or,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TableFilter {
    pub field: String,
    pub operator: FilterOperator,
    pub value: Option<serde_json::Value>,
    /// Connector to the NEXT filter (AND/OR). Ignored for the last filter.
    pub connector: Option<FilterConnector>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "UPPERCASE")]
pub enum SortDirection {
    Asc,
    Desc,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OrderBy {
    pub field: String,
    pub direction: SortDirection,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SelectTopParams {
    pub table: String,
    pub schema: Option<String>,
    pub offset: i64,
    pub limit: i64,
    pub order_by: Vec<OrderBy>,
    pub filters: Vec<TableFilter>,
    /// Optional list of columns to select (default: all)
    pub select_columns: Option<Vec<String>>,
}

// ---------------------------------------------------------------------------
// Data change types (INSERT / UPDATE / DELETE)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PkSelector {
    pub column: String,
    pub value: serde_json::Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TableInsert {
    pub table: String,
    pub schema: Option<String>,
    /// Each entry is a map of column_name → value
    pub data: Vec<HashMap<String, serde_json::Value>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TableUpdate {
    pub table: String,
    pub schema: Option<String>,
    pub column: String,
    pub primary_keys: Vec<PkSelector>,
    pub value: serde_json::Value,
    pub column_type: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TableDelete {
    pub table: String,
    pub schema: Option<String>,
    pub primary_keys: Vec<PkSelector>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TableChanges {
    pub inserts: Vec<TableInsert>,
    pub updates: Vec<TableUpdate>,
    pub deletes: Vec<TableDelete>,
}

// ---------------------------------------------------------------------------
// Feature flags & server info
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SupportedFeatures {
    pub custom_routines: bool,
    pub partitions: bool,
    pub backups: bool,
    pub transactions: bool,
    pub schemas: bool,
    pub export: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServerInfo {
    pub version_string: String,
    pub default_schema: Option<String>,
    pub connection_type: ConnectionType,
}

// ---------------------------------------------------------------------------
// App persistence types (saved connections, tabs, history)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedConnection {
    pub id: String,
    pub name: String,
    pub config_json: String,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavedQuery {
    pub id: String,
    pub connection_id: Option<String>,
    pub title: String,
    pub sql: String,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub id: Option<String>,
    pub connection_id: Option<String>,
    pub sql: String,
    pub execution_time_ms: Option<i64>,
    pub executed_at: i64,
    pub had_error: bool,
    pub error_msg: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpenTab {
    pub id: String,
    pub connection_id: Option<String>,
    pub tab_type: String, // "query" | "table" | "history"
    pub title: String,
    pub content: Option<String>, // SQL for query tabs
    pub position: i32,
    pub is_active: bool,
    pub created_at: i64,
    pub updated_at: i64,
}

// ---------------------------------------------------------------------------
// Unit tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_connection_config_round_trip() {
        let config = ConnectionConfig {
            id: Some("abc-123".to_string()),
            name: Some("Local Postgres".to_string()),
            connection_type: ConnectionType::Postgres,
            host: Some("localhost".to_string()),
            port: Some(5432),
            database: Some("mydb".to_string()),
            username: Some("postgres".to_string()),
            password: Some("secret".to_string()),
            socket_path: None,
            socket_path_enabled: false,
            read_only_mode: false,
            trust_server_certificate: false,
            ssh: None,
            tls: None,
            connection_url: None,
            redis_db_index: None,
        };
        let json = serde_json::to_string(&config).expect("serialize");
        let restored: ConnectionConfig = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(restored.host, config.host);
        assert_eq!(restored.port, config.port);
    }

    #[test]
    fn test_query_result_round_trip() {
        let result = QueryResult {
            fields: vec![
                QueryField {
                    name: "id".to_string(),
                    data_type: Some("integer".to_string()),
                },
                QueryField {
                    name: "name".to_string(),
                    data_type: Some("text".to_string()),
                },
            ],
            rows: vec![
                vec![serde_json::json!(1), serde_json::json!("Alice")],
                vec![serde_json::json!(2), serde_json::json!("Bob")],
            ],
            row_count: 2,
            affected_rows: None,
            execution_time_ms: 42,
        };
        let json = serde_json::to_string(&result).expect("serialize");
        let restored: QueryResult = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(restored.row_count, 2);
        assert_eq!(restored.fields.len(), 2);
    }

    #[test]
    fn test_table_changes_round_trip() {
        let changes = TableChanges {
            inserts: vec![TableInsert {
                table: "users".to_string(),
                schema: None,
                data: vec![{
                    let mut m = std::collections::HashMap::new();
                    m.insert("name".to_string(), serde_json::json!("Charlie"));
                    m
                }],
            }],
            updates: vec![],
            deletes: vec![TableDelete {
                table: "users".to_string(),
                schema: None,
                primary_keys: vec![PkSelector {
                    column: "id".to_string(),
                    value: serde_json::json!(1),
                }],
            }],
        };
        let json = serde_json::to_string(&changes).expect("serialize");
        let restored: TableChanges = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(restored.inserts.len(), 1);
        assert_eq!(restored.deletes.len(), 1);
    }

    #[test]
    fn test_ssh_config_defaults() {
        let ssh = SshConfig::default();
        assert!(!ssh.use_agent);
        assert!(!ssh.identities_only);
        assert!(ssh.identity_files.is_empty());
    }
}
