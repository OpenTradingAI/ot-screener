# Installation

Rust **1.85+** (`rust-version` in `Cargo.toml`; required when building with `mcp` / `apps`).

## Install the CLI

```bash
# from this repository (installs `ot-screener`, `ot-screener-mcp`, `ot-screener-tui`)
cargo install --path . --features apps
ot-screener --help
ot-screener scan crypto --limit 5
ot-screener-mcp
ot-screener-tui crypto --limit 5
```

From a checkout without installing: `make run` / `make run-mcp` / `make run-tui` (default `--features apps`).

## From source (develop this repository)

```bash
make build          # --features apps
make test
make check-lib      # lean lib only (empty features)
make doc            # rustdoc → docs/api-rust/
```

## As a path dependency

Default features are **lean** (no rmcp / Ratatui / clap). Suitable for embedding the scanner client:

```toml
[dependencies]
ot-screener = { path = "../ot-screener" }
tokio = { version = "1", features = ["macros", "rt-multi-thread"] }
```

## Features

| Feature     | Purpose                                         |
| ----------- | ----------------------------------------------- |
| _(default)_ | Lean library only                               |
| `cli`       | `ot-screener` CLI + `init_logging`               |
| `mcp`       | MCP binary + `ot_screener::mcp` (includes `cli`) |
| `tui`       | TUI binary + `ot_screener::tui` (includes `cli`) |
| `apps`      | Meta: `cli` + `mcp` + `tui`                     |
| `live`      | Live HTTP tests (`make test-live`)              |

```bash
cargo test --features apps,live   # still needs OT_SCREENER_LIVE=1 for e2e
cargo run --features apps --bin ot-screener-tui -- crypto --limit 5
# or: make run-tui ARGS='crypto --limit 5'
```

## Runtime field catalog

Supply a custom JSON field catalog via `OT_SCREENER_FIELDS`, `fields_path` in
`ot-screener.toml`, or `--fields <path>`. See `examples/sample_catalog.json` and
`docs/README.md` for the schema.

## Supply chain (local)

```bash
cargo install cargo-audit cargo-deny   # once
make audit                             # rustsec advisories
make deny                              # licenses / bans (deny.toml)
```

Run locally before releases (`make audit` / `make deny`).

## Docker

```bash
make docker-build-dev   # :dev tags (Hub + GHCR names)

docker pull ghcr.io/open-trading-ai/ot-screener:dev
docker run -d -p 6790:6790 ghcr.io/open-trading-ai/ot-screener:dev
docker run -it -p 6790:6790 ghcr.io/open-trading-ai/ot-screener:dev
docker run --rm ghcr.io/open-trading-ai/ot-screener:dev ot-screener --help
```

Image ships CLI, TUI, and MCP (HTTP on **6790**). See [docker/README.md](../../docker/README.md).
