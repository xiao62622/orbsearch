use std::{
    collections::HashMap,
    net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use bytes::{Bytes, BytesMut};
use futures_util::StreamExt;
use reqwest::{
    header::{HeaderMap, CONTENT_TYPE, LOCATION},
    redirect::Policy,
    Client, StatusCode,
};
use tokio::{
    sync::{OwnedSemaphorePermit, Semaphore},
    time::{sleep, timeout},
};
use url::Url;

use crate::error::AppError;

const MAX_REDIRECTS: usize = 5;
const MAX_RETRIES: usize = 2;
const FETCH_CONCURRENCY: usize = 3;
const DOMAIN_INTERVAL: Duration = Duration::from_secs(1);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(15);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
const DNS_TIMEOUT: Duration = Duration::from_secs(5);
const USER_AGENT: &str = "OrbSearch/0.1 (public web reader; contact: app owner)";

#[derive(Debug, Clone, Copy)]
struct HttpLimits {
    max_redirects: usize,
    max_retries: usize,
    concurrency: usize,
    request_timeout: Duration,
    connect_timeout: Duration,
    dns_timeout: Duration,
    domain_interval: Duration,
}

impl Default for HttpLimits {
    fn default() -> Self {
        Self {
            max_redirects: MAX_REDIRECTS,
            max_retries: MAX_RETRIES,
            concurrency: FETCH_CONCURRENCY,
            request_timeout: REQUEST_TIMEOUT,
            connect_timeout: CONNECT_TIMEOUT,
            dns_timeout: DNS_TIMEOUT,
            domain_interval: DOMAIN_INTERVAL,
        }
    }
}

#[derive(Clone)]
pub struct SafeHttpClient {
    http: Client,
    permits: Arc<Semaphore>,
    domain_slots: Arc<Mutex<HashMap<String, Instant>>>,
    limits: HttpLimits,
}

struct ValidatedTarget {
    host: String,
    port: u16,
    address: IpAddr,
}

struct HttpResponse {
    status: StatusCode,
    headers: HeaderMap,
    body: Bytes,
}

pub struct HtmlPage {
    pub final_url: Url,
    pub html: String,
}

impl SafeHttpClient {
    pub fn new() -> Self {
        Self::with_limits(HttpLimits::default())
    }

    fn with_limits(limits: HttpLimits) -> Self {
        let http = Client::builder()
            .redirect(Policy::none())
            .no_proxy()
            .timeout(limits.request_timeout)
            .connect_timeout(limits.connect_timeout)
            .user_agent(USER_AGENT)
            .build()
            .expect("the base HTTP client configuration should be valid");

        Self {
            http,
            permits: Arc::new(Semaphore::new(limits.concurrency)),
            domain_slots: Arc::new(Mutex::new(HashMap::new())),
            limits,
        }
    }

    pub async fn validate_public_url(&self, input: &str) -> Result<Url, AppError> {
        let url = validate_static_public_url(input)?;
        self.resolve_public_target(&url).await?;
        Ok(url)
    }

    pub async fn fetch_html(&self, input: &str, max_bytes: usize) -> Result<HtmlPage, AppError> {
        let mut current = validate_static_public_url(input)?;

        for redirects in 0..=self.limits.max_redirects {
            let response = self.get_with_retries(current.clone(), max_bytes).await?;

            if response.status.is_redirection() {
                if redirects == self.limits.max_redirects {
                    return Err(AppError::Fetch("page exceeded the redirect limit".into()));
                }
                let location = response
                    .headers
                    .get(LOCATION)
                    .and_then(|value| value.to_str().ok())
                    .ok_or_else(|| AppError::Fetch("page returned an invalid redirect".into()))?;
                current = current
                    .join(location)
                    .map_err(|_| AppError::Fetch("page returned an invalid redirect URL".into()))?;
                current = validate_static_public_url(current.as_str())?;
                continue;
            }

            match response.status {
                status if status.is_success() => {}
                StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => {
                    return Err(AppError::Fetch(
                        "page requires authentication or denies public access".into(),
                    ));
                }
                StatusCode::PAYMENT_REQUIRED => {
                    return Err(AppError::Fetch("page requires payment to read".into()));
                }
                StatusCode::TOO_MANY_REQUESTS => {
                    return Err(AppError::Fetch(
                        "page is rate limiting public requests".into(),
                    ));
                }
                status => {
                    return Err(AppError::Fetch(format!(
                        "page returned HTTP status {}",
                        status.as_u16()
                    )));
                }
            }

            let content_type = response
                .headers
                .get(CONTENT_TYPE)
                .and_then(|value| value.to_str().ok())
                .unwrap_or_default()
                .to_ascii_lowercase();
            let is_text = content_type.contains("text/html")
                || content_type.contains("application/xhtml+xml")
                || content_type.contains("text/plain");
            if !is_text {
                return Err(AppError::Fetch(
                    "page is not an HTML or plain text document".into(),
                ));
            }

            let html = String::from_utf8_lossy(&response.body).into_owned();
            if html.trim().is_empty() {
                return Err(AppError::Fetch("page returned an empty document".into()));
            }

            return Ok(HtmlPage {
                final_url: current,
                html,
            });
        }

        Err(AppError::Fetch("page exceeded the redirect limit".into()))
    }

    pub async fn post_json(
        &self,
        endpoint: &str,
        api_key: Option<&str>,
        payload: &[u8],
        max_bytes: usize,
    ) -> Result<Bytes, AppError> {
        let url = validate_static_public_url(endpoint)?;
        if url.scheme() != "https" {
            return Err(AppError::Configuration(
                "provider API endpoints must use HTTPS".into(),
            ));
        }

        let target = self.resolve_public_target(&url).await?;
        let _permit = self
            .acquire_permit()
            .await
            .map_err(|_| AppError::Provider("request capacity is unavailable".into()))?;
        self.wait_for_domain(&target.host).await?;
        let client = self.client_for_target(&target)?;
        let mut request = client
            .post(url)
            .header(CONTENT_TYPE, "application/json")
            .body(payload.to_vec());
        if let Some(key) = api_key.filter(|key| !key.is_empty()) {
            request = request.bearer_auth(key);
        }

        let response = request.send().await.map_err(transport_error)?;
        if response.status().is_redirection() {
            return Err(AppError::Provider(
                "provider endpoint redirected; update the endpoint URL".into(),
            ));
        }
        if !response.status().is_success() {
            return Err(AppError::Provider(format!(
                "provider returned HTTP status {}",
                response.status().as_u16()
            )));
        }

        read_limited_body(response, max_bytes)
            .await
            .map_err(AppError::Provider)
    }

    async fn get_with_retries(&self, url: Url, max_bytes: usize) -> Result<HttpResponse, AppError> {
        for attempt in 0..=self.limits.max_retries {
            match self.get_once(&url, max_bytes).await {
                Ok(response)
                    if (response.status.is_server_error()
                        || response.status == StatusCode::TOO_MANY_REQUESTS)
                        && attempt < self.limits.max_retries =>
                {
                    sleep(backoff(attempt)).await;
                }
                Ok(response) => return Ok(response),
                Err(error) if attempt < self.limits.max_retries => {
                    let _ = error;
                    sleep(backoff(attempt)).await;
                }
                Err(error) => return Err(error),
            }
        }

        Err(AppError::Fetch("page request failed".into()))
    }

    async fn get_once(&self, url: &Url, max_bytes: usize) -> Result<HttpResponse, AppError> {
        let target = self.resolve_public_target(url).await?;
        let _permit = self
            .acquire_permit()
            .await
            .map_err(|_| AppError::Fetch("request capacity is unavailable".into()))?;
        self.wait_for_domain(&target.host).await?;
        let client = self.client_for_target(&target)?;
        let response = client
            .get(url.clone())
            .send()
            .await
            .map_err(transport_error)?;
        let status = response.status();
        let headers = response.headers().clone();
        let body = read_limited_body(response, max_bytes)
            .await
            .map_err(AppError::Fetch)?;

        Ok(HttpResponse {
            status,
            headers,
            body,
        })
    }

    async fn resolve_public_target(&self, url: &Url) -> Result<ValidatedTarget, AppError> {
        let host = url
            .host_str()
            .ok_or_else(|| AppError::Fetch("page URL has no host".into()))?
            .to_owned();
        let port = url
            .port_or_known_default()
            .ok_or_else(|| AppError::Fetch("page URL has no usable port".into()))?;

        let ip_host = strip_ipv6_brackets(&host);
        if let Ok(address) = ip_host.parse::<IpAddr>() {
            if !is_public_ip(address) {
                return Err(AppError::Fetch(
                    "page URL points to a non-public network address".into(),
                ));
            }
            return Ok(ValidatedTarget {
                host,
                port,
                address,
            });
        }

        if is_forbidden_hostname(&host) {
            return Err(AppError::Fetch(
                "page URL points to a local network name".into(),
            ));
        }

        let lookup = timeout(
            self.limits.dns_timeout,
            tokio::net::lookup_host((&host[..], port)),
        )
        .await
        .map_err(|_| AppError::Fetch("host lookup timed out".into()))?
        .map_err(|_| AppError::Fetch("host lookup failed".into()))?;
        let addresses = lookup.collect::<Vec<_>>();
        if addresses.is_empty() {
            return Err(AppError::Fetch("host did not resolve".into()));
        }
        if addresses.iter().any(|address| !is_public_ip(address.ip())) {
            return Err(AppError::Fetch(
                "host resolves to a non-public network address".into(),
            ));
        }

        Ok(ValidatedTarget {
            host,
            port,
            address: addresses[0].ip(),
        })
    }

    fn client_for_target(&self, target: &ValidatedTarget) -> Result<Client, AppError> {
        if strip_ipv6_brackets(&target.host).parse::<IpAddr>().is_ok() {
            return Ok(self.http.clone());
        }

        // Pin the request to the address that passed validation. This prevents
        // a second DNS answer from redirecting the connection to a private IP.
        Client::builder()
            .redirect(Policy::none())
            .no_proxy()
            .timeout(self.limits.request_timeout)
            .connect_timeout(self.limits.connect_timeout)
            .user_agent(USER_AGENT)
            .resolve(&target.host, SocketAddr::new(target.address, target.port))
            .build()
            .map_err(transport_error)
    }

    async fn acquire_permit(&self) -> Result<OwnedSemaphorePermit, AppError> {
        self.permits
            .clone()
            .acquire_owned()
            .await
            .map_err(|_| AppError::Fetch("request concurrency gate is closed".into()))
    }

    async fn wait_for_domain(&self, host: &str) -> Result<(), AppError> {
        let wait = self.reserve_domain_slot(host)?;
        if !wait.is_zero() {
            sleep(wait).await;
        }
        Ok(())
    }

    fn reserve_domain_slot(&self, host: &str) -> Result<Duration, AppError> {
        let mut slots = self
            .domain_slots
            .lock()
            .map_err(|_| AppError::Fetch("domain limiter is unavailable".into()))?;
        let now = Instant::now();
        let next_allowed = slots.entry(host.to_owned()).or_insert(now);
        let wait = next_allowed.saturating_duration_since(now);
        *next_allowed = (*next_allowed).max(now) + self.limits.domain_interval;
        Ok(wait)
    }
}

impl Default for SafeHttpClient {
    fn default() -> Self {
        Self::new()
    }
}

pub fn validate_static_public_url(input: &str) -> Result<Url, AppError> {
    let url = Url::parse(input).map_err(|_| AppError::Fetch("page URL is invalid".into()))?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err(AppError::Fetch(
            "only HTTP and HTTPS page URLs are allowed".into(),
        ));
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(AppError::Fetch(
            "page URL must not contain credentials".into(),
        ));
    }

    let host = url
        .host_str()
        .ok_or_else(|| AppError::Fetch("page URL has no host".into()))?;
    if let Ok(address) = strip_ipv6_brackets(host).parse::<IpAddr>() {
        if !is_public_ip(address) {
            return Err(AppError::Fetch(
                "page URL points to a non-public network address".into(),
            ));
        }
    } else if is_forbidden_hostname(host) {
        return Err(AppError::Fetch(
            "page URL points to a local network name".into(),
        ));
    }

    Ok(url)
}

fn is_forbidden_hostname(host: &str) -> bool {
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    host == "localhost"
        || host.ends_with(".localhost")
        || host == "local"
        || host.ends_with(".local")
        || host.ends_with(".internal")
        || host.ends_with(".home")
        || host.ends_with(".lan")
        || host.ends_with(".corp")
        || host.ends_with(".test")
        || host.ends_with(".invalid")
        || (!host.contains('.') && !host.contains(':'))
}

fn strip_ipv6_brackets(host: &str) -> &str {
    host.strip_prefix('[')
        .and_then(|host| host.strip_suffix(']'))
        .unwrap_or(host)
}

fn is_public_ip(address: IpAddr) -> bool {
    match address {
        IpAddr::V4(address) => is_public_ipv4(address),
        IpAddr::V6(address) => is_public_ipv6(address),
    }
}

fn is_public_ipv4(address: Ipv4Addr) -> bool {
    if address.is_private()
        || address.is_loopback()
        || address.is_link_local()
        || address.is_broadcast()
        || address.is_documentation()
        || address.is_multicast()
        || address.is_unspecified()
    {
        return false;
    }

    let [a, b, c, _] = address.octets();
    !(a == 0
        || a >= 240
        || (a == 100 && (64..=127).contains(&b))
        || (a == 169 && b == 254)
        || (a == 192 && b == 0 && c == 0)
        || (a == 192 && b == 88 && c == 99)
        || (a == 198 && (b == 18 || b == 19))
        || (a == 198 && b == 51 && c == 100)
        || (a == 203 && b == 0 && c == 113))
}

fn is_public_ipv6(address: Ipv6Addr) -> bool {
    if address.is_loopback()
        || address.is_unspecified()
        || address.is_multicast()
        || address.is_unique_local()
        || address.is_unicast_link_local()
    {
        return false;
    }

    if let Some(mapped) = address.to_ipv4_mapped() {
        return is_public_ipv4(mapped);
    }

    let segments = address.segments();
    let global_unicast = segments[0] & 0xe000 == 0x2000;
    let documentation = segments[0] == 0x2001 && segments[1] == 0x0db8;
    let teredo = segments[0] == 0x2001 && segments[1] == 0;
    let benchmarking = segments[0] == 0x2001 && segments[1] == 2;
    let orchid = segments[0] == 0x2001 && (0x0010..=0x002f).contains(&segments[1]);
    let six_to_four = segments[0] == 0x2002;
    let documentation_v2 = segments[0] & 0xfff0 == 0x3ff0;

    global_unicast
        && !documentation
        && !teredo
        && !benchmarking
        && !orchid
        && !six_to_four
        && !documentation_v2
}

async fn read_limited_body(response: reqwest::Response, max_bytes: usize) -> Result<Bytes, String> {
    if let Some(length) = response.content_length() {
        if length > max_bytes as u64 {
            return Err("response exceeded the configured size limit".into());
        }
    }

    let mut stream = response.bytes_stream();
    let mut body = BytesMut::with_capacity(max_bytes.min(64 * 1024));
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|_| "response body could not be read".to_owned())?;
        if body.len() + chunk.len() > max_bytes {
            return Err("response exceeded the configured size limit".into());
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body.freeze())
}

fn transport_error(error: reqwest::Error) -> AppError {
    if error.is_timeout() {
        AppError::Provider("network request timed out".into())
    } else if error.is_connect() {
        AppError::Provider("could not connect to the remote host".into())
    } else {
        AppError::Provider("network request failed".into())
    }
}

fn backoff(attempt: usize) -> Duration {
    Duration::from_millis(250_u64.saturating_mul(1_u64 << attempt.min(3)))
}

#[cfg(test)]
mod tests {
    use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

    use super::{is_public_ip, validate_static_public_url, HttpLimits, SafeHttpClient};
    use std::time::Duration;

    #[test]
    fn blocks_local_and_private_addresses() {
        let blocked = [
            "http://localhost/",
            "http://127.0.0.1/",
            "http://10.1.2.3/",
            "http://169.254.169.254/",
            "http://192.168.1.2/",
            "http://[::1]/",
            "http://[fd00::1]/",
            "file:///C:/secret.txt",
            "data:text/html,hello",
        ];

        for url in blocked {
            assert!(
                validate_static_public_url(url).is_err(),
                "{url} should be blocked"
            );
        }
    }

    #[test]
    fn blocks_non_global_ip_ranges() {
        let blocked = [
            IpAddr::V4(Ipv4Addr::new(100, 64, 0, 1)),
            IpAddr::V4(Ipv4Addr::new(169, 254, 1, 1)),
            IpAddr::V4(Ipv4Addr::new(198, 18, 0, 1)),
            IpAddr::V4(Ipv4Addr::new(224, 0, 0, 1)),
            IpAddr::V6(Ipv6Addr::LOCALHOST),
            "fe80::1".parse::<Ipv6Addr>().expect("ip").into(),
            "2001:db8::1".parse::<Ipv6Addr>().expect("ip").into(),
            "2002:7f00:1::".parse::<Ipv6Addr>().expect("ip").into(),
        ];

        for address in blocked {
            assert!(!is_public_ip(address), "{address} should be blocked");
        }
    }

    #[test]
    fn allows_public_ip_literals_and_hostnames() {
        assert!(validate_static_public_url("https://1.1.1.1/").is_ok());
        assert!(validate_static_public_url("https://example.com/read").is_ok());
        assert!(is_public_ip("8.8.8.8".parse().expect("ip")));
        assert!(is_public_ip("2606:4700:4700::1111".parse().expect("ip")));
    }

    #[test]
    fn reserves_per_domain_slots() {
        let client = SafeHttpClient::with_limits(HttpLimits {
            domain_interval: Duration::from_millis(100),
            ..HttpLimits::default()
        });

        let first = client.reserve_domain_slot("example.com").expect("slot");
        let second = client.reserve_domain_slot("example.com").expect("slot");
        let other = client.reserve_domain_slot("other.example").expect("slot");

        assert!(first.is_zero());
        assert!(second >= Duration::from_millis(80));
        assert!(other.is_zero());
    }
}
