use std::sync::OnceLock;

use regex::Regex;
use scraper::{ElementRef, Html, Selector};
use url::Url;

use crate::{
    error::AppError,
    models::Article,
    text::{collapse_whitespace, count_words, truncate_chars},
};

const MAX_ARTICLE_CHARS: usize = 300_000;

pub fn extract_article(html: &str, final_url: &Url) -> Result<Article, AppError> {
    let document = Html::parse_document(html);
    let title = extract_title(&document).unwrap_or_else(|| "Untitled page".into());
    let site_name = extract_meta(&document, "meta[property='og:site_name']")
        .map(|value| collapse_whitespace(&value))
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| final_url.host_str().unwrap_or("Public web").to_owned());

    let content = best_content_element(&document)
        .ok_or_else(|| AppError::Fetch("page did not contain readable content".into()))?;
    let content_html = content.html();
    let cleaned_html = non_content_html().replace_all(&content_html, " ");
    let raw_markdown = html2md::parse_html(&cleaned_html);
    let markdown = normalize_markdown(&raw_markdown);
    if markdown.chars().count() < 40 {
        return Err(AppError::Fetch(
            "page did not contain enough readable text".into(),
        ));
    }

    let markdown = truncate_chars(&markdown, MAX_ARTICLE_CHARS);
    Ok(Article {
        title: truncate_chars(&collapse_whitespace(&title), 300),
        url: final_url.to_string(),
        site_name: truncate_chars(&site_name, 120),
        word_count: count_words(&markdown),
        markdown,
        summary: None,
    })
}

fn best_content_element(document: &Html) -> Option<ElementRef<'_>> {
    let selectors = [
        "article",
        "main",
        "[role='main']",
        ".article-content",
        ".post-content",
        ".entry-content",
        "#content",
    ];
    let mut best: Option<(usize, ElementRef<'_>)> = None;

    for selector in selectors {
        let Ok(selector) = Selector::parse(selector) else {
            continue;
        };
        for element in document.select(&selector) {
            let text_length = element.text().collect::<String>().chars().count();
            if best
                .as_ref()
                .is_none_or(|(best_length, _)| text_length > *best_length)
            {
                best = Some((text_length, element));
            }
        }
    }

    best.map(|(_, element)| element)
        .or_else(|| document.select(&Selector::parse("body").ok()?).next())
}

fn extract_title(document: &Html) -> Option<String> {
    extract_meta(document, "meta[property='og:title']")
        .or_else(|| extract_meta(document, "meta[name='twitter:title']"))
        .or_else(|| {
            document
                .select(&Selector::parse("title").ok()?)
                .next()
                .map(|element| element.text().collect::<String>())
        })
        .or_else(|| {
            document
                .select(&Selector::parse("h1").ok()?)
                .next()
                .map(|element| element.text().collect::<String>())
        })
        .map(|value| collapse_whitespace(&value))
        .filter(|value| !value.is_empty())
}

fn extract_meta(document: &Html, selector: &str) -> Option<String> {
    let selector = Selector::parse(selector).ok()?;
    document
        .select(&selector)
        .next()
        .and_then(|element| element.value().attr("content"))
        .map(str::to_owned)
}

fn normalize_markdown(input: &str) -> String {
    let mut lines = Vec::new();
    let mut blank_lines = 0;

    for line in input.lines() {
        let line = line.trim_end();
        if line.is_empty() {
            blank_lines += 1;
            if blank_lines <= 2 {
                lines.push(String::new());
            }
        } else {
            blank_lines = 0;
            lines.push(line.to_owned());
        }
    }

    while lines.last().is_some_and(|line| line.is_empty()) {
        lines.pop();
    }
    lines.join("\n").trim().to_owned()
}

fn non_content_html() -> &'static Regex {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    PATTERN.get_or_init(|| {
        Regex::new(
            r"(?is)<(?:script|style|noscript|svg|form|button|nav|footer|aside|iframe)[^>]*>.*?</(?:script|style|noscript|svg|form|button|nav|footer|aside|iframe)\s*>",
        )
        .expect("static non-content regex must compile")
    })
}

#[cfg(test)]
mod tests {
    use url::Url;

    use super::extract_article;

    #[test]
    fn extracts_main_article_and_drops_page_chrome() {
        let html = r#"
            <html>
              <head>
                <title>Fallback title</title>
                <meta property="og:title" content="A useful article">
                <meta property="og:site_name" content="Example Journal">
              </head>
              <body>
                <nav>Navigation that should not appear</nav>
                <article>
                  <h1>A useful article</h1>
                  <p>This is the first substantial paragraph of the public article.</p>
                  <p>This is a second paragraph with enough text to make the page readable.</p>
                  <script>alert("do not include")</script>
                </article>
              </body>
            </html>
        "#;
        let url = Url::parse("https://example.com/article").expect("url");

        let article = extract_article(html, &url).expect("article");

        assert_eq!(article.title, "A useful article");
        assert_eq!(article.site_name, "Example Journal");
        assert!(article.markdown.contains("first substantial paragraph"));
        assert!(!article.markdown.contains("Navigation"));
        assert!(!article.markdown.contains("do not include"));
    }
}
