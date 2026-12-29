// Copyright 2026 OT Screener contributors
// SPDX-License-Identifier: Apache-2.0

//! Checks for the default `ot-screener` CLI (no scanner HTTP).

use std::process::Command;

fn ot_screener() -> Command {
    // Cargo does not export `CARGO_BIN_EXE_<name>` when the bin name contains `-`,
    // so locate the binary next to the test executable (target/<profile>/).
    // The test executable lives under target/<profile>/ (deps/ or build/.../out/),
    // so walk up until the directory holding the `ot-screener` binary is found.
    let exe = std::env::current_exe().expect("current test executable");
    let name = format!("ot-screener{}", std::env::consts::EXE_SUFFIX);
    let path = exe
        .ancestors()
        .skip(1)
        .map(|dir| dir.join(&name))
        .find(|candidate| candidate.is_file())
        .unwrap_or_else(|| panic!("ot-screener binary not found above {}", exe.display()));
    Command::new(path)
}

fn stdout_utf8(output: &std::process::Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

#[test]
fn cli_help_lists_scan_and_payload() {
    let out = ot_screener()
        .arg("--help")
        .output()
        .expect("run ot-screener --help");
    assert!(
        out.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );
    let text = stdout_utf8(&out);
    assert!(text.contains("scan"), "{text}");
    assert!(text.contains("payload"), "{text}");
    assert!(text.contains("presets"), "{text}");
}

#[test]
fn cli_payload_crypto_prints_json_columns() {
    let out = ot_screener()
        .args(["payload", "crypto", "--limit", "2"])
        .output()
        .expect("run ot-screener payload");
    assert!(
        out.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );
    let text = stdout_utf8(&out);
    let v: serde_json::Value = serde_json::from_str(&text).expect("payload JSON");
    let cols = v
        .get("columns")
        .and_then(|c| c.as_array())
        .expect("columns array");
    assert!(!cols.is_empty(), "expected non-empty columns");
}

#[test]
fn cli_presets_lists_crypto_price() {
    let out = ot_screener()
        .arg("presets")
        .output()
        .expect("run ot-screener presets");
    assert!(
        out.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );
    let text = stdout_utf8(&out);
    assert!(
        text.lines().any(|l| l.trim() == "crypto_price"),
        "missing crypto_price in:\n{text}"
    );
}

#[test]
fn cli_markets_lists_america() {
    let out = ot_screener()
        .arg("markets")
        .output()
        .expect("run ot-screener markets");
    assert!(
        out.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );
    let text = stdout_utf8(&out);
    assert!(text.contains("AMERICA"), "{text}");
}

#[test]
fn cli_sectors_lists_catalog_entries() {
    let out = ot_screener()
        .args(["--fields", "examples/sample_catalog.json", "sectors"])
        .output()
        .expect("run ot-screener sectors");
    assert!(
        out.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );
    let text = stdout_utf8(&out);
    assert!(text.contains("TECHNOLOGY"), "{text}");
    assert!(text.contains("Technology"), "{text}");
}

#[test]
fn cli_fields_search_finds_volume() {
    let out = ot_screener()
        .args(["fields", "volume", "--asset", "stock", "--limit", "5"])
        .output()
        .expect("run ot-screener fields");
    assert!(
        out.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );
    let text = stdout_utf8(&out);
    assert!(
        text.to_ascii_lowercase().contains("volume"),
        "expected volume hit in:\n{text}"
    );
}

#[test]
fn cli_payload_rejects_markets_on_crypto() {
    let out = ot_screener()
        .args(["payload", "crypto", "--markets", "AMERICA"])
        .output()
        .expect("run ot-screener payload crypto --markets");
    assert!(
        !out.status.success(),
        "expected failure when --markets used on crypto"
    );
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.contains("markets") || err.contains("stock"),
        "unexpected stderr:\n{err}"
    );
}

#[test]
fn cli_payload_stock_index_sp500_symbolset() {
    let out = ot_screener()
        .args([
            "payload",
            "stock",
            "--index",
            "SAMPLE;LARGE",
            "--limit",
            "2",
        ])
        .output()
        .expect("run ot-screener payload stock --index");
    assert!(
        out.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v: serde_json::Value = serde_json::from_str(&stdout_utf8(&out)).expect("payload JSON");
    let symbolset = v
        .pointer("/symbols/symbolset")
        .and_then(|s| s.as_array())
        .expect("symbols.symbolset");
    assert!(
        symbolset
            .iter()
            .any(|s| s.as_str() == Some("SYML:SAMPLE;LARGE")),
        "expected SYML:SAMPLE;LARGE in {symbolset:?}"
    );
}

#[test]
fn cli_payload_stock_markets_america() {
    let out = ot_screener()
        .args(["payload", "stock", "--markets", "AMERICA", "--limit", "2"])
        .output()
        .expect("run ot-screener payload stock --markets");
    assert!(
        out.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v: serde_json::Value = serde_json::from_str(&stdout_utf8(&out)).expect("payload JSON");
    assert_eq!(v["markets"], serde_json::json!(["america"]));
}

fn payload_filters(payload: &serde_json::Value) -> &[serde_json::Value] {
    payload["filter"]
        .as_array()
        .expect("filter array")
        .as_slice()
}

fn has_close_above_100(filters: &[serde_json::Value]) -> bool {
    filters.iter().any(|f| {
        f["left"] == "close" && f["operation"] == "greater" && f["right"].as_f64() == Some(100.0)
    })
}

#[test]
fn cli_payload_filter_token_close_above_100() {
    let out = ot_screener()
        .args([
            "payload",
            "stock",
            "--filter",
            "close:greater:100",
            "--limit",
            "2",
        ])
        .output()
        .expect("run ot-screener payload --filter");
    assert!(
        out.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v: serde_json::Value = serde_json::from_str(&stdout_utf8(&out)).expect("payload JSON");
    assert!(has_close_above_100(payload_filters(&v)));
}

#[test]
fn cli_payload_filters_json_close_above_100() {
    let out = ot_screener()
        .args([
            "payload",
            "stock",
            "--filters",
            r#"[{"field":"close","op":">","value":100}]"#,
            "--limit",
            "2",
        ])
        .output()
        .expect("run ot-screener payload --filters");
    assert!(
        out.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v: serde_json::Value = serde_json::from_str(&stdout_utf8(&out)).expect("payload JSON");
    assert!(has_close_above_100(payload_filters(&v)));
}

#[test]
fn cli_payload_sort_by_volume_desc() {
    let out = ot_screener()
        .args(["payload", "stock", "--sort-by", "volume", "--limit", "2"])
        .output()
        .expect("run ot-screener payload --sort-by");
    assert!(
        out.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v: serde_json::Value = serde_json::from_str(&stdout_utf8(&out)).expect("payload JSON");
    assert_eq!(v["sort"]["sortBy"], "volume");
    assert_eq!(v["sort"]["sortOrder"], "desc");
}

#[test]
fn cli_payload_stock_filters_markets_and_index() {
    let out = ot_screener()
        .args([
            "payload",
            "stock",
            "--filter",
            "close:greater:100",
            "--markets",
            "AMERICA",
            "--index",
            "SAMPLE;LARGE",
            "--limit",
            "2",
        ])
        .output()
        .expect("run ot-screener payload stock filters+markets+index");
    assert!(
        out.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v: serde_json::Value = serde_json::from_str(&stdout_utf8(&out)).expect("payload JSON");
    assert!(has_close_above_100(payload_filters(&v)));
    assert_eq!(v["markets"], serde_json::json!(["america"]));
    let symbolset = v
        .pointer("/symbols/symbolset")
        .and_then(|s| s.as_array())
        .expect("symbols.symbolset");
    assert!(
        symbolset
            .iter()
            .any(|s| s.as_str() == Some("SYML:SAMPLE;LARGE")),
        "expected SYML:SAMPLE;LARGE in {symbolset:?}"
    );
}

#[test]
fn cli_scan_with_data_file_runs_offline() {
    let out = ot_screener()
        .args([
            "--data-file",
            "tests/fixtures/sample_crypto.json",
            "scan",
            "crypto",
            "--preset",
            "crypto_price",
            "--limit",
            "2",
            "--json",
        ])
        .output()
        .expect("run ot-screener scan --data-file");
    assert!(
        out.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );
    let rows: Vec<serde_json::Value> = serde_json::from_str(&stdout_utf8(&out)).expect("JSON rows");
    assert_eq!(rows.len(), 2);
}

#[test]
fn cli_scan_without_endpoint_returns_clear_config_error() {
    let isolated_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    let out = ot_screener()
        .current_dir(&isolated_dir)
        .env("HOME", &isolated_dir)
        .env("XDG_CONFIG_HOME", &isolated_dir)
        .env_remove("OT_SCREENER_ENDPOINT")
        .env_remove("OT_SCREENER_DATA_FILE")
        .args(["scan", "crypto", "--limit", "1"])
        .output()
        .expect("run ot-screener scan without endpoint");
    assert!(!out.status.success(), "expected failure without endpoint");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("OT_SCREENER_ENDPOINT"),
        "expected helpful config error, got: {stderr}"
    );
}
