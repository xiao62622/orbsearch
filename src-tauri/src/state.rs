use std::sync::Arc;

use crate::{
    database::Database,
    error::AppError,
    models::{KeyKind, ProviderSettings, SettingsView},
    secret::SecretVault,
};

pub struct AppState {
    pub database: Database,
    pub vault: Arc<dyn SecretVault>,
}

impl AppState {
    pub fn new(database: Database, vault: Arc<dyn SecretVault>) -> Self {
        Self { database, vault }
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
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::AppState;
    use crate::{
        database::Database,
        models::{KeyKind, ProviderSettings},
        secret::{MemoryVault, SecretVault},
    };

    #[test]
    fn reports_key_status_without_exposing_values() {
        let database = Database::in_memory().expect("database");
        let vault = Arc::new(MemoryVault::new());
        let state = AppState::new(database, vault.clone());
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
