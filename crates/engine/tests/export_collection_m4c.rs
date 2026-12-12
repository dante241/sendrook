//! Collections and folders exported to HAR and OpenAPI through the engine: inherited
//! headers, auth and variables folded in, sensitive literals masked; Postman unchanged.
//!
//! Clause map:
//! - `har_folds_masked_collection_header_and_inherited_auth` → AC-09.c
//! - `har_masks_example_set_cookie` → AC-09.d
//! - `openapi_collection_header_is_a_masked_parameter` → AC-10.l
//! - `export_format_ids_and_result_shapes` → AC-11.a
//! - `no_secret_literal_reaches_har_or_openapi`, `every_masked_spot_has_its_own_warning`,
//!   `folder_header_masked_for_har_not_postman` → AC-11.b (+ D35)
//! - `folder_to_har_folds_ancestor_header_and_auth`,
//!   `folder_to_openapi_folds_collection_variables`, `postman_exports_as_before_m4c` → AC-11.c
//!   (Postman bytes + warnings vs. fixtures captured from the pre-T7 engine; also AC-11.e, D35)
//! - `masked_or_templated_values_are_kept`, `inner_folder_variable_wins_by_key` → contract (D33)
//! - `dropped_fields_name_their_format` → AC-11.d
//! - `export_to_file_and_unwritable_path` → AC-11.f
//! - AC-11.e: also the existing export suites and Postman goldens, run unchanged

mod export_collection_m4c_support;

use ExportFormat::{Har, Openapi3, Postman};
use export_collection_m4c_support as s;
use sendrook_model::{Diagnostic, ExportFormat, ExportSaved, Exported, Scripts};
use serde_json::{Value, json};

const LIST: &str = "{{baseUrl}}/users?page=1";

#[tokio::test]
async fn har_folds_masked_collection_header_and_inherited_auth() {
    let har = s::cv().await.har("CV API").await;
    let query = json!([{"name": "page", "value": "1"}]);
    assert_eq!(s::entry(&har, LIST)["request"]["queryString"], query);
    assert_eq!(s::request_header(&har, LIST, "X-Api-Key"), Some("***"));
    assert_eq!(s::request_header(&har, LIST, "X-Team"), Some("core"));
    let auth = s::request_header(&har, LIST, "Authorization");
    assert_eq!(auth, Some("Bearer {{token}}"));
}

#[tokio::test]
async fn har_masks_example_set_cookie() {
    let har = s::cv().await.har("CV API").await;
    let set_cookie = s::header(s::entry(&har, LIST), "response", "Set-Cookie");
    assert_eq!(set_cookie, Some("***"));
}

#[tokio::test]
async fn openapi_collection_header_is_a_masked_parameter() {
    let cv = s::cv().await;
    let doc = cv.openapi("CV API").await;
    let key = s::users_get_parameter(&doc, "X-Api-Key", "header");
    assert_eq!(key["example"], "***");
    let without = s::cv_with(s::no_collection_header).await;
    let fewer = without.masked("CV API", Openapi3).await.len();
    assert!(cv.masked("CV API", Openapi3).await.len() > fewer);
}

#[test]
fn export_format_ids_and_result_shapes() {
    let ids: Vec<Value> = [Postman, Har, Openapi3]
        .iter()
        .map(|f| serde_json::to_value(f).unwrap())
        .collect();
    assert_eq!(ids, [json!("postman"), json!("har"), json!("openapi3")]);
    let (text, warnings) = ("t".into(), vec![]);
    let exported = serde_json::to_value(Exported { text, warnings }).unwrap();
    assert_eq!(exported, json!({"text": "t", "warnings": []}));
    let (path, bytes, warnings) = ("/p".into(), 1, vec![]);
    let saved = serde_json::to_value(ExportSaved {
        path,
        bytes,
        warnings,
    })
    .unwrap();
    assert_eq!(saved, json!({"path": "/p", "bytes": 1, "warnings": []}));
}

#[tokio::test]
async fn no_secret_literal_reaches_har_or_openapi() {
    let cv = s::cv().await;
    for format in [Har, Openapi3] {
        let text = cv.export("CV API", format).await.text;
        for secret in ["live-abc123", "hunter2", "s3cr3t", s::TOKEN_VALUE] {
            assert!(!text.contains(secret), "{format:?} leaks {secret}");
        }
    }
}

/// Each masked spot has its own warning: taking the spot away takes warnings away.
#[tokio::test]
async fn every_masked_spot_has_its_own_warning() {
    let full = s::cv().await;
    for (spot, take_away, formats) in s::masked_spots() {
        let without = s::cv_with(take_away).await;
        for &format in formats {
            let masked = full.masked("CV API", format).await;
            assert!(masked.iter().all(|l| !l.is_empty()), "{masked:?}");
            let fewer = without.masked("CV API", format).await;
            assert!(fewer.len() < masked.len(), "{spot} {format:?}: {masked:?}");
        }
    }
}

/// Postman leaves folder headers out, so masks nothing more for them (D35); HAR masks them.
#[tokio::test]
async fn folder_header_masked_for_har_not_postman() {
    let plain = s::cv().await;
    let cookie = s::cv_with(|c, _| s::users_header(c, "Cookie", "sid=f-live-7")).await;
    let postman = cookie.masked("CV API", Postman).await;
    assert_eq!(postman, plain.masked("CV API", Postman).await);
    let har = cookie.export("CV API", Har).await;
    assert!(!har.text.contains("f-live-7"), "{}", har.text);
    let doc = s::json(&har.text);
    assert_eq!(s::request_header(&doc, LIST, "Cookie"), Some("***"));
    let more = s::masked_locations(&har.warnings).len();
    assert!(more > plain.masked("CV API", Har).await.len());
}

#[tokio::test]
async fn folder_to_har_folds_ancestor_header_and_auth() {
    let har = s::cv().await.har("Auth").await;
    let entries = har["log"]["entries"].as_array().expect("log.entries");
    assert_eq!(entries.len(), 3, "{har}");
    let key = |e: &Value| s::header(e, "request", "X-Api-Key") == Some("***");
    assert!(entries.iter().all(key), "{har}");
    let upload = s::request_header(&har, "{{baseUrl}}/upload", "Authorization");
    assert_eq!(upload, Some("Bearer {{token}}"));
}

#[tokio::test]
async fn folder_to_openapi_folds_collection_variables() {
    let cv = s::cv().await;
    let doc = cv.openapi("Auth").await;
    let base = &doc["servers"][0]["variables"]["baseUrl"]["default"];
    assert_eq!(base, "http://127.0.0.1:3000");
    let text = cv.export("Auth", Openapi3).await.text;
    assert!(!text.contains(s::TOKEN_VALUE), "{text}");
}

#[tokio::test]
async fn postman_exports_as_before_m4c() {
    let cv = s::cv().await;
    for (name, text, warnings) in s::POSTMAN_BEFORE {
        let out = cv.export(name, Postman).await;
        assert_eq!(out.text, text, "{name}");
        let before: Vec<Diagnostic> = serde_json::from_str(warnings).unwrap();
        assert_eq!(out.warnings, before, "{name}");
    }
}

#[tokio::test]
async fn masked_or_templated_values_are_kept() {
    let plain = s::cv_with(s::no_collection_header).await;
    let kept = s::cv_with(|c, _| {
        c.headers = vec![s::kv("X-Api-Key", "{{apiKey}}")];
        s::users_header(c, "Cookie", "sid=***");
    })
    .await;
    let har = kept.har("CV API").await;
    let key = s::request_header(&har, LIST, "X-Api-Key");
    assert_eq!(key, Some("{{apiKey}}"));
    assert_eq!(s::request_header(&har, LIST, "Cookie"), Some("sid=***"));
    for format in [Har, Openapi3] {
        let masked = kept.masked("CV API", format).await;
        assert_eq!(masked, plain.masked("CV API", format).await, "{format:?}");
    }
}

#[tokio::test]
async fn inner_folder_variable_wins_by_key() {
    let doc = s::cv_with(s::auth_base_url).await.openapi("Auth").await;
    let base = &doc["servers"][0]["variables"]["baseUrl"]["default"];
    assert_eq!(base, "http://auth.local");
}

#[tokio::test]
async fn dropped_fields_name_their_format() {
    let cv = s::cv_with(|c, _| {
        let ping = s::request_mut(&mut c.items, "Ping");
        ping.scripts = Scripts {
            post_response: "pm.test('ok')".into(),
            ..Scripts::default()
        };
    })
    .await;
    for (format, id) in [(Har, "har"), (Postman, "postman")] {
        let out = cv.export("CV API", format).await;
        let dropped = s::with_code(&out.warnings, "export.field_dropped");
        assert!(!dropped.is_empty(), "{format:?}: {:?}", out.warnings);
        let named = |w: &&Diagnostic| {
            w.args.get("format").map(String::as_str) == Some(id) && w.args.contains_key("location")
        };
        assert!(dropped.iter().all(named), "{dropped:?}");
    }
}

#[tokio::test]
async fn export_to_file_and_unwritable_path() {
    let cv = s::cv().await;
    let (engine, id, path) = (&cv.fx.engine, cv.id("CV API"), cv.fx.path("out.har"));
    let saved = engine.export_items_to(id, Har, path.clone()).await.unwrap();
    assert!(saved.bytes > 0);
    let text = std::fs::read_to_string(&path).unwrap();
    assert_eq!(text.len() as u64, saved.bytes);
    assert_eq!(text, cv.export("CV API", Har).await.text);
    let under_a_file = cv.fx.path("files/a.png").join("out.har");
    let failed = engine.export_items_to(id, Har, under_a_file).await;
    assert_eq!(s::err_code(failed), "export.write");
}
