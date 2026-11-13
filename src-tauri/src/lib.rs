mod commands;
mod db;
mod error;
mod ssh;
mod state;

use commands::{appdb, connection, data, export, query, schema};
use state::AppState;
use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_log::Builder::new().build())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_shell::init())
        .setup(|app| {
            let app_data = app.path().app_data_dir()?;
            app.manage(AppState::new_at(&app_data)?);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            // Connection lifecycle
            connection::connect,
            connection::disconnect,
            connection::test_connection,
            connection::test_ssh_connection,
            connection::get_supported_features,
            connection::create_new_window,
            // Query execution
            query::execute_query,
            query::cancel_query,
            // Schema introspection
            schema::list_databases,
            schema::list_tables,
            schema::list_views,
            schema::list_columns,
            schema::list_indexes,
            schema::list_relations,
            schema::list_routines,
            // Data operations
            data::select_top,
            data::apply_changes,
            data::get_primary_keys,
            // Export
            export::export_to_csv,
            export::export_to_json,
            export::export_to_sql,
            export::export_table,
            // App DB (persistence)
            appdb::save_connection,
            appdb::list_connections,
            appdb::get_connection,
            appdb::delete_connection,
            appdb::add_history_entry,
            appdb::list_history,
            appdb::clear_history,
            appdb::upsert_tab,
            appdb::list_tabs,
            appdb::delete_tab,
            appdb::get_setting,
            appdb::set_setting,
            appdb::save_query,
            appdb::list_saved_queries,
            appdb::delete_saved_query,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
