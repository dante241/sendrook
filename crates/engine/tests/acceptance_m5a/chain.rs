//! Dependencies (`{{response("Login")…}}`) run their own scripts in the same pipeline;
//! their tests stay out of the parent's result (AC-13).

use crate::support::*;

#[tokio::test]
async fn ac13_a_dependency_tests_not_in_parent_result() {
    let t = trusted().await;
    let d = t.ok(t.ids.me).await;
    assert_eq!(verdicts(&d.tests), pass(&["collection ok", "me ok"]));
}

#[tokio::test]
async fn ac13_b_dependency_logs_on_its_own_console_entry() {
    let t = trusted().await;
    t.ok(t.ids.me).await;
    assert_eq!(
        log_texts(&console_of(&t.engine, t.ids.login).script_logs),
        ["login done"]
    );
    assert!(console_of(&t.engine, t.ids.me).script_logs.is_empty());
}

#[tokio::test]
async fn ac13_c_dependency_pre_request_error_passes_through() {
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
    assert_eq!(t.server.count_path("/me"), 0);
}

#[tokio::test]
async fn ac13_d_cached_dependency_is_not_sent_or_run_again() {
    let t = trusted().await;
    t.ok(t.ids.login).await;
    t.ok(t.ids.me).await;
    assert_eq!(t.server.count_path("/login"), 1);
    let runs = console(&t.engine)
        .iter()
        .filter(|e| log_texts(&e.script_logs).contains(&"login done".to_string()))
        .count();
    assert_eq!(runs, 1);
}
