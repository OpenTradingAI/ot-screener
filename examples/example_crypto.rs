// Copyright 2026 OT Screener contributors
// SPDX-License-Identifier: Apache-2.0

//! Example crypto scan using a pluggable [`ot_screener::DataSource`].
//!
//! Uses `tests/fixtures/sample_crypto.json` via [`ot_screener::FileSource`] by default,
//! or queries your configured `OT_SCREENER_ENDPOINT` when set in the environment.
//!
//! Run: `cargo run --example example_crypto`

use std::sync::Arc;

use ot_screener::Result;
use ot_screener::config::ScreenerConfig;
use ot_screener::core::crypto::CryptoScreener;
use ot_screener::field::{crypto_price, crypto_rsi_14, get_preset};
use ot_screener::filter::{FieldCondition, FilterOperator};
use ot_screener::source::{DataSource, FileSource, HttpSource};
use ot_screener::util::format_value;

fn print_row(index: usize, row: &ot_screener::ScreenerRow, labels: &[&str]) {
    println!("  {index}: {}", row.symbol);
    for label in labels {
        if let Some(value) = row.data.get(*label) {
            println!("      {label}: {}", format_value(value));
        }
    }
}

fn choose_source() -> Result<Arc<dyn DataSource>> {
    let cfg = ScreenerConfig::load()?;
    if cfg.endpoint.is_some() {
        Ok(Arc::new(HttpSource::from_config(&cfg)?))
    } else {
        Ok(Arc::new(FileSource::from_file(
            "tests/fixtures/sample_crypto.json",
        )?))
    }
}

#[tokio::main]
async fn main() -> Result<()> {
    let source = choose_source()?;
    println!("ot-screener: Crypto presets & CryptoScreener");
    println!("================================================\n");

    println!("1. crypto_price preset (name, price, change %), range=0..2\n");
    {
        let mut screener = CryptoScreener::new();
        screener.inner_mut().set_source(Arc::clone(&source));
        let mut fields = get_preset("crypto_price")?;
        if !fields.iter().any(|f| f.label == "Price") {
            fields.push(crypto_price());
        }
        screener.select(fields).set_range(0, 2);
        let rows = screener.get().await?;
        for (index, row) in rows.iter().enumerate() {
            print_row(index + 1, row, &["Name", "Price", "Change %"]);
        }
        println!();
    }

    println!("2. Filter by RSI (14) > 50, range=0..5\n");
    {
        let mut screener = CryptoScreener::new();
        screener.inner_mut().set_source(Arc::clone(&source));
        let rsi = crypto_rsi_14();
        let mut fields = get_preset("crypto_price")?;
        fields.push(rsi.clone());
        screener
            .select(fields)
            .where_condition(FieldCondition::new(
                rsi.field_name,
                FilterOperator::Above,
                serde_json::json!(50),
            ))?
            .set_range(0, 5);
        let rows = screener.get().await?;
        for (index, row) in rows.iter().enumerate() {
            print_row(index + 1, row, &["Name", "Price", "RSI (14)"]);
        }
    }

    Ok(())
}
