# ot-screener

OT Screener is a generic market screener engine in Rust, with a CLI, an MCP server and a Ratatui TUI.

## License

- **License:** [Apache-2.0](../LICENSE).

## Features

- **6 screener types**: Stock, Crypto, Forex, Bond, Futures, and Coin
- **Filter builders**: `FieldCondition` + `FilterOperator`
- **Fields & presets**: `FieldDef`, `get_preset` / `list_presets`, curated defaults
- **Async HTTP**: `get()` / `stream()` over `reqwest` + rustls
- **Terminal formatting**: field-aware `format_cell` / `format_rows_table` (and `format_value` / `format_row`)
- **Results**: `Vec<ScreenerRow>` (`symbol` + label-keyed `data` map)
- **TUI**: `ot-screener-tui` Ratatui results pane

## Quick example

```rust
use ot_screener::core::crypto::CryptoScreener;
use ot_screener::field::get_preset;
use ot_screener::Result;

#[tokio::main]
async fn main() -> Result<()> {
    let mut screener = CryptoScreener::new();
    screener.select(get_preset("crypto_price")?).set_range(0, 5);
    let rows = screener.get().await?;
    for row in rows {
        println!("{} {:?}", row.symbol, row.data.get("Price"));
    }
    Ok(())
}
```

## Documentation map

| Section                                              | Description                                    |
| ---------------------------------------------------- | ---------------------------------------------- |
| [Installation](getting-started/installation.md)      | Add the crate / build from source              |
| [Quick start](getting-started/quickstart.md)         | First scan in a few minutes                    |
| [Filtering](guide/filtering.md)                      | Operators, conditions, merge rules             |
| [Selecting fields](guide/selecting-fields.md)        | Columns, presets, `select_all`                 |
| [Sorting & range](guide/sorting-pagination.md)       | `sort_by`, `set_range`                         |
| [Streaming](guide/streaming.md)                      | Periodic `stream` polls                        |
| [TUI](guide/tui.md)                                  | `ot-screener-tui` views, builder, payload       |
| [MCP](guide/mcp.md)                                  | `ot-screener-mcp` stdio and Streamable HTTP     |
| [Screeners](guide/screeners.md)                      | Stock / crypto / forex / bond / futures / coin |
| [Examples](examples/crypto.md)                       | Walkthrough of `example_crypto`                |
| [Manual test plan](MANUAL_TEST_PLAN.md)              | How to run tests                               |
| [API overview](api/overview.md)                      | Modules and main types                         |
| [Rust API (rustdoc)](api-rust/ot-screener/index.html) | Generated with `make doc`                      |
| [Changelog](CHANGELOG.md)                            | Version history                                |

## What this crate provides

Typed scanner clients (`StockScreener`, `CryptoScreener`, …), an embedded field catalog, tests (default and optional live HTTP), CLI **`ot-screener`**, TUI **`ot-screener-tui`**, and MCP **`ot-screener-mcp`**.

## Depending on this crate

Package name in `Cargo.toml` is **`ot-screener`** (repo folder may be `ot-screener`). Use a path or git dependency:

```toml
ot-screener = { git = "https://github.com/open-trading-ai/ot-screener", branch = "dev" }
# or: ot-screener = { path = "../ot-screener" }
```

**This crate’s Cargo features:**

| Feature     | What it enables                                           |
| ----------- | --------------------------------------------------------- |
| _(default)_ | Lean library only (no rmcp / Ratatui / clap)              |
| `cli`       | `ot-screener` CLI binary + `init_logging`                  |
| `mcp`       | `ot-screener-mcp` + `ot_screener::mcp` (includes `cli`)     |
| `tui`       | `ot-screener-tui` + `ot_screener::tui` (includes `cli`)     |
| `apps`      | Meta: `cli` + `mcp` + `tui` (Make / Docker / install)     |
| `live`      | Live HTTP tests (`make test-live`)                        |

Path/git consumers (e.g. OT) get the lean default. Repo tooling uses `--features apps` via Make.

Scanner POSTs happen when you call `get()` / `stream()` (or `ot-screener scan` / `ot-screener-tui`) at runtime.

### Logging / debug

Library emits [`tracing`](https://docs.rs/tracing) events. All three binaries call `init_logging()`:

```bash
OT_SCREENER_DEBUG=1 ot-screener scan crypto --limit 3
RUST_LOG=ot_screener=debug,info ot-screener-mcp
```

Per-screener debug (URL + payload at DEBUG): `screener.set_debug(true)` (alias: `set_print_request(true)`).

Errors: library uses **`thiserror`** (`OtScreenerError`); binaries use **`anyhow`** at the process edge.

This repository does **not** ship a browser UI or host-app HTTP routes. Terminal UI: `make run-tui` / `ot-screener-tui`. MCP is `ot-screener-mcp` (stdio locally; Streamable HTTP with `--http` or via Docker on port **6790**).

## Results

`get()` returns **`Vec<ScreenerRow>`**: each row has a `symbol` string and a `data` map keyed by **column label** → JSON value.

Terminal helpers: `format_cell` / `format_rows_table` (field-aware), plus `util::format_value` / `util::format_row`.

## Build and verify

Rust **1.85+** (`rust-version` in `Cargo.toml`; required when building with `mcp` / `apps`).

```bash
make test          # default test suite (--features apps)
make check-lib     # lean lib only (empty features; no rmcp/Ratatui)
make lint          # fmt --check + clippy
make verify        # format-check + clippy + check-lib + tests
make test-live     # against user-configured OT_SCREENER_ENDPOINT (OT_SCREENER_LIVE=1)
make doc           # rustdoc → docs/api-rust/
make help          # all targets
```

Or raw cargo:

```bash
cargo build
cargo test
cargo check --bins --examples
cargo doc --no-deps --open
```

## Docker (Hub + GHCR)

CI publishes to Docker Hub `interchouette/ot-screener`, `ghcr.io/open-trading-ai/ot-screener` (using the built-in `GITHUB_TOKEN`), and optional OpenTradingAI and personal GHCR mirrors.

```bash
make docker-build-dev && make docker-push-dev   # :dev on demand
make version-show                               # suggested GitHub Release tag vX.Y.Z
```

Entrypoint starts TUI + MCP HTTP on **6790** when attached with a TTY; `-d` serves MCP only. CLI one-shot / interactive overrides are supported. Tags `:dev` (manual), `:X.Y.Z` + `:latest` (GitHub Release).

Details: [`docker/README.md`](../docker/README.md).

## Examples

```bash
cargo run --example manual_test
cargo run --example example_crypto    # offline FileSource by default, or OT_SCREENER_ENDPOINT
```

`example_crypto` requires network. See [MANUAL_TEST_PLAN.md](MANUAL_TEST_PLAN.md).

## Tests

| Kind        | Command                                                   |
| ----------- | --------------------------------------------------------- |
| **Default** | `make test` / `cargo test`                                |
| **Live**    | `make test-live` (`OT_SCREENER_LIVE=1`, `--features live`) |
| **Verify**  | `make verify` (fmt + clippy + tests)                      |

Default suite does not call the scanner. Live tests need the `live` feature and `OT_SCREENER_LIVE=1`.

## MCP binary (`rmcp`)

```bash
cargo run --features apps --bin ot-screener-mcp
# or: make run-mcp / ot-screener-mcp after cargo install --path . --features apps
```

Tools: `discover_fields`, `list_field_types`, `custom_query`, `search_stocks` / `search_crypto` / `search_forex`, `get_top_movers`, `list_presets`, `get_preset`, `list_sectors`, `list_countries`, `list_industries`, `list_exchanges`, `list_ratings`, `list_filter_operators`, `list_markets`, `list_index_symbols`, `build_payload`, `search_by_index`.

## Module layout

```
src/
  lib.rs           ScreenerRow, re-exports
  error.rs         OtScreenerError
  filter.rs        FilterOperator, ExtraFilter, Filter, FieldCondition
  util.rs          get_url, headers, millify, format_value / format_row
  beautify.rs      format_cell / format_rows_table (field-aware tones)
  ta.rs            ADX / AO / Bollinger helpers for computed recommendations
  logging.rs       env_debug_enabled; init_logging (feature `cli`)
  core/            Screener builder + Stock/Crypto/Forex/Bond/Futures/Coin
  field/           FieldDef (label, field_name, format, interval, historical)
  mcp/             tools + rmcp server (feature `mcp`)
  tui/             Ratatui pane (feature `tui`; `ot-screener-tui`)
  bin/ot-screener/main.rs
  bin/ot-screener_mcp.rs
  bin/ot-screener_tui.rs
  resolve.rs       Shared market/index/sector wire resolution
examples/
tests/
docs/
docker/
```

## CLI (`ot-screener`) / MCP (`ot-screener-mcp`)

```bash
cargo install --path . --features apps
ot-screener --help
ot-screener                 # interactive prompt
ot-screener scan crypto --limit 5
ot-screener scan stock --preset stock_price --index SP500 --limit 10
ot-screener-mcp             # stdio
ot-screener-mcp --http      # Streamable HTTP on :6790
```

Checkout without install: `make run` / `make run-mcp`, or `cargo run --features apps --bin …`.
CLI checks: `tests/cli.rs` (included in `make test`).
