use std::{
    collections::hash_map::DefaultHasher,
    collections::HashSet,
    hash::{Hash, Hasher},
    time::Duration,
};

use futures_util::future::Abortable;
use serde::Deserialize;
use tauri::{Manager, State};
use tokio::time::timeout;
use url::Url;

use crate::{
    error::AppError,
    export::{export_article, ExportFormat},
    models::{
        Article, KeyKind, ProviderSettings, SafetyReport, SearchEngine, SearchPage, SearchRegion,
        SearchResult, SettingsView,
    },
    providers::{FetchProvider, SearchProvider, SummaryProvider},
    research_skill, safety, search_assistant,
    state::AppState,
    window_shape,
};

const MAX_SEARCH_QUERY_CHARS: usize = 300;
const MAX_SUGGESTIONS: usize = 6;
const MAX_SUGGESTION_RESPONSE_BYTES: usize = 32 * 1024;
const SUGGESTION_TIMEOUT: Duration = Duration::from_millis(2500);
const CONFIGURED_SEARCH_TIMEOUT: Duration = Duration::from_secs(5);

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
    safety_api_key: Option<String>,
) -> Result<SettingsView, AppError> {
    state.save_settings(
        &settings,
        search_api_key.as_deref(),
        summary_api_key.as_deref(),
        safety_api_key.as_deref(),
    )
}

#[tauri::command]
pub fn clear_api_key(state: State<'_, AppState>, kind: KeyKind) -> Result<SettingsView, AppError> {
    state.vault.delete(kind)?;
    state.settings_view()
}

#[tauri::command]
pub fn get_research_skill(
    state: State<'_, AppState>,
) -> Result<research_skill::ResearchSkillView, AppError> {
    let settings = state.database.load_settings()?;
    Ok(research_skill::view(&settings))
}

#[tauri::command]
pub async fn search(
    state: State<'_, AppState>,
    query: String,
    limit: Option<usize>,
    page: Option<usize>,
) -> Result<SearchPage, AppError> {
    let query = query.trim();
    if query.is_empty() {
        return Err(AppError::Validation(
            "search query must not be empty".into(),
        ));
    }
    if query.chars().count() > MAX_SEARCH_QUERY_CHARS {
        return Err(AppError::Validation("search query is too long".into()));
    }

    let page_size = limit.unwrap_or(8);
    if !matches!(page_size, 8 | 12 | 15 | 20) {
        return Err(AppError::Validation(
            "search result count must be 8, 12, 15, or 20".into(),
        ));
    }
    let page = page.unwrap_or(1);
    if !(1..=10).contains(&page) {
        return Err(AppError::Validation(
            "search page must be between 1 and 10".into(),
        ));
    }

    let registration = state.replace_active_search()?;
    Abortable::new(search_page(&state, query, page, page_size), registration)
        .await
        .map_err(|_| AppError::Provider("search superseded by a newer query".into()))?
}

async fn search_page(
    state: &AppState,
    query: &str,
    page: usize,
    page_size: usize,
) -> Result<SearchPage, AppError> {
    if let Some(url) = parse_direct_url(query) {
        let mut hasher = DefaultHasher::new();
        url.hash(&mut hasher);
        return Ok(SearchPage {
            results: if page == 1 {
                vec![SearchResult {
                    id: format!("direct-{:x}", hasher.finish()),
                    title: url.host_str().unwrap_or(url.as_str()).to_owned(),
                    url: url.to_string(),
                    snippet: "直接打开此网址".into(),
                    provider: "Direct URL".into(),
                    region: SearchRegion::for_url(url.as_str()),
                }]
            } else {
                Vec::new()
            },
            page,
            page_size,
            has_more: false,
            assistant: None,
            notice: None,
        });
    }

    let settings = state.database.load_settings()?;
    let assistant_enabled = settings.search_assistant_enabled;
    let configured_search = !settings.search_api_url.trim().is_empty();
    let provider = state.search_provider(&settings)?;
    let mut results = if configured_search {
        match timeout(
            CONFIGURED_SEARCH_TIMEOUT,
            provider.search(query, page, page_size),
        )
        .await
        {
            Ok(Ok(results)) if !results.results.is_empty() => results,
            _ => {
                let fallback = state.built_in_search_provider(settings.search_engine);
                let mut results = fallback.search(query, page, page_size).await?;
                results.notice = Some("外接搜索 API 未返回可用结果，已自动切换到内置搜索。".into());
                results
            }
        }
    } else {
        provider.search(query, page, page_size).await?
    };
    if page >= 10 {
        results.has_more = false;
    }
    if assistant_enabled {
        results = search_assistant::apply(query, results);
    }
    prioritize_regions(&mut results);
    Ok(results)
}

fn parse_direct_url(query: &str) -> Option<Url> {
    let url = parse_url_query(query)?;
    crate::net::validate_static_public_url(url.as_str()).ok()
}

fn parse_url_query(query: &str) -> Option<Url> {
    let candidate = if query.contains("://") {
        query.to_owned()
    } else if !query.chars().any(char::is_whitespace) && query.contains('.') {
        format!("https://{query}")
    } else {
        return None;
    };

    Url::parse(&candidate).ok()
}

#[tauri::command]
pub async fn search_suggestions(
    state: State<'_, AppState>,
    query: String,
) -> Result<Vec<String>, AppError> {
    let query = query.trim();
    let engine = state.database.load_settings()?.search_engine;
    let registration = state.replace_active_suggestion()?;
    let Some(url) = suggestion_url(query, engine) else {
        return Ok(Vec::new());
    };

    let body = Abortable::new(
        timeout(
            SUGGESTION_TIMEOUT,
            state
                .http
                .get_search_suggestions(url, MAX_SUGGESTION_RESPONSE_BYTES),
        ),
        registration,
    )
    .await;
    Ok(match body {
        Ok(Ok(Ok(body))) => parse_suggestions(&body, query),
        _ => Vec::new(),
    })
}

fn suggestion_url(query: &str, engine: SearchEngine) -> Option<Url> {
    if !matches!(engine, SearchEngine::Aggregate | SearchEngine::Baidu)
        || query.is_empty()
        || query.chars().count() > MAX_SEARCH_QUERY_CHARS
        || query.contains("://")
        || query
            .get(..5)
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case("http:"))
        || query
            .get(..6)
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case("https:"))
        || parse_url_query(query).is_some()
    {
        return None;
    }

    let mut url = Url::parse("https://www.baidu.com/sugrec?prod=pc").ok()?;
    url.query_pairs_mut().append_pair("wd", query);
    Some(url)
}

#[derive(Deserialize)]
struct BaiduSuggestionResponse {
    #[serde(default)]
    g: Vec<BaiduSuggestion>,
}

#[derive(Deserialize)]
struct BaiduSuggestion {
    q: String,
}

fn parse_suggestions(body: &[u8], query: &str) -> Vec<String> {
    let Ok(response) = serde_json::from_slice::<BaiduSuggestionResponse>(body) else {
        return Vec::new();
    };

    let mut seen = HashSet::from([query.to_lowercase()]);
    response
        .g
        .iter()
        .map(|item| item.q.trim())
        .filter(|term| {
            !term.is_empty()
                && term.chars().count() <= MAX_SEARCH_QUERY_CHARS
                && !term.chars().any(char::is_control)
                && seen.insert(term.to_lowercase())
        })
        .take(MAX_SUGGESTIONS)
        .map(str::to_owned)
        .collect()
}

fn prioritize_regions(page: &mut SearchPage) {
    let Some(domestic_index) = page
        .results
        .iter()
        .position(|result| result.region == SearchRegion::Domestic)
    else {
        return;
    };
    let Some(international_index) = page
        .results
        .iter()
        .position(|result| result.region == SearchRegion::International)
    else {
        return;
    };

    if domestic_index == 0 && international_index == 1 {
        return;
    }

    let prioritized = page
        .results
        .iter()
        .enumerate()
        .filter(|(index, _)| *index != domestic_index && *index != international_index)
        .map(|(_, result)| result.clone())
        .collect::<Vec<_>>();
    let mut ordered = Vec::with_capacity(page.results.len());
    ordered.push(page.results[domestic_index].clone());
    ordered.push(page.results[international_index].clone());
    ordered.extend(prioritized);
    page.results = ordered;
}

#[cfg(test)]
mod tests {
    use super::{parse_direct_url, parse_suggestions, prioritize_regions, suggestion_url};
    use crate::models::{SearchEngine, SearchPage, SearchRegion, SearchResult};

    fn result(id: &str, url: &str) -> SearchResult {
        SearchResult {
            id: id.into(),
            title: id.into(),
            url: url.into(),
            snippet: String::new(),
            provider: "test".into(),
            region: SearchRegion::for_url(url),
        }
    }

    #[test]
    fn recognizes_public_url_queries() {
        assert_eq!(
            parse_direct_url("www.tsinghua.edu.cn/about")
                .expect("direct URL")
                .as_str(),
            "https://www.tsinghua.edu.cn/about"
        );
        assert!(parse_direct_url("rust web framework").is_none());
    }

    #[test]
    fn sends_encoded_keyword_queries_only() {
        let url = suggestion_url("重庆 & 旅游", SearchEngine::Aggregate).expect("keyword query");
        assert_eq!(url.host_str(), Some("www.baidu.com"));
        assert_eq!(url.path(), "/sugrec");
        assert_eq!(
            url.query_pairs().find(|(name, _)| name == "wd").unwrap().1,
            "重庆 & 旅游"
        );
        for query in [
            "",
            "www.example.com/path?token=secret",
            "https://name:secret@localhost/path",
            "127.0.0.1",
            "HTTPS:/",
        ] {
            assert!(
                suggestion_url(query, SearchEngine::Aggregate).is_none(),
                "{query}"
            );
        }
        assert!(suggestion_url(&"重".repeat(301), SearchEngine::Aggregate).is_none());
    }

    #[test]
    fn sends_baidu_suggestions_only_for_baidu_and_aggregate_search() {
        assert!(suggestion_url("tauri", SearchEngine::Baidu).is_some());
        for engine in [
            SearchEngine::Google,
            SearchEngine::Bing,
            SearchEngine::DuckDuckGo,
            SearchEngine::Mojeek,
            SearchEngine::Sogou,
        ] {
            assert!(suggestion_url("tauri", engine).is_none(), "{engine:?}");
        }
    }

    #[test]
    fn parses_and_limits_ranked_suggestions() {
        let response = serde_json::json!({
            "q": "tauri",
            "g": [
                { "q": "TAURI" },
                { "q": " Tauri tutorial " },
                { "q": "tauri tutorial" },
                { "q": "" },
                { "q": "\t\n" },
                { "q": "tauri\narchitecture" },
                { "q": "a".repeat(301) },
                { "q": "tauri docs" },
                { "q": "tauri 2" },
                { "q": "tauri windows" },
                { "q": "tauri 插件" },
                { "q": "tauri app" },
                { "q": "tauri packaging" }
            ]
        });
        assert_eq!(
            parse_suggestions(response.to_string().as_bytes(), "tauri"),
            [
                "Tauri tutorial",
                "tauri docs",
                "tauri 2",
                "tauri windows",
                "tauri 插件",
                "tauri app"
            ]
        );
        assert!(parse_suggestions(br#"{"q":"tauri"}"#, "tauri").is_empty());
        assert!(parse_suggestions(b"<html>", "tauri").is_empty());
    }

    #[test]
    fn places_one_result_from_each_region_first() {
        let mut page = SearchPage {
            results: vec![
                result("intl", "https://docs.python.org/3/"),
                result("other", "https://example.com/"),
                result("cn", "https://www.tsinghua.edu.cn/"),
            ],
            page: 1,
            page_size: 8,
            has_more: false,
            assistant: None,
            notice: None,
        };

        prioritize_regions(&mut page);

        assert_eq!(page.results[0].id, "cn");
        assert_eq!(page.results[1].id, "intl");
    }
}

#[tauri::command]
pub fn record_search(state: State<'_, AppState>, query: String) -> Result<(), AppError> {
    state.database.record_search(&query)
}

#[tauri::command]
pub async fn check_url_safety(
    state: State<'_, AppState>,
    urls: Vec<String>,
) -> Result<Vec<SafetyReport>, AppError> {
    let reports = urls
        .iter()
        .map(|url| safety::assess_url(url))
        .collect::<Vec<_>>();

    let Some((endpoint, key)) = state.safety_lookup()? else {
        return Ok(reports);
    };

    let client = state.http.clone();
    Ok(safety::with_reputation(&client, &endpoint, &key, &urls, reports).await)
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
pub fn delete_recent_search(
    state: State<'_, AppState>,
    query: String,
) -> Result<Vec<String>, AppError> {
    state.database.delete_search(&query)?;
    state.database.recent_searches(8)
}

#[tauri::command]
pub fn clear_recent_searches(state: State<'_, AppState>) -> Result<Vec<String>, AppError> {
    state.database.clear_searches()?;
    Ok(Vec::new())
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
