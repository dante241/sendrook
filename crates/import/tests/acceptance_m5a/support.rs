//! The shared `old.postman_collection.json` and lookups over imports and exports.

#![allow(dead_code)]

use sendrook_import::{ImportFormat, Imported, parse};
use sendrook_model::{Collection, Diagnostic, Item, Request};

pub const OLD_POSTMAN: &str = r#"{
  "info": {
    "name": "Old API",
    "schema": "https://schema.getpostman.com/json/collection/v2.1.0/collection.json"
  },
  "event": [
    { "listen": "prerequest", "script": { "type": "text/javascript", "exec": ["pm.environment.set(\"seen\", \"1\");"] } }
  ],
  "item": [
    {
      "name": "Get",
      "event": [
        { "listen": "test", "script": { "type": "text/javascript", "exec": ["pm.test(\"is 200\", function () {", "  pm.response.to.have.status(200);", "});"] } },
        { "listen": "beforeQuery", "script": { "type": "text/javascript", "exec": ["odd();"] } }
      ],
      "request": { "method": "GET", "url": "{{baseUrl}}/plain" }
    }
  ]
}"#;

pub const GET_EXEC: [&str; 3] = [
    "pm.test(\"is 200\", function () {",
    "  pm.response.to.have.status(200);",
    "});",
];

pub fn old() -> Imported {
    parse(ImportFormat::PostmanCollection, OLD_POSTMAN.as_bytes()).unwrap()
}

pub fn old_api(imported: &Imported) -> &Collection {
    imported
        .collections
        .iter()
        .find(|c| c.name == "Old API")
        .expect("no Old API collection")
}

pub fn request<'a>(items: &'a [Item], name: &str) -> &'a Request {
    items
        .iter()
        .find_map(|i| match i {
            Item::Request(r) if r.name == name => Some(r),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no request {name}"))
}

pub fn with_code<'a>(warnings: &'a [Diagnostic], code: &str) -> Vec<&'a Diagnostic> {
    warnings.iter().filter(|w| w.code == code).collect()
}

pub fn arg<'a>(d: &'a Diagnostic, key: &str) -> Option<&'a str> {
    d.args.get(key).map(String::as_str)
}

/// The exported Postman item named `name` (top level).
pub fn exported_item<'a>(doc: &'a serde_json::Value, name: &str) -> &'a serde_json::Value {
    doc["item"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["name"] == name)
        .unwrap_or_else(|| panic!("no exported item {name}"))
}
