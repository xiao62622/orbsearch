use std::collections::HashMap;

use serde::Deserialize;
use url::Url;

use crate::models::{SearchAssistantInfo, SearchPage, SearchResult};

const SEARCH_ASSISTANT_SKILL: &str = include_str!("../resources/search-assistant.skill.json");

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SearchAssistantSkill {
    version: u32,
    intents: Vec<SearchIntent>,
    generic_domain_boosts: HashMap<String, i32>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SearchIntent {
    id: String,
    label: String,
    keywords: Vec<String>,
    domain_boosts: HashMap<String, i32>,
    content_boosts: HashMap<String, i32>,
}

pub fn apply(query: &str, mut page: SearchPage) -> SearchPage {
    let Ok(skill) = serde_json::from_str::<SearchAssistantSkill>(SEARCH_ASSISTANT_SKILL) else {
        page.assistant = None;
        return page;
    };
    if skill.version != 1 {
        page.assistant = None;
        return page;
    }

    let normalized_query = query.to_lowercase();
    let mut best_intent = None;
    let mut best_score = 0;
    for intent in &skill.intents {
        let score = intent_match_score(intent, &normalized_query);
        if score > best_score {
            best_score = score;
            best_intent = Some(intent);
        }
    }
    let Some(intent) = best_intent else {
        page.assistant = None;
        return page;
    };

    let mut ranked = page
        .results
        .into_iter()
        .enumerate()
        .map(|(index, result)| {
            (
                result_score(
                    &result,
                    &normalized_query,
                    intent,
                    &skill.generic_domain_boosts,
                ),
                index,
                result,
            )
        })
        .collect::<Vec<_>>();
    ranked.sort_by(|left, right| right.0.cmp(&left.0).then_with(|| left.1.cmp(&right.1)));

    page.results = ranked.into_iter().map(|(_, _, result)| result).collect();
    page.assistant = Some(SearchAssistantInfo {
        intent: intent.id.clone(),
        label: intent.label.clone(),
    });
    page
}

fn intent_match_score(intent: &SearchIntent, query: &str) -> usize {
    intent
        .keywords
        .iter()
        .filter(|keyword| query.contains(keyword.as_str()))
        .count()
}

fn result_score(
    result: &SearchResult,
    query: &str,
    intent: &SearchIntent,
    generic_domain_boosts: &HashMap<String, i32>,
) -> i32 {
    let title = result.title.to_lowercase();
    let snippet = result.snippet.to_lowercase();
    let mut score = 0;

    if let Some(host) = Url::parse(&result.url)
        .ok()
        .and_then(|url| url.host_str().map(str::to_lowercase))
    {
        score += domain_score(&host, &intent.domain_boosts);
        score += domain_score(&host, generic_domain_boosts);
    }

    if title.contains(query) {
        score += 20;
    }
    if snippet.contains(query) {
        score += 8;
    }
    for (keyword, boost) in &intent.content_boosts {
        if title.contains(keyword) {
            score += boost;
        } else if snippet.contains(keyword) {
            score += boost / 2;
        }
    }

    score
}

fn domain_score(host: &str, boosts: &HashMap<String, i32>) -> i32 {
    boosts
        .iter()
        .find(|(domain, _)| host == domain.as_str() || host.ends_with(&format!(".{domain}")))
        .map(|(_, boost)| *boost)
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::apply;
    use crate::models::{SearchPage, SearchRegion, SearchResult};

    fn result(id: &str, title: &str, url: &str) -> SearchResult {
        SearchResult {
            id: id.into(),
            title: title.into(),
            url: url.into(),
            snippet: String::new(),
            provider: "test".into(),
            region: SearchRegion::for_url(url),
        }
    }

    fn page(results: Vec<SearchResult>) -> SearchPage {
        SearchPage {
            results,
            page: 1,
            page_size: 8,
            has_more: false,
            assistant: None,
            notice: None,
        }
    }

    #[test]
    fn prioritizes_official_technical_domains() {
        let assisted = apply(
            "tauri api documentation",
            page(vec![
                result("one", "General overview", "https://example.com/tauri"),
                result(
                    "two",
                    "Tauri API documentation",
                    "https://v2.tauri.app/reference",
                ),
            ]),
        );

        assert_eq!(assisted.results[0].id, "two");
        assert_eq!(assisted.assistant.expect("assistant").label, "技术文档");
    }

    #[test]
    fn leaves_general_queries_unchanged() {
        let assisted = apply(
            "example",
            page(vec![
                result("one", "Example", "https://example.com"),
                result("two", "Another", "https://example.org"),
            ]),
        );

        assert_eq!(
            assisted
                .results
                .iter()
                .map(|result| result.id.as_str())
                .collect::<Vec<_>>(),
            vec!["one", "two"]
        );
        assert!(assisted.assistant.is_none());
    }
}
