use std::{
    collections::{hash_map::DefaultHasher, HashSet, VecDeque},
    future::Future,
    hash::{Hash, Hasher},
    time::Duration,
};

use async_trait::async_trait;
use futures_util::{stream, stream::FuturesUnordered, StreamExt};
use quick_xml::{
    events::{BytesText, Event},
    Reader,
};
use scraper::{ElementRef, Html, Selector};
use tokio::time::{sleep_until, timeout, Instant};
use url::Url;

use crate::{
    error::AppError,
    models::{SearchEngine, SearchPage, SearchRegion, SearchResult},
    net::{validate_static_public_url, SafeHttpClient, SearchUrlValidator},
    text::{collapse_whitespace, truncate_chars},
};

use super::SearchProvider;

const MAX_SEARCH_RESPONSE_BYTES: usize = 2 * 1024 * 1024;
const SEARCH_TIMEOUT: Duration = Duration::from_secs(3);
const MAX_SEARCH_TIMEOUT: Duration = Duration::from_secs(7);
const EXTRA_PAGE_TIMEOUT: Duration = Duration::from_secs(1);
const ENGINE_TIMEOUT: Duration = Duration::from_millis(2400);
const VALIDATION_TIMEOUT: Duration = Duration::from_millis(700);
const VALIDATION_CONCURRENCY: usize = 20;
const ADDITIONAL_ENGINE_WAIT: Duration = Duration::from_millis(350);
const MAX_TITLE_CHARS: usize = 300;
const MAX_SNIPPET_CHARS: usize = 600;
const SEARCH_USER_AGENT_LABEL: &str = "Built-in Web Search";
const ESTIMATED_RESULTS_PER_ENGINE_PAGE: usize = 10;
const MAX_ENGINE_PAGES_PER_REQUEST: usize = 8;

const ALL_ENGINES: [CrawlEngine; 5] = [
    CrawlEngine::BingRss,
    CrawlEngine::Baidu,
    CrawlEngine::DuckDuckGoHtml,
    CrawlEngine::Mojeek,
    CrawlEngine::Sogou,
];

#[derive(Debug, Clone, PartialEq, Eq)]
struct CrawledResult {
    title: String,
    url: String,
    snippet: String,
}

type EnginePage = (usize, usize, Vec<CrawledResult>);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CrawlEngine {
    Google,
    BingRss,
    Baidu,
    DuckDuckGoHtml,
    Mojeek,
    Sogou,
}

impl CrawlEngine {
    fn url(self, query: &str, page: usize) -> Result<Url, AppError> {
        let (endpoint, parameter) = match self {
            Self::Google => ("https://www.google.com/search", "q"),
            Self::BingRss => ("https://www.bing.com/search?format=rss", "q"),
            Self::Baidu => ("https://www.baidu.com/s", "wd"),
            Self::DuckDuckGoHtml => ("https://html.duckduckgo.com/html/", "q"),
            Self::Mojeek => ("https://www.mojeek.com/search", "q"),
            Self::Sogou => ("https://www.sogou.com/web", "query"),
        };
        let mut url = Url::parse(endpoint)
            .map_err(|_| AppError::Provider("built-in search endpoint is invalid".into()))?;
        let offset = page.saturating_sub(1).saturating_mul(10);
        let mut parameters = url.query_pairs_mut();
        parameters.append_pair(parameter, query);
        match self {
            Self::Google => {
                parameters.append_pair("start", &offset.to_string());
            }
            Self::BingRss => {
                parameters.append_pair("first", &(offset + 1).to_string());
                parameters.append_pair("count", "50");
            }
            Self::Baidu => {
                parameters.append_pair("pn", &offset.to_string());
                parameters.append_pair("rn", "20");
            }
            Self::DuckDuckGoHtml | Self::Mojeek => {
                parameters.append_pair("s", &offset.to_string());
            }
            Self::Sogou => {
                parameters.append_pair("page", &page.to_string());
            }
        }
        drop(parameters);
        Ok(url)
    }

    fn label(self) -> &'static str {
        match self {
            Self::Google => "Google",
            Self::BingRss => "Bing",
            Self::Baidu => "Baidu",
            Self::DuckDuckGoHtml => "DuckDuckGo",
            Self::Mojeek => "Mojeek",
            Self::Sogou => "Sogou",
        }
    }

    fn parse(self, body: &str, base_url: &Url) -> Vec<CrawledResult> {
        match self {
            Self::Google => parse_google(body, base_url),
            Self::BingRss => parse_rss(body),
            Self::Baidu => parse_block_results(
                body,
                "div.result, div.result-op, div.c-container",
                "h3 a, .t a",
                ".c-abstract, .c-span-last, [class*=\"content-right\"]",
                base_url,
            ),
            Self::DuckDuckGoHtml => parse_duckduckgo(body, base_url, false),
            Self::Mojeek => {
                parse_block_results(body, "ul.results-standard > li", "h2 a", "p.s", base_url)
            }
            Self::Sogou => parse_block_results(
                body,
                ".vrwrap, .rb, .results .result",
                "h3 a, .vr-title a",
                ".str-text-info, .text-layout, .space-txt, .str_info",
                base_url,
            ),
        }
    }
}

pub struct BuiltInSearchProvider {
    client: SafeHttpClient,
    engines: &'static [CrawlEngine],
}

impl BuiltInSearchProvider {
    pub fn new(client: SafeHttpClient, selection: SearchEngine) -> Self {
        let engines: &'static [CrawlEngine] = match selection {
            SearchEngine::Aggregate => &ALL_ENGINES,
            SearchEngine::Google => &[CrawlEngine::Google],
            SearchEngine::Bing => &[CrawlEngine::BingRss],
            SearchEngine::Baidu => &[CrawlEngine::Baidu],
            SearchEngine::DuckDuckGo => &[CrawlEngine::DuckDuckGoHtml],
            SearchEngine::Mojeek => &[CrawlEngine::Mojeek],
            SearchEngine::Sogou => &[CrawlEngine::Sogou],
        };
        Self { client, engines }
    }

    async fn collect_candidates(
        &self,
        query: &str,
        pages_per_engine: usize,
        needed: usize,
    ) -> (bool, Vec<(CrawledResult, CrawlEngine)>) {
        let pages = stream::iter(self.engines.iter().copied().enumerate()).flat_map_unordered(
            self.engines.len(),
            |(engine_index, engine)| {
                Box::pin(
                    stream::iter(1..=pages_per_engine).then(move |page| async move {
                        let results =
                            timeout(ENGINE_TIMEOUT, self.search_engine(engine, query, page))
                                .await
                                .ok()
                                .flatten()
                                .unwrap_or_default();
                        (engine_index, page, results)
                    }),
                )
            },
        );
        let budget = (SEARCH_TIMEOUT + EXTRA_PAGE_TIMEOUT * (pages_per_engine as u32 - 1))
            .min(MAX_SEARCH_TIMEOUT);
        let validator = SearchUrlValidator::new(&self.client);
        collect_validated_candidates(self.engines, pages, needed, budget, |url| {
            let validator = &validator;
            async move { validator.is_public(&url).await.then_some(url) }
        })
        .await
    }

    async fn search_engine(
        &self,
        engine: CrawlEngine,
        query: &str,
        page: usize,
    ) -> Option<Vec<CrawledResult>> {
        let url = engine.url(query, page).ok()?;
        let page = self
            .client
            .fetch_search_html(url.as_str(), MAX_SEARCH_RESPONSE_BYTES)
            .await
            .ok()?;
        let results = engine.parse(&page.html, &page.final_url);
        (!results.is_empty()).then_some(results)
    }
}

async fn collect_validated_candidates<F>(
    engines: &[CrawlEngine],
    pages: impl stream::Stream<Item = EnginePage>,
    needed: usize,
    budget: Duration,
    validate: impl Fn(String) -> F,
) -> (bool, Vec<(CrawledResult, CrawlEngine)>)
where
    F: Future<Output = Option<String>>,
{
    futures_util::pin_mut!(pages);
    let mut grouped_pages = vec![Vec::new(); engines.len()];
    let mut seen = HashSet::new();
    let mut accepted = HashSet::new();
    let mut pending = VecDeque::new();
    let mut validations = FuturesUnordered::new();
    let mut pages_done = false;
    let mut deadline = Instant::now() + budget;

    loop {
        while validations.len() < VALIDATION_CONCURRENCY {
            let Some(url) = pending.pop_front() else {
                break;
            };
            validations.push(timeout(VALIDATION_TIMEOUT, validate(url)));
        }
        if pages_done && validations.is_empty() {
            break;
        }

        tokio::select! {
            _ = sleep_until(deadline) => break,
            page = pages.next(), if !pages_done => {
                let Some((engine, page, results)) = page else {
                    pages_done = true;
                    continue;
                };
                if results.is_empty() {
                    continue;
                }
                for item in &results {
                    if seen.insert(item.url.clone()) {
                        pending.push_back(item.url.clone());
                    }
                }
                grouped_pages[engine].push((page, results));
            }
            result = validations.next(), if !validations.is_empty() => {
                if let Some(Ok(Some(url))) = result {
                    accepted.insert(url);
                    if accepted.len() == needed {
                        deadline = deadline.min(Instant::now() + ADDITIONAL_ENGINE_WAIT);
                    }
                }
            }
        }
    }

    let groups = grouped_pages
        .into_iter()
        .map(|mut pages| {
            pages.sort_by_key(|(page, _)| *page);
            pages
                .into_iter()
                .flat_map(|(_, results)| results)
                .filter(|result| accepted.contains(&result.url))
                .collect()
        })
        .collect();
    (seen.is_empty(), interleave_candidates(engines, groups))
}

fn interleave_candidates(
    engines: &[CrawlEngine],
    groups: Vec<Vec<CrawledResult>>,
) -> Vec<(CrawledResult, CrawlEngine)> {
    let mut cursors = vec![0usize; groups.len()];
    let mut seen = HashSet::new();
    let mut candidates = Vec::new();

    loop {
        let mut added = false;
        for (engine_index, group) in groups.iter().enumerate() {
            while cursors[engine_index] < group.len() {
                let item = &group[cursors[engine_index]];
                cursors[engine_index] += 1;
                if seen.insert(item.url.clone()) {
                    candidates.push((item.clone(), engines[engine_index]));
                    added = true;
                    break;
                }
            }
        }
        if !added {
            break;
        }
    }

    candidates
}

#[async_trait]
impl SearchProvider for BuiltInSearchProvider {
    fn name(&self) -> &str {
        SEARCH_USER_AGENT_LABEL
    }

    async fn search(
        &self,
        query: &str,
        page: usize,
        page_size: usize,
    ) -> Result<SearchPage, AppError> {
        let offset = page.saturating_sub(1).saturating_mul(page_size);
        let needed = offset.saturating_add(page_size).saturating_add(1);
        let estimated_per_round = ESTIMATED_RESULTS_PER_ENGINE_PAGE * self.engines.len();
        let pages_per_engine = needed
            .div_ceil(estimated_per_round)
            .max(page)
            .clamp(1, MAX_ENGINE_PAGES_PER_REQUEST);
        let (no_engine_results, candidates) = self
            .collect_candidates(query, pages_per_engine, needed)
            .await;

        if no_engine_results {
            return Err(AppError::Provider(
                "built-in web search is temporarily unavailable".into(),
            ));
        }

        if candidates.is_empty() {
            return Err(AppError::Provider(
                "built-in web search returned no public results".into(),
            ));
        }

        let has_more = candidates.len() > offset.saturating_add(page_size);
        let results = candidates
            .into_iter()
            .skip(offset)
            .take(page_size)
            .enumerate()
            .map(|(index, (item, engine))| {
                let title = collapse_whitespace(&item.title);
                let title = if title.is_empty() {
                    "Untitled result".to_owned()
                } else {
                    title
                };
                let mut hasher = DefaultHasher::new();
                item.url.hash(&mut hasher);
                SearchResult {
                    id: format!("{}-{:x}", offset + index, hasher.finish()),
                    title: truncate_chars(&title, MAX_TITLE_CHARS),
                    region: SearchRegion::for_url(&item.url),
                    url: item.url,
                    snippet: truncate_chars(&collapse_whitespace(&item.snippet), MAX_SNIPPET_CHARS),
                    provider: format!("{SEARCH_USER_AGENT_LABEL} ({})", engine.label()),
                }
            })
            .collect();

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

fn parse_google(body: &str, base_url: &Url) -> Vec<CrawledResult> {
    if base_url.scheme() != "https"
        || !is_google_search_host(base_url)
        || base_url.path() != "/search"
    {
        return Vec::new();
    }

    let document = Html::parse_document(body);
    let links = Selector::parse(
        "#search a[href]:has(h3), #rso a[href]:has(h3), #search h3 a[href], #rso h3 a[href]",
    )
    .expect("Google result link selector");
    let heading = Selector::parse("h3").expect("Google result title selector");
    let block =
        Selector::parse(".tF2Cxc, .g, .MjjYud, .Gx5Zad").expect("Google result block selector");
    let snippet = Selector::parse(".VwiC3b, .IsZvec, .st").expect("Google result snippet selector");
    let verification = Selector::parse(
        "#captcha-form, iframe[src*='/recaptcha/'], form[action*='consent.google.com']",
    )
    .expect("Google verification selector");
    if document.select(&verification).next().is_some() {
        return Vec::new();
    }

    document
        .select(&links)
        .filter_map(|link| {
            let url = google_result_url(link.attr("href")?, base_url)?;
            let mut ancestors = link.ancestors().filter_map(ElementRef::wrap);
            let title = element_text(
                link.select(&heading)
                    .next()
                    .or_else(|| ancestors.clone().find(|element| heading.matches(element)))?,
            );
            if title.is_empty() {
                return None;
            }
            let snippet = ancestors
                .find(|element| block.matches(element))
                .and_then(|element| element.select(&snippet).next())
                .map(element_text)
                .unwrap_or_default();
            Some(CrawledResult {
                title,
                url: url.into(),
                snippet,
            })
        })
        .collect()
}

fn is_google_search_host(url: &Url) -> bool {
    matches!(url.host_str(), Some("www.google.com" | "google.com"))
}

fn google_result_url(href: &str, base_url: &Url) -> Option<Url> {
    let mut url = base_url.join(href).ok()?;
    if is_google_search_host(&url) && url.path() == "/url" {
        let destination = ["url", "q"].into_iter().find_map(|parameter| {
            url.query_pairs()
                .find(|(name, value)| name == parameter && !value.is_empty())
                .map(|(_, value)| value.into_owned())
        })?;
        url = Url::parse(&destination).ok()?;
    }
    if is_google_search_host(&url) && matches!(url.path(), "/search" | "/url") {
        return None;
    }
    validate_static_public_url(url.as_str()).ok()
}

fn parse_block_results(
    body: &str,
    block_selector: &str,
    link_selector: &str,
    snippet_selector: &str,
    base_url: &Url,
) -> Vec<CrawledResult> {
    let document = Html::parse_document(body);
    let Ok(block_selector) = Selector::parse(block_selector) else {
        return Vec::new();
    };
    let Ok(link_selector) = Selector::parse(link_selector) else {
        return Vec::new();
    };
    let snippet_selector = Selector::parse(snippet_selector).ok();

    document
        .select(&block_selector)
        .filter_map(|block| {
            let link = block.select(&link_selector).next()?;
            let href = link.value().attr("href")?;
            let url = resolve_result_url(href, base_url)?;
            let snippet = snippet_selector
                .as_ref()
                .and_then(|selector| block.select(selector).next())
                .map(element_text)
                .unwrap_or_default();
            Some(CrawledResult {
                title: element_text(link),
                url,
                snippet,
            })
        })
        .collect()
}

fn parse_duckduckgo(body: &str, base_url: &Url, lite: bool) -> Vec<CrawledResult> {
    let document = Html::parse_document(body);
    let link_selector = if lite {
        Selector::parse("a.result-link")
    } else {
        Selector::parse("a.result__a")
    };
    let snippet_selector = if lite {
        Selector::parse(".result-snippet")
    } else {
        Selector::parse(".result__snippet")
    };
    let (Ok(link_selector), Ok(snippet_selector)) = (link_selector, snippet_selector) else {
        return Vec::new();
    };

    let links = document.select(&link_selector).collect::<Vec<_>>();
    let snippets = document
        .select(&snippet_selector)
        .map(element_text)
        .collect::<Vec<_>>();
    links
        .into_iter()
        .enumerate()
        .filter_map(|(index, link)| {
            let href = link.value().attr("href")?;
            let url = resolve_result_url(href, base_url)?;
            Some(CrawledResult {
                title: element_text(link),
                url,
                snippet: snippets.get(index).cloned().unwrap_or_default(),
            })
        })
        .collect()
}

fn parse_rss(body: &str) -> Vec<CrawledResult> {
    let mut reader = Reader::from_str(body);
    let mut in_item = false;
    let mut field = None;
    let mut title = String::new();
    let mut link = String::new();
    let mut description = String::new();
    let mut results = Vec::new();

    loop {
        match reader.read_event() {
            Ok(Event::Start(event)) => match event.local_name().as_ref() {
                "item" => {
                    in_item = true;
                    title.clear();
                    link.clear();
                    description.clear();
                }
                "title" if in_item => field = Some(RssField::Title),
                "link" if in_item => field = Some(RssField::Link),
                "description" if in_item => field = Some(RssField::Description),
                _ => {}
            },
            Ok(Event::Text(text)) => {
                if in_item {
                    append_rss_text(&mut title, &mut link, &mut description, field, &text);
                }
            }
            Ok(Event::CData(text)) => {
                if in_item {
                    append_rss_text(&mut title, &mut link, &mut description, field, &text);
                }
            }
            Ok(Event::GeneralRef(reference)) => {
                if in_item {
                    if let Some(value) = decode_xml_reference(reference.as_ref()) {
                        append_field(&mut title, &mut link, &mut description, field, &value);
                    }
                }
            }
            Ok(Event::End(event)) => match event.local_name().as_ref() {
                "title" | "link" | "description" => field = None,
                "item" => {
                    in_item = false;
                    let url = collapse_whitespace(&link);
                    if !url.is_empty() {
                        results.push(CrawledResult {
                            title: collapse_whitespace(&title),
                            url,
                            snippet: html_to_text(&description),
                        });
                    }
                }
                _ => {}
            },
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }

    results
}

fn append_rss_text(
    title: &mut String,
    link: &mut String,
    description: &mut String,
    field: Option<RssField>,
    text: &impl RssText,
) {
    append_field(title, link, description, field, &text.as_str());
}

fn append_field(
    title: &mut String,
    link: &mut String,
    description: &mut String,
    field: Option<RssField>,
    value: &str,
) {
    match field {
        Some(RssField::Title) => title.push_str(value),
        Some(RssField::Link) => link.push_str(value),
        Some(RssField::Description) => description.push_str(value),
        None => {}
    }
}

trait RssText {
    fn as_str(&self) -> std::borrow::Cow<'_, str>;
}

impl RssText for BytesText<'_> {
    fn as_str(&self) -> std::borrow::Cow<'_, str> {
        self.xml_content(quick_xml::XmlVersion::Implicit1_0)
    }
}

impl RssText for quick_xml::events::BytesCData<'_> {
    fn as_str(&self) -> std::borrow::Cow<'_, str> {
        self.xml_content(quick_xml::XmlVersion::Implicit1_0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RssField {
    Title,
    Link,
    Description,
}

fn decode_xml_reference(reference: &str) -> Option<String> {
    if let Some(value) = reference
        .strip_prefix("#x")
        .and_then(|value| u32::from_str_radix(value, 16).ok())
        .and_then(char::from_u32)
    {
        return Some(value.to_string());
    }
    if let Some(value) = reference
        .strip_prefix('#')
        .and_then(|value| value.parse::<u32>().ok())
        .and_then(char::from_u32)
    {
        return Some(value.to_string());
    }
    quick_xml::escape::resolve_xml_entity(reference).map(str::to_owned)
}

fn element_text(element: scraper::ElementRef<'_>) -> String {
    collapse_whitespace(&element.text().collect::<String>())
}

fn html_to_text(value: &str) -> String {
    if value.trim().is_empty() {
        return String::new();
    }
    let fragment = Html::parse_fragment(value);
    collapse_whitespace(&fragment.root_element().text().collect::<String>())
}

fn resolve_result_url(href: &str, base_url: &Url) -> Option<String> {
    let resolved = base_url.join(href).ok()?;
    let url = if resolved
        .host_str()
        .is_some_and(|host| host.ends_with("duckduckgo.com"))
        && resolved.path().starts_with("/l/")
    {
        resolved
            .query_pairs()
            .find(|(key, _)| key == "uddg")
            .and_then(|(_, value)| Url::parse(&value).ok())?
    } else {
        resolved
    };

    if !matches!(url.scheme(), "http" | "https")
        || url.host_str().is_none()
        || (url
            .host_str()
            .is_some_and(|host| host.ends_with("duckduckgo.com"))
            && url.path().starts_with("/l/"))
    {
        return None;
    }
    Some(url.to_string())
}

#[cfg(test)]
mod tests {
    use std::{future::pending, time::Duration};

    use super::{
        collect_validated_candidates, interleave_candidates, parse_block_results, parse_duckduckgo,
        parse_rss, BuiltInSearchProvider, CrawlEngine, CrawledResult, SearchEngine, ALL_ENGINES,
    };
    use crate::net::SafeHttpClient;
    use futures_util::{stream, StreamExt};
    use tokio::time::{sleep, timeout};
    use url::Url;

    fn crawled(title: &str, url: &str) -> CrawledResult {
        CrawledResult {
            title: title.into(),
            url: url.into(),
            snippet: String::new(),
        }
    }

    #[test]
    fn interleaves_engines_and_removes_duplicate_urls() {
        let candidates = interleave_candidates(
            &ALL_ENGINES,
            vec![
                vec![
                    crawled("Bing one", "https://example.com/one"),
                    crawled("Bing two", "https://example.com/two"),
                ],
                vec![
                    crawled("Baidu duplicate", "https://example.com/one"),
                    crawled("Baidu two", "https://example.org/two"),
                ],
                vec![crawled("DuckDuckGo one", "https://example.net/one")],
            ],
        );

        assert_eq!(
            candidates
                .iter()
                .map(|(item, engine)| (item.title.as_str(), *engine))
                .collect::<Vec<_>>(),
            vec![
                ("Bing one", CrawlEngine::BingRss),
                ("Baidu two", CrawlEngine::Baidu),
                ("DuckDuckGo one", CrawlEngine::DuckDuckGoHtml),
                ("Bing two", CrawlEngine::BingRss),
            ]
        );
    }

    #[tokio::test]
    async fn uses_only_the_selected_crawler_and_labels_its_results() {
        let client = SafeHttpClient::new();
        let provider = BuiltInSearchProvider::new(client.clone(), SearchEngine::Aggregate);
        assert_eq!(provider.engines, &ALL_ENGINES);
        for (selection, engine) in [
            (SearchEngine::Google, CrawlEngine::Google),
            (SearchEngine::Bing, CrawlEngine::BingRss),
            (SearchEngine::Baidu, CrawlEngine::Baidu),
            (SearchEngine::DuckDuckGo, CrawlEngine::DuckDuckGoHtml),
            (SearchEngine::Mojeek, CrawlEngine::Mojeek),
            (SearchEngine::Sogou, CrawlEngine::Sogou),
        ] {
            let provider = BuiltInSearchProvider::new(client.clone(), selection);
            assert_eq!(provider.engines, &[engine]);

            let page =
                stream::iter([(0, 1, vec![crawled("Chosen result", "https://example.com/")])]);
            let (_, results) = collect_validated_candidates(
                provider.engines,
                page,
                1,
                Duration::from_secs(1),
                |url| async move { Some(url) },
            )
            .await;
            assert_eq!(results.len(), 1);
            assert_eq!(results[0].1, engine);
        }
    }

    #[test]
    fn builds_google_search_url_with_encoded_query_and_offset() {
        let url = CrawlEngine::Google
            .url("Rust & 中文", 3)
            .expect("Google URL");
        assert_eq!(
            url.as_str(),
            "https://www.google.com/search?q=Rust+%26+%E4%B8%AD%E6%96%87&start=20"
        );
    }

    #[test]
    fn parses_google_results_and_skips_non_public_or_internal_links() {
        let body = r#"
          <a href="https://example.com/navigation"><h3>Outside results</h3></a>
          <div id="rso">
            <div class="tF2Cxc">
              <a href="https://example.com/rust"><cite>example.com</cite><h3>Rust &amp; Tauri</h3></a>
              <div class="VwiC3b">A <em>desktop</em> guide.</div>
            </div>
            <div class="Gx5Zad">
              <h3><a href="/url?url=https%3A%2F%2Fexample.org%2Fguide%3Flang%3Dzh&amp;q=unused">Tauri 文档</a></h3>
              <span class="st">适合入门读者。</span>
            </div>
            <div class="g"><a href="/url?q=https%3A%2F%2Fexample.net%2F"><h3>Public Result</h3></a></div>
            <a href="/search?q=other"><h3>Related search</h3></a>
            <a href="/url?q=http%3A%2F%2F127.0.0.1"><h3>Private destination</h3></a>
            <a href="https://user:pass@example.com/"><h3>Credentials</h3></a>
            <a href="javascript:alert(0)"><h3>Script</h3></a>
          </div>"#;
        let base = Url::parse("https://www.google.com/search?q=rust").expect("url");

        assert_eq!(
            CrawlEngine::Google.parse(body, &base),
            [
                CrawledResult {
                    title: "Rust & Tauri".into(),
                    url: "https://example.com/rust".into(),
                    snippet: "A desktop guide.".into(),
                },
                CrawledResult {
                    title: "Tauri 文档".into(),
                    url: "https://example.org/guide?lang=zh".into(),
                    snippet: "适合入门读者。".into(),
                },
                crawled("Public Result", "https://example.net/"),
            ]
        );
    }

    #[test]
    fn skips_google_results_on_verification_pages() {
        let body = r#"
          <form id="captcha-form"></form>
          <div id="search"><a href="https://example.com/"><h3>Not a result</h3></a></div>"#;
        let base = Url::parse("https://www.google.com/search?q=rust").expect("url");
        assert!(CrawlEngine::Google.parse(body, &base).is_empty());

        let redirected = Url::parse("https://consent.google.com/search").expect("url");
        assert!(CrawlEngine::Google.parse(body, &redirected).is_empty());
    }

    #[tokio::test]
    async fn returns_validated_results_without_waiting_for_a_slow_engine_or_dns_lookup() {
        let pages = stream::iter([
            (1, 1, vec![crawled("Baidu", "https://example.cn/")]),
            (
                0,
                1,
                vec![
                    crawled("Slow DNS", "https://slow.example.com/"),
                    crawled("Bing", "https://example.com/"),
                ],
            ),
        ])
        .chain(stream::pending());
        let (no_engine_results, candidates) = timeout(
            Duration::from_secs(1),
            collect_validated_candidates(
                &ALL_ENGINES,
                pages,
                2,
                Duration::from_secs(3),
                |url| async move {
                    if url.contains("slow.example.com") {
                        return pending().await;
                    }
                    Some(url)
                },
            ),
        )
        .await
        .expect("a complete page should return shortly after its links pass validation");

        assert!(!no_engine_results);
        assert_eq!(
            candidates
                .into_iter()
                .map(|(item, _)| item.title)
                .collect::<Vec<_>>(),
            ["Bing", "Baidu"]
        );
    }

    #[tokio::test]
    async fn waits_for_more_candidates_when_earlier_results_fail_validation() {
        let early = stream::iter([(
            0,
            1,
            vec![
                crawled("Unusable", "http://127.0.0.1/"),
                crawled("Bing", "https://example.com/"),
            ],
        )]);
        let later = stream::once(async {
            sleep(Duration::from_millis(450)).await;
            (1, 1, vec![crawled("Baidu", "https://example.cn/")])
        });
        let (_, candidates) = collect_validated_candidates(
            &ALL_ENGINES,
            early.chain(later),
            2,
            Duration::from_secs(2),
            |url| async move { (!url.contains("127.0.0.1")).then_some(url) },
        )
        .await;

        assert_eq!(
            candidates
                .into_iter()
                .map(|(item, _)| item.title)
                .collect::<Vec<_>>(),
            ["Bing", "Baidu"]
        );
    }

    #[test]
    fn builds_engine_urls_for_the_requested_page() {
        let bing = CrawlEngine::BingRss
            .url("tauri desktop", 3)
            .expect("bing url");
        let baidu = CrawlEngine::Baidu.url("tauri", 2).expect("baidu url");

        assert_eq!(
            bing.query_pairs()
                .find(|(key, _)| key == "first")
                .map(|(_, value)| value.into_owned()),
            Some("21".into())
        );
        assert_eq!(
            baidu
                .query_pairs()
                .find(|(key, _)| key == "pn")
                .map(|(_, value)| value.into_owned()),
            Some("10".into())
        );
    }

    #[test]
    fn parses_bing_rss_results() {
        let body = r#"<?xml version="1.0"?>
            <rss><channel><item>
              <title>Tauri &amp; Rust</title>
              <link>https://example.com/tauri</link>
              <description><![CDATA[<b>Desktop</b> apps with a small shell]]></description>
            </item></channel></rss>"#;

        let results = parse_rss(body);

        assert_eq!(results.len(), 1);
        assert_eq!(results[0].title, "Tauri & Rust");
        assert_eq!(results[0].url, "https://example.com/tauri");
        assert_eq!(results[0].snippet, "Desktop apps with a small shell");
    }

    #[test]
    fn parses_baidu_results() {
        let body = r#"
          <div class="result c-container">
            <h3 class="t"><a href="https://www.baidu.com/link?url=abc">Rust 入门</a></h3>
            <div class="c-abstract">适合初学者的 <em>Rust</em> 指南</div>
          </div>"#;
        let base = Url::parse("https://www.baidu.com/s?wd=rust").expect("url");

        let results = parse_block_results(body, "div.result", "h3 a", ".c-abstract", &base);

        assert_eq!(
            results,
            vec![CrawledResult {
                title: "Rust 入门".into(),
                url: "https://www.baidu.com/link?url=abc".into(),
                snippet: "适合初学者的 Rust 指南".into(),
            }]
        );
    }

    #[test]
    fn decodes_duckduckgo_redirect_links() {
        let body = r#"
          <div class="result">
            <a class="result__a" href="//duckduckgo.com/l/?uddg=https%3A%2F%2Fexample.com%2Farticle%3Fid%3D7">Example</a>
            <a class="result__snippet">A public result</a>
          </div>"#;
        let base = Url::parse("https://html.duckduckgo.com/html/").expect("url");

        let results = parse_duckduckgo(body, &base, false);

        assert_eq!(results[0].url, "https://example.com/article?id=7");
        assert_eq!(results[0].snippet, "A public result");
    }

    #[test]
    fn parses_mojeek_results() {
        let body = r#"
          <ul class="results-standard">
            <li><h2><a href="https://example.org/rust">Rust Guide</a></h2>
            <p class="s">A practical guide.</p></li>
          </ul>"#;
        let base = Url::parse("https://www.mojeek.com/search?q=rust").expect("url");

        let results = parse_block_results(body, "ul.results-standard > li", "h2 a", "p.s", &base);

        assert_eq!(results[0].title, "Rust Guide");
        assert_eq!(results[0].url, "https://example.org/rust");
    }

    #[test]
    fn parses_sogou_results() {
        let body = r#"
          <div class="vrwrap">
            <h3><a href="/link?url=abc">Tauri 文档</a></h3>
            <div class="space-txt">构建轻量桌面应用</div>
          </div>"#;
        let base = Url::parse("https://www.sogou.com/web?query=tauri").expect("url");

        let results = parse_block_results(body, ".vrwrap", "h3 a", ".space-txt", &base);

        assert_eq!(results[0].url, "https://www.sogou.com/link?url=abc");
    }
}
