// Copyright 2026 OT Screener contributors
// SPDX-License-Identifier: Apache-2.0

//! Offline-friendly helpers shared by MCP tools (no rmcp dependency).

pub use super::format::{
    format_discover_fields, format_field_types, format_get_preset, format_list_countries,
    format_list_exchanges, format_list_filter_operators, format_list_index_symbols,
    format_list_industries, format_list_markets, format_list_presets, format_list_ratings,
    format_list_sectors, format_rows_markdown,
};
pub use super::query::{
    BuildPayloadOpts, CustomQueryOpts, PayloadPreviewOpts, SearchStocksOpts, build_payload,
    custom_query, custom_query_payload_preview, get_top_movers, search_by_index, search_crypto,
    search_forex, search_stocks,
};
pub use super::resolve::{
    parse_asset, parse_f64_range, resolve_index_wires, resolve_market_wires, resolve_sector_wires,
};

/// Normalizes MCP `filters` tool arguments accepting a JSON array, a single filter object,
/// a JSON string, or a double-encoded JSON string into a canonical JSON array string.
///
/// # Errors
///
/// Returns an error message when the JSON cannot be parsed or is an unsupported type.
pub fn normalize_filters_value(
    raw: Option<&serde_json::Value>,
) -> std::result::Result<Option<String>, String> {
    let Some(val) = raw else {
        return Ok(None);
    };
    if val.is_null() {
        return Ok(None);
    }

    let mut parsed: serde_json::Value = match val {
        serde_json::Value::String(s) => {
            let trimmed = s.trim();
            if trimmed.is_empty() {
                return Ok(None);
            }
            serde_json::from_str(trimmed).map_err(|e| format!("Error parsing filters JSON: {e}"))?
        }
        other => other.clone(),
    };

    // Unwrap a double-encoded JSON string (e.g. ""[{"field":...}]"").
    if let serde_json::Value::String(inner) = parsed {
        let trimmed = inner.trim();
        if trimmed.is_empty() {
            return Ok(None);
        }
        parsed = serde_json::from_str(trimmed)
            .map_err(|e| format!("Error parsing double-encoded filters JSON: {e}"))?;
    }

    let normalized = match parsed {
        serde_json::Value::Null => return Ok(None),
        serde_json::Value::Array(arr) => serde_json::Value::Array(arr),
        serde_json::Value::Object(obj) => {
            serde_json::Value::Array(vec![serde_json::Value::Object(obj)])
        }
        other => {
            return Err(format!(
                "filters must be a JSON array, object, or JSON string; got {other}"
            ));
        }
    };

    serde_json::to_string(&normalized)
        .map(Some)
        .map_err(|e| format!("Error serializing filters JSON: {e}"))
}

/// Fetches news headlines formatted as Markdown for MCP clients.
///
/// # Errors
///
/// Propagates configuration, HTTP, or JSON errors.
pub async fn get_news_markdown(
    symbol: Option<&str>,
    lang: &str,
    limit: usize,
) -> crate::Result<String> {
    let cfg = crate::config::effective_config()?;
    let client = crate::news::NewsClient::from_config(&cfg)?;
    let items = client.get_news(symbol, lang).await?;
    if items.is_empty() {
        return Ok("No news items found.".to_string());
    }
    let cap = limit.clamp(1, 50);
    let mut out = String::new();
    for item in items.into_iter().take(cap) {
        let provider = item.provider.as_deref().unwrap_or("-");
        let path = item.story_path.as_deref().unwrap_or("");
        use std::fmt::Write as _;
        let _ = writeln!(
            out,
            "- **{}** ({}, {})
  path: `{}`",
            item.title, provider, item.published_iso, path
        );
    }
    Ok(out)
}

/// Fetches plain-text article body for a news `story_path`.
///
/// # Errors
///
/// Propagates configuration or HTTP errors.
pub async fn get_article_text(story_path: &str) -> crate::Result<String> {
    let cfg = crate::config::effective_config()?;
    let client = crate::news::NewsClient::from_config(&cfg)?;
    client.get_article(story_path).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::field::Asset;
    use crate::filter::FilterOperator;

    #[test]
    fn parse_ops_and_asset() {
        assert_eq!(
            FilterOperator::from_wire(">="),
            Some(FilterOperator::AboveOrEqual)
        );
        assert_eq!(
            FilterOperator::from_wire("in_range"),
            Some(FilterOperator::InRange)
        );
        assert_eq!(parse_asset("crypto").unwrap(), Asset::Crypto);
        assert!(parse_asset("nope").is_err());
    }

    #[test]
    fn discover_and_presets_offline() {
        let text = format_discover_fields(Asset::Crypto, "rsi", 5);
        assert!(text.contains("RSI") || text.contains("fields matching"));
        assert!(format_list_presets().contains("crypto_price"));
        assert!(format_get_preset("crypto_price").unwrap().contains("Name"));
        assert!(format_field_types(Asset::Stock).contains("**price**"));
        assert!(format_list_sectors().contains("Available sectors"));
        assert!(format_list_countries().contains("Available countries"));
        assert!(format_list_industries().contains("Available industries"));
        assert!(format_list_exchanges().contains("Available exchanges"));
        assert!(format_list_ratings().contains("STRONG_BUY"));
        assert!(format_list_filter_operators().contains("in_range"));
        assert!(format_list_filter_operators().contains("PRICE"));
        assert!(
            format_list_markets().contains("AMERICA") || format_list_markets().contains("america")
        );
        assert!(format_list_index_symbols().contains("Available index"));
    }

    #[test]
    fn custom_payload_preview_merges_filters() {
        let payload = custom_query_payload_preview(&PayloadPreviewOpts {
            asset_type: "stock",
            fields: Some("NAME,PRICE"),
            filters: Some(
                r#"[{"field":"PRICE","op":">","value":50},{"field":"RSI","op":"in_range","value":[30,70]}]"#,
            ),
            sort_by: Some("PRICE"),
            ascending: false,
            limit: 10,
            indices: None,
            markets: None,
        })
        .unwrap();
        assert!(payload["columns"].as_array().unwrap().len() >= 2);
        assert_eq!(payload["range"], serde_json::json!([0, 10]));
        let filters = payload["filter"].as_array().unwrap();
        assert!(
            filters
                .iter()
                .any(|f| f["left"] == "close" || f["operation"] == "greater")
        );
    }

    #[test]
    fn build_payload_with_index_and_markets() {
        let text = build_payload(&BuildPayloadOpts {
            asset_type: "stock",
            fields: Some("NAME,PRICE"),
            filters: None,
            sort_by: Some("MARKET_CAPITALIZATION"),
            indices: Some("SAMPLE;LARGE,SAMPLE;TECH"),
            markets: Some("AMERICA"),
        })
        .unwrap();
        assert!(text.contains("SYML:SAMPLE;LARGE"));
        assert!(text.contains("SYML:SAMPLE;TECH"));
        assert!(text.contains("america"));
        assert_eq!(
            resolve_index_wires(Some("SAMPLE;LARGE")).unwrap(),
            vec!["SAMPLE;LARGE"]
        );
        assert_eq!(
            resolve_index_wires(Some("SYML:SAMPLE;LARGE")).unwrap(),
            vec!["SAMPLE;LARGE"]
        );
        assert_eq!(
            resolve_market_wires(Some("america")).unwrap(),
            vec!["america"]
        );
    }

    #[test]
    fn payload_preview_indices_emit_syml_symbolset() {
        let payload = custom_query_payload_preview(&PayloadPreviewOpts {
            asset_type: "stock",
            fields: Some("NAME,PRICE"),
            filters: None,
            sort_by: None,
            ascending: false,
            limit: 5,
            indices: Some("SAMPLE;LARGE"),
            markets: Some("AMERICA"),
        })
        .unwrap();
        assert_eq!(
            payload["symbols"]["symbolset"],
            serde_json::json!(["SYML:SAMPLE;LARGE"])
        );
        assert_eq!(payload["markets"], serde_json::json!(["america"]));
    }

    #[test]
    fn format_rows_markdown_empty() {
        assert!(format_rows_markdown(&[], 5).contains("No results"));
    }
}
