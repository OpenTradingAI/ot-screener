// Copyright 2026 OT Screener contributors
// SPDX-License-Identifier: Apache-2.0

//! ot-screener-mcp - MCP server (stdio by default, optional Streamable HTTP).
//!
//! Logging (stderr): `RUST_LOG=ot_screener=debug` or `OT_SCREENER_DEBUG=1`.
//!
//! ```bash
//! ot-screener-mcp
//! ot-screener-mcp --http
//! ot-screener-mcp --http --listen 0.0.0.0:6790
//! MCP_HTTP=true ot-screener-mcp
//! ```

use std::path::PathBuf;

use anyhow::Result;
use clap::Parser;
use ot_screener::config::{ConfigOverrides, ScreenerConfig, parse_header_pair, set_active_config};
use ot_screener::mcp::server::{DEFAULT_HTTP_LISTEN, run, run_http};

#[derive(Debug, Parser)]
#[command(
    name = "ot-screener-mcp",
    about = "OT Screener MCP server (stdio or Streamable HTTP)",
    version
)]
struct Cli {
    /// Serve Streamable HTTP instead of stdio.
    #[arg(
        long,
        env = "MCP_HTTP",
        value_parser = clap::builder::BoolishValueParser::new()
    )]
    http: bool,

    /// HTTP bind address when --http is set (also: `OT_SCREENER_MCP_ADDR`).
    #[arg(long, env = "OT_SCREENER_MCP_ADDR", default_value = DEFAULT_HTTP_LISTEN)]
    listen: String,

    /// Base HTTP scanner endpoint URL (overrides `OT_SCREENER_ENDPOINT` and ot-screener.toml).
    #[arg(long)]
    endpoint: Option<String>,

    /// Extra HTTP header as Name: value (repeatable; overrides `OT_SCREENER_HEADERS`).
    #[arg(long = "header")]
    headers: Vec<String>,

    /// Path to a runtime JSON field catalog (overrides `OT_SCREENER_FIELDS`).
    #[arg(long)]
    fields: Option<PathBuf>,

    /// Path to a local CSV or JSON fixture file for offline scans (overrides `OT_SCREENER_DATA_FILE`).
    #[arg(long)]
    data_file: Option<PathBuf>,

    /// URL path template per market (default: `{endpoint}/{market}/scan`).
    #[arg(long)]
    path_template: Option<String>,

    /// HTTP request timeout in seconds.
    #[arg(long)]
    timeout: Option<u64>,
}

fn main() -> Result<()> {
    // Load before starting runtime threads, logging, or parsing environment-based CLI flags.
    ot_screener::config::load_dotenv()?;
    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?
        .block_on(async_main())
}

async fn async_main() -> Result<()> {
    ot_screener::logging::init_logging();
    let mut cli = Cli::parse();
    if cli.listen.trim().is_empty() {
        DEFAULT_HTTP_LISTEN.clone_into(&mut cli.listen);
    }

    let mut cfg = ScreenerConfig::load()?;
    let mut parsed_headers = Vec::with_capacity(cli.headers.len());
    for raw in &cli.headers {
        parsed_headers.push(parse_header_pair(raw)?);
    }
    cfg.apply_overrides(ConfigOverrides {
        endpoint: cli.endpoint,
        path_template: cli.path_template,
        headers: parsed_headers,
        fields_path: cli.fields,
        data_file: cli.data_file,
        timeout_secs: cli.timeout,
        ..ConfigOverrides::default()
    });
    if let Some(fields_path) = &cfg.fields_path {
        ot_screener::field::load_catalog_from_file(fields_path)?;
    }
    set_active_config(cfg);

    if cli.http {
        tracing::info!(addr = %cli.listen, "ot-screener-mcp starting (HTTP)");
        run_http(&cli.listen)
            .await
            .map_err(|err| anyhow::anyhow!("{err}"))?;
    } else {
        tracing::info!("ot-screener-mcp starting (stdio)");
        run().await.map_err(|err| anyhow::anyhow!("{err}"))?;
    }
    Ok(())
}
