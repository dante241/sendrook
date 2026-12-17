//! The stdio bridge of `sendrook mcp` to the app's server: `bridge_blocking` forwards
//! stdin lines to server A with the headers of each era and writes one stdout line per
//! answer; `probe_blocking` reports a wrong token or a closed port.
//!
//! | Clause | Test |
//! |---|---|
//! | AC-21.a | `ac21_a_modern_lines_get_their_headers_and_one_answer_each` |
//! | AC-21.b | `ac21_b_legacy_session_is_kept_for_later_lines` |
//! | AC-21.c | `ac21_c_notifications_answer_nothing_and_eof_ends` |
//! | AC-21.d | `ac21_d_wrong_token_and_closed_port_are_coded_errors` |
//! | AC-21.e | `ac21_e_server_gone_mid_session_answers_internal_error` |
//! | AC-21.f | `ac21_f_cancelled_notification_cancels_the_call_in_flight` |

use std::io::{BufReader, Cursor, Write};
use std::thread;
use std::time::Duration;

use sendrook_mcp_server::{bridge_blocking, probe_blocking};
use sendrook_test_support::ai::closed_port;
use serde_json::{Value, json};

use super::support::{
    Fx, Out, WAIT, initialize, lines, modern_body, notification, parsed, rpc, until,
};

/// Runs the bridge over `input` to EOF; its stdout lines.
fn bridge(fx: &Fx, input: &[Value]) -> Vec<Value> {
    let out = Out::default();
    let stdin = Cursor::new(lines(input).into_bytes());
    bridge_blocking(fx.port, &fx.token, stdin, out.clone()).expect("bridge ends Ok at EOF");
    parsed(&out.text())
}

#[test]
fn ac21_a_modern_lines_get_their_headers_and_one_answer_each() {
    let fx = Fx::new(true);
    let got = bridge(&fx, &[modern_body(1, "tools/list", json!({}))]);
    assert_eq!(got.len(), 1, "{got:?}");
    let tools: Vec<&Value> = (got[0]["result"]["tools"].as_array())
        .expect("a tools/list answer (the server checks the version and method headers)")
        .iter()
        .map(|t| &t["name"])
        .collect();
    assert_eq!(tools.len(), 4, "{tools:?}");
    let call = json!({"name": "list_workspaces", "arguments": {}});
    let got = bridge(&fx, &[modern_body(2, "tools/call", call)]);
    assert_eq!(got.len(), 1, "{got:?}");
    assert!(got[0].get("error").is_none(), "{}", got[0]);
    assert_ne!(got[0]["result"]["isError"], json!(true), "{}", got[0]);
}

#[test]
fn ac21_b_legacy_session_is_kept_for_later_lines() {
    let fx = Fx::new(true);
    let got = bridge(
        &fx,
        &[
            initialize(1, "2025-06-18"),
            notification("notifications/initialized", json!({})),
            rpc(2, "tools/list", json!({})),
        ],
    );
    assert_eq!(got.len(), 2, "{got:?}");
    assert_eq!(got[0]["result"]["protocolVersion"], "2025-06-18");
    assert!(got[1]["result"]["tools"].is_array(), "{}", got[1]);
}

#[test]
fn ac21_c_notifications_answer_nothing_and_eof_ends() {
    let fx = Fx::new(true);
    let got = bridge(
        &fx,
        &[
            modern_body(1, "tools/list", json!({})),
            notification("notifications/initialized", json!({})),
            modern_body(2, "server/discover", json!({})),
        ],
    );
    let ids: Vec<&Value> = got.iter().map(|v| &v["id"]).collect();
    assert_eq!(ids, [&json!(1), &json!(2)]);
}

#[test]
fn ac21_d_wrong_token_and_closed_port_are_coded_errors() {
    let fx = Fx::new(true);
    probe_blocking(fx.port, &fx.token).expect("the right token passes");
    let e = probe_blocking(fx.port, "wrong-token").unwrap_err();
    assert_eq!(e.code(), "mcp_server.token_rejected");
    let closed = closed_port();
    let e = probe_blocking(closed, &fx.token).unwrap_err();
    assert_eq!(e.code(), "mcp_server.app_unreachable");
    assert_eq!(e.args().get("port"), Some(&closed.to_string()));
}

/// A running bridge fed through a pipe.
struct Live {
    input: std::io::PipeWriter,
    out: Out,
    done: thread::JoinHandle<Result<(), sendrook_engine::EngineError>>,
}

fn live(fx: &Fx) -> Live {
    let (rd, input) = std::io::pipe().unwrap();
    let out = Out::default();
    let (port, token, sink) = (fx.port, fx.token.clone(), out.clone());
    let done = thread::spawn(move || bridge_blocking(port, &token, BufReader::new(rd), sink));
    Live { input, out, done }
}

impl Live {
    fn send(&mut self, v: &Value) {
        writeln!(self.input, "{v}").unwrap();
        self.input.flush().unwrap();
    }

    fn wait_lines(&self, n: usize) {
        until(&format!("{n} lines"), WAIT, || {
            self.out.text().lines().count() >= n
        });
    }

    fn finish(self) -> Vec<Value> {
        drop(self.input);
        let r = self.done.join().unwrap();
        assert!(r.is_ok(), "{r:?}");
        parsed(&self.out.text())
    }
}

#[test]
fn ac21_e_server_gone_mid_session_answers_internal_error() {
    let fx = Fx::new(true);
    let mut b = live(&fx);
    b.send(&modern_body(1, "tools/list", json!({})));
    b.wait_lines(1);
    fx.stop();
    b.send(&modern_body(2, "tools/list", json!({})));
    b.wait_lines(2);
    let got = b.finish();
    assert_eq!(got[1]["id"], json!(2));
    assert_eq!(got[1]["error"]["code"], json!(-32603), "{}", got[1]);
    assert_eq!(
        got[1]["error"]["data"]["code"], "mcp_server.app_unreachable",
        "{}",
        got[1]
    );
}

#[test]
fn ac21_f_cancelled_notification_cancels_the_call_in_flight() {
    let fx = Fx::new(true);
    let mut b = live(&fx);
    let call = json!({"name": "send_request", "arguments": fx.post_json_on_w()});
    b.send(&modern_body(3, "tools/call", call));
    until("K asked", WAIT, || fx.k.asked() == 1);
    b.send(&notification(
        "notifications/cancelled",
        json!({"requestId": 3}),
    ));
    until("K sees the cancel", WAIT, || fx.k.saw_cancel());
    thread::sleep(Duration::from_millis(200));
    let got = b.finish();
    assert!(!got.iter().any(|v| v["id"] == json!(3)), "{got:?}");
    assert_eq!(fx.s.hits(), 0);
}
