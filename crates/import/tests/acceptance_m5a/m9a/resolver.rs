//! AC-09.f, AC-10.a–h: one `$ref` resolver for importer and lint; operations listed in
//! document order; `generate` = `from_value` plus the request and folder origins; the
//! `openapi` link of `extra` is never reported as dropped by the HAR / OpenAPI exporters.

use std::fs;
use std::path::Path;

use sendrook_import::ImportError;
use sendrook_import::openapi::{
    Generated, OperationRef, RefIssue, decode, from_value, generate, operation_key, operations,
    refs, resolve,
};
use sendrook_model::{Collection, Extra, Id, Item};
use serde_json::{Value, json};

use super::PETS_V1;
use super::common::renumber;

fn pets() -> Value {
    decode(PETS_V1.as_bytes()).unwrap()
}

/// Ids of the requests of `items` with their names, in tree order.
fn requests(items: &[Item]) -> Vec<(Id, String)> {
    items
        .iter()
        .flat_map(|i| match i {
            Item::Request(r) => vec![(r.id, r.name.clone())],
            Item::Folder(f) => requests(&f.items),
        })
        .collect()
}

#[test]
fn ac09_f_spec_crate_has_no_second_resolver() {
    fn walk(dir: &Path, hits: &mut Vec<String>) {
        for e in fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                walk(&p, hits);
            } else if fs::read_to_string(&p).is_ok_and(|t| t.contains("MAX_REF_CHAIN")) {
                hits.push(p.display().to_string());
            }
        }
    }
    let spec = Path::new(env!("CARGO_MANIFEST_DIR")).join("../spec");
    assert!(spec.join("src").is_dir(), "{}", spec.display());
    let mut hits = vec![];
    walk(&spec, &mut hits);
    assert!(hits.is_empty(), "{hits:?}");
}

#[test]
fn ac10_a_resolver_api_is_public_with_the_contract_signatures() {
    let _: for<'a> fn(&'a Value, &str) -> Result<&'a Value, RefIssue> = resolve;
    let _: fn(&Value) -> Vec<(String, String, RefIssue)> = refs;
    let _: fn(&Value) -> Vec<OperationRef<'_>> = operations;
    let _: fn(&str, &str) -> String = operation_key;
    let _: fn(&Value) -> Result<Generated, ImportError> = generate;
    let root = pets();
    let ops = operations(&root);
    let first: &OperationRef<'_> = &ops[0];
    let (_, _, _, _): (&'static str, &String, &String, &Value) =
        (first.method, &first.path, &first.pointer, first.op);
    let g = generate(&root).unwrap();
    let _: &sendrook_import::Imported = &g.imported;
    let _: [&Vec<(Id, String)>; 2] = [&g.origins, &g.tags];
}

#[test]
fn ac10_b_from_value_equals_the_imported_part_of_generate() {
    let root = pets();
    let plain = renumber(from_value(&root).unwrap());
    let generated = renumber(generate(&root).unwrap().imported);
    assert_eq!(plain, generated);
    assert_eq!(plain.collections.len(), 1);
}

#[test]
fn ac10_c_operations_in_paths_and_method_order_with_pointers() {
    let root = pets();
    let got: Vec<(&str, String, String)> = operations(&root)
        .into_iter()
        .map(|o| (o.method, o.path, o.pointer))
        .collect();
    assert_eq!(
        got,
        [
            ("get", "/pets".to_string(), "/paths/~1pets/get".to_string()),
            (
                "post",
                "/pets".to_string(),
                "/paths/~1pets/post".to_string()
            ),
            (
                "get",
                "/pets/{id}".to_string(),
                "/paths/~1pets~1{id}/get".to_string()
            ),
        ]
    );
    let ops = operations(&root);
    assert_eq!(ops[2].op["operationId"], json!("getPet"));
}

#[test]
fn ac10_d_origins_and_tags_match_the_generated_ids() {
    let g = generate(&pets()).unwrap();
    let coll = &g.imported.collections[0];
    let by_name: Vec<(Id, String)> = requests(&coll.items);
    let want: Vec<(Id, String)> = [
        ("List pets", "GET /pets"),
        ("Create pet", "POST /pets"),
        ("Get pet", "GET /pets/{id}"),
    ]
    .iter()
    .map(|(name, key)| {
        let id = by_name
            .iter()
            .find(|(_, n)| n == name)
            .unwrap_or_else(|| panic!("no {name}: {by_name:?}"))
            .0;
        (id, key.to_string())
    })
    .collect();
    let mut origins = g.origins.clone();
    origins.sort();
    let mut want = want;
    want.sort();
    assert_eq!(origins, want);
    let folder = coll
        .items
        .iter()
        .find_map(|i| match i {
            Item::Folder(f) if f.name == "pets" => Some(f.id),
            _ => None,
        })
        .expect("no folder pets");
    assert_eq!(g.tags, [(folder, "pets".to_string())]);
}

#[test]
fn ac10_e_operation_key_is_upper_method_and_path() {
    assert_eq!(operation_key("get", "/users/{id}"), "GET /users/{id}");
}

#[test]
fn ac10_f_path_item_ref_operations_are_listed() {
    let root = json!({
        "openapi": "3.1.0",
        "info": {"title": "P", "version": "1"},
        "paths": {"/p": {"$ref": "#/components/pathItems/P"}},
        "components": {"pathItems": {"P": {"get": {"operationId": "getP", "responses": {"200": {"description": "OK"}}}}}},
    });
    let got: Vec<(&str, String)> = operations(&root)
        .into_iter()
        .map(|o| (o.method, o.path))
        .collect();
    assert_eq!(got, [("get", "/p".to_string())]);
}

#[test]
fn ac10_g_resolve_reports_missing_cycle_and_external() {
    let root = json!({
        "components": {"schemas": {
            "A": {"$ref": "#/components/schemas/B"},
            "B": {"$ref": "#/components/schemas/A"},
            "C": {"type": "string"},
        }},
    });
    assert_eq!(resolve(&root, "#/nope"), Err(RefIssue::Missing));
    assert_eq!(
        resolve(&root, "#/components/schemas/A"),
        Err(RefIssue::Cycle)
    );
    assert_eq!(resolve(&root, "./x.yaml#/a"), Err(RefIssue::External));
    assert_eq!(
        resolve(&root, "#/components/schemas/C"),
        Ok(&json!({"type": "string"}))
    );
}

fn link(extra: &mut Extra, value: Value) {
    extra.insert("openapi".into(), value);
}

fn linked(items: &mut [Item]) {
    for item in items {
        match item {
            Item::Folder(f) => {
                link(&mut f.extra, json!({"tag": "pets"}));
                linked(&mut f.items);
            }
            Item::Request(r) => link(
                &mut r.extra,
                json!({"operation": "GET /pets", "sync": {"name": "0123456789abcdef"}}),
            ),
        }
    }
}

#[test]
fn ac10_h_exporters_never_report_the_openapi_link_as_dropped() {
    let mut collection: Collection = generate(&pets()).unwrap().imported.collections[0].clone();
    link(
        &mut collection.extra,
        json!({"spec": "specs/pets.yaml", "spec_hash": "0123456789abcdef", "sync": {}}),
    );
    linked(&mut collection.items);
    for exported in [
        sendrook_import::export::har::export(&collection, &[]),
        sendrook_import::export::openapi::export(&collection, &[]),
    ] {
        let dropped: Vec<_> = exported
            .warnings
            .iter()
            .filter(|d| {
                d.code == "export.field_dropped"
                    && (d.message.contains("openapi")
                        || d.args
                            .iter()
                            .any(|(k, v)| k != "format" && v.contains("openapi")))
            })
            .collect();
        assert!(dropped.is_empty(), "{dropped:?}");
    }
}
