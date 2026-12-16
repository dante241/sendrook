//! AC-15: runner, load and monitor skip WebSocket / SSE requests; GraphQL runs as HTTP.

use sendrook_engine::{CancellationToken, mpsc};
use sendrook_load::LoadEngine as _;
use sendrook_model::{
    AssertOp, AssertTarget, Assertion, Diagnostic, Extra, LoadConfig, LoadOptions, LoadThresholds,
    Monitor, RunOptions, RunReport, RunTarget, Schedule, Scripts, SendContext,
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

async fn run_protocols(fx: &Proto) -> RunReport {
    let (tx, mut rx) = mpsc::channel(64);
    tokio::spawn(async move { while rx.recv().await.is_some() {} });
    fx.engine
        .run_collection(
            RunTarget::Item(fx.ids.protocols),
            run_options(),
            tx,
            CancellationToken::new(),
        )
        .await
        .unwrap()
}

/// Every diagnostic of a run report (items' warnings and errors, the run error).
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

#[tokio::test(flavor = "multi_thread")]
async fn ac15_a_run_skips_websocket_and_sse() {
    let fx = proto().await;
    let report = run_protocols(&fx).await;
    assert_eq!(fx.ws.connections(), 0);
    assert_eq!(fx.sse.connections(), 0);
    assert_eq!(skipped_kinds(&diagnostics(&report)), ["sse", "websocket"]);
    assert_eq!(report.totals.skipped, 2);
    assert_eq!(fx.gql.count("/graphql"), 1);
    assert_eq!(fx.gql.count("/graphql-html"), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac15_b_graphql_in_a_run_has_scripts_and_assertions() {
    let fx = proto_with(|ws, ids| {
        let r = req_mut(ws, ids.countries);
        r.scripts = Scripts {
            post_response: r#"pm.test("asia", () => pm.expect(pm.response.json().data.continent.name).to.equal("Asia"));"#.into(),
            ..Scripts::default()
        };
        r.assertions = vec![Assertion {
            target: AssertTarget::Status,
            op: AssertOp::Eq,
            expected: "200".into(),
            enabled: true,
            extra: Extra::new(),
        }];
    })
    .await;
    let report = run_protocols(&fx).await;
    let item = report
        .iterations
        .iter()
        .flat_map(|i| &i.items)
        .find(|i| i.request_id == fx.ids.countries)
        .unwrap();
    assert_eq!(item.status, Some(200));
    assert!(item.tests.len() >= 2, "{:?}", item.tests);
    assert!(item.tests.iter().all(|t| t.passed), "{:?}", item.tests);
    assert!(item.tests.iter().any(|t| t.name == "asia"));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac15_c_load_and_monitor_skip_websocket_and_sse() {
    let fx = proto().await;
    let plan = fx
        .engine
        .load_plan(
            RunTarget::Item(fx.ids.protocols),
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
        .unwrap();
    let ids: Vec<_> = plan.requests.iter().map(|r| r.id).collect();
    assert!(ids.contains(&fx.ids.countries), "{ids:?}");
    assert!(!ids.contains(&fx.ids.chat) && !ids.contains(&fx.ids.prices));
    assert_eq!(skipped_kinds(&plan.warnings), ["sse", "websocket"]);

    let monitor = Monitor {
        id: sendrook_model::Id::new(),
        workspace_id: fx.model.id,
        root: fx.root.to_string_lossy().into_owned(),
        name: "Protocols".into(),
        target: RunTarget::Item(fx.ids.protocols),
        target_path: "protocols".into(),
        environment: Some("Local".into()),
        schedule: Schedule::Interval { minutes: 15 },
        notify: false,
        enabled: true,
        mute_until_ms: None,
    };
    fx.engine.run_monitor(&monitor, 0).await.unwrap();
    assert_eq!(fx.gql.count("/graphql"), 1);
    assert_eq!(fx.ws.connections(), 0);
    assert_eq!(fx.sse.connections(), 0);
}
