//! MQTT sessions through IPC: `session_publish` / `session_subscribe` /
//! `session_unsubscribe` and their `session://<tab>` events, the commands a session kind
//! does not support, the capability and the contract pins, and the window that owns a tab.

use std::thread;
use std::time::Duration;

use sendrook_grpc::fixture::FixtureOptions;
use sendrook_model::{
    Extra, GrpcSource, GrpcSpec, McpCall, McpCallKind, McpSpec, McpTransport, RequestKind,
    SocketioSpec,
};
use sendrook_test_support::sio::{self, SioOptions};
use serde_json::{Value, json};

use super::support::*;

const COMMANDS: [&str; 5] = [
    "session_publish",
    "session_subscribe",
    "session_unsubscribe",
    "soap_operations",
    "soap_envelope",
];

fn publish_args(tab: &str) -> Value {
    json!({ "tabId": tab, "publish": {
        "topic": "sensors/led",
        "payload": { "format": "text", "text": "on" },
        "qos": 1,
        "retain": true
    } })
}

fn subscribe_args(tab: &str) -> Value {
    json!({ "tabId": tab, "subscribe": { "filter": "sensors/#", "qos": 1 } })
}

fn unsubscribe_args(tab: &str) -> Value {
    json!({ "tabId": tab, "filter": "sensors/#" })
}

/// CONNACK is the session's `open` event.
fn open_live(fx: &MqttSoapFx, request: sendrook_model::Id) -> (String, Sink) {
    let tab = tab_id();
    let events = fx.open(&tab, request);
    events.wait_type("open");
    (tab, events)
}

fn assert_unsupported(e: &Value, cmd: &str) {
    assert_eq!(code(e), "session.cmd_unsupported", "{e}");
    assert_eq!(e["detail"]["cmd"], cmd, "{e}");
}

#[test]
fn ac15_a_publish_reaches_the_broker_and_the_owner_gets_the_row_then_the_puback() {
    let fx = fx();
    let (tab, events) = open_live(&fx, fx.ids.sensors);
    let r = ok(fx.main(), "session_publish", publish_args(&tab));
    assert_eq!(r, Value::Null);

    let sent = fx.packet("PUBLISH sensors/led", |p| {
        p.packet == "PUBLISH" && p.topic.as_deref() == Some("sensors/led")
    });
    assert_eq!(sent.payload, b"on", "{sent:?}");
    assert_eq!(sent.qos, Some(1), "{sent:?}");
    assert!(sent.retain, "{sent:?}");

    let row = events.position("message sensors/led", |v| {
        v["type"] == "message" && v["topic"] == "sensors/led"
    });
    // The broker's PUBACK for this publish; the client's own PUBACK of the retained
    // `sensors/temp` delivery after SUBACK is a different row.
    let ack = events.position("PUBACK row", |v| {
        v["type"] == "message"
            && v["event"] == "PUBACK"
            && v["dir"] == "received"
            && v["packet_id"].as_u64() == sent.packet_id.map(u64::from)
    });
    let all = events.all();
    assert!(row < ack, "{all:?}");
    assert!(all[ack]["packet_id"].is_u64(), "{}", all[ack]);
    assert_eq!(
        all[ack]["packet_id"].as_u64(),
        sent.packet_id.map(u64::from),
        "{all:?}"
    );
}

#[test]
fn ac15_b_subscribe_and_unsubscribe_reach_the_broker() {
    let fx = fx_with(|_| vec![bare_mqtt("Bare")]);
    let (tab, _events) = open_live(&fx, fx.extra[0]);
    assert_eq!(
        ok(fx.main(), "session_subscribe", subscribe_args(&tab)),
        Value::Null
    );
    let sub = fx.packet("SUBSCRIBE sensors/#", |p| p.packet == "SUBSCRIBE");
    assert_eq!(sub.filters, vec![("sensors/#".to_owned(), 1)], "{sub:?}");

    assert_eq!(
        ok(fx.main(), "session_unsubscribe", unsubscribe_args(&tab)),
        Value::Null
    );
    let unsub = fx.packet("UNSUBSCRIBE sensors/#", |p| p.packet == "UNSUBSCRIBE");
    let filters: Vec<&str> = unsub.filters.iter().map(|(f, _)| f.as_str()).collect();
    assert_eq!(filters, ["sensors/#"], "{unsub:?}");
}

#[test]
fn ac15_c_mqtt_commands_on_websocket_and_socketio_tabs_are_cmd_unsupported() {
    let server = sio::spawn(SioOptions::default());
    let socket_url = format!("ws://{}/socket.io/?EIO=4&transport=websocket", server.addr);
    let sio_url = server.url("");
    let fx = fx_with(move |_| {
        let socket = request("Socket", RequestKind::Websocket, "GET", &socket_url);
        let mut sio_r = request("SIO root", RequestKind::Socketio, "GET", &sio_url);
        sio_r.socketio = Some(SocketioSpec::default());
        vec![socket, sio_r]
    });
    for request in [fx.extra[0], fx.extra[1]] {
        let (tab, _events) = open_live(&fx, request);
        assert_unsupported(
            &err(fx.main(), "session_publish", publish_args(&tab)),
            "publish",
        );
        assert_unsupported(
            &err(fx.main(), "session_subscribe", subscribe_args(&tab)),
            "subscribe",
        );
        assert_unsupported(
            &err(fx.main(), "session_unsubscribe", unsubscribe_args(&tab)),
            "unsubscribe",
        );
    }
}

#[test]
fn ac15_c_publish_on_a_tab_without_session_is_not_open() {
    let fx = fx();
    let tab = tab_id();
    fx.own_tab(&tab, fx.ids.sensors);
    for (cmd, args) in [
        ("session_publish", publish_args(&tab)),
        ("session_subscribe", subscribe_args(&tab)),
        ("session_unsubscribe", unsubscribe_args(&tab)),
    ] {
        let e = err(fx.main(), cmd, args);
        assert_eq!(code(&e), "session.not_open", "{cmd}: {e}");
    }
}

#[test]
fn ac15_d_emit_and_send_on_an_mqtt_tab_are_cmd_unsupported() {
    let fx = fx();
    let (tab, _events) = open_live(&fx, fx.ids.sensors);
    let e = err(
        fx.main(),
        "session_emit",
        json!({ "tabId": tab, "emit": { "event": "join", "args": "[\"ops\"]", "ack": false } }),
    );
    assert_unsupported(&e, "emit");
    let e = err(
        fx.main(),
        "session_send",
        json!({ "tabId": tab, "message": { "format": "text", "text": "on" } }),
    );
    assert_unsupported(&e, "send");
}

#[test]
fn ac15_d_publish_on_grpc_and_mcp_sessions_is_cmd_unsupported_and_they_stay_open() {
    let grpc = sendrook_grpc::fixture::spawn(FixtureOptions::default());
    let mcp = sendrook_mcp::fixture::http();
    let grpc_url = format!("grpc://{}", grpc.addr);
    let mcp_url = format!("{}/mcp", mcp.base_url);
    let fx = fx_with(move |_| {
        let mut chat = request("Greeter.Chat", RequestKind::Grpc, "POST", &grpc_url);
        chat.grpc = Some(GrpcSpec {
            source: GrpcSource::Reflection,
            method: "helloworld.Greeter/Chat".into(),
            message: String::new(),
            extra: Extra::new(),
        });
        let mut tools = request("Remote tools", RequestKind::Mcp, "POST", &mcp_url);
        tools.mcp = Some(McpSpec {
            transport: McpTransport::http(),
            call: Some(McpCall {
                kind: McpCallKind::Tool,
                name: "search_files".into(),
                arguments: "{}".into(),
            }),
            extra: Extra::new(),
        });
        vec![chat, tools]
    });
    for request in [fx.extra[0], fx.extra[1]] {
        let tab = tab_id();
        let events = fx.open(&tab, request);
        events.wait("open or ready", |v| {
            v["type"] == "open" || v["type"] == "ready"
        });
        assert_unsupported(
            &err(fx.main(), "session_publish", publish_args(&tab)),
            "publish",
        );
        let busy = err(fx.main(), "session_open", send_args(&tab, request));
        assert_eq!(code(&busy), "session.busy", "session closed: {busy}");
        assert!(
            !events.all().iter().any(|v| v["type"] == "closed"),
            "{:?}",
            events.all()
        );
        ok(fx.main(), "session_close", json!({ "tabId": tab }));
    }
}

#[test]
fn ac15_g_capability_adds_the_five_permissions_and_the_contracts_list_them() {
    let perms = permissions();
    for cmd in COMMANDS {
        let id = format!("allow-{}", cmd.replace('_', "-"));
        assert!(perms.contains(&id), "capability lacks {id}");
    }
    // 202 since `allow-plugin-list`, the 9 assistant permissions of main (with
    // `ai_continue`, `ai_conversation_end`), `mcp_server_status`, `mcp_server_activity`,
    // `mcp_server_answer`, `mcp_server_token`, `mcp_server_token_reset` and
    // `update_check`, `update_install`, `update_pending`.
    assert_eq!(perms.len(), 202, "permission count");
    for file in ["tests/contract.rs", "tests/acceptance_m2/contract.rs"] {
        let text = read(file);
        for cmd in COMMANDS {
            assert!(text.contains(&format!("\"{cmd}\"")), "{file} lacks {cmd}");
        }
    }
    let bindings = read("../ui/src/lib/bindings.ts");
    for call in [
        r#""session_publish", { tabId, publish }"#,
        r#""session_subscribe", { tabId, subscribe }"#,
        r#""session_unsubscribe", { tabId, filter }"#,
        r#""soap_operations", { id, refresh, draft }"#,
        r#""soap_envelope", { id, service, port, operation, draft }"#,
    ] {
        assert!(bindings.contains(call), "bindings.ts lacks {call}");
    }
}

#[test]
fn ac15_h_a_second_window_gets_no_session_event_of_main_s_mqtt_tab() {
    let fx = fx();
    let other = fx.other_window(fx.ids.currency);
    let tab = tab_id();
    let elsewhere = on_window(&other, &format!("session://{tab}"));
    let events = fx.open(&tab, fx.ids.sensors);
    events.wait_type("open");
    ok(fx.main(), "session_publish", publish_args(&tab));
    events.wait("PUBACK row", |v| {
        v["type"] == "message" && v["event"] == "PUBACK"
    });
    ok(fx.main(), "session_close", json!({ "tabId": tab }));
    events.wait_type("closed");
    thread::sleep(Duration::from_millis(200));
    let stray = elsewhere.all();
    assert!(
        stray.is_empty(),
        "events reached the other window: {stray:?}"
    );
}
