//! AC-10: `export_items(<collection>, ExportFormat::Openapi3)` on the `cv-api` workspace.

use std::collections::BTreeSet;

use sendrook_model::{ExportFormat, Item};
use serde_json::{Value, json};

use crate::m4c::common::*;

async fn spec() -> (Value, sendrook_model::Exported) {
    let fx = cv().await;
    let out = export(&fx, "CV API", ExportFormat::Openapi3).await;
    (yaml_text(&out.text), out)
}

fn op<'a>(v: &'a Value, path: &str, method: &str) -> &'a Value {
    let o = &v["paths"][path][method];
    assert!(o.is_object(), "no {method} {path} in {}", v["paths"]);
    o
}

fn param<'a>(o: &'a Value, name: &str, location: &str) -> &'a Value {
    o["parameters"]
        .as_array()
        .unwrap_or_else(|| panic!("no parameters in {o}"))
        .iter()
        .find(|p| p["name"] == name && p["in"] == location)
        .unwrap_or_else(|| panic!("no {location} parameter {name} in {o}"))
}

/// The security requirement names of operation `o` (its own, else the document's).
fn security(v: &Value, o: &Value) -> Vec<String> {
    let list = o.get("security").unwrap_or(&v["security"]);
    list.as_array()
        .map(|reqs| {
            reqs.iter()
                .filter_map(Value::as_object)
                .flat_map(|r| r.keys().cloned())
                .collect()
        })
        .unwrap_or_default()
}

#[tokio::test]
async fn ac10_a_openapi_3_0_3_yaml_with_title_and_version() {
    let (v, out) = spec().await;
    assert!(out.text.starts_with("openapi: 3.0.3"), "{}", out.text);
    assert_eq!(v["info"]["title"], "CV API");
    assert_eq!(v["info"]["version"], "1.0.0");
}

#[tokio::test]
async fn ac10_b_template_prefix_is_a_server_variable_secret_default_empty() {
    let (v, _) = spec().await;
    assert_eq!(
        v["servers"][0],
        json!({"url": "{baseUrl}", "variables": {"baseUrl": {"default": "http://127.0.0.1:3000"}}})
    );
    let fx = cv_with(|c| {
        for var in &mut c.variables {
            if var.key == "baseUrl" {
                var.secret = true;
                var.value = String::new();
            }
        }
    })
    .await;
    let secret = yaml_text(&export(&fx, "CV API", ExportFormat::Openapi3).await.text);
    assert_eq!(secret["servers"][0]["variables"]["baseUrl"]["default"], "");
}

#[tokio::test]
async fn ac10_c_tag_summary_query_and_header_parameters_with_examples() {
    let (v, _) = spec().await;
    let list = op(&v, "/users", "get");
    assert_eq!(list["tags"], json!(["Users"]));
    assert_eq!(list["summary"], "List users");
    assert_eq!(param(list, "page", "query")["example"], "1");
    assert_eq!(param(list, "X-Team", "header")["example"], "core");
}

#[tokio::test]
async fn ac10_d_path_parameter_required_with_example() {
    let (v, _) = spec().await;
    let id = param(op(&v, "/users/{id}", "get"), "id", "path");
    assert_eq!(id["required"], true);
    assert_eq!(id["example"], "42");
}

#[tokio::test]
async fn ac10_e_json_body_is_an_example_without_inferred_schema() {
    let (v, _) = spec().await;
    let media = &op(&v, "/users", "post")["requestBody"]["content"]["application/json"];
    assert_eq!(media["example"], json!({"name": "Ann"}));
    assert!(media.get("schema").is_none(), "{media}");
}

#[tokio::test]
async fn ac10_f_responses_from_example_or_default() {
    let (v, _) = spec().await;
    let ok = &op(&v, "/users", "get")["responses"]["200"];
    assert_eq!(ok["description"], "OK");
    assert_eq!(
        ok["content"]["application/json"]["example"],
        json!([{"id": 1}])
    );
    assert_eq!(
        op(&v, "/users/{id}", "get")["responses"]["default"]["description"],
        "Default response"
    );
}

#[tokio::test]
async fn ac10_g_security_schemes_for_bearer_and_basic_digest_unsupported() {
    let (v, out) = spec().await;
    let schemes = v["components"]["securitySchemes"]
        .as_object()
        .expect("securitySchemes");
    let named = |kind: &str| -> String {
        schemes
            .iter()
            .find(|(_, s)| s["type"] == "http" && s["scheme"] == kind)
            .map(|(n, _)| n.clone())
            .unwrap_or_else(|| panic!("no http {kind} scheme in {schemes:?}"))
    };
    let bearer = named("bearer");
    let basic = named("basic");
    assert_eq!(security(&v, op(&v, "/users", "get")), [bearer]);
    assert_eq!(security(&v, op(&v, "/auth/login", "post")), [basic]);
    assert!(security(&v, op(&v, "/legacy", "get")).is_empty());
    assert!(
        with_code(&out.warnings, "export.auth_unsupported")
            .iter()
            .any(|w| w.args.get("location").is_some_and(|l| l.contains("Legacy"))),
        "{:?}",
        out.warnings
    );
}

#[tokio::test]
async fn ac10_h_multipart_schema_with_binary_file() {
    let (v, _) = spec().await;
    let props = &op(&v, "/upload", "post")["requestBody"]["content"]["multipart/form-data"]["schema"]
        ["properties"];
    assert_eq!(
        props["avatar"],
        json!({"type": "string", "format": "binary"})
    );
    assert_eq!(props["note"]["type"], "string");
}

#[tokio::test]
async fn ac10_i_other_origin_is_an_operation_server_root_request_untagged() {
    let (v, _) = spec().await;
    let ping = op(&v, "/ping", "get");
    assert_eq!(ping["servers"], json!([{"url": "https://status.cv.test"}]));
    assert!(ping.get("tags").is_none(), "{ping}");
}

#[tokio::test]
async fn ac10_j_duplicate_operation_kept_first_and_warned() {
    let (v, out) = spec().await;
    assert_eq!(op(&v, "/users", "get")["summary"], "List users");
    let dup = with_code(&out.warnings, "export.duplicate_operation");
    assert_eq!(dup.len(), 1, "{:?}", out.warnings);
    assert_eq!(dup[0].args.get("method").map(String::as_str), Some("GET"));
    assert_eq!(dup[0].args.get("path").map(String::as_str), Some("/users"));
}

#[tokio::test]
async fn ac10_k_round_trip_through_openapi_import() {
    let (_, out) = spec().await;
    let imported = sendrook_import::openapi::parse(out.text.as_bytes()).unwrap();
    fn walk(items: &[Item], out: &mut Vec<(String, String)>) {
        for i in items {
            match i {
                Item::Request(r) => {
                    let url = r.url.trim_start_matches("{{baseUrl}}");
                    let path = match url.find("://") {
                        Some(at) => {
                            let rest = &url[at + 3..];
                            rest[rest.find('/').unwrap_or(rest.len())..].to_string()
                        }
                        None => url.to_string(),
                    };
                    out.push((r.method.clone(), path));
                }
                Item::Folder(f) => walk(&f.items, out),
            }
        }
    }
    let mut got = Vec::new();
    for c in &imported.collections {
        walk(&c.items, &mut got);
    }
    assert_eq!(got.len(), 7, "{got:?}");
    let got: BTreeSet<(String, String)> = got.into_iter().collect();
    let want: BTreeSet<(String, String)> = [
        ("GET", "/users"),
        ("GET", "/users/:id"),
        ("POST", "/users"),
        ("POST", "/auth/login"),
        ("POST", "/upload"),
        ("GET", "/legacy"),
        ("GET", "/ping"),
    ]
    .into_iter()
    .map(|(m, p)| (m.to_string(), p.to_string()))
    .collect();
    assert_eq!(got, want);
}

#[tokio::test]
async fn ac10_l_collection_api_key_header_masked_parameter() {
    let (v, out) = spec().await;
    assert_eq!(
        param(op(&v, "/users", "get"), "X-Api-Key", "header")["example"],
        "***"
    );
    assert!(!out.text.contains("live-abc123"), "{}", out.text);
    assert!(!masked_locations(&out.warnings).is_empty());
}
