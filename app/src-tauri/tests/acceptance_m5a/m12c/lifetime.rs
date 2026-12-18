//! A conversation and its window: Stop while the Alert is open, a reload or close of
//! the asking window, and a reload or close of another window on the same engine.
//!
//! A reload is driven through `AppState::page_loading` (the path of the page-load
//! hook, which `MockRuntime` never fires); a close through `window_close` (the UI's
//! path: `MockRuntime` never emits `WindowEvent::Destroyed`).

use serde_json::json;

use super::support::{
    ASK_CLOSED, LONG, call, fx, nth, prepare, round, send, send_then_answer, text, tools,
};
use crate::support::{err, ok, on_window};

#[test]
fn ac30_a_stop_while_the_alert_is_open_closes_it() {
    let f = fx(LONG, |w| {
        let mut r = send_then_answer(&w.w, "Echo");
        r.push(text(&["Again."]));
        r
    });
    let closed = on_window(&f.m1, ASK_CLOSED);
    let p1 = prepare(&f.m1, None);
    let r = send(&f.m1, &p1, "s1");
    let ask = nth(&f.asks, 1);
    let stopped = ok(&f.m1, "ai_cancel", json!({ "streamId": "s1" }));
    assert_eq!(stopped, json!(true));
    closed.wait("ask-closed", |v| v["id"] == ask["id"]);
    let end = r.end();
    assert_eq!(end["type"], "cancelled", "{end}");
    assert_eq!(end["text"], "", "{end}");
    assert_eq!(f.world.s.hits(), 0);
    let p2 = prepare(&f.m1, None);
    round(&f.m1, &p2, "s2", "done");
}

#[test]
fn ac30_b_reloading_the_window_forgets_its_conversation() {
    let f = fx(LONG, |w| {
        vec![
            tools("", vec![call("c1", "list_collections", w.w.at())]),
            text(&["Done."]),
        ]
    });
    let p1 = prepare(&f.m1, None);
    round(&f.m1, &p1, "s1", "awaiting_continue");
    f.a.state().page_loading(f.m1.label());
    let e = err(
        &f.m1,
        "ai_continue",
        json!({ "conversationId": p1["conversation_id"] }),
    );
    assert_eq!(e["code"], "ai.conversation_missing", "{e}");
}

#[test]
fn ac30_b_reloading_the_window_with_the_alert_open_cancels_its_stream() {
    let f = fx(LONG, |w| {
        let mut r = send_then_answer(&w.w, "Echo");
        r.push(text(&["Again."]));
        r
    });
    let closed = on_window(&f.m1, ASK_CLOSED);
    let p1 = prepare(&f.m1, None);
    let r = send(&f.m1, &p1, "s1");
    let ask = nth(&f.asks, 1);
    f.a.state().page_loading(f.m1.label());
    closed.wait("ask-closed", |v| v["id"] == ask["id"]);
    let result = r.result_of("send_request");
    assert_eq!(result["outcome"], "cancelled", "{result}");
    let end = r.end();
    assert_eq!(end["type"], "cancelled", "{end}");
    assert_eq!(f.world.s.hits(), 0);
    let p2 = prepare(&f.m1, None);
    // `end` requires `ai_send` to resolve without error (no `ai.busy`).
    send(&f.m1, &p2, "s2").end();
}

#[test]
fn ac30_c_closing_the_window_with_the_alert_open_frees_its_stream() {
    let f = fx(LONG, |w| send_then_answer(&w.w, "Echo"));
    let closed = on_window(&f.m1, ASK_CLOSED);
    let p1 = prepare(&f.m1, None);
    let id = p1["conversation_id"].clone();
    let r = send(&f.m1, &p1, "s1");
    let ask = nth(&f.asks, 1);
    ok(&f.m1, "window_close", json!({}));
    closed.wait("ask-closed", |v| v["id"] == ask["id"]);
    // The stream is cancelled before the ask is denied.
    let result = r.result_of("send_request");
    assert_eq!(result["outcome"], "cancelled", "{result}");
    let end = r.end();
    assert_eq!(end["type"], "cancelled", "{end}");
    assert_eq!(f.world.s.hits(), 0);
    // Label M1 stays registered under `MockRuntime`; the same handle, bound and booted
    // again, stands for a new window with that label.
    ok(&f.m1, "workspace_open", json!({ "path": f.world.w.root }));
    ok(&f.m1, "window_bootstrap", json!({}));
    let e = err(&f.m1, "ai_continue", json!({ "conversationId": id }));
    assert_eq!(e["code"], "ai.conversation_missing", "{e}");
    let p2 = prepare(&f.m1, None);
    round(&f.m1, &p2, "s2", "done");
}

#[test]
fn ac30_d_another_window_reloading_and_closing_keeps_the_conversation() {
    let f = fx(LONG, |w| {
        vec![
            tools("", vec![call("c1", "list_collections", w.w.at())]),
            text(&["Done."]),
        ]
    });
    let m2 = f.m2_on(&f.world.w.root);
    let p1 = prepare(&f.m1, None);
    let id = p1["conversation_id"].clone();
    let (end, _) = round(&f.m1, &p1, "s1", "awaiting_continue");
    f.a.state().page_loading(m2.label());
    ok(&m2, "window_close", json!({}));
    let next = ok(&f.m1, "ai_continue", json!({ "conversationId": id }));
    assert_eq!(next["round"], end["next"]["round"], "{next}");
    assert_eq!(next["conversation_id"], id, "{next}");
}
