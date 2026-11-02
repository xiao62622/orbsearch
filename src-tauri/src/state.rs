use std::sync::Arc;

use crate::{
    database::Database,
    error::AppError,
    models::{KeyKind, ProviderSettings, SettingsView},
    net::SafeHttpClient,
    providers::{ConfiguredSearchProvider, ConfiguredSummaryProvider, HttpPageProvider},
    secret::SecretVault,
};

pub struct AppState {
    pub database: Database,
    pub vault: Arc<dyn SecretVault>,
    pub http: SafeHttpClient,
}

impl AppState {
    pub fn new(database: Database, vault: Arc<dyn SecretVault>, http: SafeHttpClient) -> Self {
        Self {
            database,
            vault,
            http,
        }
    }

    pub fn settings_view(&self) -> Result<SettingsView, AppError> {
        let settings = self.database.load_settings()?;
        Ok(SettingsView {
            settings,
            search_key_configured: self.vault.contains(KeyKind::SearchApi)?,
            summary_key_configured: self.vault.contains(KeyKind::SummaryApi)?,
        })
    }

    pub fn save_settings(
        &self,
        settings: &ProviderSettings,
        search_api_key: Option<&str>,
        summary_api_key: Option<&str>,
    ) -> Result<SettingsView, AppError> {
        settings.validate()?;

        if let Some(key) = search_api_key.filter(|key| !key.trim().is_empty()) {
            self.vault.set(KeyKind::SearchApi, key)?;
        }
        if let Some(key) = summary_api_key.filter(|key| !key.trim().is_empty()) {
            self.vault.set(KeyKind::SummaryApi, key)?;
        }
        self.database.save_settings(settings)?;
        self.settings_view()
    }

    pub fn search_provider(&self) -> Result<ConfiguredSearchProvider, AppError> {
        let settings = self.database.load_settings()?;
        if settings.search_api_url.trim().is_empty() {
            return Err(AppError::Configuration(
                "configure a search API endpoint in settings".into(),
            ));
        }
        let api_key = self.vault.get(KeyKind::SearchApi)?;
        Ok(ConfiguredSearchProvider::new(
            self.http.clone(),
            settings.search_api_url,
            api_key,
        ))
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
        let api_key = self.vault.get(KeyKind::SummaryApi)?;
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
            summary_api_url: String::new(),
            summary_model: String::new(),
        };

        let view = state
            .save_settings(&settings, Some("search-secret"), None)
            .expect("save");

        assert!(view.search_key_configured);
        assert!(!view.summary_key_configured);
        assert_eq!(
            vault.get(KeyKind::SearchApi).expect("key"),
            Some("search-secret".into())
        );
    }
}
