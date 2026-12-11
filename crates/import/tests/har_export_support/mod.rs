//! Fixtures and lookups for the HAR export suite.

use std::path::{Path, PathBuf};

use sendrook_import::export::har::export;
use sendrook_import::export::postman::ExampleIn;
use sendrook_model::{
    Collection, Diagnostic, Example, ExampleBody, ExampleResponse, Exported, Extra, HttpVersion,
    Id, Item, from_yaml,
};
use serde_json::Value;

/// Request names of `cv_api.yaml` in tree order.
pub const CV_ORDER: [&str; 8] = [
    "List users",
    "Get user",
    "Create user",
    "List users (copy)",
    "Login",
    "Upload",
    "Legacy",
    "Ping",
];

/// The body of the one saved example (of `List users`).
pub const EXAMPLE_BODY: &str = r#"[{"id":1}]"#;

pub fn path(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/har_export")
        .join(name)
}

pub fn collection(name: &str) -> Collection {
    from_yaml(&std::fs::read_to_string(path(name)).unwrap()).unwrap()
}

fn request_id(items: &[Item], name: &str) -> Option<Id> {
    items.iter().find_map(|i| match i {
        Item::Request(r) if r.name == name => Some(r.id),
        Item::Request(_) => None,
        Item::Folder(f) => request_id(&f.items, name),
    })
}

/// The `200 OK` example of `List users`; its `Set-Cookie` is already masked.
pub fn list_users_example(collection: &Collection) -> Example {
    Example {
        id: Id::new(),
        request_id: request_id(&collection.items, "List users").unwrap(),
        name: "OK".into(),
        response: ExampleResponse {
            status: 200,
            reason: "OK".into(),
            version: HttpVersion::Http11,
            headers: vec![
                ("Content-Type".into(), "application/json".into()),
                ("Set-Cookie".into(), "***".into()),
            ],
            body: ExampleBody::File {
                path: "examples/ok.json".into(),
            },
            extra: Extra::new(),
        },
        extra: Extra::new(),
    }
}

/// `cv_api.yaml` exported with its example, and the parsed HAR.
pub fn cv_api() -> (Exported, Value) {
    let collection = collection("cv_api.yaml");
    let example = list_users_example(&collection);
    let exported = export(
        &collection,
        &[ExampleIn {
            example: &example,
            body: Some(EXAMPLE_BODY),
        }],
    );
    let har = serde_json::from_str(&exported.text).unwrap();
    (exported, har)
}

/// `name` exported without examples, and the parsed HAR.
pub fn plain(name: &str) -> (Exported, Value) {
    let exported = export(&collection(name), &[]);
    let har = serde_json::from_str(&exported.text).unwrap();
    (exported, har)
}

pub fn entries(har: &Value) -> &Vec<Value> {
    har["log"]["entries"].as_array().unwrap()
}

/// The entry of the request at `CV_ORDER` position of `name`.
pub fn cv_entry<'a>(har: &'a Value, name: &str) -> &'a Value {
    let at = CV_ORDER.iter().position(|n| *n == name).unwrap();
    &entries(har)[at]
}

/// Value of the `name`/`value` pair list `list` (headers, queryString) for `name`.
pub fn pair<'a>(list: &'a Value, name: &str) -> Option<&'a str> {
    list.as_array()?
        .iter()
        .find(|h| {
            h["name"]
                .as_str()
                .is_some_and(|n| n.eq_ignore_ascii_case(name))
        })
        .and_then(|h| h["value"].as_str())
}

pub fn warnings<'a>(exported: &'a Exported, code: &str) -> Vec<&'a Diagnostic> {
    let found: Vec<_> = exported
        .warnings
        .iter()
        .filter(|w| w.code == code)
        .collect();
    for w in &found {
        assert!(
            w.args.get("location").is_some_and(|l| !l.is_empty()),
            "{code} without location: {w:?}"
        );
    }
    found
}

/// Compares `text` with the golden file `name`; `SENDROOK_BLESS=1` rewrites it.
pub fn assert_golden(name: &str, text: &str) {
    let file = path(name);
    if std::env::var_os("SENDROOK_BLESS").is_some_and(|v| v == "1") {
        std::fs::write(&file, text).unwrap();
        return;
    }
    let want = std::fs::read_to_string(&file)
        .unwrap_or_else(|e| panic!("{}: {e} (run with SENDROOK_BLESS=1)", file.display()));
    assert_eq!(text, want, "golden {} differs", file.display());
}
