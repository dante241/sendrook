//! GraphQL subscription and Socket.IO sessions through IPC: `session_open` /
//! `session_close` / `session_emit` and their `session://<tab>` events, the errors of
//! `session_emit`, the capability and the contract pins, and the window that owns a tab.

use std::thread;
use std::time::Duration;

use serde_json::{Value, json};

use super::support::*;

fn of_type<'a>(ty: &'a str) -> impl Fn(&Value) -> bool + 'a {
    move |v| v["type"] == ty
}

fn is_next(v: &Value) -> bool {
    v["type"] == "message" && v["kind"] == "data" && v["event"] == "next"
}

fn emit_args(tab: &str, event: &str, args: &str, ack: bool) -> Value {
    json!({ "tabId": tab, "emit": { "event": event, "args": args, "ack": ack } })
}

/// Opens `SIO Notifications` on a fresh tab and waits for `open` (after CONNECT).
fn open_notifications(fx: &DialectFx) -> (String, Sink) {
    let tab = tab_id();
    let events = fx.open(&tab, fx.ids.sio_notifications);
    events.wait_type("open");
    (tab, events)
}

#[test]
fn ac19_a_prices_open_emits_open_then_three_next_messages_to_the_owner() {
    let fx = dialect_fx();
    let tab = tab_id();
    let events = fx.open(&tab, fx.ids.prices);
    let next = events.wait_n("next message", 3, is_next);
    let all = events.all();
    let open = all
        .iter()
        .position(of_type("open"))
        .unwrap_or_else(|| panic!("no open event in {all:?}"));
    let first = all.iter().position(is_next).unwrap();
    assert!(open < first, "{all:?}");
    let previews: Vec<&Value> = next.iter().map(|m| &m["preview"]).collect();
    for (i, preview) in previews.iter().enumerate() {
        let value = 101 + i as u64;
        let at = format!("t{}", i + 1);
        let got: Value = serde_json::from_str(preview.as_str().unwrap()).unwrap();
        assert_eq!(
            got,
            json!({ "data": { "price": { "value": value, "at": at } } }),
            "{previews:?}"
        );
    }

    assert_eq!(
        ok(fx.main(), "session_close", json!({ "tabId": tab })),
        Value::Null
    );
    let closed = events.wait_type("closed");
    assert_eq!(closed["by"]["kind"], "client", "{closed}");
}

#[test]
fn ac19_b_sio_emit_with_ack_reaches_the_server_and_the_ack_row_the_window() {
    let fx = dialect_fx();
    let (tab, events) = open_notifications(&fx);
    let r = ok(
        fx.main(),
        "session_emit",
        emit_args(&tab, "join", r#"["ops"]"#, true),
    );
    assert_eq!(r, Value::Null);
    fx.sio_frame(r#"42/admin,1["join","ops"]"#);
    let ack = events.wait("ack message", |v| {
        v["type"] == "message" && v["kind"] == "ack"
    });
    assert_eq!(ack["ack_id"], 1, "{ack}");
}

#[test]
fn ac19_c_emit_on_a_websocket_session_is_cmd_unsupported() {
    let fx = dialect_fx();
    let tab = tab_id();
    let events = fx.open(&tab, fx.ids.socket);
    events.wait_type("open");
    let e = err(
        fx.main(),
        "session_emit",
        emit_args(&tab, "join", r#"["ops"]"#, false),
    );
    assert_eq!(code(&e), "session.cmd_unsupported", "{e}");
    assert_eq!(e["detail"]["cmd"], "emit", "{e}");
}

#[test]
fn ac19_c_emit_on_a_tab_without_session_is_not_open() {
    let fx = dialect_fx();
    let tab = tab_id();
    fx.own_tab(&tab, fx.ids.sio_notifications);
    let e = err(
        fx.main(),
        "session_emit",
        emit_args(&tab, "join", r#"["ops"]"#, false),
    );
    assert_eq!(code(&e), "session.not_open", "{e}");
}

#[test]
fn ac19_c_emit_with_object_args_is_emit_invalid_not_array() {
    let fx = dialect_fx();
    let (tab, _events) = open_notifications(&fx);
    let e = err(
        fx.main(),
        "session_emit",
        emit_args(&tab, "join", r#"{"a":1}"#, false),
    );
    assert_eq!(code(&e), "sio.emit_invalid", "{e}");
    assert_eq!(e["detail"]["reason"], "not_array", "{e}");
}

#[test]
fn ac19_d_capability_adds_only_session_emit_and_the_contracts_list_it() {
    let perms = permissions();
    assert!(
        perms.contains("allow-session-emit"),
        "capability lacks allow-session-emit"
    );
    let session: Vec<&String> = perms
        .iter()
        .filter(|p| p.starts_with("allow-session-"))
        .collect();
    let mut want = vec![
        "allow-session-clear",
        "allow-session-close",
        "allow-session-emit",
        "allow-session-end",
        "allow-session-message",
        "allow-session-open",
        "allow-session-publish",
        "allow-session-send",
        "allow-session-subscribe",
        "allow-session-unsubscribe",
    ];
    want.sort_unstable();
    assert_eq!(session, want, "{session:?}");
    for file in ["tests/contract.rs", "tests/acceptance_m2/contract.rs"] {
        assert!(
            read(file).contains("\"session_emit\""),
            "{file} lacks session_emit"
        );
    }
    let bindings = read("../ui/src/lib/bindings.ts");
    assert!(
        bindings.contains(r#""session_emit", { tabId, emit }"#),
        "bindings.ts lacks session_emit {{ tabId, emit }}"
    );
}

#[test]
fn ac19_e_a_second_window_gets_no_session_event_of_main_s_tab() {
    let fx = dialect_fx();
    let other = fx.other_window(fx.ids.sio_root);
    let tab = tab_id();
    let elsewhere = on_window(&other, &format!("session://{tab}"));
    let events = fx.open(&tab, fx.ids.prices);
    events.wait_n("next message", 3, is_next);
    ok(fx.main(), "session_close", json!({ "tabId": tab }));
    events.wait_type("closed");
    thread::sleep(Duration::from_millis(200));
    let stray = elsewhere.all();
    assert!(
        stray.is_empty(),
        "events reached the other window: {stray:?}"
    );
}
