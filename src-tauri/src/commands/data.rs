use tauri::State;

use crate::db::types::{QueryResult, SelectTopParams, TableChanges};
use crate::state::AppState;

#[tauri::command]
pub async fn select_top(
    state: State<'_, AppState>,
    session_id: String,
    params: SelectTopParams,
) -> Result<QueryResult, String> {
    let handle = state.get_session(&session_id).map_err(|e| e.to_string())?;
    let session = handle.lock().await;
    session
        .driver
        .select_top(params)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn apply_changes(
    state: State<'_, AppState>,
    session_id: String,
    table: String,
    schema: Option<String>,
    changes: TableChanges,
) -> Result<u64, String> {
    let handle = state.get_session(&session_id).map_err(|e| e.to_string())?;
    let session = handle.lock().await;
    if session.config.read_only_mode {
        return Err("Data editing is disabled for read-only connections".into());
    }
    if changes
        .updates
        .iter()
        .any(|change| change.primary_keys.is_empty())
        || changes
            .deletes
            .iter()
            .any(|change| change.primary_keys.is_empty())
    {
        return Err("Updates and deletes require a nonempty primary-key selector".into());
    }
    session
        .driver
        .apply_changes(changes, &table, schema.as_deref())
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn get_primary_keys(
    state: State<'_, AppState>,
    session_id: String,
    table: String,
    schema: Option<String>,
) -> Result<Vec<String>, String> {
    let handle = state.get_session(&session_id).map_err(|e| e.to_string())?;
    let session = handle.lock().await;
    session
        .driver
        .get_primary_keys(&table, schema.as_deref())
        .await
        .map_err(|e| e.to_string())
}
