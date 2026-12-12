//! Postman `event` arrays imported as typed scripts and exported back (`postman`,
//! `export::postman`, `export::har`, `export::openapi`).
//!
//! Clause map: AC-03.a collection pre-request typed (and folder, as in AC-03) ·
//! AC-03.b `Get` post-response joined by `\n`, other kinds kept in `postman_events` ·
//! AC-03.c `import.script_kept` only for the beforeQuery event, with `location` and `listen` ·
//! AC-03.e export writes `event` from the typed blocks, kept events after ·
//! AC-03.f request without scripts has no `event` · AC-03.h HAR/OpenAPI drop `scripts`
//! with one `export.field_dropped` · AC-03.g Bruno script stays in `extra.bruno` with
//! `import.script_kept`. AC-03.d (`ImportSource.scripts`) is checked in the engine import
//! tests; AC-27.a is out of scope here (engine acceptance suite).

mod postman_scripts_support;

use postman_scripts_support as s;
use sendrook_import::export::{har, openapi, postman};
use sendrook_import::{ImportFormat, parse};
use sendrook_model::Scripts;
use serde_json::{Value, json};

fn event(listen: &str, exec: &[&str]) -> Value {
    json!({"listen": listen, "script": {"type": "text/javascript", "exec": exec}})
}

#[test]
fn ac_03_a_collection_pre_request_is_typed() {
    let (c, _) = s::old();
    assert_eq!(c.name, "Old API");
    assert_eq!(
        c.scripts,
        Scripts {
            pre_request: s::OLD_PRE_REQUEST.into(),
            ..Scripts::default()
        }
    );
    assert!(!c.extra.contains_key("scripts"), "extra: {:?}", c.extra);
}

#[test]
fn ac_03_a_folder_pre_request_is_typed() {
    let imported = s::import(&s::folder_json());
    let users = s::folder(&imported.collections[0].items, "Users");
    assert_eq!(
        users.scripts.pre_request,
        "pm.variables.set(\"page\", \"2\");"
    );
    assert!(users.scripts.post_response.is_empty());
    assert!(
        !users.extra.contains_key("scripts"),
        "extra: {:?}",
        users.extra
    );
}

#[test]
fn ac_03_b_request_post_response_joins_exec_lines_and_keeps_other_events() {
    let (c, _) = s::old();
    let get = s::request(&c.items, "Get");
    assert_eq!(get.scripts.post_response, s::GET_TEST_LINES.join("\n"));
    assert!(get.scripts.pre_request.is_empty());
    assert_eq!(get.scripts.postman_events, vec![s::before_query_event()]);
    assert!(!get.extra.contains_key("scripts"), "extra: {:?}", get.extra);
}

#[test]
fn ac_03_c_script_kept_only_for_the_unknown_event() {
    let (_, warnings) = s::old();
    let kept: Vec<_> = warnings
        .iter()
        .filter(|d| d.code == "import.script_kept")
        .collect();
    assert_eq!(kept.len(), 1, "warnings: {warnings:?}");
    assert_eq!(
        kept[0].args.get("listen").map(String::as_str),
        Some("beforeQuery")
    );
    assert!(
        kept[0].args.get("location").is_some_and(|l| !l.is_empty()),
        "{:?}",
        kept[0]
    );
}

#[test]
fn ac_03_c_prerequest_and_test_events_raise_no_script_kept() {
    let imported = s::import(&s::folder_json());
    assert!(
        !imported
            .warnings
            .iter()
            .any(|d| d.code == "import.script_kept"),
        "warnings: {:?}",
        imported.warnings
    );
}

#[test]
fn ac_03_e_export_writes_events_from_typed_scripts() {
    let exported = postman::export(&s::old_typed(), &[]);
    let json: Value = serde_json::from_str(&exported.text).unwrap();
    assert_eq!(
        json["event"],
        json!([event("prerequest", &[s::OLD_PRE_REQUEST])])
    );
    let get = s::exported_item(&json["item"], "Get");
    assert_eq!(
        get["event"],
        json!([event("test", &s::GET_TEST_LINES), s::before_query_event()])
    );
}

#[test]
fn ac_03_e_round_trip_keeps_the_original_exec_lines() {
    let (c, _) = s::old();
    let json: Value = serde_json::from_str(&postman::export(&c, &[]).text).unwrap();
    let get = s::exported_item(&json["item"], "Get");
    assert_eq!(get["event"][0]["script"]["exec"], json!(s::GET_TEST_LINES));
    assert_eq!(
        json["event"][0]["script"]["exec"],
        json!([s::OLD_PRE_REQUEST])
    );
}

#[test]
fn ac_03_f_request_without_scripts_has_no_event_key() {
    let imported = s::import(&s::folder_json());
    let json: Value =
        serde_json::from_str(&postman::export(&imported.collections[0], &[]).text).unwrap();
    let plain = s::exported_item(&json["item"], "Plain");
    assert!(plain.get("event").is_none(), "{plain}");
}

#[test]
fn ac_03_g_bruno_script_stays_in_extra_bruno_with_script_kept() {
    let bru = "meta {\n  name: Scripted\n  type: http\n}\n\nget {\n  url: https://api.example.com/me\n  body: none\n  auth: none\n}\n\nscript:pre-request {\n  bru.setVar(\"a\", 1);\n}\n";
    let imported = parse(ImportFormat::Bruno, bru.as_bytes()).unwrap();
    let request = s::request(&imported.collections[0].items, "Scripted");
    let bruno = request.extra.get("bruno").expect("extra.bruno");
    assert!(
        bruno.to_string().contains(r#"bru.setVar(\"a\", 1);"#),
        "{bruno}"
    );
    assert!(
        imported
            .warnings
            .iter()
            .any(|d| d.code == "import.script_kept"),
        "warnings: {:?}",
        imported.warnings
    );
}

/// `old_typed` with the collection-level block removed: only `Get` carries scripts.
fn request_scripts_only() -> sendrook_model::Collection {
    let mut c = s::old_typed();
    c.scripts = Scripts::default();
    c
}

#[test]
fn ac_03_h_har_export_drops_scripts_with_one_warning() {
    let exported = har::export(&request_scripts_only(), &[]);
    let dropped = s::scripts_dropped(&exported.warnings);
    assert_eq!(dropped.len(), 1, "warnings: {:?}", exported.warnings);
    assert_eq!(
        dropped[0].args.get("format").map(String::as_str),
        Some("har")
    );
    assert!(
        dropped[0]
            .args
            .get("location")
            .is_some_and(|l| !l.is_empty())
    );
    assert!(!exported.text.contains("pm.response"), "{}", exported.text);
}

#[test]
fn ac_03_h_openapi_export_drops_scripts_with_one_warning() {
    let exported = openapi::export(&request_scripts_only(), &[]);
    let dropped = s::scripts_dropped(&exported.warnings);
    assert_eq!(dropped.len(), 1, "warnings: {:?}", exported.warnings);
    assert_eq!(
        dropped[0].args.get("format").map(String::as_str),
        Some("openapi3")
    );
    assert!(
        dropped[0]
            .args
            .get("location")
            .is_some_and(|l| !l.is_empty())
    );
    assert!(!exported.text.contains("pm.response"), "{}", exported.text);
}
