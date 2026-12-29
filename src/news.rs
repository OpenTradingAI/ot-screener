// Copyright 2026 OT Screener contributors
// SPDX-License-Identifier: Apache-2.0

//! Generic configurable news headlines and article text retrieval.
//!
//! No default vendor URLs are embedded. Configure `news_endpoint` (`OT_SCREENER_NEWS_ENDPOINT`)
//! and `article_base_url` (`OT_SCREENER_ARTICLE_BASE_URL`) in `ot-screener.toml` or environment
//! variables.

use crate::config::ScreenerConfig;
use crate::core::truncate_http_body;
use crate::error::{OtScreenerError, Result};
use crate::util::{build_request_headers, is_status_code_ok};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::time::Duration;

/// One news headline returned by a compatible JSON news feed.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct NewsItem {
    /// Optional upstream story identifier.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
    /// Headline title.
    pub title: String,
    /// Publication timestamp as Unix epoch seconds (UTC).
    pub published_unix: i64,
    /// Publication timestamp formatted in ISO-8601 UTC (`YYYY-MM-DDTHH:MM:SSZ`).
    pub published_iso: String,
    /// Provider display name, when present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
    /// Related ticker symbols (e.g. `NASDAQ:AAPL`).
    #[serde(default)]
    pub related_symbols: Vec<String>,
    /// Relative or absolute path used to fetch the full article body.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub story_path: Option<String>,
    /// Optional urgency score.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub urgency: Option<i64>,
    /// Optional external canonical link.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
}

/// Generic HTTP client for fetching news headlines and full article text.
#[derive(Debug, Clone)]
pub struct NewsClient {
    news_endpoint: Option<String>,
    article_base_url: Option<String>,
    headers: Vec<(String, String)>,
    client: reqwest::Client,
}

impl NewsClient {
    /// Builds a `NewsClient` from a `ScreenerConfig`.
    ///
    /// # Errors
    ///
    /// Returns `OtScreenerError::Config` if HTTP client construction fails.
    pub fn from_config(config: &ScreenerConfig) -> Result<Self> {
        Self::new(
            config.news_endpoint.clone(),
            config.article_base_url.clone(),
            config.headers.clone(),
            config.timeout_secs,
        )
    }

    /// Builds a `NewsClient` with explicit endpoints, headers, and timeout.
    ///
    /// # Errors
    ///
    /// Returns `OtScreenerError::Config` if HTTP client construction fails.
    pub fn new(
        news_endpoint: Option<String>,
        article_base_url: Option<String>,
        headers: Vec<(String, String)>,
        timeout_secs: u64,
    ) -> Result<Self> {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(timeout_secs.max(1)))
            .build()
            .map_err(|e| OtScreenerError::Config(format!("failed to build HTTP client: {e}")))?;
        Ok(Self {
            news_endpoint: news_endpoint
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty()),
            article_base_url: article_base_url
                .map(|s| s.trim().trim_end_matches('/').to_string())
                .filter(|s| !s.is_empty()),
            headers,
            client,
        })
    }

    /// Fetches news headlines for an optional `symbol` (global news when `None`) and `lang`.
    ///
    /// # Errors
    ///
    /// Returns `OtScreenerError::Config` when `news_endpoint` is not configured, or HTTP/JSON errors.
    pub async fn get_news(&self, symbol: Option<&str>, lang: &str) -> Result<Vec<NewsItem>> {
        let endpoint = self.news_endpoint.as_deref().ok_or_else(|| {
            OtScreenerError::Config(
                "no news endpoint configured; set OT_SCREENER_NEWS_ENDPOINT or news_endpoint in ot-screener.toml"
                    .to_string(),
            )
        })?;

        let lang = if lang.trim().is_empty() {
            "en"
        } else {
            lang.trim()
        };

        let mut query: Vec<(&str, String)> = vec![
            ("filter", format!("lang:{lang}")),
            ("client", "overview".to_string()),
            ("streaming", "false".to_string()),
            ("user_prostatus", "non_pro".to_string()),
        ];
        if let Some(sym) = symbol.map(str::trim).filter(|s| !s.is_empty()) {
            query.push(("filter", format!("symbol:{sym}")));
        }

        let query_str: String = query
            .iter()
            .map(|(k, v)| format!("{}={}", encode_query_part(k), encode_query_part(v)))
            .collect::<Vec<_>>()
            .join("&");
        let sep = if endpoint.contains('?') { '&' } else { '?' };
        let url = format!("{endpoint}{sep}{query_str}");

        let headers = build_request_headers(&self.headers)?;
        let resp = self.client.get(&url).headers(headers).send().await?;
        let status = resp.status().as_u16();
        let body = resp.text().await?;
        if !is_status_code_ok(status) {
            return Err(OtScreenerError::HttpStatus {
                status,
                body: truncate_http_body(body),
            });
        }

        let parsed: Value = serde_json::from_str(&body)?;
        let items = parsed
            .get("items")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();

        let mut out = Vec::with_capacity(items.len());
        for item in items {
            let published_unix = item.get("published").and_then(Value::as_i64).unwrap_or(0);
            let related_symbols = item
                .get("relatedSymbols")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(|s| s.get("symbol").and_then(Value::as_str).map(str::to_string))
                        .collect()
                })
                .unwrap_or_default();
            out.push(NewsItem {
                id: item.get("id").and_then(Value::as_str).map(str::to_string),
                title: item
                    .get("title")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
                published_unix,
                published_iso: unix_to_iso8601(published_unix),
                provider: item
                    .get("provider")
                    .and_then(|p| p.get("name"))
                    .and_then(Value::as_str)
                    .map(str::to_string),
                related_symbols,
                story_path: item
                    .get("storyPath")
                    .and_then(Value::as_str)
                    .map(str::to_string),
                urgency: item.get("urgency").and_then(Value::as_i64),
                link: item.get("link").and_then(Value::as_str).map(str::to_string),
            });
        }
        Ok(out)
    }

    /// Fetches and extracts plain-text article content for `story_path`.
    ///
    /// Accepts either a full `http://` / `https://` URL or a relative path resolved against
    /// `article_base_url`.
    ///
    /// # Errors
    ///
    /// Returns `OtScreenerError::Config` if `story_path` is relative and `article_base_url` is
    /// not configured, or HTTP errors.
    pub async fn get_article(&self, story_path: &str) -> Result<String> {
        let trimmed = story_path.trim();
        if trimmed.is_empty() {
            return Err(OtScreenerError::InvalidRequest(
                "story_path cannot be empty".to_string(),
            ));
        }

        let url = if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
            trimmed.to_string()
        } else {
            let base = self.article_base_url.as_deref().ok_or_else(|| {
                OtScreenerError::Config(
                    "relative story_path requires article_base_url; set OT_SCREENER_ARTICLE_BASE_URL or article_base_url in ot-screener.toml"
                        .to_string(),
                )
            })?;
            if trimmed.starts_with('/') {
                format!("{base}{trimmed}")
            } else {
                format!("{base}/{trimmed}")
            }
        };

        let headers = build_request_headers(&self.headers)?;
        let resp = self.client.get(&url).headers(headers).send().await?;
        let status = resp.status().as_u16();
        let html = resp.text().await?;
        if !is_status_code_ok(status) {
            return Err(OtScreenerError::HttpStatus {
                status,
                body: truncate_http_body(html),
            });
        }

        Ok(extract_article_body(&html))
    }
}

fn encode_query_part(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for b in input.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            _ => {
                use std::fmt::Write as _;
                let _ = write!(out, "%{b:02X}");
            }
        }
    }
    out
}

/// Formats Unix epoch seconds into an ISO-8601 UTC timestamp (`YYYY-MM-DDTHH:MM:SSZ`).
#[must_use]
pub fn unix_to_iso8601(secs: i64) -> String {
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let hour = rem / 3_600;
    let minute = (rem % 3_600) / 60;
    let second = rem % 60;

    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };

    format!("{year:04}-{m:02}-{d:02}T{hour:02}:{minute:02}:{second:02}Z")
}

/// Extracts plain article text from an article HTML page.
///
/// Uses two strategies:
/// 1. Extracts `<p>` paragraphs inside a `class="body-..."` container (requires >= 2 paragraphs).
/// 2. Falls back to an embedded `"ast_description":{...}` JSON AST node tree.
#[must_use]
pub fn extract_article_body(html: &str) -> String {
    if let Some(body) = extract_from_body_div(html) {
        return body;
    }
    extract_from_ast(html)
}

fn extract_from_body_div(html: &str) -> Option<String> {
    let class_idx = html.find(r#"class="body-"#)?;
    let after_class = &html[class_idx..];
    let gt_rel = after_class.find('>')?;
    let mut cursor = &after_class[gt_rel + 1..];

    let mut paragraphs = Vec::new();
    while let Some(p_start) = find_open_p_tag(cursor) {
        let after_p = &cursor[p_start..];
        let Some(open_end) = after_p.find('>') else {
            break;
        };
        let content_start = &after_p[open_end + 1..];
        let Some(close_idx) = find_ascii_case_insensitive(content_start, "</p>") else {
            break;
        };
        let raw_p = &content_start[..close_idx];
        let text = decode_basic_entities(&strip_html_tags(raw_p))
            .trim()
            .to_string();
        if !text.is_empty() {
            paragraphs.push(text);
        }
        cursor = &content_start[close_idx + 4..];
    }

    if paragraphs.len() >= 2 {
        Some(paragraphs.join("\n\n"))
    } else {
        None
    }
}

fn find_open_p_tag(haystack: &str) -> Option<usize> {
    let bytes = haystack.as_bytes();
    let mut i = 0;
    while i + 2 < bytes.len() {
        if bytes[i] == b'<' && (bytes[i + 1] == b'p' || bytes[i + 1] == b'P') {
            let next = bytes[i + 2];
            if next == b'>' || next.is_ascii_whitespace() {
                return Some(i);
            }
        }
        i += 1;
    }
    None
}

fn find_ascii_case_insensitive(haystack: &str, needle: &str) -> Option<usize> {
    let h = haystack.as_bytes();
    let n = needle.as_bytes();
    if n.is_empty() || n.len() > h.len() {
        return None;
    }
    for i in 0..=h.len() - n.len() {
        if h[i..i + n.len()].eq_ignore_ascii_case(n) {
            return Some(i);
        }
    }
    None
}

fn strip_html_tags(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut in_tag = false;
    for ch in input.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out
}

fn decode_basic_entities(input: &str) -> String {
    input
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&#x27;", "'")
        .replace("&nbsp;", " ")
}

fn extract_from_ast(html: &str) -> String {
    let marker = r#""ast_description":{"#;
    let Some(idx) = html.find(marker) else {
        return String::new();
    };
    let start = idx + r#""ast_description":"#.len();
    let slice = &html[start..];
    let max_scan = slice.len().min(64_000);

    let mut depth: i32 = 0;
    let mut in_string = false;
    let mut escaped = false;
    let mut end_idx = None;

    for (i, ch) in slice[..max_scan].char_indices() {
        if in_string {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
            }
            continue;
        }
        match ch {
            '"' => in_string = true,
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    end_idx = Some(i + 1);
                    break;
                }
            }
            _ => {}
        }
    }

    let Some(end) = end_idx else {
        return String::new();
    };
    let Ok(ast) = serde_json::from_str::<Value>(&slice[..end]) else {
        return String::new();
    };
    ast_to_text(&ast).trim().to_string()
}

fn ast_to_text(node: &Value) -> String {
    match node {
        Value::String(s) => s.clone(),
        Value::Object(map) => {
            let children = map
                .get("children")
                .and_then(Value::as_array)
                .map(|arr| arr.iter().map(ast_to_text).collect::<Vec<_>>())
                .unwrap_or_default();
            let node_type = map.get("type").and_then(Value::as_str);
            if node_type == Some("p") {
                let text: String = children.into_iter().filter(|t| !t.is_empty()).collect();
                if text.is_empty() {
                    String::new()
                } else {
                    format!("{text}\n\n")
                }
            } else {
                children.into_iter().filter(|t| !t.is_empty()).collect()
            }
        }
        _ => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_unix_timestamp_iso8601() {
        assert_eq!(unix_to_iso8601(0), "1970-01-01T00:00:00Z");
        assert_eq!(unix_to_iso8601(1_700_000_000), "2023-11-14T22:13:20Z");
    }

    #[test]
    fn extracts_article_from_html_body_div() {
        let html = r#"<html><body><div class="body-abc123 main"><p>First <b>paragraph</b> &amp; intro.</p><p>Second paragraph.</p></div></body></html>"#;
        assert_eq!(
            extract_article_body(html),
            "First paragraph & intro.\n\nSecond paragraph."
        );
    }

    #[test]
    fn extracts_article_from_embedded_ast() {
        let html = r#"<script>window.__DATA__={"ast_description":{"type":"root","children":[{"type":"p","children":["Alpha ",{"type":"span","children":["beta."]}]},{"type":"p","children":["Gamma."]}]}};</script>"#;
        assert_eq!(extract_article_body(html), "Alpha beta.\n\nGamma.");
    }
}
