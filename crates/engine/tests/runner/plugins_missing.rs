//! Sends whose plugin auth is missing, disabled or failing (M11B).
//! A send of `Get me` (auth `auth-const` · `token`) on workspace W stops before the
//! network when the plugin is not installed, not approved, turned off or no longer
//! provides the auth type; the workspace still opens and saves byte-for-byte.
//!
//! | Clause  | Test |
//! |---------|------|
//! | AC-23.a | `ac23_a_not_installed_fails_before_the_network` |
//! | AC-23.b | `ac23_b_new_or_disabled_fails_before_the_network` |
//! | AC-23.c | `ac23_c_auth_type_gone_after_replace` |
//! | AC-23.d | `ac23_d_open_and_save_without_the_plugin_keeps_the_file` |
//! | AC-23.e | `ac23_e_store_folder_gone_at_restart_is_not_installed` |

use std::collections::BTreeMap;
use std::fs;

use sendrook_engine::{CancellationToken, EngineError, ExecutionResult};
use sendrook_model::{Auth, PluginAuth};
use serde_json::json;

use crate::plugins_support::{ALL, W, workspace_w};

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

/// "Send `Get me`" that may fail.
async fn send_get_me(w: &W) -> Result<ExecutionResult, EngineError> {
    w.engine()
        .execute(w.get_me, w.ctx(), CancellationToken::new())
        .await
}

/// W after a restart of the app: a new engine over the same machine, W opened again.
async fn restarted(mut w: W) -> W {
    w.m.engine = w.m.restart();
    w.m.engine.open_workspace(&w.root).await.unwrap();
    w
}

#[tokio::test(flavor = "multi_thread")]
async fn ac23_a_not_installed_fails_before_the_network() {
    let w = workspace_w().await;
    // AC-23.a: `plugin.not_installed {plugin:"auth-const"}`.
    assert_eq!(
        fail(send_get_me(&w).await),
        (
            "plugin.not_installed".to_owned(),
            args(&[("plugin", "auth-const")])
        )
    );
    // AC-23.a: S received 0 requests.
    assert!(w.s.got().is_empty(), "{:?}", w.s.got());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac23_b_new_or_disabled_fails_before_the_network() {
    let w = workspace_w().await;
    let disabled = (
        "plugin.disabled".to_owned(),
        args(&[("plugin", "auth-const")]),
    );

    // AC-23.b: installed but `new` → `plugin.disabled {plugin:"auth-const"}`.
    let path = w.m.wasm("auth_const", "auth_const", &[]);
    w.engine().plugin_install(path, false).await.unwrap();
    assert_eq!(fail(send_get_me(&w).await), disabled);

    // AC-23.b: `disabled` → the same code.
    w.engine().plugin_approve("auth-const", ALL).await.unwrap();
    w.engine()
        .plugin_set_enabled("auth-const", false)
        .await
        .unwrap();
    assert_eq!(fail(send_get_me(&w).await), disabled);

    // AC-23.b: S received 0 requests.
    assert!(w.s.got().is_empty(), "{:?}", w.s.got());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac23_c_auth_type_gone_after_replace() {
    let w = workspace_w().await;
    w.m.install("auth_const", "auth_const", &[]).await;
    // The `auth_const` manifest with its auth type renamed to `token2`.
    let manifest = json!({
        "schema": "sendrook.plugin/1",
        "abi": 1,
        "id": "auth-const",
        "name": "Const Auth",
        "version": "1.0.0",
        "description": "Adds a constant header.",
        "provides": {"auth": [{
            "type": "token2",
            "label": "Const Token",
            "fields": [
                {"key": "user", "label": "User"},
                {"key": "key", "label": "Key", "secret": true}
            ]
        }]},
        "permissions": {}
    });
    let dir = w.m.folder("token2", &manifest, "auth_const", &[]);
    w.engine().plugin_install(dir, true).await.unwrap();

    // AC-23.c: `plugin.auth_type_missing {plugin:"auth-const", auth_type:"token"}`.
    assert_eq!(
        fail(send_get_me(&w).await),
        (
            "plugin.auth_type_missing".to_owned(),
            args(&[("plugin", "auth-const"), ("auth_type", "token")])
        )
    );
    assert!(w.s.got().is_empty(), "{:?}", w.s.got());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac23_d_open_and_save_without_the_plugin_keeps_the_file() {
    let w = workspace_w().await;
    let path = w.root.join(W::GET_ME_FILE);
    let before = fs::read(&path).unwrap();

    let w = restarted(w).await;
    w.engine().save_request(w.get_me).await.unwrap();

    // AC-23.d: `get-me.req.yaml` unchanged byte-for-byte.
    assert_eq!(fs::read(&path).unwrap(), before);
    // AC-23.d: `fields` kept.
    match w.engine().request(w.get_me).await.unwrap().request.auth {
        Auth::Plugin(PluginAuth { fields, .. }) => {
            assert_eq!(fields, args(&[("user", "{{user}}"), ("key", "k-secret-1")]))
        }
        other => panic!("auth {other:?}"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac23_e_store_folder_gone_at_restart_is_not_installed() {
    let w = workspace_w().await;
    w.m.install("auth_const", "auth_const", &[]).await;
    fs::remove_dir_all(w.m.store().join("auth-const")).unwrap();
    let w = restarted(w).await;

    // AC-23.e: `plugin.not_installed {plugin:"auth-const"}`.
    assert_eq!(
        fail(send_get_me(&w).await),
        (
            "plugin.not_installed".to_owned(),
            args(&[("plugin", "auth-const")])
        )
    );
    // AC-23.e: S received 0 requests.
    assert!(w.s.got().is_empty(), "{:?}", w.s.got());
}
