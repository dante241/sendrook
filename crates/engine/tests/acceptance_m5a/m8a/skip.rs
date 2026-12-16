//! AC-16.c–f: `Engine::send` refuses Socket.IO and subscriptions; runner, load and monitor
//! skip them; GraphQL queries still go over HTTP.

use sendrook_engine::{CancellationToken, ExecutionResult, mpsc};
use sendrook_load::LoadEngine as _;
use sendrook_model::{
    Diagnostic, Id, LoadConfig, LoadOptions, LoadThresholds, Monitor, RequestEdit, RunOptions,
    RunReport, RunTarget, Schedule, SendContext,
};
use sendrook_monitor::MonitorEngine;

use super::support::*;

fn run_options() -> RunOptions {
    RunOptions {
        context: SendContext::default(),
        iterations: None,
        data: None,
        delay_ms: 0,
        stop_on_failure: false,
        folders: vec![],
        requests: None,
    }
}

fn diagnostics(report: &RunReport) -> Vec<Diagnostic> {
    let mut out: Vec<Diagnostic> = report.error.iter().cloned().collect();
    for it in &report.iterations {
        for item in &it.items {
            out.extend(item.warnings.iter().cloned());
            out.extend(item.error.iter().cloned());
        }
    }
    out
}

fn skipped_kinds(list: &[Diagnostic]) -> Vec<String> {
    let mut kinds: Vec<String> = with_code(list, "run.kind_skipped")
        .iter()
        .map(|d| d.args.get("kind").cloned().unwrap_or_default())
        .collect();
    kinds.sort();
    kinds
}

fn five_kinds() -> Vec<String> {
    let mut want = vec!["graphql_subscription".to_string(); 3];
    want.extend(vec!["socketio".to_string(); 2]);
    want
}

async fn send(fx: &Dialects, id: Id) -> Result<ExecutionResult, sendrook_engine::EngineError> {
    fx.engine
        .execute(id, SendContext::default(), CancellationToken::new())
        .await
}

fn no_connection(fx: &Dialects) {
    assert!(fx.gql.handshakes().is_empty(), "{:?}", fx.gql.handshakes());
    assert!(fx.sio.handshakes().is_empty(), "{:?}", fx.sio.handshakes());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac16_c_send_refuses_subscription_query_goes_over_http() {
    let fx = dialects().await;
    let (code, args) = err_of(send(&fx, fx.ids.prices).await);
    assert_eq!(code, "send.kind_unsupported");
    assert_eq!(arg(&args, "kind"), Some("graphql_subscription"));
    let (code, args) = err_of(send(&fx, fx.ids.sio).await);
    assert_eq!(code, "send.kind_unsupported");
    assert_eq!(arg(&args, "kind"), Some("socketio"));
    no_connection(&fx);

    let srv = crate::support::fixture_server();
    fx.edit(
        fx.ids.prices,
        RequestEdit::Url(format!("{}/echo", srv.base)),
    )
    .await;
    fx.set_query(
        fx.ids.prices,
        "query Q { a }\nsubscription S { b }",
        Some("Q"),
        "",
    )
    .await;
    let r = send(&fx, fx.ids.prices).await;
    assert!(r.is_ok(), "{:?}", r.err().map(|e| e.code()));
    let hits = crate::support::hits_on(&srv, "/echo");
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].method, "POST");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac16_d_runner_skips_the_five_realtime_requests() {
    let fx = dialects().await;
    let (tx, mut rx) = mpsc::channel(64);
    tokio::spawn(async move { while rx.recv().await.is_some() {} });
    let report = fx
        .engine
        .run_collection(
            RunTarget::Item(fx.ids.realtime),
            run_options(),
            tx,
            CancellationToken::new(),
        )
        .await
        .unwrap();
    assert_eq!(skipped_kinds(&diagnostics(&report)), five_kinds());
    assert_eq!(report.totals.skipped, 5);
    assert_eq!(report.totals.failed, 0);
    no_connection(&fx);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac16_e_load_and_monitor_skip_without_connecting() {
    let fx = dialects().await;
    let plan = fx
        .engine
        .load_plan(
            RunTarget::Item(fx.ids.realtime),
            &LoadOptions {
                config: LoadConfig {
                    vus: 1,
                    rps: None,
                    duration_ms: 1000,
                    ramp_up_ms: 0,
                    no_limits: false,
                },
                thresholds: LoadThresholds::default(),
                folders: vec![],
                context: SendContext::default(),
            },
        )
        .await
        .unwrap_or_else(|e| panic!("load plan failed: {} {:?}", e.code(), e.args()));
    assert!(plan.requests.is_empty(), "{:?}", plan.requests);
    assert_eq!(skipped_kinds(&plan.warnings), five_kinds());

    let monitor = Monitor {
        id: Id::new(),
        workspace_id: fx.model.id,
        root: fx.root.to_string_lossy().into_owned(),
        name: "Realtime".into(),
        target: RunTarget::Item(fx.ids.realtime),
        target_path: "realtime".into(),
        environment: Some("Local".into()),
        schedule: Schedule::Interval { minutes: 15 },
        notify: false,
        enabled: true,
        mute_until_ms: None,
    };
    let _ = fx.engine.run_monitor(&monitor, 0).await;
    no_connection(&fx);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac16_f_empty_or_ambiguous_document_goes_over_http() {
    let fx = dialects().await;
    let srv = crate::support::fixture_server();
    fx.edit(
        fx.ids.prices,
        RequestEdit::Url(format!("{}/echo", srv.base)),
    )
    .await;
    for (query, name) in [("", None), ("query Q { a }\nsubscription S { b }", None)] {
        fx.set_query(fx.ids.prices, query, name, "").await;
        let r = send(&fx, fx.ids.prices).await;
        assert!(r.is_ok(), "{query:?}: {:?}", r.err().map(|e| e.code()));
    }
    let hits = crate::support::hits_on(&srv, "/echo");
    assert_eq!(hits.len(), 2);
    assert!(hits.iter().all(|h| h.method == "POST"));
    assert!(fx.gql.handshakes().is_empty());
}
