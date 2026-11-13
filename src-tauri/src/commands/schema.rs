use tauri::State;

use crate::db::types::{Routine, TableColumn, TableIndex, TableOrView, TableRelation};
use crate::state::AppState;

#[tauri::command]
pub async fn list_databases(
    state: State<'_, AppState>,
    session_id: String,
) -> Result<Vec<String>, String> {
    let handle = state.get_session(&session_id).map_err(|e| e.to_string())?;
    let session = handle.lock().await;
    session
        .driver
        .list_databases()
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn list_tables(
    state: State<'_, AppState>,
    session_id: String,
    database: Option<String>,
    schema: Option<String>,
) -> Result<Vec<TableOrView>, String> {
    let handle = state.get_session(&session_id).map_err(|e| e.to_string())?;
    let session = handle.lock().await;
    session
        .driver
        .list_tables(database.as_deref(), schema.as_deref())
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn list_views(
    state: State<'_, AppState>,
    session_id: String,
    schema: Option<String>,
) -> Result<Vec<TableOrView>, String> {
    let handle = state.get_session(&session_id).map_err(|e| e.to_string())?;
    let session = handle.lock().await;
    session
        .driver
        .list_views(schema.as_deref())
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn list_columns(
    state: State<'_, AppState>,
    session_id: String,
    table: String,
    schema: Option<String>,
) -> Result<Vec<TableColumn>, String> {
    let handle = state.get_session(&session_id).map_err(|e| e.to_string())?;
    let session = handle.lock().await;
    session
        .driver
        .list_columns(&table, schema.as_deref())
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn list_indexes(
    state: State<'_, AppState>,
    session_id: String,
    table: String,
    schema: Option<String>,
) -> Result<Vec<TableIndex>, String> {
    let handle = state.get_session(&session_id).map_err(|e| e.to_string())?;
    let session = handle.lock().await;
    session
        .driver
        .list_indexes(&table, schema.as_deref())
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn list_routines(
    state: State<'_, AppState>,
    session_id: String,
    schema: Option<String>,
) -> Result<Vec<Routine>, String> {
    let handle = state.get_session(&session_id).map_err(|e| e.to_string())?;
    let session = handle.lock().await;
    session
        .driver
        .list_routines(schema.as_deref())
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn list_relations(
    state: State<'_, AppState>,
    session_id: String,
    table: String,
    schema: Option<String>,
) -> Result<Vec<TableRelation>, String> {
    let handle = state.get_session(&session_id).map_err(|e| e.to_string())?;
    let session = handle.lock().await;
    session
        .driver
        .list_relations(&table, schema.as_deref())
        .await
        .map_err(|e| e.to_string())
}
