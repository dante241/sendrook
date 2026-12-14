// Insomnia gRPC requests (v4 `grpc_request`, v5 `greq_*`) read as `kind: grpc`, and a
// collection holding gRPC and MCP requests written as Postman, HAR and OpenAPI.
//
// Clauses: AC-18.a, AC-18.b, AC-18.c, AC-18.d, AC-18.e.

use sendrook_import::export::{har, openapi, postman};
use sendrook_import::{ImportFormat, Imported, parse};
use sendrook_model::{
    Auth, Collection, Diagnostic, Exported, Extra, GrpcSource, GrpcSpec, Id, Item, McpCall,
    McpCallKind, McpSpec, McpTransport, Request, RequestKind, RequestSettings, Scripts,
};
use serde_json::{Value, json};

fn with_code<'a>(warnings: &'a [Diagnostic], code: &str) -> Vec<&'a Diagnostic> {
    warnings.iter().filter(|d| d.code == code).collect()
}

fn requests<'a>(items: &'a [Item], out: &mut Vec<&'a Request>) {
    for item in items {
        match item {
            Item::Request(r) => out.push(r),
            Item::Folder(f) => requests(&f.items, out),
        }
    }
}

fn named<'a>(imported: &'a Imported, name: &str) -> &'a Request {
    let mut all = vec![];
    for c in &imported.collections {
        requests(&c.items, &mut all);
    }
    all.into_iter()
        .find(|r| r.name == name)
        .unwrap_or_else(|| panic!("no request {name}: {imported:?}"))
}

/// Metadata of the gRPC request: `x-trace: t1` and `x-off: 0` (`disabled: true`).
fn metadata() -> Value {
    json!([
        {"name": "x-trace", "value": "t1"},
        {"name": "x-off", "value": "0", "disabled": true}
    ])
}

/// Insomnia v4 export with one `grpc_request` `Hello` (fields of AC-18.a), `extra`
/// fields added to it.
fn v4(extra: Value) -> Imported {
    let mut req = json!({
        "_id": "greq_1",
        "parentId": "wrk_1",
        "name": "Hello",
        "url": "grpc://h:1",
        "protoMethodName": "/helloworld.Greeter/SayHello",
        "body": {"text": "{\"name\":\"a\"}"},
        "metadata": metadata(),
        "_type": "grpc_request"
    });
    for (k, v) in extra.as_object().unwrap() {
        req[k] = v.clone();
    }
    let doc = json!({
        "_type": "export",
        "__export_format": 4,
        "__export_date": "2026-12-01T00:00:00.000Z",
        "__export_source": "insomnia.desktop.app:v2023.5.8",
        "resources": [
            {"_id": "wrk_1", "parentId": null, "name": "Ins", "scope": "collection", "_type": "workspace"},
            req
        ]
    });
    parse(ImportFormat::Insomnia4, doc.to_string().as_bytes()).unwrap()
}

/// Insomnia v5 collection with the same request as a `greq_*` node, `extra` fields
/// added to it.
fn v5(extra: Value) -> Imported {
    let mut req = json!({
        "url": "grpc://h:1",
        "name": "Hello",
        "meta": {"id": "greq_1", "sortKey": 1},
        "protoMethodName": "/helloworld.Greeter/SayHello",
        "body": {"text": "{\"name\":\"a\"}"},
        "metadata": metadata()
    });
    for (k, v) in extra.as_object().unwrap() {
        req[k] = v.clone();
    }
    let doc = json!({
        "type": "collection.insomnia.rest/5.0",
        "name": "Ins",
        "meta": {"id": "wrk_1"},
        "collection": [req]
    });
    parse(ImportFormat::Insomnia5, doc.to_string().as_bytes()).unwrap()
}

/// `Hello` as AC-18.a states it.
fn assert_hello(what: &str, imported: &Imported) {
    let r = named(imported, "Hello");
    assert_eq!(r.kind, RequestKind::Grpc, "{what}");
    assert_eq!(r.url, "grpc://h:1", "{what}");
    let grpc = r.grpc.as_ref().unwrap_or_else(|| panic!("{what}: no grpc"));
    assert_eq!(grpc.method, "helloworld.Greeter/SayHello", "{what}");
    assert_eq!(grpc.message, r#"{"name":"a"}"#, "{what}");
    assert_eq!(grpc.source, GrpcSource::Reflection, "{what}");
    let trace = (r.headers.iter())
        .find(|h| h.key == "x-trace")
        .unwrap_or_else(|| panic!("{what}: no x-trace header: {:?}", r.headers));
    assert_eq!(trace.value, "t1", "{what}");
    assert!(trace.enabled, "{what}");
}

/// No `import.resource_skipped {kind: grpc}` left.
fn assert_grpc_not_skipped(what: &str, imported: &Imported) {
    let skipped = with_code(&imported.warnings, "import.resource_skipped");
    assert!(
        !skipped
            .iter()
            .any(|d| d.args.get("kind").map(String::as_str) == Some("grpc")),
        "{what}: {:?}",
        imported.warnings
    );
}

// ---------------------------------------------------------------- import

#[test]
fn ac18_a_insomnia_v4_grpc_request() {
    let imported = v4(json!({}));
    assert_hello("v4", &imported);
    assert_grpc_not_skipped("v4", &imported);
}

#[test]
fn ac18_b_insomnia_v5_greq() {
    let imported = v5(json!({}));
    assert_hello("v5", &imported);
    assert_grpc_not_skipped("v5", &imported);
}

#[test]
fn ac18_c_proto_file_id_warns_and_still_imports() {
    for (what, imported) in [
        ("v4", v4(json!({"protoFileId": "pf_1"}))),
        ("v5", v5(json!({"protoFileId": "pf_1"}))),
    ] {
        assert_eq!(
            with_code(&imported.warnings, "import.grpc_proto_not_imported").len(),
            1,
            "{what}: {:?}",
            imported.warnings
        );
        assert_grpc_not_skipped(what, &imported);
        assert_hello(what, &imported);
    }
}

#[test]
fn ac18_d_disabled_metadata_is_a_disabled_header() {
    for (what, imported) in [("v4", v4(json!({}))), ("v5", v5(json!({})))] {
        let r = named(&imported, "Hello");
        assert_eq!(r.kind, RequestKind::Grpc, "{what}");
        let off = (r.headers.iter())
            .find(|h| h.key == "x-off")
            .unwrap_or_else(|| panic!("{what}: no x-off header: {:?}", r.headers));
        assert_eq!(off.value, "0", "{what}");
        assert!(!off.enabled, "{what}");
    }
}

#[test]
fn ac18_a_ac18_b_bare_host_port_url_gets_the_plaintext_scheme() {
    for (what, imported) in [
        ("v4", v4(json!({"url": "127.0.0.1:50051"}))),
        ("v5", v5(json!({"url": "127.0.0.1:50051"}))),
    ] {
        assert_eq!(
            named(&imported, "Hello").url,
            "grpc://127.0.0.1:50051",
            "{what}"
        );
    }
}

#[test]
fn ac18_a_ac18_b_grpcs_url_keeps_tls_and_a_variable_url_stays() {
    for (url, want) in [
        ("grpcs://h:443", "grpcs://h:443"),
        ("{{ _.base }}/x", "{{base}}/x"),
    ] {
        for (what, imported) in [
            ("v4", v4(json!({ "url": url }))),
            ("v5", v5(json!({ "url": url }))),
        ] {
            assert_eq!(named(&imported, "Hello").url, want, "{what}: {url}");
        }
    }
}

// ---------------------------------------------------------------- export

/// Collection `RPC`: `List users` (HTTP), `Greeter.SayHello` (gRPC), `Local tools`
/// (MCP).
fn rpc() -> Collection {
    let mut http = Request::new_of_kind("List users", RequestKind::Http);
    http.url = "https://api.example.com/users".into();
    let mut grpc = Request::new_of_kind("Greeter.SayHello", RequestKind::Grpc);
    grpc.url = "grpc://h:1".into();
    grpc.grpc = Some(GrpcSpec {
        source: GrpcSource::Reflection,
        method: "helloworld.Greeter/SayHello".into(),
        message: r#"{"name": "a"}"#.into(),
        extra: Extra::new(),
    });
    let mut mcp = Request::new_of_kind("Local tools", RequestKind::Mcp);
    mcp.mcp = Some(McpSpec {
        transport: McpTransport::stdio("node files-mcp.mjs --era legacy"),
        call: Some(McpCall {
            kind: McpCallKind::Tool,
            name: "search_files".into(),
            arguments: r#"{"pattern": "**/*.yaml"}"#.into(),
        }),
        extra: Extra::new(),
    });
    Collection {
        id: Id::new(),
        name: "RPC".into(),
        auth: Auth::Inherit,
        settings: RequestSettings::default(),
        description: String::new(),
        variables: vec![],
        headers: vec![],
        items: vec![Item::Request(http), Item::Request(grpc), Item::Request(mcp)],
        scripts: Scripts::default(),
        extra: Extra::new(),
    }
}

fn assert_rpc_left_out(what: &str, exported: &Exported) {
    let mut kinds: Vec<String> = with_code(&exported.warnings, "export.kind_skipped")
        .iter()
        .map(|d| d.args.get("kind").cloned().unwrap_or_default())
        .collect();
    kinds.sort_unstable();
    assert_eq!(kinds, ["grpc", "mcp"], "{what}: {:?}", exported.warnings);
    let text = &exported.text;
    for gone in [
        "Greeter.SayHello",
        "grpc://h:1",
        "Local tools",
        "files-mcp",
        "search_files",
    ] {
        assert!(!text.contains(gone), "{what}: {gone} in\n{text}");
    }
    assert!(
        text.contains("/users"),
        "{what}: HTTP request missing\n{text}"
    );
}

#[test]
fn ac18_e_collection_exports_skip_grpc_and_mcp() {
    let rpc = rpc();
    assert_rpc_left_out("postman", &postman::export(&rpc, &[]));
    assert_rpc_left_out("har", &har::export(&rpc, &[]));
    assert_rpc_left_out("openapi", &openapi::export(&rpc, &[]));
}
