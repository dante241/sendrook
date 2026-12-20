//! Fixture of the Schema and OpenApi rows: an orders server, the schema and spec texts
//! (written by each test into its temp workspace, never under `tests/fixtures/`), and
//! helpers that send one request carrying one file row.

#![allow(dead_code)]

use sendrook_model::{AssertOp, AssertTarget, Assertion, Id, TestResult};

use crate::assertions::support::*;

/// Placeholder of the server base URL inside file texts.
pub const BASE: &str = "@BASE@";

/// The orders server: `/json` [`JSON_BODY`], `/orders/A1` and `/v1/orders/A1` a valid
/// order with `note: null`, `/orders/missing` 404 with an error body, `/orders/5/bad` an
/// order with `id` and `total` of the wrong type, `/orders/summary` `{"count":2}`,
/// `/orders/A1/hal` an order without `total` as `application/hal+json`, `/schema.json`
/// an empty (accept-all) schema.
pub fn orders_server() -> Server {
    const ORDER: &str = r#"{"id":"A1","total":12.5,"note":null}"#;
    serve(|hit| match hit.path() {
        "/json" => Reply::json(200, JSON_BODY),
        "/orders/A1" | "/v1/orders/A1" => Reply::json(200, ORDER),
        "/orders/missing" => Reply::json(404, r#"{"code":"missing","message":"no order"}"#),
        "/orders/5/bad" => Reply::json(200, r#"{"id":5,"total":"x"}"#),
        "/orders/summary" => Reply::json(200, r#"{"count":2}"#),
        "/orders/A1/hal" => {
            Reply::new(200, r#"{"id":"A1"}"#).header("Content-Type", "application/hal+json")
        }
        "/schema.json" => Reply::json(200, "{}"),
        _ => Reply::new(404, ""),
    })
}

/// JSON Schema of [`JSON_BODY`] (no `$schema`).
pub const JSON_SCHEMA: &str = r#"{"type":"object","required":["json","items","price"],
"properties":{"json":{"type":"object","required":["id","name"],
"properties":{"id":{"type":"integer"},"name":{"type":"string"},
"roles":{"type":"array","items":{"type":"string"}}}},
"items":{"type":"array"},"price":{"type":"number"}}}"#;

/// The `Order` JSON Schema as YAML (no `$schema`).
pub const ORDER_SCHEMA_YAML: &str = "type: object
required: [id, total]
properties:
  id: {type: string}
  total: {type: number}
";

/// A schema whose only `$ref` is the server's `/schema.json`.
pub fn remote_schema() -> String {
    format!(r#"{{"$ref":"{BASE}/schema.json"}}"#)
}

/// OpenAPI 3.0 orders spec: `/orders/{id}` (declared before `/orders/summary`) with
/// `200` → `Order`, `4XX` → `Error`, `default` → `Order`; `/orders/{id}/bad` → `Order`;
/// `/orders/summary` → `Summary`. `Order.note` is `nullable` and `Order.total` uses the
/// draft 4 boolean `exclusiveMinimum`.
pub const ORDERS_30: &str = "openapi: 3.0.3
info: {title: Orders, version: '1'}
paths:
  /orders/{id}:
    get:
      responses:
        '200':
          description: ok
          content:
            application/json:
              schema: {$ref: '#/components/schemas/Order'}
        '4XX':
          description: client error
          content:
            application/json:
              schema: {$ref: '#/components/schemas/Error'}
        default:
          description: other
          content:
            application/json:
              schema: {$ref: '#/components/schemas/Order'}
  /orders/{id}/bad:
    get:
      responses:
        '200':
          description: ok
          content:
            application/json:
              schema: {$ref: '#/components/schemas/Order'}
  /orders/summary:
    get:
      responses:
        '200':
          description: ok
          content:
            application/json:
              schema: {$ref: '#/components/schemas/Summary'}
components:
  schemas:
    Order:
      type: object
      required: [id, total]
      properties:
        id: {type: string}
        total: {type: number, minimum: 0, exclusiveMinimum: true}
        note: {type: string, nullable: true}
    Error:
      type: object
      required: [code, message]
      properties: {code: {type: string}, message: {type: string}}
    Summary:
      type: object
      required: [count]
      properties: {count: {type: integer}}
";

/// [`ORDERS_30`] as OpenAPI 3.1: numeric `exclusiveMinimum`, `type: [string, 'null']`.
pub fn orders_31() -> String {
    ORDERS_30
        .replace("openapi: 3.0.3", "openapi: 3.1.0")
        .replace(
            "{type: number, minimum: 0, exclusiveMinimum: true}",
            "{type: number, exclusiveMinimum: 0}",
        )
        .replace("{type: string, nullable: true}", "{type: [string, 'null']}")
}

/// [`ORDERS_30`] with `servers: [{url: <server>/v1}]`.
pub fn orders_v1() -> String {
    ORDERS_30.replacen(
        "paths:",
        &format!("servers:\n  - url: {BASE}/v1\npaths:"),
        1,
    )
}

/// OpenAPI 3.0 spec whose `/orders/{id}/hal` `200` has only the media key `media` → `Order`.
pub fn hal_spec(media: &str) -> String {
    ORDERS_30.replacen(
        "paths:",
        &format!(
            "paths:\n  /orders/{{id}}/hal:\n    get:\n      responses:\n        '200':\n          \
             description: ok\n          content:\n            '{media}':\n              \
             schema: {{$ref: '#/components/schemas/Order'}}"
        ),
        1,
    )
}

/// A Swagger 2.0 document.
pub const SWAGGER: &str = r#"{"swagger":"2.0","info":{"title":"Old","version":"1"},
"paths":{"/json":{"get":{"responses":{"200":{"description":"ok"}}}}}}"#;

// ---------------------------------------------------------------- rows and sends

/// `Schema <path>` row; `op`/`expected` hold an invalid regex the row must ignore.
pub fn schema_row(path: &str) -> Assertion {
    row(
        AssertTarget::Schema { path: path.into() },
        AssertOp::Matches,
        "(",
    )
}

/// `OpenApi <path>` row; `op`/`expected` hold an invalid regex the row must ignore.
pub fn openapi_row(path: &str) -> Assertion {
    row(
        AssertTarget::OpenApi { path: path.into() },
        AssertOp::Matches,
        "(",
    )
}

/// Writes `text` (with [`BASE`] replaced by `base`) to `rel` under the workspace root.
pub fn put_file(t: &Team, base: &str, rel: &str, text: &str) {
    let path = t.root().join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text.replace(BASE, base)).unwrap();
}

/// An orders server and a trusted `team-api` whose `Lab` holds `Check` (`GET
/// <server><path>` with `row`) and whose root holds `files`; returns `Check`'s id.
pub async fn spec_lab(files: &[(&str, &str)], path: &str, row: Assertion) -> (Team, Id, Server) {
    let server = orders_server();
    let r = check("Check", &format!("{}{path}", server.base), vec![row]);
    let id = r.id;
    let t = trusted_lab(vec![r]).await;
    for (rel, text) in files {
        put_file(&t, &server.base, rel, text);
    }
    (t, id, server)
}

/// The one test of a send of `GET <path>` with `row`, over a root holding `files`.
pub async fn spec_check(files: &[(&str, &str)], path: &str, row: Assertion) -> TestResult {
    let (t, id, _server) = spec_lab(files, path, row).await;
    only(t.ok(id).await.tests)
}

/// Lines of `reason.args.errors`, each checked to read `"<pointer>: <message>"` (the
/// pointer empty or starting with `/`), between one and five of them.
pub fn error_lines(t: &TestResult) -> Vec<String> {
    assert_eq!(code(t), "assert.schema_invalid", "{t:?}");
    let errors = reason_arg(t, "errors").unwrap_or_default();
    let lines: Vec<String> = errors.lines().map(str::to_string).collect();
    assert!((1..=5).contains(&lines.len()), "{errors}");
    for line in &lines {
        let (pointer, message) = line.split_once(": ").unwrap_or_else(|| panic!("{line}"));
        assert!(pointer.is_empty() || pointer.starts_with('/'), "{line}");
        assert!(!message.is_empty(), "{line}");
    }
    lines
}
