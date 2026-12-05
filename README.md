# OrbSearch

OrbSearch is a compact, always-on-top desktop search and reading tool built with
Tauri 2, React, TypeScript, Rust, and SQLite.

The idle window is a transparent floating orb. Clicking it expands a 440 x 620
search panel. Built-in public-web crawling works without an API key; an optional
Provider API can be configured as an override. Clicking a result title opens
the original website in an OrbSearch window. The external-link button opens
the result in the default browser, and the book button opens the built-in reader.

## Features

- Keyless built-in web search with a choice of multi-engine aggregation or a single engine.
- Live search suggestions from matching local history. In aggregate and Baidu modes,
  OrbSearch also sends the keyword to Baidu through the app's network configuration.
- Supports direct URL searches and labels domestic and international results,
  placing one result from each region first when both are available.
- Configurable page sizes of 8, 12, 15, or 20 results with previous/next paging.
- Optional local search assistant that detects technical, academic, news, and
  shopping intent, then boosts matching domains and content.
- Local safety screening for every search result, with an optional Safe Browsing
  compatible reputation lookup and a confirmation step before opening a flagged link.
- Optional JSON search API and OpenAI-compatible summary API.
- Search, fetch, and summary capabilities exposed through Rust Provider traits.
- On-demand public page extraction with a built-in Markdown reader.
- Save the extracted article as Markdown or sanitized HTML.
- View the original website in OrbSearch or open it in the default browser.
- Always-on-top transparent floating window with Lucide icons.
- Local SQLite storage for non-secret settings and recent search history.

## OrbSearch-only network path

To send OrbSearch's own search, suggestion, page extraction, summary, and safety requests
through a private network path, open Settings and fill **OrbSearch 应用代理**.
The recommended value is a SOCKS5 proxy with remote DNS, for example
`socks5h://127.0.0.1:1080`. HTTP, HTTPS, SOCKS5, and SOCKS5H endpoints are
accepted. The proxy URL is stored in the regular settings row without
credentials, and the configured `SafeHttpClient` uses it for all Rust-side
HTTP requests. The OrbSearch webpage window and the default browser use their
own network settings.

This setting requires a reachable proxy endpoint. It remains useful when the
VPN provider exposes a local proxy or when the app is running outside the
Windows native VPN path.

## Windows native IKEv2 per-app VPN

In Settings, open **内置 IKEv2（OrbSearch 专用）**, enter your IKEv2 server and
choose **连接并启用分流**. OrbSearch creates a Windows native IKEv2 profile
with a file-path traffic filter for the current executable. Windows handles
authentication and keeps the connection scoped to OrbSearch's traffic.
For subsequent connections the server field can be left empty.

Choose **断开 VPN** to disconnect the application profile. The default browser
and other programs keep their ordinary network path.

The older route-helper implementation remains in the source for compatibility
with existing installed profiles. New connections use the native per-app
profile and do not install the APNIC route table.

The included allocation snapshot is identified in `src-tauri/resources/vpn-routes.txt`.
To rebuild it, download APNIC's `delegated-apnic-latest` statistics and run
`python scripts/update-vpn-routes.py <statistics-file>` before rebuilding the app.

## Provider contract

Search works immediately after launch. Leave the search API URL empty to use
the built-in crawler, or configure a Provider API to override it. Provider
endpoints must use HTTPS and resolve to public network addresses.

In Settings, under **搜索**, choose **内置搜索引擎** and save. Google is available
as a single engine. The default aggregate mode searches Bing, Baidu, DuckDuckGo,
Mojeek, and Sogou concurrently. Each of these engines is also available on its
own. A configured search API takes precedence and falls back to the selected
built-in engine when it returns no usable results.

The built-in crawler removes duplicate URLs, interleaves results in aggregate
mode, and labels each URL as domestic or international. It places one result
from each region first when both are available. Entering a complete public URL
returns a direct-open result. If the app has no results, Baidu, Bing, and Google can
continue the same search in an OrbSearch window.

The search assistant strategy is packaged from
`src-tauri/resources/search-assistant.skill.json`. It runs locally without an
API key and can be disabled in settings.

### Search

OrbSearch sends:

```http
POST <search-api-url>
Authorization: Bearer <search-api-key, when configured>
Content-Type: application/json

{"query":"tauri architecture","limit":8,"page":1,"offset":0}
```

The response can be either an object with a `results` array or a top-level
array:

```json
{
  "results": [
    {
      "title": "Result title",
      "url": "https://example.com/article",
      "snippet": "Optional result description"
    }
  ]
}
```

`limit` is the configured page size and may be 8, 12, 15, or 20. Result URLs
are validated before they are shown. Only public HTTP and HTTPS pages are
accepted.

### Summary

The summary endpoint uses an OpenAI-compatible chat completions shape:

```http
POST <summary-api-url>
Authorization: Bearer <summary-api-key, when configured>
Content-Type: application/json

{
  "model": "model-name",
  "temperature": 0.2,
  "messages": [
    {"role": "system", "content": "..."},
    {"role": "user", "content": "Article text..."}
  ]
}
```

Expected response:

```json
{
  "choices": [
    {"message": {"content": "Generated summary"}}
  ]
}
```

The summary Provider receives only the extracted public article text. It does
not receive API keys from another Provider.

## Security model

- API keys are stored only in the operating system credential store through the
  `keyring` crate. Settings, SQLite rows, source files, and logs never contain
  key values.
- Search, fetch, and summary implementations use dedicated Provider interfaces
  in `src-tauri/src/providers`.
- Remote requests reject `file:`, `data:`, localhost, link-local, private,
  reserved, and other non-public addresses.
- DNS answers are validated and the accepted address is pinned for the request
  to reduce DNS rebinding risk.
- Redirects are followed manually, with every new target revalidated and a
  maximum of five redirects.
- Fetches use a 15 second timeout, 5 MiB response limit, three concurrent
  requests, one request per second per domain, and two retries with backoff.
- Login-required, CAPTCHA-gated, and paid pages are reported as unavailable.
  OrbSearch does not spoof credentials, solve challenges, bypass paywalls, or
  evade anti-bot controls.
- HTML export is sanitized and remote images are removed.
- Search results are screened on the device before display. When a Safe Browsing
  compatible endpoint is configured, only the result URLs are sent to it; query
  text, page contents, and other Providers' keys are never included. A failed
  lookup leaves the local verdict in place instead of blocking results.

## Development

Prerequisites:

- Node.js 20 or newer
- Rust stable with the MSVC target on Windows
- Tauri platform prerequisites, including WebView2 on Windows

```powershell
npm install
npm run dev
```

Run the desktop application:

```powershell
npm run tauri dev
```

### Search crawler CLI

After `npm install`, run the script with either or both locally installed browsers.
It uses Chrome for Google Search and Edge for Bing, with both enabled by default.

```powershell
npm run --silent crawl:search -- "Rust programming language"
npm run --silent crawl:search -- "Rust programming language" --browser chrome --limit 5
npm run --silent crawl:search -- "Rust programming language" --browser edge --limit 5
```

The script writes JSON to standard output. Each result includes `title`, `url`,
`snippet`, `source`, and `browser`. `--limit` caps results from the first page of
each search engine. If one browser fails, `failures` reports the error
alongside any results from the other browser. The script exits with status 1 when
all selected browsers fail, or 2 when the arguments are invalid.

### Verification

```powershell
npm test
npm run build
cargo test --manifest-path src-tauri/Cargo.toml
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
npm run tauri build -- --no-bundle
```

## Local data

SQLite stores the application settings and search history in the Tauri
application data directory. Secret values are kept separately in the operating
system credential store.
