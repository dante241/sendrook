//! `.bru` sources and lookups shared by the Bruno test suites.
// Each test binary uses its own subset.
#![allow(dead_code)]

use std::path::{Path, PathBuf};

use sendrook_import::{ImportFormat, Imported, parse};
use sendrook_model::{Auth, Body, Diagnostic, Folder, Item, KeyValue, RawLang, Request};
use serde_json::Value;

pub const LOGIN: &str = r#"meta {
  name: Login
  type: http
  seq: 1
}

post {
  url: {{baseUrl}}/auth/login
  body: json
  auth: none
}

body:json {
  {"user":"ann"}
}
"#;

pub const LIST: &str = r#"meta {
  name: List users
  type: http
  seq: 2
}

get {
  url: {{baseUrl}}/users?page=1
  body: none
  auth: inherit
}

params:query {
  page: 1
  ~limit: 10
}

headers {
  Accept: application/json
  ~X-Debug: 1
  X-Trace: on
}
"#;

pub const SCRIPTED: &str = r#"meta {
  name: Scripted
  type: http
}

get {
  url: https://api.example.com/me
  body: none
  auth: none
}

script:pre-request {
  bru.setVar("a", 1);
}

script:post-response {
  bru.setVar("b", res.body.id);
}

tests {
  test("ok", function() {
    expect(res.status).to.equal(200);
  });
}
"#;

pub const KEPT: &str = r#"meta {
  name: Kept
  type: http
}

get {
  url: https://api.example.com/me
  body: none
  auth: none
}

assert {
  res.status: eq 201
}

docs {
  Docs for kept
}

vars:pre-request {
  pre_token: abc123
}

vars:post-response {
  post_id: res.body.id
}

settings {
  encodeUrl: false
}

vendor:thing {
  zed: zulu
}
"#;

/// A block opened on line 5 that the file (7 lines) never closes.
pub const UNCLOSED: &str = "meta {\n  name: Broken\n}\n\nget {\n  url: http://x\n  body: none\n";

pub const META_ONLY: &str = "meta {\n  name: Only\n}\n";

pub const MULTILINE: &str = "meta {\n  name: Notes\n}\n\npost {\n  url: https://api.example.com/notes\n  body: text\n  auth: none\n}\n\nbody:text {\n  line one\n    indented\n\n  after blank\n}\n";

/// A request with `auth: <mode>` and an `auth:<mode>` block holding `rows`.
pub fn with_auth(mode: &str, rows: &[&str]) -> String {
    let rows: String = rows.iter().map(|r| format!("  {r}\n")).collect();
    format!(
        "meta {{\n  name: Secure\n  type: http\n}}\n\nget {{\n  url: https://api.example.com/me\n  body: none\n  auth: {mode}\n}}\n\nauth:{mode} {{\n{rows}}}\n"
    )
}

/// A POST request whose body mode is `mode` and whose `body:<block>` holds `rows`.
pub fn with_body(mode: &str, block: &str, rows: &[&str]) -> String {
    let rows: String = rows.iter().map(|r| format!("  {r}\n")).collect();
    format!(
        "meta {{\n  name: Upload\n  type: http\n}}\n\npost {{\n  url: https://api.example.com/up\n  body: {mode}\n  auth: none\n}}\n\nbody:{block} {{\n{rows}}}\n"
    )
}

pub const AWS_ROWS: &[&str] = &[
    "accessKeyId: AKID",
    "secretAccessKey: SECRET",
    "sessionToken: ",
    "service: execute-api",
    "region: us-east-1",
    "profileName: ",
];

pub const OAUTH2_ROWS: &[&str] = &[
    "grant_type: client_credentials",
    "access_token_url: https://id.example.com/token",
    "client_id: cid",
    "client_secret: sec",
    "scope: read",
];

/// A single `.bru` file read through `parse(ImportFormat::Bruno, …)`.
pub fn import(text: &str) -> Imported {
    parse(ImportFormat::Bruno, text.as_bytes()).unwrap()
}

/// The only request of a single `.bru` file.
pub fn req(text: &str) -> Request {
    only_request(&import(text)).clone()
}

pub fn auth(mode: &str, rows: &[&str]) -> Auth {
    req(&with_auth(mode, rows)).auth
}

pub fn body(mode: &str, block: &str, rows: &[&str]) -> Body {
    req(&with_body(mode, block, rows)).body
}

const COLLECTION_BRU: &str = r#"headers {
  X-Client: sendrook
}

auth {
  mode: bearer
}

auth:bearer {
  token: {{token}}
}

vars:pre-request {
  tenant: acme
}
"#;

const USERS_FOLDER_BRU: &str =
    "meta {\n  name: Users\n}\n\nvars:pre-request {\n  scope: users\n}\n";

const LOCAL_ENV: &str = "vars {\n  baseUrl: http://127.0.0.1:3000\n}\nvars:secret [\n  token\n]\n";

/// A request file named `name` with an optional `seq`.
pub fn named(name: &str, seq: Option<u32>) -> String {
    let seq = seq.map(|n| format!("  seq: {n}\n")).unwrap_or_default();
    format!(
        "meta {{\n  name: {name}\n  type: http\n{seq}}}\n\nget {{\n  url: https://api.example.com/{name}\n  body: none\n  auth: none\n}}\n"
    )
}

/// The `Auth` collection folder: root request, `users/` with `folder.bru`, `misc/`
/// without one, an environment, a README, an ignored and a hidden `.bru`.
pub fn auth_collection() -> Vec<(String, Vec<u8>)> {
    let ping = named("Ping", None);
    let ignored = named("Ignored", Some(1));
    let hidden = named("Hidden", Some(1));
    files(&[
        (
            "bruno.json",
            r#"{"version":"1","name":"Auth","type":"collection","ignore":["node_modules",".git"]}"#,
        ),
        ("collection.bru", COLLECTION_BRU),
        ("Login.bru", LOGIN),
        ("users/folder.bru", USERS_FOLDER_BRU),
        ("users/list.bru", LIST),
        ("misc/ping.bru", &ping),
        ("environments/Local.bru", LOCAL_ENV),
        ("README.md", "# Auth\n"),
        ("node_modules/x.bru", &ignored),
        (".hidden.bru", &hidden),
    ])
}

/// `(relative path, bytes)` pairs.
pub fn files(entries: &[(&str, &str)]) -> Vec<(String, Vec<u8>)> {
    entries
        .iter()
        .map(|(path, text)| (path.to_string(), text.as_bytes().to_vec()))
        .collect()
}

pub fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/bruno")
}

/// Every file under `root` as `/`-separated relative paths, sorted.
pub fn read_tree(root: &Path) -> Vec<(String, Vec<u8>)> {
    let mut out = Vec::new();
    let mut dirs = vec![root.to_path_buf()];
    while let Some(dir) = dirs.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                dirs.push(path);
                continue;
            }
            let rel = path.strip_prefix(root).unwrap();
            let rel: Vec<_> = rel.iter().map(|p| p.to_string_lossy()).collect();
            out.push((rel.join("/"), std::fs::read(&path).unwrap()));
        }
    }
    out.sort();
    out
}

/// The only request of the only collection.
pub fn only_request(imported: &Imported) -> &Request {
    assert_eq!(imported.collections.len(), 1, "{imported:?}");
    match imported.collections[0].items.as_slice() {
        [Item::Request(r)] => r,
        items => panic!("expected one request, got {items:?}"),
    }
}

pub fn folder<'a>(items: &'a [Item], name: &str) -> &'a Folder {
    items
        .iter()
        .find_map(|i| match i {
            Item::Folder(f) if f.name == name => Some(f),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no folder {name} in {items:?}"))
}

pub fn request<'a>(items: &'a [Item], name: &str) -> &'a Request {
    items
        .iter()
        .find_map(|i| match i {
            Item::Request(r) if r.name == name => Some(r),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no request {name} in {items:?}"))
}

pub fn names(items: &[Item]) -> Vec<&str> {
    items
        .iter()
        .map(|i| match i {
            Item::Folder(f) => f.name.as_str(),
            Item::Request(r) => r.name.as_str(),
        })
        .collect()
}

/// `(key, value, enabled)` of each row.
pub fn rows(rows: &[KeyValue]) -> Vec<(&str, &str, bool)> {
    rows.iter()
        .map(|r| (r.key.as_str(), r.value.as_str(), r.enabled))
        .collect()
}

pub fn raw(body: &Body) -> (RawLang, &str) {
    match body {
        Body::Raw { lang, text, .. } => (*lang, text.as_str()),
        other => panic!("expected a raw body, got {other:?}"),
    }
}

pub fn warnings<'a>(imported: &'a Imported, code: &str) -> Vec<&'a Diagnostic> {
    imported
        .warnings
        .iter()
        .filter(|w| w.code == code)
        .collect()
}

pub fn arg<'a>(warning: &'a Diagnostic, key: &str) -> &'a str {
    warning
        .args
        .get(key)
        .map(String::as_str)
        .unwrap_or_else(|| panic!("no {key} in {warning:?}"))
}

/// Whether some key or string anywhere in `extra` contains `needle`.
pub fn mentions(extra: &serde_json::Map<String, Value>, needle: &str) -> bool {
    fn walk(value: &Value, needle: &str) -> bool {
        match value {
            Value::String(s) => s.contains(needle),
            Value::Array(items) => items.iter().any(|v| walk(v, needle)),
            Value::Object(map) => map
                .iter()
                .any(|(k, v)| k.contains(needle) || walk(v, needle)),
            _ => false,
        }
    }
    extra
        .iter()
        .any(|(k, v)| k.contains(needle) || walk(v, needle))
}
