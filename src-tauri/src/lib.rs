mod article;
mod commands;
mod database;
mod error;
mod export;
mod models;
mod net;
mod providers;
mod research_skill;
mod safety;
mod search_assistant;
mod secret;
mod state;
mod text;
mod vpn;
mod website;
mod window_shape;

pub use vpn::route_helper;

use std::{fs, sync::Arc};

use net::SafeHttpClient;
use secret::SystemKeyringVault;
use state::AppState;
use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(
            tauri_plugin_autostart::Builder::new()
                .app_name("OrbSearch")
                .build(),
        )
        .plugin(tauri_plugin_dialog::init())
        .plugin(
            tauri_plugin_opener::Builder::new()
                .open_js_links_on_click(false)
                .build(),
        )
        .on_window_event(|window, event| {
            if window.label() == "main" && matches!(event, tauri::WindowEvent::Destroyed) {
                window.app_handle().exit(0);
            }
        })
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
            let settings = database.load_settings()?;
            http.set_proxy_url(&settings.app_proxy_url)?;
            app.manage(AppState::new(database, vault, http));
            Ok(())
        })
        .invoke_handler({
            let handle_command: fn(tauri::ipc::Invoke) -> bool = tauri::generate_handler![
                commands::get_settings,
                vpn::vpn_status,
                vpn::set_vpn_connection,
                commands::save_provider_settings,
                commands::clear_api_key,
                commands::get_research_skill,
                commands::search,
                commands::search_suggestions,
                commands::record_search,
                commands::check_url_safety,
                commands::fetch_article,
                commands::summarize_article,
                commands::recent_searches,
                commands::delete_recent_search,
                commands::clear_recent_searches,
                commands::save_article,
                commands::set_window_shape,
                website::open_website,
            ];
            move |invoke: tauri::ipc::Invoke| {
                if invoke.message.webview_ref().label() != "main" {
                    invoke.resolver.reject("应用命令仅对主窗口开放。");
                    return true;
                }
                handle_command(invoke)
            }
        })
        .run(tauri::generate_context!())
        .expect("failed to run OrbSearch");
}
