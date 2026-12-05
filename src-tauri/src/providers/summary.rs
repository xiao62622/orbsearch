use async_trait::async_trait;
use serde::Deserialize;
use url::Url;

use crate::{error::AppError, models::Article, net::SafeHttpClient, text::truncate_chars};

use super::SummaryProvider;

const MAX_SUMMARY_REQUEST_CHARS: usize = 18_000;
const MAX_SUMMARY_RESPONSE_BYTES: usize = 1024 * 1024;

#[derive(Deserialize)]
struct SummaryPayload {
    choices: Vec<SummaryChoice>,
}

#[derive(Deserialize)]
struct SummaryChoice {
    message: SummaryMessage,
}

#[derive(Deserialize)]
struct SummaryMessage {
    content: String,
}

pub struct ConfiguredSummaryProvider {
    client: SafeHttpClient,
    endpoint: String,
    model: String,
    api_key: Option<String>,
}

impl ConfiguredSummaryProvider {
    pub fn new(
        client: SafeHttpClient,
        endpoint: String,
        model: String,
        api_key: Option<String>,
    ) -> Self {
        Self {
            client,
            endpoint: normalize_chat_endpoint(&endpoint),
            model,
            api_key,
        }
    }
}

fn normalize_chat_endpoint(endpoint: &str) -> String {
    let Ok(mut url) = Url::parse(endpoint.trim()) else {
        return endpoint.to_owned();
    };
    let path = url.path().trim_end_matches('/');
    if path.ends_with("/v1") || path.ends_with("/api/v1") {
        url.set_path(&format!("{path}/chat/completions"));
    }
    url.to_string()
}

#[async_trait]
impl SummaryProvider for ConfiguredSummaryProvider {
    async fn summarize(&self, article: &Article) -> Result<String, AppError> {
        let excerpt = truncate_chars(&article.markdown, MAX_SUMMARY_REQUEST_CHARS);
        let payload = serde_json::to_vec(&serde_json::json!({
            "model": self.model,
            "temperature": 0.2,
            "messages": [
                {
                    "role": "system",
                    "content": "Summarize only the supplied public article text in its primary language. Use 3 to 5 concise sentences. Do not invent facts or claim access to content that is not present."
                },
                {
                    "role": "user",
                    "content": format!("Title: {}\nURL: {}\n\n{}", article.title, article.url, excerpt)
                }
            ]
        }))
        .map_err(|_| AppError::Provider("summary request could not be encoded".into()))?;
        let body = self
            .client
            .post_json(
                &self.endpoint,
                self.api_key.as_deref(),
                &payload,
                MAX_SUMMARY_RESPONSE_BYTES,
            )
            .await?;
        let payload: SummaryPayload = serde_json::from_slice(&body)
            .map_err(|_| AppError::Provider("summary API returned an invalid JSON shape".into()))?;
        let summary = payload
            .choices
            .into_iter()
            .next()
            .map(|choice| choice.message.content.trim().to_owned())
            .filter(|content| !content.is_empty())
            .ok_or_else(|| AppError::Provider("summary API returned no summary".into()))?;

        Ok(truncate_chars(&summary, 4000))
    }
}

#[cfg(test)]
mod tests {
    use super::normalize_chat_endpoint;

    #[test]
    fn expands_openai_compatible_base_urls() {
        assert_eq!(
            normalize_chat_endpoint("https://api.deepseek.com/v1"),
            "https://api.deepseek.com/v1/chat/completions"
        );
        assert_eq!(
            normalize_chat_endpoint("https://example.com/api/v1/"),
            "https://example.com/api/v1/chat/completions"
        );
        assert_eq!(
            normalize_chat_endpoint("https://example.com/v1/chat/completions"),
            "https://example.com/v1/chat/completions"
        );
    }
}
