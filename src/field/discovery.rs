// Copyright 2026 OT Screener contributors
// SPDX-License-Identifier: Apache-2.0

//! Automatic field catalog discovery via scanner `metainfo` endpoints with disk caching.
//!
//! When an HTTP endpoint is configured and no explicit `fields_path` (`OT_SCREENER_FIELDS`)
//! is set, the engine can query `POST {endpoint}/{market}/metainfo` with body `{}`,
//! cache the response under `<cache_dir>/fields-<market>.json`, and merge the discovered
//! fields into the active in-memory `FieldCatalog`.

use crate::config::ScreenerConfig;
use crate::core::truncate_http_body;
use crate::error::{OtScreenerError, Result};
use crate::field::{Asset, FieldDef, merge_discovered_fields};
use crate::util::{build_request_headers, is_status_code_ok};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{OnceLock, RwLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// One field entry returned by a scanner `metainfo` endpoint.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[allow(clippy::derive_partial_eq_without_eq)] // serde_json::Value is not Eq
pub struct MetainfoField {
    /// Technical wire field name (e.g. `close`, `RSI`, `24h_close_change|5`).
    pub n: String,
    /// Optional wire type (e.g. `number`, `text`, `percent`, `price`).
    #[serde(default)]
    pub t: Option<String>,
    /// Optional allowed values or range metadata.
    #[serde(default)]
    pub r: Option<Value>,
}

/// Wire response returned by `POST {endpoint}/{market}/metainfo`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MetainfoResponse {
    /// Optional default financial currency reported by the endpoint.
    #[serde(default)]
    pub financial_currency: Option<String>,
    /// Discovered field entries.
    #[serde(default)]
    pub fields: Vec<MetainfoField>,
}

/// On-disk cache envelope stored at `<cache_dir>/fields-<market>.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct CachedMetainfo {
    fetched_at_unix: u64,
    market: String,
    fields: Vec<MetainfoField>,
}

/// Source that satisfied a discovery call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiscoverySource {
    /// Loaded from a fresh on-disk cache file.
    Cache,
    /// Fetched live from the configured metainfo endpoint.
    Network,
    /// Skipped (explicit `fields_path` set, no HTTP endpoint, or already discovered in-process).
    Skipped,
}

/// Outcome of a field discovery request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoveryReport {
    /// Asset bucket whose catalog was updated.
    pub asset: Asset,
    /// Market segment queried (e.g. `global`, `crypto`, `america`).
    pub market: String,
    /// Number of raw fields returned by metainfo or cache.
    pub total_fields: usize,
    /// Number of newly added fields merged into the active catalog.
    pub added_fields: usize,
    /// Where the fields came from.
    pub source: DiscoverySource,
    /// Cache file path used, if any.
    pub cache_path: Option<PathBuf>,
}

static DISCOVERED_MARKETS: OnceLock<RwLock<HashSet<(String, String)>>> = OnceLock::new();

fn discovered_slot() -> &'static RwLock<HashSet<(String, String)>> {
    DISCOVERED_MARKETS.get_or_init(|| RwLock::new(HashSet::new()))
}

/// Clears the in-process memo of already-discovered markets (useful in tests).
pub fn clear_discovered_markets() {
    if let Ok(mut guard) = discovered_slot().write() {
        guard.clear();
    }
}

fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn sanitize_market_filename(market: &str) -> String {
    market
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

/// Maps a scanner metainfo wire type `t` to a catalog `FieldDef::format` tag.
#[must_use]
pub fn map_metainfo_type(raw_type: Option<&str>) -> Option<String> {
    let t = raw_type?.trim();
    if t.is_empty() {
        return None;
    }
    let mapped = match t {
        "number" | "num_slice" => "number_group",
        "price" | "fundamental_price" => "currency",
        "percent" => "percent",
        "bool" => "bool",
        "text" | "set" | "map" | "interface" => "text",
        "time" | "time-yyyymmdd" => "date",
        other => other,
    };
    Some(mapped.to_string())
}

/// Derives an uppercase constant-style key from a raw wire field name.
#[must_use]
pub fn derive_const_name(raw_name: &str) -> String {
    let mut out = String::with_capacity(raw_name.len());
    let mut prev_underscore = false;
    for ch in raw_name.trim().chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_uppercase());
            prev_underscore = false;
        } else if !prev_underscore && !out.is_empty() {
            out.push('_');
            prev_underscore = true;
        }
    }
    while out.ends_with('_') {
        out.pop();
    }
    out
}

fn is_upper_acronym(word: &str) -> bool {
    matches!(
        word.to_ascii_uppercase().as_str(),
        "RSI"
            | "EMA"
            | "SMA"
            | "WMA"
            | "VWMA"
            | "VWAP"
            | "MACD"
            | "ATR"
            | "ADX"
            | "CCI"
            | "MOM"
            | "ROC"
            | "BB"
            | "USD"
            | "EUR"
            | "GBP"
            | "JPY"
            | "BTC"
            | "ETH"
            | "PE"
            | "PB"
            | "PS"
            | "EPS"
            | "EBITDA"
            | "EBIT"
            | "ROE"
            | "ROA"
            | "ROI"
            | "ROIC"
            | "TVL"
            | "YTD"
            | "TTM"
            | "FY"
            | "FQ"
            | "CMC"
            | "ATH"
            | "ATL"
            | "API"
            | "ID"
            | "FX"
            | "NAV"
            | "AUM"
            | "ETF"
            | "IPO"
    )
}

/// Derives a human-friendly display label from a raw wire field name.
#[must_use]
pub fn derive_label(raw_name: &str) -> String {
    let trimmed = raw_name.trim();
    let (base, interval) = match trimmed.split_once('|') {
        Some((b, iv)) if !iv.is_empty() => (b, Some(iv)),
        _ => (trimmed, None),
    };

    let mut words = Vec::new();
    for part in base.split(['_', '.', '-']) {
        if part.is_empty() {
            continue;
        }
        if is_upper_acronym(part) {
            words.push(part.to_ascii_uppercase());
        } else {
            let mut chars = part.chars();
            if let Some(first) = chars.next() {
                let mut w = String::with_capacity(part.len());
                w.push(first.to_ascii_uppercase());
                for c in chars {
                    w.push(c);
                }
                words.push(w);
            }
        }
    }

    let label = if words.is_empty() {
        trimmed.to_string()
    } else {
        words.join(" ")
    };

    match interval {
        Some(iv) => format!("{label} ({iv})"),
        None => label,
    }
}

/// Converts a single `MetainfoField` into a `(const_name, FieldDef)` catalog entry.
#[must_use]
pub fn metainfo_to_field_def(field: &MetainfoField) -> (String, FieldDef) {
    let const_name = derive_const_name(&field.n);
    let label = derive_label(&field.n);
    let format = map_metainfo_type(field.t.as_deref());
    let has_interval = field.n.contains('|');
    let allowed_values = field.r.clone().filter(|v| !v.is_null());
    let def = FieldDef {
        label,
        field_name: field.n.clone(),
        format,
        interval: has_interval,
        historical: false,
        allowed_values,
    };
    (const_name, def)
}

fn read_fresh_cache(path: &Path, ttl_secs: u64) -> Option<CachedMetainfo> {
    let raw = std::fs::read_to_string(path).ok()?;
    let cached: CachedMetainfo = serde_json::from_str(&raw).ok()?;
    if ttl_secs == 0 {
        return None;
    }
    let age = now_unix_secs().saturating_sub(cached.fetched_at_unix);
    if age < ttl_secs { Some(cached) } else { None }
}

fn write_cache_atomic(path: &Path, market: &str, fields: &[MetainfoField]) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let envelope = CachedMetainfo {
        fetched_at_unix: now_unix_secs(),
        market: market.to_string(),
        fields: fields.to_vec(),
    };
    let bytes = serde_json::to_vec(&envelope)?;
    let tmp_name = format!(
        "{}.tmp.{}",
        path.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("fields.json"),
        std::process::id()
    );
    let tmp_path = path.with_file_name(tmp_name);
    std::fs::write(&tmp_path, bytes)?;
    std::fs::rename(&tmp_path, path)?;
    Ok(())
}

async fn fetch_metainfo_http(config: &ScreenerConfig, market: &str) -> Result<Vec<MetainfoField>> {
    let url = config.resolve_metainfo_url(market)?;
    let timeout = Duration::from_secs(config.timeout_secs.max(1));
    let client = reqwest::Client::builder()
        .timeout(timeout)
        .build()
        .map_err(|e| OtScreenerError::Config(format!("failed to build HTTP client: {e}")))?;

    let headers = build_request_headers(&config.headers)?;
    let resp = client
        .post(&url)
        .headers(headers)
        .json(&serde_json::json!({}))
        .send()
        .await?;
    let status = resp.status().as_u16();
    let body = resp.text().await?;
    if !is_status_code_ok(status) {
        return Err(OtScreenerError::HttpStatus {
            status,
            body: truncate_http_body(body),
        });
    }
    let parsed: MetainfoResponse = serde_json::from_str(&body)?;
    Ok(parsed.fields)
}

/// Discovers fields for `asset` (and optional `market_override`), using cache or HTTP metainfo,
/// and merges them into the active runtime `FieldCatalog`.
///
/// When `config.fields_path` is set (explicit `OT_SCREENER_FIELDS`), automatic discovery is
/// skipped so the explicit catalog always wins.
///
/// # Errors
///
/// Propagates configuration, HTTP, JSON, or I/O errors when `force_refresh` is requested
/// or when fetching from the endpoint fails.
pub async fn discover_fields_for_market(
    config: &ScreenerConfig,
    asset: Asset,
    market_override: Option<&str>,
    force_refresh: bool,
) -> Result<DiscoveryReport> {
    let market = market_override
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| asset.default_market())
        .to_string();

    if config.fields_path.is_some() || config.endpoint.is_none() {
        return Ok(DiscoveryReport {
            asset,
            market,
            total_fields: 0,
            added_fields: 0,
            source: DiscoverySource::Skipped,
            cache_path: None,
        });
    }

    let cache_path = config
        .resolved_cache_dir()
        .map(|dir| dir.join(format!("fields-{}.json", sanitize_market_filename(&market))));

    if !force_refresh
        && let Some(path) = cache_path.as_deref()
        && let Some(cached) = read_fresh_cache(path, config.cache_ttl_secs)
    {
        let entries: Vec<(String, FieldDef)> =
            cached.fields.iter().map(metainfo_to_field_def).collect();
        let total_fields = entries.len();
        let added_fields = merge_discovered_fields(asset, entries);
        if let Ok(mut guard) = discovered_slot().write() {
            guard.insert((asset.as_str().to_string(), market.clone()));
        }
        return Ok(DiscoveryReport {
            asset,
            market,
            total_fields,
            added_fields,
            source: DiscoverySource::Cache,
            cache_path,
        });
    }

    let fields = fetch_metainfo_http(config, &market).await?;
    if let Some(path) = cache_path.as_deref()
        && let Err(err) = write_cache_atomic(path, &market, &fields)
    {
        tracing::warn!(path = %path.display(), error = %err, "failed to write metainfo cache");
    }

    let entries: Vec<(String, FieldDef)> = fields.iter().map(metainfo_to_field_def).collect();
    let total_fields = entries.len();
    let added_fields = merge_discovered_fields(asset, entries);
    if let Ok(mut guard) = discovered_slot().write() {
        guard.insert((asset.as_str().to_string(), market.clone()));
    }

    Ok(DiscoveryReport {
        asset,
        market,
        total_fields,
        added_fields,
        source: DiscoverySource::Network,
        cache_path,
    })
}

/// Ensures fields for `asset` have been discovered at least once in this process.
///
/// Fast no-op when already discovered, when `fields_path` is set, or when no HTTP endpoint is
/// configured.
///
/// # Errors
///
/// Propagates HTTP/JSON errors from `discover_fields_for_market`.
pub async fn ensure_catalog_discovered(
    config: &ScreenerConfig,
    asset: Asset,
    market_override: Option<&str>,
) -> Result<DiscoveryReport> {
    let market = market_override
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| asset.default_market())
        .to_string();

    if config.fields_path.is_some() || config.endpoint.is_none() {
        return Ok(DiscoveryReport {
            asset,
            market,
            total_fields: 0,
            added_fields: 0,
            source: DiscoverySource::Skipped,
            cache_path: None,
        });
    }

    if let Ok(guard) = discovered_slot().read()
        && guard.contains(&(asset.as_str().to_string(), market.clone()))
    {
        return Ok(DiscoveryReport {
            asset,
            market,
            total_fields: 0,
            added_fields: 0,
            source: DiscoverySource::Skipped,
            cache_path: None,
        });
    }

    discover_fields_for_market(config, asset, Some(&market), false).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn derives_const_names_and_labels() {
        assert_eq!(
            derive_const_name("24h_close_change|5"),
            "24H_CLOSE_CHANGE_5"
        );
        assert_eq!(derive_const_name("Recommend.All"), "RECOMMEND_ALL");
        assert_eq!(derive_label("market_cap_basic"), "Market Cap Basic");
        assert_eq!(derive_label("RSI"), "RSI");
        assert_eq!(derive_label("24h_close_change|5"), "24h Close Change (5)");
        assert_eq!(derive_label("Recommend.All"), "Recommend All");
    }

    #[test]
    fn maps_metainfo_types() {
        assert_eq!(
            map_metainfo_type(Some("number")).as_deref(),
            Some("number_group")
        );
        assert_eq!(
            map_metainfo_type(Some("fundamental_price")).as_deref(),
            Some("currency")
        );
        assert_eq!(
            map_metainfo_type(Some("percent")).as_deref(),
            Some("percent")
        );
        assert_eq!(map_metainfo_type(Some("text")).as_deref(), Some("text"));
        assert_eq!(
            map_metainfo_type(Some("time-yyyymmdd")).as_deref(),
            Some("date")
        );
        assert_eq!(map_metainfo_type(None), None);
    }

    #[test]
    fn converts_metainfo_field_preserving_allowed_values() {
        let mf = MetainfoField {
            n: "centralization".into(),
            t: Some("text".into()),
            r: Some(serde_json::json!(["cex", "dex"])),
        };
        let (key, def) = metainfo_to_field_def(&mf);
        assert_eq!(key, "CENTRALIZATION");
        assert_eq!(def.label, "Centralization");
        assert_eq!(def.format.as_deref(), Some("text"));
        assert_eq!(def.allowed_values, Some(serde_json::json!(["cex", "dex"])));
    }
}
