// Copyright 2026 OT Screener contributors
// SPDX-License-Identifier: Apache-2.0

//! `ot-screener` - command-line client for the library.
//!
//! ```bash
//! cargo run --features apps --bin ot-screener -- --help
//! cargo run --features apps --bin ot-screener -- scan crypto --limit 5
//! cargo run --features apps --bin ot-screener -- payload stock --index SP500
//! OT_SCREENER_DEBUG=1 cargo run --features apps --bin ot-screener -- scan stock --limit 3
//! # no subcommand: interactive prompt until quit / exit / EOF
//! cargo run --features apps --bin ot-screener
//! ```

mod output;

use std::io::{self, IsTerminal, Write};
use std::path::PathBuf;

use anyhow::Result;
use clap::{ArgAction, CommandFactory, Parser, Subcommand, ValueEnum};
use ot_screener::ScreenerRow;
use ot_screener::config::{
    ConfigOverrides, ScreenerConfig, effective_config, parse_header_pair, set_active_config,
};
use ot_screener::core::Screener;
use ot_screener::field::{
    Asset, FieldDef, all_markets, all_sectors, default_fields, discover_fields_for_market,
    ensure_catalog_discovered, get_preset, list_presets, search_fields,
};
use ot_screener::news::NewsClient;
use ot_screener::query_config::{
    apply_filters, apply_filters_json, apply_sort, parse_filter_token, parse_filters_arg,
};
use ot_screener::resolve::apply_stock_index_markets;
use rustyline::DefaultEditor;
use rustyline::error::ReadlineError;

use output::{ColorWhen, ScanFormat, print_scan_rows};

#[derive(Debug, Clone, Copy, ValueEnum)]
enum AssetArg {
    Stock,
    Crypto,
    Forex,
    Bond,
    Futures,
    Coin,
}

impl AssetArg {
    const fn asset(self) -> Asset {
        match self {
            Self::Stock => Asset::Stock,
            Self::Crypto => Asset::Crypto,
            Self::Forex => Asset::Forex,
            Self::Bond => Asset::Bond,
            Self::Futures => Asset::Futures,
            Self::Coin => Asset::Coin,
        }
    }
}

#[derive(Debug, Parser)]
#[command(
    name = "ot-screener",
    about = "OT Screener market screener (library + CLI)",
    after_help = "With no subcommand, starts an interactive prompt (type quit or exit to leave).",
    subcommand_required = false,
    arg_required_else_help = false,
    version
)]
struct Cli {
    /// Force screener debug logs (also: `OT_SCREENER_DEBUG=1`).
    #[arg(long, global = true)]
    debug: bool,

    /// Base HTTP scanner endpoint URL (overrides `OT_SCREENER_ENDPOINT` and `ot-screener.toml`).
    #[arg(long, global = true)]
    endpoint: Option<String>,

    /// Extra HTTP header as `Name: value` (repeatable; overrides `OT_SCREENER_HEADERS`).
    #[arg(long = "header", global = true)]
    headers: Vec<String>,

    /// Path to a runtime JSON field catalog (overrides `OT_SCREENER_FIELDS`).
    #[arg(long, global = true)]
    fields: Option<PathBuf>,

    /// Path to a local CSV or JSON fixture file for offline scans (overrides `OT_SCREENER_DATA_FILE`).
    #[arg(long, global = true)]
    data_file: Option<PathBuf>,

    /// URL path template per market (default: `{endpoint}/{market}/scan`).
    #[arg(long, global = true)]
    path_template: Option<String>,

    /// HTTP request timeout in seconds.
    #[arg(long, global = true)]
    timeout: Option<u64>,

    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// Run a scan against the configured data source (HTTP endpoint or local fixture) and print rows.
    Scan(ScanArgs),
    /// Print request JSON only (no network).
    Payload(ScanArgs),
    /// List preset names.
    Presets,
    /// List, search, or refresh the field catalog.
    Fields {
        /// Optional search substring (omit to list fields).
        query: Option<String>,
        #[arg(long, value_enum, default_value_t = AssetArg::Stock)]
        asset: AssetArg,
        /// Optional market segment override for discovery (e.g. america, crypto).
        #[arg(long)]
        market: Option<String>,
        #[arg(long, default_value_t = 20)]
        limit: usize,
        /// Force-refresh field metadata from the configured endpoint and update cache.
        #[arg(long)]
        refresh: bool,
    },
    /// Fetch news headlines from the configured news endpoint.
    News {
        /// Optional symbol filter (e.g. NASDAQ:AAPL, BINANCE:BTCUSDT); omit for global news.
        #[arg(long)]
        symbol: Option<String>,
        /// Language code (default: en).
        #[arg(long, default_value = "en")]
        lang: String,
        /// Maximum headlines to display.
        #[arg(long, default_value_t = 20)]
        limit: usize,
        /// Output raw JSON.
        #[arg(long)]
        json: bool,
    },
    /// Fetch plain-text article body for a story path returned by `news`.
    Article {
        /// Story path (relative to `article_base_url` or full URL).
        story_path: String,
    },
    /// List stock markets (const → wire).
    Markets,
    /// List sectors (const → wire).
    Sectors,
}

#[derive(Debug, Clone, clap::Args)]
struct ScanArgs {
    asset: AssetArg,
    /// Preset name (see `ot-screener presets`).
    #[arg(long)]
    preset: Option<String>,
    /// Result window start (inclusive).
    #[arg(long, default_value_t = 0)]
    from: u32,
    /// Max rows (window end = from + limit).
    #[arg(long, default_value_t = 10)]
    limit: u32,
    /// Name/description search text.
    #[arg(long)]
    search: Option<String>,
    /// Stock markets CSV (const or wire), e.g. `AMERICA`.
    #[arg(long)]
    markets: Option<String>,
    /// Stock index CSV (const or wire), e.g. `SP500`.
    #[arg(long)]
    index: Option<String>,
    /// Repeatable `FIELD:OP:VALUE` filter, e.g. `close:greater:100`.
    #[arg(long = "filter", action = ArgAction::Append)]
    filter: Vec<String>,
    /// JSON array or object of `{field, op, value}` filters.
    #[arg(long)]
    filters: Option<String>,
    /// Sort field (const, technical, or label).
    #[arg(long)]
    sort_by: Option<String>,
    /// Sort ascending (default: descending).
    #[arg(long, default_value_t = false)]
    ascending: bool,
    /// Output shape for `scan` (ignored by `payload`).
    #[arg(long, value_enum, default_value_t = ScanFormat::Table)]
    format: ScanFormat,
    /// Shorthand for `--format json` (scan only).
    #[arg(long)]
    json: bool,
    /// ANSI colors for `--format table` cells.
    #[arg(long, value_enum, default_value_t = ColorWhen::Auto)]
    color: ColorWhen,
    #[command(flatten)]
    alerts: WebhookArgs,
}

#[derive(Debug, Clone, clap::Args)]
struct WebhookArgs {
    /// Preview a webhook alert for each matching row (dry run).
    #[arg(long)]
    webhook: bool,
    /// Actually send webhook alerts; requires --webhook.
    #[arg(long, requires = "webhook")]
    send: bool,
}

fn apply_cli_config(cli: &Cli) -> Result<()> {
    let mut cfg = ScreenerConfig::load()?;
    let mut parsed_headers = Vec::with_capacity(cli.headers.len());
    for raw in &cli.headers {
        parsed_headers.push(parse_header_pair(raw)?);
    }
    cfg.apply_overrides(ConfigOverrides {
        endpoint: cli.endpoint.clone(),
        path_template: cli.path_template.clone(),
        headers: parsed_headers,
        fields_path: cli.fields.clone(),
        data_file: cli.data_file.clone(),
        timeout_secs: cli.timeout,
        ..ConfigOverrides::default()
    });
    if let Some(fields_path) = &cfg.fields_path {
        ot_screener::field::load_catalog_from_file(fields_path)?;
    }
    set_active_config(cfg);
    Ok(())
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
    let cli = Cli::parse();
    ot_screener::logging::init_logging();
    apply_cli_config(&cli)?;

    match cli.command {
        Some(command) => run_command(command, cli.debug).await,
        None => run_interactive(cli.debug).await,
    }
}

fn history_path() -> Option<PathBuf> {
    effective_config()
        .ok()
        .and_then(|cfg| cfg.resolved_history_file())
}

async fn run_interactive(debug: bool) -> Result<()> {
    let mut stdout = io::stdout();
    writeln!(
        stdout,
        "ot-screener interactive mode - enter a subcommand (scan, payload, ...); quit or exit to leave"
    )?;
    stdout.flush()?;

    if io::stdin().is_terminal() {
        run_interactive_readline(debug).await
    } else {
        run_interactive_plain(debug).await
    }
}

async fn run_interactive_readline(debug: bool) -> Result<()> {
    let mut rl = DefaultEditor::new()?;
    let hist = history_path();
    if let Some(path) = hist.as_ref() {
        let _ = rl.load_history(path);
    }

    loop {
        match rl.readline("ot-screener> ") {
            Ok(line) => {
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    continue;
                }
                let _ = rl.add_history_entry(trimmed);
                if handle_interactive_line(trimmed, debug).await? {
                    break;
                }
            }
            Err(ReadlineError::Interrupted) => {}
            Err(ReadlineError::Eof) => {
                println!();
                break;
            }
            Err(err) => return Err(err.into()),
        }
    }

    if let Some(path) = hist.as_ref() {
        let _ = rl.save_history(path);
    }
    Ok(())
}

async fn run_interactive_plain(debug: bool) -> Result<()> {
    let mut stdout = io::stdout();
    loop {
        write!(stdout, "ot-screener> ")?;
        stdout.flush()?;
        let mut line = String::new();
        let n = io::stdin().read_line(&mut line)?;
        if n == 0 {
            writeln!(stdout)?;
            break;
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if handle_interactive_line(trimmed, debug).await? {
            break;
        }
    }
    Ok(())
}

/// Returns `true` when the interactive session should end.
async fn handle_interactive_line(trimmed: &str, debug: bool) -> Result<bool> {
    if matches!(trimmed.to_ascii_lowercase().as_str(), "quit" | "exit" | "q") {
        return Ok(true);
    }
    if matches!(trimmed, "help" | "--help" | "-h") {
        let _ = Cli::command().print_help();
        println!();
        return Ok(false);
    }

    let mut argv = vec!["ot-screener".to_string()];
    argv.extend(trimmed.split_whitespace().map(str::to_string));
    match Cli::try_parse_from(&argv) {
        Ok(parsed) => match parsed.command {
            Some(command) => {
                if let Err(err) = run_command(command, debug || parsed.debug).await {
                    eprintln!("{err:#}");
                }
            }
            None => {
                eprintln!("enter a subcommand (e.g. scan crypto --limit 5), or quit");
            }
        },
        Err(err) => {
            // Clap already formats help / usage; print without exiting the prompt.
            eprint!("{err}");
        }
    }
    Ok(false)
}

async fn run_command(command: Commands, debug: bool) -> Result<()> {
    match command {
        Commands::Scan(args) => {
            // Validate webhook settings before scanning.
            let webhook = if args.alerts.webhook {
                Some(ot_screener::webhook::Webhook::new(
                    effective_config()?.webhook,
                )?)
            } else {
                None
            };
            if let Ok(cfg) = effective_config() {
                let _ = ensure_catalog_discovered(&cfg, args.asset.asset(), None).await;
            }
            let fields = resolve_fields(args.asset, args.preset.as_deref())?;
            let rows = run_scan(&args, debug).await?;
            print_scan_rows(&rows, &fields, args.format, args.color, args.json)?;
            if let Some(webhook) = webhook {
                use ot_screener::webhook::Delivery;
                let delivery = if args.alerts.send {
                    Delivery::Send
                } else {
                    Delivery::Preview
                };
                let json_output = args.json || matches!(args.format, ScanFormat::Json);
                webhook
                    .notify(&rows, delivery, |event| {
                        if json_output {
                            eprintln!("{event}");
                        } else {
                            println!("{event}");
                        }
                    })
                    .await?;
            }
            if !rows.is_empty() {
                tracing::info!(count = rows.len(), "scan done");
            }
        }
        Commands::Payload(args) => {
            if args.alerts.webhook || args.alerts.send {
                anyhow::bail!("--webhook and --send are only supported by the scan command");
            }
            let payload = build_payload_only(&args, debug)?;
            println!("{}", serde_json::to_string_pretty(&payload)?);
        }
        Commands::Presets => {
            for name in list_presets() {
                println!("{name}");
            }
        }
        Commands::Fields {
            query,
            asset,
            market,
            limit,
            refresh,
        } => run_fields(query, asset, market, limit, refresh).await?,
        Commands::News {
            symbol,
            lang,
            limit,
            json,
        } => run_news(symbol, lang, limit, json).await?,
        Commands::Article { story_path } => {
            let cfg = effective_config()?;
            let client = NewsClient::from_config(&cfg)?;
            let body = client.get_article(&story_path).await?;
            println!("{body}");
        }
        Commands::Markets => {
            for m in all_markets() {
                println!("{}  {}", m.const_name, m.value);
            }
        }
        Commands::Sectors => {
            for s in all_sectors() {
                println!("{}  {}", s.const_name, s.value);
            }
        }
    }
    Ok(())
}

async fn run_fields(
    query: Option<String>,
    asset: AssetArg,
    market: Option<String>,
    limit: usize,
    refresh: bool,
) -> Result<()> {
    let cfg = effective_config()?;
    if refresh {
        let report =
            discover_fields_for_market(&cfg, asset.asset(), market.as_deref(), true).await?;
        if let Some(path) = report.cache_path {
            eprintln!(
                "Refreshed {} fields for {} ({} added, cache: {})",
                report.total_fields,
                report.market,
                report.added_fields,
                path.display()
            );
        } else {
            eprintln!(
                "Refreshed {} fields for {} ({} added)",
                report.total_fields, report.market, report.added_fields
            );
        }
    } else if let Err(err) = ensure_catalog_discovered(&cfg, asset.asset(), market.as_deref()).await
    {
        tracing::debug!(error = %err, "auto field discovery skipped/failed");
    }
    let q = query.as_deref().unwrap_or("");
    let hits = search_fields(asset.asset(), q);
    for def in hits.into_iter().take(limit.max(1)) {
        println!("{}  ({})", def.field_name, def.label);
    }
    Ok(())
}

async fn run_news(symbol: Option<String>, lang: String, limit: usize, json: bool) -> Result<()> {
    let cfg = effective_config()?;
    let client = NewsClient::from_config(&cfg)?;
    let items: Vec<_> = client
        .get_news(symbol.as_deref(), &lang)
        .await?
        .into_iter()
        .take(limit.max(1))
        .collect();
    if json {
        println!("{}", serde_json::to_string_pretty(&items)?);
    } else if items.is_empty() {
        println!("No news items.");
    } else {
        for item in items {
            let provider = item.provider.as_deref().unwrap_or("-");
            println!("[{}] ({}) {}", item.published_iso, provider, item.title);
            if let Some(path) = item.story_path {
                println!("  {path}");
            }
        }
    }
    Ok(())
}

fn resolve_fields(asset: AssetArg, preset: Option<&str>) -> ot_screener::Result<Vec<FieldDef>> {
    if let Some(name) = preset {
        return get_preset(name);
    }
    Ok(default_fields(asset.asset()))
}

fn configure_inner(inner: &mut Screener, args: &ScanArgs, debug: bool) -> ot_screener::Result<()> {
    let asset = args.asset.asset();
    let fields = resolve_fields(args.asset, args.preset.as_deref())?;
    if debug || ot_screener::logging::env_debug_enabled() {
        inner.set_debug(true);
    }
    inner
        .select(fields)
        .set_range(args.from, args.from.saturating_add(args.limit));
    if let Some(q) = args.search.as_deref() {
        inner.search(q)?;
    }
    let mut conditions = Vec::with_capacity(args.filter.len());
    for token in &args.filter {
        conditions.push(parse_filter_token(token)?);
    }
    apply_filters(inner, asset, &conditions)?;
    let json_filters = parse_filters_arg(args.filters.as_deref())?;
    apply_filters_json(inner, asset, &json_filters)?;
    apply_sort(inner, asset, args.sort_by.as_deref(), args.ascending)?;
    if matches!(args.asset, AssetArg::Stock) {
        apply_stock_index_markets(inner, args.index.as_deref(), args.markets.as_deref())?;
    } else if args.markets.is_some() || args.index.is_some() {
        return Err(ot_screener::OtScreenerError::InvalidRequest(
            "--markets / --index only apply to stock".into(),
        ));
    }
    Ok(())
}

fn build_payload_only(args: &ScanArgs, debug: bool) -> Result<serde_json::Value> {
    Ok(ot_screener::core::with_asset_screener(
        args.asset.asset(),
        |inner| {
            configure_inner(inner, args, debug)?;
            inner.build_payload()
        },
    )?)
}

async fn run_scan(args: &ScanArgs, debug: bool) -> Result<Vec<ScreenerRow>> {
    Ok(
        ot_screener::core::get_for_asset(args.asset.asset(), |inner| {
            configure_inner(inner, args, debug)
        })
        .await?,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_subcommand_still_required_shape() {
        let cli = Cli::try_parse_from(["ot-screener", "presets"]).unwrap();
        assert!(matches!(cli.command, Some(Commands::Presets)));
    }

    #[test]
    fn webhook_flags_default_to_preview_and_require_webhook() {
        let cli = Cli::try_parse_from(["ot-screener", "scan", "crypto", "--webhook"]).unwrap();
        assert!(matches!(
            cli.command,
            Some(Commands::Scan(ScanArgs {
                alerts: WebhookArgs {
                    webhook: true,
                    send: false
                },
                ..
            }))
        ));
        let cli =
            Cli::try_parse_from(["ot-screener", "scan", "crypto", "--webhook", "--send"]).unwrap();
        assert!(matches!(
            cli.command,
            Some(Commands::Scan(ScanArgs {
                alerts: WebhookArgs {
                    webhook: true,
                    send: true
                },
                ..
            }))
        ));
        assert!(Cli::try_parse_from(["ot-screener", "scan", "crypto", "--send"]).is_err());
    }

    #[test]
    fn parse_no_subcommand_is_interactive() {
        let cli = Cli::try_parse_from(["ot-screener"]).unwrap();
        assert!(cli.command.is_none());
    }

    #[test]
    fn interactive_line_parses_scan() {
        let argv = ["ot-screener", "scan", "crypto", "--limit", "2"];
        let cli = Cli::try_parse_from(argv).unwrap();
        match cli.command {
            Some(Commands::Scan(scan_args)) => assert_eq!(scan_args.limit, 2),
            other => panic!("expected Scan, got {other:?}"),
        }
    }
}
