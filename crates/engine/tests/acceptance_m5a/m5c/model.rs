//! Assertion rows on disk (AC-01.a–e) and `TestResult.reason` (AC-08.a).

use std::fs;

use sendrook_model::{
    AssertOp, AssertTarget, Assertion, CURRENT_FORMAT_VERSION, RequestEdit, TestResult, from_yaml,
    to_yaml,
};
use serde_json::{Value, json};

use super::support::*;

fn as_yaml_value(a: &Assertion) -> Value {
    from_yaml(&to_yaml(a).unwrap()).unwrap()
}

/// `format_version` of `sendrook.yaml` under `dir`.
fn format_version(dir: &std::path::Path) -> u64 {
    yaml(&dir.join("sendrook.yaml"))["format_version"]
        .as_u64()
        .unwrap()
}

#[test]
fn ac01_a_rows_serialize_per_contract_and_read_back() {
    assert_eq!(
        as_yaml_value(&status(AssertOp::Eq, "200")),
        json!({ "target": { "kind": "status" }, "op": "eq", "expected": "200" })
    );
    let targets = [
        (AssertTarget::Status, json!({ "kind": "status" })),
        (
            AssertTarget::Header { name: "X-A".into() },
            json!({ "kind": "header", "name": "X-A" }),
        ),
        (
            AssertTarget::ResponseTime,
            json!({ "kind": "response_time" }),
        ),
        (
            AssertTarget::JsonPath { path: "$.a".into() },
            json!({ "kind": "json_path", "path": "$.a" }),
        ),
        (
            AssertTarget::Schema {
                path: "s.json".into(),
            },
            json!({ "kind": "schema", "path": "s.json" }),
        ),
        (
            AssertTarget::OpenApi {
                path: "o.yaml".into(),
            },
            json!({ "kind": "openapi", "path": "o.yaml" }),
        ),
    ];
    for (target, want) in targets {
        let a = row(target, AssertOp::Eq, "1");
        assert_eq!(as_yaml_value(&a)["target"], want);
        assert_eq!(from_yaml::<Assertion>(&to_yaml(&a).unwrap()).unwrap(), a);
    }
    use AssertOp::*;
    for (op, name) in [
        (Eq, "eq"),
        (Ne, "ne"),
        (Gt, "gt"),
        (Lt, "lt"),
        (Contains, "contains"),
        (Matches, "matches"),
    ] {
        assert_eq!(as_yaml_value(&status(op, "1"))["op"], name);
    }
    let mut off = status(Eq, "200");
    off.enabled = false;
    assert_eq!(as_yaml_value(&off)["enabled"], false);
    assert!(as_yaml_value(&status(Eq, "200")).get("enabled").is_none());
    assert_eq!(
        from_yaml::<Assertion>(&to_yaml(&off).unwrap()).unwrap(),
        off
    );
}

#[tokio::test]
async fn ac01_b_request_without_assertions_keeps_its_bytes() {
    let fx = fixture().await;
    let file = find_req_file(&fx.root, "Get json").unwrap();
    let before = fs::read(&file).unwrap();
    fx.set(fx.ids.get_json, vec![]).await;
    let after = fs::read(&file).unwrap();
    assert_eq!(
        String::from_utf8_lossy(&after),
        String::from_utf8_lossy(&before)
    );
    assert!(!String::from_utf8_lossy(&after).contains("assertions"));
}

#[tokio::test]
async fn ac01_c_assertions_raise_format_version_to_6_and_never_lower_it() {
    let fx = fixture().await;
    assert_eq!(format_version(&fx.root), 5);
    fx.set(fx.ids.get_json, vec![]).await;
    assert_eq!(format_version(&fx.root), 5, "an empty list raises nothing");
    fx.set(fx.ids.get_json, vec![status(AssertOp::Eq, "200")])
        .await;
    assert_eq!(format_version(&fx.root), 6);
    assert!(
        format_version(&fx.root) < u64::from(CURRENT_FORMAT_VERSION),
        "assertions alone stay below the newest format {CURRENT_FORMAT_VERSION}"
    );
    let file = text(&find_req_file(&fx.root, "Get json").unwrap());
    let tree: Value = from_yaml(&file).unwrap();
    assert_eq!(
        tree["assertions"],
        json!([{ "target": { "kind": "status" }, "op": "eq", "expected": "200" }])
    );
    fx.set(fx.ids.get_json, vec![]).await;
    assert_eq!(format_version(&fx.root), 6, "never lowered");

    // Straight through `save`: a plain workspace keeps its lower version.
    let (mut ws, _) = shop_model("http://127.0.0.1:9");
    ws.format_version = 4;
    if let sendrook_model::Item::Request(r) = &mut ws.collections[0].items[7] {
        r.scripts = Default::default();
    }
    let dir = tempfile::tempdir().unwrap();
    save_workspace(dir.path(), &ws);
    assert_eq!(format_version(dir.path()), 4);
}

#[test]
fn ac01_d_assertions_edit_replaces_only_the_rows() {
    let mut r = request("R", "GET", "https://x/a");
    r.assertions = vec![status(AssertOp::Eq, "500")];
    let before = r.clone();
    let rows = vec![
        status(AssertOp::Eq, "200"),
        header("X-A", AssertOp::Contains, "b"),
    ];
    r.apply(RequestEdit::Assertions(rows.clone()));
    assert_eq!(r.assertions, rows);
    r.assertions = before.assertions.clone();
    assert_eq!(r, before);
}

#[test]
fn ac01_e_unknown_row_keys_are_kept_in_extra() {
    let text = "target:\n  kind: status\nop: eq\nexpected: '200'\nnote: keep me\n";
    let a: Assertion = from_yaml(text).unwrap();
    assert!(a.extra.contains_key("note"), "{a:?}");
    let back: Value = from_yaml(&to_yaml(&a).unwrap()).unwrap();
    assert_eq!(back["note"], "keep me");
}

#[test]
fn ac08_a_reason_absent_when_none_and_old_json_reads() {
    let old = r#"{"name":"t","passed":true,"error":null,"source":"script","owner":"Shop / Get json","elapsed_us":3}"#;
    let t: TestResult = serde_json::from_str(old).unwrap();
    assert_eq!(t.reason, None);
    let v = serde_json::to_value(&t).unwrap();
    assert!(v.get("reason").is_none(), "{v}");
}
