// GraphQL and WebSocket requests read from Postman, Bruno and Insomnia, and the
// Protocols collection written back as Postman, HAR and OpenAPI.
//
// Clauses: AC-16.a, AC-16.b, AC-16.c, AC-16.d, AC-16.e, AC-17.a, AC-17.d.

use sendrook_import::export::{har, openapi, postman};
use sendrook_import::{ImportFormat, Imported, parse};
use sendrook_model::{
    Auth, Body, Collection, Diagnostic, Exported, Extra, Id, Item, KeyValue, RealtimeSpec, Request,
    RequestKind, RequestSettings, Scripts, from_yaml,
};
use serde_json::{Value, json};

fn with_code<'a>(warnings: &'a [Diagnostic], code: &str) -> Vec<&'a Diagnostic> {
    warnings.iter().filter(|d| d.code == code).collect()
}

fn requests(items: &[Item], out: &mut Vec<Request>) {
    for item in items {
        match item {
            Item::Request(r) => out.push(r.clone()),
            Item::Folder(f) => requests(&f.items, out),
        }
    }
}

fn named(imported: &Imported, name: &str) -> Request {
    let mut all = vec![];
    for c in &imported.collections {
        requests(&c.items, &mut all);
    }
    all.into_iter()
        .find(|r| r.name == name)
        .unwrap_or_else(|| panic!("no request {name}: {imported:?}"))
}

/// `(query, variables)` of a GraphQL body.
fn graphql(r: &Request) -> (String, String) {
    match &r.body {
        Body::Graphql {
            query, variables, ..
        } => (query.clone(), variables.clone()),
        other => panic!("{}: not a GraphQL body: {other:?}", r.name),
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

const QUERY: &str =
    "query Countries($continent: ID!) {\n  continent(code: $continent) {\n    name\n  }\n}";
const VARIABLES: &str = "{\"continent\": \"{{continent}}\"}";

fn request(name: &str, kind: RequestKind, method: &str, url: &str) -> Request {
    let mut r = Request::new_of_kind(name, kind);
    r.method = method.into();
    r.url = url.into();
    r
}

fn countries() -> Request {
    let mut r = request(
        "Countries",
        RequestKind::Graphql,
        "POST",
        "https://api.example.com/graphql",
    );
    r.body = Body::Graphql {
        query: QUERY.into(),
        variables: VARIABLES.into(),
        operation_name: Some("Countries".into()),
        extra: Extra::new(),
    };
    r
}

/// Collection `Protocols`: `Countries` (GraphQL), `Chat stream` (WebSocket),
/// `Live prices` (SSE).
fn protocols() -> Collection {
    let mut chat = request(
        "Chat stream",
        RequestKind::Websocket,
        "GET",
        "wss://api.example.com/ws/chat?room=ops",
    );
    chat.headers = vec![
        KeyValue::new("Sec-WebSocket-Protocol", "chat.v2"),
        KeyValue::new("X-Trace", "t1"),
    ];
    chat.realtime = Some(RealtimeSpec::default());
    let live = request(
        "Live prices",
        RequestKind::Sse,
        "GET",
        "https://api.example.com/sse/prices",
    );
    Collection {
        id: Id::new(),
        name: "Protocols".into(),
        auth: Auth::Inherit,
        settings: RequestSettings::default(),
        description: String::new(),
        variables: vec![],
        headers: vec![],
        items: vec![
            Item::Request(countries()),
            Item::Request(chat),
            Item::Request(live),
        ],
        scripts: Scripts::default(),
        extra: Extra::new(),
    }
}

/// Sorted `kind` args of the `export.kind_skipped` warnings.
fn skipped_kinds(exported: &Exported) -> Vec<String> {
    let mut kinds: Vec<String> = with_code(&exported.warnings, "export.kind_skipped")
        .iter()
        .map(|d| d.args.get("kind").cloned().unwrap_or_default())
        .collect();
    kinds.sort_unstable();
    kinds
}

fn assert_realtime_left_out(what: &str, exported: &Exported) {
    assert_eq!(
        skipped_kinds(exported),
        ["sse", "websocket"],
        "{what}: {:?}",
        exported.warnings
    );
    let text = &exported.text;
    for gone in ["Chat stream", "Live prices", "/ws/chat", "/sse/prices"] {
        assert!(!text.contains(gone), "{what}: {gone} in\n{text}");
    }
}

// ---------------------------------------------------------------- import

/// AC-16.a: Postman `mode: graphql` → `kind: graphql` + `Body::Graphql` with the
/// variables text kept; no `import.graphql_as_raw`.
#[test]
fn ac16_a_postman_graphql_body() {
    let imported = postman_graphql("{\"x\":1}");
    let r = named(&imported, "Q");
    assert_eq!(r.kind, RequestKind::Graphql);
    assert_eq!(graphql(&r), ("{ a }".into(), "{\"x\":1}".into()));
    assert!(
        with_code(&imported.warnings, "import.graphql_as_raw").is_empty(),
        "{:?}",
        imported.warnings
    );
}

/// AC-16.b: Bruno `body:graphql` + `body:graphql:vars` → `Body::Graphql` holding both;
/// no `import.block_kept`.
#[test]
fn ac16_b_bruno_graphql_and_vars_blocks() {
    let text = "meta {\n  name: Q\n  type: graphql\n  seq: 1\n}\n\npost {\n  url: https://api.example.com/graphql\n  body: graphql\n  auth: none\n}\n\nbody:graphql {\n  { a }\n}\n\nbody:graphql:vars {\n  {\"x\":1}\n}\n";
    let imported = parse(ImportFormat::Bruno, text.as_bytes()).unwrap();
    let r = named(&imported, "Q");
    assert_eq!(r.kind, RequestKind::Graphql);
    let (query, variables) = graphql(&r);
    assert_eq!(query.trim(), "{ a }");
    assert_eq!(variables.trim(), "{\"x\":1}");
    assert!(
        with_code(&imported.warnings, "import.block_kept").is_empty(),
        "{:?}",
        imported.warnings
    );
    assert!(
        with_code(&imported.warnings, "import.graphql_as_raw").is_empty(),
        "{:?}",
        imported.warnings
    );
}

/// AC-16.c: Insomnia body `mimeType: application/graphql` → `kind: graphql`, query
/// `{ a }`, variables as JSON text.
#[test]
fn ac16_c_insomnia_graphql_body() {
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
    let (query, variables) = graphql(&r);
    assert_eq!(query, "{ a }");
    let vars: Value = serde_json::from_str(&variables)
        .unwrap_or_else(|e| panic!("variables not JSON text ({e}): {variables}"));
    assert_eq!(vars, json!({"x": 1}));
}

/// AC-16.d: Insomnia `websocket_request` `ws-req_1` → request `kind: websocket` with
/// name, url, headers and auth; no `import.resource_skipped` for it.
#[test]
fn ac16_d_insomnia_websocket_request() {
    let imported = insomnia(vec![json!({
        "_id": "ws-req_1", "parentId": "wrk_1", "name": "Feed",
        "url": "wss://api.example.com/feed",
        "headers": [{"name": "X-Trace", "value": "t1"}],
        "authentication": {"type": "bearer", "token": "abc"},
        "parameters": [],
        "_type": "websocket_request"
    })]);
    let r = named(&imported, "Feed");
    assert_eq!(r.kind, RequestKind::Websocket);
    assert_eq!(r.url, "wss://api.example.com/feed");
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
    assert!(
        with_code(&imported.warnings, "import.resource_skipped").is_empty(),
        "{:?}",
        imported.warnings
    );
}

/// AC-16.e: Insomnia `grpc_request` → `import.resource_skipped {kind: grpc}`.
#[test]
fn ac16_e_insomnia_grpc_still_skipped() {
    let imported = insomnia(vec![json!({
        "_id": "greq_1", "parentId": "wrk_1", "name": "Stock",
        "url": "grpc.example.com:443", "protoFileId": "pf_1",
        "protoMethodName": "/shop.Stock/Get", "metadata": [], "body": {"text": "{}"},
        "_type": "grpc_request"
    })]);
    let skipped = with_code(&imported.warnings, "import.resource_skipped");
    assert_eq!(skipped.len(), 1, "{:?}", imported.warnings);
    assert_eq!(
        skipped[0].args.get("kind").map(String::as_str),
        Some("grpc")
    );
}

/// AC-16.e: Postman GraphQL `variables` that are not JSON → kept as text, 0 warnings.
#[test]
fn ac16_e_postman_non_json_variables_kept_without_warning() {
    let imported = postman_graphql("not json {");
    let r = named(&imported, "Q");
    assert_eq!(r.kind, RequestKind::Graphql);
    assert_eq!(graphql(&r).1, "not json {");
    assert!(imported.warnings.is_empty(), "{:?}", imported.warnings);
}

// ---------------------------------------------------------------- export

/// AC-17.a: Postman export of `Countries` → `body.mode: graphql`, `graphql.query`,
/// `graphql.variables` as text; importing it back gives the same GraphQL body.
#[test]
fn ac17_a_postman_export_graphql_round_trips() {
    let exported = postman::export(&protocols(), &[]);
    let doc: Value = serde_json::from_str(&exported.text).unwrap();
    let item = doc["item"]
        .as_array()
        .and_then(|items| items.iter().find(|i| i["name"] == "Countries"))
        .unwrap_or_else(|| panic!("no Countries item in\n{}", exported.text));
    let body = &item["request"]["body"];
    assert_eq!(body["mode"], "graphql", "{body}");
    assert_eq!(body["graphql"]["query"], QUERY, "{body}");
    assert_eq!(body["graphql"]["variables"], VARIABLES, "{body}");

    let back = parse(ImportFormat::PostmanCollection, exported.text.as_bytes()).unwrap();
    let r = named(&back, "Countries");
    assert_eq!(r.kind, RequestKind::Graphql);
    assert_eq!(graphql(&r), (QUERY.into(), VARIABLES.into()));
}

/// AC-17.d: Postman export of `Protocols` leaves out `Chat stream` and `Live prices`
/// with exactly two `export.kind_skipped` (websocket, sse); `Countries` stays.
#[test]
fn ac17_d_postman_collection_skips_realtime() {
    let exported = postman::export(&protocols(), &[]);
    assert_realtime_left_out("postman", &exported);
    let doc: Value = serde_json::from_str(&exported.text).unwrap();
    let names: Vec<&str> = doc["item"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|i| i["name"].as_str())
        .collect();
    assert_eq!(names, ["Countries"], "{}", exported.text);
}

/// AC-17.d: HAR export of `Protocols` → only `Countries`, a POST with a JSON body;
/// two `export.kind_skipped`.
#[test]
fn ac17_d_har_collection_skips_realtime_and_posts_json() {
    let exported = har::export(&protocols(), &[]);
    assert_realtime_left_out("har", &exported);
    let doc: Value = serde_json::from_str(&exported.text).unwrap();
    let entries = doc["log"]["entries"].as_array().unwrap();
    assert_eq!(entries.len(), 1, "{}", exported.text);
    let req = &entries[0]["request"];
    assert_eq!(req["method"], "POST", "{req}");
    assert_eq!(req["url"], "https://api.example.com/graphql", "{req}");
    let post = &req["postData"];
    assert!(
        post["mimeType"]
            .as_str()
            .is_some_and(|m| m.starts_with("application/json")),
        "{post}"
    );
    let text = post["text"].as_str().unwrap_or_default();
    let body: Value = serde_json::from_str(text)
        .unwrap_or_else(|e| panic!("postData.text not JSON ({e}): {text}"));
    assert_eq!(body["query"], QUERY, "{body}");
}

/// AC-17.d: OpenAPI export of `Protocols` → only `POST /graphql` with a JSON request
/// body; two `export.kind_skipped`.
#[test]
fn ac17_d_openapi_collection_skips_realtime_and_posts_json() {
    let exported = openapi::export(&protocols(), &[]);
    assert_realtime_left_out("openapi", &exported);
    let doc: Value = from_yaml(&exported.text)
        .unwrap_or_else(|e| panic!("not YAML ({e:?}):\n{}", exported.text));
    let paths = doc["paths"].as_object().unwrap();
    assert_eq!(
        paths.keys().map(String::as_str).collect::<Vec<_>>(),
        ["/graphql"],
        "{}",
        exported.text
    );
    let op = &paths["/graphql"]["post"];
    assert_eq!(op["summary"], "Countries", "{op}");
    assert!(
        op["requestBody"]["content"]
            .as_object()
            .is_some_and(|c| c.contains_key("application/json")),
        "{op}"
    );
}
