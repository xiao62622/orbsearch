use std::{
    collections::hash_map::DefaultHasher,
    hash::{Hash, Hasher},
};

use async_trait::async_trait;
use futures_util::future::join_all;
use serde::Deserialize;

use crate::{
    error::AppError,
    models::SearchResult,
    net::SafeHttpClient,
    text::{collapse_whitespace, truncate_chars},
};

use super::SearchProvider;

const MAX_SEARCH_RESPONSE_BYTES: usize = 2 * 1024 * 1024;

#[derive(Deserialize)]
struct SearchApiItem {
    title: String,
    url: String,
    #[serde(default)]
    snippet: String,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum SearchPayload {
    Envelope { results: Vec<SearchApiItem> },
    List(Vec<SearchApiItem>),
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

    async fn search(&self, query: &str, limit: usize) -> Result<Vec<SearchResult>, AppError> {
        let limit = limit.clamp(1, 20);
        let payload = serde_json::to_vec(&serde_json::json!({
            "query": query,
            "limit": limit,
        }))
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
        let mut validation_jobs = Vec::with_capacity(items.len().min(limit));
        for item in items.into_iter().take(limit) {
            let client = self.client.clone();
            validation_jobs.push(async move {
                let is_public = client.validate_public_url(&item.url).await.is_ok();
                (item, is_public)
            });
        }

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
                url: item.url,
                snippet: truncate_chars(&collapse_whitespace(&item.snippet), 600),
                provider: self.name().to_owned(),
            });
        }

        Ok(results)
    }
}

fn parse_search_payload(body: &[u8]) -> Result<Vec<SearchApiItem>, AppError> {
    let payload: SearchPayload = serde_json::from_slice(body)
        .map_err(|_| AppError::Provider("search API returned an invalid JSON shape".into()))?;
    Ok(match payload {
        SearchPayload::Envelope { results } | SearchPayload::List(results) => results,
    })
}

#[cfg(test)]
mod tests {
    use super::parse_search_payload;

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
        assert!(parse_search_payload(br#"{"items":[]}"#).is_err());
    }
}
