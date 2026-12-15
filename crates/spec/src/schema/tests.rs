// Types used below, quoted from M9A-CONTEXT.md:513 (Hợp đồng chung › crate `sendrook-spec`):
// "`pub fn parse(text: &str) -> Result<(serde_json::Value, schema::Dialect), SpecError>`"
// "`Dialect { V30, V31 }` derive `Debug, Clone, Copy, PartialEq, Eq`;
//  `SchemaIssue { pointer: String, code: &'static str, args: BTreeMap<String,String> }`"

use serde_json::{Value, json};

use crate::fixture::USERS_SPEC;

use super::*;

/// Asserts exactly one issue, at `pointer` with `code` and exactly the `args` pairs.
fn assert_one(found: &[SchemaIssue], pointer: &str, code: &str, args: &[(&str, &str)]) {
    assert_eq!(found.len(), 1, "{found:?}");
    let issue = &found[0];
    assert_eq!(issue.pointer, pointer, "{found:?}");
    assert_eq!(issue.code, code, "{found:?}");
    assert_eq!(issue.args.len(), args.len(), "{found:?}");
    for (k, v) in args {
        assert_eq!(issue.args[*k], *v, "{found:?}");
    }
}

fn info() -> Value {
    json!({"title": "T", "version": "1"})
}

#[test]
fn external_schema_urls_are_not_fetched() {
    // Offline run: URLs inside the spec that do not exist are never loaded and the check
    // finishes with a valid document reported clean.
    let root = json!({
        "openapi": "3.1.0",
        "info": info(),
        "paths": {},
        "components": {"schemas": {"Pet": {
            "$id": "https://example.invalid/pet",
            "$ref": "https://example.invalid/pet.json",
            "type": "object"
        }}}
    });
    assert!(validate(&root, Dialect::V31).is_empty());
}

#[test]
fn v30_parameter_without_in_is_one_required_issue() {
    let root = json!({
        "openapi": "3.0.3",
        "info": info(),
        "paths": {"/pets": {"get": {
            "parameters": [{"name": "limit", "schema": {"type": "integer"}}],
            "responses": {"200": {"description": "ok"}}
        }}}
    });
    assert_one(
        &validate(&root, Dialect::V30),
        "/paths/~1pets/get/parameters/0",
        "spec.schema_required",
        &[("property", "in")],
    );
}

#[test]
fn v30_integer_info_version_is_one_type_issue() {
    let root = json!({
        "openapi": "3.0.3",
        "info": {"title": "T", "version": 1},
        "paths": {}
    });
    assert_one(
        &validate(&root, Dialect::V30),
        "/info/version",
        "spec.schema_type",
        &[("want", "string"), ("got", "integer")],
    );
}

#[test]
fn required_properties_of_one_pointer_merge_alphabetically() {
    let root = json!({"openapi": "3.0.3", "info": {}, "paths": {}});
    assert_one(
        &validate(&root, Dialect::V30),
        "/info",
        "spec.schema_required",
        &[("property", "title, version")],
    );
}

#[test]
fn leaf_with_a_deeper_leaf_under_its_pointer_is_dropped() {
    let root = json!({
        "openapi": "3.0.3",
        "info": info(),
        "paths": {"/p": {"get": {
            "parameters": [{"name": "a", "schema": {"type": 5}}],
            "responses": {"200": {"description": "ok"}}
        }}}
    });
    let found = validate(&root, Dialect::V30);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].pointer, "/paths/~1p/get/parameters/0/schema/type");
    assert_eq!(found[0].code, "spec.schema_type");
}

#[test]
fn property_required_by_several_branches_is_listed_once() {
    // Each security scheme branch requires `type`, so `type` comes from several leaves.
    let root = json!({
        "openapi": "3.0.3",
        "info": info(),
        "paths": {},
        "components": {"securitySchemes": {"a": {}}}
    });
    assert_one(
        &validate(&root, Dialect::V30),
        "/components/securitySchemes/a",
        "spec.schema_required",
        &[(
            "property",
            "flows, in, name, openIdConnectUrl, scheme, type",
        )],
    );
}

#[test]
fn v31_unknown_schema_type_is_one_issue() {
    let root = json!({
        "openapi": "3.1.0",
        "info": info(),
        "paths": {},
        "components": {"schemas": {"Pet": {"type": "objekt"}}}
    });
    let found = validate(&root, Dialect::V31);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].pointer, "/components/schemas/Pet/type");
    assert!(found[0].code.starts_with("spec.schema_"), "{found:?}");
}

#[test]
fn users_spec_empty_responses_has_an_issue() {
    let (root, dialect) = crate::parse(USERS_SPEC).unwrap();
    let found = validate(&root, dialect);
    assert!(
        found
            .iter()
            .any(|i| i.pointer == "/paths/~1users~1{id}/delete/responses"),
        "{found:?}"
    );
}
