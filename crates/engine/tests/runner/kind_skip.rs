//! Runs, load tests and monitors skip WebSocket and SSE requests with a warning;
//! GraphQL requests run like HTTP.
//!
//! Collection `Lab` of a trusted `team-api` holds `Countries` (GraphQL, `POST` to the
//! fixture `/echo`), `Chat stream` (WebSocket) and `Live prices` (SSE); the last two
//! point at listeners that only count connections.

use std::net::TcpListener;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

use sendrook_engine::{CancellationToken, mpsc};
use sendrook_load::LoadEngine as _;
use sendrook_model::{
    AssertOp, AssertTarget, Assertion, Body, Diagnostic, Extra, Id, LoadConfig, LoadEvent,
    LoadOptions, LoadThresholds, Monitor, RequestKind, RunOptions, RunRecordReport, RunReport,
    RunTarget, Schedule, Scripts,
};
use sendrook_monitor::MonitorEngine;

use crate::support::ops::now_ms;
use crate::support::{Team, at, hits_on, request, trusted_lab, with_code};

const QUERY: &str = "{ continent(code: \"AS\") { name } }";

/// A listener that only counts the connections it accepts.
fn counter() -> (String, Arc<AtomicUsize>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let host = listener.local_addr().unwrap().to_string();
    let count = Arc::new(AtomicUsize::new(0));
    let c = count.clone();
    thread::spawn(move || {
        for stream in listener.incoming() {
            if stream.is_err() {
                return;
            }
            c.fetch_add(1, Ordering::SeqCst);
        }
    });
    (host, count)
}

struct Lab {
    t: Team,
    lab: Id,
    countries: Id,
    ws: Arc<AtomicUsize>,
    sse: Arc<AtomicUsize>,
}

impl Lab {
    fn realtime_connections(&self) -> (usize, usize) {
        (
            self.ws.load(Ordering::SeqCst),
            self.sse.load(Ordering::SeqCst),
        )
    }

    fn graphql_hits(&self) -> usize {
        hits_on(&self.t.server, "/echo").len()
    }
}

/// `Lab` with `Countries` (scripts and assertions from `scripted`), `Chat stream`,
/// `Live prices`.
async fn lab(scripted: bool) -> Lab {
    let (ws_host, ws) = counter();
    let (sse_host, sse) = counter();
    let mut countries = request("Countries", "POST", &at("/echo"));
    countries.kind = RequestKind::Graphql;
    countries.body = Body::Graphql {
        query: QUERY.into(),
        variables: String::new(),
        operation_name: None,
        extra: Extra::new(),
    };
    if scripted {
        countries.scripts = Scripts {
            post_response: format!(
                "pm.test(\"graphql body\", () => pm.expect(pm.response.json().json.query).to.equal({}));",
                serde_json::to_string(QUERY).unwrap()
            ),
            ..Scripts::default()
        };
        countries.assertions = vec![Assertion {
            target: AssertTarget::Status,
            op: AssertOp::Eq,
            expected: "200".into(),
            enabled: true,
            extra: Extra::new(),
        }];
    }
    let mut chat = request("Chat stream", "GET", &format!("ws://{ws_host}/ws/chat"));
    chat.kind = RequestKind::Websocket;
    let mut live = request(
        "Live prices",
        "GET",
        &format!("http://{sse_host}/sse/prices"),
    );
    live.kind = RequestKind::Sse;
    let countries_id = countries.id;
    let t = trusted_lab(vec![countries, chat, live]).await;
    let lab = t.ws.collections.last().unwrap().id;
    Lab {
        t,
        lab,
        countries: countries_id,
        ws,
        sse,
    }
}

async fn run(l: &Lab) -> RunReport {
    let (tx, mut rx) = mpsc::channel(64);
    tokio::spawn(async move { while rx.recv().await.is_some() {} });
    (l.t.engine)
        .run_collection(
            RunTarget::Item(l.lab),
            RunOptions::default(),
            tx,
            CancellationToken::new(),
        )
        .await
        .unwrap()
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

fn load_options() -> LoadOptions {
    LoadOptions {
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
    }
}

#[tokio::test]
async fn ac15_a_run_skips_websocket_and_sse_with_one_warning_each() {
    let l = lab(false).await;
    let report = run(&l).await;
    assert_eq!(l.realtime_connections(), (0, 0));
    assert_eq!(
        skipped_kinds(&diagnostics(&report)),
        ["sse", "websocket"],
        "{:?}",
        diagnostics(&report)
    );
    assert_eq!(report.totals.skipped, 2, "{:?}", report.totals);
    assert_eq!(l.graphql_hits(), 1);
}

#[tokio::test]
async fn ac15_b_graphql_in_a_run_runs_scripts_and_assertions() {
    let l = lab(true).await;
    let report = run(&l).await;
    let item = (report.iterations.iter().flat_map(|i| &i.items))
        .find(|i| i.request_id == l.countries)
        .expect("Countries not run");
    assert_eq!(item.status, Some(200), "{:?}", item.error);
    assert!(item.error.is_none(), "{:?}", item.error);
    assert!(
        item.tests.iter().any(|t| t.name == "graphql body"),
        "{:?}",
        item.tests
    );
    assert!(item.tests.len() >= 2, "{:?}", item.tests);
    assert!(item.tests.iter().all(|t| t.passed), "{:?}", item.tests);
}

#[tokio::test]
async fn ac15_c_load_skips_websocket_and_sse_and_sends_graphql() {
    let l = lab(false).await;
    let plan = (l.t.engine)
        .load_plan(RunTarget::Item(l.lab), &load_options())
        .await
        .unwrap();
    assert_eq!(skipped_kinds(&plan.warnings), ["sse", "websocket"]);

    let (tx, mut rx) = mpsc::channel(256);
    let events = tokio::spawn(async move {
        let mut started = Vec::new();
        while let Some(e) = rx.recv().await {
            if let LoadEvent::Started { warnings, .. } = e {
                started = warnings;
            }
        }
        started
    });
    let report = (l.t.engine)
        .load_test(
            RunTarget::Item(l.lab),
            load_options(),
            tx,
            CancellationToken::new(),
        )
        .await
        .unwrap();
    assert_eq!(skipped_kinds(&report.warnings), ["sse", "websocket"]);
    assert_eq!(skipped_kinds(&events.await.unwrap()), ["sse", "websocket"]);
    assert_eq!(l.realtime_connections(), (0, 0));
    assert!(l.graphql_hits() >= 1);
}

#[tokio::test]
async fn ac15_c_monitor_skips_websocket_and_sse_and_sends_graphql() {
    let l = lab(false).await;
    let monitor = Monitor {
        id: Id::new(),
        workspace_id: l.t.ws.id,
        root: l.t.root().to_string_lossy().into_owned(),
        name: "Lab".into(),
        target: RunTarget::Item(l.lab),
        target_path: "lab".into(),
        environment: Some("Development".into()),
        schedule: Schedule::Interval { minutes: 15 },
        notify: false,
        enabled: true,
        mute_until_ms: None,
    };
    let ran = l.t.engine.run_monitor(&monitor, now_ms()).await.unwrap();
    assert_eq!(l.realtime_connections(), (0, 0));
    assert_eq!(l.graphql_hits(), 1);
    assert!(ran.recorded, "{ran:?}");
    let record = l.t.engine.run_history_get(ran.summary.id).await.unwrap();
    let Some(RunRecordReport::Collection(report)) = record.report else {
        panic!("no collection report: {record:?}");
    };
    assert_eq!(skipped_kinds(&diagnostics(&report)), ["sse", "websocket"]);
}
