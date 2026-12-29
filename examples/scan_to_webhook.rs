// Copyright 2026 OT Screener contributors
// SPDX-License-Identifier: Apache-2.0

//! One crypto scan for several pairs, then a deduplicated webhook per match.
//! Dry run unless `--send` or `SEND=1`. See `examples/README.md`.

use std::collections::{BTreeMap, BTreeSet};
use std::io::ErrorKind;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use std::{env, fs};

use ot_screener::core::crypto::CryptoScreener;
use ot_screener::field::get_preset;
use ot_screener::filter::FilterOperator;
use ot_screener::format_value;
use serde_json::{Value, json};

fn var(key: &str, default: &str) -> String {
    env::var(key).unwrap_or_else(|_| default.to_string())
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.iter().any(|arg| arg != "--send") {
        return Err("usage: scan_to_webhook [--send] (see examples/README.md)".into());
    }
    let send = !args.is_empty() || env::var("SEND").is_ok_and(|v| v == "1");
    let url = var("WEBHOOK_URL", "https://api.nyria.io/v1/alerts");
    let token = var("WEBHOOK_TOKEN", "");
    let exchange = var("EXCHANGE", "BINANCE").trim().to_ascii_uppercase();
    let min_change: f64 = var("MIN_CHANGE", "3.0").parse()?;
    let template = var("MESSAGE", "BUY {symbol}");
    let state_path = var("STATE_FILE", "./scan-to-webhook-state.json");
    let symbols: BTreeSet<String> = var("SYMBOLS", "BTCUSDT,ETHUSDT,SOLUSDT")
        .split(',')
        .map(|s| s.trim().to_ascii_uppercase())
        .filter(|s| !s.is_empty())
        .collect();
    if symbols.is_empty() || exchange.is_empty() || !min_change.is_finite() {
        return Err("SYMBOLS and EXCHANGE must not be empty; MIN_CHANGE must be finite".into());
    }

    // A corrupt state file stops the program to avoid duplicate trades.
    // Values are days since the Unix epoch (UTC calendar days).
    let mut history: BTreeMap<String, u64> = match fs::read_to_string(&state_path) {
        Ok(text) => serde_json::from_str(&text)?,
        Err(e) if e.kind() == ErrorKind::NotFound => BTreeMap::new(),
        Err(e) => return Err(e.into()),
    };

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
    let rows = screener.get().await?;
    let mode = ["dry run (--send sends)", "send"][usize::from(send)];
    println!(
        "{} match(es) on {exchange} with change > {min_change}% ({mode})",
        rows.len()
    );

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(15))
        .redirect(reqwest::redirect::Policy::none())
        .build()?;
    for row in rows {
        let name = row.data.get("Name").and_then(Value::as_str).unwrap_or("");
        let change = row.data.get("Change %").and_then(Value::as_f64);
        if !symbols.contains(name) || !change.is_some_and(|c| c > min_change) {
            continue; // Never act on a row outside the requested conditions.
        }
        let today = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs() / 86_400;
        let key = format!("{exchange}:{name}");
        if history.get(&key) == Some(&today) {
            println!("{key}: skipped, already sent today (UTC)");
            continue;
        }
        let body = json!({ "message": template.replace("{symbol}", name) });
        let value = |k: &str| row.data.get(k).map_or_default(format_value);
        println!(
            "{key}: price {}, change {} -> {body}",
            value("Price"),
            value("Change %")
        );
        if !send {
            continue;
        }
        let mut request = client.post(&url).json(&body);
        if !token.is_empty() {
            request = request.bearer_auth(&token);
        }
        // No automatic retry: a timeout may happen after the receiver created an order.
        let response = request.send().await.map_err(reqwest::Error::without_url)?;
        let status = response.status();
        if status.is_success() {
            history.retain(|_, day| *day == today);
            history.insert(key.clone(), today);
            let tmp = format!("{state_path}.tmp");
            fs::write(&tmp, serde_json::to_vec_pretty(&history)?)?;
            fs::rename(&tmp, &state_path)?;
        }
        println!("{key}: HTTP {status}\n{}", response.text().await?);
        if !status.is_success() {
            return Err(format!("{key}: webhook failed (HTTP {status}); not recorded").into());
        }
    }
    Ok(())
}
