//! Collections → OpenAPI 3.0.3 YAML (`export::openapi`).
//!
//! Clause map:
//! - `header_and_info` → AC-10.a
//! - `server_from_base_url_variable`, `secret_base_url_has_empty_default` → AC-10.b
//! - `query_and_header_parameters_with_tag` → AC-10.c
//! - `colon_segment_becomes_path_parameter` → AC-10.d
//! - `json_body_is_an_example_without_schema` → AC-10.e
//! - `responses_from_example_or_default` → AC-10.f
//! - `security_schemes_and_unsupported_auth` → AC-10.g
//! - `multipart_file_is_binary` → AC-10.h
//! - `other_origin_gets_operation_servers_and_no_tag` → AC-10.i
//! - `duplicate_operation_keeps_the_first` → AC-10.j
//! - `round_trips_through_the_openapi_importer` → AC-10.k
//! - `matches_its_golden_file` → golden of the whole export
//! - AC-10.l: masking is done by the engine, checked there
//! - `ac10_b_*`, `ac10_c_*` → assertions left out with one `export.assertions_dropped` per
//!   request (the assertion table's clauses, not the export clauses above)

mod openapi_export_support;

use std::collections::BTreeSet;

use openapi_export_support as s;
use sendrook_import::openapi;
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
fn ac10_b_openapi_drops_assertions_with_one_warning_per_request() {
    let mut collection = s::cv_api();
    add_rows(&mut collection, "Get user", true);
    add_rows(&mut collection, "Ping", true);
    let exported = s::export_with_example(&collection);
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
fn ac10_c_openapi_no_assertions_no_warning_and_disabled_rows_still_warn() {
    let plain = s::export_with_example(&s::cv_api());
    assert!(
        s::warnings(&plain, DROPPED).is_empty(),
        "{:?}",
        plain.warnings
    );

    let mut collection = s::cv_api();
    add_rows(&mut collection, "Ping", false);
    let exported = s::export_with_example(&collection);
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
fn header_and_info() {
    let exported = s::export_with_example(&s::cv_api());
    assert!(
        exported.text.starts_with("openapi: 3.0.3"),
        "{}",
        exported.text
    );
    let doc = s::doc(&exported);
    assert_eq!(doc["info"]["title"], "CV API");
    assert_eq!(doc["info"]["version"], "1.0.0");
}

#[test]
fn server_from_base_url_variable() {
    let doc = s::doc(&s::export_with_example(&s::cv_api()));
    assert_eq!(
        doc["servers"][0],
        json!({"url": "{baseUrl}", "variables": {"baseUrl": {"default": "http://127.0.0.1:3000"}}})
    );
}

#[test]
fn secret_base_url_has_empty_default() {
    let mut collection = s::cv_api();
    for v in &mut collection.variables {
        if v.key == "baseUrl" {
            v.secret = true;
        }
    }
    let doc = s::doc(&s::export_with_example(&collection));
    assert_eq!(doc["servers"][0]["variables"]["baseUrl"]["default"], "");
}

#[test]
fn query_and_header_parameters_with_tag() {
    let doc = s::doc(&s::export_with_example(&s::cv_api()));
    let op = s::operation(&doc, "/users", "get");
    assert_eq!(op["tags"], json!(["Users"]));
    assert_eq!(op["summary"], "List users");
    assert_eq!(s::parameter(op, "page", "query")["example"], "1");
    assert_eq!(s::parameter(op, "X-Team", "header")["example"], "core");
}

#[test]
fn colon_segment_becomes_path_parameter() {
    let doc = s::doc(&s::export_with_example(&s::cv_api()));
    let id = s::parameter(s::operation(&doc, "/users/{id}", "get"), "id", "path");
    assert_eq!(id["required"], true);
    assert_eq!(id["example"], "42");
}

#[test]
fn json_body_is_an_example_without_schema() {
    let doc = s::doc(&s::export_with_example(&s::cv_api()));
    let json_body =
        &s::operation(&doc, "/users", "post")["requestBody"]["content"]["application/json"];
    assert_eq!(json_body["example"], json!({"name": "Ann"}));
    assert!(json_body.get("schema").is_none(), "{json_body}");
}

#[test]
fn responses_from_example_or_default() {
    let doc = s::doc(&s::export_with_example(&s::cv_api()));
    let ok = &s::operation(&doc, "/users", "get")["responses"]["200"];
    assert_eq!(ok["description"], "OK");
    assert_eq!(
        ok["content"]["application/json"]["example"],
        json!([{"id": 1}])
    );
    let get_user = &s::operation(&doc, "/users/{id}", "get")["responses"];
    assert_eq!(get_user["default"]["description"], "Default response");
}

#[test]
fn security_schemes_and_unsupported_auth() {
    let exported = s::export_with_example(&s::cv_api());
    let doc = s::doc(&exported);
    let bearer = s::scheme(&doc, s::operation(&doc, "/users", "get"));
    assert_eq!(bearer["type"], "http");
    assert_eq!(bearer["scheme"], "bearer");
    let basic = s::scheme(&doc, s::operation(&doc, "/auth/login", "post"));
    assert_eq!(basic["type"], "http");
    assert_eq!(basic["scheme"], "basic");

    let legacy = s::operation(&doc, "/legacy", "get");
    let effective = legacy.get("security").or(doc.get("security"));
    assert!(
        effective.is_none_or(|r| r.as_array().is_some_and(Vec::is_empty)),
        "Legacy has security: {legacy}"
    );
    let unsupported = s::warnings(&exported, "export.auth_unsupported");
    assert_eq!(unsupported.len(), 1, "{unsupported:?}");
    assert!(
        unsupported[0]
            .args
            .get("location")
            .is_some_and(|l| l.contains("Legacy")),
        "{unsupported:?}"
    );
}

#[test]
fn multipart_file_is_binary() {
    let doc = s::doc(&s::export_with_example(&s::cv_api()));
    let op = s::operation(&doc, "/upload", "post");
    let props = &op["requestBody"]["content"]["multipart/form-data"]["schema"]["properties"];
    assert_eq!(
        props["avatar"],
        json!({"type": "string", "format": "binary"})
    );
    assert_eq!(props["note"]["type"], "string");
}

#[test]
fn other_origin_gets_operation_servers_and_no_tag() {
    let doc = s::doc(&s::export_with_example(&s::cv_api()));
    let ping = s::operation(&doc, "/ping", "get");
    assert_eq!(ping["servers"], json!([{"url": "https://status.cv.test"}]));
    assert!(ping.get("tags").is_none(), "{ping}");
}

#[test]
fn duplicate_operation_keeps_the_first() {
    let exported = s::export_with_example(&s::cv_api());
    let doc = s::doc(&exported);
    assert_eq!(s::operation(&doc, "/users", "get")["summary"], "List users");
    let duplicates = s::warnings(&exported, "export.duplicate_operation");
    assert_eq!(duplicates.len(), 1, "{duplicates:?}");
    let args = &duplicates[0].args;
    assert_eq!(args.get("method").map(String::as_str), Some("GET"));
    assert_eq!(args.get("path").map(String::as_str), Some("/users"));
}

#[test]
fn round_trips_through_the_openapi_importer() {
    let collection = s::cv_api();
    let exported = s::export_with_example(&collection);
    let imported = openapi::parse(exported.text.as_bytes())
        .unwrap_or_else(|e| panic!("{e:?}\n{}", exported.text));
    let back: Vec<_> = imported
        .collections
        .iter()
        .flat_map(|c| s::requests(&c.items))
        .collect();
    assert_eq!(back.len(), 7, "{back:?}");
    let routes = |rs: Vec<&sendrook_model::Request>| -> BTreeSet<_> {
        rs.into_iter().map(s::route).collect()
    };
    assert_eq!(routes(back), routes(s::requests(&collection.items)));
}

/// The golden is the blessed exporter output, blessed after the clause tests pass;
/// `SENDROOK_BLESS=1` (re)writes it from a non-empty export.
#[test]
fn matches_its_golden_file() {
    let exported = s::export_with_example(&s::cv_api());
    let golden = s::path("cv_api.expected.yaml");
    if std::env::var_os("SENDROOK_BLESS").is_some_and(|v| v == "1") && !exported.text.is_empty() {
        std::fs::write(&golden, &exported.text).unwrap();
    }
    let want = std::fs::read_to_string(&golden).unwrap_or_else(|e| {
        panic!(
            "{}: {e} (run with SENDROOK_BLESS=1 to create it)",
            golden.display()
        )
    });
    assert_eq!(exported.text, want, "golden {} differs", golden.display());
}
