use tauri::State;

use crate::db::types::QueryResult;
use crate::state::AppState;

#[tauri::command]
pub async fn execute_query(
    state: State<'_, AppState>,
    session_id: String,
    sql: String,
) -> Result<Vec<QueryResult>, String> {
    let handle = state.get_session(&session_id).map_err(|e| e.to_string())?;
    let session = handle.lock().await;
    if session.config.read_only_mode
        && session.config.connection_type != crate::db::types::ConnectionType::Sqlite
    {
        return Err(
            "Query execution on read-only connections is currently supported only for SQLite"
                .into(),
        );
    }
    session
        .driver
        .execute_query(&sql)
        .await
        .map_err(|e| e.to_string())
}
