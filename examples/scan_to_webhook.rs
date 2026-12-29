// Copyright 2026 OT Screener contributors
// SPDX-License-Identifier: Apache-2.0

//! Scan several crypto pairs once and notify the configured webhook.
//! Dry run unless --send or SEND=1. See examples/README.md.

use std::collections::BTreeSet;
use std::env;

use ot_screener::ScreenerConfig;
use ot_screener::core::crypto::CryptoScreener;
use ot_screener::field::get_preset;
use ot_screener::filter::FilterOperator;
use ot_screener::webhook::{Delivery, Webhook};
use serde_json::{Value, json};

fn var(key: &str, default: &str) -> String {
    env::var(key).unwrap_or_else(|_| default.to_string())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.iter().any(|arg| arg != "--send") {
        return Err("usage: scan_to_webhook [--send] (see examples/README.md)".into());
    }
    // Load before starting runtime threads or reading example settings.
    ot_screener::config::load_dotenv()?;
    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?
        .block_on(async_main(&args))
}

async fn async_main(args: &[String]) -> Result<(), Box<dyn std::error::Error>> {
    let send = !args.is_empty() || env::var("SEND").is_ok_and(|v| v == "1");
    let exchange = var("EXCHANGE", "BINANCE").trim().to_ascii_uppercase();
    let min_change: f64 = var("MIN_CHANGE", "3.0").parse()?;
    let symbols: BTreeSet<String> = var("SYMBOLS", "BTCUSDT,ETHUSDT,SOLUSDT")
        .split(',')
        .map(|s| s.trim().to_ascii_uppercase())
        .filter(|s| !s.is_empty())
        .collect();
    if symbols.is_empty() || exchange.is_empty() || !min_change.is_finite() {
        return Err("SYMBOLS and EXCHANGE must not be empty; MIN_CHANGE must be finite".into());
    }

    let webhook = Webhook::new(ScreenerConfig::load()?.webhook)?;
    let mut crypto = CryptoScreener::new();
    let screener = crypto.inner_mut();
    screener
        .select(get_preset("crypto_price")?)
        .add_filter("exchange", FilterOperator::Equal, [json!(exchange)])?
        .add_filter(
            "name",
            FilterOperator::InRange,
            symbols.iter().map(|s| json!(s)),
        )?
        .add_filter("change", FilterOperator::Above, [json!(min_change)])?
        .set_range(0, u32::try_from(symbols.len())?);
    let mut rows = screener.get().await?;
    // Never act on a row outside the requested conditions.
    rows.retain(|row| {
        let name = row.data.get("Name").and_then(Value::as_str).unwrap_or("");
        let change = row.data.get("Change %").and_then(Value::as_f64);
        symbols.contains(name) && change.is_some_and(|c| c > min_change)
    });
    println!("{} match(es) on {exchange}", rows.len());
    let delivery = if send {
        Delivery::Send
    } else {
        Delivery::Preview
    };
    webhook
        .notify(&rows, delivery, |event| println!("{event}"))
        .await?;
    Ok(())
}
