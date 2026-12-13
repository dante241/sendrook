//! AC-16: GraphQL / WebSocket requests read from Postman, Bruno and Insomnia.

use sendrook_import::export::postman;
use sendrook_import::{ImportFormat, Imported, parse};
use sendrook_model::{Auth, Body, Collection, Extra, Id, Item, Request, RequestKind};
use serde_json::{Value, json};

use crate::support::with_code;

fn requests(imported: &Imported) -> Vec<&Request> {
    fn walk<'a>(items: &'a [Item], out: &mut Vec<&'a Request>) {
        for item in items {
            match item {
                Item::Request(r) => out.push(r),
                Item::Folder(f) => walk(&f.items, out),
            }
        }
    }
    let mut out = vec![];
    for c in &imported.collections {
        walk(&c.items, &mut out);
    }
    out
}

fn named<'a>(imported: &'a Imported, name: &str) -> &'a Request {
    requests(imported)
        .into_iter()
        .find(|r| r.name == name)
        .unwrap_or_else(|| panic!("no request {name}"))
}

fn graphql(r: &Request) -> (&str, &str) {
    match &r.body {
        Body::Graphql {
            query, variables, ..
        } => (query, variables),
        other => panic!("not a GraphQL body: {other:?}"),
    }
}

fn postman_graphql(variables: &str) -> Imported {
    let doc = json!({
        "info": {
            "name": "G",
            "schema": "https://schema.getpostman.com/json/collection/v2.1.0/collection.json"
        },
        "item": [{
            "name": "Q",
            "request": {
                "method": "POST",
                "url": "https://api.example.com/graphql",
                "body": {"mode": "graphql", "graphql": {"query": "{ a }", "variables": variables}}
            }
        }]
    });
    parse(ImportFormat::PostmanCollection, doc.to_string().as_bytes()).unwrap()
}

fn insomnia(resources: Vec<Value>) -> Imported {
    let mut all = vec![json!({
        "_id": "wrk_1", "parentId": null, "name": "Ins", "scope": "collection",
        "_type": "workspace"
    })];
    all.extend(resources);
    let doc = json!({
        "_type": "export",
        "__export_format": 4,
        "__export_date": "2026-12-01T00:00:00.000Z",
        "__export_source": "insomnia.desktop.app:v2023.5.8",
        "resources": all
    });
    parse(ImportFormat::Insomnia4, doc.to_string().as_bytes()).unwrap()
}

#[test]
fn ac16_a_postman_graphql_body() {
    let imported = postman_graphql("{\"x\":1}");
    let r = named(&imported, "Q");
    assert_eq!(r.kind, RequestKind::Graphql);
    assert_eq!(graphql(r), ("{ a }", "{\"x\":1}"));
    assert!(with_code(&imported.warnings, "import.graphql_as_raw").is_empty());
}

#[test]
fn ac16_b_bruno_graphql_blocks() {
    let text = "meta {\n  name: Q\n  type: graphql\n}\n\npost {\n  url: https://api.example.com/graphql\n  body: graphql\n  auth: none\n}\n\nbody:graphql {\n  { a }\n}\n\nbody:graphql:vars {\n  {\"x\":1}\n}\n";
    let imported = parse(ImportFormat::Bruno, text.as_bytes()).unwrap();
    let r = named(&imported, "Q");
    let (query, variables) = graphql(r);
    assert_eq!(query.trim(), "{ a }");
    assert_eq!(variables.trim(), "{\"x\":1}");
    assert!(with_code(&imported.warnings, "import.block_kept").is_empty());
}

#[test]
fn ac16_c_insomnia_graphql_mime() {
    let imported = insomnia(vec![json!({
        "_id": "req_g", "parentId": "wrk_1", "name": "G", "method": "POST",
        "url": "https://api.example.com/graphql",
        "body": {
            "mimeType": "application/graphql",
            "text": "{\"query\":\"{ a }\",\"variables\":{\"x\":1}}"
        },
        "parameters": [], "headers": [], "authentication": {},
        "_type": "request"
    })]);
    let r = named(&imported, "G");
    assert_eq!(r.kind, RequestKind::Graphql);
    let (query, variables) = graphql(r);
    assert_eq!(query, "{ a }");
    let vars: Value = serde_json::from_str(variables).unwrap();
    assert_eq!(vars, json!({"x": 1}));
}

#[test]
fn ac16_d_insomnia_websocket_request() {
    let imported = insomnia(vec![json!({
        "_id": "ws-req_1", "parentId": "wrk_1", "name": "Feed",
        "url": "wss://api.shop.test/feed",
        "headers": [{"name": "X-Trace", "value": "t1"}],
        "authentication": {"type": "bearer", "token": "abc"},
        "parameters": [],
        "_type": "websocket_request"
    })]);
    let r = named(&imported, "Feed");
    assert_eq!(r.kind, RequestKind::Websocket);
    assert_eq!(r.url, "wss://api.shop.test/feed");
    assert!(
        r.headers
            .iter()
            .any(|h| h.key == "X-Trace" && h.value == "t1"),
        "{:?}",
        r.headers
    );
    match &r.auth {
        Auth::Bearer(b) => assert_eq!(b.token, "abc"),
        other => panic!("auth {other:?}"),
    }
    let skipped = with_code(&imported.warnings, "import.resource_skipped");
    assert!(
        skipped
            .iter()
            .all(|d| !d.args.values().any(|v| v.contains("websocket"))),
        "{skipped:?}"
    );
}

#[test]
fn ac16_e_insomnia_grpc_skipped_with_kind_grpc() {
    let imported = insomnia(vec![json!({
        "_id": "greq_1", "parentId": "wrk_1", "name": "Stock",
        "url": "grpc.shop.test:443", "protoFileId": "pf_1",
        "protoMethodName": "/shop.Stock/Get", "metadata": [], "body": {"text": "{}"},
        "_type": "grpc_request"
    })]);
    let skipped = with_code(&imported.warnings, "import.resource_skipped");
    assert_eq!(skipped.len(), 1, "{skipped:?}");
    assert_eq!(
        skipped[0].args.get("kind").map(String::as_str),
        Some("grpc")
    );
}

#[test]
fn ac16_e_postman_non_json_variables_kept_as_text() {
    let imported = postman_graphql("not json {");
    let r = named(&imported, "Q");
    assert_eq!(graphql(r).1, "not json {");
    assert!(imported.warnings.is_empty(), "{:?}", imported.warnings);
}

#[test]
fn ac17_a_postman_export_round_trips_graphql() {
    let body = Body::Graphql {
        query: "query Countries($continent: ID!) { continent(code: $continent) { name } }".into(),
        variables: "{\"continent\": \"{{continent}}\"}".into(),
        operation_name: Some("Countries".into()),
        extra: Extra::new(),
    };
    let imported = postman_graphql("{}");
    let mut r = named(&imported, "Q").clone();
    r.name = "Countries".into();
    r.body = body.clone();
    let collection = Collection {
        id: Id::new(),
        name: "Protocols".into(),
        items: vec![Item::Request(r)],
        ..imported.collections[0].clone()
    };
    let exported = postman::export(&collection, &[]);
    let doc: Value = serde_json::from_str(&exported.text).unwrap();
    let out = &doc["item"][0]["request"]["body"];
    assert_eq!(out["mode"], "graphql");
    let Body::Graphql {
        query, variables, ..
    } = &body
    else {
        unreachable!()
    };
    assert_eq!(out["graphql"]["query"], query.as_str());
    assert_eq!(out["graphql"]["variables"], variables.as_str());

    let back = parse(ImportFormat::PostmanCollection, exported.text.as_bytes()).unwrap();
    let again = named(&back, "Countries");
    assert_eq!(again.kind, RequestKind::Graphql);
    assert_eq!(graphql(again), (query.as_str(), variables.as_str()));
}
