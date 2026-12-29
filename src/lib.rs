// Copyright 2026 OT Screener contributors
// SPDX-License-Identifier: Apache-2.0

//! OT Screener: generic market screener engine with CLI, MCP server and TUI.
//!
//! Canonical repository: [open-trading-ai/ot-screener](https://github.com/open-trading-ai/ot-screener).
//!
//! Queries any pluggable [`DataSource`]: either [`HttpSource`] (configured at runtime via
//! environment variables, ot-screener.toml, or CLI flags) or [`FileSource`] (local CSV/JSON
//! fixtures for offline tests and examples).
//!
//! # Payload shape
//!
//! [`core::Screener::build_payload`] emits a JSON object with filter, columns,
//! range, options, symbols, optional sort, and optional top-level keys from
//! [`core::Screener::add_misc`]. Filters with the same left key are merged: values
//! accumulate and the operator may promote to `in_range`.
//!
//! # Rows
//!
//! Scan responses decode to [`ScreenerRow`]: each row holds a symbol string and a
//! data map keyed by **column label** (not technical field name). Labels come from
//! the (technical, label) pairs produced by [`util::get_columns_to_request`].
//!
//! # Example (offline payload)
//!
//! ```
//! use ot_screener::core::Screener;
//! use ot_screener::field::default_crypto_fields;
//! use ot_screener::filter::{FieldCondition, FilterOperator};
//! use serde_json::json;
//!
//! let mut screener = Screener::new("crypto");
//! screener
//!     .select(default_crypto_fields())
//!     .where_condition(FieldCondition::new(
//!         "name",
//!         FilterOperator::Match,
//!         json!("btc"),
//!     )).unwrap()
//!     .set_range(0, 5);
//! let payload = screener.build_payload().unwrap();
//! assert!(payload.get("columns").and_then(|v| v.as_array()).is_some());
//! ```
//!
//! Users are responsible for complying with the terms of service of any data provider
//! they configure OT Screener to query.

#![deny(missing_docs)]
#![warn(rust_2018_idioms)]

pub mod beautify;
pub mod config;
pub mod core;
pub mod error;
pub mod field;
pub mod filter;
pub mod logging;
#[cfg(feature = "mcp")]
pub mod mcp;
pub mod news;
pub mod query_config;
pub mod resolve;
pub mod source;
pub mod ta;
#[cfg(feature = "tui")]
pub mod tui;
pub mod util;
#[cfg(feature = "webhook")]
pub mod webhook;

pub use beautify::{
    CellTone, DEFAULT_TABLE_MAX_COLUMNS, FormattedCell, RowTechMap, TableFormatOptions,
    format_cell, format_cell_for_field, format_rows_table,
};
pub use config::{ConfigOverrides, ScreenerConfig};
pub use error::{OtScreenerError, Result};
pub use field::{
    Asset, FieldCatalog, FieldDef, IndexSymbolDef, Market, NamedValue, RatingBand, catalog_len,
    get_preset, list_fields, list_presets, load_catalog_from_file, resolve_field, search_fields,
};
pub use filter::{ExtraFilter, FieldCondition, Filter, FilterOperator};
pub use source::{DataSource, FileSource, HttpSource, ScanRequest};
pub use util::{format_recommendation, format_row, format_value};

/// One row from a screener scan response.
///
/// Holds a symbol plus a map of column **label** → JSON value. Labels align with the
/// second element of each (`technical_name`, label) pair from
/// [`util::get_columns_to_request`], not wire keys.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[allow(clippy::derive_partial_eq_without_eq)] // serde_json::Value is not Eq
pub struct ScreenerRow {
    /// Instrument symbol (e.g. "EXA:BTCUSD").
    pub symbol: String,
    /// Column label → value for the selected fields.
    pub data: serde_json::Map<String, serde_json::Value>,
}
