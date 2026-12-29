// Copyright 2026 OT Screener contributors
// SPDX-License-Identifier: Apache-2.0

//! Demo for util / presets / `HttpSource` URL resolution / display helpers.
//!
//! ```bash
//! cargo run --example manual_test
//! ```
//!
//! Runs completely offline.

use ot_screener::ScreenerRow;
use ot_screener::field::{Asset, get_preset, list_presets, search_fields};
use ot_screener::source::HttpSource;
use ot_screener::util::{format_recommendation, format_row, millify, request_headers};
use reqwest::header::HeaderName;

fn main() {
    println!("ot-screener manual_test\n");

    println!("1) util & HttpSource");
    let src = HttpSource::new("https://scanner.example.com").expect("valid endpoint");
    println!("   resolve_url(global) = {}", src.resolve_url("global"));
    println!("   millify(1_500_000) = {}", millify(1_500_000.0));
    let headers = request_headers();
    println!(
        "   request_headers keys: {:?}",
        headers.keys().map(HeaderName::as_str).collect::<Vec<_>>()
    );

    println!("\n2) presets / fields");
    let presets = list_presets();
    println!(
        "   list_presets ({}): {:?}",
        presets.len(),
        &presets[..presets.len().min(8)]
    );
    let stock_overview = get_preset("stock_overview").expect("stock_overview");
    println!(
        "   stock_overview fields: {:?}",
        stock_overview
            .iter()
            .map(|f| f.label.as_str())
            .collect::<Vec<_>>()
    );
    let hits = search_fields(Asset::Crypto, "volume");
    println!("   search_fields(crypto, volume) → {} hits", hits.len());

    println!("\n3) display");
    let mut data = serde_json::Map::new();
    data.insert("Name".into(), serde_json::json!("BTCUSD"));
    data.insert("Volume".into(), serde_json::json!(2_500_000.0));
    data.insert("Reco".into(), serde_json::json!(null));
    let row = ScreenerRow {
        symbol: "EXA:BTCUSD".into(),
        data,
    };
    println!(
        "   format_row: {}",
        format_row(&row, Some(&["Name", "Volume", "Reco"]))
    );
    println!(
        "   format_recommendation(1): {}",
        format_recommendation(1.0)
    );
    println!(
        "   format_recommendation(-1): {}",
        format_recommendation(-1.0)
    );

    println!("\nDone. Run `cargo test` to execute the full offline test suite.");
}
