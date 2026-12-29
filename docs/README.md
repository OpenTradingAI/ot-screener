<div align="center">

# OT Screener

**Generic market screener engine in Rust — library, CLI, MCP server, and Ratatui TUI.**

[open-trading.ai](https://open-trading.ai) · [open-trading.dev](https://open-trading.dev) · [docs.open-trading.dev](https://docs.open-trading.dev)

</div>

---

> **Disclaimer & Compliance**: OT Screener is a generic, vendor-neutral market screener engine. It ships with no built-in third-party scanner URLs or proprietary field catalogs. Users are solely responsible for configuring their own data sources and complying with the terms of service, licensing, and rate limits of any data provider they connect it to. Nothing in this project constitutes financial or investment advice.

## Features

- **Pluggable `DataSource` trait**: swap or implement any market data backend:
  - `HttpSource`: generic JSON-over-HTTP scanner client configured at runtime (endpoint URL, per-market path template, custom HTTP headers, timeout)
  - `FileSource`: offline CSV/JSON fixture reader with local filtering, sorting, pagination, and column projection
- **6 asset-class screeners**: Stock, Crypto, Forex, Bond, Futures, and Coin (`ot_screener::core`)
- **Runtime field catalog**: small built-in neutral fallback catalog plus user-supplied JSON catalogs loaded at runtime via `OT_SCREENER_FIELDS`, `ot-screener.toml`, or `--fields`
- **Filter & query engine**: composable `FieldCondition`, `FilterOperator`, sorting, pagination, TA helpers (`ot_screener::ta`), and table beautification (`ot_screener::beautify`)
- **Multiple interfaces**:
  - Lean Rust library (`ot_screener`, zero CLI/TUI/MCP dependencies by default)
  - CLI (`ot-screener`, feature `cli`) with table/JSON/CSV output and interactive prompt
  - MCP server (`ot-screener-mcp`, feature `mcp`, stdio or Streamable HTTP)
  - Ratatui TUI (`ot-screener-tui`, feature `tui`)

## Quick start (offline with `FileSource`)

Run immediately without any network endpoint using the bundled neutral fixtures:

```bash
# CLI scan against local JSON fixture
cargo run --features cli --bin ot-screener -- \
  --data-file tests/fixtures/sample_crypto.json \
  scan crypto --preset crypto_price --limit 5

# CLI scan with a custom runtime field catalog
cargo run --features cli --bin ot-screener -- \
  --fields examples/sample_catalog.json \
  --data-file tests/fixtures/sample_stocks.csv \
  scan stock --filter "close:greater:100" --sort-by close

# Runnable Rust examples (both run offline by default)
cargo run --example manual_test
cargo run --example example_crypto
```

See [examples](../examples/README.md) for the webhook example.

## Pluggable `DataSource` trait

Implement `ot_screener::DataSource` to plug in any data provider, database, or local fixture:

```rust
use std::sync::Arc;
use ot_screener::core::Screener;
use ot_screener::field::FieldDef;
use ot_screener::filter::{FieldCondition, FilterOperator};
use ot_screener::source::{FileSource, HttpSource};
use serde_json::json;

# async fn demo() -> ot_screener::Result<()> {
// Option A: offline local CSV/JSON fixture
let file_source = Arc::new(FileSource::from_file("tests/fixtures/sample_crypto.json")?);

// Option B: runtime-configured JSON-over-HTTP scanner endpoint
let http_source = Arc::new(
    HttpSource::new("https://scanner.example.com")?
        .with_path_template("{endpoint}/{market}/scan")
        .with_header("Origin", "https://example.com")?,
);

let mut screener = Screener::new("crypto");
screener
    .set_source(file_source) // or http_source
    .select([FieldDef::new("Name", "name"), FieldDef::new("Price", "close")])
    .where_condition(FieldCondition::new("close", FilterOperator::Above, json!(1000.0)))?
    .sort_by("close", false)
    .set_range(0, 10);

let rows = screener.get().await?;
# let _ = (rows, http_source);
# Ok(())
# }
```

## Configuring an HTTP endpoint locally

No scanner or webhook URL is hardcoded in OT Screener. Set your scanner endpoint before running
an HTTP scan.

### Environment variables and `.env`

Copy `.env.example` to `.env` in the directory where you run the application and fill in
the values you need. `.env` is gitignored.

```bash
cp .env.example .env
```

The CLI, MCP server and TUI load `.env` from the current working directory at startup.
A missing `.env` is ignored. Existing process environment variables are never overwritten.
Empty scanner and webhook values are ignored. An empty `OT_SCREENER_MCP_ADDR` is treated
as unset so the default bind address is kept.

Precedence, highest to lowest:

1. **CLI flags** (`--endpoint`, `--header`, `--fields`, `--data-file`, `--path-template`, `--timeout`)
2. **Process environment variables**
3. **`.env`** in the current working directory
4. **Optional `ot-screener.toml`**

For Docker or a VPS, pass the same file with `docker run --env-file .env`, or use the
`env_file` entry in the Compose files. See [Docker](../docker/README.md#configuration).

| Environment variable | Optional TOML setting | Meaning |
| --- | --- | --- |
| `OT_SCREENER_ENDPOINT` | `endpoint` | Scanner base URL |
| `OT_SCREENER_PATH_TEMPLATE` | `path_template` | Scanner URL template per market |
| `OT_SCREENER_METAINFO_PATH_TEMPLATE` | `metainfo_path_template` | Field discovery URL template |
| `OT_SCREENER_HEADERS` | `[headers]` | Extra headers: `Name: value;Name2: value2` |
| `OT_SCREENER_FIELDS` | `fields_path` | Explicit JSON field catalog |
| `OT_SCREENER_DATA_FILE` | `data_file` | Local CSV/JSON data file |
| `OT_SCREENER_TIMEOUT` | `timeout_secs` | Scanner timeout in seconds (default 30) |
| `OT_SCREENER_CACHE_DIR` | `cache_dir` | Field catalog cache directory |
| `OT_SCREENER_CACHE_TTL` | `cache_ttl_secs` | Field catalog cache lifetime in seconds |
| `OT_SCREENER_NEWS_ENDPOINT` | `news_endpoint` | News headlines endpoint |
| `OT_SCREENER_ARTICLE_BASE_URL` | `article_base_url` | Base URL for relative article paths |
| `OT_SCREENER_HISTORY_FILE` | `history_file` | Interactive CLI history file |
| `OT_SCREENER_WEBHOOK_URL` | `[webhook] url` | HTTPS webhook URL (no default; HTTP only for localhost, 127.0.0.1 and `[::1]`) |
| `OT_SCREENER_WEBHOOK_TOKEN` | `[webhook] token` | Optional webhook bearer token |
| `OT_SCREENER_WEBHOOK_SECRET` | `[webhook] secret` | Optional HMAC-SHA256 signing secret |
| `OT_SCREENER_WEBHOOK_SUCCESS_FIELD` | `[webhook] success_field` | Optional top-level JSON response field to check |
| `OT_SCREENER_WEBHOOK_SUCCESS_VALUES` | `[webhook] success_values` | Comma-separated response values that count as delivered |
| `OT_SCREENER_WEBHOOK_MESSAGE` | `[webhook] message` | Webhook message template |
| `OT_SCREENER_WEBHOOK_STATE_FILE` | `[webhook] state_file` | Webhook deduplication state file |
| `OT_SCREENER_WEBHOOK_TIMEOUT` | `[webhook] timeout_secs` | Webhook timeout in seconds (default 15) |

`OT_SCREENER_DEBUG` and `OT_SCREENER_MCP_ADDR` are also listed in `.env.example`.

### Optional TOML configuration

As an alternative, you can copy [`ot-screener.example.toml`](../ot-screener.example.toml) to
`ot-screener.toml` (gitignored). It is searched in the current working directory, then
`$XDG_CONFIG_HOME/ot-screener/ot-screener.toml`, then `~/.config/ot-screener/ot-screener.toml`.

```toml
endpoint = "https://scanner.example.com"

[webhook]
url = "https://hooks.example.com/alerts"
message = "BUY {symbol}"
```

## Webhook alerts

Available with the `webhook` Cargo feature, which is enabled by `cli` and `apps`.
```bash
# Preview alerts (scan still runs; no webhook requests or state changes)
ot-screener scan crypto --preset crypto_price --filter "change:greater:3" --webhook

# Send one {"message": "..."} POST per matching row
ot-screener scan crypto --preset crypto_price --filter "change:greater:3" --webhook --send
```

The default message is `Alert: {ticker}`. Placeholders:

- `{symbol}`: symbol without the exchange prefix, for example `BTCUSDT`
- `{ticker}`: full identifier returned by the scan, for example `BINANCE:BTCUSDT`
- `{exchange}`: exchange prefix
- `{change}` and any selected column label, for example `{Price}` or `{Change %}`

Each full instrument identifier is sent at most once per UTC day (reset at 00:00 UTC).
Only successful (2xx) deliveries are recorded, in `./ot-screener-webhook-state.json` by default, following the optional [success check](../examples/README.md#success-check).
HTTP status and response body are printed (to stderr with JSON scan output).
Failed deliveries are not retried automatically; after a timeout, check the receiver before
running again, because it may have processed the message. Use separate state files for
independent strategies or destinations.

As one example, Nyria accepts this format at `https://api.nyria.io/v1/alerts`; see
[the webhook example](../examples/README.md#scan-to-webhook). Any other webhook accepting
`{"message": ...}` works the same way.

## Runtime field catalog schema

When no `OT_SCREENER_FIELDS` / `fields_path` / `--fields` is provided, OT Screener uses a small built-in neutral catalog covering common generic fields (`name`, `description`, `close`, `change`, `volume`, `market_cap_basic`, `RSI`, `Recommend.All`, `sector`, `exchange`, etc.).

To supply your own field definitions, presets, markets, or metadata tables, provide a JSON file matching the schema in [`examples/sample_catalog.json`](../examples/sample_catalog.json):

```json
{
  "defaults": {
    "crypto": ["NAME", "DESCRIPTION", "PRICE", "CHANGE"],
    "stock": ["NAME", "DESCRIPTION", "PRICE", "CHANGE", "VOLUME"]
  },
  "presets": {
    "crypto_price": ["crypto.NAME", "crypto.PRICE", "crypto.CHANGE"]
  },
  "catalog": {
    "crypto": {
      "NAME":  { "label": "Name",  "field_name": "name",  "format": null,       "interval": false, "historical": false },
      "PRICE": { "label": "Price", "field_name": "close", "format": "currency", "interval": true,  "historical": true  }
    }
  },
  "markets":       [{ "const": "AMERICA", "value": "america" }],
  "types":         [{ "const": "STOCK",   "value": "stock" }],
  "symbol_types":  [{ "const": "ETF",     "value": ["etf"] }],
  "index_symbols": [{ "const": "SAMPLE_LARGE_CAP", "value": "SAMPLE;LARGE", "label": "Sample Large Cap" }],
  "sectors":       [{ "const": "TECHNOLOGY", "value": "Technology" }],
  "countries":     [{ "const": "US", "value": "United States" }],
  "industries":    [{ "const": "SOFTWARE", "value": "Software" }],
  "exchanges":     [{ "const": "EXA", "value": "EXA" }]
}
```

All top-level keys are optional. Exchanges, sectors, countries, industries, markets, and index tokens also accept arbitrary strings directly even if they are not listed in the catalog.

## Development & gates

```bash
cargo build --all-targets --all-features
cargo test --features apps
cargo clippy --all-targets --all-features -- -D warnings
cargo fmt --check
```

## Docker

Prebuilt multi-binary images (`ot-screener`, `ot-screener-mcp`, `ot-screener-tui`) are published to:

- GHCR: `ghcr.io/open-trading-ai/ot-screener`
- Docker Hub: `interchouette/ot-screener`

See [`docker/README.md`](../docker/README.md) for compose and runtime environment variables.

## License

Licensed under [Apache-2.0](../LICENSE).

## Automatic field discovery

When an HTTP `endpoint` is configured and no explicit `fields_path` (`OT_SCREENER_FIELDS`) is set,
OT Screener discovers available columns automatically per market via `POST {endpoint}/{market}/metainfo`
(template configurable via `metainfo_path_template` / `OT_SCREENER_METAINFO_PATH_TEMPLATE`).
Discovered catalogs are cached on disk under `$XDG_CACHE_HOME/ot-screener/fields-<market>.json`
(override with `cache_dir` / `OT_SCREENER_CACHE_DIR`, default TTL 7 days via `cache_ttl_secs` / `OT_SCREENER_CACHE_TTL`)
and merged with the built-in fallback catalog.

```bash
# Refresh and cache fields for a market
ot-screener fields --refresh --asset crypto --limit 20

# Search discovered fields (omit query to list)
ot-screener fields rsi --asset stock --limit 10
```

## News & article retrieval

Configure `news_endpoint` (`OT_SCREENER_NEWS_ENDPOINT`) and `article_base_url` (`OT_SCREENER_ARTICLE_BASE_URL`)
in `ot-screener.toml` or environment variables to fetch headlines and plain-text article bodies via library
(`ot_screener::news::NewsClient`), CLI, or MCP (`get_news`, `get_article`):

```bash
# Fetch headlines for a symbol (omit --symbol for global news)
ot-screener news --symbol NASDAQ:AAPL --lang en --limit 10

# Extract plain-text article body for a story_path
ot-screener article "/news/example-story-path"
```
