mod article;
mod commands;
mod database;
mod error;
mod export;
mod models;
mod net;
mod providers;
mod secret;
mod state;
mod text;
mod window_shape;

use std::{fs, sync::Arc};

use net::SafeHttpClient;
use secret::SystemKeyringVault;
use state::AppState;
use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let data_dir = app.path().app_data_dir().map_err(|error| {
                error::AppError::Configuration(format!(
                    "failed to resolve application data directory: {error}"
                ))
            })?;
            fs::create_dir_all(&data_dir)?;

            let database = database::Database::open(&data_dir.join("orbsearch.sqlite3"))?;
            let vault = Arc::new(SystemKeyringVault::new("com.orbsearch.desktop"));
            let http = SafeHttpClient::new();
            app.manage(AppState::new(database, vault, http));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_settings,
            commands::save_provider_settings,
            commands::clear_api_key,
            commands::search,
            commands::fetch_article,
            commands::summarize_article,
            commands::recent_searches,
            commands::save_article,
            commands::set_window_shape
        ])
        .run(tauri::generate_context!())
        .expect("failed to run OrbSearch");
}
