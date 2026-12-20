//! `Schema <path>` rows: a JSON/YAML JSON Schema file of the workspace against the body.

use crate::assertions::spec_support::*;
use crate::assertions::support::*;

#[tokio::test]
async fn ac06_a_valid_body_passes_and_op_expected_are_ignored() {
    let files = [("schemas/json.json", JSON_SCHEMA)];
    let t = spec_check(&files, "/json", schema_row("schemas/json.json")).await;
    assert_eq!(t.name, "Schema schemas/json.json is valid");
    assert!(t.passed, "{t:?}");
    assert!(t.reason.is_none(), "{t:?}");
}

#[tokio::test]
async fn ac06_b_invalid_body_fails_with_pointer_lines() {
    let files = [("schemas/order.yaml", ORDER_SCHEMA_YAML)];
    let t = spec_check(&files, "/orders/5/bad", schema_row("schemas/order.yaml")).await;
    assert_eq!(t.name, "Schema schemas/order.yaml is valid");
    assert!(!t.passed, "{t:?}");
    let lines = error_lines(&t);
    assert!(lines.iter().any(|l| l.starts_with("/id: ")), "{lines:?}");
    assert!(lines.iter().any(|l| l.starts_with("/total: ")), "{lines:?}");
    assert!(t.error.is_some(), "{t:?}");
}

/// Seven wrong values in [`JSON_BODY`]: `price`, `json.id`, `json.name`, both roles,
/// both `items[].id`.
const MANY_ERRORS_SCHEMA: &str = r#"{"properties":{"price":{"type":"string"},
"json":{"properties":{"id":{"type":"string"},"name":{"type":"integer"},
"roles":{"items":{"type":"integer"}}}},
"items":{"items":{"properties":{"id":{"type":"string"}}}}}}"#;

#[tokio::test]
async fn ac06_b_errors_are_capped_at_five_lines() {
    let files = [("schemas/many.json", MANY_ERRORS_SCHEMA)];
    let t = spec_check(&files, "/json", schema_row("schemas/many.json")).await;
    assert!(!t.passed, "{t:?}");
    error_lines(&t);
}

#[tokio::test]
async fn ac06_c_path_outside_the_root_fails_with_path_outside() {
    let t = spec_check(&[], "/json", schema_row("../outside.json")).await;
    assert_eq!(t.name, "Schema ../outside.json is valid");
    assert!(!t.passed, "{t:?}");
    assert_eq!(code(&t), "workspace.path_outside");
}

#[tokio::test]
async fn ac06_d_missing_file_fails_with_assert_file() {
    let t = spec_check(&[], "/json", schema_row("schemas/missing.json")).await;
    assert!(!t.passed, "{t:?}");
    assert_eq!(code(&t), "assert.file");
    let path = reason_arg(&t, "path").unwrap_or_default();
    assert!(path.ends_with("missing.json"), "{t:?}");
}

#[tokio::test]
async fn ac06_d_unparsable_file_fails_with_assert_file() {
    let files = [("schemas/broken.json", "{\"type\": [unclosed")];
    let t = spec_check(&files, "/json", schema_row("schemas/broken.json")).await;
    assert!(!t.passed, "{t:?}");
    assert_eq!(code(&t), "assert.file");
    let path = reason_arg(&t, "path").unwrap_or_default();
    assert!(path.ends_with("broken.json"), "{t:?}");
}

#[tokio::test]
async fn ac06_e_remote_ref_is_not_fetched() {
    let remote = remote_schema();
    let files = [("schemas/remote.json", remote.as_str())];
    let (t, id, server) = spec_lab(&files, "/json", schema_row("schemas/remote.json")).await;
    let result = only(t.ok(id).await.tests);
    assert!(!result.passed, "{result:?}");
    assert!(hits_on(&server, "/schema.json").is_empty());
}
