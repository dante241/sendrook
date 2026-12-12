//! Postman events ↔ typed scripts (AC-03.a–c, AC-03.e, AC-03.f), Bruno scripts
//! (AC-03.g) and scripts dropped by HAR / OpenAPI exports (AC-03.h).

use sendrook_import::export::{har, openapi, postman};
use sendrook_import::{ImportFormat, parse};
use sendrook_model::{Item, Scripts};
use serde_json::json;

use crate::support::*;

#[test]
fn ac03_a_collection_prerequest_becomes_pre_request() {
    let imported = old();
    assert_eq!(
        old_api(&imported).scripts.pre_request,
        "pm.environment.set(\"seen\", \"1\");"
    );
}

#[test]
fn ac03_b_test_exec_lines_joined() {
    let imported = old();
    let get = request(&old_api(&imported).items, "Get");
    assert_eq!(get.scripts.post_response, GET_EXEC.join("\n"));
}

#[test]
fn ac03_c_only_the_odd_event_is_kept_with_a_warning() {
    let imported = old();
    let kept = with_code(&imported.warnings, "import.script_kept");
    assert_eq!(kept.len(), 1, "{:?}", imported.warnings);
    assert_eq!(arg(kept[0], "listen"), Some("beforeQuery"));
    assert!(arg(kept[0], "location").is_some_and(|l| !l.is_empty()));
}

#[test]
fn ac03_e_export_writes_events_back() {
    let imported = old();
    let exported = postman::export(old_api(&imported), &[]);
    let doc: serde_json::Value = serde_json::from_str(&exported.text).unwrap();
    let events = exported_item(&doc, "Get")["event"]
        .as_array()
        .unwrap()
        .clone();
    assert_eq!(events.len(), 2, "{events:?}");
    assert_eq!(
        events[0],
        json!({"listen": "test", "script": {"type": "text/javascript", "exec": GET_EXEC}})
    );
    assert_eq!(events[1]["listen"], "beforeQuery");
    let collection_events = doc["event"].as_array().expect("no collection event");
    assert!(
        collection_events.iter().any(|e| e["listen"] == "prerequest"
            && e["script"]["exec"] == json!(["pm.environment.set(\"seen\", \"1\");"])),
        "{collection_events:?}"
    );
}

#[test]
fn ac03_f_request_without_scripts_has_no_event() {
    let imported = old();
    let mut c = old_api(&imported).clone();
    let mut plain = request(&c.items, "Get").clone();
    plain.id = sendrook_model::Id::new();
    plain.name = "Plain".into();
    plain.scripts = Scripts::default();
    c.items.push(Item::Request(plain));
    let doc: serde_json::Value = serde_json::from_str(&postman::export(&c, &[]).text).unwrap();
    let item = exported_item(&doc, "Plain");
    assert!(item.get("event").is_none(), "{item}");
}

#[test]
fn ac03_g_bruno_scripts_still_kept_in_extra() {
    let text = concat!(
        "meta {\n  name: S\n  type: http\n  seq: 1\n}\n\n",
        "get {\n  url: https://x.test/r\n  body: none\n  auth: none\n}\n\n",
        "script:pre-request {\n  pre_marker();\n}\n\n",
        "tests {\n  tests_marker();\n}\n",
    );
    let imported = parse(ImportFormat::Bruno, text.as_bytes()).unwrap();
    let r = match &imported.collections[0].items[0] {
        Item::Request(r) => r,
        other => panic!("request expected: {other:?}"),
    };
    let bruno = serde_json::to_string(&r.extra.get("bruno")).unwrap();
    assert!(bruno.contains("pre_marker();"), "{bruno}");
    assert!(bruno.contains("tests_marker();"), "{bruno}");
    assert!(
        !with_code(&imported.warnings, "import.script_kept").is_empty(),
        "{:?}",
        imported.warnings
    );
}

#[test]
fn ac03_h_har_and_openapi_drop_scripts_with_one_warning() {
    let imported = old();
    let mut c = old_api(&imported).clone();
    c.scripts = Scripts::default();
    for (format, exported) in [
        ("har", har::export(&c, &[])),
        ("openapi3", openapi::export(&c, &[])),
    ] {
        let dropped: Vec<_> = with_code(&exported.warnings, "export.field_dropped")
            .into_iter()
            .filter(|w| arg(w, "field") == Some("scripts"))
            .collect();
        assert_eq!(dropped.len(), 1, "{format}: {:?}", exported.warnings);
        assert_eq!(arg(dropped[0], "format"), Some(format));
        assert!(arg(dropped[0], "location").is_some_and(|l| !l.is_empty()));
        assert!(
            !exported.text.contains("pm.test"),
            "{format}: {}",
            exported.text
        );
        assert!(!exported.text.contains("pm.response"), "{format}");
    }
}
