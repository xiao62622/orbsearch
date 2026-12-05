use async_trait::async_trait;

use crate::{
    error::AppError,
    models::{Article, SearchPage},
};

mod crawler;
mod fetch;
mod search;
mod summary;

pub use crawler::BuiltInSearchProvider;
pub use fetch::HttpPageProvider;
pub use search::ConfiguredSearchProvider;
pub use summary::ConfiguredSummaryProvider;

#[async_trait]
pub trait SearchProvider: Send + Sync {
    fn name(&self) -> &str;
    async fn search(
        &self,
        query: &str,
        page: usize,
        page_size: usize,
    ) -> Result<SearchPage, AppError>;
}

#[async_trait]
pub trait FetchProvider: Send + Sync {
    async fn fetch(&self, url: &str) -> Result<Article, AppError>;
}

#[async_trait]
pub trait SummaryProvider: Send + Sync {
    async fn summarize(&self, article: &Article) -> Result<String, AppError>;
}
