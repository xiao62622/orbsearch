use async_trait::async_trait;

use crate::{article::extract_article, error::AppError, models::Article, net::SafeHttpClient};

use super::FetchProvider;

const MAX_HTML_BYTES: usize = 5 * 1024 * 1024;

pub struct HttpPageProvider {
    client: SafeHttpClient,
}

impl HttpPageProvider {
    pub fn new(client: SafeHttpClient) -> Self {
        Self { client }
    }
}

#[async_trait]
impl FetchProvider for HttpPageProvider {
    async fn fetch(&self, url: &str) -> Result<Article, AppError> {
        let page = self.client.fetch_html(url, MAX_HTML_BYTES).await?;
        extract_article(&page.html, &page.final_url)
    }
}
