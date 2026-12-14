//! The Socket.IO request kind and the graphql-ws block through IPC: `request_edit` `Kind`
//! / `Socketio` / `GraphqlWs` on the engine draft, and `item_create` with a request kind.

use sendrook_model::RequestKind;
use serde_json::{Value, json};

use super::support::*;

/// `dialects-api` with `Ping` (`GET https://api.test/ping`) added.
fn kinds_fx() -> DialectFx {
    dialect_fx_with(vec![request(
        "Ping",
        RequestKind::Http,
        "GET",
        "https://api.test/ping",
    )])
}

fn edit(fx: &DialectFx, id: sendrook_model::Id, edit: Value) -> Value {
    ok(fx.main(), "request_edit", json!({ "id": id, "edit": edit }))["request"].clone()
}

fn get(fx: &DialectFx, id: sendrook_model::Id) -> Value {
    ok(fx.main(), "request_get", json!({ "id": id }))["request"].clone()
}

fn absent(v: &Value, key: &str) -> bool {
    v.get(key).is_none_or(Value::is_null)
}

#[test]
fn ac03_a_ping_to_socketio_gets_the_default_block_and_keeps_method_and_url() {
    let fx = kinds_fx();
    let ping = fx.extra[0];
    let before = get(&fx, ping);
    let after = edit(&fx, ping, json!({ "Kind": "socketio" }));
    assert_eq!(after["kind"], "socketio", "{after}");
    // Every field of the default `SocketioSpec` is left out when written.
    assert_eq!(after["socketio"], json!({}), "{after}");
    assert_eq!(after["method"], "GET", "{after}");
    assert_eq!(after["method"], before["method"], "{after}");
    assert_eq!(after["url"], before["url"], "{after}");
}

#[test]
fn ac03_b_socketio_path_survives_a_round_trip_through_http() {
    let fx = kinds_fx();
    let ping = fx.extra[0];
    edit(&fx, ping, json!({ "Kind": "socketio" }));
    edit(&fx, ping, json!({ "Socketio": { "path": "/rt/" } }));
    let http = edit(&fx, ping, json!({ "Kind": "http" }));
    assert_eq!(http["socketio"]["path"], "/rt/", "kept while HTTP: {http}");
    let back = edit(&fx, ping, json!({ "Kind": "socketio" }));
    assert_eq!(back["kind"], "socketio", "{back}");
    assert_eq!(back["socketio"]["path"], "/rt/", "{back}");
}

#[test]
fn ac03_b_graphql_ws_survives_a_round_trip_through_http() {
    let fx = kinds_fx();
    let block = get(&fx, fx.ids.prices)["graphql_ws"].clone();
    assert!(!block.is_null(), "Prices has a graphql_ws block");
    let http = edit(&fx, fx.ids.prices, json!({ "Kind": "http" }));
    assert_eq!(http["graphql_ws"], block, "kept while HTTP: {http}");
    let back = edit(&fx, fx.ids.prices, json!({ "Kind": "graphql" }));
    assert_eq!(back["kind"], "graphql", "{back}");
    assert_eq!(back["graphql_ws"], block, "{back}");
}

#[test]
fn ac03_c_socketio_and_graphql_ws_edits_replace_or_remove_the_block() {
    let fx = kinds_fx();
    let spec = json!({ "path": "/rt/", "listeners": ["presence"] });
    let replaced = edit(&fx, fx.ids.sio_notifications, json!({ "Socketio": spec }));
    assert_eq!(replaced["socketio"], spec, "{replaced}");
    let removed = edit(&fx, fx.ids.sio_notifications, json!({ "Socketio": null }));
    assert!(absent(&removed, "socketio"), "{removed}");

    let ws = json!({ "url": "ws://127.0.0.1:1/custom", "protocol": "legacy" });
    let replaced = edit(&fx, fx.ids.prices, json!({ "GraphqlWs": ws }));
    assert_eq!(replaced["graphql_ws"], ws, "{replaced}");
    let removed = edit(&fx, fx.ids.prices, json!({ "GraphqlWs": null }));
    assert!(absent(&removed, "graphql_ws"), "{removed}");
}

/// Request nodes of `tree` named `name`, depth-first.
fn nodes_named(nodes: &Value, name: &str, out: &mut Vec<Value>) {
    for n in nodes.as_array().into_iter().flatten() {
        if n["name"] == name {
            out.push(n.clone());
        }
        nodes_named(&n["children"], name, out);
    }
}

#[test]
fn ac03_d_item_create_socketio_is_a_get_with_the_default_block() {
    let fx = dialect_fx();
    let made = ok(
        fx.main(),
        "item_create",
        json!({
            "parent": { "Collection": fx.ids.realtime },
            "kind": "Request",
            "name": "New Socket.IO Request",
            "index": null,
            "requestKind": "socketio",
        }),
    );
    let id: sendrook_model::Id = serde_json::from_value(made[0].clone()).unwrap();
    let r = get(&fx, id);
    assert_eq!(r["kind"], "socketio", "{r}");
    assert_eq!(r["method"], "GET", "{r}");
    assert_eq!(r["socketio"], json!({}), "{r}");
}

#[test]
fn ac03_e_item_create_with_socketio_puts_the_kind_in_the_tree() {
    let fx = dialect_fx();
    let name = "New Socket.IO Request";
    let made = ok(
        fx.main(),
        "item_create",
        json!({
            "parent": { "Collection": fx.ids.realtime },
            "kind": "Request",
            "name": name,
            "index": null,
            "requestKind": "socketio",
        }),
    );
    let mut found = Vec::new();
    nodes_named(&made[1]["nodes"], name, &mut found);
    assert_eq!(found.len(), 1, "{}", made[1]);
    assert_eq!(found[0]["id"], made[0]);
    assert_eq!(found[0]["request_kind"], "socketio", "{}", found[0]);
}

#[test]
fn ac03_e_request_edit_kind_socketio_announces_workspace_changed() {
    let fx = kinds_fx();
    let changed = on_window(fx.main(), "workspace://changed");
    let draft = edit(&fx, fx.extra[0], json!({ "Kind": "socketio" }));
    assert_eq!(draft["kind"], "socketio", "{draft}");
    changed.wait("workspace://changed", |_| true);
}
