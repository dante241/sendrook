//! The agent of the assistant through the real app commands: `ai_prepare` / `ai_send`
//! from a window run the tools of the app (`AppState.mcp_tools`) with that window as
//! origin, so a send asks that window; a conversation lives with its window.
//!
//! Fixture (shared with the app acceptance suite): server S (`EchoServer`), workspaces
//! W (`Post JSON`, `Echo`), V (`Ping`), U (never trusted by the app), fake provider F,
//! M1 (`workspace-<id>`) on W and M2 (`main`), which the plain window rule picks first.
//! A reload goes through `AppState::page_loading`, a close through `window_close`.

use std::thread;
use std::time::Duration;

use sendrook_test_support::ai::FakeReply;
use serde_json::{Value, json};

#[path = "../../acceptance_m5a/m12c/support.rs"]
mod m12c;

use m12c::{
    AI_CLIENT, ASK, ASK_CLOSED, Fx, LONG, SHORT, answer, assert_no_secret, call, demo, demo_reads,
    error_code, full_demo, fx, nth, prepare, round, send, send_then_answer, stays, text, tools,
};

use crate::support::{err, ok, on_window};

/// Round 1 of `send_then_answer` sent from M1 and its ask (to M1).
fn asked(f: &Fx) -> (m12c::Round, Value) {
    let p1 = prepare(&f.m1, None);
    let r = send(&f.m1, &p1, "s1");
    let ask = nth(&f.asks, 1);
    (r, ask)
}

/// One `list_collections` of W, then a closing answer.
fn one_read(w: &m12c::World) -> Vec<FakeReply> {
    vec![
        tools("", vec![call("c1", "list_collections", w.w.at())]),
        text(&["Done."]),
    ]
}

fn result_in<'a>(events: &'a [Value], tool: &str) -> &'a Value {
    (events.iter())
        .find(|v| v["type"] == "tool_result" && v["tool"] == tool)
        .unwrap_or_else(|| panic!("no tool_result {tool}: {events:?}"))
}

#[test]
fn ac24_a_reads_ask_nobody_and_the_stream_reaches_only_m1() {
    let f = fx(LONG, demo);
    let m2 = f.m2_on(&f.world.w.root);
    let m2_asks = on_window(&m2, ASK);
    let theirs = [on_window(&m2, "ai://s1"), on_window(&m2, "ai://s2")];
    let p1 = prepare(&f.m1, None);
    let (end, events) = round(&f.m1, &p1, "s1", "awaiting_continue");
    assert_eq!(result_in(&events, "list_collections")["outcome"], "ok");
    let (_, events) = round(&f.m1, &end["next"], "s2", "awaiting_continue");
    assert_eq!(result_in(&events, "get_request")["outcome"], "ok");
    stays(&f.asks, 0);
    stays(&m2_asks, 0);
    for sink in theirs {
        assert!(sink.all().is_empty(), "{:?}", sink.all());
    }
}

#[test]
fn ac24_b_c_d_e_allowed_send_asks_m1_once_and_every_result_is_masked() {
    let f = fx(LONG, demo);
    let p3 = demo_reads(&f);
    let r3 = send(&f.m1, &p3, "s3");
    let ask = nth(&f.asks, 1);
    assert_eq!(ask["client"], AI_CLIENT, "{ask}");
    assert_eq!(ask["in_app"], json!(true), "{ask}");
    assert_eq!(ask["request_name"], "Echo", "{ask}");
    assert_eq!(ask["method"], "POST", "{ask}");
    assert_no_secret(ask["snippet"].as_str().unwrap());
    stays(&f.asks, 1);
    assert_eq!(f.world.s.hits(), 0);
    answer(&f.m1, &ask, true).unwrap();
    let result = r3.result_of("send_request");
    let end3 = r3.end();
    assert_eq!(f.world.s.hits(), 1);
    assert_eq!(result["outcome"], "ok", "{result}");
    assert_eq!(result["status"], json!(200), "{result}");
    let detail = result["detail"].as_str().unwrap();
    assert!(detail.contains("***"), "{detail}");
    assert_no_secret(detail);
    assert_eq!(end3["type"], "awaiting_continue", "{end3}");
    round(&f.m1, &end3["next"], "s4", "done");
    let bodies = f.bodies();
    assert_eq!(bodies.len(), 4);
    assert!(bodies[3].contains("***"), "{}", bodies[3]);
    for b in &bodies {
        assert_no_secret(b);
    }
}

#[test]
fn ac25_a_deny_is_a_denied_result_the_model_sees() {
    let f = fx(LONG, |w| send_then_answer(&w.w, "Echo"));
    let (r, ask) = asked(&f);
    answer(&f.m1, &ask, false).unwrap();
    let result = r.result_of("send_request");
    let end = r.end();
    assert_eq!(result["outcome"], "denied", "{result}");
    assert_eq!(result["code"], "mcp_server.permission_denied", "{result}");
    assert_eq!(f.world.s.hits(), 0);
    assert_eq!(end["type"], "awaiting_continue", "{end}");
    round(&f.m1, &end["next"], "s2", "done");
    let next = &f.bodies()[1];
    assert!(next.contains("mcp_server.permission_denied"), "{next}");
}

#[test]
fn ac25_b_no_answer_times_out_and_closes_the_ask_of_m1() {
    let f = fx(SHORT, |w| send_then_answer(&w.w, "Echo"));
    let closed = on_window(&f.m1, ASK_CLOSED);
    let (r, ask) = asked(&f);
    let result = r.result_of("send_request");
    r.end();
    assert_eq!(result["outcome"], "timeout", "{result}");
    assert_eq!(result["code"], "mcp_server.permission_timeout", "{result}");
    closed.wait("ask-closed", |v| v["id"] == ask["id"]);
}

#[test]
fn ac25_c_nine_waiting_outside_sends_make_the_agents_send_busy() {
    let f = fx(LONG, |w| send_then_answer(&w.w, "Echo"));
    let post = f.world.w.on("Post JSON");
    let outside: Vec<_> = (0..9)
        .map(|_| (f.world).spawn_call(&f.a, "probe-client", None, "send_request", post.clone()))
        .collect();
    nth(&f.asks, 1);
    thread::sleep(Duration::from_millis(800));
    let p1 = prepare(&f.m1, None);
    let r = send(&f.m1, &p1, "s1");
    let result = r.result_of("send_request");
    r.end();
    assert_eq!(result["outcome"], "error", "{result}");
    assert_eq!(result["code"], "mcp_server.busy", "{result}");
    stays(&f.asks, 1);
    for n in 1..=9 {
        let ask = nth(&f.asks, n);
        assert_eq!(ask["client"], "probe-client", "{ask}");
        answer(&f.m1, &ask, false).unwrap();
    }
    for h in outside {
        let r = f.world.join(h);
        assert_eq!(error_code(&r), "mcp_server.permission_denied", "{r}");
    }
}

#[test]
fn ac26_a_agent_send_asks_its_own_window_not_the_rules_pick() {
    let f = fx(LONG, |w| send_then_answer(&w.w, "Echo"));
    let m2 = f.m2_on(&f.world.w.root);
    let m2_asks = on_window(&m2, ASK);
    let (r, ask) = asked(&f);
    assert_eq!(ask["request_name"], "Echo", "{ask}");
    stays(&m2_asks, 0);
    answer(&f.m1, &ask, false).unwrap();
    r.end();
}

#[test]
fn ac26_b_send_into_a_workspace_only_m2_shows_asks_m1() {
    let f = fx(LONG, |w| send_then_answer(&w.v, "Ping"));
    let m2 = f.m2_on(&f.world.v.root);
    let m2_asks = on_window(&m2, ASK);
    let (r, ask) = asked(&f);
    assert_eq!(ask["request_name"], "Ping", "{ask}");
    stays(&m2_asks, 0);
    answer(&f.m1, &ask, false).unwrap();
    r.end();
}

#[test]
fn ac27_a_listing_an_untrusted_workspace_is_not_found() {
    let f = fx(LONG, |w| {
        vec![
            tools("", vec![call("c1", "list_collections", w.u.at())]),
            text(&["Done."]),
        ]
    });
    let p1 = prepare(&f.m1, None);
    let (end, events) = round(&f.m1, &p1, "s1", "awaiting_continue");
    let result = result_in(&events, "list_collections");
    assert_eq!(result["outcome"], "error", "{result}");
    assert_eq!(result["code"], "mcp_server.not_found", "{result}");
    assert_eq!(end["type"], "awaiting_continue");
    stays(&f.asks, 0);
}

#[test]
fn ac27_b_sending_into_an_untrusted_workspace_is_not_found() {
    let f = fx(LONG, |w| send_then_answer(&w.u, "Echo"));
    let p1 = prepare(&f.m1, None);
    let (_, events) = round(&f.m1, &p1, "s1", "awaiting_continue");
    let result = result_in(&events, "send_request");
    assert_eq!(result["outcome"], "error", "{result}");
    assert_eq!(result["code"], "mcp_server.not_found", "{result}");
    stays(&f.asks, 0);
    assert_eq!(f.world.s.hits(), 0);
}

#[test]
fn ac28_a_activity_ends_with_the_three_in_app_calls_of_the_demo() {
    let f = fx(LONG, demo);
    full_demo(&f);
    let rows = ok(&f.m1, "mcp_server_activity", json!({}));
    let rows = rows.as_array().unwrap();
    assert!(rows.len() >= 3, "{rows:?}");
    let last = &rows[rows.len() - 3..];
    let names: Vec<&Value> = last.iter().map(|r| &r["tool"]).collect();
    let want = ["list_collections", "get_request", "send_request"].map(|t| json!(t));
    assert_eq!(names, want.iter().collect::<Vec<_>>(), "{rows:?}");
    for r in last {
        assert_eq!(r["client"], AI_CLIENT, "{r}");
        assert_eq!(r["in_app"], json!(true), "{r}");
    }
    assert_eq!(last[2]["outcome"], "ok", "{}", last[2]);
    assert_eq!(last[2]["status"], json!(200), "{}", last[2]);
}

#[test]
fn ac29_e_another_window_on_the_same_engine_cannot_continue() {
    let f = fx(LONG, one_read);
    let m2 = f.m2_on(&f.world.w.root);
    let p1 = prepare(&f.m1, None);
    let id = p1["conversation_id"].clone();
    round(&f.m1, &p1, "s1", "awaiting_continue");
    let e = err(&m2, "ai_continue", json!({ "conversationId": id }));
    assert_eq!(e["code"], "ai.conversation_missing", "{e}");
    ok(&f.m1, "ai_continue", json!({ "conversationId": id }));
}

#[test]
fn ac29_f_ending_a_conversation_is_true_then_false() {
    let f = fx(LONG, |_| vec![]);
    let p1 = prepare(&f.m1, None);
    let args = json!({ "conversationId": p1["conversation_id"] });
    assert_eq!(ok(&f.m1, "ai_conversation_end", args.clone()), json!(true));
    assert_eq!(ok(&f.m1, "ai_conversation_end", args), json!(false));
}

#[test]
fn ac30_a_stop_while_the_alert_is_open_closes_it() {
    let f = fx(LONG, |w| {
        let mut r = send_then_answer(&w.w, "Echo");
        r.push(text(&["Again."]));
        r
    });
    let closed = on_window(&f.m1, ASK_CLOSED);
    let (r, ask) = asked(&f);
    let stopped = ok(&f.m1, "ai_cancel", json!({ "streamId": "s1" }));
    assert_eq!(stopped, json!(true));
    closed.wait("ask-closed", |v| v["id"] == ask["id"]);
    let end = r.end();
    assert_eq!(end["type"], "cancelled", "{end}");
    assert_eq!(end["text"], "", "{end}");
    assert_eq!(f.world.s.hits(), 0);
    let p2 = prepare(&f.m1, None);
    // `end` requires `ai_send` to resolve without error (no `ai.busy`).
    send(&f.m1, &p2, "s2").end();
}

#[test]
fn ac30_b_reloading_the_window_forgets_its_conversation() {
    let f = fx(LONG, one_read);
    let p1 = prepare(&f.m1, None);
    round(&f.m1, &p1, "s1", "awaiting_continue");
    f.a.state().page_loading(f.m1.label());
    let args = json!({ "conversationId": p1["conversation_id"] });
    let e = err(&f.m1, "ai_continue", args);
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
    let (r, ask) = asked(&f);
    f.a.state().page_loading(f.m1.label());
    closed.wait("ask-closed", |v| v["id"] == ask["id"]);
    let result = r.result_of("send_request");
    assert_eq!(result["outcome"], "cancelled", "{result}");
    assert_eq!(r.end()["type"], "cancelled");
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
    assert_eq!(r.end()["type"], "cancelled");
    assert_eq!(f.world.s.hits(), 0);
    // `MockRuntime` keeps label M1 registered: the same handle, bound and booted again,
    // stands for a new window with that label.
    ok(&f.m1, "workspace_open", json!({ "path": f.world.w.root }));
    ok(&f.m1, "window_bootstrap", json!({}));
    let e = err(&f.m1, "ai_continue", json!({ "conversationId": id }));
    assert_eq!(e["code"], "ai.conversation_missing", "{e}");
    let p2 = prepare(&f.m1, None);
    round(&f.m1, &p2, "s2", "done");
}

#[test]
fn ac30_d_another_window_reloading_and_closing_keeps_the_conversation() {
    let f = fx(LONG, one_read);
    let m2 = f.m2_on(&f.world.w.root);
    let p1 = prepare(&f.m1, None);
    let id = p1["conversation_id"].clone();
    let (end, _) = round(&f.m1, &p1, "s1", "awaiting_continue");
    f.a.state().page_loading(m2.label());
    ok(&m2, "window_close", json!({}));
    let next = ok(&f.m1, "ai_continue", json!({ "conversationId": id }));
    assert_eq!(next["round"], end["next"]["round"], "{next}");
}
