// Copyright 2026 OT Screener contributors
// SPDX-License-Identifier: Apache-2.0

//! Runtime configuration loaded from environment variables, .env, optional ot-screener.toml, and CLI flags.
//!
//! Precedence (highest to lowest):
//! 1. Explicit programmatic / CLI flag overrides
//! 2. Environment variables (`OT_SCREENER_ENDPOINT`, `OT_SCREENER_HEADERS`, `OT_SCREENER_FIELDS`, ...)
//! 3. .env in the current working directory (loaded by application binaries)
//! 4. Optional local `ot-screener.toml` (searched in current working directory, then XDG config directory)

use crate::error::{OtScreenerError, Result};
use crate::util::DEFAULT_TIMEOUT_SECS;
use std::path::{Path, PathBuf};
use std::sync::{OnceLock, RwLock};

/// Placeholder for the configured HTTP endpoint in URL templates.
pub(crate) const PLACEHOLDER_ENDPOINT: &str = "{endpoint}";

/// Placeholder for the market/subtype segment in URL templates.
pub(crate) const PLACEHOLDER_MARKET: &str = "{market}";

/// Alternate placeholder for the market/subtype segment in URL templates.
pub(crate) const PLACEHOLDER_SUBTYPE: &str = "{subtype}";

/// Default URL template per market/subtype.
pub const DEFAULT_PATH_TEMPLATE: &str = "{endpoint}/{market}/scan";

/// Default URL template for automatic field catalog discovery.
pub const DEFAULT_METAINFO_PATH_TEMPLATE: &str = "{endpoint}/{market}/metainfo";

/// Default cache TTL for discovered field catalogs (7 days).
pub const DEFAULT_CACHE_TTL_SECS: u64 = 7 * 24 * 60 * 60;

/// Environment variable for the base HTTP scanner endpoint URL.
pub const ENV_ENDPOINT: &str = "OT_SCREENER_ENDPOINT";

/// Environment variable for the per-market URL path template.
pub const ENV_PATH_TEMPLATE: &str = "OT_SCREENER_PATH_TEMPLATE";

/// Environment variable for the per-market metainfo URL path template.
pub const ENV_METAINFO_PATH_TEMPLATE: &str = "OT_SCREENER_METAINFO_PATH_TEMPLATE";

/// Environment variable for semicolon-separated extra HTTP headers (`Name: value;Name2: value2`).
pub const ENV_HEADERS: &str = "OT_SCREENER_HEADERS";

/// Environment variable for the runtime JSON field catalog file path.
pub const ENV_FIELDS: &str = "OT_SCREENER_FIELDS";

/// Environment variable for a local CSV/JSON fixture file used by `FileSource`.
pub const ENV_DATA_FILE: &str = "OT_SCREENER_DATA_FILE";

/// Environment variable for HTTP timeout in seconds.
pub const ENV_TIMEOUT: &str = "OT_SCREENER_TIMEOUT";

/// Environment variable for the discovered field catalog cache directory.
pub const ENV_CACHE_DIR: &str = "OT_SCREENER_CACHE_DIR";

/// Environment variable for the discovered field catalog cache TTL in seconds.
pub const ENV_CACHE_TTL: &str = "OT_SCREENER_CACHE_TTL";

/// Environment variable for the news headlines JSON endpoint URL.
pub const ENV_NEWS_ENDPOINT: &str = "OT_SCREENER_NEWS_ENDPOINT";

/// Environment variable for the base URL used to resolve relative article story paths.
pub const ENV_ARTICLE_BASE_URL: &str = "OT_SCREENER_ARTICLE_BASE_URL";

/// Environment variable for the interactive REPL history file path.
pub const ENV_HISTORY_FILE: &str = "OT_SCREENER_HISTORY_FILE";

/// Local configuration filename searched in cwd and XDG config directory.
pub const CONFIG_FILENAME: &str = "ot-screener.toml";

/// Runtime configuration for data sources, field catalog discovery, news, and CLI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScreenerConfig {
    /// Base URL for HTTP scanner requests (e.g. `https://scanner.example.com`).
    pub endpoint: Option<String>,
    /// URL template per market/subtype (default: `{endpoint}/{market}/scan`).
    pub path_template: String,
    /// URL template for metainfo field discovery (default: `{endpoint}/{market}/metainfo`).
    pub metainfo_path_template: String,
    /// Extra HTTP headers sent on scanner and news requests.
    pub headers: Vec<(String, String)>,
    /// Optional path to a user-supplied JSON field catalog (overrides auto-discovery).
    pub fields_path: Option<PathBuf>,
    /// Optional path to a local CSV/JSON fixture file for offline scans.
    pub data_file: Option<PathBuf>,
    /// HTTP request timeout in seconds.
    pub timeout_secs: u64,
    /// Optional directory for cached discovered field catalogs.
    pub cache_dir: Option<PathBuf>,
    /// Cache TTL in seconds for discovered field catalogs (default: 7 days).
    pub cache_ttl_secs: u64,
    /// Optional news headlines JSON endpoint URL.
    pub news_endpoint: Option<String>,
    /// Optional base URL for resolving relative article story paths.
    pub article_base_url: Option<String>,
    /// Optional path for the interactive REPL history file.
    pub history_file: Option<PathBuf>,
    /// Webhook alert settings.
    #[cfg(feature = "webhook")]
    pub webhook: crate::webhook::WebhookConfig,
}

impl Default for ScreenerConfig {
    fn default() -> Self {
        Self {
            endpoint: None,
            path_template: DEFAULT_PATH_TEMPLATE.to_string(),
            metainfo_path_template: DEFAULT_METAINFO_PATH_TEMPLATE.to_string(),
            headers: Vec::new(),
            fields_path: None,
            data_file: None,
            timeout_secs: DEFAULT_TIMEOUT_SECS,
            cache_dir: None,
            cache_ttl_secs: DEFAULT_CACHE_TTL_SECS,
            news_endpoint: None,
            article_base_url: None,
            history_file: None,
            #[cfg(feature = "webhook")]
            webhook: crate::webhook::WebhookConfig::default(),
        }
    }
}

/// Optional overrides typically parsed from CLI flags.
#[derive(Debug, Clone, Default)]
pub struct ConfigOverrides {
    /// Override base HTTP endpoint URL.
    pub endpoint: Option<String>,
    /// Override URL path template.
    pub path_template: Option<String>,
    /// Override metainfo URL path template.
    pub metainfo_path_template: Option<String>,
    /// Extra `Name: value` headers to append/override.
    pub headers: Vec<(String, String)>,
    /// Override field catalog JSON path.
    pub fields_path: Option<PathBuf>,
    /// Override local CSV/JSON data file path.
    pub data_file: Option<PathBuf>,
    /// Override HTTP timeout in seconds.
    pub timeout_secs: Option<u64>,
    /// Override discovered catalog cache directory.
    pub cache_dir: Option<PathBuf>,
    /// Override discovered catalog cache TTL in seconds.
    pub cache_ttl_secs: Option<u64>,
    /// Override news headlines JSON endpoint URL.
    pub news_endpoint: Option<String>,
    /// Override base URL for relative article story paths.
    pub article_base_url: Option<String>,
    /// Override interactive REPL history file path.
    pub history_file: Option<PathBuf>,
}

static ACTIVE_CONFIG: OnceLock<RwLock<Option<ScreenerConfig>>> = OnceLock::new();

fn active_slot() -> &'static RwLock<Option<ScreenerConfig>> {
    ACTIVE_CONFIG.get_or_init(|| RwLock::new(None))
}

/// Installs an active process-wide `ScreenerConfig` (used by CLI, MCP, and TUI).
pub fn set_active_config(config: ScreenerConfig) {
    if let Ok(mut guard) = active_slot().write() {
        *guard = Some(config);
    }
}

/// Clears any process-wide `ScreenerConfig` override.
pub fn clear_active_config() {
    if let Ok(mut guard) = active_slot().write() {
        *guard = None;
    }
}

/// Returns the active `ScreenerConfig` if set, otherwise loads from file + environment.
///
/// # Errors
///
/// Propagates TOML parse, I/O, or header parse errors.
pub fn effective_config() -> Result<ScreenerConfig> {
    if let Ok(guard) = active_slot().read()
        && let Some(cfg) = guard.as_ref()
    {
        return Ok(cfg.clone());
    }
    ScreenerConfig::load()
}

/// Parses a single `Name: value` header string.
///
/// # Errors
///
/// Returns an error when `:` is missing or the header name is empty.
pub fn parse_header_pair(raw: &str) -> Result<(String, String)> {
    let trimmed = raw.trim();
    let (name, value) = trimmed.split_once(':').ok_or_else(|| {
        OtScreenerError::Config(format!(
            "invalid header '{trimmed}'; expected 'Name: value'"
        ))
    })?;
    let name = name.trim();
    if name.is_empty() {
        return Err(OtScreenerError::Config(format!(
            "invalid header '{trimmed}'; header name cannot be empty"
        )));
    }
    Ok((name.to_string(), value.trim().to_string()))
}

/// Parses a semicolon-separated list of `Name: value;Name2: value2` HTTP headers.
///
/// # Errors
///
/// Propagates header parsing errors for malformed entries.
pub fn parse_headers_str(raw: &str) -> Result<Vec<(String, String)>> {
    let mut out = Vec::new();
    for part in raw.split(';') {
        let trimmed = part.trim();
        if trimmed.is_empty() {
            continue;
        }
        out.push(parse_header_pair(trimmed)?);
    }
    Ok(out)
}

fn upsert_header(headers: &mut Vec<(String, String)>, name: String, value: String) {
    if let Some(existing) = headers
        .iter_mut()
        .find(|(k, _)| k.eq_ignore_ascii_case(&name))
    {
        existing.1 = value;
    } else {
        headers.push((name, value));
    }
}

fn strip_inline_comment(line: &str) -> &str {
    let mut in_double = false;
    let mut in_single = false;
    let mut escaped = false;
    for (idx, ch) in line.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        match ch {
            '\\' if in_double => escaped = true,
            '"' if !in_single => in_double = !in_double,
            '\'' if !in_double => in_single = !in_single,
            '#' if !in_double && !in_single => return &line[..idx],
            _ => {}
        }
    }
    line
}

pub(crate) fn unquote_toml_str(raw: &str) -> Result<String> {
    let s = raw.trim();
    if s.len() >= 2 && s.starts_with('"') && s.ends_with('"') {
        let inner = &s[1..s.len() - 1];
        let mut out = String::with_capacity(inner.len());
        let mut chars = inner.chars();
        while let Some(c) = chars.next() {
            if c == '\\' {
                match chars.next() {
                    Some('"') => out.push('"'),
                    Some('\\') | None => out.push('\\'),
                    Some('n') => out.push('\n'),
                    Some('r') => out.push('\r'),
                    Some('t') => out.push('\t'),
                    Some(other) => {
                        out.push('\\');
                        out.push(other);
                    }
                }
            } else {
                out.push(c);
            }
        }
        Ok(out)
    } else if s.len() >= 2 && s.starts_with('\'') && s.ends_with('\'') {
        Ok(s[1..s.len() - 1].to_string())
    } else {
        Err(OtScreenerError::Config(format!(
            "expected quoted TOML string, got '{s}'"
        )))
    }
}

fn parse_toml_u64(val: &str, key: &str, line_idx: usize) -> Result<u64> {
    val.parse().map_err(|err| {
        OtScreenerError::Config(format!(
            "ot-screener.toml line {}: invalid integer for '{key}': {err}",
            line_idx + 1
        ))
    })
}

fn set_nonempty_string(slot: &mut Option<String>, val: &str) -> Result<()> {
    let s = unquote_toml_str(val)?;
    if !s.trim().is_empty() {
        *slot = Some(s.trim().to_string());
    }
    Ok(())
}

fn set_nonempty_path(slot: &mut Option<PathBuf>, val: &str) -> Result<()> {
    let s = unquote_toml_str(val)?;
    if !s.trim().is_empty() {
        *slot = Some(PathBuf::from(s.trim()));
    }
    Ok(())
}

fn apply_top_level_toml_key(
    cfg: &mut ScreenerConfig,
    key: &str,
    val: &str,
    line_idx: usize,
) -> Result<()> {
    match key {
        "endpoint" => set_nonempty_string(&mut cfg.endpoint, val)?,
        "path_template" => {
            let s = unquote_toml_str(val)?;
            if !s.trim().is_empty() {
                cfg.path_template = s.trim().to_string();
            }
        }
        "metainfo_path_template" => {
            let s = unquote_toml_str(val)?;
            if !s.trim().is_empty() {
                cfg.metainfo_path_template = s.trim().to_string();
            }
        }
        "fields_path" | "fields" => set_nonempty_path(&mut cfg.fields_path, val)?,
        "data_file" => set_nonempty_path(&mut cfg.data_file, val)?,
        "timeout_secs" | "timeout" => {
            cfg.timeout_secs = parse_toml_u64(val, key, line_idx)?;
        }
        "cache_dir" => set_nonempty_path(&mut cfg.cache_dir, val)?,
        "cache_ttl_secs" | "cache_ttl" => {
            cfg.cache_ttl_secs = parse_toml_u64(val, key, line_idx)?;
        }
        "news_endpoint" => set_nonempty_string(&mut cfg.news_endpoint, val)?,
        "article_base_url" => set_nonempty_string(&mut cfg.article_base_url, val)?,
        "history_file" => set_nonempty_path(&mut cfg.history_file, val)?,
        _ => {}
    }
    Ok(())
}

fn unquote_toml_key(raw: &str) -> String {
    let s = raw.trim();
    if ((s.starts_with('"') && s.ends_with('"')) || (s.starts_with('\'') && s.ends_with('\'')))
        && s.len() >= 2
    {
        return s[1..s.len() - 1].to_string();
    }
    s.to_string()
}

impl ScreenerConfig {
    /// Searches for `ot-screener.toml` in cwd, then `$XDG_CONFIG_HOME/ot-screener/ot-screener.toml`,
    /// then `$HOME/.config/ot-screener/ot-screener.toml`.
    #[must_use]
    pub fn find_config_file() -> Option<PathBuf> {
        let cwd_candidate = PathBuf::from(CONFIG_FILENAME);
        if cwd_candidate.is_file() {
            return Some(cwd_candidate);
        }
        if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME") {
            let trimmed = xdg.trim();
            if !trimmed.is_empty() {
                let candidate = PathBuf::from(trimmed)
                    .join("ot-screener")
                    .join(CONFIG_FILENAME);
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
        if let Ok(home) = std::env::var("HOME") {
            let trimmed = home.trim();
            if !trimmed.is_empty() {
                let candidate = PathBuf::from(trimmed)
                    .join(".config")
                    .join("ot-screener")
                    .join(CONFIG_FILENAME);
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
        None
    }

    /// Resolves the cache directory for discovered field catalogs.
    ///
    /// Precedence: explicit `cache_dir` -> `$XDG_CACHE_HOME/ot-screener` -> `$HOME/.cache/ot-screener`.
    #[must_use]
    pub fn resolved_cache_dir(&self) -> Option<PathBuf> {
        if let Some(dir) = &self.cache_dir {
            return Some(dir.clone());
        }
        if let Ok(xdg) = std::env::var("XDG_CACHE_HOME") {
            let trimmed = xdg.trim();
            if !trimmed.is_empty() {
                return Some(PathBuf::from(trimmed).join("ot-screener"));
            }
        }
        if let Ok(home) = std::env::var("HOME") {
            let trimmed = home.trim();
            if !trimmed.is_empty() {
                return Some(PathBuf::from(trimmed).join(".cache").join("ot-screener"));
            }
        }
        None
    }

    /// Resolves the interactive REPL history file path.
    ///
    /// Precedence: explicit `history_file` -> `$HOME/.ot_screener_history`.
    #[must_use]
    pub fn resolved_history_file(&self) -> Option<PathBuf> {
        if let Some(path) = &self.history_file {
            return Some(path.clone());
        }
        std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".ot_screener_history"))
    }

    /// Renders the metainfo URL for `market` using `endpoint` and `metainfo_path_template`.
    ///
    /// # Errors
    ///
    /// Returns `OtScreenerError::Config` when `endpoint` is not configured.
    pub fn resolve_metainfo_url(&self, market: &str) -> Result<String> {
        let endpoint = self
            .endpoint
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| {
                OtScreenerError::Config(
                    "no HTTP endpoint configured for field discovery; set OT_SCREENER_ENDPOINT or endpoint in ot-screener.toml"
                        .to_string(),
                )
            })?;
        let base = endpoint.trim_end_matches('/');
        let market = market.trim_matches('/');
        Ok(self
            .metainfo_path_template
            .replace(PLACEHOLDER_ENDPOINT, base)
            .replace(PLACEHOLDER_MARKET, market)
            .replace(PLACEHOLDER_SUBTYPE, market))
    }

    /// Parses configuration from a TOML string.
    ///
    /// Supports top-level keys (`endpoint`, `path_template`, `metainfo_path_template`,
    /// `fields_path`/`fields`, `data_file`, `timeout_secs`/`timeout`, `cache_dir`,
    /// `cache_ttl_secs`, `news_endpoint`, `article_base_url`, `history_file`)
    /// and a `[headers]` table.
    ///
    /// # Errors
    ///
    /// Returns an error on syntax or type errors.
    pub fn from_toml_str(content: &str) -> Result<Self> {
        let mut cfg = Self::default();
        let mut section = String::new();

        for (line_idx, raw_line) in content.lines().enumerate() {
            let line = strip_inline_comment(raw_line).trim();
            if line.is_empty() {
                continue;
            }
            if line.starts_with('[') && line.ends_with(']') {
                section = line[1..line.len() - 1].trim().to_string();
                continue;
            }
            let (key_raw, val_raw) = line.split_once('=').ok_or_else(|| {
                OtScreenerError::Config(format!(
                    "ot-screener.toml line {}: expected 'key = value'",
                    line_idx + 1
                ))
            })?;
            let key = unquote_toml_key(key_raw);
            let val = val_raw.trim();

            if section.is_empty() {
                apply_top_level_toml_key(&mut cfg, &key, val, line_idx)?;
            } else if section == "webhook" {
                #[cfg(feature = "webhook")]
                cfg.webhook.apply_toml(&key, val, line_idx)?;
            } else if section == "headers" {
                let s = unquote_toml_str(val)?;
                upsert_header(&mut cfg.headers, key, s);
            }
        }

        Ok(cfg)
    }

    /// Loads configuration from a specific TOML file path.
    ///
    /// # Errors
    ///
    /// Returns I/O or TOML parse errors.
    pub fn from_file(path: &Path) -> Result<Self> {
        let content = std::fs::read_to_string(path)?;
        Self::from_toml_str(&content)
    }

    /// Overlays `OT_SCREENER_*` environment variables onto `self`.
    ///
    /// # Errors
    ///
    /// Returns an error for invalid header or integer environment variables.
    pub fn apply_env(&mut self) -> Result<()> {
        if let Ok(val) = std::env::var(ENV_ENDPOINT) {
            let trimmed = val.trim();
            if !trimmed.is_empty() {
                self.endpoint = Some(trimmed.to_string());
            }
        }
        if let Ok(val) = std::env::var(ENV_PATH_TEMPLATE) {
            let trimmed = val.trim();
            if !trimmed.is_empty() {
                self.path_template = trimmed.to_string();
            }
        }
        if let Ok(val) = std::env::var(ENV_METAINFO_PATH_TEMPLATE) {
            let trimmed = val.trim();
            if !trimmed.is_empty() {
                self.metainfo_path_template = trimmed.to_string();
            }
        }
        if let Ok(val) = std::env::var(ENV_HEADERS) {
            for (k, v) in parse_headers_str(&val)? {
                upsert_header(&mut self.headers, k, v);
            }
        }
        if let Ok(val) = std::env::var(ENV_FIELDS) {
            let trimmed = val.trim();
            if !trimmed.is_empty() {
                self.fields_path = Some(PathBuf::from(trimmed));
            }
        }
        if let Ok(val) = std::env::var(ENV_DATA_FILE) {
            let trimmed = val.trim();
            if !trimmed.is_empty() {
                self.data_file = Some(PathBuf::from(trimmed));
            }
        }
        if let Ok(val) = std::env::var(ENV_TIMEOUT) {
            let trimmed = val.trim();
            if !trimmed.is_empty() {
                self.timeout_secs = trimmed.parse().map_err(|err| {
                    OtScreenerError::Config(format!("invalid {ENV_TIMEOUT} '{trimmed}': {err}"))
                })?;
            }
        }
        if let Ok(val) = std::env::var(ENV_CACHE_DIR) {
            let trimmed = val.trim();
            if !trimmed.is_empty() {
                self.cache_dir = Some(PathBuf::from(trimmed));
            }
        }
        if let Ok(val) = std::env::var(ENV_CACHE_TTL) {
            let trimmed = val.trim();
            if !trimmed.is_empty() {
                self.cache_ttl_secs = trimmed.parse().map_err(|err| {
                    OtScreenerError::Config(format!("invalid {ENV_CACHE_TTL} '{trimmed}': {err}"))
                })?;
            }
        }
        if let Ok(val) = std::env::var(ENV_NEWS_ENDPOINT) {
            let trimmed = val.trim();
            if !trimmed.is_empty() {
                self.news_endpoint = Some(trimmed.to_string());
            }
        }
        if let Ok(val) = std::env::var(ENV_ARTICLE_BASE_URL) {
            let trimmed = val.trim();
            if !trimmed.is_empty() {
                self.article_base_url = Some(trimmed.to_string());
            }
        }
        if let Ok(val) = std::env::var(ENV_HISTORY_FILE) {
            let trimmed = val.trim();
            if !trimmed.is_empty() {
                self.history_file = Some(PathBuf::from(trimmed));
            }
        }
        #[cfg(feature = "webhook")]
        self.webhook.apply_env()?;
        Ok(())
    }

    /// Applies explicit overrides (for example, CLI flags).
    pub fn apply_overrides(&mut self, overrides: ConfigOverrides) {
        if let Some(ep) = overrides.endpoint.filter(|s| !s.trim().is_empty()) {
            self.endpoint = Some(ep.trim().to_string());
        }
        if let Some(tpl) = overrides.path_template.filter(|s| !s.trim().is_empty()) {
            self.path_template = tpl.trim().to_string();
        }
        if let Some(tpl) = overrides
            .metainfo_path_template
            .filter(|s| !s.trim().is_empty())
        {
            self.metainfo_path_template = tpl.trim().to_string();
        }
        for (k, v) in overrides.headers {
            upsert_header(&mut self.headers, k, v);
        }
        if let Some(fp) = overrides.fields_path {
            self.fields_path = Some(fp);
        }
        if let Some(df) = overrides.data_file {
            self.data_file = Some(df);
        }
        if let Some(t) = overrides.timeout_secs {
            self.timeout_secs = t;
        }
        if let Some(dir) = overrides.cache_dir {
            self.cache_dir = Some(dir);
        }
        if let Some(ttl) = overrides.cache_ttl_secs {
            self.cache_ttl_secs = ttl;
        }
        if let Some(ep) = overrides.news_endpoint.filter(|s| !s.trim().is_empty()) {
            self.news_endpoint = Some(ep.trim().to_string());
        }
        if let Some(base) = overrides.article_base_url.filter(|s| !s.trim().is_empty()) {
            self.article_base_url = Some(base.trim().to_string());
        }
        if let Some(hf) = overrides.history_file {
            self.history_file = Some(hf);
        }
    }

    /// Loads configuration from `ot-screener.toml` (if found) and overlays environment variables.
    ///
    /// # Errors
    ///
    /// Propagates file, TOML, or environment variable parse errors.
    pub fn load() -> Result<Self> {
        let mut cfg = match Self::find_config_file() {
            Some(path) => Self::from_file(&path)?,
            None => Self::default(),
        };
        cfg.apply_env()?;
        Ok(cfg)
    }
}

/// Loads `.env` from the current working directory without overriding existing environment variables.
///
/// A missing file is ignored. Call this at process startup, before starting other threads.
///
/// # Errors
///
/// Returns an error if an existing `.env` cannot be read or parsed. The error does not
/// include the file contents.
#[cfg(feature = "webhook")]
pub fn load_dotenv() -> Result<()> {
    let path = std::env::current_dir()?.join(".env");
    load_dotenv_from(&path)
}

#[cfg(feature = "webhook")]
fn load_dotenv_from(path: &Path) -> Result<()> {
    match dotenvy::from_path(path) {
        Ok(()) => Ok(()),
        Err(e) if e.not_found() => Ok(()),
        Err(_) => Err(OtScreenerError::Config(
            "could not read or parse .env in the current working directory".to_string(),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_headers_semicolon_separated() {
        let parsed = parse_headers_str(
            "Origin: https://example.com; Referer: https://example.com/ ; ; X-Key: abc",
        )
        .expect("headers");
        assert_eq!(
            parsed,
            vec![
                ("Origin".into(), "https://example.com".into()),
                ("Referer".into(), "https://example.com/".into()),
                ("X-Key".into(), "abc".into()),
            ]
        );
    }

    #[test]
    fn parse_header_rejects_missing_colon() {
        assert!(parse_header_pair("NoColonHere").is_err());
        assert!(parse_header_pair(": value").is_err());
    }

    #[test]
    fn parse_toml_config() {
        let toml = r#"
# comment
endpoint = "https://scanner.example.com"
path_template = "{endpoint}/v1/{market}/scan"
metainfo_path_template = "{endpoint}/v1/{market}/metainfo"
timeout_secs = 15
fields_path = "./catalog.json"
cache_dir = "/opt2/ot-screener/.cache-ot"
cache_ttl_secs = 3600
news_endpoint = "https://news.example.com/v2/news"
article_base_url = "https://www.example.com"
history_file = "/opt2/ot-screener/.ot-screener-history"

[headers]
Origin = "https://example.com"
"X-Custom-Token" = "tok#123" # inline comment
"#;
        let cfg = ScreenerConfig::from_toml_str(toml).expect("parse toml");
        assert_eq!(cfg.endpoint.as_deref(), Some("https://scanner.example.com"));
        assert_eq!(cfg.path_template, "{endpoint}/v1/{market}/scan");
        assert_eq!(
            cfg.metainfo_path_template,
            "{endpoint}/v1/{market}/metainfo"
        );
        assert_eq!(cfg.timeout_secs, 15);
        assert_eq!(cfg.fields_path, Some(PathBuf::from("./catalog.json")));
        assert_eq!(
            cfg.cache_dir,
            Some(PathBuf::from("/opt2/ot-screener/.cache-ot"))
        );
        assert_eq!(cfg.cache_ttl_secs, 3600);
        assert_eq!(
            cfg.news_endpoint.as_deref(),
            Some("https://news.example.com/v2/news")
        );
        assert_eq!(
            cfg.article_base_url.as_deref(),
            Some("https://www.example.com")
        );
        assert_eq!(
            cfg.history_file,
            Some(PathBuf::from("/opt2/ot-screener/.ot-screener-history"))
        );
        assert_eq!(
            cfg.resolve_metainfo_url("crypto").unwrap(),
            "https://scanner.example.com/v1/crypto/metainfo"
        );
        assert_eq!(
            cfg.headers,
            vec![
                ("Origin".into(), "https://example.com".into()),
                ("X-Custom-Token".into(), "tok#123".into()),
            ]
        );
    }

    #[test]
    fn overrides_replace_headers_case_insensitively() {
        let mut cfg = ScreenerConfig::default();
        cfg.headers
            .push(("Origin".into(), "https://a.example".into()));
        cfg.apply_overrides(ConfigOverrides {
            endpoint: Some("https://b.example".into()),
            headers: vec![("origin".into(), "https://b.example".into())],
            ..ConfigOverrides::default()
        });
        assert_eq!(cfg.endpoint.as_deref(), Some("https://b.example"));
        assert_eq!(cfg.headers.len(), 1);
        assert_eq!(cfg.headers[0].1, "https://b.example");
    }
}
