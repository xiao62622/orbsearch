use std::{
    collections::hash_map::DefaultHasher,
    hash::{Hash, Hasher},
};

use async_trait::async_trait;
use futures_util::future::join_all;
use serde_json::{json, Value};
use url::Url;

use crate::{
    error::AppError,
    models::{SearchPage, SearchRegion, SearchResult},
    net::{SafeHttpClient, SearchUrlValidator},
    text::{collapse_whitespace, truncate_chars},
};

use super::SearchProvider;

const MAX_SEARCH_RESPONSE_BYTES: usize = 2 * 1024 * 1024;

struct SearchApiItem {
    title: String,
    url: String,
    snippet: String,
}

pub struct ConfiguredSearchProvider {
    client: SafeHttpClient,
    endpoint: String,
    api_key: Option<String>,
}

impl ConfiguredSearchProvider {
    pub fn new(client: SafeHttpClient, endpoint: String, api_key: Option<String>) -> Self {
        Self {
            client,
            endpoint,
            api_key,
        }
    }
}

#[async_trait]
impl SearchProvider for ConfiguredSearchProvider {
    fn name(&self) -> &str {
        "Configured Search API"
    }

    async fn search(
        &self,
        query: &str,
        page: usize,
        page_size: usize,
    ) -> Result<SearchPage, AppError> {
        if is_chat_completion_endpoint(&self.endpoint) {
            return Err(AppError::Provider(
                "configured search API points to a chat completion endpoint".into(),
            ));
        }

        let request_limit = page_size;
        let offset = page.saturating_sub(1).saturating_mul(page_size);
        let payload = serde_json::to_vec(&request_payload(
            &self.endpoint,
            query,
            page,
            request_limit,
            offset,
        ))
        .map_err(|_| AppError::Provider("search request could not be encoded".into()))?;
        let body = self
            .client
            .post_json(
                &self.endpoint,
                self.api_key.as_deref(),
                &payload,
                MAX_SEARCH_RESPONSE_BYTES,
            )
            .await?;
        let items = parse_search_payload(&body)?;
        let has_more = items.len() >= page_size;
        let validator = SearchUrlValidator::new(&self.client);
        let validation_jobs = items.into_iter().take(request_limit).map(|item| {
            let validator = &validator;
            async move {
                let is_public = validator.is_public(&item.url).await;
                (item, is_public)
            }
        });

        let mut results = Vec::new();
        for (index, (item, is_public)) in join_all(validation_jobs).await.into_iter().enumerate() {
            if !is_public {
                continue;
            }

            let title = collapse_whitespace(&item.title);
            let title = if title.is_empty() {
                "Untitled result".to_owned()
            } else {
                title
            };
            let mut hasher = DefaultHasher::new();
            item.url.hash(&mut hasher);
            results.push(SearchResult {
                id: format!("{index}-{:x}", hasher.finish()),
                title: truncate_chars(&title, 300),
                region: SearchRegion::for_url(&item.url),
                url: item.url,
                snippet: truncate_chars(&collapse_whitespace(&item.snippet), 600),
                provider: self.name().to_owned(),
            });
        }

        Ok(SearchPage {
            results,
            page,
            page_size,
            has_more,
            assistant: None,
            notice: None,
        })
    }
}

fn is_chat_completion_endpoint(endpoint: &str) -> bool {
    let Ok(url) = Url::parse(endpoint) else {
        return false;
    };
    let path = url.path().trim_end_matches('/');
    if path.ends_with("/chat/completions") {
        return true;
    }

    matches!(
        url.host_str().map(str::to_ascii_lowercase).as_deref(),
        Some("api.deepseek.com")
            | Some("api.openai.com")
            | Some("openrouter.ai")
            | Some("api.moonshot.cn")
    ) && (path.ends_with("/v1") || path.ends_with("/api/v1"))
}

fn request_payload(endpoint: &str, query: &str, page: usize, limit: usize, offset: usize) -> Value {
    let endpoint = endpoint.to_ascii_lowercase();
    if endpoint.contains("serper.dev") {
        return json!({
            "q": query,
            "num": limit,
            "page": page,
        });
    }
    if endpoint.contains("tavily.com") {
        return json!({
            "query": query,
            "max_results": limit,
            "page": page,
        });
    }

    json!({
        "query": query,
        "limit": limit,
        "page": page,
        "offset": offset,
    })
}

fn parse_search_payload(body: &[u8]) -> Result<Vec<SearchApiItem>, AppError> {
    let payload: Value = serde_json::from_slice(body)
        .map_err(|_| AppError::Provider("search API returned an invalid JSON shape".into()))?;
    let items = find_result_items(&payload, 0)
        .ok_or_else(|| AppError::Provider("search API returned an invalid JSON shape".into()))?;

    Ok(items.iter().filter_map(parse_search_item).collect())
}

fn find_result_items(value: &Value, depth: usize) -> Option<&[Value]> {
    if let Some(items) = value.as_array() {
        return Some(items);
    }
    if depth >= 2 {
        return None;
    }

    let object = value.as_object()?;
    for key in ["results", "organic", "items"] {
        if let Some(items) = object.get(key).and_then(Value::as_array) {
            return Some(items);
        }
    }
    for key in ["data", "web"] {
        if let Some(items) = object
            .get(key)
            .and_then(|value| find_result_items(value, depth + 1))
        {
            return Some(items);
        }
    }
    None
}

fn parse_search_item(value: &Value) -> Option<SearchApiItem> {
    let object = value.as_object()?;
    let url = string_field(object, &["url", "link", "href"])?;
    Some(SearchApiItem {
        title: string_field(object, &["title", "name"]).unwrap_or_default(),
        url,
        snippet: string_field(object, &["snippet", "content", "description", "text"])
            .unwrap_or_default(),
    })
}

fn string_field(object: &serde_json::Map<String, Value>, keys: &[&str]) -> Option<String> {
    keys.iter()
        .find_map(|key| object.get(*key).and_then(Value::as_str))
        .map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::{is_chat_completion_endpoint, parse_search_payload, request_payload};

    #[test]
    fn accepts_envelope_and_array_search_responses() {
        let envelope =
            br#"{"results":[{"title":"One","url":"https://example.com","snippet":"A"}]}"#;
        let array = br#"[{"title":"Two","url":"https://example.org","snippet":"B"}]"#;

        assert_eq!(parse_search_payload(envelope).expect("envelope").len(), 1);
        assert_eq!(parse_search_payload(array).expect("array").len(), 1);
    }

    #[test]
    fn rejects_unrecognized_search_responses() {
        assert!(parse_search_payload(br#"{"error":{"message":"bad request"}}"#).is_err());
    }

    #[test]
    fn accepts_common_provider_response_shapes() {
        let serper = br#"{"organic":[{"title":"One","link":"https://example.com","snippet":"A"}]}"#;
        let brave =
            br#"{"web":{"results":[{"title":"Two","url":"https://example.org","description":"B"}]}}"#;
        let tavily =
            br#"{"results":[{"title":"Three","url":"https://example.net","content":"C"}]}"#;

        assert_eq!(
            parse_search_payload(serper).expect("serper")[0].url,
            "https://example.com"
        );
        assert_eq!(parse_search_payload(brave).expect("brave")[0].snippet, "B");
        assert_eq!(
            parse_search_payload(tavily).expect("tavily")[0].snippet,
            "C"
        );
    }

    #[test]
    fn builds_provider_specific_request_fields() {
        let serper = request_payload("https://google.serper.dev/search", "rust", 2, 12, 12);
        let tavily = request_payload("https://api.tavily.com/search", "rust", 1, 8, 0);

        assert_eq!(serper["q"], "rust");
        assert_eq!(serper["num"], 12);
        assert_eq!(tavily["query"], "rust");
        assert_eq!(tavily["max_results"], 8);
    }

    #[test]
    fn recognizes_ai_chat_endpoints_as_search_api_misconfiguration() {
        assert!(is_chat_completion_endpoint("https://api.deepseek.com/v1"));
        assert!(is_chat_completion_endpoint(
            "https://example.com/v1/chat/completions"
        ));
        assert!(!is_chat_completion_endpoint(
            "https://search.example.com/v1/search"
        ));
    }
}
