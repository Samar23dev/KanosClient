pub mod mongodb;
pub mod mysql;
pub mod postgres;
pub mod redis;
pub mod sqlite;
pub mod sqlserver;
pub mod types;

use async_trait::async_trait;

use crate::error::KanosResult;
use types::*;

/// The core abstraction for all database drivers.
/// Each database backend implements this trait.
/// Mirrors Beekeeper Studio's IBasicDatabaseClient TypeScript interface.
#[async_trait]
pub trait DatabaseDriver: Send + Sync {
    // --- Lifecycle ---
    async fn connect(&mut self) -> KanosResult<()>;
    async fn disconnect(&mut self) -> KanosResult<()>;

    /// Test connection without storing state. Returns server info on success.
    async fn test_connection(&self) -> KanosResult<ServerInfo>;

    // --- Schema introspection ---
    async fn list_databases(&self) -> KanosResult<Vec<String>>;

    async fn list_tables(
        &self,
        database: Option<&str>,
        schema: Option<&str>,
    ) -> KanosResult<Vec<TableOrView>>;

    async fn list_views(&self, schema: Option<&str>) -> KanosResult<Vec<TableOrView>>;

    async fn list_columns(
        &self,
        table: &str,
        schema: Option<&str>,
    ) -> KanosResult<Vec<TableColumn>>;

    async fn list_indexes(&self, table: &str, schema: Option<&str>)
        -> KanosResult<Vec<TableIndex>>;

    async fn list_routines(&self, schema: Option<&str>) -> KanosResult<Vec<Routine>>;

    async fn get_primary_keys(&self, table: &str, schema: Option<&str>)
        -> KanosResult<Vec<String>>;

    async fn list_relations(
        &self,
        _table: &str,
        _schema: Option<&str>,
    ) -> KanosResult<Vec<TableRelation>> {
        Ok(vec![])
    }

    // --- Query execution ---

    /// Execute one or more SQL statements. Returns one QueryResult per statement.
    async fn execute_query(&self, sql: &str) -> KanosResult<Vec<QueryResult>>;

    /// Paginated table data fetch with filters and sorting.
    async fn select_top(&self, params: SelectTopParams) -> KanosResult<QueryResult>;

    // --- Data mutation ---

    /// Apply a batch of inserts / updates / deletes in a single transaction.
    /// Returns the total number of affected rows.
    async fn apply_changes(
        &self,
        changes: TableChanges,
        table: &str,
        schema: Option<&str>,
    ) -> KanosResult<u64>;

    // --- Capabilities ---
    fn supported_features(&self) -> SupportedFeatures;
}

/// Factory: create the right driver implementation for the given config.
/// Returns a boxed trait object so callers don't need to know the concrete type.
pub fn create_driver(config: ConnectionConfig) -> Box<dyn DatabaseDriver + Send + Sync> {
    match config.connection_type {
        ConnectionType::Postgres => Box::new(postgres::PostgresDriver::new(config)),
        ConnectionType::Mysql | ConnectionType::Mariadb => {
            Box::new(mysql::MysqlDriver::new(config))
        }
        ConnectionType::Sqlite => Box::new(sqlite::SqliteDriver::new(config)),
        ConnectionType::SqlServer => Box::new(sqlserver::SqlServerDriver::new(config)),
        ConnectionType::Redis => Box::new(redis::RedisDriver::new(config)),
        ConnectionType::Mongodb => Box::new(mongodb::MongoDriver::new(config)),
    }
}
