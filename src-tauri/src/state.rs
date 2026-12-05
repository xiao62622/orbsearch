use std::sync::{Arc, Mutex};

use futures_util::future::{AbortHandle, AbortRegistration};

use crate::{
    database::Database,
    error::AppError,
    models::{KeyKind, ProviderSettings, SearchEngine, SettingsView},
    net::SafeHttpClient,
    providers::{
        BuiltInSearchProvider, ConfiguredSearchProvider, ConfiguredSummaryProvider,
        HttpPageProvider, SearchProvider,
    },
    secret::SecretVault,
};

pub struct AppState {
    pub database: Database,
    pub vault: Arc<dyn SecretVault>,
    pub http: SafeHttpClient,
    active_search: Mutex<Option<AbortHandle>>,
    active_suggestion: Mutex<Option<AbortHandle>>,
}

impl AppState {
    pub fn new(database: Database, vault: Arc<dyn SecretVault>, http: SafeHttpClient) -> Self {
        Self {
            database,
            vault,
            http,
            active_search: Mutex::new(None),
            active_suggestion: Mutex::new(None),
        }
    }

    pub fn replace_active_search(&self) -> Result<AbortRegistration, AppError> {
        let (handle, registration) = AbortHandle::new_pair();
        let mut active = self
            .active_search
            .lock()
            .map_err(|_| AppError::Provider("search state is unavailable".into()))?;
        if let Some(previous) = active.replace(handle) {
            previous.abort();
        }
        Ok(registration)
    }

    pub fn replace_active_suggestion(&self) -> Result<AbortRegistration, AppError> {
        let (handle, registration) = AbortHandle::new_pair();
        let mut active = self
            .active_suggestion
            .lock()
            .map_err(|_| AppError::Provider("suggestion state is unavailable".into()))?;
        if let Some(previous) = active.replace(handle) {
            previous.abort();
        }
        Ok(registration)
    }

    pub fn settings_view(&self) -> Result<SettingsView, AppError> {
        let settings = self.database.load_settings()?;
        Ok(SettingsView {
            settings,
            search_key_configured: self.vault.contains(KeyKind::Search)?,
            summary_key_configured: self.vault.contains(KeyKind::Summary)?,
            safety_key_configured: self.vault.contains(KeyKind::Safety)?,
        })
    }

    pub fn save_settings(
        &self,
        settings: &ProviderSettings,
        search_api_key: Option<&str>,
        summary_api_key: Option<&str>,
        safety_api_key: Option<&str>,
    ) -> Result<SettingsView, AppError> {
        settings.validate()?;

        if let Some(key) = search_api_key.filter(|key| !key.trim().is_empty()) {
            self.vault.set(KeyKind::Search, key)?;
        }
        if let Some(key) = summary_api_key.filter(|key| !key.trim().is_empty()) {
            self.vault.set(KeyKind::Summary, key)?;
        }
        if let Some(key) = safety_api_key.filter(|key| !key.trim().is_empty()) {
            self.vault.set(KeyKind::Safety, key)?;
        }
        self.http.set_proxy_url(&settings.app_proxy_url)?;
        self.database.save_settings(settings)?;
        self.settings_view()
    }

    /// Returns the reputation endpoint and key only when both are configured.
    pub fn safety_lookup(&self) -> Result<Option<(String, String)>, AppError> {
        let settings = self.database.load_settings()?;
        let endpoint = settings.safety_api_url.trim();
        if endpoint.is_empty() {
            return Ok(None);
        }
        let Some(key) = self.vault.get(KeyKind::Safety)? else {
            return Ok(None);
        };
        Ok(Some((endpoint.to_owned(), key)))
    }

    pub fn search_provider(
        &self,
        settings: &ProviderSettings,
    ) -> Result<Box<dyn SearchProvider>, AppError> {
        if settings.search_api_url.trim().is_empty() {
            return Ok(Box::new(
                self.built_in_search_provider(settings.search_engine),
            ));
        }
        let api_key = self.vault.get(KeyKind::Search)?;
        Ok(Box::new(ConfiguredSearchProvider::new(
            self.http.clone(),
            settings.search_api_url.clone(),
            api_key,
        )))
    }

    pub fn built_in_search_provider(&self, engine: SearchEngine) -> BuiltInSearchProvider {
        BuiltInSearchProvider::new(self.http.clone(), engine)
    }

    pub fn fetch_provider(&self) -> HttpPageProvider {
        HttpPageProvider::new(self.http.clone())
    }

    pub fn summary_provider(&self) -> Result<ConfiguredSummaryProvider, AppError> {
        let settings = self.database.load_settings()?;
        if settings.summary_api_url.trim().is_empty() || settings.summary_model.trim().is_empty() {
            return Err(AppError::Configuration(
                "configure a summary API endpoint and model in settings".into(),
            ));
        }
        let api_key = self.vault.get(KeyKind::Summary)?;
        Ok(ConfiguredSummaryProvider::new(
            self.http.clone(),
            settings.summary_api_url,
            settings.summary_model,
            api_key,
        ))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use futures_util::future::Abortable;

    use super::AppState;
    use crate::{
        database::Database,
        models::{KeyKind, ProviderSettings},
        net::SafeHttpClient,
        secret::{MemoryVault, SecretVault},
    };

    #[test]
    fn reports_key_status_without_exposing_values() {
        let database = Database::in_memory().expect("database");
        let vault = Arc::new(MemoryVault::new());
        let state = AppState::new(database, vault.clone(), SafeHttpClient::new());
        let settings = ProviderSettings {
            search_api_url: "https://search.example.com/v1".into(),
            search_engine: Default::default(),
            summary_api_url: String::new(),
            summary_model: String::new(),
            safety_api_url: String::new(),
            app_proxy_url: String::new(),
            results_per_page: 8,
            search_assistant_enabled: true,
            research_enabled: false,
            research_api_url: String::new(),
            research_model: String::new(),
        };

        let view = state
            .save_settings(&settings, Some("search-secret"), None, None)
            .expect("save");

        assert!(view.search_key_configured);
        assert!(!view.summary_key_configured);
        assert_eq!(
            vault.get(KeyKind::Search).expect("key"),
            Some("search-secret".into())
        );
    }

    #[test]
    fn uses_built_in_search_without_an_api_endpoint() {
        let database = Database::in_memory().expect("database");
        let state = AppState::new(
            database,
            Arc::new(MemoryVault::new()),
            SafeHttpClient::new(),
        );

        let provider = state
            .search_provider(&ProviderSettings::default())
            .expect("built-in provider");

        assert_eq!(provider.name(), "Built-in Web Search");
    }

    #[tokio::test]
    async fn a_new_search_cancels_the_previous_one() {
        let state = AppState::new(
            Database::in_memory().expect("database"),
            Arc::new(MemoryVault::new()),
            SafeHttpClient::new(),
        );
        let previous = state.replace_active_search().expect("previous search");
        let current = state.replace_active_search().expect("current search");
        assert!(Abortable::new(async {}, previous).await.is_err());
        assert!(Abortable::new(async {}, current).await.is_ok());
    }

    #[tokio::test]
    async fn a_new_suggestion_cancels_the_previous_one() {
        let state = AppState::new(
            Database::in_memory().expect("database"),
            Arc::new(MemoryVault::new()),
            SafeHttpClient::new(),
        );
        let previous = state
            .replace_active_suggestion()
            .expect("previous suggestion");
        let current = state
            .replace_active_suggestion()
            .expect("current suggestion");
        assert!(Abortable::new(async {}, previous).await.is_err());
        assert!(Abortable::new(async {}, current).await.is_ok());
    }
}
