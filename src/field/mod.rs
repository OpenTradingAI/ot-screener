// Copyright 2026 OT Screener contributors
// SPDX-License-Identifier: Apache-2.0

//! Runtime-loaded field catalog, presets, and generic field metadata.
//!
//! By default OT Screener uses a small built-in neutral catalog (common fields such
//! as name, description, close, change, volume, market_cap_basic, RSI, and
//! Recommend.All). Users can supply a custom JSON catalog at runtime via
//! OT_SCREENER_FIELDS, fields_path in ot-screener.toml, --fields <PATH>, or
//! [load_catalog_from_file].

use crate::error::{OtScreenerError, Result};
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, OnceLock, RwLock};

pub mod discovery;
pub use discovery::{
    DiscoveryReport, DiscoverySource, MetainfoField, MetainfoResponse, clear_discovered_markets,
    discover_fields_for_market, ensure_catalog_discovered,
};

/// Asset class key in the catalog (crypto, stock, forex, bond, futures, coin).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Asset {
    /// Cryptocurrency screener fields.
    Crypto,
    /// Global stock screener fields.
    Stock,
    /// Forex pair fields.
    Forex,
    /// Bond fields.
    Bond,
    /// Futures contract fields.
    Futures,
    /// Coin fields.
    Coin,
}

impl Asset {
    /// Wire/catalog segment for this asset class.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Crypto => "crypto",
            Self::Stock => "stock",
            Self::Forex => "forex",
            Self::Bond => "bond",
            Self::Futures => "futures",
            Self::Coin => "coin",
        }
    }

    /// Default scanner market/subtype segment for this asset class.
    #[must_use]
    pub const fn default_market(self) -> &'static str {
        match self {
            Self::Stock => "global",
            Self::Crypto => "crypto",
            Self::Forex => "forex",
            Self::Bond => "bond",
            Self::Futures => "futures",
            Self::Coin => "coin",
        }
    }

    /// Parses an asset segment from catalog or preset references.
    #[must_use]
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "crypto" => Some(Self::Crypto),
            "stock" => Some(Self::Stock),
            "forex" => Some(Self::Forex),
            "bond" => Some(Self::Bond),
            "futures" => Some(Self::Futures),
            "coin" => Some(Self::Coin),
            _ => None,
        }
    }
}

/// Market filter entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Market {
    /// Catalog constant name (e.g. "AMERICA").
    pub const_name: String,
    /// Wire value sent in scan payloads (e.g. "america").
    pub value: String,
}

impl Market {
    /// Convenience value for the "america" market.
    #[must_use]
    pub fn america() -> Self {
        market("AMERICA").unwrap_or_else(|| Self {
            const_name: "AMERICA".into(),
            value: "america".into(),
        })
    }

    /// Convenience value for all markets.
    #[must_use]
    pub fn all() -> Self {
        market("ALL").unwrap_or_else(|| Self {
            const_name: "ALL".into(),
            value: "all".into(),
        })
    }
}

/// Named catalog constant with a single wire/display string (sector, country, exchange, …).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NamedValue {
    /// Catalog constant name (e.g. "TECHNOLOGY").
    pub const_name: String,
    /// Wire / display value (e.g. "Technology").
    pub value: String,
}

/// Recommendation rating band for normalized scores in [-1.0, 1.0].
#[derive(Debug, Clone, Copy)]
pub struct RatingBand {
    /// Constant name (e.g. "STRONG_BUY").
    pub const_name: &'static str,
    /// Inclusive lower bound (f64::NAN for UNKNOWN).
    pub min: f64,
    /// Inclusive upper bound (f64::NAN for UNKNOWN).
    pub max: f64,
    /// Human label (e.g. "Strong Buy").
    pub label: &'static str,
}

impl RatingBand {
    /// Returns whether value falls in [min, max] (false when bounds are NaN).
    #[must_use]
    pub fn contains(self, value: f64) -> bool {
        if self.min.is_nan() || self.max.is_nan() || value.is_nan() {
            return false;
        }
        self.min <= value && value <= self.max
    }

    /// Returns [min, max] when both bounds are finite.
    #[must_use]
    pub const fn range(self) -> Option<[f64; 2]> {
        if self.min.is_nan() || self.max.is_nan() {
            None
        } else {
            Some([self.min, self.max])
        }
    }
}

const STANDARD_RATINGS: &[RatingBand] = &[
    RatingBand {
        const_name: "STRONG_BUY",
        min: 0.5,
        max: 1.0,
        label: "Strong Buy",
    },
    RatingBand {
        const_name: "BUY",
        min: 0.1,
        max: 0.5,
        label: "Buy",
    },
    RatingBand {
        const_name: "NEUTRAL",
        min: -0.1,
        max: 0.1,
        label: "Neutral",
    },
    RatingBand {
        const_name: "SELL",
        min: -0.5,
        max: -0.1,
        label: "Sell",
    },
    RatingBand {
        const_name: "STRONG_SELL",
        min: -1.0,
        max: -0.5,
        label: "Strong Sell",
    },
    RatingBand {
        const_name: "UNKNOWN",
        min: f64::NAN,
        max: f64::NAN,
        label: "Unknown",
    },
];

/// Stock type filter value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypeFilter {
    /// Catalog constant name (e.g. "STOCK").
    pub const_name: String,
    /// Wire value (e.g. "stock").
    pub value: String,
}

/// Stock subtype filter value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SymbolType {
    /// Catalog constant name (e.g. "COMMON_STOCK").
    pub const_name: String,
    /// Wire values merged into in_range filters.
    pub values: Vec<String>,
}

/// One index filter entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexSymbolDef {
    /// Catalog constant name.
    pub const_name: String,
    /// Catalog symbol wire value (payload uses [to_symbolset_wire]).
    pub value: String,
    /// Human label.
    pub label: String,
}

/// One requestable scanner column.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct FieldDef {
    /// Human-readable column title.
    pub label: String,
    /// Technical field name used in payloads and filters.
    pub field_name: String,
    /// Optional display/format hint.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub format: Option<String>,
    /// When true, the field supports time-interval variants.
    #[serde(default)]
    pub interval: bool,
    /// When true, historical lookback columns may be requested.
    #[serde(default)]
    pub historical: bool,
    /// Optional allowed values or range metadata reported by metainfo discovery.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub allowed_values: Option<serde_json::Value>,
}

impl FieldDef {
    /// Creates a field with default format, interval, and historical unset/false.
    pub fn new(label: impl Into<String>, field_name: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            field_name: field_name.into(),
            format: None,
            interval: false,
            historical: false,
            allowed_values: None,
        }
    }

    /// Creates a field with explicit metadata.
    pub fn with_meta(
        label: impl Into<String>,
        field_name: impl Into<String>,
        format: Option<&str>,
        interval: bool,
        historical: bool,
    ) -> Self {
        Self {
            label: label.into(),
            field_name: field_name.into(),
            format: format.map(str::to_string),
            interval,
            historical,
            allowed_values: None,
        }
    }

    /// Returns a copy with an interval suffix appended (e.g. close|60).
    #[must_use]
    pub fn with_interval(&self, interval: &str) -> Self {
        let mut cloned = self.clone();
        if !interval.is_empty() && !cloned.field_name.contains('|') {
            cloned.field_name = format!("{}|{interval}", cloned.field_name);
            cloned.label = format!("{} ({interval})", cloned.label);
        }
        cloned
    }

    /// Returns a copy with a historical lookback suffix (e.g. close[1]).
    #[must_use]
    pub fn with_history(&self, bars: u32) -> Self {
        let mut cloned = self.clone();
        cloned.field_name = crate::util::add_historical(&cloned.field_name, bars);
        cloned.label = crate::util::add_historical_to_label(&cloned.label, bars);
        cloned
    }

    /// Returns whether this field uses recommendation format.
    #[must_use]
    pub fn has_recommendation(&self) -> bool {
        self.format.as_deref() == Some("recommendation")
    }
}

#[derive(serde::Deserialize)]
struct RawCatalogEntry {
    label: String,
    field_name: String,
    #[serde(default)]
    format: Option<String>,
    #[serde(default)]
    interval: bool,
    #[serde(default)]
    historical: bool,
}

#[derive(serde::Deserialize)]
struct RawFieldsJson {
    #[serde(default)]
    defaults: HashMap<String, Vec<String>>,
    #[serde(default)]
    catalog: HashMap<String, HashMap<String, RawCatalogEntry>>,
    #[serde(default)]
    presets: HashMap<String, Vec<String>>,
    #[serde(default)]
    markets: Vec<RawMarket>,
    #[serde(default)]
    types: Vec<RawType>,
    #[serde(default)]
    symbol_types: Vec<RawSymbolType>,
    #[serde(default)]
    index_symbols: Vec<RawIndexSymbol>,
    #[serde(default)]
    sectors: Vec<RawNamedValue>,
    #[serde(default)]
    countries: Vec<RawNamedValue>,
    #[serde(default)]
    industries: Vec<RawNamedValue>,
    #[serde(default)]
    exchanges: Vec<RawNamedValue>,
}

#[derive(serde::Deserialize)]
struct RawMarket {
    #[serde(rename = "const")]
    const_name: String,
    value: String,
}

#[derive(serde::Deserialize)]
struct RawType {
    #[serde(rename = "const")]
    const_name: String,
    value: String,
}

#[derive(serde::Deserialize)]
struct RawSymbolType {
    #[serde(rename = "const")]
    const_name: String,
    value: Vec<String>,
}

#[derive(serde::Deserialize)]
struct RawIndexSymbol {
    #[serde(rename = "const")]
    const_name: String,
    value: String,
    #[serde(default)]
    label: String,
}

#[derive(serde::Deserialize)]
struct RawNamedValue {
    #[serde(rename = "const")]
    const_name: String,
    value: String,
}

/// Runtime field catalog holding fields, presets, markets, and optional metadata tables.
#[derive(Debug, Clone, Default)]
pub struct FieldCatalog {
    defaults: HashMap<String, Vec<String>>,
    catalog: HashMap<String, HashMap<String, FieldDef>>,
    presets: HashMap<String, Vec<String>>,
    markets: Vec<Market>,
    types: Vec<TypeFilter>,
    symbol_types: Vec<SymbolType>,
    index_symbols: Vec<IndexSymbolDef>,
    sectors: Vec<NamedValue>,
    countries: Vec<NamedValue>,
    industries: Vec<NamedValue>,
    exchanges: Vec<NamedValue>,
}

fn map_named(raw: Vec<RawNamedValue>) -> Vec<NamedValue> {
    raw.into_iter()
        .map(|n| NamedValue {
            const_name: n.const_name,
            value: n.value,
        })
        .collect()
}

fn resolve_named_wire(items: &[NamedValue], token: &str) -> Option<String> {
    let upper = token.to_ascii_uppercase().replace(' ', "_");
    if let Some(found) = items.iter().find(|n| n.const_name == upper) {
        return Some(found.value.clone());
    }
    items
        .iter()
        .find(|n| n.value.eq_ignore_ascii_case(token))
        .map(|n| n.value.clone())
}

impl FieldCatalog {
    /// Parses a catalog from a JSON string.
    ///
    /// # Errors
    ///
    /// Returns [OtScreenerError::Json] on invalid JSON or schema mismatch.
    pub fn from_json_str(content: &str) -> Result<Self> {
        let raw: RawFieldsJson = serde_json::from_str(content)?;
        let catalog = raw
            .catalog
            .into_iter()
            .map(|(asset, entries)| {
                let mapped = entries
                    .into_iter()
                    .map(|(name, entry)| {
                        (
                            name,
                            FieldDef {
                                label: entry.label,
                                field_name: entry.field_name,
                                format: entry.format,
                                interval: entry.interval,
                                historical: entry.historical,
                                allowed_values: None,
                            },
                        )
                    })
                    .collect();
                (asset, mapped)
            })
            .collect();

        Ok(Self {
            defaults: raw.defaults,
            presets: raw.presets,
            catalog,
            markets: raw
                .markets
                .into_iter()
                .map(|m| Market {
                    const_name: m.const_name,
                    value: m.value,
                })
                .collect(),
            types: raw
                .types
                .into_iter()
                .map(|t| TypeFilter {
                    const_name: t.const_name,
                    value: t.value,
                })
                .collect(),
            symbol_types: raw
                .symbol_types
                .into_iter()
                .map(|st| SymbolType {
                    const_name: st.const_name,
                    values: st.value,
                })
                .collect(),
            index_symbols: raw
                .index_symbols
                .into_iter()
                .map(|idx| IndexSymbolDef {
                    const_name: idx.const_name,
                    value: idx.value,
                    label: idx.label,
                })
                .collect(),
            sectors: map_named(raw.sectors),
            countries: map_named(raw.countries),
            industries: map_named(raw.industries),
            exchanges: map_named(raw.exchanges),
        })
    }

    /// Loads a catalog from a JSON file on disk.
    ///
    /// # Errors
    ///
    /// Returns I/O or JSON parse errors.
    pub fn from_file(path: impl AsRef<Path>) -> Result<Self> {
        let content = std::fs::read_to_string(path)?;
        Self::from_json_str(&content)
    }

    /// Small built-in neutral catalog used when no external catalog file is configured.
    #[must_use]
    pub fn minimal_builtin() -> Self {
        let mut catalog: HashMap<String, HashMap<String, FieldDef>> = HashMap::new();

        let common = || -> HashMap<String, FieldDef> {
            let mut m = HashMap::new();
            m.insert("NAME".into(), FieldDef::new("Name", "name"));
            m.insert(
                "DESCRIPTION".into(),
                FieldDef::new("Description", "description"),
            );
            m.insert(
                "PRICE".into(),
                FieldDef::with_meta("Price", "close", Some("currency"), true, true),
            );
            m.insert(
                "CHANGE".into(),
                FieldDef::with_meta("Change %", "change", Some("percent"), true, false),
            );
            m.insert(
                "VOLUME".into(),
                FieldDef::with_meta("Volume", "volume", Some("number_group"), true, true),
            );
            m.insert(
                "RELATIVE_STRENGTH_INDEX_14".into(),
                FieldDef::with_meta("RSI (14)", "RSI", Some("round"), true, true),
            );
            m.insert(
                "RECOMMENDATION".into(),
                FieldDef::with_meta(
                    "Technical Rating",
                    "Recommend.All",
                    Some("recommendation"),
                    true,
                    false,
                ),
            );
            m
        };

        let mut crypto = common();
        crypto.insert(
            "VOLUME_24H_IN_USD".into(),
            FieldDef::with_meta(
                "24h Volume",
                "24h_vol|5",
                Some("number_group"),
                false,
                false,
            ),
        );
        crypto.insert(
            "MARKET_CAP".into(),
            FieldDef::with_meta(
                "Market Cap",
                "market_cap_calc",
                Some("currency"),
                false,
                false,
            ),
        );
        catalog.insert("crypto".into(), crypto);

        let mut stock = common();
        stock.insert(
            "MARKET_CAPITALIZATION".into(),
            FieldDef::with_meta(
                "Market Capitalization",
                "market_cap_basic",
                Some("currency"),
                false,
                false,
            ),
        );
        stock.insert(
            "SECTOR".into(),
            FieldDef::with_meta("Sector", "sector", Some("text"), false, false),
        );
        stock.insert(
            "INDUSTRY".into(),
            FieldDef::with_meta("Industry", "industry", Some("text"), false, false),
        );
        stock.insert(
            "COUNTRY".into(),
            FieldDef::with_meta("Country", "country", Some("text"), false, false),
        );
        stock.insert(
            "EXCHANGE".into(),
            FieldDef::with_meta("Exchange", "exchange", Some("text"), false, false),
        );
        catalog.insert("stock".into(), stock);

        catalog.insert("forex".into(), common());

        let mut bond = common();
        bond.insert(
            "COUPON".into(),
            FieldDef::with_meta("Coupon", "coupon", Some("percent"), false, false),
        );
        bond.insert(
            "YIELD_TO_MATURITY".into(),
            FieldDef::with_meta(
                "Yield to Maturity",
                "yield_to_maturity",
                Some("percent"),
                false,
                false,
            ),
        );
        catalog.insert("bond".into(), bond);

        let mut futures = common();
        futures.insert(
            "OPEN_INTEREST".into(),
            FieldDef::with_meta(
                "Open Interest",
                "open_interest",
                Some("number_group"),
                false,
                false,
            ),
        );
        catalog.insert("futures".into(), futures);

        let mut coin = common();
        coin.insert(
            "MARKET_CAP".into(),
            FieldDef::with_meta(
                "Market Cap",
                "market_cap_calc",
                Some("currency"),
                false,
                false,
            ),
        );
        catalog.insert("coin".into(), coin);

        let mut defaults = HashMap::new();
        defaults.insert(
            "crypto".into(),
            vec![
                "NAME".into(),
                "DESCRIPTION".into(),
                "PRICE".into(),
                "CHANGE".into(),
                "VOLUME_24H_IN_USD".into(),
                "MARKET_CAP".into(),
            ],
        );
        defaults.insert(
            "stock".into(),
            vec![
                "NAME".into(),
                "DESCRIPTION".into(),
                "PRICE".into(),
                "CHANGE".into(),
                "VOLUME".into(),
                "MARKET_CAPITALIZATION".into(),
                "SECTOR".into(),
            ],
        );
        defaults.insert(
            "forex".into(),
            vec![
                "NAME".into(),
                "DESCRIPTION".into(),
                "PRICE".into(),
                "CHANGE".into(),
            ],
        );
        defaults.insert(
            "bond".into(),
            vec![
                "NAME".into(),
                "DESCRIPTION".into(),
                "PRICE".into(),
                "COUPON".into(),
                "YIELD_TO_MATURITY".into(),
            ],
        );
        defaults.insert(
            "futures".into(),
            vec![
                "NAME".into(),
                "DESCRIPTION".into(),
                "PRICE".into(),
                "CHANGE".into(),
                "VOLUME".into(),
                "OPEN_INTEREST".into(),
            ],
        );
        defaults.insert(
            "coin".into(),
            vec![
                "NAME".into(),
                "DESCRIPTION".into(),
                "PRICE".into(),
                "CHANGE".into(),
                "MARKET_CAP".into(),
            ],
        );

        let mut presets = HashMap::new();
        presets.insert(
            "crypto_price".into(),
            vec![
                "crypto.NAME".into(),
                "crypto.DESCRIPTION".into(),
                "crypto.PRICE".into(),
                "crypto.CHANGE".into(),
                "crypto.VOLUME_24H_IN_USD".into(),
            ],
        );
        presets.insert(
            "stock_overview".into(),
            vec![
                "stock.NAME".into(),
                "stock.DESCRIPTION".into(),
                "stock.PRICE".into(),
                "stock.CHANGE".into(),
                "stock.VOLUME".into(),
                "stock.MARKET_CAPITALIZATION".into(),
            ],
        );
        presets.insert(
            "stock_valuation".into(),
            vec![
                "stock.NAME".into(),
                "stock.PRICE".into(),
                "stock.MARKET_CAPITALIZATION".into(),
                "stock.SECTOR".into(),
            ],
        );

        Self {
            defaults,
            catalog,
            presets,
            markets: vec![
                Market {
                    const_name: "AMERICA".into(),
                    value: "america".into(),
                },
                Market {
                    const_name: "EUROPE".into(),
                    value: "europe".into(),
                },
                Market {
                    const_name: "ASIA".into(),
                    value: "asia".into(),
                },
                Market {
                    const_name: "ALL".into(),
                    value: "all".into(),
                },
            ],
            types: vec![
                TypeFilter {
                    const_name: "STOCK".into(),
                    value: "stock".into(),
                },
                TypeFilter {
                    const_name: "FUND".into(),
                    value: "fund".into(),
                },
                TypeFilter {
                    const_name: "DEPOSITORY_RECEIPT".into(),
                    value: "dr".into(),
                },
            ],
            symbol_types: vec![
                SymbolType {
                    const_name: "COMMON_STOCK".into(),
                    values: vec!["common".into()],
                },
                SymbolType {
                    const_name: "DEPOSITORY_RECEIPT".into(),
                    values: vec!["foreign-issuer".into()],
                },
                SymbolType {
                    const_name: "ETF".into(),
                    values: vec!["etf".into()],
                },
            ],
            index_symbols: Vec::new(),
            sectors: Vec::new(),
            countries: Vec::new(),
            industries: Vec::new(),
            exchanges: Vec::new(),
        }
    }

    fn field(&self, asset: Asset, const_name: &str) -> Option<FieldDef> {
        self.catalog.get(asset.as_str())?.get(const_name).cloned()
    }

    fn defaults_for(&self, asset: Asset) -> Vec<FieldDef> {
        self.defaults
            .get(asset.as_str())
            .map(|names| {
                names
                    .iter()
                    .filter_map(|name| self.field(asset, name))
                    .collect()
            })
            .unwrap_or_default()
    }

    fn resolve_preset_ref(&self, reference: &str) -> Option<FieldDef> {
        let (asset_str, const_name) = reference.split_once('.')?;
        let asset = Asset::parse(asset_str)?;
        self.field(asset, const_name)
    }

    fn preset(&self, name: &str) -> Result<Vec<FieldDef>> {
        let refs = self
            .presets
            .get(name)
            .ok_or_else(|| OtScreenerError::InvalidRequest(format!("unknown preset: {name}")))?;
        let fields: Vec<FieldDef> = refs
            .iter()
            .filter_map(|reference| self.resolve_preset_ref(reference))
            .collect();
        if fields.is_empty() {
            return Err(OtScreenerError::InvalidRequest(format!(
                "preset '{name}' resolved to no fields"
            )));
        }
        Ok(fields)
    }
}

static CATALOG: OnceLock<RwLock<Arc<FieldCatalog>>> = OnceLock::new();

fn catalog_slot() -> &'static RwLock<Arc<FieldCatalog>> {
    CATALOG.get_or_init(|| {
        let initial = crate::config::ScreenerConfig::load()
            .ok()
            .and_then(|cfg| cfg.fields_path)
            .and_then(|path| match FieldCatalog::from_file(&path) {
                Ok(cat) => Some(cat),
                Err(err) => {
                    tracing::warn!(path = %path.display(), error = %err, "failed to load configured field catalog; using built-in minimal catalog");
                    None
                }
            })
            .unwrap_or_else(FieldCatalog::minimal_builtin);
        RwLock::new(Arc::new(initial))
    })
}

/// Returns the active runtime [FieldCatalog].
#[must_use]
pub fn active_catalog() -> Arc<FieldCatalog> {
    catalog_slot()
        .read()
        .map(|g| Arc::clone(&g))
        .unwrap_or_else(|_| Arc::new(FieldCatalog::minimal_builtin()))
}

/// Replaces the active runtime [FieldCatalog].
pub fn set_active_catalog(catalog: FieldCatalog) {
    if let Ok(mut guard) = catalog_slot().write() {
        *guard = Arc::new(catalog);
    }
}

/// Loads a JSON field catalog from path and activates it for subsequent lookups.
///
/// # Errors
///
/// Returns I/O or JSON parse errors.
pub fn load_catalog_from_file(path: impl AsRef<Path>) -> Result<Arc<FieldCatalog>> {
    let cat = Arc::new(FieldCatalog::from_file(path)?);
    if let Ok(mut guard) = catalog_slot().write() {
        *guard = Arc::clone(&cat);
    }
    Ok(cat)
}

/// Resets the active catalog back to [FieldCatalog::minimal_builtin].
pub fn reset_catalog_to_builtin() {
    set_active_catalog(FieldCatalog::minimal_builtin());
}

/// Merges discovered field entries into the active catalog for `asset`, preserving any
/// existing built-in or user-supplied constant keys. Returns the number of newly added entries.
pub fn merge_discovered_fields(asset: Asset, entries: Vec<(String, FieldDef)>) -> usize {
    let Ok(mut guard) = catalog_slot().write() else {
        return 0;
    };
    let mut updated = (**guard).clone();
    let bucket = updated
        .catalog
        .entry(asset.as_str().to_string())
        .or_default();
    let mut added = 0usize;
    for (const_name, def) in entries {
        if const_name.is_empty() {
            continue;
        }
        if let std::collections::hash_map::Entry::Vacant(e) = bucket.entry(const_name) {
            e.insert(def);
            added += 1;
        }
    }
    *guard = Arc::new(updated);
    added
}

/// Resolves a field by constant name, technical field_name, or label (case-insensitive).
#[must_use]
pub fn resolve_field(asset: Asset, name: &str) -> Option<(String, FieldDef)> {
    let cat = active_catalog();
    let entries = cat.catalog.get(asset.as_str())?;
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return None;
    }

    let upper = trimmed.to_ascii_uppercase().replace(' ', "_");
    if let Some(def) = entries.get(&upper) {
        return Some((upper, def.clone()));
    }

    for (const_name, def) in entries {
        if def.field_name.eq_ignore_ascii_case(trimmed) {
            return Some((const_name.clone(), def.clone()));
        }
    }

    for (const_name, def) in entries {
        if def.label.eq_ignore_ascii_case(trimmed) {
            return Some((const_name.clone(), def.clone()));
        }
    }

    None
}

/// Looks up a field by exact catalog constant name.
///
/// # Errors
///
/// Returns [OtScreenerError::InvalidRequest] when const_name is missing from the active catalog.
pub fn require_field(asset: Asset, const_name: &str) -> Result<FieldDef> {
    active_catalog().field(asset, const_name).ok_or_else(|| {
        OtScreenerError::InvalidRequest(format!(
            "missing field {}.{const_name} in active catalog",
            asset.as_str()
        ))
    })
}

/// Returns the field list for a named preset.
///
/// # Errors
///
/// Returns [OtScreenerError::InvalidRequest] when the preset is unknown or empty.
pub fn get_preset(name: &str) -> Result<Vec<FieldDef>> {
    active_catalog().preset(name)
}

/// Returns sorted preset names from the active catalog.
#[must_use]
pub fn list_presets() -> Vec<String> {
    let cat = active_catalog();
    let mut names: Vec<String> = cat.presets.keys().cloned().collect();
    names.sort();
    names
}

/// Searches the active catalog for asset by substring against const name, field_name, or label.
#[must_use]
pub fn search_fields(asset: Asset, query: &str) -> Vec<FieldDef> {
    let cat = active_catalog();
    let Some(entries) = cat.catalog.get(asset.as_str()) else {
        return Vec::new();
    };
    let needle = query.trim().to_ascii_lowercase();
    let mut matches: Vec<(&String, &FieldDef)> = entries
        .iter()
        .filter(|(const_name, def)| {
            needle.is_empty()
                || const_name.to_ascii_lowercase().contains(&needle)
                || def.field_name.to_ascii_lowercase().contains(&needle)
                || def.label.to_ascii_lowercase().contains(&needle)
        })
        .collect();
    matches.sort_by(|a, b| a.0.cmp(b.0));
    matches.into_iter().map(|(_, def)| def.clone()).collect()
}

/// Lists all fields in the active catalog for asset sorted by const name.
#[must_use]
pub fn list_fields(asset: Asset) -> Vec<FieldDef> {
    search_fields(asset, "")
}

/// Returns the number of fields in the active catalog for asset.
#[must_use]
pub fn catalog_len(asset: Asset) -> usize {
    active_catalog()
        .catalog
        .get(asset.as_str())
        .map_or(0, HashMap::len)
}

/// Returns all index symbols defined in the active catalog.
#[must_use]
pub fn all_index_symbols() -> Vec<IndexSymbolDef> {
    active_catalog().index_symbols.clone()
}

/// Looks up an index symbol wire value by catalog const name.
#[must_use]
pub fn index_symbol_value(const_name: &str) -> Option<String> {
    active_catalog()
        .index_symbols
        .iter()
        .find(|idx| idx.const_name == const_name)
        .map(|idx| idx.value.clone())
}

/// Prefixes a symbolset token with SYML: unless already prefixed.
#[must_use]
pub fn to_symbolset_wire(symbol: &str) -> String {
    if symbol.starts_with("SYML:") {
        symbol.to_string()
    } else {
        format!("SYML:{symbol}")
    }
}

/// Returns all markets defined in the active catalog.
#[must_use]
pub fn all_markets() -> Vec<Market> {
    active_catalog().markets.clone()
}

/// Looks up a market by const name.
#[must_use]
pub fn market(const_name: &str) -> Option<Market> {
    active_catalog()
        .markets
        .iter()
        .find(|m| m.const_name == const_name)
        .cloned()
}

/// Returns all sectors defined in the active catalog.
#[must_use]
pub fn all_sectors() -> Vec<NamedValue> {
    active_catalog().sectors.clone()
}

/// Looks up a sector wire value by const name.
#[must_use]
pub fn sector_value(const_name: &str) -> Option<String> {
    active_catalog()
        .sectors
        .iter()
        .find(|s| s.const_name == const_name)
        .map(|s| s.value.clone())
}

/// Resolves a sector token against the active catalog.
#[must_use]
pub fn resolve_sector(token: &str) -> Option<String> {
    resolve_named_wire(&active_catalog().sectors, token)
}

/// Returns all countries defined in the active catalog.
#[must_use]
pub fn all_countries() -> Vec<NamedValue> {
    active_catalog().countries.clone()
}

/// Looks up a country wire value by const name.
#[must_use]
pub fn country_value(const_name: &str) -> Option<String> {
    active_catalog()
        .countries
        .iter()
        .find(|c| c.const_name == const_name)
        .map(|c| c.value.clone())
}

/// Resolves a country token against the active catalog.
#[must_use]
pub fn resolve_country(token: &str) -> Option<String> {
    resolve_named_wire(&active_catalog().countries, token)
}

/// Returns all industries defined in the active catalog.
#[must_use]
pub fn all_industries() -> Vec<NamedValue> {
    active_catalog().industries.clone()
}

/// Looks up an industry wire value by const name.
#[must_use]
pub fn industry_value(const_name: &str) -> Option<String> {
    active_catalog()
        .industries
        .iter()
        .find(|i| i.const_name == const_name)
        .map(|i| i.value.clone())
}

/// Resolves an industry token against the active catalog.
#[must_use]
pub fn resolve_industry(token: &str) -> Option<String> {
    resolve_named_wire(&active_catalog().industries, token)
}

/// Returns all exchanges defined in the active catalog.
#[must_use]
pub fn all_exchanges() -> Vec<NamedValue> {
    active_catalog().exchanges.clone()
}

/// Looks up an exchange wire value by const name.
#[must_use]
pub fn exchange_value(const_name: &str) -> Option<String> {
    active_catalog()
        .exchanges
        .iter()
        .find(|e| e.const_name == const_name)
        .map(|e| e.value.clone())
}

/// Resolves an exchange token against the active catalog.
#[must_use]
pub fn resolve_exchange(token: &str) -> Option<String> {
    resolve_named_wire(&active_catalog().exchanges, token)
}

/// Returns standard recommendation rating bands.
#[must_use]
pub const fn all_ratings() -> &'static [RatingBand] {
    STANDARD_RATINGS
}

/// Looks up a rating band by constant name.
#[must_use]
pub fn rating(const_name: &str) -> Option<RatingBand> {
    STANDARD_RATINGS
        .iter()
        .copied()
        .find(|band| band.const_name.eq_ignore_ascii_case(const_name))
}

/// Finds the rating band containing value, or UNKNOWN.
#[must_use]
pub fn rating_find(value: f64) -> RatingBand {
    for band in STANDARD_RATINGS {
        if band.contains(value) {
            return *band;
        }
    }
    STANDARD_RATINGS[STANDARD_RATINGS.len() - 1]
}

/// Looks up a stock type filter by const name.
#[must_use]
pub fn type_filter(const_name: &str) -> Option<TypeFilter> {
    active_catalog()
        .types
        .iter()
        .find(|t| t.const_name == const_name)
        .cloned()
}

/// Looks up a stock symbol type by const name.
#[must_use]
pub fn symbol_type(const_name: &str) -> Option<SymbolType> {
    active_catalog()
        .symbol_types
        .iter()
        .find(|st| st.const_name == const_name)
        .cloned()
}

/// Default fields for crypto scans.
#[must_use]
pub fn default_crypto_fields() -> Vec<FieldDef> {
    active_catalog().defaults_for(Asset::Crypto)
}

/// Default fields for stock scans.
#[must_use]
pub fn default_stock_fields() -> Vec<FieldDef> {
    active_catalog().defaults_for(Asset::Stock)
}

/// Default fields for forex scans.
#[must_use]
pub fn default_forex_fields() -> Vec<FieldDef> {
    active_catalog().defaults_for(Asset::Forex)
}

/// Default fields for bond scans.
#[must_use]
pub fn default_bond_fields() -> Vec<FieldDef> {
    active_catalog().defaults_for(Asset::Bond)
}

/// Default fields for futures scans.
#[must_use]
pub fn default_futures_fields() -> Vec<FieldDef> {
    active_catalog().defaults_for(Asset::Futures)
}

/// Default fields for coin scans.
#[must_use]
pub fn default_coin_fields() -> Vec<FieldDef> {
    active_catalog().defaults_for(Asset::Coin)
}

/// Default fields for any asset class.
#[must_use]
pub fn default_fields(asset: Asset) -> Vec<FieldDef> {
    active_catalog().defaults_for(asset)
}

/// Crypto sort field: 24h volume.
#[must_use]
pub fn crypto_volume_24h_in_usd() -> FieldDef {
    require_field(Asset::Crypto, "VOLUME_24H_IN_USD")
        .or_else(|_| require_field(Asset::Crypto, "VOLUME_24H"))
        .unwrap_or_else(|_| FieldDef::new("24h Volume", "24h_vol|5"))
}

/// Stock sort field: market capitalization.
#[must_use]
pub fn stock_market_capitalization() -> FieldDef {
    require_field(Asset::Stock, "MARKET_CAPITALIZATION")
        .unwrap_or_else(|_| FieldDef::new("Market Capitalization", "market_cap_basic"))
}

/// Forex sort field: name.
#[must_use]
pub fn forex_name() -> FieldDef {
    require_field(Asset::Forex, "NAME").unwrap_or_else(|_| FieldDef::new("Name", "name"))
}

/// Bond sort field: volume.
#[must_use]
pub fn bond_volume() -> FieldDef {
    require_field(Asset::Bond, "VOLUME").unwrap_or_else(|_| FieldDef::new("Volume", "volume"))
}

/// Futures sort field: volume.
#[must_use]
pub fn futures_volume() -> FieldDef {
    require_field(Asset::Futures, "VOLUME").unwrap_or_else(|_| FieldDef::new("Volume", "volume"))
}

/// Coin sort field: market cap.
#[must_use]
pub fn coin_market_cap() -> FieldDef {
    require_field(Asset::Coin, "MARKET_CAP")
        .unwrap_or_else(|_| FieldDef::new("Market Cap", "market_cap_calc"))
}

/// Crypto RSI(14) field.
#[must_use]
pub fn crypto_rsi_14() -> FieldDef {
    require_field(Asset::Crypto, "RELATIVE_STRENGTH_INDEX_14")
        .unwrap_or_else(|_| FieldDef::new("RSI (14)", "RSI"))
}

/// Crypto price (close) field.
#[must_use]
pub fn crypto_price() -> FieldDef {
    require_field(Asset::Crypto, "PRICE").unwrap_or_else(|_| FieldDef::new("Price", "close"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_field_const_technical_and_label() {
        let (name, def) = resolve_field(Asset::Crypto, "PRICE").expect("const");
        assert_eq!(name, "PRICE");
        assert_eq!(def.field_name, "close");

        let (_, by_tech) = resolve_field(Asset::Crypto, "close").expect("tech");
        assert_eq!(by_tech.field_name, "close");

        let (_, by_label) = resolve_field(Asset::Crypto, "Price").expect("label");
        assert_eq!(by_label.field_name, "close");
    }

    #[test]
    fn ratings_cover_standard_bands() {
        assert_eq!(all_ratings().len(), 6);
        assert_eq!(rating_find(0.75).const_name, "STRONG_BUY");
        assert_eq!(rating_find(0.25).const_name, "BUY");
        assert_eq!(rating_find(0.0).const_name, "NEUTRAL");
        assert_eq!(rating_find(-0.25).const_name, "SELL");
        assert_eq!(rating_find(-0.75).const_name, "STRONG_SELL");
        assert_eq!(rating_find(f64::NAN).const_name, "UNKNOWN");
    }

    #[test]
    fn custom_catalog_parses_sample_schema() {
        let cat = FieldCatalog::from_file("examples/sample_catalog.json").expect("sample catalog");
        assert!(cat.field(Asset::Stock, "PRICE").is_some());
        assert_eq!(cat.sectors.len(), 4);
    }
}
