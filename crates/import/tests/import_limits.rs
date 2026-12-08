//! T22 (AC-06): hostile OpenAPI / Insomnia v4 input imports within 2 s without
//! hanging or overflowing the stack, and what is cut short is reported as a warning.

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use sendrook_import::{ImportError, Imported, insomnia, openapi};
use sendrook_model::{Item, Request};
use serde_json::{Map, Value, json};

const LIMIT: Duration = Duration::from_secs(2);

/// Runs `parse` on its own thread; a hang past `LIMIT` fails instead of blocking.
/// An unbounded recursion overflows the worker's stack, which aborts the whole
/// test binary — still a failure.
fn within_limit(bytes: Vec<u8>, parse: fn(&[u8]) -> Result<Imported, ImportError>) -> Imported {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let _ = tx.send(parse(&bytes));
    });
    match rx.recv_timeout(LIMIT) {
        Ok(result) => result.unwrap_or_else(|e| panic!("import failed: {e:?}")),
        Err(mpsc::RecvTimeoutError::Timeout) => panic!("import did not finish within {LIMIT:?}"),
        Err(mpsc::RecvTimeoutError::Disconnected) => panic!("import thread died"),
    }
}

fn requests(items: &[Item]) -> Vec<&Request> {
    items
        .iter()
        .flat_map(|item| match item {
            Item::Folder(f) => requests(&f.items),
            Item::Request(r) => vec![r],
        })
        .collect()
}

fn folder_names(items: &[Item]) -> Vec<&str> {
    items
        .iter()
        .flat_map(|item| match item {
            Item::Folder(f) => {
                let mut names = vec![f.name.as_str()];
                names.extend(folder_names(&f.items));
                names
            }
            Item::Request(_) => vec![],
        })
        .collect()
}

fn count<'a>(names: impl IntoIterator<Item = &'a str>, name: &str) -> usize {
    names.into_iter().filter(|n| *n == name).count()
}

fn repo_file(path: &str) -> String {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    std::fs::read_to_string(root.join(path)).unwrap_or_else(|e| panic!("{path}: {e}"))
}

/// The codes listed in the engine's `WARNING_CODES`.
fn registered_codes() -> BTreeSet<String> {
    let error_rs = repo_file("crates/engine/src/error.rs");
    let start = error_rs
        .find("pub const WARNING_CODES")
        .expect("WARNING_CODES in error.rs");
    let list = &error_rs[start..];
    let list = &list[list.find('[').expect("start of WARNING_CODES")..];
    let list = &list[..list.find("];").expect("end of WARNING_CODES")];
    list.split('"')
        .skip(1)
        .step_by(2)
        .map(String::from)
        .collect()
}

fn warning_codes(imported: &Imported) -> BTreeSet<&str> {
    imported.warnings.iter().map(|w| w.code.as_str()).collect()
}

/// `imported` has a warning; every warning code is registered in `WARNING_CODES`
/// (`crates/engine/tests/i18n_codes.rs` requires en + vi messages for each of those);
/// and some code is one that the clean `baseline` import does not emit.
fn assert_new_registered_warning(imported: &Imported, baseline: &Imported) {
    let codes = warning_codes(imported);
    assert!(!codes.is_empty(), "no warning: {:?}", imported.warnings);
    let registered = registered_codes();
    for code in &codes {
        assert!(registered.contains(*code), "WARNING_CODES lacks {code}");
    }
    let clean = warning_codes(baseline);
    assert!(
        codes.iter().any(|c| !clean.contains(c)),
        "every warning code {codes:?} is also emitted for the clean input {clean:?}"
    );
}

/// Fluent message ids of every `.ftl` file in `locales/<lang>` (an identifier at
/// the start of a line, then `=`).
fn locale_ids(lang: &str) -> BTreeSet<String> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../locales")
        .join(lang);
    let mut ids = BTreeSet::new();
    for entry in std::fs::read_dir(&dir).unwrap_or_else(|e| panic!("{dir:?}: {e}")) {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == "ftl") {
            let source = std::fs::read_to_string(&path).unwrap();
            ids.extend(
                source
                    .lines()
                    .filter(|l| l.starts_with(|c: char| c.is_ascii_alphabetic() || c == '-'))
                    .filter_map(|l| l.split_once('='))
                    .map(|(id, _)| id.trim().to_owned()),
            );
        }
    }
    ids
}

#[test]
fn locale_message_ids_match_between_en_and_vi() {
    let (en, vi) = (locale_ids("en"), locale_ids("vi"));
    assert!(!en.is_empty());
    let only_en: Vec<_> = en.difference(&vi).collect();
    let only_vi: Vec<_> = vi.difference(&en).collect();
    assert!(
        only_en.is_empty() && only_vi.is_empty(),
        "only in en: {only_en:?}; only in vi: {only_vi:?}"
    );
}

// ---- OpenAPI ----

/// OpenAPI 3.0: schemas `S0..S{n-1}`, each with 5 properties `$ref`-ing the next
/// schema (the last one's properties are strings); one operation's body uses `S0`.
fn chained_schemas_spec(n: usize) -> Vec<u8> {
    let mut schemas = Map::new();
    for i in 0..n {
        let prop = if i + 1 < n {
            json!({"$ref": format!("#/components/schemas/S{}", i + 1)})
        } else {
            json!({"type": "string"})
        };
        let props: Map<String, Value> = (0..5).map(|p| (format!("p{p}"), prop.clone())).collect();
        schemas.insert(
            format!("S{i}"),
            json!({"type": "object", "properties": props}),
        );
    }
    serde_json::to_vec(&json!({
        "openapi": "3.0.3",
        "info": {"title": "Chain", "version": "1"},
        "paths": {
            "/chain": {
                "post": {
                    "summary": "Send chain",
                    "requestBody": {
                        "content": {
                            "application/json": {
                                "schema": {"$ref": "#/components/schemas/S0"}
                            }
                        }
                    },
                    "responses": {"200": {"description": "ok"}}
                }
            }
        },
        "components": {"schemas": schemas}
    }))
    .unwrap()
}

#[test]
fn openapi_chained_schemas_document_is_at_most_64_kib() {
    let bytes = chained_schemas_spec(100);
    assert!(bytes.len() <= 64 * 1024, "{} bytes", bytes.len());
}

#[test]
fn openapi_chained_schemas_import_within_limit_with_a_registered_warning() {
    let imported = within_limit(chained_schemas_spec(100), openapi::parse);
    // Same shape with 3 schemas: a small example that needs no cutting short.
    let small = within_limit(chained_schemas_spec(3), openapi::parse);
    assert_new_registered_warning(&imported, &small);
}

// ---- Insomnia v4 ----

fn insomnia_v4(resources: Value) -> Vec<u8> {
    serde_json::to_vec(&json!({
        "_type": "export",
        "__export_format": 4,
        "resources": resources,
    }))
    .unwrap()
}

fn group(id: &str, parent: &str, name: &str) -> Value {
    json!({"_id": id, "parentId": parent, "_type": "request_group", "name": name})
}

/// Workspace `w` with a normal folder `Orders` holding request `List orders`.
fn normal_resources() -> Vec<Value> {
    vec![
        json!({"_id": "w", "_type": "workspace", "name": "Shop"}),
        group("fld_orders", "w", "Orders"),
        json!({
            "_id": "req_1",
            "parentId": "fld_orders",
            "_type": "request",
            "name": "List orders",
            "method": "GET",
            "url": "https://shop.test/orders",
        }),
    ]
}

/// The non-duplicate, non-cycle resources (`Orders`, `List orders`) are each
/// imported once.
fn assert_normal_resources_once(imported: &Imported) {
    let reqs: Vec<&str> = imported
        .collections
        .iter()
        .flat_map(|c| requests(&c.items))
        .map(|r| r.name.as_str())
        .collect();
    assert_eq!(count(reqs.iter().copied(), "List orders"), 1, "{reqs:?}");
    assert_eq!(count(folder_names_of(imported), "Orders"), 1);
}

fn folder_names_of(imported: &Imported) -> Vec<&str> {
    imported
        .collections
        .iter()
        .flat_map(|c| folder_names(&c.items))
        .collect()
}

/// The same shape without duplicate ids or cycles: every group hangs off `w`.
fn clean_export() -> Imported {
    let mut resources = normal_resources();
    resources.extend([
        group("x", "w", "Dup one"),
        group("y", "w", "Dup two"),
        group("c1", "w", "Cycle one"),
        group("c2", "w", "Cycle two"),
    ]);
    within_limit(insomnia_v4(Value::Array(resources)), insomnia::parse)
}

#[test]
fn insomnia_duplicate_id_and_parent_cycle_import_within_limit_with_a_warning() {
    let mut resources = normal_resources();
    resources.extend([
        group("x", "w", "Dup one"),
        group("x", "x", "Dup two"),
        group("c1", "c2", "Cycle one"),
        group("c2", "c1", "Cycle two"),
    ]);
    let imported = within_limit(insomnia_v4(Value::Array(resources)), insomnia::parse);
    assert_normal_resources_once(&imported);
    let folders = folder_names_of(&imported);
    let dups =
        count(folders.iter().copied(), "Dup one") + count(folders.iter().copied(), "Dup two");
    assert!(dups <= 1, "both `_id: x` groups placed: {folders:?}");
    assert_new_registered_warning(&imported, &clean_export());
}

#[test]
fn insomnia_two_group_parent_cycle_import_within_limit_with_a_warning() {
    let mut resources = normal_resources();
    resources.extend([
        group("c1", "c2", "Cycle one"),
        group("c2", "c1", "Cycle two"),
    ]);
    let imported = within_limit(insomnia_v4(Value::Array(resources)), insomnia::parse);
    assert_normal_resources_once(&imported);
    assert_new_registered_warning(&imported, &clean_export());
}
