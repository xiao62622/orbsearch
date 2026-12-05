use std::{collections::HashMap, net::IpAddr};

use serde::Deserialize;
use url::Url;

use crate::{
    error::AppError,
    models::{RiskLevel, SafetyReport},
    net::{validate_static_public_url, SafeHttpClient},
};

const SOURCE: &str = "local";

/// Reputation lookups replace `source` once they succeed, even when the local
/// rules produced the finding, so the value means "a reputation check was part
/// of this verdict".
const REMOTE_SOURCE: &str = "remote";
const REMOTE_MAX_RESPONSE_BYTES: usize = 512 * 1024;
const CLIENT_ID: &str = "orbsearch";

/// Extensions that hand the user an executable payload.
const DANGEROUS_EXTENSIONS: &[&str] = &[
    "exe", "scr", "msi", "bat", "cmd", "com", "jar", "vbs", "ps1", "hta",
];

/// Extensions that ship an archive the user has to unpack manually.
const SUSPICIOUS_EXTENSIONS: &[&str] = &["zip", "rar", "7z", "apk", "dmg", "iso"];

/// Free registration zones that carry most of the phishing long tail.
const HIGH_ABUSE_TLDS: &[&str] = &["tk", "ml", "ga", "cf", "gq"];

/// Second-level suffixes where the registrable label is not the second-to-last one.
const MULTI_PART_SUFFIXES: &[&str] = &[
    "com.cn", "net.cn", "org.cn", "gov.cn", "edu.cn", "com.hk", "com.tw", "co.uk", "co.jp",
    "co.kr", "com.au", "com.sg",
];

/// Brands whose name is worth impersonating, compared after leet normalization.
const BRANDS: &[&str] = &[
    "google",
    "youtube",
    "facebook",
    "instagram",
    "whatsapp",
    "apple",
    "icloud",
    "microsoft",
    "outlook",
    "onedrive",
    "amazon",
    "paypal",
    "netflix",
    "linkedin",
    "twitter",
    "github",
    "dropbox",
    "adobe",
    "steam",
    "binance",
    "coinbase",
    "alipay",
    "taobao",
    "tmall",
    "wechat",
    "weixin",
    "tencent",
    "alibaba",
];

/// Hyphen-separated tokens that only show up on credential-harvesting pages.
const LURE_TOKENS: &[&str] = &[
    "login",
    "signin",
    "verify",
    "verification",
    "secure",
    "security",
    "account",
    "update",
    "support",
    "wallet",
    "auth",
    "confirm",
    "billing",
    "recovery",
    "unlock",
    "webscr",
];

pub fn assess_url(input: &str) -> SafetyReport {
    let trimmed = input.trim();
    let Ok(url) = Url::parse(trimmed) else {
        return build(trimmed, vec!["网址格式不合法".to_owned()], Vec::new());
    };
    if !matches!(url.scheme(), "http" | "https") {
        return build(
            trimmed,
            vec!["不是 HTTP 或 HTTPS 网页地址".to_owned()],
            Vec::new(),
        );
    }

    let host = url.host_str().unwrap_or_default().to_ascii_lowercase();
    let mut dangerous = Vec::new();
    let mut suspicious = Vec::new();

    if validate_static_public_url(url.as_str()).is_err() {
        dangerous.push("地址指向内网或非公开主机".to_owned());
    }
    if !url.username().is_empty() || url.password().is_some() {
        dangerous.push("网址内嵌登录凭据，是常见的钓鱼手法".to_owned());
    }
    if url.scheme() == "http" {
        suspicious.push("未使用 HTTPS 加密传输".to_owned());
    }
    if host.parse::<IpAddr>().is_ok() {
        suspicious.push("直接使用 IP 地址访问，没有可核对的域名".to_owned());
    }
    if host.split('.').any(|label| label.starts_with("xn--")) {
        suspicious.push("包含易混淆的国际化域名编码".to_owned());
    }
    if let Some(port) = url.port() {
        if port != 80 && port != 443 {
            suspicious.push(format!("使用非标准端口 {port}"));
        }
    }
    if host.split('.').count() > 5 || host.chars().count() > 60 {
        suspicious.push("域名层级或长度异常".to_owned());
    }
    if let Some(tld) = host.rsplit('.').next() {
        if HIGH_ABUSE_TLDS.contains(&tld) {
            suspicious.push(format!("使用高滥用率顶级域名 .{tld}"));
        }
    }
    if let Some(extension) = path_extension(url.path()) {
        if DANGEROUS_EXTENSIONS.contains(&extension.as_str()) {
            dangerous.push(format!("链接直接指向可执行文件 .{extension}"));
        } else if SUSPICIOUS_EXTENSIONS.contains(&extension.as_str()) {
            suspicious.push(format!("链接指向压缩包或安装包 .{extension}"));
        }
    }

    detect_impersonation(&host, &mut dangerous);

    build(trimmed, dangerous, suspicious)
}

fn build(url: &str, dangerous: Vec<String>, suspicious: Vec<String>) -> SafetyReport {
    let level = if !dangerous.is_empty() {
        RiskLevel::Dangerous
    } else if !suspicious.is_empty() {
        RiskLevel::Suspicious
    } else {
        RiskLevel::Safe
    };

    let mut reasons = dangerous;
    reasons.extend(suspicious);

    SafetyReport {
        url: url.to_owned(),
        level,
        reasons,
        source: SOURCE.to_owned(),
    }
}

/// Asks a Safe Browsing compatible endpoint about the given URLs and merges
/// the verdicts into the local reports. Lookup failures leave the local
/// verdicts untouched: a security hint must never break search.
pub async fn with_reputation(
    client: &SafeHttpClient,
    endpoint: &str,
    key: &str,
    urls: &[String],
    reports: Vec<SafetyReport>,
) -> Vec<SafetyReport> {
    match lookup(client, endpoint, key, urls).await {
        Ok(threats) => merge_reputation(reports, &threats),
        Err(_) => reports,
    }
}

async fn lookup(
    client: &SafeHttpClient,
    endpoint: &str,
    key: &str,
    urls: &[String],
) -> Result<HashMap<String, String>, AppError> {
    let target = authorize(endpoint, key)?;
    let payload = lookup_body(urls)?;
    let body = client
        .post_json(&target, None, &payload, REMOTE_MAX_RESPONSE_BYTES)
        .await?;
    parse_matches(&body)
}

fn authorize(endpoint: &str, key: &str) -> Result<String, AppError> {
    let mut url = Url::parse(endpoint)
        .map_err(|_| AppError::Validation("safety API URL is invalid".into()))?;
    url.query_pairs_mut().append_pair("key", key);
    Ok(url.to_string())
}

fn lookup_body(urls: &[String]) -> Result<Vec<u8>, AppError> {
    let entries = urls
        .iter()
        .map(|url| serde_json::json!({ "url": url }))
        .collect::<Vec<_>>();

    serde_json::to_vec(&serde_json::json!({
        "client": {
            "clientId": CLIENT_ID,
            "clientVersion": env!("CARGO_PKG_VERSION"),
        },
        "threatInfo": {
            "threatTypes": [
                "MALWARE",
                "SOCIAL_ENGINEERING",
                "UNWANTED_SOFTWARE",
                "POTENTIALLY_HARMFUL_APPLICATION",
            ],
            "platformTypes": ["ANY_PLATFORM"],
            "threatEntryTypes": ["URL"],
            "threatEntries": entries,
        },
    }))
    .map_err(|_| AppError::Provider("safety request could not be encoded".into()))
}

fn parse_matches(body: &[u8]) -> Result<HashMap<String, String>, AppError> {
    let response: LookupResponse = serde_json::from_slice(body)
        .map_err(|_| AppError::Provider("safety API returned an invalid JSON shape".into()))?;

    let mut matches = HashMap::new();
    for threat in response.matches {
        if threat.threat.url.is_empty() {
            continue;
        }
        matches
            .entry(threat.threat.url)
            .or_insert(threat.threat_type);
    }
    Ok(matches)
}

fn merge_reputation(
    mut reports: Vec<SafetyReport>,
    threats: &HashMap<String, String>,
) -> Vec<SafetyReport> {
    for report in &mut reports {
        report.source = REMOTE_SOURCE.to_owned();
        if let Some(threat) = threats.get(&report.url) {
            report.level = RiskLevel::Dangerous;
            report
                .reasons
                .push(format!("安全浏览库标记为{}", threat_label(threat)));
        }
    }
    reports
}

fn threat_label(threat_type: &str) -> &'static str {
    match threat_type {
        "MALWARE" => "恶意软件",
        "SOCIAL_ENGINEERING" => "社交工程钓鱼",
        "UNWANTED_SOFTWARE" => "不受欢迎的软件",
        "POTENTIALLY_HARMFUL_APPLICATION" => "可能有害的应用",
        _ => "安全威胁",
    }
}

#[derive(Deserialize)]
struct LookupResponse {
    #[serde(default)]
    matches: Vec<ThreatMatch>,
}

#[derive(Deserialize)]
struct ThreatMatch {
    #[serde(default, rename = "threatType")]
    threat_type: String,
    #[serde(default)]
    threat: ThreatEntry,
}

#[derive(Deserialize, Default)]
struct ThreatEntry {
    #[serde(default)]
    url: String,
}

fn path_extension(path: &str) -> Option<String> {
    let segment = path.rsplit('/').find(|segment| !segment.is_empty())?;
    let (_, extension) = segment.rsplit_once('.')?;
    Some(extension.to_ascii_lowercase())
}

fn detect_impersonation(host: &str, dangerous: &mut Vec<String>) {
    let labels = host.split('.').collect::<Vec<_>>();
    if labels.len() < 2 {
        return;
    }

    let suffix = format!("{}.{}", labels[labels.len() - 2], labels[labels.len() - 1]);
    let suffix_labels = if labels.len() >= 3 && MULTI_PART_SUFFIXES.contains(&suffix.as_str()) {
        2
    } else {
        1
    };
    let registrable_index = labels.len() - 1 - suffix_labels;
    let registrable = normalize_leet(labels[registrable_index]);
    let subdomains = &labels[..registrable_index];

    for brand in BRANDS {
        if subdomains
            .iter()
            .any(|label| normalize_leet(label).contains(brand))
        {
            dangerous.push(format!("在子域名中冒充 {brand}，真实域名并不是它"));
            return;
        }

        let looks_like_brand = registrable.contains(brand) && registrable != *brand;
        let has_lure = registrable
            .split('-')
            .any(|token| LURE_TOKENS.contains(&token));
        if looks_like_brand && has_lure {
            dangerous.push(format!("域名疑似冒充 {brand} 并诱导登录"));
            return;
        }

        let close_typo = brand.chars().count() >= 5
            && registrable.chars().count() >= 5
            && registrable != *brand
            && edit_distance(&registrable, brand) <= 1;
        if close_typo {
            dangerous.push(format!("域名与 {brand} 极为相似，可能是仿冒站点"));
            return;
        }
    }
}

fn normalize_leet(label: &str) -> String {
    label
        .chars()
        .map(|character| match character {
            '0' => 'o',
            '1' => 'l',
            '3' => 'e',
            '4' => 'a',
            '5' => 's',
            '7' => 't',
            '@' => 'a',
            other => other,
        })
        .collect()
}

fn edit_distance(left: &str, right: &str) -> usize {
    let right = right.chars().collect::<Vec<_>>();
    let mut previous = (0..=right.len()).collect::<Vec<_>>();

    for (row, left_char) in left.chars().enumerate() {
        let mut current = vec![row + 1];
        for (column, right_char) in right.iter().enumerate() {
            let substitution = previous[column] + usize::from(left_char != *right_char);
            let insertion = current[column] + 1;
            let deletion = previous[column + 1] + 1;
            current.push(substitution.min(insertion).min(deletion));
        }
        previous = current;
    }

    previous[right.len()]
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::{
        assess_url, authorize, edit_distance, lookup_body, merge_reputation, parse_matches,
    };
    use crate::models::RiskLevel;

    #[test]
    fn treats_ordinary_pages_as_safe() {
        for url in [
            "https://github.com/tauri-apps/tauri",
            "https://www.apple.com.cn/store",
            "https://developer.mozilla.org/en-US/docs/Web/API",
            "https://www.zhihu.com/question/12345678",
        ] {
            let report = assess_url(url);
            assert_eq!(report.level, RiskLevel::Safe, "{url}: {:?}", report.reasons);
        }
    }

    #[test]
    fn flags_impersonated_brands() {
        for url in [
            "https://paypal.com.verify-login.tk/session",
            "https://paypa1-login.com/account",
            "https://apple-id-verify.com/unlock",
        ] {
            let report = assess_url(url);
            assert_eq!(
                report.level,
                RiskLevel::Dangerous,
                "{url}: {:?}",
                report.reasons
            );
            assert!(!report.reasons.is_empty());
        }
    }

    #[test]
    fn flags_dangerous_delivery_and_hosts() {
        let executable = assess_url("https://files.example.com/setup.exe");
        let internal = assess_url("http://192.168.1.10/admin");
        let credentials = assess_url("https://user:secret@example.com/login");

        assert_eq!(executable.level, RiskLevel::Dangerous);
        assert_eq!(internal.level, RiskLevel::Dangerous);
        assert_eq!(credentials.level, RiskLevel::Dangerous);
    }

    #[test]
    fn flags_suspicious_signals() {
        let insecure = assess_url("http://example.com/read");
        let ip_literal = assess_url("https://93.184.216.34/read");
        let punycode = assess_url("https://xn--80ak6aa92e.com/read");

        assert_eq!(insecure.level, RiskLevel::Suspicious);
        assert_eq!(ip_literal.level, RiskLevel::Suspicious);
        assert_eq!(punycode.level, RiskLevel::Suspicious);
        assert!(insecure
            .reasons
            .iter()
            .any(|reason| reason.contains("HTTPS")));
    }

    #[test]
    fn rejects_unusable_urls() {
        let local = assess_url("file:///C:/Windows/System32/drivers/etc/hosts");
        let malformed = assess_url("not a url");

        assert_eq!(local.level, RiskLevel::Dangerous);
        assert_eq!(malformed.level, RiskLevel::Dangerous);
    }

    #[test]
    fn measures_edit_distance() {
        assert_eq!(edit_distance("paypal", "paypal"), 0);
        assert_eq!(edit_distance("paypa1", "paypal"), 1);
        assert_eq!(edit_distance("gooogle", "google"), 1);
        assert_eq!(edit_distance("example", "google"), 5);
    }

    #[test]
    fn serializes_reports_with_the_frontend_shape() {
        let report = assess_url("https://example.com/read");
        let value = serde_json::to_value(&report).expect("json");

        assert_eq!(value["level"], "safe");
        assert_eq!(value["url"], "https://example.com/read");
        assert_eq!(value["source"], "local");
        assert_eq!(value["reasons"].as_array().map(Vec::len), Some(0));
    }

    #[test]
    fn appends_the_key_to_the_endpoint() {
        let endpoint = "https://safebrowsing.googleapis.com/v4/threatMatches:find";

        assert_eq!(
            authorize(endpoint, "secret").expect("url"),
            "https://safebrowsing.googleapis.com/v4/threatMatches:find?key=secret"
        );
    }

    #[test]
    fn builds_a_safe_browsing_lookup_body() {
        let urls = vec![
            "https://a.example.com/".to_owned(),
            "https://b.example.com/".to_owned(),
        ];

        let body = lookup_body(&urls).expect("body");
        let value: serde_json::Value = serde_json::from_slice(&body).expect("json");

        assert_eq!(value["client"]["clientId"], "orbsearch");
        assert_eq!(value["threatInfo"]["threatTypes"][0], "MALWARE");
        assert_eq!(
            value["threatInfo"]["threatEntries"][1]["url"],
            "https://b.example.com/"
        );
    }

    #[test]
    fn reads_matches_and_ignores_clean_responses() {
        assert!(parse_matches(b"{}").expect("empty").is_empty());

        let body =
            br#"{"matches":[{"threatType":"MALWARE","threat":{"url":"https://bad.example/"}}]}"#;
        let matches = parse_matches(body).expect("matches");

        assert_eq!(
            matches.get("https://bad.example/").map(String::as_str),
            Some("MALWARE")
        );
    }

    #[test]
    fn escalates_reports_that_reputation_flags() {
        let reports = vec![assess_url("https://example.com/read")];
        let mut threats = HashMap::new();
        threats.insert(
            "https://example.com/read".to_owned(),
            "SOCIAL_ENGINEERING".to_owned(),
        );

        let merged = merge_reputation(reports, &threats);

        assert_eq!(merged[0].level, RiskLevel::Dangerous);
        assert_eq!(merged[0].source, "remote");
        assert!(merged[0].reasons[0].contains("社交工程钓鱼"));
    }

    #[test]
    fn keeps_local_verdicts_when_reputation_is_clean() {
        let reports = vec![assess_url("https://example.com/read")];

        let merged = merge_reputation(reports, &HashMap::new());

        assert_eq!(merged[0].level, RiskLevel::Safe);
        assert_eq!(merged[0].source, "remote");
    }
}
