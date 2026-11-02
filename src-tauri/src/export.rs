use std::{fs, path::PathBuf, sync::OnceLock};

use pulldown_cmark::{html, Event, Options, Parser};
use regex::Regex;
use serde::Deserialize;

use crate::{error::AppError, models::Article};

const MAX_EXPORT_BYTES: usize = 2 * 1024 * 1024;

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ExportFormat {
    Markdown,
    Html,
}

impl ExportFormat {
    fn extension(self) -> &'static str {
        match self {
            Self::Markdown => "md",
            Self::Html => "html",
        }
    }
}

pub fn export_article(
    path: String,
    article: &Article,
    format: ExportFormat,
) -> Result<String, AppError> {
    let content = match format {
        ExportFormat::Markdown => render_markdown(article),
        ExportFormat::Html => render_html(article),
    };
    if content.len() > MAX_EXPORT_BYTES {
        return Err(AppError::Validation(
            "article is too large to export".into(),
        ));
    }

    let path = normalize_path(PathBuf::from(path), format)?;
    fs::write(&path, content)?;
    Ok(path.to_string_lossy().into_owned())
}

fn normalize_path(mut path: PathBuf, format: ExportFormat) -> Result<PathBuf, AppError> {
    if path.as_os_str().is_empty() {
        return Err(AppError::Validation("export path is empty".into()));
    }

    match path.extension().and_then(|extension| extension.to_str()) {
        None => {
            path.set_extension(format.extension());
        }
        Some(extension) if extension.eq_ignore_ascii_case(format.extension()) => {}
        Some(_) => {
            return Err(AppError::Validation(format!(
                "export file must use the .{} extension",
                format.extension()
            )));
        }
    }
    Ok(path)
}

fn render_markdown(article: &Article) -> String {
    let markdown = strip_markdown_images(&article.markdown);
    format!(
        "# {}\n\n> Source: {}\n> Site: {}\n\n---\n\n{}\n\n---\n\nSaved with OrbSearch.\n",
        article.title.trim(),
        article.url.trim(),
        article.site_name.trim(),
        markdown.trim()
    )
}

fn render_html(article: &Article) -> String {
    let markdown = strip_markdown_images(&article.markdown);
    let parser = Parser::new_ext(
        &markdown,
        Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS,
    )
    .filter(|event| !matches!(event, Event::Html(_) | Event::InlineHtml(_)));
    let mut raw_html = String::new();
    html::push_html(&mut raw_html, parser);
    let safe_content = ammonia::Builder::default()
        .url_relative(ammonia::UrlRelative::Deny)
        .clean(&raw_html)
        .to_string();

    format!(
        r#"<!doctype html>
<html lang="zh-CN">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <title>{title}</title>
  <style>
    :root {{ color-scheme: light dark; font-family: "Segoe UI", system-ui, sans-serif; }}
    body {{ max-width: 760px; margin: 0 auto; padding: 48px 24px; line-height: 1.75; }}
    header {{ border-bottom: 1px solid #8884; margin-bottom: 32px; padding-bottom: 20px; }}
    h1 {{ line-height: 1.2; }}
    .meta {{ color: #777; font-size: 14px; }}
    a {{ color: #39734c; }}
    blockquote {{ border-left: 3px solid #8fa58f; margin-left: 0; padding-left: 18px; color: #666; }}
    pre {{ overflow: auto; padding: 16px; background: #8881; border-radius: 6px; }}
    img {{ display: none; }}
  </style>
</head>
<body>
  <header>
    <h1>{title}</h1>
    <div class="meta">{site} · <a href="{url}">{url}</a></div>
  </header>
  <main>{content}</main>
</body>
</html>
"#,
        title = escape_html(&article.title),
        site = escape_html(&article.site_name),
        url = escape_html(&article.url),
        content = safe_content
    )
}

fn strip_markdown_images(input: &str) -> String {
    static IMAGE_PATTERN: OnceLock<Regex> = OnceLock::new();
    let pattern = IMAGE_PATTERN.get_or_init(|| {
        Regex::new(r"!\[[^\]]*\]\([^)]*\)").expect("the static Markdown image pattern must compile")
    });
    pattern.replace_all(input, "").into_owned()
}

fn escape_html(input: &str) -> String {
    input
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

#[cfg(test)]
mod tests {
    use super::{render_html, render_markdown, ExportFormat};
    use crate::models::Article;

    fn article() -> Article {
        Article {
            title: "A <title>".into(),
            url: "https://example.com/article".into(),
            site_name: "Example".into(),
            markdown: "Hello **reader**.\n\n![tracking](https://example.com/pixel.png)".into(),
            word_count: 3,
            summary: None,
        }
    }

    #[test]
    fn markdown_export_contains_source_and_no_remote_images() {
        let output = render_markdown(&article());

        assert!(output.contains("# A <title>"));
        assert!(output.contains("Source: https://example.com/article"));
        assert!(!output.contains("pixel.png"));
    }

    #[test]
    fn html_export_escapes_metadata_and_sanitizes_content() {
        let mut article = article();
        article.markdown = "<script>alert('x')</script>\n\n[unsafe](javascript:alert(1))".into();

        let output = render_html(&article);

        assert!(output.contains("A &lt;title&gt;"));
        assert!(!output.contains("<script>"));
        assert!(!output.contains("javascript:"));
    }

    #[test]
    fn export_extensions_are_derived_from_format() {
        assert_eq!(ExportFormat::Markdown.extension(), "md");
        assert_eq!(ExportFormat::Html.extension(), "html");
    }
}
