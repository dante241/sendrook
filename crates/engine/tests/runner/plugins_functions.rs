//! Plugin template functions in sends (M11B).
//! A send of `Fn` (`/echo?a={{$faker.name}}&b={{$faker.name}}`) on workspace W calls
//! `sr_function` of the enabled plugin providing `faker.name` once per token, in
//! order; without such a plugin the tokens stay as typed with one
//! `plugin.function_unknown` per name. `variable_context` lists the functions of
//! enabled plugins, and an install may not take a function or prefix of another
//! plugin.
//!
//! | Clause  | Test |
//! |---------|------|
//! | AC-26.d | `ac26_d_send_calls_the_function_once_per_token` |
//! | AC-27.a | `ac27_a_function_without_a_plugin_stays_literal` |
//! | AC-27.b | `ac27_b_function_of_a_disabled_plugin_stays_literal` |
//! | AC-27.c | `ac27_c_variable_context_lists_enabled_functions` |
//! | AC-27.d | `ac27_d_function_of_another_plugin_is_taken` |
//! | AC-27.d | `ac27_d_prefix_of_another_plugin_is_taken` |
//! | AC-27.d | `ac27_d_replacing_the_same_plugin_is_not_blocked` |

use std::collections::BTreeMap;

use sendrook_engine::fixture::plugin_wasm;
use sendrook_engine::plugins::embedded_manifest;
use sendrook_engine::{EngineError, ExecutionResult};
use sendrook_model::{ConsoleScriptLog, Diagnostic};
use serde_json::{Value, json};

use crate::plugins_support::{M, W, workspace_w};

/// The query of `Fn` as typed.
const FN_QUERY: &str = "a={{$faker.name}}&b={{$faker.name}}";

/// `warnings` and `script_logs` of a completed send.
fn completed(r: ExecutionResult) -> (Vec<Diagnostic>, Vec<ConsoleScriptLog>) {
    match r {
        ExecutionResult::Completed {
            warnings,
            script_logs,
            ..
        } => (warnings, script_logs),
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

fn args(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect()
}

/// Code and args of an engine error.
fn err(e: EngineError) -> (String, BTreeMap<String, String>) {
    (e.code().to_string(), e.args())
}

/// `query` with the URL encoding of `{`, `}` and `$` undone.
fn unbrace(query: &str) -> String {
    query
        .replace("%7B", "{")
        .replace("%7b", "{")
        .replace("%7D", "}")
        .replace("%7d", "}")
        .replace("%24", "$")
}

/// The manifest embedded in fixture `name`, as JSON.
fn manifest(name: &str) -> Value {
    let bytes = embedded_manifest(&plugin_wasm(name, &[])).unwrap().unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

/// Sends `Fn` and asserts S got the tokens as typed, exactly one
/// `plugin.function_unknown {name: "faker.name"}` and no line of plugin `faker`.
async fn assert_literal_send(w: &W) {
    let (warnings, logs) = completed(w.send(w.fn_req).await);
    let got = w.s.got();
    assert_eq!(got.len(), 1, "{got:?}");
    assert_eq!(unbrace(&got[0].query), FN_QUERY);
    let unknown: Vec<&Diagnostic> = warnings
        .iter()
        .filter(|d| d.code == "plugin.function_unknown")
        .collect();
    assert_eq!(unknown.len(), 1, "{warnings:?}");
    assert_eq!(unknown[0].args, args(&[("name", "faker.name")]));
    assert!(plugin_logs(&logs, "faker").is_empty(), "{logs:?}");
}

#[tokio::test]
async fn ac26_d_send_calls_the_function_once_per_token() {
    let w = workspace_w().await;
    w.m.install("fn_const", "fn_const", &[]).await;
    let (_, logs) = completed(w.send(w.fn_req).await);
    let got = w.s.got();
    assert_eq!(got.len(), 1, "{got:?}");
    assert_eq!(got[0].query, "a=Ada&b=Ada");
    assert_eq!(plugin_logs(&logs, "faker"), ["faker.name", "faker.name"]);
}

#[tokio::test]
async fn ac27_a_function_without_a_plugin_stays_literal() {
    let w = workspace_w().await;
    assert_literal_send(&w).await;
}

#[tokio::test]
async fn ac27_b_function_of_a_disabled_plugin_stays_literal() {
    let w = workspace_w().await;
    w.m.install("fn_const", "fn_const", &[]).await;
    w.engine().plugin_set_enabled("faker", false).await.unwrap();
    assert_literal_send(&w).await;
}

#[tokio::test]
async fn ac27_c_variable_context_lists_enabled_functions() {
    let w = workspace_w().await;
    w.m.install("fn_const", "fn_const", &[]).await;
    let ctx = w.engine().variable_context(w.fn_req).await.unwrap();
    assert_eq!(ctx.functions, ["faker.name"]);
    w.engine().plugin_set_enabled("faker", false).await.unwrap();
    let ctx = w.engine().variable_context(w.fn_req).await.unwrap();
    assert!(ctx.functions.is_empty(), "{:?}", ctx.functions);
}

#[tokio::test]
async fn ac27_d_function_of_another_plugin_is_taken() {
    let m = M::new();
    m.install("fn_const", "fn_const", &[]).await;
    let mut faker2 = manifest("fn_const");
    faker2["id"] = json!("faker2");
    let dir = m.folder("faker2", &faker2, "fn_const", &[]);
    let e = m.engine.plugin_install(dir, false).await.unwrap_err();
    assert_eq!(
        err(e),
        (
            "plugin.function_taken".to_owned(),
            args(&[("name", "faker.name"), ("plugin", "faker")])
        )
    );
}

#[tokio::test]
async fn ac27_d_prefix_of_another_plugin_is_taken() {
    let m = M::new();
    m.install("auth_vars", "auth_vars", &[]).await;
    let mut vars2 = manifest("auth_vars");
    vars2["id"] = json!("vars2");
    let dir = m.folder("vars2", &vars2, "auth_vars", &[]);
    let e = m.engine.plugin_install(dir, false).await.unwrap_err();
    assert_eq!(
        err(e),
        (
            "plugin.prefix_taken".to_owned(),
            args(&[("prefix", "demo"), ("plugin", "auth-vars")])
        )
    );
}

#[tokio::test]
async fn ac27_d_replacing_the_same_plugin_is_not_blocked() {
    let m = M::new();
    m.install("fn_const", "fn_const", &[]).await;
    let again = m.wasm("fn_const", "fn_const", &[]);
    let info = m.engine.plugin_install(again, true).await.unwrap();
    assert_eq!(info.manifest.id, "faker");
}
