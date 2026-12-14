//! AC-18.a–d: Insomnia gRPC requests import as `kind: grpc`.

use sendrook_import::{ImportFormat, Imported, parse};
use sendrook_model::{GrpcSource, Item, Request, RequestKind};
use serde_json::{Value, json};

use crate::support::{arg, with_code};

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

fn metadata() -> Value {
    json!([
        {"name": "x-trace", "value": "t1"},
        {"name": "x-off", "value": "0", "disabled": true}
    ])
}

fn v4(extra: Value) -> Imported {
    let mut req = json!({
        "_id": "greq_1", "parentId": "wrk_1", "name": "Hello",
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

fn v5() -> Imported {
    let doc = json!({
        "type": "collection.insomnia.rest/5.0",
        "name": "Ins",
        "meta": {"id": "wrk_1"},
        "collection": [{
            "url": "grpc://h:1",
            "name": "Hello",
            "meta": {"id": "greq_1", "sortKey": 1},
            "protoMethodName": "/helloworld.Greeter/SayHello",
            "body": {"text": "{\"name\":\"a\"}"},
            "metadata": metadata()
        }]
    });
    parse(ImportFormat::Insomnia5, doc.to_string().as_bytes()).unwrap()
}

fn assert_hello(imported: &Imported) {
    let r = named(imported, "Hello");
    assert_eq!(r.kind, RequestKind::Grpc);
    assert_eq!(r.url, "grpc://h:1");
    let grpc = r.grpc.as_ref().expect("grpc block");
    assert_eq!(grpc.method, "helloworld.Greeter/SayHello");
    assert_eq!(grpc.message, r#"{"name":"a"}"#);
    assert_eq!(grpc.source, GrpcSource::Reflection);
    let trace = r.headers.iter().find(|h| h.key == "x-trace").unwrap();
    assert_eq!(trace.value, "t1");
    assert!(trace.enabled);
}

#[test]
fn ac18_a_insomnia_v4_grpc_request() {
    assert_hello(&v4(json!({})));
}

#[test]
fn ac18_b_insomnia_v5_greq() {
    assert_hello(&v5());
}

#[test]
fn ac18_c_proto_file_warned_not_skipped() {
    let imported = v4(json!({"protoFileId": "pf_1"}));
    assert_eq!(
        with_code(&imported.warnings, "import.grpc_proto_not_imported").len(),
        1,
        "{:?}",
        imported.warnings
    );
    for i in [&imported, &v4(json!({})), &v5()] {
        assert!(
            !with_code(&i.warnings, "import.resource_skipped")
                .iter()
                .any(|d| arg(d, "kind") == Some("grpc")),
            "{:?}",
            i.warnings
        );
    }
    assert_hello(&imported);
}

#[test]
fn ac18_d_disabled_metadata_is_a_disabled_header() {
    for imported in [v4(json!({})), v5()] {
        let r = named(&imported, "Hello");
        let off = r.headers.iter().find(|h| h.key == "x-off").unwrap();
        assert!(!off.enabled);
    }
}
