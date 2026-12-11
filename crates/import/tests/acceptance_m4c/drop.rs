//! The shared `drop/` fixture of the interop acceptance suites (Bruno collection `auth/`,
//! `checkout.har`, Swagger 2.0 `swagger.json`, `notes.txt`, hidden `.git/config`), as
//! `(relative path, bytes)` pairs and written into a directory. Plain `std` only so every
//! suite (import, engine, cli, app) can include it with `#[path]`.

#![allow(dead_code)]

use std::fs;
use std::path::Path;

pub const BRUNO_JSON: &str =
    r#"{"version":"1","name":"Auth","type":"collection","ignore":["node_modules",".git"]}"#;

pub const COLLECTION_BRU: &str = "headers {
  X-Client: sendrook
}

auth {
  mode: bearer
}

auth:bearer {
  token: {{token}}
}
";

pub const LOGIN_BRU: &str = r#"meta {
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

script:pre-request {
  bru.setVar("t", 1);
}

tests {
  test("ok", function() {});
}
"#;

pub const USERS_FOLDER_BRU: &str = "meta {
  name: Users
}
";

pub const USERS_LIST_BRU: &str = "meta {
  name: List users
  seq: 1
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
";

pub const ENV_LOCAL_BRU: &str = "vars {
  baseUrl: http://127.0.0.1:3000
}

vars:secret [
  token
]
";

pub const README_MD: &str = "# Auth\n\nBruno collection.\n";

pub const CHECKOUT_HAR: &str = r#"{
  "log": {
    "version": "1.2",
    "creator": {"name": "WebInspector", "version": "537.36"},
    "pages": [],
    "entries": [
      {
        "startedDateTime": "2026-12-01T10:00:00.000Z",
        "time": 12.5,
        "request": {
          "method": "GET",
          "url": "https://api.shop.test/cart?page=2",
          "httpVersion": "http/2.0",
          "headers": [
            {"name": ":authority", "value": "api.shop.test"},
            {"name": "Accept", "value": "application/json"},
            {"name": "Cookie", "value": "sid=abc123"}
          ],
          "queryString": [{"name": "page", "value": "2"}],
          "cookies": [{"name": "sid", "value": "abc123"}],
          "headersSize": -1,
          "bodySize": 0
        },
        "response": {
          "status": 200,
          "statusText": "OK",
          "httpVersion": "http/2.0",
          "headers": [
            {"name": "Content-Type", "value": "application/json"},
            {"name": "Set-Cookie", "value": "sid=n3wsess; Path=/"}
          ],
          "cookies": [],
          "content": {"size": 12, "mimeType": "application/json", "text": "{\"items\":[]}"},
          "redirectURL": "",
          "headersSize": -1,
          "bodySize": 12
        },
        "cache": {},
        "timings": {"send": 1, "wait": 10, "receive": 1.5}
      },
      {
        "startedDateTime": "2026-12-01T10:00:01.000Z",
        "time": 20,
        "request": {
          "method": "POST",
          "url": "https://api.shop.test/checkout",
          "httpVersion": "HTTP/1.1",
          "headers": [
            {"name": "Content-Type", "value": "application/json"},
            {"name": "Authorization", "value": "Bearer live-tok-9"}
          ],
          "queryString": [],
          "cookies": [],
          "headersSize": -1,
          "bodySize": 10,
          "postData": {"mimeType": "application/json", "text": "{\"cart\":1}"}
        },
        "response": {
          "status": 201,
          "statusText": "Created",
          "httpVersion": "HTTP/1.1",
          "headers": [{"name": "Content-Type", "value": "application/json"}],
          "cookies": [],
          "content": {"size": 11, "mimeType": "application/json", "text": "{\"ok\":true}"},
          "redirectURL": "",
          "headersSize": -1,
          "bodySize": 11
        },
        "cache": {},
        "timings": {"send": 1, "wait": 18, "receive": 1}
      },
      {
        "startedDateTime": "2026-12-01T10:00:02.000Z",
        "time": 5,
        "request": {
          "method": "GET",
          "url": "https://cdn.shop.test/logo.png",
          "httpVersion": "HTTP/1.1",
          "headers": [],
          "queryString": [],
          "cookies": [],
          "headersSize": -1,
          "bodySize": 0
        },
        "response": {
          "status": 200,
          "statusText": "OK",
          "httpVersion": "HTTP/1.1",
          "headers": [{"name": "Content-Type", "value": "image/png"}],
          "cookies": [],
          "content": {"size": 8, "mimeType": "image/png", "encoding": "base64", "text": "iVBORw0KGgo="},
          "redirectURL": "",
          "headersSize": -1,
          "bodySize": 8
        },
        "cache": {},
        "timings": {"send": 0, "wait": 4, "receive": 1}
      }
    ]
  }
}
"#;

pub const SWAGGER_JSON: &str = r##"{
  "swagger": "2.0",
  "info": {"title": "Petstore", "version": "1.0.0"},
  "host": "api.pets.test",
  "basePath": "/v1",
  "schemes": ["https"],
  "consumes": ["application/json"],
  "produces": ["application/json"],
  "paths": {
    "/pet/{petId}": {
      "get": {
        "summary": "Find pet by ID",
        "operationId": "getPetById",
        "parameters": [
          {"name": "petId", "in": "path", "required": true, "type": "integer", "format": "int64"}
        ],
        "responses": {"200": {"description": "OK"}}
      }
    },
    "/pet": {
      "post": {
        "summary": "Add a new pet",
        "operationId": "addPet",
        "parameters": [
          {"name": "body", "in": "body", "required": true, "schema": {"$ref": "#/definitions/Pet"}}
        ],
        "responses": {"200": {"description": "OK"}}
      }
    },
    "/pet/{petId}/uploadImage": {
      "post": {
        "summary": "Upload an image",
        "operationId": "uploadFile",
        "consumes": ["multipart/form-data"],
        "parameters": [
          {"name": "petId", "in": "path", "required": true, "type": "integer", "format": "int64"},
          {"name": "file", "in": "formData", "type": "file"},
          {"name": "note", "in": "formData", "type": "string"}
        ],
        "responses": {"200": {"description": "OK"}}
      }
    }
  },
  "definitions": {
    "Pet": {
      "type": "object",
      "properties": {"name": {"type": "string"}},
      "example": {"name": "Rex"}
    }
  },
  "securityDefinitions": {
    "api_key": {"type": "apiKey", "in": "header", "name": "X-Api-Key"}
  },
  "security": [{"api_key": []}]
}
"##;

pub const NOTES_TXT: &str = "hello";

pub const GIT_CONFIG: &str = "[core]\n\tbare = false\n";

/// The files of `drop/auth/` relative to `auth/` (`/` separators), `README.md` included.
pub fn auth_files() -> Vec<(String, Vec<u8>)> {
    [
        ("bruno.json", BRUNO_JSON),
        ("collection.bru", COLLECTION_BRU),
        ("login.bru", LOGIN_BRU),
        ("users/folder.bru", USERS_FOLDER_BRU),
        ("users/list.bru", USERS_LIST_BRU),
        ("environments/Local.bru", ENV_LOCAL_BRU),
        ("README.md", README_MD),
    ]
    .into_iter()
    .map(|(path, text)| (path.to_string(), text.as_bytes().to_vec()))
    .collect()
}

/// Every file of `drop/` relative to `drop/`.
pub fn drop_files() -> Vec<(String, Vec<u8>)> {
    let mut out: Vec<(String, Vec<u8>)> = auth_files()
        .into_iter()
        .map(|(path, bytes)| (format!("auth/{path}"), bytes))
        .collect();
    for (path, text) in [
        ("checkout.har", CHECKOUT_HAR),
        ("swagger.json", SWAGGER_JSON),
        ("notes.txt", NOTES_TXT),
        (".git/config", GIT_CONFIG),
    ] {
        out.push((path.to_string(), text.as_bytes().to_vec()));
    }
    out
}

/// Writes `files` under `dir`, creating parent directories.
pub fn write_files(dir: &Path, files: &[(String, Vec<u8>)]) {
    for (rel, bytes) in files {
        let path = dir.join(rel);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(&path, bytes).unwrap();
    }
}

/// Writes the `drop/` fixture as `<parent>/drop` and returns that directory.
pub fn write_drop(parent: &Path) -> std::path::PathBuf {
    let dir = parent.join("drop");
    write_files(&dir, &drop_files());
    dir
}

/// A sparse file of `len` bytes (no byte written).
pub fn sparse(path: &Path, len: u64) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::File::create(path).unwrap().set_len(len).unwrap();
}
