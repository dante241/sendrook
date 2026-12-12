//! Collections as HAR 1.2 (`export::har`).
//!
//! Clause map: AC-09.a log + tree order · AC-09.b per-entry constants · AC-09.c folded
//! headers, query and inherited auth · AC-09.d response from the first example ·
//! AC-09.e path params, no-example response · AC-09.f Basic masked, Digest unsupported ·
//! AC-09.g multipart file without content · AC-09.h JSON body · AC-09.i empty collection ·
//! AC-09.j round trip through `har::parse` · AC-09.k literal Bearer/ApiKey masked ·
//! golden text of `cv_api.yaml`.
//! `ac10_*`: assertions are left out with one `export.assertions_dropped` per request.

mod har_export_support;

use har_export_support as s;
use sendrook_import::export::har::export;
use sendrook_import::har;
use sendrook_model::{AssertOp, AssertTarget, Assertion, Collection, Exported, Extra, Item};
use serde_json::json;

const DROPPED: &str = "export.assertions_dropped";

/// Gives request `name` two assertion rows whose data is easy to spot in the export.
fn add_rows(collection: &mut Collection, name: &str, enabled: bool) {
    fn find<'a>(items: &'a mut [Item], name: &str) -> Option<&'a mut sendrook_model::Request> {
        items.iter_mut().find_map(|i| match i {
            Item::Request(r) if r.name == name => Some(r),
            Item::Request(_) => None,
            Item::Folder(f) => find(&mut f.items, name),
        })
    }
    let row = |target, op, expected: &str| Assertion {
        target,
        op,
        expected: expected.into(),
        enabled,
        extra: Extra::new(),
    };
    let path = "$.sentinel_path".to_owned();
    find(&mut collection.items, name).unwrap().assertions = vec![
        row(AssertTarget::Status, AssertOp::Eq, "299"),
        row(
            AssertTarget::JsonPath { path },
            AssertOp::Contains,
            "sentinel-value",
        ),
    ];
}

/// Warnings of `export.assertions_dropped` naming `request` like the other warnings.
fn dropped_at(exported: &Exported, request: &str) -> usize {
    s::warnings(exported, DROPPED)
        .iter()
        .filter(|w| {
            let l = w.args.get("location").map_or("", String::as_str);
            l == request || l.starts_with(&format!("{request}."))
        })
        .count()
}

#[test]
fn ac10_b_har_drops_assertions_with_one_warning_per_request() {
    let mut collection = s::collection("cv_api.yaml");
    add_rows(&mut collection, "Get user", true);
    add_rows(&mut collection, "Ping", true);
    let exported = export(&collection, &[]);
    assert!(!exported.text.contains("sentinel"), "{}", exported.text);
    assert!(!exported.text.contains("assertions"), "{}", exported.text);
    assert_eq!(
        s::warnings(&exported, DROPPED).len(),
        2,
        "{:?}",
        exported.warnings
    );
    assert_eq!(dropped_at(&exported, "CV API / Users / Get user"), 1);
    assert_eq!(dropped_at(&exported, "CV API / Ping"), 1);
}

#[test]
fn ac10_c_har_no_assertions_no_warning_and_disabled_rows_still_warn() {
    let (plain, _) = s::plain("cv_api.yaml");
    assert!(
        s::warnings(&plain, DROPPED).is_empty(),
        "{:?}",
        plain.warnings
    );

    let mut collection = s::collection("cv_api.yaml");
    add_rows(&mut collection, "Ping", false);
    let exported = export(&collection, &[]);
    assert!(!exported.text.contains("sentinel"), "{}", exported.text);
    assert_eq!(
        s::warnings(&exported, DROPPED).len(),
        1,
        "{:?}",
        exported.warnings
    );
    assert_eq!(dropped_at(&exported, "CV API / Ping"), 1);
}

#[test]
fn ac_09_a_har_1_2_log_with_one_entry_per_request_in_tree_order() {
    let (_, har) = s::cv_api();
    assert_eq!(har["log"]["version"], "1.2");
    assert_eq!(har["log"]["creator"]["name"], "Sendrook");
    assert_eq!(har["log"]["creator"]["version"], env!("CARGO_PKG_VERSION"));
    let urls: Vec<&str> = s::entries(&har)
        .iter()
        .map(|e| e["request"]["url"].as_str().unwrap())
        .collect();
    let want = [
        "{{baseUrl}}/users?page=1",
        "{{baseUrl}}/users/42",
        "{{baseUrl}}/users",
        "{{baseUrl}}/users",
        "{{baseUrl}}/login",
        "{{baseUrl}}/upload",
        "{{baseUrl}}/legacy",
        "{{baseUrl}}/ping",
    ];
    assert_eq!(urls, want);
    assert_eq!(s::entries(&har)[2]["request"]["method"], "POST");
}

#[test]
fn ac_09_b_every_entry_has_the_fixed_fields() {
    let (_, har) = s::cv_api();
    for e in s::entries(&har) {
        assert_eq!(e["startedDateTime"], "1970-01-01T00:00:00.000Z");
        assert_eq!(e["cache"], json!({}));
        assert_eq!(e["request"]["cookies"], json!([]));
        assert_eq!(e["response"]["cookies"], json!([]));
        assert_eq!(e["request"]["httpVersion"], "HTTP/1.1");
        assert_eq!(e["request"]["headersSize"], -1);
        assert_eq!(e["request"]["bodySize"], -1);
        for phase in ["send", "wait", "receive"] {
            assert!(
                e["timings"][phase].as_f64().is_some_and(|t| t >= 0.0),
                "{e}"
            );
        }
    }
}

#[test]
fn ac_09_c_query_and_headers_folded_from_collection_folder_and_auth() {
    let (_, har) = s::cv_api();
    let request = &s::cv_entry(&har, "List users")["request"];
    assert_eq!(request["url"], "{{baseUrl}}/users?page=1");
    assert_eq!(
        request["queryString"],
        json!([{"name": "page", "value": "1"}])
    );
    let headers = &request["headers"];
    assert_eq!(s::pair(headers, "X-Api-Key"), Some("***"));
    assert_eq!(s::pair(headers, "X-Team"), Some("core"));
    assert_eq!(s::pair(headers, "Authorization"), Some("Bearer {{token}}"));
}

#[test]
fn ac_09_d_response_from_the_first_example() {
    let (_, har) = s::cv_api();
    let response = &s::cv_entry(&har, "List users")["response"];
    assert_eq!(response["status"], 200);
    assert_eq!(response["statusText"], "OK");
    assert_eq!(response["content"]["text"], s::EXAMPLE_BODY);
    assert_eq!(response["content"]["mimeType"], "application/json");
    assert_eq!(s::pair(&response["headers"], "Set-Cookie"), Some("***"));
}

#[test]
fn ac_09_e_path_param_substituted_and_no_example_is_status_0() {
    let (_, har) = s::cv_api();
    let entry = s::cv_entry(&har, "Get user");
    assert_eq!(entry["request"]["url"], "{{baseUrl}}/users/42");
    let empty = json!({"status": 0, "statusText": "", "httpVersion": "HTTP/1.1",
        "headers": [], "cookies": [], "content": {"size": 0, "mimeType": "x-unknown"},
        "redirectURL": ""});
    for (key, want) in empty.as_object().unwrap() {
        assert_eq!(&entry["response"][key], want, "response.{key}");
    }
    assert_eq!(entry["time"], 0);
    assert_eq!(
        entry["timings"],
        json!({"send": 0, "wait": 0, "receive": 0})
    );
}

#[test]
fn ac_09_f_basic_is_masked_and_digest_is_unsupported() {
    let (exported, har) = s::cv_api();
    let login = &s::cv_entry(&har, "Login")["request"]["headers"];
    assert_eq!(s::pair(login, "Authorization"), Some("Basic ***"));
    assert_eq!(s::warnings(&exported, "export.credential_masked").len(), 1);
    let legacy = &s::cv_entry(&har, "Legacy")["request"]["headers"];
    assert_eq!(s::pair(legacy, "Authorization"), None);
    assert_eq!(s::warnings(&exported, "export.auth_unsupported").len(), 1);
    assert!(!exported.text.contains("p4ss") && !exported.text.contains("s3cret"));
}

#[test]
fn ac_09_g_multipart_file_part_has_no_content() {
    let (exported, har) = s::cv_api();
    let post = &s::cv_entry(&har, "Upload")["request"]["postData"];
    assert!(
        post["mimeType"]
            .as_str()
            .unwrap()
            .starts_with("multipart/form-data")
    );
    let params = post["params"].as_array().unwrap();
    let note = params.iter().find(|p| p["name"] == "note").unwrap();
    assert_eq!(note["value"], "hi");
    let avatar = params.iter().find(|p| p["name"] == "avatar").unwrap();
    assert_eq!(avatar["fileName"], "a.png");
    assert!(
        avatar["value"].as_str().is_none_or(str::is_empty),
        "{avatar}"
    );
    assert_eq!(
        s::warnings(&exported, "export.file_content_skipped").len(),
        1
    );
}

#[test]
fn ac_09_h_json_body_is_post_data_text() {
    let (_, har) = s::cv_api();
    let post = &s::cv_entry(&har, "Create user")["request"]["postData"];
    assert_eq!(post["mimeType"], "application/json");
    assert_eq!(post["text"], r#"{"name":"Ann"}"#);
}

#[test]
fn ac_09_i_empty_collection_has_no_entries() {
    let mut empty = s::collection("cv_api.yaml");
    empty.items.clear();
    let exported = sendrook_import::export::har::export(&empty, &[]);
    let har: serde_json::Value = serde_json::from_str(&exported.text).unwrap();
    assert_eq!(har["log"]["entries"], json!([]));
}

#[test]
fn ac_09_j_har_parse_reads_the_same_requests_back() {
    let (exported, har) = s::cv_api();
    let without_query = |u: &str| u.split('?').next().unwrap_or_default().to_owned();
    let want: Vec<(String, String)> = s::entries(&har)
        .iter()
        .map(|e| {
            let r = &e["request"];
            (
                r["method"].as_str().unwrap().to_owned(),
                without_query(r["url"].as_str().unwrap()),
            )
        })
        .collect();
    let imported = har::parse(exported.text.as_bytes(), "cv_api").unwrap();
    fn flat(items: &[Item], out: &mut Vec<(String, String)>, strip: &dyn Fn(&str) -> String) {
        for i in items {
            match i {
                Item::Request(r) => out.push((r.method.clone(), strip(&r.url))),
                Item::Folder(f) => flat(&f.items, out, strip),
            }
        }
    }
    let mut got = vec![];
    for c in &imported.collections {
        flat(&c.items, &mut got, &without_query);
    }
    assert_eq!(got, want);
}

#[test]
fn ac_09_k_literal_bearer_and_api_keys_are_masked() {
    let (exported, har) = s::plain("literal_auth.yaml");
    let entries = s::entries(&har);
    let tok = &entries[0]["request"];
    assert_eq!(
        s::pair(&tok["headers"], "Authorization"),
        Some("Bearer ***")
    );
    assert_eq!(
        s::pair(&entries[1]["request"]["headers"], "X-Key"),
        Some("***")
    );
    let key_q = &entries[2]["request"];
    assert_eq!(s::pair(&key_q["queryString"], "api_key"), Some("***"));
    assert!(
        key_q["url"].as_str().unwrap().contains("api_key=***"),
        "{key_q}"
    );
    assert_eq!(s::warnings(&exported, "export.credential_masked").len(), 3);
    for secret in ["tok-live-1", "k-live-2", "q-live-3"] {
        assert!(!exported.text.contains(secret), "{secret} leaked");
    }
}

#[test]
fn cv_api_export_matches_its_golden_text() {
    let (exported, _) = s::cv_api();
    s::assert_golden("cv_api.expected.har", &exported.text);
}
