// Copyright 2026 OT Screener contributors
// SPDX-License-Identifier: Apache-2.0

//! Offline integration tests for pluggable `DataSource` implementations
//! (`FileSource` + `HttpSource` against a local mock HTTP server) and runtime field catalogs.

use std::sync::Arc;

use ot_screener::config::{ConfigOverrides, ScreenerConfig};
use ot_screener::core::Screener;
use ot_screener::field::{Asset, FieldCatalog, FieldDef};
use ot_screener::filter::{FieldCondition, FilterOperator};
use ot_screener::source::{FileSource, HttpSource};
use serde_json::json;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

async fn spawn_mock_scanner(
    status_line: &'static str,
    response_body: String,
) -> (String, tokio::task::JoinHandle<String>) {
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind loopback");
    let addr = listener.local_addr().expect("local addr");
    let endpoint = format!("http://{addr}");

    let handle = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.expect("accept");
        let mut buf = vec![0u8; 8192];
        let n = socket.read(&mut buf).await.expect("read request");
        let raw_req = String::from_utf8_lossy(&buf[..n]).to_string();

        let resp = format!(
            "{status_line}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            response_body.len(),
            response_body
        );
        socket.write_all(resp.as_bytes()).await.expect("write resp");
        raw_req
    });

    (endpoint, handle)
}

#[tokio::test]
async fn http_source_posts_to_mock_server_with_custom_headers() {
    let body = json!({
        "totalCount": 1,
        "data": [
            { "s": "EXA:BTCUSD", "d": ["BTCUSD", "Bitcoin", 94250.5] }
        ]
    })
    .to_string();

    let (endpoint, req_handle) = spawn_mock_scanner("HTTP/1.1 200 OK", body).await;

    let mut cfg = ScreenerConfig::default();
    cfg.apply_overrides(ConfigOverrides {
        endpoint: Some(endpoint),
        headers: vec![
            ("Origin".into(), "https://example.com".into()),
            ("X-Custom-Auth".into(), "token-123".into()),
        ],
        ..ConfigOverrides::default()
    });
    let source = HttpSource::from_config(&cfg).expect("http source");

    let mut screener = Screener::new("crypto");
    screener
        .set_source(Arc::new(source))
        .select([
            FieldDef::new("Name", "name"),
            FieldDef::new("Description", "description"),
            FieldDef::new("Price", "close"),
        ])
        .set_range(0, 5);

    let rows = screener.get().await.expect("mock scan");
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].symbol, "EXA:BTCUSD");
    assert_eq!(rows[0].data["Price"], json!(94250.5));

    let raw_req = req_handle.await.expect("server join");
    assert!(
        raw_req.starts_with("POST /crypto/scan HTTP/1.1"),
        "{raw_req}"
    );
    let lower = raw_req.to_ascii_lowercase();
    assert!(lower.contains("origin: https://example.com"), "{raw_req}");
    assert!(lower.contains("x-custom-auth: token-123"), "{raw_req}");
}

#[tokio::test]
async fn http_source_propagates_non_2xx_status() {
    let (endpoint, _handle) =
        spawn_mock_scanner("HTTP/1.1 403 Forbidden", r#"{"error":"denied"}"#.into()).await;

    let source = HttpSource::new(endpoint).expect("source");
    let mut screener = Screener::new("crypto");
    screener.select([FieldDef::new("Name", "name")]);

    let err = screener.get_with(&source).await.expect_err("403 must fail");
    assert!(
        matches!(
            err,
            ot_screener::OtScreenerError::HttpStatus { status: 403, .. }
        ),
        "unexpected error: {err:?}"
    );
}

#[tokio::test]
async fn file_source_reads_crypto_json_fixture() {
    let source = FileSource::from_file("tests/fixtures/sample_crypto.json").expect("fixture");
    let mut screener = Screener::new("crypto");
    screener
        .select([
            FieldDef::new("Name", "name"),
            FieldDef::new("Price", "close"),
        ])
        .where_condition(FieldCondition::new(
            "close",
            FilterOperator::Above,
            json!(1000.0),
        ))
        .unwrap()
        .sort_by("close", false)
        .set_range(0, 5);

    let rows = screener.get_with(&source).await.expect("scan");
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].symbol, "EXA:BTCUSD");
    assert_eq!(rows[1].symbol, "EXA:ETHUSD");
}

#[tokio::test]
async fn file_source_reads_stocks_csv_fixture() {
    let source = FileSource::from_file("tests/fixtures/sample_stocks.csv").expect("csv fixture");
    let mut screener = Screener::new("global");
    screener
        .select([
            FieldDef::new("Name", "name"),
            FieldDef::new("Price", "close"),
            FieldDef::new("Sector", "sector"),
        ])
        .set_markets(["america"])
        .where_condition(FieldCondition::new(
            "sector",
            FilterOperator::Equal,
            json!("Technology"),
        ))
        .unwrap()
        .sort_by("close", false);

    let rows = screener.get_with(&source).await.expect("scan");
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].symbol, "EXA:NOVA");
    assert_eq!(rows[1].symbol, "EXA:ACME");
}

#[test]
fn sample_catalog_json_loads_cleanly() {
    let cat = FieldCatalog::from_file("examples/sample_catalog.json").expect("catalog");
    let _ = (cat, Asset::Crypto);
}
