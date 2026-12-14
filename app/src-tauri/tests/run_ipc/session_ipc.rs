//! Request kind over IPC: `item_create` with a `requestKind` and `request_edit` with
//! `{Kind: …}`, against workspace `shop-api` open in `main`; the GraphQL/session command
//! registration (capability, `build.rs`, command registry, body length) and the
//! frozen Fluent strings of the GraphQL and realtime GUI.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use crate::support::*;

/// The tree node with id `id`, searched depth-first.
fn node<'a>(nodes: &'a [Value], id: &str) -> Option<&'a Value> {
    nodes.iter().find_map(|n| {
        if n["id"] == id {
            Some(n)
        } else {
            node(n["children"].as_array().unwrap(), id)
        }
    })
}

fn opened() -> (Harness, Shop) {
    let h = harness();
    let ws = shop(&server());
    let path = ws.root().to_string_lossy().into_owned();
    ok(&h.main, "workspace_open", json!({ "path": path }));
    (h, ws)
}

#[test]
fn ac18_h_item_create_with_graphql_kind_puts_a_graphql_request_in_the_tree() {
    let (h, ws) = opened();
    let made = ok(
        &h.main,
        "item_create",
        json!({
            "parent": { "Collection": ws.shop },
            "kind": "Request",
            "name": "New GraphQL Request",
            "index": null,
            "requestKind": "graphql",
        }),
    );
    let id = made[0].as_str().unwrap();
    let tree = made[1]["nodes"].as_array().unwrap();
    let created = node(tree, id).unwrap_or_else(|| panic!("{id} not in tree {}", made[1]));
    assert_eq!(created["name"], "New GraphQL Request");
    assert_eq!(created["request_kind"], "graphql", "{created}");
}

#[test]
fn ac03_h_request_edit_kind_graphql_switches_the_draft() {
    let (h, ws) = opened();
    let draft = ok(
        &h.main,
        "request_edit",
        json!({ "id": ws.get_json, "edit": { "Kind": "graphql" } }),
    );
    assert_eq!(draft["request"]["kind"], "graphql", "{draft}");
    assert_eq!(draft["dirty"], true);
    let seen = ok(&h.main, "request_get", json!({ "id": ws.get_json }));
    assert_eq!(seen, draft);
}

/// Session commands (`commands/session.rs`) and `graphql_schema` (`commands/request.rs`).
const SESSION_COMMANDS: &[&str] = &[
    "session_open",
    "session_send",
    "session_close",
    "session_message",
    "session_clear",
];

#[test]
fn ac18_g_session_and_graphql_commands_are_allowed_built_registered_and_thin() {
    let perms = permissions();
    let build = read("build.rs");
    let registry = read("src/lib.rs");
    let contract = read("tests/contract.rs");
    let bodies: BTreeMap<String, usize> = commands_in_source().into_iter().collect();
    let all = SESSION_COMMANDS.iter().map(|c| ("session", *c));
    for (module, cmd) in all.chain([("request", "graphql_schema")]) {
        assert!(
            perms.contains(&allow(cmd)),
            "default.json lacks {}",
            allow(cmd)
        );
        assert!(
            contract.contains(&format!("\"{cmd}\"")),
            "contract.rs command list lacks {cmd}"
        );
        assert!(
            build.contains(&format!("\"{cmd}\"")),
            "build.rs COMMANDS lacks {cmd}"
        );
        assert!(
            registry.contains(&format!("{module}::{cmd}")),
            "collect_commands! lacks {module}::{cmd}"
        );
        let lines = bodies
            .get(cmd)
            .unwrap_or_else(|| panic!("no command fn {cmd}"));
        assert!(*lines <= 20, "{cmd} spans {lines} lines");
    }
}

/// `key = value` entries of `locales/<lang>/<file>` (single-line values).
fn ftl(lang: &str, file: &str) -> BTreeMap<String, String> {
    let path = crate_dir().join(format!("../../locales/{lang}/{file}"));
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path:?}: {e}"));
    text.lines()
        .filter(|l| l.starts_with(|c: char| c.is_ascii_alphanumeric()))
        .filter_map(|l| l.split_once('='))
        .map(|(k, v)| (k.trim().to_string(), v.trim().to_string()))
        .collect()
}

/// The `en` strings of `protocols.ftl`, verbatim.
const PROTOCOLS_EN: &[(&str, &str)] = &[
    ("request-kind-http", "HTTP"),
    ("request-kind-graphql", "GraphQL"),
    ("request-kind-websocket", "WebSocket"),
    ("request-kind-sse", "Server-Sent Events"),
    ("graphql-tab-query", "Query"),
    ("graphql-tab-variables", "Variables"),
    ("graphql-tab-docs", "Docs"),
    ("graphql-run", "Run"),
    ("graphql-operation-label", "Operation"),
    ("graphql-completions-label", "Completions"),
    (
        "graphql-subscription-hint",
        "Subscriptions run over WebSocket (graphql-ws)",
    ),
    ("graphql-docs-load", "Load Schema"),
    ("graphql-docs-refetch", "Refetch Schema"),
    // Counts are plural selects; their variants are asserted in the test body.
    (
        "graphql-docs-caption",
        "Schema loaded { $time } · { $types ->",
    ),
    ("graphql-docs-source", "From introspection · { $types ->"),
    ("graphql-docs-search", "Search schema"),
    ("graphql-docs-empty", "No schema loaded"),
    ("graphql-docs-no-results", "No results"),
    ("realtime-kind-websocket", "WebSocket"),
    ("realtime-kind-sse", "SSE"),
    ("realtime-kind-mqtt", "MQTT"),
    ("realtime-kind-socketio", "Socket.IO"),
    ("realtime-status-live", "Live"),
    ("realtime-status-connecting", "Connecting"),
    ("realtime-status-closed", "Closed"),
    ("realtime-connect", "Connect"),
    ("realtime-disconnect", "Disconnect"),
    ("realtime-summary", "Connected { $duration } · { $count ->"),
    ("realtime-config-toggle", "Headers, Auth, Settings"),
    ("realtime-log-label", "Messages"),
    ("realtime-log-filter", "Filter messages"),
    ("realtime-log-all", "All"),
    ("realtime-log-sent", "Sent"),
    ("realtime-log-received", "Received"),
    ("realtime-log-clear", "Clear"),
    ("realtime-log-col-time", "Time"),
    ("realtime-log-col-message", "Message"),
    ("realtime-log-col-size", "Size"),
    // A select on `$agreed`: SSE and subprotocol-less WebSocket opens say only
    // "Connected"; the variants are asserted in the test body.
    ("realtime-log-open", "{ $agreed ->"),
    ("realtime-log-closed", "Closed { $code } { $reason }"),
    (
        "realtime-log-reconnect",
        "Reconnecting (attempt { $attempt })",
    ),
    ("realtime-composer-text", "Text"),
    ("realtime-composer-json", "JSON"),
    ("realtime-composer-binary", "Binary"),
    ("realtime-composer-saved", "Saved messages"),
    ("realtime-composer-save", "Save current…"),
    ("realtime-composer-send", "Send"),
    ("realtime-detail-title", "Message"),
    ("realtime-connection-title", "Connection"),
    ("realtime-connection-subprotocol", "Subprotocol"),
    ("realtime-connection-auth", "Auth"),
    ("realtime-connection-auth-source", "{ $type } · { $owner }"),
    ("realtime-connection-auth-owner-request", "request"),
    ("realtime-connection-auth-owner-folder", "from folder"),
    (
        "realtime-connection-auth-owner-collection",
        "from collection",
    ),
    ("realtime-connection-ping", "Ping every"),
    ("realtime-connection-ping-unit", "s"),
    ("realtime-connection-reconnect", "Reconnect automatically"),
];

const KINDS: &[&str] = &["http", "graphql", "websocket", "sse"];

#[test]
fn ac25_b_protocols_ftl_has_every_frozen_key_in_en_and_vi_without_em_dash() {
    let en = ftl("en", "protocols.ftl");
    let vi = ftl("vi", "protocols.ftl");
    let en_text = std::fs::read_to_string(crate_dir().join("../../locales/en/protocols.ftl"))
        .expect("en protocols.ftl");
    assert!(
        en_text.contains("[yes] Connected · subprotocol { $protocol }")
            && en_text.contains("*[no] Connected\n"),
        "en realtime-log-open variants"
    );
    for variants in [
        "[one] { $types } type\n   *[other] { $types } types\n",
        "[one] { $count } message\n   *[other] { $count } messages\n",
    ] {
        assert!(en_text.contains(variants), "en plural {variants}");
    }
    for (key, value) in PROTOCOLS_EN {
        assert_eq!(en.get(*key).map(String::as_str), Some(*value), "en {key}");
        assert!(
            vi.get(*key).is_some_and(|v| !v.is_empty()),
            "vi lacks {key}"
        );
    }
    assert_eq!(
        en.keys().collect::<Vec<_>>(),
        vi.keys().collect::<Vec<_>>(),
        "en/vi protocols.ftl keys differ"
    );
    for (lang, strings) in [("en", &en), ("vi", &vi)] {
        for (key, value) in strings {
            assert!(!value.contains('—'), "{lang} {key} has an em dash: {value}");
        }
    }
}

#[test]
fn ac25_b_palette_sidebar_and_menu_have_the_new_request_kind_keys() {
    for lang in ["en", "vi"] {
        let palette = ftl(lang, "palette.ftl");
        for kind in &KINDS[1..] {
            let key = format!("palette-cmd-new-request-{kind}");
            assert!(palette.contains_key(&key), "{lang} palette.ftl lacks {key}");
        }
        let mut side = ftl(lang, "sidebar.ftl");
        side.extend(ftl(lang, "menu.ftl"));
        let mut keys = vec!["ctx-request-kind".to_string()];
        for kind in KINDS {
            keys.push(format!("new-menu-request-{kind}"));
            keys.push(format!("ctx-request-kind-{kind}"));
        }
        for kind in &KINDS[1..] {
            keys.push(format!("sidebar-request-new-name-{kind}"));
        }
        for key in keys {
            assert!(
                side.contains_key(&key),
                "{lang} sidebar/menu.ftl lacks {key}"
            );
        }
        assert!(side.contains_key("sidebar-request-new-name"));
    }
    let mut en = ftl("en", "sidebar.ftl");
    en.extend(ftl("en", "menu.ftl"));
    for (key, value) in [
        ("sidebar-request-new-name-graphql", "New GraphQL Request"),
        (
            "sidebar-request-new-name-websocket",
            "New WebSocket Request",
        ),
        ("sidebar-request-new-name-sse", "New SSE Request"),
    ] {
        assert_eq!(en.get(key).map(String::as_str), Some(value), "en {key}");
    }
}
