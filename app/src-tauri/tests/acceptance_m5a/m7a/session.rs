//! Live WebSocket sessions through IPC: `session_*`, `session://<tab>` events, and how
//! tab close, workspace switch, detach and request cancel treat an open session.

use std::thread;
use std::time::Duration;

use serde_json::{Value, json};
use tauri::Manager;

use super::support::*;

/// `main` listens on `session://<tab>` then opens `Chat stream` there; waits for `open`.
fn open_chat(fx: &ProtoFx, tab: &str) -> Sink {
    fx.own_tab(tab, fx.ids.chat);
    let events = on_window(fx.main(), &format!("session://{tab}"));
    let r = ok(fx.main(), "session_open", send_args(tab, fx.ids.chat));
    assert_eq!(r, Value::Null);
    events.wait("open", |v| v["type"] == "open");
    events
}

fn send_text(fx: &ProtoFx, tab: &str, text: &str) -> Result<Value, Value> {
    invoke(
        fx.main(),
        "session_send",
        json!({ "tabId": tab, "message": { "format": "text", "text": text } }),
    )
}

/// Waits for the received echo of `text`.
fn echoed(events: &Sink, text: &str) -> Value {
    events.wait("echo", |v| {
        v["type"] == "message" && v["dir"] == "received" && v["preview"] == text
    })
}

fn closed_by(events: &Sink) -> Value {
    events.wait("closed", |v| v["type"] == "closed")["by"]["kind"].clone()
}

#[test]
fn ac18_a_session_open_reaches_the_calling_window() {
    let fx = proto_fx();
    let tab = tab_id();
    let events = open_chat(&fx, &tab);
    let open = &events.of("open")[0];
    assert_eq!(open["handshake"]["status"], 101, "{open}");
    assert_eq!(open["handshake"]["subprotocol"], "chat.v2", "{open}");
    assert_eq!(fx.wss.hits().len(), 1);
}

#[test]
fn ac18_b_session_send_then_session_message() {
    let fx = proto_fx();
    let tab = tab_id();
    let events = open_chat(&fx, &tab);
    assert_eq!(send_text(&fx, &tab, "hi").unwrap(), Value::Null);
    let got = echoed(&events, "hi");
    let messages = events.of("message");
    let sent = messages
        .iter()
        .position(|m| m["dir"] == "sent" && m["kind"] == "text")
        .expect("no sent message");
    let received = messages
        .iter()
        .position(|m| m["dir"] == "received" && m["preview"] == "hi")
        .unwrap();
    assert!(sent < received, "{messages:?}");
    let body = ok(
        fx.main(),
        "session_message",
        json!({ "tabId": tab, "seq": got["seq"] }),
    );
    assert_eq!(body["data"], "hi", "{body}");
    assert_eq!(body["format"], "text", "{body}");
    assert_eq!(body["size"], 2, "{body}");
}

#[test]
fn ac18_c_busy_when_open_twice_and_not_open_before_opening() {
    let fx = proto_fx();
    let tab = tab_id();
    open_chat(&fx, &tab);
    let busy = err(fx.main(), "session_open", send_args(&tab, fx.ids.chat));
    assert_eq!(code(&busy), "session.busy", "{busy}");

    let idle = tab_id();
    let e = send_text(&fx, &idle, "hi").unwrap_err();
    assert_eq!(code(&e), "session.not_open", "{e}");
}

#[test]
fn ac18_d_detach_refuses_a_tab_with_an_open_session_until_it_is_closed() {
    let fx = proto_fx();
    let tab = tab_id();
    let events = open_chat(&fx, &tab);
    let windows_before = fx.h.app.webview_windows().len();
    let e = err(fx.main(), "window_detach", json!({ "tabId": tab }));
    assert_eq!(code(&e), "window.transfer_failed", "{e}");
    assert_eq!(fx.h.app.webview_windows().len(), windows_before);

    // The session stays with the old window: its events still arrive there.
    send_text(&fx, &tab, "still here").unwrap();
    echoed(&events, "still here");

    ok(fx.main(), "session_close", json!({ "tabId": tab }));
    closed_by(&events);
    let receipt = ok(fx.main(), "window_detach", json!({ "tabId": tab }));
    assert!(receipt["label"].is_string(), "{receipt}");
}

#[test]
fn ac18_e_closing_the_tab_cancels_the_session() {
    let fx = proto_fx();
    let tab = tab_id();
    let events = open_chat(&fx, &tab);
    send_text(&fx, &tab, "hi").unwrap();
    let seq = echoed(&events, "hi")["seq"].clone();
    ok(fx.main(), "response_close", json!({ "tabId": tab }));
    assert_eq!(closed_by(&events), "cancelled");
    fx.wss.wait_ended(1);
    let e = err(
        fx.main(),
        "session_message",
        json!({ "tabId": tab, "seq": seq }),
    );
    assert_eq!(code(&e), "session.not_open", "{e}");
}

#[test]
fn ac18_e_switching_the_workspace_cancels_the_session() {
    let fx = proto_fx();
    let tab = tab_id();
    let events = open_chat(&fx, &tab);
    let other = tempfile::tempdir().unwrap();
    ok(
        fx.main(),
        "workspace_create",
        json!({ "parent": other.path(), "name": "Other", "template": "Empty", "git": false, "gitignore": false }),
    );
    assert_eq!(closed_by(&events), "cancelled");
    fx.wss.wait_ended(1);
}

#[test]
fn ac18_f_session_close_closes_by_client_and_request_cancel_does_not() {
    let fx = proto_fx();
    let tab = tab_id();
    let events = open_chat(&fx, &tab);
    let _ = invoke(fx.main(), "request_cancel", json!({ "tabId": tab }));
    thread::sleep(Duration::from_millis(300));
    assert!(events.of("closed").is_empty(), "{:?}", events.all());
    send_text(&fx, &tab, "alive").unwrap();
    echoed(&events, "alive");

    assert_eq!(
        ok(fx.main(), "session_close", json!({ "tabId": tab })),
        Value::Null
    );
    assert_eq!(closed_by(&events), "client");
    fx.wss.wait_ended(1);
}
