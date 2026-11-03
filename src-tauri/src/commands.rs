use tauri::{Manager, State};

use crate::{
    error::AppError,
    export::{export_article, ExportFormat},
    models::{Article, KeyKind, ProviderSettings, SearchResult, SettingsView},
    providers::{FetchProvider, SearchProvider, SummaryProvider},
    state::AppState,
    window_shape,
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

#[tauri::command]
pub async fn search(
    state: State<'_, AppState>,
    query: String,
    limit: Option<usize>,
) -> Result<Vec<SearchResult>, AppError> {
    let query = query.trim();
    if query.is_empty() {
        return Err(AppError::Validation(
            "search query must not be empty".into(),
        ));
    }
    if query.chars().count() > 300 {
        return Err(AppError::Validation("search query is too long".into()));
    }

    let provider: Box<dyn SearchProvider> = Box::new(state.search_provider()?);
    let results = provider.search(query, limit.unwrap_or(8)).await?;
    state.database.record_search(query)?;
    Ok(results)
}

#[tauri::command]
pub async fn fetch_article(state: State<'_, AppState>, url: String) -> Result<Article, AppError> {
    let provider: Box<dyn FetchProvider> = Box::new(state.fetch_provider());
    provider.fetch(&url).await
}

#[tauri::command]
pub async fn summarize_article(
    state: State<'_, AppState>,
    article: Article,
) -> Result<String, AppError> {
    let provider: Box<dyn SummaryProvider> = Box::new(state.summary_provider()?);
    provider.summarize(&article).await
}

#[tauri::command]
pub fn recent_searches(state: State<'_, AppState>) -> Result<Vec<String>, AppError> {
    state.database.recent_searches(8)
}

#[tauri::command]
pub fn save_article(
    path: String,
    article: Article,
    format: ExportFormat,
) -> Result<String, AppError> {
    export_article(path, &article, format)
}

#[tauri::command]
pub fn set_window_shape(app: tauri::AppHandle, collapsed: bool) -> Result<(), AppError> {
    let window = app
        .get_webview_window("main")
        .ok_or_else(|| AppError::Configuration("main window is unavailable".into()))?;
    window_shape::set_collapsed(&window, collapsed)
}
