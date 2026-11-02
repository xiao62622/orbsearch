use tauri::State;

use crate::{
    error::AppError,
    models::{KeyKind, ProviderSettings, SettingsView},
    state::AppState,
};

#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> Result<SettingsView, AppError> {
    state.settings_view()
}

#[tauri::command]
pub fn save_provider_settings(
    state: State<'_, AppState>,
    settings: ProviderSettings,
    search_api_key: Option<String>,
    summary_api_key: Option<String>,
) -> Result<SettingsView, AppError> {
    state.save_settings(
        &settings,
        search_api_key.as_deref(),
        summary_api_key.as_deref(),
    )
}

#[tauri::command]
pub fn clear_api_key(state: State<'_, AppState>, kind: KeyKind) -> Result<SettingsView, AppError> {
    state.vault.delete(kind)?;
    state.settings_view()
}
