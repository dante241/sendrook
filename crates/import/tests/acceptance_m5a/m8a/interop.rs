//! AC-17.a–g: Insomnia Socket.IO requests import as `kind: socketio`.

use sendrook_import::{ImportFormat, Imported, parse};
use sendrook_model::{Auth, Item, Request, RequestKind, SavedEmit};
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

/// The Socket.IO fields shared by the v4 resource and the v5 item; `args` and `path`
/// vary per test.
fn sio_fields(path: &str, args: Value) -> Value {
    json!({
        "name": "Notifications",
        "url": "http://localhost:3000/admin",
        "headers": [
            {"name": "x-trace", "value": "t1"},
            {"name": "x-off", "value": "0", "disabled": true}
        ],
        "parameters": [{"name": "token", "value": "1"}],
        "authentication": {"type": "bearer", "token": "abc"},
        "settings": {"path": path},
        "eventListeners": [
            {"eventName": "notify", "isOpen": true},
            {"eventName": "presence", "isOpen": true}
        ],
        "body": {"eventName": "join", "ack": true, "args": args}
    })
}

fn default_args() -> Value {
    json!([
        {"value": "\"ops\"", "mode": "application/json"},
        {"value": "hello", "mode": "text/plain"}
    ])
}

fn v5(path: &str, args: Value) -> Imported {
    let mut item = sio_fields(path, args);
    item["meta"] = json!({"id": "socketio-req_1", "sortKey": 1});
    let doc = json!({
        "type": "collection.insomnia.rest/5.0",
        "name": "Ins",
        "meta": {"id": "wrk_1"},
        "collection": [item]
    });
    parse(ImportFormat::Insomnia5, doc.to_string().as_bytes()).unwrap()
}

fn v4(path: &str, args: Value) -> Imported {
    let mut req = sio_fields(path, args);
    req["_id"] = json!("socketio-req_abc");
    req["parentId"] = json!("wrk_1");
    req["_type"] = json!("socketio_request");
    let doc = json!({
        "_type": "export",
        "__export_format": 4,
        "__export_date": "2026-12-01T00:00:00.000Z",
        "__export_source": "insomnia.desktop.app:v2024.1.0",
        "resources": [
            {"_id": "wrk_1", "parentId": null, "name": "Ins", "scope": "collection", "_type": "workspace"},
            req
        ]
    });
    parse(ImportFormat::Insomnia4, doc.to_string().as_bytes()).unwrap()
}

fn both() -> [Imported; 2] {
    [v5("/rt/", default_args()), v4("/rt/", default_args())]
}

#[test]
fn ac17_a_v5_socketio_item_is_a_socketio_request() {
    let imported = v5("/rt/", default_args());
    let r = named(&imported, "Notifications");
    assert_eq!(r.kind, RequestKind::Socketio);
    assert_eq!(r.url, "http://localhost:3000/admin");
    let trace = r.headers.iter().find(|h| h.key == "x-trace").unwrap();
    assert_eq!(trace.value, "t1");
    let token = r.params.iter().find(|p| p.key == "token").unwrap();
    assert_eq!(token.value, "1");
    match &r.auth {
        Auth::Bearer(b) => assert_eq!(b.token, "abc"),
        other => panic!("not bearer: {other:?}"),
    }
    assert!(r.socketio.is_some());
}

#[test]
fn ac17_b_settings_path() {
    for imported in both() {
        let r = named(&imported, "Notifications");
        assert_eq!(r.socketio.as_ref().unwrap().path, "/rt/");
    }
    let imported = v5("", default_args());
    let r = named(&imported, "Notifications");
    let spec = r.socketio.as_ref().unwrap();
    assert_eq!(spec.path, "");
    let v = serde_json::to_value(spec).unwrap();
    assert!(v.get("path").is_none(), "{v}");
}

#[test]
fn ac17_c_event_listeners() {
    for imported in both() {
        let r = named(&imported, "Notifications");
        assert_eq!(
            r.socketio.as_ref().unwrap().listeners,
            ["notify", "presence"]
        );
    }
}

#[test]
fn ac17_d_body_is_one_saved_emit() {
    for imported in both() {
        let r = named(&imported, "Notifications");
        assert_eq!(
            r.socketio.as_ref().unwrap().messages,
            [SavedEmit {
                name: "join".into(),
                event: "join".into(),
                args: r#"["ops","hello"]"#.into(),
                ack: true,
            }]
        );
    }
}

#[test]
fn ac17_e_v4_resource_same_mapping_not_skipped() {
    let imported = v4("/rt/", default_args());
    let r = named(&imported, "Notifications");
    assert_eq!(r.kind, RequestKind::Socketio);
    assert!(
        with_code(&imported.warnings, "import.resource_skipped").is_empty(),
        "{:?}",
        imported.warnings
    );
}

#[test]
fn ac17_f_bad_json_arg_coerced_to_string_with_warning() {
    let args = json!([{"value": "{bad", "mode": "application/json"}]);
    for imported in [v5("/rt/", args.clone()), v4("/rt/", args.clone())] {
        let r = named(&imported, "Notifications");
        let saved = &r.socketio.as_ref().unwrap().messages[0];
        let parsed: Value = serde_json::from_str(&saved.args).unwrap();
        assert_eq!(parsed, json!(["{bad"]));
        let coerced = with_code(&imported.warnings, "import.value_coerced");
        assert_eq!(coerced.len(), 1, "{:?}", imported.warnings);
        assert!(arg(coerced[0], "location").is_some(), "{:?}", coerced[0]);
    }
}

#[test]
fn ac17_g_disabled_header_kept_disabled() {
    for imported in both() {
        let r = named(&imported, "Notifications");
        let off = r.headers.iter().find(|h| h.key == "x-off").unwrap();
        assert!(!off.enabled);
    }
}
