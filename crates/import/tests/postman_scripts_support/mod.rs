//! Fixtures and lookups for the Postman script import/export tests.

use std::path::Path;

use sendrook_import::{ImportFormat, Imported, parse};
use sendrook_model::{Collection, Diagnostic, Folder, Item, Request, Scripts};
use serde_json::{Value, json};

/// The three lines of the `test` event of `Get` in `old.postman_collection.json`.
pub const GET_TEST_LINES: [&str; 3] = [
    "pm.test(\"is 200\", function () {",
    "  pm.response.to.have.status(200);",
    "});",
];

pub const OLD_PRE_REQUEST: &str = "pm.environment.set(\"seen\", \"1\");";

pub fn old_json() -> Value {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/postman/old.postman_collection.json");
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}

pub fn import(json: &Value) -> Imported {
    parse(
        ImportFormat::PostmanCollection,
        &serde_json::to_vec(json).unwrap(),
    )
    .unwrap()
}

/// `old.postman_collection.json` imported; its only collection.
pub fn old() -> (Collection, Vec<Diagnostic>) {
    let mut imported = import(&old_json());
    assert_eq!(imported.collections.len(), 1);
    (imported.collections.remove(0), imported.warnings)
}

/// The beforeQuery event of `Get`, as written in the fixture.
pub fn before_query_event() -> Value {
    old_json()["item"][0]["event"][1].clone()
}

/// The `old.postman_collection.json` tree with its scripts set typed by hand (and no
/// `extra.scripts`), so export tests do not depend on the importer: collection
/// pre-request, `Get` post-response plus the beforeQuery event kept.
pub fn old_typed() -> Collection {
    let (mut c, _) = old();
    c.extra.remove("scripts");
    c.scripts = Scripts {
        pre_request: OLD_PRE_REQUEST.into(),
        ..Scripts::default()
    };
    let Some(get) = c.items.iter_mut().find_map(|i| match i {
        Item::Request(r) if r.name == "Get" => Some(r),
        _ => None,
    }) else {
        panic!("no request Get");
    };
    get.extra.remove("scripts");
    get.scripts = Scripts {
        post_response: GET_TEST_LINES.join("\n"),
        postman_events: vec![before_query_event()],
        ..Scripts::default()
    };
    c
}

/// A v2.1 collection: folder `Users` with a prerequest event, holding request `Plain`
/// without any event.
pub fn folder_json() -> Value {
    json!({
        "info": {
            "name": "Nested",
            "schema": "https://schema.getpostman.com/json/collection/v2.1.0/collection.json"
        },
        "item": [{
            "name": "Users",
            "event": [{
                "listen": "prerequest",
                "script": {"type": "text/javascript", "exec": "pm.variables.set(\"page\", \"2\");"}
            }],
            "item": [{
                "name": "Plain",
                "request": {"method": "GET", "url": "{{baseUrl}}/plain"}
            }]
        }]
    })
}

pub fn request<'a>(items: &'a [Item], name: &str) -> &'a Request {
    fn find<'a>(items: &'a [Item], name: &str) -> Option<&'a Request> {
        items.iter().find_map(|i| match i {
            Item::Request(r) if r.name == name => Some(r),
            Item::Request(_) => None,
            Item::Folder(f) => find(&f.items, name),
        })
    }
    find(items, name).unwrap_or_else(|| panic!("no request {name}"))
}

pub fn folder<'a>(items: &'a [Item], name: &str) -> &'a Folder {
    items
        .iter()
        .find_map(|i| match i {
            Item::Folder(f) if f.name == name => Some(f),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no folder {name}"))
}

/// The exported JSON item named `name`, searched through folders.
pub fn exported_item<'a>(items: &'a Value, name: &str) -> &'a Value {
    fn find<'a>(items: &'a Value, name: &str) -> Option<&'a Value> {
        items.as_array()?.iter().find_map(|i| {
            if i["name"] == name {
                Some(i)
            } else {
                find(&i["item"], name)
            }
        })
    }
    find(items, name).unwrap_or_else(|| panic!("no exported item {name}"))
}

/// `export.field_dropped` warnings whose `field` argument is `scripts`.
pub fn scripts_dropped(warnings: &[Diagnostic]) -> Vec<&Diagnostic> {
    warnings
        .iter()
        .filter(|d| {
            d.code == "export.field_dropped"
                && d.args.get("field").map(String::as_str) == Some("scripts")
        })
        .collect()
}
