use serde::{Deserialize, Serialize};
use url::Url;

use crate::error::AppError;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SearchEngine {
    #[default]
    Aggregate,
    Google,
    Bing,
    Baidu,
    DuckDuckGo,
    Mojeek,
    Sogou,
}

impl SearchEngine {
    pub fn from_id(id: &str) -> Option<Self> {
        [
            Self::Aggregate,
            Self::Google,
            Self::Bing,
            Self::Baidu,
            Self::DuckDuckGo,
            Self::Mojeek,
            Self::Sogou,
        ]
        .into_iter()
        .find(|engine| engine.id() == id)
    }

    pub const fn id(self) -> &'static str {
        match self {
            Self::Aggregate => "aggregate",
            Self::Google => "google",
            Self::Bing => "bing",
            Self::Baidu => "baidu",
            Self::DuckDuckGo => "duckduckgo",
            Self::Mojeek => "mojeek",
            Self::Sogou => "sogou",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderSettings {
    #[serde(default)]
    pub search_api_url: String,
    #[serde(default)]
    pub search_engine: SearchEngine,
    #[serde(default)]
    pub summary_api_url: String,
    #[serde(default)]
    pub summary_model: String,
    #[serde(default)]
    pub safety_api_url: String,
    #[serde(default)]
    pub app_proxy_url: String,
    #[serde(default = "default_results_per_page")]
    pub results_per_page: usize,
    #[serde(default = "default_search_assistant_enabled")]
    pub search_assistant_enabled: bool,
    #[serde(default)]
    pub research_enabled: bool,
    #[serde(default)]
    pub research_api_url: String,
    #[serde(default)]
    pub research_model: String,
}

impl ProviderSettings {
    pub fn validate(&self) -> Result<(), AppError> {
        validate_optional_https_url("search API", &self.search_api_url)?;
        validate_optional_https_url("summary API", &self.summary_api_url)?;
        validate_optional_https_url("safety API", &self.safety_api_url)?;
        validate_optional_https_url("research API", &self.research_api_url)?;
        crate::net::validate_proxy_url(&self.app_proxy_url)?;

        if self.summary_model.len() > 120 {
            return Err(AppError::Validation(
                "summary model name is too long".into(),
            ));
        }
        if self.research_model.len() > 120 {
            return Err(AppError::Validation(
                "research model name is too long".into(),
            ));
        }
        if !matches!(self.results_per_page, 8 | 12 | 15 | 20) {
            return Err(AppError::Validation(
                "results per page must be 8, 12, 15, or 20".into(),
            ));
        }

        Ok(())
    }
}

impl Default for ProviderSettings {
    fn default() -> Self {
        Self {
            search_api_url: String::new(),
            search_engine: SearchEngine::default(),
            summary_api_url: String::new(),
            summary_model: String::new(),
            safety_api_url: String::new(),
            app_proxy_url: String::new(),
            results_per_page: default_results_per_page(),
            search_assistant_enabled: default_search_assistant_enabled(),
            research_enabled: false,
            research_api_url: String::new(),
            research_model: String::new(),
        }
    }
}

fn default_results_per_page() -> usize {
    8
}

fn default_search_assistant_enabled() -> bool {
    true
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
    pub safety_key_configured: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SearchResult {
    pub id: String,
    pub title: String,
    pub url: String,
    pub snippet: String,
    pub provider: String,
    #[serde(default)]
    pub region: SearchRegion,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum SearchRegion {
    Domestic,
    #[default]
    International,
}

impl SearchRegion {
    pub fn for_url(value: &str) -> Self {
        let Some(host) = Url::parse(value)
            .ok()
            .and_then(|url| url.host_str().map(str::to_ascii_lowercase))
        else {
            return Self::International;
        };

        let host = host.trim_end_matches('.');
        let domestic = [
            "baidu.com",
            "bilibili.com",
            "csdn.net",
            "douban.com",
            "huawei.com",
            "jd.com",
            "sina.com",
            "sohu.com",
            "taobao.com",
            "tencent.com",
            "weibo.com",
            "xiaohongshu.com",
            "zhihu.com",
        ];

        if host.ends_with(".cn")
            || host.ends_with(".中国")
            || host.ends_with(".公司")
            || host.ends_with(".网络")
            || domestic
                .iter()
                .any(|suffix| host == *suffix || host.ends_with(&format!(".{suffix}")))
        {
            Self::Domestic
        } else {
            Self::International
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SearchPage {
    pub results: Vec<SearchResult>,
    pub page: usize,
    pub page_size: usize,
    pub has_more: bool,
    pub assistant: Option<SearchAssistantInfo>,
    #[serde(default)]
    pub notice: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SearchAssistantInfo {
    pub intent: String,
    pub label: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RiskLevel {
    Safe,
    Suspicious,
    Dangerous,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SafetyReport {
    pub url: String,
    pub level: RiskLevel,
    pub reasons: Vec<String>,
    pub source: String,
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
    Search,
    Summary,
    Safety,
}

impl KeyKind {
    pub fn account(self) -> &'static str {
        match self {
            Self::Search => "search-api-key",
            Self::Summary => "summary-api-key",
            Self::Safety => "safety-api-key",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{ProviderSettings, SearchRegion};

    #[test]
    fn classifies_domestic_and_international_result_urls() {
        assert_eq!(
            SearchRegion::for_url("https://www.tsinghua.edu.cn/"),
            SearchRegion::Domestic
        );
        assert_eq!(
            SearchRegion::for_url("https://docs.python.org/3/"),
            SearchRegion::International
        );
    }

    #[test]
    fn accepts_https_provider_urls() {
        let settings = ProviderSettings {
            search_api_url: "https://search.example.com/v1/search".into(),
            search_engine: Default::default(),
            summary_api_url: "https://summary.example.com/v1/chat".into(),
            summary_model: "reader-model".into(),
            safety_api_url: "https://safebrowsing.googleapis.com/v4/threatMatches:find".into(),
            app_proxy_url: String::new(),
            results_per_page: 15,
            search_assistant_enabled: true,
            research_enabled: false,
            research_api_url: String::new(),
            research_model: String::new(),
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

    #[test]
    fn accepts_only_supported_page_sizes() {
        let supported = ProviderSettings {
            results_per_page: 20,
            ..Default::default()
        };
        assert!(supported.validate().is_ok());

        let unsupported = ProviderSettings {
            results_per_page: 10,
            ..Default::default()
        };
        assert!(unsupported.validate().is_err());
    }
}
