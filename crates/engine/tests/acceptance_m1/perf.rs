//! Performance budgets (measured with `--release`; `SENDROOK_PERF_BUDGET_MS`
//! replaces the default budgets when set, for slow CI runners). A debug build
//! skips them unless `SENDROOK_PERF_BUDGET_MS` is set.

use std::time::{Duration, Instant};

use sendrook_engine::CancellationToken;
use sendrook_model::TextMode;

use crate::m1::common::{collection, engine, request, save_workspace, workspace};
use crate::m1::engine::{big_workspace, json_server};
use sendrook_model::Item;

fn budget_override() -> Option<u64> {
    std::env::var("SENDROOK_PERF_BUDGET_MS")
        .ok()
        .and_then(|v| v.parse().ok())
}

fn budget(default_ms: u64) -> Duration {
    Duration::from_millis(budget_override().unwrap_or(default_ms))
}

/// Debug builds are too slow for the budgets: skip unless a budget is set.
fn skipped() -> bool {
    let skip = cfg!(debug_assertions) && budget_override().is_none();
    if skip {
        eprintln!(
            "perf budget skipped: debug build (use --release or set SENDROOK_PERF_BUDGET_MS)"
        );
    }
    skip
}

#[tokio::test(flavor = "multi_thread")]
async fn ac10_b_c_first_pretty_page_and_next_page() {
    if skipped() {
        return;
    }
    let size = 52_428_800;
    let server = json_server(size);
    let dir = tempfile::tempdir().unwrap();
    let r = request("Big", "GET", &format!("{}/", server.base));
    let id = r.id;
    save_workspace(
        dir.path(),
        &workspace("W", vec![collection("C", vec![Item::Request(r)])]),
    );
    let engine = engine();
    engine.open_workspace(dir.path()).await.unwrap();
    let view = engine
        .send_for_tab("perf", id, Default::default(), CancellationToken::new())
        .await
        .unwrap()
        .expect("completed");
    assert_eq!(view.body.len, size as u64);

    let started = Instant::now();
    let first = engine
        .response_text("perf", TextMode::Pretty, 0, 200)
        .await
        .unwrap();
    let first_took = started.elapsed();
    assert_eq!(first.lines.len(), 200);
    assert!(
        first_took < budget(3000),
        "first page took {first_took:?} (ac10_b)"
    );

    let started = Instant::now();
    let next = engine
        .response_text("perf", TextMode::Pretty, 200, 200)
        .await
        .unwrap();
    let next_took = started.elapsed();
    assert_eq!(next.lines.len(), 200);
    assert_eq!(next.start, 200);
    assert!(
        next_took < budget(50),
        "next page took {next_took:?} (ac10_c)"
    );
    engine.close_response("perf");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac21_b_open_5000_requests_within_budget() {
    if skipped() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    big_workspace(dir.path());
    let engine = engine();
    let started = Instant::now();
    engine.open_workspace(dir.path()).await.unwrap();
    let took = started.elapsed();
    assert!(took < budget(500), "open took {took:?}");
}
