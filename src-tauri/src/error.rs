use serde::Serialize;
use std::fmt;

/// Central error type for KanosClient.
/// All variants carry a human-readable message.
/// Implements Serialize so Tauri can send them to the frontend as JSON strings.
#[derive(Debug, Serialize)]
#[serde(tag = "kind", content = "message")]
pub enum KanosError {
    ConnectionFailed(String),
    QueryFailed(String),
    NotFound(String),
    IoError(String),
    SshError(String),
    ParseError(String),
    NotSupported(String),
    Internal(String),
}

impl fmt::Display for KanosError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            KanosError::ConnectionFailed(m) => write!(f, "Connection failed: {}", m),
            KanosError::QueryFailed(m) => write!(f, "Query failed: {}", m),
            KanosError::NotFound(m) => write!(f, "Not found: {}", m),
            KanosError::IoError(m) => write!(f, "IO error: {}", m),
            KanosError::SshError(m) => write!(f, "SSH error: {}", m),
            KanosError::ParseError(m) => write!(f, "Parse error: {}", m),
            KanosError::NotSupported(m) => write!(f, "Not supported: {}", m),
            KanosError::Internal(m) => write!(f, "Internal error: {}", m),
        }
    }
}

impl std::error::Error for KanosError {}

// Allow KanosError to be used as a Tauri command error (must be serializable + Display)
impl From<KanosError> for String {
    fn from(e: KanosError) -> Self {
        e.to_string()
    }
}

// Common conversions from third-party error types
impl From<tokio_postgres::Error> for KanosError {
    fn from(e: tokio_postgres::Error) -> Self {
        KanosError::QueryFailed(e.to_string())
    }
}

impl From<deadpool_postgres::PoolError> for KanosError {
    fn from(e: deadpool_postgres::PoolError) -> Self {
        KanosError::ConnectionFailed(e.to_string())
    }
}

impl From<deadpool_postgres::CreatePoolError> for KanosError {
    fn from(e: deadpool_postgres::CreatePoolError) -> Self {
        KanosError::ConnectionFailed(e.to_string())
    }
}

impl From<sqlx::Error> for KanosError {
    fn from(e: sqlx::Error) -> Self {
        match e {
            sqlx::Error::RowNotFound => KanosError::NotFound("Row not found".to_string()),
            sqlx::Error::PoolTimedOut => {
                KanosError::ConnectionFailed("Connection pool timed out".to_string())
            }
            sqlx::Error::PoolClosed => {
                KanosError::ConnectionFailed("Connection pool is closed".to_string())
            }
            _ => KanosError::QueryFailed(e.to_string()),
        }
    }
}

impl From<tiberius::error::Error> for KanosError {
    fn from(e: tiberius::error::Error) -> Self {
        KanosError::QueryFailed(e.to_string())
    }
}

impl From<redis::RedisError> for KanosError {
    fn from(e: redis::RedisError) -> Self {
        KanosError::QueryFailed(e.to_string())
    }
}

impl From<mongodb::error::Error> for KanosError {
    fn from(e: mongodb::error::Error) -> Self {
        KanosError::QueryFailed(e.to_string())
    }
}

impl From<rusqlite::Error> for KanosError {
    fn from(e: rusqlite::Error) -> Self {
        KanosError::Internal(e.to_string())
    }
}

impl From<std::io::Error> for KanosError {
    fn from(e: std::io::Error) -> Self {
        KanosError::IoError(e.to_string())
    }
}

impl From<anyhow::Error> for KanosError {
    fn from(e: anyhow::Error) -> Self {
        KanosError::Internal(e.to_string())
    }
}

impl From<serde_json::Error> for KanosError {
    fn from(e: serde_json::Error) -> Self {
        KanosError::ParseError(e.to_string())
    }
}

/// Convenience Result alias used throughout the crate
pub type KanosResult<T> = Result<T, KanosError>;
