//! The gRPC and MCP request kinds through IPC: `request_edit` `Kind` / `Grpc` / `Mcp` on
//! the engine draft, and `item_create` with a request kind.

use sendrook_grpc::fixture::FixtureOptions;
use sendrook_model::RequestKind;
use serde_json::{Value, json};

use super::support::*;

/// `rpc-api` with `Ping` (`GET https://api.test/ping`) and `Socket` (`GET wss://x`) added.
fn kinds_fx() -> RpcFx {
    rpc_fx_with(FixtureOptions::default(), true, |_| {
        vec![
            request("Ping", RequestKind::Http, "GET", "https://api.test/ping"),
            request("Socket", RequestKind::Http, "GET", "wss://x"),
        ]
    })
}

fn edit(fx: &RpcFx, id: sendrook_model::Id, edit: Value) -> Value {
    ok(fx.main(), "request_edit", json!({ "id": id, "edit": edit }))["request"].clone()
}

fn get(fx: &RpcFx, id: sendrook_model::Id) -> Value {
    ok(fx.main(), "request_get", json!({ "id": id }))["request"].clone()
}

#[test]
fn ac03_a_ping_to_grpc_gets_the_default_grpc_block_and_keeps_method_and_body() {
    let fx = kinds_fx();
    let ping = fx.extra[0];
    let before = get(&fx, ping);
    let after = edit(&fx, ping, json!({ "Kind": "grpc" }));
    assert_eq!(after["kind"], "grpc", "{after}");
    assert_eq!(
        after["grpc"],
        json!({ "source": { "type": "reflection" } }),
        "{after}"
    );
    assert_eq!(after["method"], before["method"], "{after}");
    assert_eq!(after["body"], before["body"], "{after}");
}

#[test]
fn ac03_b_to_mcp_picks_http_for_http_urls_and_stdio_otherwise() {
    let fx = kinds_fx();
    let ping = edit(&fx, fx.extra[0], json!({ "Kind": "mcp" }));
    assert_eq!(ping["kind"], "mcp", "{ping}");
    assert_eq!(ping["mcp"]["transport"]["type"], "http", "{ping}");

    let socket = edit(&fx, fx.extra[1], json!({ "Kind": "mcp" }));
    assert_eq!(
        socket["mcp"]["transport"],
        json!({ "type": "stdio", "command": "" }),
        "{socket}"
    );
}

#[test]
fn ac03_c_grpc_and_mcp_blocks_survive_a_round_trip_through_http() {
    let fx = kinds_fx();
    edit(&fx, fx.ids.say_hello, json!({ "Kind": "http" }));
    let back = edit(&fx, fx.ids.say_hello, json!({ "Kind": "grpc" }));
    assert_eq!(
        back["grpc"]["method"], "helloworld.Greeter/SayHello",
        "{back}"
    );

    let mcp = get(&fx, fx.ids.local_tools)["mcp"].clone();
    let http = edit(&fx, fx.ids.local_tools, json!({ "Kind": "http" }));
    // `http` is the default kind, which the request leaves out.
    assert!(http.get("kind").is_none_or(|k| k == "http"), "{http}");
    assert_eq!(http["mcp"], mcp, "the mcp block stays while HTTP: {http}");
    let back = edit(&fx, fx.ids.local_tools, json!({ "Kind": "mcp" }));
    assert_eq!(back["mcp"], mcp, "{back}");
}

#[test]
fn ac03_d_grpc_and_mcp_edits_replace_or_remove_the_block() {
    let fx = kinds_fx();
    let spec = json!({ "source": { "type": "reflection" }, "method": "helloworld.Greeter/Chat" });
    let replaced = edit(&fx, fx.ids.say_hello, json!({ "Grpc": spec }));
    assert_eq!(replaced["grpc"], spec, "{replaced}");
    let removed = edit(&fx, fx.ids.say_hello, json!({ "Grpc": null }));
    assert!(removed.get("grpc").is_none_or(Value::is_null), "{removed}");

    let mcp = json!({ "transport": { "type": "http" } });
    let replaced = edit(&fx, fx.ids.local_tools, json!({ "Mcp": mcp }));
    assert_eq!(replaced["mcp"], mcp, "{replaced}");
    let removed = edit(&fx, fx.ids.local_tools, json!({ "Mcp": null }));
    assert!(removed.get("mcp").is_none_or(Value::is_null), "{removed}");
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
fn ac03_e_item_create_with_grpc_or_mcp_puts_the_kind_in_the_tree() {
    let fx = rpc_fx();
    for (kind, name) in [("grpc", "New gRPC Request"), ("mcp", "New MCP Request")] {
        let made = ok(
            fx.main(),
            "item_create",
            json!({
                "parent": { "Collection": fx.ids.rpc },
                "kind": "Request",
                "name": name,
                "index": null,
                "requestKind": kind,
            }),
        );
        let mut found = Vec::new();
        nodes_named(&made[1]["nodes"], name, &mut found);
        assert_eq!(found.len(), 1, "{}", made[1]);
        assert_eq!(found[0]["id"], made[0]);
        assert_eq!(found[0]["request_kind"], kind, "{}", found[0]);
    }
}

#[test]
fn ac03_e_request_edit_kind_mcp_announces_workspace_changed() {
    let fx = kinds_fx();
    let changed = on_window(fx.main(), "workspace://changed");
    let draft = edit(&fx, fx.extra[0], json!({ "Kind": "mcp" }));
    assert_eq!(draft["kind"], "mcp", "{draft}");
    changed.wait("workspace://changed", |_| true);
}
