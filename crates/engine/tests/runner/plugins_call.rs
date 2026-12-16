//! Plugin calls: limits, traps, bad answers and cancellation (M11B).
//! A send of `Get me` on workspace W runs its plugin auth: the output reaches the
//! server, the plugin log joins the script logs, guest failures and limits fail the
//! send before the network, and cancelling stops the guest.
//!
//! | Clause  | Test |
//! |---------|------|
//! | AC-12.c | `ac12_c_fail_and_trap_fail_the_send_before_the_network` |
//! | AC-12.c | `ac12_c_failure_text_masks_the_send_secrets` |
//! | AC-13.a | `ac13_a_endless_guest_times_out` |
//! | AC-14.a | `ac14_a_memory_growth_past_the_limit` |
//! | AC-14.b | `ac14_b_initial_memory_past_the_limit` |
//! | AC-15.a | `ac15_a_cancelling_the_send_stops_the_guest` |
//! | AC-20.a | `ac20_a_one_plugin_log_line_in_result_and_console` |
//! | AC-20.c | `ac20_c_logged_input_masks_the_secret_field` |
//! | AC-20.d | `ac20_d_generated_value_is_masked_before_cutting` |
//! | AC-22.a | `ac22_a_auth_output_reaches_the_server` |
//! | AC-22.b | `ac22_b_plugin_header_has_origin_auth` |
//! | AC-22.c | `ac22_c_logged_input_is_the_resolved_request` |
//! | AC-22.d | `ac22_d_console_and_history_hold_no_credentials` |
//! | AC-22.e | `ac22_e_own_header_wins_and_untrusted_workspace_still_applies` |

use std::collections::BTreeMap;
use std::fs;
use std::time::{Duration, Instant};

use sendrook_engine::{CancellationToken, EngineError, ExecutionResult, PluginLimits};
use sendrook_model::{
    Auth, ConsoleEntry, ConsoleFilter, ConsoleLevel, ConsoleOutcome, ConsoleScriptLog,
    HeaderOriginKind, HistoryQuery, Id, KeyValue, PluginAuth, RequestEdit, Scripts, SecretScope,
    SentRequest, TrustDecision,
};
use serde_json::{Value, json};

use crate::plugins_support::{W, workspace_w};

/// Code and args of the error of a send that must fail.
fn fail(r: Result<ExecutionResult, EngineError>) -> (String, BTreeMap<String, String>) {
    match r {
        Ok(v) => panic!("send unexpectedly succeeded: {v:?}"),
        Err(e) => (e.code().to_owned(), e.args()),
    }
}

fn args(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect()
}

/// "Send R" that may fail.
async fn try_send(w: &W, id: Id) -> Result<ExecutionResult, EngineError> {
    w.engine()
        .execute(id, w.ctx(), CancellationToken::new())
        .await
}

/// `sent`, `warnings` and `script_logs` of a completed send.
fn completed(
    r: ExecutionResult,
) -> (
    SentRequest,
    Vec<sendrook_model::Diagnostic>,
    Vec<ConsoleScriptLog>,
) {
    match r {
        ExecutionResult::Completed {
            sent,
            warnings,
            script_logs,
            ..
        } => (sent, warnings, script_logs),
        ExecutionResult::Cancelled => panic!("send was cancelled"),
    }
}

/// Lines plugin `id` logged (text after `"<id>: "`).
fn plugin_logs(logs: &[ConsoleScriptLog], id: &str) -> Vec<String> {
    let prefix = format!("{id}: ");
    logs.iter()
        .filter_map(|l| l.text.strip_prefix(&prefix).map(str::to_owned))
        .collect()
}

/// Edits request `id` and saves it.
async fn edit(w: &W, id: Id, edits: Vec<RequestEdit>) {
    for e in edits {
        w.engine().edit_request(id, e).await.unwrap();
    }
    w.engine().save_request(id).await.unwrap();
}

/// Sets the auth of `Get me` to plugin `plugin`, auth type `t`, no fields.
async fn get_me_uses(w: &W, plugin: &str) {
    let auth = Auth::Plugin(PluginAuth {
        plugin: plugin.into(),
        auth_type: "t".into(),
        fields: BTreeMap::new(),
        extra: Default::default(),
    });
    edit(w, w.get_me, vec![RequestEdit::Auth(auth)]).await;
}

/// W with fixture `name` (plugin `id`) installed, approved and set as the auth of
/// `Get me`.
async fn w_with(name: &str, id: &str, vars: &[(&str, &str)]) -> W {
    let w = workspace_w().await;
    w.m.install(name, name, vars).await;
    get_me_uses(&w, id).await;
    w
}

/// W restarted with plugin calls limited to `timeout_ms` and history under
/// `<tmp>/data/`, W opened again.
async fn reopened(mut w: W, timeout_ms: u64) -> W {
    let data = w.m.base.join("data");
    fs::create_dir_all(&data).unwrap();
    w.m.options.data_dir = Some(data);
    w.m.options.plugin_limits = PluginLimits {
        timeout_ms,
        memory_bytes: 67_108_864,
    };
    w.m.engine = w.m.restart();
    w.m.engine.open_workspace(&w.root).await.unwrap();
    w
}

/// The newest console entry of request `id` named `name`.
fn entry(w: &W, id: Id, name: &str) -> ConsoleEntry {
    let engine = w.engine();
    let list = engine.console_list(ConsoleFilter::default());
    let all: Vec<ConsoleEntry> = (list.entries.iter())
        .map(|s| engine.console_get(s.id).unwrap())
        .collect();
    (all.into_iter().rev())
        .find(|e| e.request_id == id && e.request_name == name)
        .unwrap_or_else(|| panic!("no console entry {name}"))
}

#[tokio::test(flavor = "multi_thread")]
async fn ac12_c_fail_and_trap_fail_the_send_before_the_network() {
    let w = w_with("fail", "fail", &[]).await;
    // AC-12.c: `fail` → `plugin.failed {plugin:"fail", message:"bad creds"}`.
    assert_eq!(
        fail(try_send(&w, w.get_me).await),
        (
            "plugin.failed".to_owned(),
            args(&[("plugin", "fail"), ("message", "bad creds")])
        )
    );

    w.m.install("trap", "trap", &[]).await;
    get_me_uses(&w, "trap").await;
    let (code, a) = fail(try_send(&w, w.get_me).await);
    // AC-12.c: `trap` → `plugin.trap {plugin:"trap", reason}`.
    assert_eq!(code, "plugin.trap");
    assert_eq!(a.get("plugin").map(String::as_str), Some("trap"));
    assert!(a.contains_key("reason"), "{a:?}");
    // AC-12.c: S received 0 requests.
    assert!(w.s.got().is_empty(), "{:?}", w.s.got());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac12_c_failure_text_masks_the_send_secrets() {
    let w = w_with("fail", "fail", &[]).await;
    // The plugin's message echoes a secret the send carries.
    (w.engine())
        .secret_set(
            SecretScope::Environment { id: w.dev },
            "api_secret".into(),
            "bad creds".into(),
        )
        .await
        .unwrap();
    let headers = vec![KeyValue::new("X-K", "{{api_secret}}")];
    edit(&w, w.get_me, vec![RequestEdit::Headers(headers)]).await;
    assert_eq!(
        fail(try_send(&w, w.get_me).await),
        (
            "plugin.failed".to_owned(),
            args(&[("plugin", "fail"), ("message", "***")])
        )
    );
}

/// Plugin `gen` (auth type `t`): logs 4 090 `x` then `token`, and returns `token` as
/// header `X-Gen`.
fn gen_wasm(token: &str) -> Vec<u8> {
    let manifest = r#"{\"schema\":\"sendrook.plugin/1\",\"abi\":1,\"id\":\"gen\",\"name\":\"Gen\",\"version\":\"1.0.0\",\"description\":\"Generates a token.\",\"provides\":{\"auth\":[{\"type\":\"t\",\"label\":\"T\",\"fields\":[]}]},\"permissions\":{}}"#;
    let line = format!("{}{token}", "x".repeat(4090));
    let output = format!(r#"{{\"headers\":[[\"X-Gen\",\"{token}\"]]}}"#);
    let text = format!(
        r#"(module
  (import "sendrook" "log" (func $log (param i32 i32)))
  (@custom "sendrook-plugin" "{manifest}")
  (memory (export "memory") 1)
  (global $heap (mut i32) (i32.const 32768))
  (func (export "sr_alloc") (param $len i32) (result i32)
    (local $ptr i32)
    (local.set $ptr (global.get $heap))
    (global.set $heap (i32.add (local.get $ptr) (local.get $len)))
    (local.get $ptr))
  (data (i32.const 1024) "{line}")
  (data (i32.const 8192) "{output}")
  (func (export "sr_auth") (param $ptr i32) (param $len i32) (result i64)
    (call $log (i32.const 1024) (i32.const {line_len}))
    (i64.or (i64.shl (i64.const 8192) (i64.const 32)) (i64.const {output_len}))))"#,
        line_len = line.len(),
        output_len = output.len() - output.matches('\\').count(),
    );
    wat::parse_str(text).unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn ac20_d_generated_value_is_masked_before_cutting() {
    let w = workspace_w().await;
    let token = format!("g3n-{}", "abcdefghij".repeat(6));
    let path = w.m.base.join("in/gen.wasm");
    fs::write(&path, gen_wasm(&token)).unwrap();
    let info = w.engine().plugin_install(path, false).await.unwrap();
    (w.engine())
        .plugin_approve(&info.manifest.id, crate::plugins_support::ALL)
        .await
        .unwrap();
    get_me_uses(&w, "gen").await;
    let (sent, _, logs) = completed(w.send(w.get_me).await);
    assert!(
        (sent.headers.iter()).any(|h| h.name == "X-Gen" && h.value == token),
        "{sent:?}"
    );
    // The token straddles byte 4 096 of the line: masked whole, then cut.
    let lines = plugin_logs(&logs, "gen");
    assert_eq!(lines, [format!("{}***", "x".repeat(4090))]);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_a_endless_guest_times_out() {
    // Machine M limits plugin calls to 200 ms.
    let w = w_with("loop", "loop", &[]).await;
    let started = Instant::now();
    let r = try_send(&w, w.get_me).await;
    let took = started.elapsed();
    // AC-13.a: `loop` → `plugin.timeout {plugin:"loop", ms:"200"}`.
    assert_eq!(
        fail(r),
        (
            "plugin.timeout".to_owned(),
            args(&[("plugin", "loop"), ("ms", "200")])
        )
    );
    // AC-13.a: from send to error within [200 ms, 2 s].
    assert!(
        took >= Duration::from_millis(200) && took <= Duration::from_secs(2),
        "{took:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_a_memory_growth_past_the_limit() {
    let w = w_with("grow", "grow", &[]).await;
    // AC-14.a: `grow` → `plugin.memory {plugin:"grow", max:"67108864"}`.
    assert_eq!(
        fail(try_send(&w, w.get_me).await),
        (
            "plugin.memory".to_owned(),
            args(&[("plugin", "grow"), ("max", "67108864")])
        )
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_b_initial_memory_past_the_limit() {
    let w = w_with("grow", "grow", &[("__PAGES__", "2000")]).await;
    // AC-14.b: 128 MiB initial memory → the same code.
    assert_eq!(
        fail(try_send(&w, w.get_me).await),
        (
            "plugin.memory".to_owned(),
            args(&[("plugin", "grow"), ("max", "67108864")])
        )
    );
    // AC-14.b: `sr_auth` never ran, nothing was sent.
    assert!(w.s.got().is_empty(), "{:?}", w.s.got());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac15_a_cancelling_the_send_stops_the_guest() {
    let w = reopened(workspace_w().await, 5000).await;
    w.m.install("loop", "loop", &[]).await;
    get_me_uses(&w, "loop").await;
    let token = CancellationToken::new();
    let cancel = token.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(50)).await;
        cancel.cancel();
    });
    let started = Instant::now();
    let r = w.engine().execute(w.get_me, w.ctx(), token).await;
    let took = started.elapsed();
    // AC-15.a: `Ok(ExecutionResult::Cancelled)` within 1 s.
    assert!(matches!(r, Ok(ExecutionResult::Cancelled)), "{r:?}");
    assert!(took <= Duration::from_secs(1), "{took:?}");
    let e = entry(&w, w.get_me, "Get me");
    // AC-15.a: console entry outcome cancelled, no error.
    assert_eq!(e.outcome, ConsoleOutcome::Cancelled);
    assert_eq!(e.error, None);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac20_a_one_plugin_log_line_in_result_and_console() {
    let w = workspace_w().await;
    w.m.install("auth_const", "auth_const", &[]).await;
    let (_, _, logs) = completed(w.send(w.get_me).await);
    let mine: Vec<&ConsoleScriptLog> = (logs.iter())
        .filter(|l| l.text.starts_with("auth-const: "))
        .collect();
    // AC-20.a: exactly one plugin line, level Log, text `"auth-const: {…"`.
    assert_eq!(mine.len(), 1, "{logs:?}");
    assert_eq!(mine[0].level, ConsoleLevel::Log);
    assert!(
        mine[0].text.starts_with("auth-const: {"),
        "{}",
        mine[0].text
    );
    // AC-20.a: the console entry of the send has the same script logs.
    assert_eq!(entry(&w, w.get_me, "Get me").script_logs, logs);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac20_c_logged_input_masks_the_secret_field() {
    let w = workspace_w().await;
    w.m.install("auth_const", "auth_const", &[]).await;
    let (_, _, logs) = completed(w.send(w.get_me).await);
    let lines = plugin_logs(&logs, "auth-const");
    let input: Value = serde_json::from_str(&lines[0]).unwrap();
    // AC-20.c: `"fields":{"key":"***","user":"ada"}`.
    assert_eq!(input["fields"], json!({"key": "***", "user": "ada"}));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac22_a_auth_output_reaches_the_server() {
    let w = workspace_w().await;
    w.m.install("auth_const", "auth_const", &[]).await;
    w.send(w.get_me).await;
    let got = w.s.got();
    assert_eq!(got.len(), 1, "{got:?}");
    // AC-22.a: S receives `X-Const: c-1`.
    assert_eq!(got[0].header("x-const"), Some("c-1"));
    // AC-22.a: S receives query `sig=s-1`.
    assert!(
        got[0].query.split('&').any(|p| p == "sig=s-1"),
        "{}",
        got[0].query
    );
    // AC-22.a: `Accept: application/json` is still sent.
    assert_eq!(got[0].header("accept"), Some("application/json"));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac22_b_plugin_header_has_origin_auth() {
    let w = workspace_w().await;
    w.m.install("auth_const", "auth_const", &[]).await;
    let (sent, _, _) = completed(w.send(w.get_me).await);
    let h = (sent.headers.iter())
        .find(|h| h.name.eq_ignore_ascii_case("x-const"))
        .expect("X-Const sent");
    // AC-22.b: `X-Const` has origin `Auth`.
    assert_eq!(h.origin.kind, HeaderOriginKind::Auth);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac22_c_logged_input_is_the_resolved_request() {
    let w = workspace_w().await;
    w.m.install("auth_const", "auth_const", &[]).await;
    let (_, _, logs) = completed(w.send(w.get_me).await);
    let input: Value = serde_json::from_str(&plugin_logs(&logs, "auth-const")[0]).unwrap();
    // AC-22.c: auth type, method and URL of the request.
    assert_eq!(input["auth_type"], "token");
    assert_eq!(input["method"], "GET");
    assert_eq!(input["url"], w.s.url("/echo"));
    // AC-22.c: fields interpolated (`{{user}}` → `ada`), secret field masked.
    assert_eq!(input["fields"], json!({"key": "***", "user": "ada"}));
    // AC-22.c: headers carry `["Accept","application/json"]`.
    let headers = input["headers"].as_array().expect("headers");
    assert!(
        headers.contains(&json!(["Accept", "application/json"])),
        "{headers:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac22_d_console_and_history_hold_no_credentials() {
    let w = reopened(workspace_w().await, 200).await;
    w.m.install("auth_const", "auth_const", &[]).await;
    // Only sends from a tab go to history.
    (w.engine())
        .send_for_tab("t1", w.get_me, w.ctx(), CancellationToken::new())
        .await
        .unwrap();
    let console = serde_json::to_string(&entry(&w, w.get_me, "Get me")).unwrap();
    let engine = w.engine();
    engine.history_idle().await;
    let page = engine
        .history_list(HistoryQuery {
            text: None,
            request_id: Some(w.get_me),
            before: None,
            limit: 0,
        })
        .await
        .unwrap();
    let newest = page.entries.first().expect("a history entry");
    let history = serde_json::to_string(&engine.history_get(newest.id).await.unwrap()).unwrap();
    for (what, text) in [("console", &console), ("history", &history)] {
        // AC-22.d: no `c-1`, `s-1`, `k-secret-1` in the JSON.
        for secret in ["c-1", "s-1", "k-secret-1"] {
            assert!(!text.contains(secret), "{what} holds {secret}: {text}");
        }
        // AC-22.d: the values are `***`.
        assert!(text.contains("***"), "{what} masks nothing: {text}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac22_e_own_header_wins_and_untrusted_workspace_still_applies() {
    let w = workspace_w().await;
    w.m.install("auth_const", "auth_const", &[]).await;
    let accept = KeyValue::new("Accept", "application/json");
    let mine = vec![accept.clone(), KeyValue::new("X-Const", "mine")];
    edit(&w, w.get_me, vec![RequestEdit::Headers(mine)]).await;
    let (_, warnings, _) = completed(w.send(w.get_me).await);
    // AC-22.e: the typed header wins.
    assert_eq!(w.s.got()[0].header("x-const"), Some("mine"));
    // AC-22.e: warning `auth.header_overridden`.
    assert!(
        warnings.iter().any(|d| d.code == "auth.header_overridden"),
        "{warnings:?}"
    );

    let scripts = Scripts {
        pre_request: "console.log('pre');".into(),
        ..Scripts::default()
    };
    edit(
        &w,
        w.get_me,
        vec![
            RequestEdit::Headers(vec![accept]),
            RequestEdit::Scripts(scripts),
        ],
    )
    .await;
    w.engine()
        .set_workspace_trust(TrustDecision::Revoke)
        .await
        .unwrap();
    w.send(w.get_me).await;
    let last = w.s.got().pop().unwrap();
    // AC-22.e: W has a script and is not trusted → the plugin auth still applies.
    assert_eq!(last.header("x-const"), Some("c-1"));
}
