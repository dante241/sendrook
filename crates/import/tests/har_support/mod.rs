//! HAR inputs built in code and lookups into imported collections.
#![allow(dead_code)]

use std::path::{Path, PathBuf};

use sendrook_import::{ImportFormat, Imported, ImportedExample, parse_file};
use sendrook_model::{Collection, Folder, Item, Request};
use serde_json::{Value, json};

use crate::common::{assert_golden, renumber};

/// The 8-byte PNG signature, base64-encoded.
pub const PNG_BASE64: &str = "iVBORw0KGgo=";
pub const PNG_BYTES: [u8; 8] = [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A];

pub fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/har")
}

fn header(name: &str, value: &str) -> Value {
    json!({ "name": name, "value": value })
}

fn response(status: u16, text: &str, headers: Value, content: Value) -> Value {
    json!({
        "status": status, "statusText": text, "httpVersion": "HTTP/2",
        "headers": headers, "cookies": [], "content": content,
        "redirectURL": "", "headersSize": -1, "bodySize": -1
    })
}

/// One HAR entry; `post` is the optional `postData`.
pub fn entry(method: &str, url: &str, headers: Value, post: Option<Value>, resp: Value) -> Value {
    let mut request = json!({
        "method": method, "url": url, "httpVersion": "HTTP/2",
        "headers": headers, "queryString": [], "cookies": [],
        "headersSize": -1, "bodySize": -1
    });
    if let Some(post) = post {
        request["postData"] = post;
    }
    json!({
        "startedDateTime": "2026-12-01T10:00:00.000Z", "time": 12,
        "request": request, "response": resp, "cache": {},
        "timings": { "send": 1, "wait": 10, "receive": 1 }
    })
}

/// A HAR 1.2 document holding `entries`.
pub fn har(entries: Vec<Value>) -> Vec<u8> {
    let doc = json!({
        "log": {
            "version": "1.2",
            "creator": { "name": "WebInspector", "version": "537.36" },
            "entries": entries
        }
    });
    serde_json::to_vec_pretty(&doc).unwrap_or_default()
}

/// `checkout.har`: `GET /cart?page=2` and `POST /checkout` on `api.shop.test`, then
/// `GET /logo.png` on `cdn.shop.test`; 2 + 1 pseudo-headers across the entries.
pub fn checkout() -> Vec<u8> {
    let json_body =
        |text: &str| json!({ "size": text.len(), "mimeType": "application/json", "text": text });
    har(vec![
        entry(
            "GET",
            "https://api.shop.test/cart?page=2",
            json!([
                header(":authority", "api.shop.test"),
                header(":method", "GET"),
                header("Accept", "application/json"),
                header("Cookie", "sid=abc123"),
            ]),
            None,
            response(
                200,
                "OK",
                json!([header("Content-Type", "application/json")]),
                json_body(r#"{"items":[]}"#),
            ),
        ),
        entry(
            "POST",
            "https://api.shop.test/checkout",
            json!([
                header(":path", "/checkout"),
                header("Content-Type", "application/json"),
            ]),
            Some(json!({ "mimeType": "application/json", "text": r#"{"cart":1}"# })),
            response(
                201,
                "Created",
                json!([header("Content-Type", "application/json")]),
                json_body(r#"{"order":7}"#),
            ),
        ),
        entry(
            "GET",
            "https://cdn.shop.test/logo.png",
            json!([header("Accept", "image/png")]),
            None,
            response(
                200,
                "OK",
                json!([header("Content-Type", "image/png")]),
                json!({ "size": 8, "mimeType": "image/png", "text": PNG_BASE64, "encoding": "base64" }),
            ),
        ),
    ])
}

/// A single `POST` entry carrying `post` as its `postData`.
pub fn single_post(post: Value) -> Vec<u8> {
    har(vec![entry(
        "POST",
        "https://api.shop.test/form",
        json!([]),
        Some(post),
        response(
            204,
            "No Content",
            json!([]),
            json!({ "size": 0, "mimeType": "" }),
        ),
    )])
}

/// A single `GET url` entry answered with `status`/`status_text` and `content`.
pub fn single_get(url: &str, status: u16, status_text: &str, content: Value) -> Vec<u8> {
    har(vec![entry(
        "GET",
        url,
        json!([]),
        None,
        response(status, status_text, json!([]), content),
    )])
}

pub fn only_collection(imported: &Imported) -> &Collection {
    assert_eq!(imported.collections.len(), 1, "{imported:?}");
    &imported.collections[0]
}

pub fn folders(items: &[Item]) -> Vec<&Folder> {
    items
        .iter()
        .filter_map(|i| match i {
            Item::Folder(f) => Some(f),
            Item::Request(_) => None,
        })
        .collect()
}

pub fn requests(items: &[Item]) -> Vec<&Request> {
    items
        .iter()
        .flat_map(|i| match i {
            Item::Request(r) => vec![r],
            Item::Folder(f) => requests(&f.items),
        })
        .collect()
}

pub fn request<'a>(imported: &'a Imported, name: &str) -> &'a Request {
    requests(&only_collection(imported).items)
        .into_iter()
        .find(|r| r.name == name)
        .unwrap_or_else(|| panic!("no request {name}"))
}

pub fn examples_of<'a>(imported: &'a Imported, request: &Request) -> Vec<&'a ImportedExample> {
    imported
        .examples
        .iter()
        .filter(|e| e.example.request_id == request.id)
        .collect()
}

pub fn codes<'a>(imported: &'a Imported, code: &str) -> Vec<&'a sendrook_model::Diagnostic> {
    imported
        .warnings
        .iter()
        .filter(|w| w.code == code)
        .collect()
}

/// A form-urlencoded `POST` with one `params` field.
pub fn urlencoded_post() -> Vec<u8> {
    single_post(json!({
        "mimeType": "application/x-www-form-urlencoded",
        "params": [{ "name": "user", "value": "alice" }],
        "text": "user=alice"
    }))
}

/// A multipart `POST` with a text part and a file part (`fileName`).
pub fn multipart_post() -> Vec<u8> {
    single_post(json!({
        "mimeType": "multipart/form-data; boundary=x",
        "params": [
            { "name": "note", "value": "hi" },
            { "name": "file", "fileName": "hello.txt", "contentType": "text/plain" }
        ]
    }))
}

/// `fixtures/har/<name>.har` imported (ids renumbered).
fn imported_fixture(name: &str) -> Imported {
    let file = format!("{name}.har");
    let bytes = std::fs::read(fixtures().join(&file)).unwrap();
    renumber(parse_file(ImportFormat::Har, &bytes, &file).unwrap())
}

/// `fixtures/har/<name>.har` against `<name>.expected.yaml`.
pub fn golden(name: &str) {
    let expected = fixtures().join(format!("{name}.expected.yaml"));
    assert_golden(&expected, &imported_fixture(name));
}

/// The golden of `name` with its first byte changed, compared in a temp file: that
/// file's path and the panic message of `assert_golden`.
pub fn tampered_golden_failure(name: &str) -> (String, String) {
    let imported = imported_fixture(name);
    let mut want = std::fs::read(fixtures().join(format!("{name}.expected.yaml"))).unwrap();
    want[0] ^= 1;
    let path = std::env::temp_dir().join(format!(
        "sendrook-har-{}-{name}.expected.yaml",
        std::process::id()
    ));
    std::fs::write(&path, want).unwrap();
    let result = std::panic::catch_unwind(|| assert_golden(&path, &imported));
    std::fs::remove_file(&path).unwrap();
    let payload = result.expect_err("a changed golden must fail");
    let message = payload
        .downcast_ref::<String>()
        .cloned()
        .unwrap_or_default();
    (path.display().to_string(), message)
}

/// A response `content` without `text`.
pub fn no_content() -> Value {
    json!({ "size": 0, "mimeType": "" })
}

/// `(key, value)` of each row.
pub fn pairs(rows: &[sendrook_model::KeyValue]) -> Vec<(&str, &str)> {
    rows.iter()
        .map(|r| (r.key.as_str(), r.value.as_str()))
        .collect()
}
