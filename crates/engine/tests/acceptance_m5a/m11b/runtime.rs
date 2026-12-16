//! Running plugin code through a send of `Get me` on workspace W: the auth output
//! applied, guest failures, traps and unreadable output as coded errors, the time and
//! memory limits, and cancelling a send while the guest runs. (The crate-level halves
//! of AC-12.a–b, AC-13.a–b, AC-14.a and AC-15.b are the plugin crate's `runtime::`
//! tests.)
//!
//! | Clause | Test |
//! |---|---|
//! | AC-12.a | `ac12_a_auth_output_applies_and_the_log_gets_the_input` |
//! | AC-12.b | `ac12_b_failed_trap_and_bad_pointer_are_coded` |
//! | AC-12.c | `ac12_c_guest_errors_fail_the_send_before_the_network` |
//! | AC-12.d | `ac12_d_unreadable_output_is_an_abi_error` |
//! | AC-13.a | `ac13_a_endless_guest_times_out` |
//! | AC-13.b | `ac13_b_time_in_host_http_does_not_count` |
//! | AC-13.c | `ac13_c_default_limits` |
//! | AC-14.a | `ac14_a_memory_growth_past_the_limit` |
//! | AC-14.b | `ac14_b_initial_memory_past_the_limit` |
//! | AC-15.a | `ac15_a_cancelling_a_send_stops_the_guest` |

use std::time::{Duration, Instant};

use sendrook_engine::{CancellationToken, ExecutionResult, PluginLimits, SharedOptions};
use sendrook_model::ConsoleOutcome;
use serde_json::Value;

use super::support::*;

/// W with fixture `name` (plugin `id`, auth type `t`) installed, approved and set as
/// the auth of `Get me`.
async fn w_with(name: &str, id: &str, vars: &[(&str, &str)]) -> W {
    let w = workspace_w().await;
    w.m.install(name, name, vars).await;
    w.get_me_auth(id, "t", &[]).await;
    w
}

#[tokio::test]
async fn ac12_a_auth_output_applies_and_the_log_gets_the_input() {
    let w = workspace_w().await;
    w.m.install("auth_const", "auth_const", &[]).await;
    let sent = w.completed(w.get_me).await;
    let got = w.s.got();
    assert_eq!(got.len(), 1, "{got:?}");
    assert_eq!(got[0].header("x-const"), Some("c-1"));
    assert!(
        got[0].query.split('&').any(|p| p == "sig=s-1"),
        "{}",
        got[0].query
    );
    let logs = sent.plugin_logs("auth-const");
    assert_eq!(logs.len(), 1, "{logs:?}");
    let input: Value = serde_json::from_str(&logs[0]).unwrap();
    assert_eq!(input["auth_type"], "token");
    assert_eq!(input["method"], "GET");
}

#[tokio::test]
async fn ac12_b_failed_trap_and_bad_pointer_are_coded() {
    let w = workspace_w().await;
    for (name, id) in [("fail", "fail"), ("trap", "trap"), ("bad_ptr", "bad-ptr")] {
        w.m.install(name, name, &[]).await;
        w.get_me_auth(id, "t", &[]).await;
        let (code, a) = fail(w.try_send(w.get_me).await);
        assert_eq!(a["plugin"], id, "{code} {a:?}");
        match name {
            "fail" => assert_eq!(
                (code.as_str(), a),
                (
                    "plugin.failed",
                    args(&[("plugin", "fail"), ("message", "bad creds")])
                )
            ),
            "trap" => {
                assert_eq!(code, "plugin.trap");
                assert!(!a["reason"].is_empty(), "{a:?}");
            }
            _ => {
                assert_eq!(code, "plugin.abi");
                assert!(!a["reason"].is_empty(), "{a:?}");
            }
        }
    }
}

#[tokio::test]
async fn ac12_c_guest_errors_fail_the_send_before_the_network() {
    let w = w_with("fail", "fail", &[]).await;
    let (code, a) = fail(w.try_send(w.get_me).await);
    assert_eq!(
        (code.as_str(), a),
        (
            "plugin.failed",
            args(&[("plugin", "fail"), ("message", "bad creds")])
        )
    );
    w.m.install("trap", "trap", &[]).await;
    w.get_me_auth("trap", "t", &[]).await;
    let (code, a) = fail(w.try_send(w.get_me).await);
    assert_eq!(code, "plugin.trap");
    assert_eq!(a["plugin"], "trap");
    assert!(a.contains_key("reason"), "{a:?}");
    assert!(w.s.got().is_empty(), "{:?}", w.s.got());
}

#[tokio::test]
async fn ac12_d_unreadable_output_is_an_abi_error() {
    let w = w_with("bad_json", "bad-json", &[]).await;
    let (code, a) = fail(w.try_send(w.get_me).await);
    assert_eq!(
        (code.as_str(), a["plugin"].as_str()),
        ("plugin.abi", "bad-json")
    );
    assert!(!a["reason"].is_empty());

    for (id, output) in [
        ("wrong-type", r#"{"headers":[["X",1]]}"#),
        ("no-message", r#"{"error":{}}"#),
    ] {
        w.m.install_bytes(id, const_auth_wasm(id, output)).await;
        w.get_me_auth(id, "t", &[]).await;
        let (code, a) = fail(w.try_send(w.get_me).await);
        assert_eq!(code, "plugin.abi", "{output}: {a:?}");
        assert_eq!(a["plugin"], id);
    }
    assert!(w.s.got().is_empty());
}

#[tokio::test]
async fn ac13_a_endless_guest_times_out() {
    let w = w_with("loop", "loop", &[]).await;
    let started = Instant::now();
    let (code, a) = fail(w.try_send(w.get_me).await);
    let took = started.elapsed();
    assert_eq!(
        (code.as_str(), a),
        ("plugin.timeout", args(&[("plugin", "loop"), ("ms", "200")]))
    );
    assert!(
        took >= Duration::from_millis(200) && took <= Duration::from_secs(2),
        "{took:?}"
    );
}

#[tokio::test]
async fn ac13_b_time_in_host_http_does_not_count() {
    let w = workspace_w().await;
    let url = w.s.url("/slow");
    w.m.install("auth_http", "auth_http", &[("__URL__", url.as_str())])
        .await;
    w.get_me_auth("auth-http", "http", &[]).await;
    let sent = w.completed(w.get_me).await;
    let logs = sent.plugin_logs("auth-http");
    assert!(
        logs.iter().any(|l| l.contains(r#""status":200"#)),
        "{logs:?}"
    );
}

#[test]
fn ac13_c_default_limits() {
    let want = PluginLimits {
        timeout_ms: 5000,
        memory_bytes: 67_108_864,
    };
    assert_eq!(PluginLimits::default(), want);
    assert_eq!(
        SharedOptions::new(sendrook_test_support::memory_stores()).plugin_limits,
        want
    );
}

#[tokio::test]
async fn ac14_a_memory_growth_past_the_limit() {
    let w = w_with("grow", "grow", &[]).await;
    let (code, a) = fail(w.try_send(w.get_me).await);
    assert_eq!(
        (code.as_str(), a),
        (
            "plugin.memory",
            args(&[("plugin", "grow"), ("max", "67108864")])
        )
    );
}

#[tokio::test]
async fn ac14_b_initial_memory_past_the_limit() {
    let w = w_with("grow", "grow", &[("__PAGES__", "2000")]).await;
    let (code, a) = fail(w.try_send(w.get_me).await);
    assert_eq!(
        (code.as_str(), a),
        (
            "plugin.memory",
            args(&[("plugin", "grow"), ("max", "67108864")])
        )
    );
    assert!(w.s.got().is_empty());
}

#[tokio::test]
async fn ac15_a_cancelling_a_send_stops_the_guest() {
    let m = M::with_limits(PluginLimits {
        timeout_ms: 5000,
        memory_bytes: 67_108_864,
    });
    let w = workspace_w_on(m).await;
    w.m.install("loop", "loop", &[]).await;
    w.get_me_auth("loop", "t", &[]).await;
    let token = CancellationToken::new();
    let cancel = token.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(50)).await;
        cancel.cancel();
    });
    let started = Instant::now();
    let r = must(w.engine().execute(w.get_me, w.ctx(), token).await);
    let took = started.elapsed();
    assert!(matches!(r, ExecutionResult::Cancelled), "{r:?}");
    assert!(took <= Duration::from_secs(1), "{took:?}");
    let e = entry(w.engine(), w.get_me, "Get me");
    assert_eq!(e.outcome, ConsoleOutcome::Cancelled);
    assert_eq!(e.error, None);
}
