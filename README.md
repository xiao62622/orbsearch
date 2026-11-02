# OrbSearch

OrbSearch is a compact, always-on-top desktop search and reading tool built with
Tauri 2, React, TypeScript, Rust, and SQLite.

The idle window is a transparent floating orb. Clicking it expands a 440 x 620
search panel. Search results come from a configurable Provider API; article text
is fetched only after the user opens a result.

## Features

- Configurable JSON search API and OpenAI-compatible summary API.
- Search, fetch, and summary capabilities exposed through Rust Provider traits.
- On-demand public page extraction with a built-in Markdown reader.
- Save the extracted article as Markdown or sanitized HTML.
- Open the original public page in the system browser.
- Always-on-top transparent floating window with Lucide icons.
- Local SQLite storage for non-secret settings and recent search history.

## Provider contract

Configure endpoints from the settings view. Provider endpoints must use HTTPS
and resolve to public network addresses.

### Search

OrbSearch sends:

```http
POST <search-api-url>
Authorization: Bearer <search-api-key, when configured>
Content-Type: application/json

{"query":"tauri architecture","limit":8}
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

Result URLs are validated before they are shown. Only public HTTP and HTTPS
pages are accepted.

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

Verification:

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
