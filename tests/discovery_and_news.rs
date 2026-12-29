// Copyright 2026 OT Screener contributors
// SPDX-License-Identifier: Apache-2.0

//! Offline tests for automatic field catalog discovery, news/article retrieval,
//! fluent `sort_by` chaining, field-to-field filters, and MCP filter normalization.

use ot_screener::config::ScreenerConfig;
use ot_screener::core::bond::BondScreener;
use ot_screener::core::coin::CoinScreener;
use ot_screener::core::crypto::CryptoScreener;
use ot_screener::core::forex::ForexScreener;
use ot_screener::core::futures::FuturesScreener;
use ot_screener::core::stock::StockScreener;
use ot_screener::field::{
    Asset, DiscoverySource, clear_discovered_markets, discover_fields_for_market,
    reset_catalog_to_builtin, resolve_field,
};
use ot_screener::filter::{Filter, FilterOperator};
use ot_screener::news::NewsClient;
use serde_json::json;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

async fn spawn_mock_http(
    handler: impl Fn(String) -> (u16, &'static str, String) + Send + Sync + 'static,
) -> (String, tokio::task::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("local_addr");
    let handler = Arc::new(handler);
    let handle = tokio::spawn(async move {
        loop {
            let Ok((mut socket, _)) = listener.accept().await else {
                break;
            };
            let h = Arc::clone(&handler);
            tokio::spawn(async move {
                let mut buf = vec![0u8; 8192];
                let n = socket.read(&mut buf).await.unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]).to_string();
                let (status, content_type, body) = h(req);
                let resp = format!(
                    "HTTP/1.1 {status} OK\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = socket.write_all(resp.as_bytes()).await;
            });
        }
    });
    (format!("http://{addr}"), handle)
}

#[tokio::test]
async fn metainfo_discovery_fetches_caches_and_refreshes() {
    let hits = Arc::new(AtomicUsize::new(0));
    let hits_clone = Arc::clone(&hits);
    let (base_url, handle) = spawn_mock_http(move |req| {
        if req.starts_with("POST /crypto/metainfo ") {
            hits_clone.fetch_add(1, Ordering::SeqCst);
            let payload = json!({
                "financial_currency": "USD",
                "fields": [
                    { "n": "RSI", "t": "number", "r": null },
                    { "n": "centralization", "t": "text", "r": ["cex", "dex"] },
                    { "n": "24h_close_change|5", "t": "percent", "r": null }
                ]
            });
            (200, "application/json", payload.to_string())
        } else {
            (404, "text/plain", "not found".to_string())
        }
    })
    .await;

    let cache_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target-step1")
        .join(format!("test-cache-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&cache_dir);

    reset_catalog_to_builtin();
    clear_discovered_markets();

    let cfg = ScreenerConfig {
        endpoint: Some(base_url),
        cache_dir: Some(cache_dir.clone()),
        cache_ttl_secs: 3600,
        ..ScreenerConfig::default()
    };

    // 1. First call fetches over HTTP and writes cache.
    let r1 = discover_fields_for_market(&cfg, Asset::Crypto, None, false)
        .await
        .expect("network discovery");
    assert_eq!(r1.source, DiscoverySource::Network);
    assert_eq!(r1.total_fields, 3);
    assert!(r1.added_fields >= 2);
    assert_eq!(hits.load(Ordering::SeqCst), 1);

    // Discovered fields are resolvable with derived labels & allowed_values.
    let (_, cent) = resolve_field(Asset::Crypto, "centralization").expect("centralization field");
    assert_eq!(cent.label, "Centralization");
    assert_eq!(cent.allowed_values, Some(json!(["cex", "dex"])));
    // Built-in friendly field still preserved.
    assert!(resolve_field(Asset::Crypto, "PRICE").is_some());

    // 2. Second call after clearing in-process memo loads from disk cache (no HTTP hit).
    clear_discovered_markets();
    reset_catalog_to_builtin();
    let r2 = discover_fields_for_market(&cfg, Asset::Crypto, None, false)
        .await
        .expect("cache discovery");
    assert_eq!(r2.source, DiscoverySource::Cache);
    assert_eq!(r2.total_fields, 3);
    assert_eq!(hits.load(Ordering::SeqCst), 1);

    // 3. Explicit force_refresh bypasses cache and hits network again.
    let r3 = discover_fields_for_market(&cfg, Asset::Crypto, None, true)
        .await
        .expect("force refresh");
    assert_eq!(r3.source, DiscoverySource::Network);
    assert_eq!(hits.load(Ordering::SeqCst), 2);

    // 4. Explicit fields_path skips discovery completely.
    let mut cfg_explicit = cfg.clone();
    cfg_explicit.fields_path = Some(PathBuf::from("custom.json"));
    let r4 = discover_fields_for_market(&cfg_explicit, Asset::Crypto, None, false)
        .await
        .expect("skipped");
    assert_eq!(r4.source, DiscoverySource::Skipped);
    assert_eq!(hits.load(Ordering::SeqCst), 2);

    handle.abort();
    let _ = std::fs::remove_dir_all(&cache_dir);
    reset_catalog_to_builtin();
    clear_discovered_markets();
}

#[tokio::test]
async fn news_and_article_retrieval_against_mock_server() {
    let (base_url, handle) = spawn_mock_http(|req| {
        if req.starts_with("GET /v2/news?") {
            assert!(req.contains("filter=lang%3Aen"));
            assert!(req.contains("filter=symbol%3ANASDAQ%3AAAPL"));
            let body = json!({
                "items": [
                    {
                        "id": "mock:1",
                        "title": "Sample Headline",
                        "published": 1_700_000_000,
                        "urgency": 2,
                        "storyPath": "/news/story-html",
                        "provider": { "name": "MockWire" },
                        "relatedSymbols": [{ "symbol": "NASDAQ:AAPL" }]
                    }
                ]
            });
            (200, "application/json", body.to_string())
        } else if req.starts_with("GET /news/story-html ") {
            (
                200,
                "text/html",
                r#"<html><body><div class="body-xyz"><p>Paragraph one.</p><p>Paragraph two.</p></div></body></html>"#
                    .to_string(),
            )
        } else if req.starts_with("GET /news/story-ast ") {
            (
                200,
                "text/html",
                r#"<script>{"ast_description":{"type":"root","children":[{"type":"p","children":["AST line 1."]},{"type":"p","children":["AST line 2."]}]}}<\/script>"#
                    .to_string(),
            )
        } else {
            (404, "text/plain", "not found".to_string())
        }
    })
    .await;

    let cfg = ScreenerConfig {
        news_endpoint: Some(format!("{base_url}/v2/news")),
        article_base_url: Some(base_url),
        ..ScreenerConfig::default()
    };
    let client = NewsClient::from_config(&cfg).expect("client");

    let items = client
        .get_news(Some("NASDAQ:AAPL"), "en")
        .await
        .expect("get_news");
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].title, "Sample Headline");
    assert_eq!(items[0].published_iso, "2023-11-14T22:13:20Z");
    assert_eq!(items[0].provider.as_deref(), Some("MockWire"));
    assert_eq!(items[0].related_symbols, vec!["NASDAQ:AAPL"]);
    assert_eq!(items[0].story_path.as_deref(), Some("/news/story-html"));

    let html_body = client
        .get_article("/news/story-html")
        .await
        .expect("html article");
    assert_eq!(html_body, "Paragraph one.\n\nParagraph two.");

    let ast_body = client
        .get_article("/news/story-ast")
        .await
        .expect("ast article");
    assert_eq!(ast_body, "AST line 1.\n\nAST line 2.");

    // Missing news_endpoint returns a Config error.
    let unconfigured = NewsClient::from_config(&ScreenerConfig::default()).expect("client");
    assert!(unconfigured.get_news(None, "en").await.is_err());

    handle.abort();
}

#[test]
fn fluent_sort_by_chaining_and_field_to_field_filter() {
    let mut stock = StockScreener::new();
    stock.sort_by("close", false).set_range(0, 5);
    let mut crypto = CryptoScreener::new();
    crypto.sort_by("close", true).set_range(0, 5);
    let mut forex = ForexScreener::new();
    forex.sort_by("close", true).set_range(0, 5);
    let mut bond = BondScreener::new();
    bond.sort_by("close", true).set_range(0, 5);
    let mut futures = FuturesScreener::new();
    futures.sort_by("close", true).set_range(0, 5);
    let mut coin = CoinScreener::new();
    coin.sort_by("close", true).set_range(0, 5);

    // Field-to-field comparison serializes the right-hand field name string.
    let f = Filter::new("close", FilterOperator::Above, [json!("SMA20")]);
    let wire = f.to_json();
    assert_eq!(wire["left"], "close");
    assert_eq!(wire["operation"], "greater");
    assert_eq!(wire["right"], "SMA20");
}

#[cfg(feature = "mcp")]
#[test]
fn mcp_filters_accept_array_object_string_and_double_encoded_string() {
    use ot_screener::mcp::tools::normalize_filters_value;

    let arr = json!([{"field": "close", "op": ">", "value": 100}]);
    let norm_arr = normalize_filters_value(Some(&arr)).unwrap().unwrap();
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&norm_arr).unwrap(),
        arr
    );

    let obj = json!({"field": "close", "op": ">", "value": 100});
    let norm_obj = normalize_filters_value(Some(&obj)).unwrap().unwrap();
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&norm_obj).unwrap(),
        arr
    );

    let s = json!(r#"[{"field": "close", "op": ">", "value": 100}]"#);
    let norm_s = normalize_filters_value(Some(&s)).unwrap().unwrap();
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&norm_s).unwrap(),
        arr
    );

    let double_encoded = json!(serde_json::to_string(&arr.to_string()).unwrap());
    let norm_double = normalize_filters_value(Some(&double_encoded))
        .unwrap()
        .unwrap();
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&norm_double).unwrap(),
        arr
    );

    assert_eq!(normalize_filters_value(None).unwrap(), None);
    assert_eq!(normalize_filters_value(Some(&json!(null))).unwrap(), None);
    assert!(normalize_filters_value(Some(&json!(42))).is_err());
}
