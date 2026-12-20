//! Dependencies (`{{response("Login")…}}`) run their own scripts through the same
//! pipeline, keep their tests and logs to themselves and let script errors through;
//! an imported Postman collection in a denied workspace sends without its scripts.
//!
//! | Clause | Test |
//! |---|---|
//! | AC-13.a | `dependency_tests_stay_out_of_the_parent_result` |
//! | AC-13.b | `dependency_logs_go_to_its_own_console_entry` |
//! | AC-13.c | `dependency_pre_request_error_passes_through_unwrapped` |
//! | AC-13.d | `cached_dependency_is_neither_sent_nor_run_again` |
//! | AC-27.c | `denied_import_sends_without_its_scripts` |

use crate::scripts_support;

use std::fs;

use scripts_support::*;
use sendrook_model::{TrustDecision, UntrustedScripts};

#[tokio::test]
async fn dependency_tests_stay_out_of_the_parent_result() {
    let t = trusted().await;
    let d = t.ok(t.ids.me).await;
    assert_eq!(d.response.status, 200);
    assert_eq!(verdicts(&d.tests), pass(&["collection ok", "me ok"]));
    assert_eq!(t.server.count_path("/login"), 1);
    let v = view(&t, t.ids.me).await;
    assert_eq!(verdicts(&v.tests), pass(&["collection ok", "me ok"]));
}

#[tokio::test]
async fn dependency_logs_go_to_its_own_console_entry() {
    let t = trusted().await;
    let d = t.ok(t.ids.me).await;
    assert_eq!(
        log_texts(&console_of(&t.engine, t.ids.login).script_logs),
        ["login done"]
    );
    assert!(console_of(&t.engine, t.ids.me).script_logs.is_empty());
    assert!(d.script_logs.is_empty(), "{:?}", d.script_logs);
}

#[tokio::test]
async fn dependency_pre_request_error_passes_through_unwrapped() {
    let t = team_with(TeamOptions::default(), |ws, ids| {
        edit_req(ws, ids.login, |r| r.scripts.pre_request = BROKEN_PRE.into());
    })
    .await;
    t.trust().await;
    let (code, args) = script_err(t.send(t.ids.me).await);
    assert_eq!(code, "script.error");
    assert_eq!(
        args.get("location").map(String::as_str),
        Some("Team API / Login")
    );
    assert_eq!(args.get("phase").map(String::as_str), Some("prerequest"));
    assert_eq!(args.get("message").map(String::as_str), Some("Error: boom"));
    assert_eq!(t.server.count_path("/login"), 0);
    assert_eq!(t.server.count_path("/me"), 0);
}

#[tokio::test]
async fn cached_dependency_is_neither_sent_nor_run_again() {
    let t = trusted().await;
    t.ok(t.ids.login).await;
    let d = t.ok(t.ids.me).await;
    assert_eq!(verdicts(&d.tests), pass(&["collection ok", "me ok"]));
    assert_eq!(t.server.count_path("/login"), 1);
    let runs = console(&t.engine)
        .iter()
        .filter(|e| log_texts(&e.script_logs).contains(&"login done".to_string()))
        .count();
    assert_eq!(runs, 1);
}

#[tokio::test]
async fn denied_import_sends_without_its_scripts() {
    let t = team().await;
    import_all(
        &t.engine,
        OLD_POSTMAN.as_bytes(),
        "old.postman_collection.json",
    )
    .await;
    let get = saved_request(&t, "Get");
    t.engine
        .set_workspace_trust(TrustDecision::Deny)
        .await
        .unwrap();
    let d = done(t.send_mode(get, UntrustedScripts::Ask).await.unwrap());
    assert_eq!(d.response.status, 200);
    assert!(d.tests.is_empty());
    assert_eq!(
        with_code(&d.warnings, "script.skipped_untrusted").len(),
        1,
        "{:?}",
        d.warnings
    );
    assert!(!t.dev_values().await.contains_key("seen"));
    assert!(
        !fs::read_to_string(t.root().join(".sendrook/local.yaml"))
            .unwrap_or_default()
            .contains("seen")
    );
}
