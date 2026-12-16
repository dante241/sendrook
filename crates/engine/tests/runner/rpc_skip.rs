//! Runs, load tests and monitors skip every gRPC and MCP request of collection `RPC`
//! (`rpc-api`, 5 gRPC + 4 MCP requests) with one `run.kind_skipped {kind}` each, count
//! them in `skipped` and send nothing: no gRPC call, no MCP HTTP request, no stdio
//! server spawned (the stdio requests point at a probe script that records its start).

use sendrook_engine::{CancellationToken, mpsc};
use sendrook_load::LoadEngine as _;
use sendrook_model::{
    Diagnostic, Id, LoadConfig, LoadOptions, LoadThresholds, Monitor, RunOptions, RunRecordReport,
    RunReport, RunTarget, Schedule,
};
use sendrook_monitor::MonitorEngine;

use crate::grpc_services::rpc_fx::*;
use crate::support::ops::now_ms;

/// `rpc-api` whose two stdio requests start the probe instead of the server.
async fn fixture() -> (Rpc, Probe) {
    let probe = probe();
    let fx = rpc_with(|ws, ids| {
        set_command(ws, ids.local_tools, &probe.command("--era legacy"));
        set_command(ws, ids.modern_tools, &probe.command("--era modern"));
    })
    .await;
    (fx, probe)
}

/// Nothing left the engine: no gRPC call, no MCP HTTP request, no stdio spawn.
fn assert_nothing_sent(fx: &Rpc, probe: &Probe) {
    assert!(fx.grpc.calls().is_empty(), "a gRPC call was sent");
    assert!(fx.mcp.requests().is_empty(), "an MCP HTTP request was sent");
    assert!(!probe.ran(), "a stdio MCP server was spawned");
}

/// Every diagnostic of a run report: the run error and each item's warnings and error.
fn diagnostics(report: &RunReport) -> Vec<Diagnostic> {
    let mut out: Vec<Diagnostic> = report.error.iter().cloned().collect();
    for item in report.iterations.iter().flat_map(|i| &i.items) {
        out.extend(item.warnings.iter().cloned());
        out.extend(item.error.iter().cloned());
    }
    out
}

/// `kind` of each `run.kind_skipped`, sorted.
fn skipped_kinds(list: &[Diagnostic]) -> Vec<String> {
    let mut kinds: Vec<String> = (with_code(list, "run.kind_skipped").into_iter())
        .map(|d| d.args.get("kind").cloned().unwrap_or_default())
        .collect();
    kinds.sort();
    kinds
}

/// Five `grpc` and four `mcp`: the requests of collection `RPC`.
fn nine_kinds() -> Vec<String> {
    let mut want = vec!["grpc".to_string(); 5];
    want.extend(vec!["mcp".to_string(); 4]);
    want
}

async fn run(fx: &Rpc, target: Id) -> RunReport {
    let (tx, mut rx) = mpsc::channel(64);
    tokio::spawn(async move { while rx.recv().await.is_some() {} });
    (fx.engine)
        .run_collection(
            RunTarget::Item(target),
            RunOptions::default(),
            tx,
            CancellationToken::new(),
        )
        .await
        .unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn ac17_j_run_skips_every_grpc_and_mcp_request() {
    let (fx, probe) = fixture().await;
    let report = run(&fx, fx.ids.rpc).await;
    let all = diagnostics(&report);
    assert_eq!(skipped_kinds(&all), nine_kinds(), "{all:?}");
    assert_eq!(report.totals.skipped, 9, "{:?}", report.totals);
    assert_nothing_sent(&fx, &probe);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac17_j_run_of_a_single_request_skips_it() {
    let (fx, probe) = fixture().await;
    for (id, kind) in [(fx.ids.say_hello, "grpc"), (fx.ids.remote_tools, "mcp")] {
        let report = run(&fx, id).await;
        let all = diagnostics(&report);
        assert_eq!(skipped_kinds(&all), [kind], "{all:?}");
        assert_eq!(report.totals.skipped, 1, "{:?}", report.totals);
    }
    assert_nothing_sent(&fx, &probe);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac17_j_load_plan_skips_every_grpc_and_mcp_request() {
    let (fx, probe) = fixture().await;
    let options = LoadOptions {
        config: LoadConfig {
            vus: 1,
            rps: None,
            duration_ms: 300,
            ramp_up_ms: 0,
            no_limits: false,
        },
        thresholds: LoadThresholds::default(),
        folders: vec![],
        context: Default::default(),
    };
    let plan = (fx.engine)
        .load_plan(RunTarget::Item(fx.ids.rpc), &options)
        .await
        .unwrap();
    assert_eq!(skipped_kinds(&plan.warnings), nine_kinds(), "{plan:?}");
    assert!(plan.requests.is_empty(), "{:?}", plan.requests);
    assert_nothing_sent(&fx, &probe);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac17_j_monitor_skips_every_grpc_and_mcp_request() {
    let (fx, probe) = fixture().await;
    let monitor = Monitor {
        id: Id::new(),
        workspace_id: fx.model.id,
        root: fx.root.to_string_lossy().into_owned(),
        name: "RPC".into(),
        target: RunTarget::Item(fx.ids.rpc),
        target_path: "rpc".into(),
        environment: Some("Local".into()),
        schedule: Schedule::Interval { minutes: 15 },
        notify: false,
        enabled: true,
        mute_until_ms: None,
    };
    let ran = fx.engine.run_monitor(&monitor, now_ms()).await.unwrap();
    assert!(ran.recorded, "{ran:?}");
    let record = fx.engine.run_history_get(ran.summary.id).await.unwrap();
    let Some(RunRecordReport::Collection(report)) = record.report else {
        panic!("no collection report: {record:?}");
    };
    assert_eq!(skipped_kinds(&diagnostics(&report)), nine_kinds());
    assert_eq!(report.totals.skipped, 9, "{:?}", report.totals);
    assert_nothing_sent(&fx, &probe);
}
