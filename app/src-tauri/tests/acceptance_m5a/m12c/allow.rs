//! The agent's tool calls in the app: reads need no ask, a send asks the window of the
//! agent (Allow, Deny, no answer, a full queue), workspaces the app does not trust, and
//! the activity log and OS notice of in-app calls.

use std::sync::Arc;
use std::thread;
use std::time::Duration;

use sendrook_engine::CancellationToken;
use sendrook_mcp_server::{Activity, CallCx, PermissionAsker, Toolbox, Tools, Workspaces};
use serde_json::{Value, json};

use super::support::{
    ACTIVITY, AI_CLIENT, ASK, ASK_CLOSED, Fx, JWT, LONG, Notes, Recorder, SHORT, Trusted, answer,
    assert_no_secret, call, demo, demo_reads, error_code, full_demo, fx, fx_in, nth, prepare,
    round, send, send_then_answer, stays, text, tools, world,
};
use crate::support::{eventually, ok, on_window};

/// The ask of round 1 of `send_then_answer`, from M1; the round still runs.
fn asked(f: &Fx) -> (super::support::Round, Value) {
    let p1 = prepare(&f.m1, None);
    let r = send(&f.m1, &p1, "s1");
    let ask = nth(&f.asks, 1);
    (r, ask)
}

// ---------------------------------------------------------------- reads and allowed sends

#[test]
fn ac24_a_reads_ask_nobody_and_stream_only_to_m1() {
    let f = fx(LONG, demo);
    let m2 = f.m2_on(&f.world.w.root);
    let m2_asks = on_window(&m2, ASK);
    let theirs = [on_window(&m2, "ai://s1"), on_window(&m2, "ai://s2")];
    let p1 = prepare(&f.m1, None);
    let (_, events) = round(&f.m1, &p1, "s1", "awaiting_continue");
    let r1 = events.iter().find(|v| v["type"] == "tool_result").unwrap();
    assert_eq!(r1["tool"], "list_collections", "{events:?}");
    assert_eq!(r1["outcome"], "ok", "{r1}");
    let next = events.last().unwrap()["next"].clone();
    let (_, events) = round(&f.m1, &next, "s2", "awaiting_continue");
    let r2 = events.iter().find(|v| v["type"] == "tool_result").unwrap();
    assert_eq!(r2["tool"], "get_request", "{events:?}");
    assert_eq!(r2["outcome"], "ok", "{r2}");
    thread::sleep(Duration::from_millis(500));
    assert!(f.asks.all().is_empty(), "{:?}", f.asks.all());
    assert!(m2_asks.all().is_empty(), "{:?}", m2_asks.all());
    for sink in theirs {
        assert!(sink.all().is_empty(), "{:?}", sink.all());
    }
}

#[test]
fn ac24_b_send_asks_m1_once_as_the_assistant() {
    let f = fx(LONG, demo);
    let p3 = demo_reads(&f);
    let r3 = send(&f.m1, &p3, "s3");
    let ask = nth(&f.asks, 1);
    assert_eq!(ask["client"], AI_CLIENT, "{ask}");
    assert_eq!(ask["in_app"], json!(true), "{ask}");
    assert_eq!(ask["request_name"], "Echo", "{ask}");
    assert_eq!(ask["method"], "POST", "{ask}");
    assert_no_secret(ask["snippet"].as_str().unwrap());
    assert_eq!(f.world.s.hits(), 0);
    stays(&f.asks, 1);
    answer(&f.m1, &ask, false).unwrap();
    r3.end();
}

#[test]
fn ac24_c_allow_sends_once_and_the_result_is_masked() {
    let f = fx(LONG, demo);
    let p3 = demo_reads(&f);
    let r3 = send(&f.m1, &p3, "s3");
    let ask = nth(&f.asks, 1);
    answer(&f.m1, &ask, true).unwrap();
    let result = r3.result_of("send_request");
    let end = r3.end();
    assert_eq!(f.world.s.hits(), 1);
    assert_eq!(result["outcome"], "ok", "{result}");
    assert_eq!(result["status"], json!(200), "{result}");
    let detail = result["detail"].as_str().unwrap();
    assert!(detail.contains("***"), "{detail}");
    assert_no_secret(detail);
    assert_eq!(end["type"], "awaiting_continue", "{end}");
}

#[test]
fn ac24_d_no_provider_body_holds_a_secret() {
    let f = fx(LONG, demo);
    full_demo(&f);
    let bodies = f.bodies();
    assert_eq!(bodies.len(), 4);
    for b in &bodies {
        assert_no_secret(b);
    }
}

#[test]
fn ac24_e_one_more_continue_ends_done_with_the_masked_result() {
    let f = fx(LONG, demo);
    let ends = full_demo(&f);
    assert_eq!(ends[1]["type"], "done", "{}", ends[1]);
    let bodies = f.bodies();
    assert_eq!(bodies.len(), 4);
    assert!(bodies[3].contains("***"), "{}", bodies[3]);
    assert_no_secret(&bodies[3]);
}

// ---------------------------------------------------------------- deny, timeout and a full queue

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
    let bodies = f.bodies();
    assert!(
        bodies[1].contains("mcp_server.permission_denied"),
        "{}",
        bodies[1]
    );
}

#[test]
fn ac25_b_no_answer_times_out_and_closes_the_ask() {
    let f = fx(SHORT, |w| send_then_answer(&w.w, "Echo"));
    let closed = on_window(&f.m1, ASK_CLOSED);
    let (r, ask) = asked(&f);
    let result = r.result_of("send_request");
    r.end();
    assert_eq!(result["outcome"], "timeout", "{result}");
    assert_eq!(result["code"], "mcp_server.permission_timeout", "{result}");
    closed.wait("ask-closed", |v| v["id"] == ask["id"]);
    assert_eq!(f.world.s.hits(), 0);
}

#[test]
fn ac25_c_full_ask_queue_is_busy_without_a_new_ask() {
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
    let end = r.end();
    assert_eq!(result["outcome"], "error", "{result}");
    assert_eq!(result["code"], "mcp_server.busy", "{result}");
    assert_eq!(end["type"], "awaiting_continue", "{end}");
    assert_eq!(f.asks.all().len(), 1, "{:?}", f.asks.all());
    for n in 1..=9 {
        let ask = nth(&f.asks, n);
        assert_eq!(ask["client"], "probe-client", "{ask}");
        answer(&f.m1, &ask, false).unwrap();
    }
    for h in outside {
        let r = f.world.join(h);
        assert_eq!(error_code(&r), "mcp_server.permission_denied", "{r}");
    }
    assert_eq!(f.world.s.hits(), 0);
}

// ---------------------------------------------------------------- which window is asked

#[test]
fn ac26_a_agent_send_asks_its_own_window() {
    let f = fx(LONG, |w| send_then_answer(&w.w, "Echo"));
    let m2 = f.m2_on(&f.world.w.root);
    let m2_asks = on_window(&m2, ASK);
    let (r, ask) = asked(&f);
    stays(&m2_asks, 0);
    answer(&f.m1, &ask, false).unwrap();
    r.end();
}

#[test]
fn ac26_a_tools_call_from_a_window_asks_that_window() {
    let f = fx(LONG, |_| vec![]);
    let m2 = f.m2_on(&f.world.w.root);
    let m2_asks = on_window(&m2, ASK);
    let label = f.m1.label().to_owned();
    let h = (f.world).spawn_call(
        &f.a,
        AI_CLIENT,
        Some(&label),
        "send_request",
        f.world.w.on("Echo"),
    );
    let ask = nth(&f.asks, 1);
    stays(&m2_asks, 0);
    answer(&f.m1, &ask, false).unwrap();
    let r = f.world.join(h);
    assert_eq!(error_code(&r), "mcp_server.permission_denied", "{r}");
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

/// An outside call of `send_request Echo` from `origin` with M1 and M2 on W goes to M2.
fn outside_asks_m2(origin: Option<&str>) {
    let f = fx(LONG, |_| vec![]);
    let m2 = f.m2_on(&f.world.w.root);
    let m2_asks = on_window(&m2, ASK);
    let h = (f.world).spawn_call(
        &f.a,
        "probe-client",
        origin,
        "send_request",
        f.world.w.on("Echo"),
    );
    let ask = nth(&m2_asks, 1);
    stays(&f.asks, 0);
    answer(&m2, &ask, false).unwrap();
    let r = f.world.join(h);
    assert_eq!(error_code(&r), "mcp_server.permission_denied", "{r}");
}

#[test]
fn ac26_c_outside_call_keeps_the_window_rule() {
    outside_asks_m2(None);
}

#[test]
fn ac26_d_gone_origin_falls_back_to_the_window_rule() {
    outside_asks_m2(Some("main-gone"));
}

#[test]
fn ac26_e_answer_from_another_window_is_not_found() {
    let f = fx(LONG, |w| send_then_answer(&w.w, "Echo"));
    let m2 = f.m2_on(&f.world.w.root);
    let (r, ask) = asked(&f);
    let e = answer(&m2, &ask, true).unwrap_err();
    assert_eq!(e["code"], "mcp_server.not_found", "{e}");
    thread::sleep(Duration::from_millis(200));
    assert_eq!(f.world.s.hits(), 0);
    answer(&f.m1, &ask, false).unwrap();
    let result = r.result_of("send_request");
    assert_eq!(result["outcome"], "denied", "{result}");
    r.end();
}

/// Toolbox over W with an asker that records and denies, and its activity log.
fn toolbox(w: &super::support::Ws) -> (Arc<dyn Tools>, Arc<Recorder>, Arc<Activity>) {
    let ws = Arc::new(Trusted(vec![(w.root.clone(), Arc::clone(&w.engine))]));
    let asker = Arc::new(Recorder::default());
    let act = Arc::new(Activity::new());
    let tools: Arc<dyn Tools> = Arc::new(Toolbox::new(
        ws as Arc<dyn Workspaces>,
        Arc::clone(&asker) as Arc<dyn PermissionAsker>,
        Arc::clone(&act),
    ));
    (tools, asker, act)
}

fn cx(origin: Option<&str>) -> CallCx {
    CallCx {
        client: AI_CLIENT.into(),
        cancel: CancellationToken::new(),
        origin: origin.map(str::to_owned),
    }
}

#[test]
fn ac26_f_toolbox_passes_the_origin_to_the_ask() {
    let world = world();
    let (tools, asker, _) = toolbox(&world.w);
    for origin in [Some("main"), None] {
        let r = world
            .rt
            .block_on(tools.call("send_request", world.w.on("Echo"), cx(origin)))
            .expect("a tool result");
        assert!(r.is_error, "{:?}", r.structured);
        let asks = asker.0.lock().unwrap().clone();
        assert_eq!(asks.last().unwrap().origin.as_deref(), origin, "{asks:?}");
    }
}

// ---------------------------------------------------------------- untrusted workspaces

#[test]
fn ac27_a_untrusted_workspace_is_not_found_to_the_agent() {
    let f = fx(LONG, |w| {
        vec![
            tools("", vec![call("c1", "list_collections", w.u.at())]),
            text(&["Done."]),
        ]
    });
    let p1 = prepare(&f.m1, None);
    let r = send(&f.m1, &p1, "s1");
    let result = r.result_of("list_collections");
    let end = r.end();
    assert_eq!(result["outcome"], "error", "{result}");
    assert_eq!(result["code"], "mcp_server.not_found", "{result}");
    assert_eq!(end["type"], "awaiting_continue", "{end}");
    stays(&f.asks, 0);
}

#[test]
fn ac27_b_send_into_an_untrusted_workspace_is_not_found() {
    let f = fx(LONG, |w| send_then_answer(&w.u, "Echo"));
    let p1 = prepare(&f.m1, None);
    let r = send(&f.m1, &p1, "s1");
    let result = r.result_of("send_request");
    let end = r.end();
    assert_eq!(result["outcome"], "error", "{result}");
    assert_eq!(result["code"], "mcp_server.not_found", "{result}");
    assert_eq!(end["type"], "awaiting_continue", "{end}");
    stays(&f.asks, 0);
    assert_eq!(f.world.s.hits(), 0);
}

// ---------------------------------------------------------------- activity and notices

#[test]
fn ac28_a_activity_lists_the_three_in_app_calls() {
    let f = fx(LONG, demo);
    full_demo(&f);
    let rows = ok(&f.m1, "mcp_server_activity", json!({}));
    let rows = rows.as_array().unwrap();
    assert!(rows.len() >= 3, "{rows:?}");
    let last = &rows[rows.len() - 3..];
    let names: Vec<&Value> = last.iter().map(|r| &r["tool"]).collect();
    assert_eq!(
        names,
        [
            &json!("list_collections"),
            &json!("get_request"),
            &json!("send_request")
        ],
        "{rows:?}"
    );
    for r in last {
        assert_eq!(r["client"], AI_CLIENT, "{r}");
        assert_eq!(r["in_app"], json!(true), "{r}");
    }
    assert_eq!(last[2]["outcome"], "ok", "{}", last[2]);
    assert_eq!(last[2]["status"], json!(200), "{}", last[2]);
}

#[test]
fn ac28_b_each_in_app_row_is_an_event_and_the_server_stays_off() {
    let f = fx(LONG, demo);
    let events = on_window(&f.m1, ACTIVITY);
    let before = ok(&f.m1, "mcp_server_status", json!({}));
    assert_eq!(before["state"], "off", "{before}");
    assert_eq!(before["client"], Value::Null, "{before}");
    full_demo(&f);
    let got = eventually("3 activity events", || {
        let all = events.all();
        (all.len() >= 3).then_some(all)
    });
    let tools: Vec<&Value> = got.iter().map(|r| &r["tool"]).collect();
    assert_eq!(
        tools,
        [
            &json!("list_collections"),
            &json!("get_request"),
            &json!("send_request")
        ],
        "{got:?}"
    );
    assert!(got.iter().all(|r| r["in_app"] == json!(true)), "{got:?}");
    let after = ok(&f.m1, "mcp_server_status", json!({}));
    assert_eq!(after["state"], "off", "{after}");
    assert_eq!(after["client"], Value::Null, "{after}");
}

#[test]
fn ac28_c_outside_call_is_not_in_app() {
    let f = fx(LONG, |_| vec![]);
    let r = f.world.join((f.world).spawn_call(
        &f.a,
        "probe-client",
        None,
        "list_collections",
        f.world.w.at(),
    ));
    assert_ne!(r["isError"], json!(true), "{r}");
    let rows = ok(&f.m1, "mcp_server_activity", json!({}));
    let row = rows.as_array().unwrap().last().cloned().unwrap();
    assert_eq!(row["client"], "probe-client", "{row}");
    assert_eq!(row["in_app"], json!(false), "{row}");
}

#[test]
fn ac28_c_toolbox_marks_calls_with_an_origin_in_app() {
    let world = world();
    let (tools, _, act) = toolbox(&world.w);
    for (origin, in_app) in [(Some("main"), true), (None, false)] {
        world
            .rt
            .block_on(tools.call("list_collections", world.w.at(), cx(origin)))
            .expect("a tool result");
        let row = act.list().last().cloned().unwrap();
        assert_eq!(row.in_app, in_app, "{row:?}");
    }
}

/// The notice body of the agent's ask about `Post JSON` with the app in `lang`.
fn notice(lang: &str) -> String {
    let f = fx_in(LONG, lang, |w| send_then_answer(&w.w, "Post JSON"));
    let notes = Arc::new(Notes::default());
    f.a.state().monitors.set_notifier(notes.clone());
    let (r, ask) = asked(&f);
    let got = eventually("a notification", || {
        let n = notes.0.lock().unwrap().clone();
        (!n.is_empty()).then_some(n)
    });
    answer(&f.m1, &ask, false).unwrap();
    r.end();
    assert!(!got[0].1.contains(JWT), "{got:?}");
    got[0].1.clone()
}

#[test]
fn ac28_d_unfocused_notice_names_the_assistant_in_english() {
    assert_eq!(notice("en"), "Sendrook Assistant wants to send Post JSON");
}

#[test]
fn ac28_d_unfocused_notice_names_the_assistant_in_vietnamese() {
    let body = notice("vi");
    assert!(body.contains("Trợ lý Sendrook"), "{body}");
}
