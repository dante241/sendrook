//! Assertions in the send pipeline (AC-04.a–f) and their variables, masking and drafts
//! (AC-05.a–e).

use sendrook_engine::CancellationToken;
use sendrook_model::AssertOp::*;
use sendrook_model::{
    HistoryQuery, Item, RequestEdit, RunOptions, SendContext, TestSource, UntrustedScripts,
};

use super::support::*;

fn leaks(text: &str) -> bool {
    text.contains(SECRET) || text.contains("c00kie")
}

#[tokio::test]
async fn ac04_a_script_tests_first_then_rows_in_order_with_the_request_owner() {
    let fx = fixture().await;
    let rows = vec![status(Eq, "200"), header("X-Trace", Eq, "abc")];
    fx.set(fx.ids.scripted, rows).await;
    let tests = fx.send(fx.ids.scripted).await.tests;
    assert_eq!(
        names(&tests),
        ["s", "Status == 200", "Header X-Trace == abc"]
    );
    let sources: Vec<TestSource> = tests.iter().map(|t| t.source).collect();
    assert_eq!(
        sources,
        [
            TestSource::Script,
            TestSource::Assertion,
            TestSource::Assertion
        ]
    );
    assert!(!tests[0].owner.is_empty());
    assert_eq!(tests[1].owner, tests[0].owner);
    assert_eq!(tests[2].owner, tests[0].owner);
}

#[tokio::test]
async fn ac04_b_results_reach_view_history_and_run_report() {
    let fx = fixture().await;
    fx.set(fx.ids.get_json, vec![status(Eq, "200"), status(Eq, "500")])
        .await;
    let view = fx
        .engine
        .send_for_tab(
            "tab-1",
            fx.ids.get_json,
            SendContext::default(),
            CancellationToken::new(),
        )
        .await
        .unwrap()
        .expect("a response view");
    assert_eq!(asserted(&view.tests).len(), 2);

    fx.engine.history_idle().await;
    let page = fx
        .engine
        .history_list(HistoryQuery {
            text: None,
            request_id: Some(fx.ids.get_json),
            before: None,
            limit: 0,
        })
        .await
        .unwrap();
    let entry = fx
        .engine
        .history_get(page.entries.first().expect("a history entry").id)
        .await
        .unwrap();
    assert_eq!(
        names(&asserted(&entry.tests)),
        ["Status == 200", "Status == 500"]
    );

    let report = fx
        .report(item(fx.ids.get_json), RunOptions::default())
        .await;
    let it = &report.iterations[0].items[0];
    assert_eq!(asserted(&it.tests).len(), 2);
    assert_eq!(report.totals.tests, 2);
    assert_eq!(report.totals.tests_passed, 1);
    assert_eq!(report.totals.tests_failed, 1);
}

#[tokio::test]
async fn ac04_c_disabled_row_gives_no_result() {
    let fx = fixture().await;
    let mut off = status(Eq, "500");
    off.enabled = false;
    let all = fx
        .checks(fx.ids.get_json, vec![off, status(Eq, "200")])
        .await;
    assert_eq!(names(&all), ["Status == 200"]);
}

#[tokio::test]
async fn ac04_d_untrusted_copy_with_skip_still_runs_rows() {
    let fx = fixture().await;
    fx.set(
        fx.ids.scripted,
        vec![status(Eq, "200"), header("X-Count", Eq, "7")],
    )
    .await;
    let _copy = fx.open_copy().await;
    let done = fx
        .send_ctx(fx.ids.scripted, in_mode(UntrustedScripts::Skip))
        .await;
    assert!(
        codes(&done.warnings).contains(&"script.skipped_untrusted".to_string()),
        "{:?}",
        done.warnings
    );
    assert!(done.tests.iter().all(|t| t.source == TestSource::Assertion));
    assert_eq!(asserted(&done.tests).len(), 2);
}

#[tokio::test]
async fn ac04_e_assertions_alone_never_ask_for_trust() {
    let fx = fixture_with(|ws, ids| {
        let scripted = ids.scripted;
        ws.collections[0]
            .items
            .retain(|i| !matches!(i, Item::Request(r) if r.id == scripted));
    })
    .await;
    fx.set(fx.ids.get_json, vec![status(Eq, "200")]).await;
    let _copy = fx.open_copy().await;
    let done = fx
        .send_ctx(fx.ids.get_json, in_mode(UntrustedScripts::Ask))
        .await;
    assert_eq!(asserted(&done.tests).len(), 1);
    assert!(done.tests[0].passed);
}

#[tokio::test]
async fn ac04_f_dependency_rows_do_not_run() {
    let fx = fixture().await;
    fx.set(fx.ids.login, vec![status(Eq, "500")]).await;
    fx.set(fx.ids.me, vec![status(Eq, "200")]).await;
    let done = fx.send(fx.ids.me).await;
    assert_eq!(
        fx.server.count_path("/login"),
        1,
        "Login ran as a dependency"
    );
    assert_eq!(names(&done.tests), ["Status == 200"]);
}

#[tokio::test]
async fn ac05_a_expected_is_interpolated_name_keeps_the_template() {
    let fx = fixture().await;
    let all = fx
        .checks(fx.ids.get_json, vec![status(Eq, "{{expected_status}}")])
        .await;
    passes(&all[0]);
    assert_eq!(all[0].name, "Status == {{expected_status}}");
}

#[tokio::test]
async fn ac05_b_data_row_variables_reach_expected() {
    let fx = fixture().await;
    fx.set(fx.ids.status, vec![status(Eq, "{{expected_status}}")])
        .await;
    let options = RunOptions {
        data: Some(fx.data_csv()),
        ..RunOptions::default()
    };
    let report = fx.report(item(fx.ids.status), options).await;
    assert_eq!(report.iterations.len(), 2);
    assert_eq!(fx.server.paths(), ["/status/404", "/status/200"]);
    for it in &report.iterations {
        let tests = asserted(&it.items[0].tests);
        assert_eq!(tests.len(), 1);
        passes(&tests[0]);
    }
}

#[tokio::test]
async fn ac05_c_secret_and_set_cookie_values_are_masked() {
    let fx = fixture().await;
    let rows = vec![
        header("X-Token", Eq, "{{token}}"),
        header("X-Trace", Eq, "{{token}}"),
    ];
    let all = fx.checks(fx.ids.get_json, rows).await;
    fails_with(&all[0], "assert.header_missing");
    fails_with(&all[1], "assert.mismatch");
    assert_eq!(reason_arg(&all[1], "expected"), "***");
    let cookie = fx
        .checks(fx.ids.login, vec![header("Set-Cookie", Eq, "nope")])
        .await;
    fails_with(&cookie[0], "assert.mismatch");
    for t in all.iter().chain(&cookie) {
        let text = format!("{:?} {:?}", t.error, t.reason);
        assert!(!leaks(&text), "{text}");
    }
    assert!(reason_arg(&cookie[0], "actual").contains("***"));
}

#[tokio::test]
async fn ac05_d_the_draft_rows_are_used() {
    let fx = fixture().await;
    fx.set(fx.ids.get_json, vec![status(Eq, "500")]).await;
    fx.edit(
        fx.ids.get_json,
        RequestEdit::Assertions(vec![status(Eq, "200")]),
    )
    .await;
    let all = asserted(&fx.send(fx.ids.get_json).await.tests);
    assert_eq!(names(&all), ["Status == 200"]);
    passes(&all[0]);
}

#[tokio::test]
async fn ac05_e_run_items_and_send_json_mask_reasons() {
    let fx = fixture().await;
    fx.set(fx.ids.get_json, vec![header("X-Trace", Eq, "{{token}}")])
        .await;
    fx.set(fx.ids.login, vec![header("Set-Cookie", Eq, "nope")])
        .await;
    let options = RunOptions {
        requests: Some(vec![fx.ids.get_json, fx.ids.login]),
        ..RunOptions::default()
    };
    let report = fx.report(item(fx.ids.shop), options).await;
    for it in &report.iterations[0].items {
        assert_eq!(asserted(&it.tests).len(), 1, "{}", it.name);
        let text = serde_json::to_string(&it.tests).unwrap();
        assert!(!leaks(&text), "{text}");
    }
    for id in [fx.ids.get_json, fx.ids.login] {
        let doc = fx
            .engine
            .send_json(id, SendContext::default(), CancellationToken::new())
            .await
            .unwrap();
        let tests = doc["tests"].to_string();
        assert!(tests.contains("assert.mismatch"), "{tests}");
        assert!(!leaks(&tests), "{tests}");
    }
}
