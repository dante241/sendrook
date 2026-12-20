//! AC-09: `export_items(<collection>, ExportFormat::Har)` on the `cv-api` workspace.

use sendrook_import::{ImportFormat, parse_file};
use sendrook_model::{AuthPlacement, ExportFormat, Item};
use serde_json::{Value, json};

use crate::m4c::common::*;

async fn har() -> (Value, sendrook_model::Exported) {
    let fx = cv().await;
    let out = export(&fx, "CV API", ExportFormat::Har).await;
    (json(&out.text), out)
}

fn entries(v: &Value) -> &Vec<Value> {
    v["log"]["entries"].as_array().expect("log.entries")
}

/// Entry `i`'s request header `name` (case-insensitive), if any.
fn header<'a>(e: &'a Value, side: &str, name: &str) -> Option<&'a str> {
    e[side]["headers"]
        .as_array()
        .expect("headers")
        .iter()
        .find(|h| {
            h["name"]
                .as_str()
                .is_some_and(|n| n.eq_ignore_ascii_case(name))
        })
        .and_then(|h| h["value"].as_str())
}

const ORDER: [(&str, &str); 8] = [
    ("GET", "{{baseUrl}}/users?page=1"),
    ("GET", "{{baseUrl}}/users/42"),
    ("POST", "{{baseUrl}}/users"),
    ("GET", "{{baseUrl}}/users"),
    ("POST", "{{baseUrl}}/auth/login"),
    ("POST", "{{baseUrl}}/upload"),
    ("GET", "{{baseUrl}}/legacy"),
    ("GET", "https://status.cv.test/ping"),
];

#[tokio::test]
async fn ac09_a_valid_har_one_entry_per_request_in_tree_order() {
    let (v, _) = har().await;
    assert_eq!(v["log"]["version"], "1.2");
    assert_eq!(v["log"]["creator"]["name"], "Sendrook");
    let got: Vec<(&str, &str)> = entries(&v)
        .iter()
        .map(|e| {
            (
                e["request"]["method"].as_str().unwrap(),
                e["request"]["url"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(got, ORDER);
}

#[tokio::test]
async fn ac09_b_fixed_time_empty_cache_and_cookies_timings_present() {
    let (v, _) = har().await;
    for e in entries(&v) {
        assert_eq!(e["startedDateTime"], "1970-01-01T00:00:00.000Z");
        assert_eq!(e["cache"], json!({}));
        assert_eq!(e["request"]["cookies"], json!([]));
        assert_eq!(e["response"]["cookies"], json!([]));
        for t in ["send", "wait", "receive"] {
            let n = e["timings"][t].as_f64().unwrap_or(-1.0);
            assert!(n >= 0.0, "timings.{t} in {e}");
        }
    }
}

#[tokio::test]
async fn ac09_c_inherited_headers_and_auth_folded_credential_masked() {
    let (v, out) = har().await;
    let list = &entries(&v)[0];
    assert_eq!(list["request"]["url"], "{{baseUrl}}/users?page=1");
    assert_eq!(
        list["request"]["queryString"],
        json!([{"name": "page", "value": "1"}])
    );
    assert_eq!(header(list, "request", "X-Api-Key"), Some("***"));
    assert_eq!(header(list, "request", "X-Team"), Some("core"));
    assert_eq!(
        header(list, "request", "Authorization"),
        Some("Bearer {{token}}")
    );
    assert!(!masked_locations(&out.warnings).is_empty());
}

#[tokio::test]
async fn ac09_d_example_is_the_response_with_set_cookie_masked() {
    let (v, _) = har().await;
    let r = &entries(&v)[0]["response"];
    assert_eq!(r["status"], 200);
    assert_eq!(r["statusText"], "OK");
    assert_eq!(r["content"]["text"], LIST_BODY);
    assert_eq!(r["content"]["mimeType"], "application/json");
    assert_eq!(
        header(&entries(&v)[0], "response", "Set-Cookie"),
        Some("***")
    );
}

#[tokio::test]
async fn ac09_e_path_param_substituted_no_example_is_status_zero() {
    let (v, _) = har().await;
    let get = &entries(&v)[1];
    assert_eq!(get["request"]["url"], "{{baseUrl}}/users/42");
    assert_eq!(get["response"]["status"], 0);
    assert_eq!(get["response"]["statusText"], "");
    assert_eq!(get["time"], 0);
    assert_eq!(get["timings"], json!({"send": 0, "wait": 0, "receive": 0}));
}

#[tokio::test]
async fn ac09_f_basic_masked_digest_unsupported() {
    let (v, out) = har().await;
    assert_eq!(
        header(&entries(&v)[4], "request", "Authorization"),
        Some("Basic ***")
    );
    assert!(
        masked_locations(&out.warnings)
            .iter()
            .any(|l| l.contains("Login")),
        "{:?}",
        out.warnings
    );
    assert_eq!(header(&entries(&v)[6], "request", "Authorization"), None);
    let unsupported = with_code(&out.warnings, "export.auth_unsupported");
    assert!(
        unsupported
            .iter()
            .any(|w| w.args.get("location").is_some_and(|l| l.contains("Legacy"))),
        "{:?}",
        out.warnings
    );
}

#[tokio::test]
async fn ac09_g_multipart_file_part_without_content() {
    let (v, out) = har().await;
    let post = &entries(&v)[5]["request"]["postData"];
    assert!(
        post["mimeType"]
            .as_str()
            .is_some_and(|m| m.starts_with("multipart/form-data")),
        "{post}"
    );
    let params = post["params"].as_array().expect("postData.params");
    assert!(
        params
            .iter()
            .any(|p| p["name"] == "note" && p["value"] == "hi"),
        "{post}"
    );
    let avatar = params
        .iter()
        .find(|p| p["name"] == "avatar")
        .expect("avatar part");
    assert_eq!(avatar["fileName"], "a.png");
    assert!(avatar.get("value").is_none_or(|v| v == ""), "{avatar}");
    assert_eq!(
        with_code(&out.warnings, "export.file_content_skipped").len(),
        1,
        "{:?}",
        out.warnings
    );
}

#[tokio::test]
async fn ac09_h_json_body_is_post_data_text() {
    let (v, _) = har().await;
    let post = &entries(&v)[2]["request"]["postData"];
    assert_eq!(post["mimeType"], "application/json");
    assert_eq!(post["text"], r#"{"name":"Ann"}"#);
}

#[tokio::test]
async fn ac09_i_empty_collection_has_no_entries() {
    let fx = open_with(vec![collection("Empty", vec![])], None).await;
    let out = export(&fx, "Empty", ExportFormat::Har).await;
    assert_eq!(json(&out.text)["log"]["entries"], json!([]));
}

#[tokio::test]
async fn ac09_j_round_trip_through_har_import() {
    let (v, out) = har().await;
    let imported = parse_file(ImportFormat::Har, out.text.as_bytes(), "cv.har").unwrap();
    fn walk<'a>(items: &'a [Item], out: &mut Vec<(&'a str, &'a str)>) {
        for i in items {
            match i {
                Item::Request(r) => out.push((r.method.as_str(), r.url.as_str())),
                Item::Folder(f) => walk(&f.items, out),
            }
        }
    }
    let mut got = Vec::new();
    for c in &imported.collections {
        walk(&c.items, &mut got);
    }
    let want: Vec<(&str, &str)> = entries(&v)
        .iter()
        .map(|e| {
            let url = e["request"]["url"].as_str().unwrap();
            (
                e["request"]["method"].as_str().unwrap(),
                url.split('?').next().unwrap(),
            )
        })
        .collect();
    assert_eq!(got, want);
}

#[tokio::test]
async fn ac09_k_literal_bearer_and_api_keys_masked_per_request() {
    let mut tok = request("Tok", "GET", "https://k.test/tok");
    tok.auth = bearer("tok-live-1");
    let mut key_h = request("KeyH", "GET", "https://k.test/h");
    key_h.auth = api_key("X-Key", "k-live-2", AuthPlacement::Header);
    let mut key_q = request("KeyQ", "GET", "https://k.test/q");
    key_q.auth = api_key("api_key", "q-live-3", AuthPlacement::Query);
    let keys = collection(
        "Keys",
        vec![
            Item::Request(tok),
            Item::Request(key_h),
            Item::Request(key_q),
        ],
    );
    let fx = open_with(vec![keys], None).await;
    let out = export(&fx, "Keys", ExportFormat::Har).await;
    for secret in ["tok-live-1", "k-live-2", "q-live-3"] {
        assert!(!out.text.contains(secret), "{secret} in {}", out.text);
    }
    let v = json(&out.text);
    let e = entries(&v);
    assert_eq!(
        header(&e[0], "request", "Authorization"),
        Some("Bearer ***")
    );
    assert_eq!(header(&e[1], "request", "X-Key"), Some("***"));
    let q = &e[2]["request"];
    assert!(
        q["queryString"]
            .as_array()
            .unwrap()
            .contains(&json!({"name": "api_key", "value": "***"})),
        "{q}"
    );
    assert!(q["url"].as_str().unwrap().contains("api_key=***"), "{q}");
    let locations = masked_locations(&out.warnings);
    for name in ["Tok", "KeyH", "KeyQ"] {
        assert_eq!(
            locations.iter().filter(|l| l.contains(name)).count(),
            1,
            "{name}: {locations:?}"
        );
    }
}
