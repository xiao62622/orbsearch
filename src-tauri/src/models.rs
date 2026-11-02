use serde::{Deserialize, Serialize};
use url::Url;

use crate::error::AppError;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderSettings {
    #[serde(default)]
    pub search_api_url: String,
    #[serde(default)]
    pub summary_api_url: String,
    #[serde(default)]
    pub summary_model: String,
}

impl ProviderSettings {
    pub fn validate(&self) -> Result<(), AppError> {
        validate_optional_https_url("search API", &self.search_api_url)?;
        validate_optional_https_url("summary API", &self.summary_api_url)?;

        if self.summary_model.len() > 120 {
            return Err(AppError::Validation(
                "summary model name is too long".into(),
            ));
        }

        Ok(())
    }
}

fn validate_optional_https_url(label: &str, value: &str) -> Result<(), AppError> {
    let value = value.trim();
    if value.is_empty() {
        return Ok(());
    }

    let url =
        Url::parse(value).map_err(|_| AppError::Validation(format!("{label} URL is invalid")))?;
    if url.scheme() != "https" {
        return Err(AppError::Validation(format!("{label} URL must use HTTPS")));
    }
    if url.host_str().is_none() {
        return Err(AppError::Validation(format!(
            "{label} URL must include a host"
        )));
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(AppError::Validation(format!(
            "{label} URL must not contain credentials"
        )));
    }
    if url.fragment().is_some() {
        return Err(AppError::Validation(format!(
            "{label} URL must not contain a fragment"
        )));
    }
    if crate::net::validate_static_public_url(value).is_err() {
        return Err(AppError::Validation(format!(
            "{label} URL must point to a public host"
        )));
    }

    Ok(())
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsView {
    pub settings: ProviderSettings,
    pub search_key_configured: bool,
    pub summary_key_configured: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SearchResult {
    pub id: String,
    pub title: String,
    pub url: String,
    pub snippet: String,
    pub provider: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Article {
    pub title: String,
    pub url: String,
    pub site_name: String,
    pub markdown: String,
    pub word_count: usize,
    pub summary: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum KeyKind {
    SearchApi,
    SummaryApi,
}

impl KeyKind {
    pub fn account(self) -> &'static str {
        match self {
            Self::SearchApi => "search-api-key",
            Self::SummaryApi => "summary-api-key",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::ProviderSettings;

    #[test]
    fn accepts_https_provider_urls() {
        let settings = ProviderSettings {
            search_api_url: "https://search.example.com/v1/search".into(),
            summary_api_url: "https://summary.example.com/v1/chat".into(),
            summary_model: "reader-model".into(),
        };

        assert!(settings.validate().is_ok());
    }

    #[test]
    fn rejects_insecure_or_credentialed_urls() {
        let insecure = ProviderSettings {
            search_api_url: "http://search.example.com/v1/search".into(),
            ..Default::default()
        };
        let credentialed = ProviderSettings {
            summary_api_url: "https://user:pass@summary.example.com/v1/chat".into(),
            ..Default::default()
        };

        assert!(insecure.validate().is_err());
        assert!(credentialed.validate().is_err());
    }
}
