//! `sendrook send --format json` (AC-20.a–f, AC-20.h, AC-20.j, AC-20.k).

use std::fs;

use serde_json::Value;

use super::support::*;

fn keys(v: &Value) -> Vec<String> {
    v.as_object().unwrap().keys().cloned().collect()
}

fn send_json(fx: &Shop, rel: &str) -> (std::process::Output, Value) {
    let out = fx.send(&[&fx.path(rel), "--format", "json"]);
    let doc = json_out(&out);
    (out, doc)
}

#[test]
fn ac20_a_document_of_a_completed_send() {
    let fx = Shop::new();
    let (out, doc) = send_json(&fx, PING);
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr(&out));
    assert_eq!(doc["schema"], "sendrook.send/1");
    assert_eq!(doc["request"]["name"], "Ping");
    assert_eq!(doc["response"]["status"], 200);
    assert_eq!(
        doc["response"]["body"],
        serde_json::json!({"encoding": "utf8", "text": "ok"})
    );
    assert_eq!(doc["cancelled"], false);
    assert!(doc["error"].is_null());
}

#[test]
fn ac20_b_headers_timing_size_version() {
    let fx = Shop::new();
    let (_, doc) = send_json(&fx, PING);
    let response = &doc["response"];
    let headers = response["headers"].as_array().unwrap();
    assert!(!headers.is_empty());
    for h in headers {
        assert_eq!(keys(h), ["name", "value"], "{h}");
    }
    assert_eq!(
        keys(&response["timing"]),
        ["dns", "connect", "tls", "ttfb", "download", "total"]
    );
    assert_eq!(keys(&response["size"]), ["headers", "wire", "body"]);
    assert_eq!(response["version"], "HTTP/1.1");
}

#[test]
fn ac20_c_test_results() {
    let fx = Shop::new();
    let (_, doc) = send_json(&fx, PING);
    let test = &doc["tests"][0];
    assert_eq!(test["name"], "ping < ok & \"fast\"");
    assert_eq!(test["passed"], true);
    assert!(test["error"].is_null());
    assert_eq!(test["source"], "script");
    assert!(test["owner"].is_string(), "{test}");
    assert!(test["elapsed_us"].is_u64(), "{test}");
}

#[test]
fn ac20_d_binary_body_is_base64() {
    let fx = Shop::new();
    let (_, doc) = send_json(&fx, BINARY);
    assert_eq!(
        doc["response"]["body"],
        serde_json::json!({"encoding": "base64", "text": "AP8="})
    );
}

#[test]
fn ac20_e_engine_error_exits_1() {
    let fx = Shop::new();
    let (out, doc) = send_json(&fx, DOWN);
    assert_eq!(out.status.code(), Some(1), "stderr: {}", stderr(&out));
    assert!(doc["response"].is_null());
    let code = doc["error"]["code"].as_str().unwrap();
    assert!(code.starts_with("http."), "{code}");
    assert!(!doc["error"]["message"].as_str().unwrap().is_empty());
}

#[test]
fn ac20_f_human_format_prints_the_raw_body() {
    let fx = Shop::new();
    let out = fx.send(&[&fx.path(PING)]);
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr(&out));
    assert_eq!(stdout(&out).trim_end(), "ok");
}

#[test]
fn ac20_h_plain_token_logs_and_warnings() {
    let fx = Shop::new();
    let (_, doc) = send_json(&fx, GET_CUSTOMER);
    let token = doc["sent"]["headers"]
        .as_array()
        .unwrap()
        .iter()
        .find(|h| h["name"].as_str().unwrap().eq_ignore_ascii_case("x-token"))
        .expect("no x-token")["value"]
        .clone();
    assert_eq!(token, "t-plain");
    assert_eq!(doc["script_logs"][0]["text"], "token t-plain");
    let warnings = doc["warnings"].as_array().unwrap();
    for w in warnings {
        assert!(w["code"].is_string() && w["message"].is_string(), "{w}");
    }
}

#[test]
fn ac20_j_spilled_body_is_read_and_deleted() {
    let fx = Shop::new();
    let mut binary = binary_request();
    binary.settings.spill_bytes = Some(1);
    fx.write_request(BINARY, &binary);
    let tmp = tempfile::tempdir().unwrap();
    let out = fx
        .sendrook()
        .env("TMPDIR", tmp.path())
        .args([
            "send",
            &fx.path(BINARY),
            "--format",
            "json",
            "--env",
            "Staging",
        ])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr(&out));
    assert_eq!(
        json_out(&out)["response"]["body"],
        serde_json::json!({"encoding": "base64", "text": "AP8="})
    );
    let left: Vec<String> = fs::read_dir(tmp.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with("sendrook-"))
        .collect();
    assert!(left.is_empty(), "{left:?}");
}

#[cfg(unix)]
#[test]
fn ac20_k_interrupted_send_prints_a_cancelled_document() {
    let fx = Shop::new();
    let (out, _) = fx.interrupted(&["send", &fx.path(SLOW_FILE), "--format", "json"]);
    assert_eq!(out.status.code(), Some(130), "stderr: {}", stderr(&out));
    let doc = json_out(&out);
    assert_eq!(doc["cancelled"], true);
    assert!(doc["response"].is_null());
}
