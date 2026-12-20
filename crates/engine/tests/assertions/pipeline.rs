//! Assertions in the send pipeline: order and owner, every send path, trust, chains,
//! variables, masking and drafts.

use sendrook_engine::CancellationToken;
use sendrook_model::AssertOp::Eq;
use sendrook_model::{
    EnvironmentSelection, HistoryQuery, Item, RequestEdit, RunData, RunOptions, SendContext,
    TestResult, TestSource, UntrustedScripts,
};

use crate::assertions::support::*;

fn assertion_names(tests: &[TestResult]) -> Vec<&str> {
    tests
        .iter()
        .filter(|t| t.source == TestSource::Assertion)
        .map(|t| t.name.as_str())
        .collect()
}

#[tokio::test]
async fn ac05_e_run_items_mask_secret_and_cookie_in_reason_args() {
    let (t, secret, cookie, _server) = masking_lab().await;
    let options = RunOptions {
        context: SendContext {
            environment: EnvironmentSelection::Id(t.ids.dev),
            ..SendContext::default()
        },
        ..RunOptions::default()
    };
    let mut tests = Vec::new();
    for id in [secret, cookie] {
        let report = run_item(&t, id, options.clone()).await;
        tests.extend(report.iterations[0].items[0].tests.clone());
    }
    assert_masked(&tests);
}

#[tokio::test]
async fn ac04_a_rows_follow_script_tests_in_row_order() {
    let rows = vec![status(Eq, "200"), header("X-Trace", Eq, "abc")];
    let tests = send_check("/json", rows, post(r#"pm.test("s", () => {});"#)).await;
    assert_eq!(
        verdicts(&tests),
        pass(&["s", "Status == 200", "Header X-Trace == abc"])
    );
    let sources: Vec<TestSource> = tests.iter().map(|t| t.source).collect();
    use TestSource::{Assertion, Script};
    assert_eq!(sources, [Script, Assertion, Assertion]);
    // Rows carry the owner the request's own script test has.
    for t in &tests[1..] {
        assert_eq!(t.owner, tests[0].owner, "{t:?}");
    }
}

#[tokio::test]
async fn ac04_b_results_reach_view_history_and_run() {
    let rows = vec![status(Eq, "200"), status(Eq, "201")];
    let (t, id, _server) = lab_check("/status/200", rows).await;
    let names = ["Status == 200", "Status == 201"];
    // The tab path: `send_for_tab` is the public entry over `Engine::run` the GUI tab uses.
    let view = t
        .engine
        .send_for_tab(
            "tab-1",
            id,
            SendContext::default(),
            CancellationToken::new(),
        )
        .await
        .unwrap()
        .expect("a response view");
    assert_eq!(assertion_names(&view.tests), names);
    t.engine.history_idle().await;
    let page = t
        .engine
        .history_list(HistoryQuery {
            text: None,
            request_id: Some(id),
            before: None,
            limit: 0,
        })
        .await
        .unwrap();
    let entry = t.engine.history_get(page.entries[0].id).await.unwrap();
    assert_eq!(assertion_names(&entry.tests), names);
    let report = run_item(&t, id, RunOptions::default()).await;
    let item = &report.iterations[0].items[0];
    assert_eq!(assertion_names(&item.tests), names);
    assert_eq!((report.totals.tests, report.totals.tests_failed), (2, 1));
}

#[tokio::test]
async fn ac04_c_disabled_row_gives_no_result() {
    let mut off = status(Eq, "500");
    off.enabled = false;
    let tests = results("/status/200", vec![status(Eq, "200"), off]).await;
    assert_eq!(verdicts(&tests), pass(&["Status == 200"]));
}

#[tokio::test]
async fn ac04_d_untrusted_skip_drops_scripts_keeps_rows() {
    let server = checks_server();
    let r = scripted(
        check(
            "Check",
            &format!("{}/json", server.base),
            vec![status(Eq, "200"), header("X-Trace", Eq, "abc")],
        ),
        post(r#"pm.test("s", () => {});"#),
    );
    let id = r.id;
    let t = team_with(TeamOptions::default(), |ws, _| add_lab(ws, vec![r])).await;
    let d = done(t.send_mode(id, UntrustedScripts::Skip).await.unwrap());
    assert!(
        d.warnings
            .iter()
            .any(|w| w.code == "script.skipped_untrusted"),
        "{:?}",
        d.warnings
    );
    assert_eq!(
        verdicts(&d.tests),
        pass(&["Status == 200", "Header X-Trace == abc"])
    );
}

#[tokio::test]
async fn ac04_e_assertions_only_workspace_sends_under_ask() {
    let server = checks_server();
    let r = check(
        "Check",
        &format!("{}/status/200", server.base),
        vec![status(Eq, "200")],
    );
    let id = r.id;
    let ws = workspace(vec![collection("Plain", vec![Item::Request(r)])]);
    let fx = open(&ws, opts(&store())).await;
    let result = fx
        .engine
        .execute(id, ctx(UntrustedScripts::Ask), CancellationToken::new())
        .await
        .expect("no workspace.trust_required");
    assert_eq!(verdicts(&done(result).tests), pass(&["Status == 200"]));
}

#[tokio::test]
async fn ac04_f_dependency_rows_do_not_run() {
    let t = team_with(TeamOptions::default(), |ws, ids| {
        edit_req(ws, ids.login, |r| r.assertions = vec![status(Eq, "500")]);
    })
    .await;
    t.trust().await;
    let me = t.ok(t.ids.me).await;
    assert_eq!(
        hits_on(&t.server, "/login").len(),
        1,
        "Login ran as dependency"
    );
    assert!(assertion_names(&me.tests).is_empty(), "{:?}", me.tests);
    // Control: the row runs when `Login` itself is sent.
    let login = t.ok(t.ids.login).await;
    assert_eq!(
        verdicts(&login.tests).last(),
        Some(&("Status == 500".into(), false))
    );
}

#[tokio::test]
async fn ac05_a_expected_uses_env_and_name_keeps_template() {
    let server = checks_server();
    let r = check(
        "Check",
        &format!("{}/status/200", server.base),
        vec![status(Eq, "{{expected_status}}")],
    );
    let id = r.id;
    let t = team_with(TeamOptions::default(), |ws, _| {
        ws.environments[0]
            .variables
            .push(var("expected_status", "200"));
        add_lab(ws, vec![r]);
    })
    .await;
    t.trust().await;
    let d = t.ok(id).await;
    assert_eq!(verdicts(&d.tests), pass(&["Status == {{expected_status}}"]));
}

#[tokio::test]
async fn ac05_b_runner_data_row_feeds_expected() {
    let rows = vec![status(Eq, "{{expected_status}}")];
    let (t, id, _server) = lab_check("/status/404", rows).await;
    let options = RunOptions {
        data: Some(RunData {
            name: "d.csv".into(),
            rows: vec![map(&[("expected_status", "404")])],
        }),
        ..RunOptions::default()
    };
    let report = run_item(&t, id, options).await;
    let tests = &report.iterations[0].items[0].tests;
    assert_eq!(verdicts(tests), pass(&["Status == {{expected_status}}"]));
}

#[tokio::test]
async fn ac05_c_error_and_args_mask_secret_and_cookie() {
    let (t, secret, cookie, _server) = masking_lab().await;
    let mut tests = t.ok(secret).await.tests;
    tests.extend(t.ok(cookie).await.tests);
    assert_masked(&tests);
}

#[tokio::test]
async fn ac05_c_jar_cookie_echoed_by_the_response_is_masked() {
    let server = checks_server();
    let rows = vec![json("$.cookie", Eq, "x"), header("X-Seen-Cookie", Eq, "x")];
    let r = check("Echo", &format!("{}/echo-cookie", server.base), rows);
    let id = r.id;
    let t = trusted_lab(vec![r]).await;
    set_jar_cookie(&t).await;
    let tests = t.ok(id).await.tests;
    assert_eq!(tests.len(), 2, "{tests:?}");
    assert_jar_masked(&tests);
    let report = run_item(&t, id, RunOptions::default()).await;
    assert_jar_masked(&report.iterations[0].items[0].tests);
}

#[tokio::test]
async fn ac05_d_unsaved_draft_rows_are_used() {
    let (t, id, _server) = lab_check("/status/200", vec![status(Eq, "500")]).await;
    let edit = RequestEdit::Assertions(vec![status(Eq, "200")]);
    t.engine.edit_request(id, edit).await.unwrap();
    assert_eq!(verdicts(&t.ok(id).await.tests), pass(&["Status == 200"]));
}
