//! Iterations a run keeps and their `IterationDone` events (AC-14.a–d), `run_plan`,
//! `run_preflight` and `write_run_report` (AC-15.a–f), and run reports written without
//! secrets (AC-25.c).

use std::collections::BTreeSet;
use std::fs;

use sendrook_engine::EngineError;
use sendrook_engine::i18n::Translator;
use sendrook_engine::report::{run_json, run_junit, write_run_report};
use sendrook_model::AssertOp::*;
use sendrook_model::{
    Id, KeyValue, ReportKind, RequestEdit, RunData, RunEvent, RunOptions, RunReport, RunTarget,
    SendContext, UntrustedScripts,
};

use super::support::*;

fn done_set(events: &[RunEvent]) -> BTreeSet<u32> {
    events
        .iter()
        .filter_map(|e| match e {
            RunEvent::IterationDone { iteration } => Some(*iteration),
            _ => None,
        })
        .collect()
}

fn index_set(report: &RunReport) -> BTreeSet<u32> {
    report.iterations.iter().map(|i| i.index).collect()
}

fn codes_data(codes: &[&str]) -> RunData {
    RunData {
        name: "codes.csv".into(),
        rows: codes.iter().map(|c| vars(&[("code", c)])).collect(),
    }
}

fn bail_on(codes: &[&str]) -> RunOptions {
    RunOptions {
        data: Some(codes_data(codes)),
        stop_on_failure: true,
        ..RunOptions::default()
    }
}

#[tokio::test]
async fn ac14_a_bail_in_iteration_2_keeps_two_iterations() {
    let fx = fixture().await;
    fx.set(fx.ids.status, vec![status(Eq, "200")]).await;
    let (r, events) = fx
        .run(item(fx.ids.status), bail_on(&["200", "404", "200"]))
        .await;
    let report = r.unwrap();
    assert!(report.stopped);
    assert_eq!(report.iterations.len(), 2);
    let tail: Vec<&RunEvent> = events
        .iter()
        .filter(|e| {
            matches!(
                e,
                RunEvent::IterationDone { .. } | RunEvent::Finished { .. }
            )
        })
        .collect();
    assert!(
        matches!(tail[0], RunEvent::IterationDone { iteration: 0 }),
        "{tail:?}"
    );
    assert!(
        matches!(tail[1], RunEvent::IterationDone { iteration: 1 }),
        "{tail:?}"
    );
    assert!(matches!(tail[2], RunEvent::Finished { .. }), "{tail:?}");
    assert_eq!(tail.len(), 3);
}

#[tokio::test]
async fn ac14_b_cancel_in_the_delay_before_an_iteration_drops_it() {
    let fx = fixture().await;
    let options = RunOptions {
        iterations: Some(2),
        delay_ms: 5000,
        ..RunOptions::default()
    };
    let first_done = |e: &RunEvent| matches!(e, RunEvent::RequestDone { .. });
    let (r, events) = fx
        .run_until(item(fx.ids.get_json), options, first_done, None)
        .await;
    let report = r.unwrap();
    assert!(report.cancelled);
    assert_eq!(report.iterations.len(), 1);
    assert_eq!(done_set(&events), BTreeSet::from([0]));
}

#[tokio::test]
async fn ac14_c_iteration_done_matches_report_iterations() {
    let fx = fixture().await;
    fx.set(fx.ids.status, vec![status(Eq, "200")]).await;
    let mut cases = vec![];
    let all = RunOptions {
        iterations: Some(2),
        ..RunOptions::default()
    };
    cases.push(fx.run(item(fx.ids.get_json), all.clone()).await);
    cases.push(
        fx.run(item(fx.ids.status), bail_on(&["200", "404", "200"]))
            .await,
    );
    let slow_started = |e: &RunEvent| matches!(e, RunEvent::RequestStarted { .. });
    cases.push(
        fx.run_until(item(fx.ids.slow), all.clone(), slow_started, Some("/slow"))
            .await,
    );
    fx.edit(fx.ids.text, RequestEdit::Url("http://127.0.0.1:1/".into()))
        .await;
    let error = RunOptions {
        stop_on_failure: true,
        ..all
    };
    cases.push(fx.run(item(fx.ids.text), error).await);
    for (r, events) in cases {
        let report = r.unwrap();
        assert_eq!(done_set(&events), index_set(&report), "{report:?}");
        assert!(matches!(events.last(), Some(RunEvent::Finished { .. })));
    }
}

#[tokio::test]
async fn ac14_d_empty_target_still_has_an_iteration() {
    let fx = fixture().await;
    let (r, events) = fx.run(item(fx.ids.orders), RunOptions::default()).await;
    let report = r.unwrap();
    assert_eq!(report.iterations.len(), 1);
    assert!(report.iterations[0].items.is_empty());
    assert!(!report.stopped && !report.cancelled);
    assert_eq!(done_set(&events), BTreeSet::from([0]));
}

#[tokio::test]
async fn ac15_a_plan_of_the_workspace_is_tree_order_with_drafts() {
    let fx = fixture().await;
    fx.edit(fx.ids.get_json, RequestEdit::Method("POST".into()))
        .await;
    let plan = fx.engine.run_plan(RunTarget::Workspace).await.unwrap();
    let got: Vec<&str> = plan.items.iter().map(|i| i.name.as_str()).collect();
    assert_eq!(got, SHOP_REQUESTS);
    let first = &plan.items[0];
    assert_eq!(first.id, fx.ids.get_json);
    assert_eq!(first.path, "Shop / Get json");
    assert_eq!(first.method, "POST");
    assert_eq!(plan.items[1].method, "GET");
}

#[tokio::test]
async fn ac15_b_empty_folder_single_request_unknown_id() {
    let fx = fixture().await;
    let empty = fx.engine.run_plan(item(fx.ids.orders)).await.unwrap();
    assert!(empty.items.is_empty());
    let one = fx.engine.run_plan(item(fx.ids.slow)).await.unwrap();
    assert_eq!(one.items.len(), 1);
    assert_eq!(one.items[0].id, fx.ids.slow);
    let e = fx.engine.run_plan(item(Id::new())).await.unwrap_err();
    assert_eq!(e.code(), "engine.not_found");
}

async fn small_report(fx: &Fx) -> RunReport {
    fx.set(fx.ids.get_json, vec![status(Eq, "200"), status(Eq, "500")])
        .await;
    fx.report(item(fx.ids.get_json), RunOptions::default())
        .await
}

#[tokio::test]
async fn ac15_c_write_run_report_writes_junit_and_json_creating_folders() {
    let fx = fixture().await;
    let report = small_report(&fx).await;
    let xml = fx.tmp.path().join("out/a/b/report.xml");
    let en = Translator::new("en");
    write_run_report(&report, ReportKind::Junit, &xml, &en).unwrap();
    assert_eq!(fs::read_to_string(&xml).unwrap(), run_junit(&report));
    let json_path = fx.tmp.path().join("out/c/report.json");
    write_run_report(&report, ReportKind::Json, &json_path, &en).unwrap();
    let doc: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&json_path).unwrap()).unwrap();
    assert_eq!(doc, run_json(&report));
}

#[tokio::test]
async fn ac15_d_unwritable_report_is_run_report_write() {
    let fx = fixture().await;
    let report = small_report(&fx).await;
    let file = fx.tmp.path().join("a-file");
    fs::write(&file, "x").unwrap();
    let target = file.join("r.json");
    let e =
        write_run_report(&report, ReportKind::Json, &target, &Translator::new("en")).unwrap_err();
    assert_eq!(e.code(), "run.report_write");
    let args = e.args();
    assert!(
        args.contains_key("path") && args.contains_key("message"),
        "{args:?}"
    );
}

#[tokio::test]
async fn ac15_e_target_path_is_the_target_on_disk() {
    let fx = fixture().await;
    let path = |t: RunTarget| {
        let engine = &fx.engine;
        async move { engine.run_plan(t).await.unwrap().target_path }
    };
    assert_eq!(path(RunTarget::Workspace).await, ".");
    assert_eq!(path(item(fx.ids.shop)).await, "collections/shop");
    assert_eq!(path(item(fx.ids.orders)).await, "collections/shop/orders");
    let request = path(item(fx.ids.get_json)).await;
    assert!(
        request.starts_with("collections/shop/") && request.ends_with(".req.yaml"),
        "{request}"
    );
    assert_eq!(
        fx.root.join(&request),
        find_req_file(&fx.root, "Get json").unwrap()
    );
}

fn ask(requests: Vec<Id>) -> RunOptions {
    RunOptions {
        context: in_mode(UntrustedScripts::Ask),
        requests: Some(requests),
        ..RunOptions::default()
    }
}

fn prompt_keys(e: &EngineError) -> Vec<String> {
    match e {
        EngineError::PromptRequired(fields) => fields.iter().map(|f| f.key.clone()).collect(),
        other => panic!("expected template.prompt_required, got {other:?}"),
    }
}

#[tokio::test]
async fn ac15_f_preflight_reports_prompts_then_trust_and_sends_nothing() {
    let fx =
        fixture_with(|ws, ids| edit_req(ws, ids.login, |r| r.scripts = post(SCRIPTED_POST))).await;
    let shop = item(fx.ids.shop);
    let e = fx
        .engine
        .run_preflight(&shop, &ask(vec![fx.ids.prompted, fx.ids.get_json]))
        .await
        .unwrap_err();
    assert_eq!(e.code(), "template.prompt_required");
    assert_eq!(prompt_keys(&e), ["order_id"]);

    let _copy = fx.open_copy().await;
    for requests in [vec![fx.ids.scripted], vec![fx.ids.me]] {
        let e = fx
            .engine
            .run_preflight(&shop, &ask(requests))
            .await
            .unwrap_err();
        assert_eq!(e.code(), "workspace.trust_required");
    }
    let e = fx
        .engine
        .run_preflight(&shop, &ask(vec![fx.ids.scripted, fx.ids.prompted]))
        .await
        .unwrap_err();
    assert_eq!(e.code(), "template.prompt_required", "prompts come first");
    assert_eq!(fx.server.count(), 0);

    // `run_collection` itself still reports the prompt on the item.
    let options = RunOptions {
        context: SendContext::default(),
        ..ask(vec![fx.ids.prompted])
    };
    fx.engine
        .set_workspace_trust(sendrook_model::TrustDecision::Trust)
        .await
        .unwrap();
    let report = fx.report(shop, options).await;
    let it = &report.iterations[0].items[0];
    assert_eq!(
        it.error.as_ref().map(|d| d.code.as_str()),
        Some("template.prompt_required")
    );
}

#[tokio::test]
async fn ac25_c_written_reports_hold_no_secret() {
    let fx = fixture().await;
    fx.edit(
        fx.ids.get_json,
        RequestEdit::Headers(vec![KeyValue::new("X-Token", "{{token}}")]),
    )
    .await;
    let report = small_report(&fx).await;
    for (kind, name) in [(ReportKind::Junit, "r.xml"), (ReportKind::Json, "r.json")] {
        let path = fx.tmp.path().join(name);
        write_run_report(&report, kind, &path, &Translator::new("en")).unwrap();
        assert!(
            !fs::read_to_string(&path).unwrap().contains(SECRET),
            "{name}"
        );
    }
}
