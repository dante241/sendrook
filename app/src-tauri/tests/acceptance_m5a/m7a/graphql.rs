//! Request kind, GraphQL send and introspection through IPC.

use std::thread;
use std::time::Duration;

use sendrook_model::RequestKind;
use serde_json::{Value, json};

use super::support::*;

const M7A_TYPES: [&str; 13] = [
    "RequestKind",
    "RealtimeSpec",
    "SavedMessage",
    "MessageFormat",
    "GraphqlSchemaInfo",
    "SessionEvent",
    "SessionHandshake",
    "SessionMessage",
    "MessageDir",
    "MessageKind",
    "CloseBy",
    "OutgoingMessage",
    "MessageBody",
];

/// `(command, bindings.ts function)` of the IPC contract.
const M7A_COMMANDS: [(&str, &str); 6] = [
    ("graphql_schema", "graphqlSchema"),
    ("session_open", "sessionOpen"),
    ("session_send", "sessionSend"),
    ("session_close", "sessionClose"),
    ("session_message", "sessionMessage"),
    ("session_clear", "sessionClear"),
];

/// Sends `id` from tab `tab`; returns the terminal `response://<tab>` event (or the
/// command's error as `{"Err": e}`).
fn send(fx: &ProtoFx, tab: &str, id: sendrook_model::Id) -> Value {
    let events = on_window(fx.main(), &format!("response://{tab}"));
    if let Err(e) = invoke(fx.main(), "request_send", send_args(tab, id)) {
        return json!({ "Err": e });
    }
    events.wait("terminal", |v| {
        v.get("Completed").is_some() || v.get("Failed").is_some()
    })
}

#[test]
fn ac01_h_bindings_export_every_new_type_and_command() {
    let bindings = read("../ui/src/lib/bindings.ts");
    for name in M7A_TYPES {
        assert!(
            bindings.contains(&format!("export type {name} =")),
            "bindings.ts lacks {name}"
        );
    }
    for (cmd, f) in M7A_COMMANDS {
        assert!(
            bindings.contains(&format!("{f}: (")),
            "bindings.ts lacks {f}"
        );
        assert!(
            bindings.contains(&format!("\"{cmd}\"")),
            "bindings.ts lacks {cmd}"
        );
    }
    let pin = read("tests/bindings.rs");
    for name in M7A_TYPES {
        assert!(
            pin.contains(&format!("\"{name}\"")),
            "tests/bindings.rs does not pin {name}"
        );
    }
}

#[test]
fn ac03_h_request_edit_kind_returns_the_dirty_draft_request_get_sees() {
    let fx = proto_fx();
    let changed = on_window(fx.main(), "workspace://changed");
    let draft = ok(
        fx.main(),
        "request_edit",
        json!({ "id": fx.ids.get_json, "edit": { "Kind": "graphql" } }),
    );
    assert_eq!(draft["request"]["kind"], "graphql", "{draft}");
    assert_eq!(draft["dirty"], true, "{draft}");
    let got = ok(fx.main(), "request_get", json!({ "id": fx.ids.get_json }));
    assert_eq!(got["request"], draft["request"]);
    assert_eq!(got["dirty"], true);
    // A kind change re-labels the sidebar row, so it announces `workspace://changed`
    // (M7B AC-03.e supersedes the "no event" part of this clause).
    thread::sleep(Duration::from_millis(300));
    assert!(
        !changed.all().is_empty(),
        "kind edit did not announce workspace://changed"
    );
}

#[test]
fn ac04_a_request_send_posts_query_variables_operation_name_in_order() {
    let fx = proto_fx();
    let done = send(&fx, &tab_id(), fx.ids.countries);
    assert!(done.get("Completed").is_some(), "{done}");
    let hits = fx.gql.on("/graphql");
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].method, "POST");
    let text = hits[0].body_text();
    let body: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(body["query"], COUNTRIES_QUERY);
    assert_eq!(body["variables"], json!({ "continent": "AS" }));
    assert_eq!(body["operationName"], "Countries");
    assert_eq!(body.as_object().unwrap().len(), 3, "{text}");
    let pos = |k: &str| {
        text.find(&format!("\"{k}\""))
            .unwrap_or_else(|| panic!("no {k} in {text}"))
    };
    assert!(pos("query") < pos("variables"), "{text}");
    assert!(pos("variables") < pos("operationName"), "{text}");
}

#[test]
fn ac04_d_graphql_wire_headers_through_request_send() {
    let fx = proto_fx();
    let done = send(&fx, &tab_id(), fx.ids.countries);
    assert!(done.get("Completed").is_some(), "{done}");
    let hit = &fx.gql.on("/graphql")[0];
    assert_eq!(
        hit.header("content-type").as_deref(),
        Some("application/json")
    );
    assert_eq!(
        hit.header_all("accept"),
        vec!["application/graphql-response+json, application/json".to_owned()]
    );
}

#[test]
fn ac06_a_graphql_schema_introspects_with_the_inherited_auth() {
    let fx = proto_fx();
    let info = ok(
        fx.main(),
        "graphql_schema",
        json!({ "id": fx.ids.countries, "refresh": false }),
    );
    let hits = fx.gql.on("/graphql");
    assert_eq!(hits.len(), 1);
    assert!(hits[0].body_text().contains("__schema"));
    assert_eq!(
        hits[0].header("authorization").as_deref(),
        Some(format!("Bearer {TOKEN}").as_str())
    );
    assert_eq!(info["type_count"], 18, "{info}");
    let schema: Value = serde_json::from_str(info["schema_json"].as_str().unwrap()).unwrap();
    assert!(schema.get("queryType").is_some());
}

#[test]
fn ac06_h_graphql_schema_ipc_returns_the_info_and_coded_errors() {
    let mut broken = request(
        "Broken schema",
        RequestKind::Graphql,
        "POST",
        "{{countriesApi}}/graphql-500",
    );
    broken.body = graphql_body("{ a }", "", None);
    let broken_id = broken.id;
    let fx = proto_fx_with(&[broken]);
    let first = ok(
        fx.main(),
        "graphql_schema",
        json!({ "id": fx.ids.countries, "refresh": false }),
    );
    for key in ["fetched_unix_ms", "type_count", "schema_json"] {
        assert!(
            first.get(key).is_some(),
            "GraphqlSchemaInfo lacks {key}: {first}"
        );
    }
    let again = ok(
        fx.main(),
        "graphql_schema",
        json!({ "id": fx.ids.countries, "refresh": false }),
    );
    assert_eq!(
        again, first,
        "the cached info is the same GraphqlSchemaInfo"
    );
    assert_eq!(fx.gql.count("/graphql"), 1);

    let e = err(
        fx.main(),
        "graphql_schema",
        json!({ "id": broken_id, "refresh": false }),
    );
    assert_eq!(code(&e), "graphql.introspection_failed", "{e}");
    assert_eq!(e["detail"]["status"], "500", "{e}");
}

#[test]
fn ac15_e_request_send_on_an_sse_request_fails_with_kind_unsupported() {
    let fx = proto_fx();
    let end = send(&fx, &tab_id(), fx.ids.prices);
    let e = end
        .get("Err")
        .or_else(|| end.get("Failed"))
        .unwrap_or_else(|| panic!("not a failure: {end}"));
    assert_eq!(code(e), "send.kind_unsupported", "{end}");
}

#[test]
fn ac18_g_new_commands_are_permitted_built_listed_and_thin() {
    let perms = crate::support::permissions();
    let build = read("build.rs");
    let contract = read("tests/contract.rs");
    let found = crate::support::commands_in_source();
    for (cmd, _) in M7A_COMMANDS {
        let allow = format!("allow-{}", cmd.replace('_', "-"));
        assert!(perms.contains(&allow), "capability lacks {allow}");
        let quoted = format!("\"{cmd}\"");
        assert!(build.contains(&quoted), "build.rs COMMANDS lacks {cmd}");
        assert!(contract.contains(&quoted), "tests/contract.rs lacks {cmd}");
        let (_, lines) = found
            .iter()
            .find(|(n, _)| n == cmd)
            .unwrap_or_else(|| panic!("no #[tauri::command] fn {cmd}"));
        assert!(*lines <= 20, "{cmd} spans {lines} lines");
    }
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
fn ac18_h_item_create_with_a_request_kind_makes_a_graphql_request() {
    let fx = proto_fx();
    let made = ok(
        fx.main(),
        "item_create",
        json!({
            "parent": { "Collection": fx.ids.protocols },
            "kind": "Request",
            "name": "New GraphQL Request",
            "index": null,
            "requestKind": "graphql",
        }),
    );
    let id = made[0].clone();
    let mut found = Vec::new();
    nodes_named(&made[1]["nodes"], "New GraphQL Request", &mut found);
    assert_eq!(found.len(), 1, "{}", made[1]);
    assert_eq!(found[0]["id"], id);
    assert_eq!(found[0]["request_kind"], "graphql", "{}", found[0]);
    let draft = ok(fx.main(), "request_get", json!({ "id": id }));
    assert_eq!(draft["request"]["kind"], "graphql", "{draft}");
}
