// Copyright 2026 OT Screener contributors
// SPDX-License-Identifier: Apache-2.0

//! Shared CSV token parsing and wire-value resolution (CLI + MCP).
//!
//! Tokens are looked up in the active runtime catalog first; if no catalog entry
//! matches, the trimmed string is passed through as-is so callers can filter by any
//! market, sector, country, industry, exchange, or index string without hardcoded enums.

use crate::error::Result;
use crate::field::{
    all_index_symbols, all_markets, index_symbol_value, market, resolve_country, resolve_exchange,
    resolve_industry, resolve_sector,
};

/// Splits an optional comma-separated string into trimmed non-empty tokens.
#[must_use]
pub fn parse_csv_tokens(raw: Option<&str>) -> Vec<String> {
    raw.map(|s| {
        s.split(',')
            .map(str::trim)
            .filter(|p| !p.is_empty())
            .map(str::to_string)
            .collect()
    })
    .unwrap_or_default()
}

/// Resolves index CSV tokens (catalog const name, wire value, or arbitrary string).
///
/// # Errors
///
/// Currently infallible for non-empty tokens; returns Result for API consistency.
pub fn resolve_index_wires(indices: Option<&str>) -> Result<Vec<String>> {
    let all = all_index_symbols();
    Ok(parse_csv_tokens(indices)
        .into_iter()
        .map(|token| {
            let stripped = token.strip_prefix("SYML:").unwrap_or(&token);
            let upper = stripped.to_ascii_uppercase().replace(' ', "_");
            if let Some(wire) = index_symbol_value(&upper) {
                return wire;
            }
            if let Some(found) = all
                .iter()
                .find(|idx| idx.value.eq_ignore_ascii_case(stripped))
            {
                return found.value.clone();
            }
            stripped.to_string()
        })
        .collect())
}

/// Resolves market CSV tokens (catalog const name, wire value, or arbitrary string).
///
/// # Errors
///
/// Currently infallible for non-empty tokens; returns Result for API consistency.
pub fn resolve_market_wires(markets: Option<&str>) -> Result<Vec<String>> {
    let all = all_markets();
    Ok(parse_csv_tokens(markets)
        .into_iter()
        .map(|token| {
            let upper = token.to_ascii_uppercase().replace(' ', "_");
            if let Some(m) = market(&upper) {
                return m.value;
            }
            if let Some(found) = all.iter().find(|m| m.value.eq_ignore_ascii_case(&token)) {
                return found.value.clone();
            }
            token
        })
        .collect())
}

/// Resolves sector CSV tokens (catalog const name or pass-through string).
///
/// # Errors
///
/// Currently infallible for non-empty tokens; returns Result for API consistency.
pub fn resolve_sector_wires(sectors: Option<&str>) -> Result<Vec<String>> {
    Ok(resolve_named_or_passthrough(sectors, resolve_sector))
}

/// Resolves country CSV tokens (catalog const name or pass-through string).
///
/// # Errors
///
/// Currently infallible for non-empty tokens; returns Result for API consistency.
pub fn resolve_country_wires(countries: Option<&str>) -> Result<Vec<String>> {
    Ok(resolve_named_or_passthrough(countries, resolve_country))
}

/// Resolves industry CSV tokens (catalog const name or pass-through string).
///
/// # Errors
///
/// Currently infallible for non-empty tokens; returns Result for API consistency.
pub fn resolve_industry_wires(industries: Option<&str>) -> Result<Vec<String>> {
    Ok(resolve_named_or_passthrough(industries, resolve_industry))
}

/// Resolves exchange CSV tokens (catalog const name or pass-through string).
///
/// # Errors
///
/// Currently infallible for non-empty tokens; returns Result for API consistency.
pub fn resolve_exchange_wires(exchanges: Option<&str>) -> Result<Vec<String>> {
    Ok(resolve_named_or_passthrough(exchanges, resolve_exchange))
}

/// Applies resolved index symbolsets and market filters to a stock screener.
///
/// # Errors
///
/// Propagates errors from index/market resolution.
pub fn apply_stock_index_markets(
    screener: &mut crate::core::Screener,
    indices: Option<&str>,
    markets: Option<&str>,
) -> Result<()> {
    let wires = resolve_index_wires(indices)?;
    if !wires.is_empty() {
        screener.set_index(wires);
    }
    let market_wires = resolve_market_wires(markets)?;
    if !market_wires.is_empty() {
        screener.set_markets(market_wires);
    }
    Ok(())
}

fn resolve_named_or_passthrough(
    raw: Option<&str>,
    resolve: fn(&str) -> Option<String>,
) -> Vec<String> {
    parse_csv_tokens(raw)
        .into_iter()
        .map(|token| resolve(&token).unwrap_or(token))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn market_and_index_wires_accept_catalog_and_raw_strings() {
        assert_eq!(
            resolve_market_wires(Some("AMERICA")).unwrap(),
            vec!["america".to_string()]
        );
        assert_eq!(
            resolve_market_wires(Some("custom-market")).unwrap(),
            vec!["custom-market".to_string()]
        );
        assert_eq!(
            resolve_index_wires(Some("SYML:SAMPLE;LARGE")).unwrap(),
            vec!["SAMPLE;LARGE".to_string()]
        );
    }

    #[test]
    fn named_wires_accept_arbitrary_strings() {
        assert_eq!(
            resolve_sector_wires(Some("Technology")).unwrap(),
            vec!["Technology".to_string()]
        );
        assert_eq!(
            resolve_exchange_wires(Some("EXA, EXB")).unwrap(),
            vec!["EXA".to_string(), "EXB".to_string()]
        );
    }

    #[test]
    fn parse_csv_and_apply_stock_wires() {
        assert_eq!(
            parse_csv_tokens(Some(" AMERICA , EUROPE ")),
            vec!["AMERICA".to_string(), "EUROPE".to_string()]
        );
        let mut s = crate::core::Screener::new("global");
        s.select([crate::field::FieldDef::new("Name", "name")]);
        apply_stock_index_markets(&mut s, Some("SAMPLE;LARGE"), Some("AMERICA")).unwrap();
        let payload = s.build_payload().unwrap();
        assert_eq!(
            payload["symbols"]["symbolset"],
            serde_json::json!(["SYML:SAMPLE;LARGE"])
        );
        assert_eq!(payload["markets"], serde_json::json!(["america"]));
    }
}
