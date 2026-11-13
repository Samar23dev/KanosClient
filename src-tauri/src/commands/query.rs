use tauri::State;

use crate::db::types::QueryResult;
use crate::state::AppState;

#[tauri::command]
pub async fn execute_query(
    state: State<'_, AppState>,
    session_id: String,
    sql: String,
    query_id: Option<String>,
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

    let token = query_id
        .as_deref()
        .map(|qid| state.register_cancellation(qid));
    let qid_ref = query_id.as_deref();

    let result = if let Some(ref t) = token {
        tokio::select! {
            _ = t.cancelled() => Err("Query was cancelled by user".to_string()),
            res = session.driver.execute_query(&sql) => res.map_err(|e| e.to_string()),
        }
    } else {
        session
            .driver
            .execute_query(&sql)
            .await
            .map_err(|e| e.to_string())
    };

    if let Some(qid) = qid_ref {
        state.remove_cancellation(qid);
    }

    result
}

#[tauri::command]
pub async fn cancel_query(state: State<'_, AppState>, query_id: String) -> Result<bool, String> {
    Ok(state.cancel_query(&query_id))
}
