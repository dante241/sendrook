// Insomnia Socket.IO requests (v5 `meta.id` `socketio-req_*`, v4 `_id` `socketio-req_*`)
// read as `kind: socketio`.
//
// Clauses: AC-17.a, AC-17.b, AC-17.c, AC-17.d, AC-17.e, AC-17.f, AC-17.g.

use sendrook_import::{ImportFormat, Imported, parse};
use sendrook_model::{Auth, Diagnostic, Item, Request, RequestKind};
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

/// Fields of the Socket.IO request `Live` shared by v4 and v5 (AC-17.a–d, AC-17.g).
fn live_fields() -> Value {
    json!({
        "name": "Live",
        "url": "http://localhost:3000/admin",
        "headers": [
            {"name": "x-trace", "value": "t1"},
            {"name": "x-off", "value": "0", "disabled": true}
        ],
        "parameters": [{"name": "room", "value": "ops"}],
        "authentication": {"type": "bearer", "token": "tk"},
        "settings": {"path": "/rt/"},
        "eventListeners": [{"eventName": "notify"}, {"eventName": "presence"}],
        "body": {
            "eventName": "join",
            "ack": true,
            "args": [
                {"value": "\"ops\"", "mode": "application/json"},
                {"value": "hello", "mode": "text/plain"}
            ]
        }
    })
}

fn merged(mut base: Value, extra: Value) -> Value {
    for (k, v) in extra.as_object().unwrap() {
        base[k] = v.clone();
    }
    base
}

/// Insomnia v5 collection with `Live` as item `socketio-req_1`, `extra` fields added.
fn v5(extra: Value) -> Imported {
    let req = merged(
        merged(
            live_fields(),
            json!({"meta": {"id": "socketio-req_1", "sortKey": 1}}),
        ),
        extra,
    );
    let doc = json!({
        "type": "collection.insomnia.rest/5.0",
        "name": "Ins",
        "meta": {"id": "wrk_1"},
        "collection": [req]
    });
    parse(ImportFormat::Insomnia5, doc.to_string().as_bytes()).unwrap()
}

/// Insomnia v4 export with `Live` as resource `_id: socketio-req_abc`, `extra` fields
/// added. The mapping keys on the `_id` prefix (D11), not on `_type`.
fn v4(extra: Value) -> Imported {
    let req = merged(
        merged(
            live_fields(),
            json!({"_id": "socketio-req_abc", "parentId": "wrk_1", "_type": "socketio_request"}),
        ),
        extra,
    );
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

/// `Live` mapped as AC-17.a–d and AC-17.g state.
fn assert_live(what: &str, imported: &Imported) {
    let r = named(imported, "Live");
    assert_eq!(r.kind, RequestKind::Socketio, "{what}");
    assert_eq!(r.url, "http://localhost:3000/admin", "{what}");

    let header = |key: &str| {
        (r.headers.iter())
            .find(|h| h.key == key)
            .unwrap_or_else(|| panic!("{what}: no header {key}: {:?}", r.headers))
    };
    assert_eq!(header("x-trace").value, "t1", "{what}");
    assert!(header("x-trace").enabled, "{what}");
    // AC-17.g: `disabled: true` → `enabled: false`.
    assert_eq!(header("x-off").value, "0", "{what}");
    assert!(!header("x-off").enabled, "{what}");

    let room = (r.params.iter())
        .find(|p| p.key == "room")
        .unwrap_or_else(|| panic!("{what}: no param room: {:?}", r.params));
    assert_eq!(room.value, "ops", "{what}");

    match &r.auth {
        Auth::Bearer(b) => assert_eq!(b.token, "tk", "{what}"),
        other => panic!("{what}: auth {other:?}"),
    }

    let spec = r
        .socketio
        .as_ref()
        .unwrap_or_else(|| panic!("{what}: no socketio spec"));
    assert_eq!(spec.path, "/rt/", "{what}");
    assert_eq!(spec.listeners, ["notify", "presence"], "{what}");
    assert_eq!(spec.messages.len(), 1, "{what}: {:?}", spec.messages);
    let emit = &spec.messages[0];
    assert_eq!(emit.name, "join", "{what}");
    assert_eq!(emit.event, "join", "{what}");
    assert!(emit.ack, "{what}");
    let args: Value = serde_json::from_str(&emit.args)
        .unwrap_or_else(|e| panic!("{what}: args {:?} not JSON: {e}", emit.args));
    assert_eq!(args, json!(["ops", "hello"]), "{what}");
}

fn assert_not_skipped(what: &str, imported: &Imported) {
    let skipped = with_code(&imported.warnings, "import.resource_skipped");
    assert!(skipped.is_empty(), "{what}: {skipped:?}");
}

#[test]
fn ac17_a_ac17_c_ac17_d_ac17_g_insomnia_v5_socketio_request() {
    let imported = v5(json!({}));
    assert_live("v5", &imported);
    assert_not_skipped("v5", &imported);
}

#[test]
fn ac17_b_empty_path_leaves_no_path_key() {
    let imported = v5(json!({"settings": {"path": ""}}));
    let r = named(&imported, "Live");
    let spec = r.socketio.as_ref().expect("socketio spec");
    assert_eq!(spec.path, "");
    let saved = serde_json::to_value(spec).unwrap();
    assert!(saved.get("path").is_none(), "{saved}");
}

#[test]
fn ac17_e_insomnia_v4_socketio_resource_same_mapping_not_skipped() {
    let imported = v4(json!({}));
    assert_live("v4", &imported);
    assert_not_skipped("v4", &imported);
}

#[test]
fn ac17_f_invalid_json_arg_becomes_a_string_and_warns_with_location() {
    let body = json!({
        "eventName": "join",
        "ack": true,
        "args": [{"value": "{bad", "mode": "application/json"}]
    });
    for (what, imported) in [
        ("v5", v5(json!({"body": body.clone()}))),
        ("v4", v4(json!({"body": body}))),
    ] {
        let r = named(&imported, "Live");
        let spec = r.socketio.as_ref().expect("socketio spec");
        assert_eq!(spec.messages.len(), 1, "{what}: {:?}", spec.messages);
        let args: Value = serde_json::from_str(&spec.messages[0].args).unwrap();
        assert_eq!(args, json!(["{bad"]), "{what}");
        let coerced = with_code(&imported.warnings, "import.value_coerced");
        assert_eq!(coerced.len(), 1, "{what}: {:?}", imported.warnings);
        let location = coerced[0].args.get("location").map(String::as_str);
        assert!(
            location.is_some_and(|l| !l.is_empty()),
            "{what}: {:?}",
            coerced[0]
        );
    }
}
