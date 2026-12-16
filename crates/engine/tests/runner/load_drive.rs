//! `Engine::load_test` against a local server: VUs, RPS pacing, ramp-up, duration, events and cancel.
//!
//! Clause map:
//! - AC-08.a–e: pacer at `rps` (or the 500/s cap), closed model with `no_limits`, dropped ticks
//! - AC-09.a–e: ramp-up and active VUs, plan order per VU, soft and hard stop, blocking wrapper
//! - AC-10.a–d: `Started`, one `Tick` per second, one `Completed`, dropped receiver
//! - AC-10.e: a plan with no request ends at once, its real elapsed time, no `Tick`
//! - AC-13.d: `report.axis` = `chart::axis(<largest bucket p99 in ms>, elapsed_ms)`
//! - AC-15.c: `report.thresholds` = `evaluate_thresholds(options.thresholds, report.totals)`

use std::time::{Duration, Instant};

use sendrook_engine::{CancellationToken, chart, mpsc};
use sendrook_load::{self as load, LoadEngine as _};
use sendrook_model::{LoadConfig, LoadEvent, LoadThresholds, RunTarget};

use crate::support::load::*;

/// `Started`, `Tick(at_ms)` or `Completed(cancelled)` per event.
fn shape(events: &[LoadEvent]) -> Vec<String> {
    (events.iter())
        .map(|e| match e {
            LoadEvent::Started { .. } => "started".to_owned(),
            LoadEvent::Tick(b) => format!("tick {}", b.at_ms),
            LoadEvent::Completed { cancelled, .. } => format!("completed {cancelled}"),
        })
        .collect()
}

async fn until_server_got(l: &LoadApi, path: &str) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while l.hits(path).is_empty() {
        assert!(Instant::now() < deadline, "the server never got {path}");
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
}

#[tokio::test]
async fn ac08_a_pacer_sends_rps_per_second() {
    let l = load_api().await;
    l.report("Ok", opts(5, Some(20), 2000)).await;
    let got = l.hits("/ok").len();
    assert!((32..=48).contains(&got), "{got} requests");
}

#[tokio::test]
async fn ac08_b_without_rps_the_cap_paces() {
    let l = load_api().await;
    let t = l.report("Ok", opts(2, None, 1000)).await.totals;
    assert!(t.requests > 0 && t.requests <= 600, "{t:?}");
}

#[tokio::test]
async fn ac08_c_no_limits_without_rps_is_closed_model() {
    let l = load_api().await;
    let free = LoadConfig {
        no_limits: true,
        ..config(2, None, 1000, 0)
    };
    let t = l.report("Ok", with_config(free)).await.totals;
    assert!(t.requests > 20, "{t:?}");
}

#[tokio::test]
async fn ac08_d_busy_vus_drop_ticks() {
    let l = load_api().await;
    let t = l.report("Slow", opts(1, Some(10), 2000)).await.totals;
    assert!(t.requests <= 3, "{t:?}");
    assert!(t.dropped >= 10, "{t:?}");
    assert_eq!(l.hits("/slow").len() as u32, t.requests);
}

#[tokio::test]
async fn ac08_e_one_rps_for_one_second_sends_once() {
    let l = load_api().await;
    let (result, events) = l.drive("Ok", opts(1, Some(1), 1000)).await;
    assert_eq!(result.expect("load failed").totals.requests, 1);
    assert_eq!(shape(&events), ["started", "tick 0", "completed false"]);
    assert_eq!(l.hits("/ok").len(), 1);
}

#[tokio::test]
async fn ac09_a_ramp_up_starts_vus_in_turn() {
    let l = load_api().await;
    let report = l
        .report("Ok", with_config(config(4, Some(20), 4000, 3000)))
        .await;
    assert!(report.buckets.len() >= 4, "{:?}", report.buckets);
    let vus: Vec<u32> = report.buckets[..4].iter().map(|b| b.vus).collect();
    assert_eq!(vus, [2, 3, 4, 4]);
}

#[tokio::test]
async fn ac09_b_each_vu_sends_the_plan_in_order() {
    let l = load_api().await;
    l.report("Session", opts(1, Some(4), 1000)).await;
    let paths = l.server.paths();
    assert!(paths.len() >= 2, "{paths:?}");
    for (i, p) in paths.iter().enumerate() {
        assert_eq!(p, if i % 2 == 0 { "/me" } else { "/login" }, "{paths:?}");
    }
}

#[tokio::test]
async fn ac09_c_duration_end_is_a_soft_stop() {
    let l = load_api().await;
    let report = l.report("Slow", opts(1, None, 1000)).await;
    assert_eq!(report.totals.requests, 1);
    assert!(report.elapsed_ms >= 1200, "{}", report.elapsed_ms);
    assert!(!report.cancelled);
}

#[tokio::test]
async fn ac09_d_cancel_is_a_hard_stop() {
    let l = load_api().await;
    let cancel = CancellationToken::new();
    let (lr, token) = (&l, cancel.clone());
    let stop = move |rx: mpsc::Receiver<LoadEvent>| async move {
        until_server_got(lr, "/slow").await;
        token.cancel();
        let at = Instant::now();
        drop(rx);
        at
    };
    let (result, returned, cancelled_at) = l
        .drive_with("Slow", opts(1, None, 5000), cancel.clone(), stop)
        .await;
    let report = result.expect("load failed");
    assert!(report.cancelled);
    assert_eq!(report.totals.requests, 0);
    assert!(
        returned - cancelled_at < Duration::from_secs(1),
        "{:?}",
        returned - cancelled_at
    );
}

#[tokio::test]
async fn ac09_e_blocking_wrapper() {
    let l = load_api().await;
    let target = RunTarget::Item(l.id("Ok"));
    let result = std::thread::scope(|scope| {
        let run = || {
            let (tx, _rx) = mpsc::channel(1024);
            l.engine.load_test_blocking(
                target,
                opts(1, Some(1), 1000),
                tx,
                CancellationToken::new(),
            )
        };
        scope.spawn(run).join().expect("the blocking load panicked")
    });
    assert_eq!(result.expect("blocking load failed").totals.requests, 1);
    let (tx, _rx) = mpsc::channel(1024);
    let inside =
        l.engine
            .load_test_blocking(target, opts(1, Some(1), 1000), tx, CancellationToken::new());
    assert_eq!(
        inside.expect_err("blocking load ran in a runtime").code(),
        "engine.blocking_in_async"
    );
}

#[tokio::test]
async fn ac10_a_started_first_completed_last() {
    let l = load_api().await;
    let (result, events) = l.drive("Session", opts(1, Some(4), 1000)).await;
    let report = result.expect("load failed");
    assert!(
        matches!(&events[0], LoadEvent::Started { requests: 2, .. }),
        "{events:?}"
    );
    let completed = events
        .iter()
        .filter(|e| matches!(e, LoadEvent::Completed { .. }))
        .count();
    assert_eq!(completed, 1);
    let last = events.last().cloned();
    assert_eq!(
        last,
        Some(LoadEvent::Completed {
            totals: report.totals,
            cancelled: false
        })
    );
}

#[tokio::test]
async fn ac10_b_one_tick_per_second_up_to_the_end() {
    let l = load_api().await;
    let (result, events) = l.drive("Ok", opts(1, Some(5), 2000)).await;
    let report = result.expect("load failed");
    let ticks = ticks(&events);
    assert!((2..=3).contains(&ticks.len()), "{ticks:?}");
    let at: Vec<u64> = ticks.iter().map(|b| b.at_ms).collect();
    assert_eq!(
        at,
        (0..ticks.len() as u64)
            .map(|s| s * 1000)
            .collect::<Vec<_>>()
    );
    assert_eq!(*at.last().unwrap(), (report.elapsed_ms - 1) / 1000 * 1000);
    assert_eq!(
        ticks.iter().map(|b| b.requests).sum::<u32>(),
        report.totals.requests
    );
    assert_eq!(report.totals.requests + report.totals.dropped, 10);
}

#[tokio::test]
async fn ac10_e_no_request_ends_at_once_without_ticks() {
    let l = load_api().await;
    let (result, events) = l.drive("Empty", opts(1, Some(1), 3000)).await;
    let report = result.expect("load failed");
    assert!(report.requests.is_empty());
    assert!(report.elapsed_ms < 1000, "{}", report.elapsed_ms);
    assert_eq!(shape(&events), ["started", "completed false"]);
}

#[tokio::test]
async fn ac10_c_cancel_at_half_a_second() {
    let l = load_api().await;
    let cancel = CancellationToken::new();
    let token = cancel.clone();
    let stop = move |mut rx: mpsc::Receiver<LoadEvent>| async move {
        tokio::time::sleep(Duration::from_millis(500)).await;
        token.cancel();
        let mut events = Vec::new();
        while let Some(e) = rx.recv().await {
            events.push(e);
        }
        events
    };
    let (result, _, events) = l
        .drive_with("Ok", opts(1, Some(5), 2000), cancel.clone(), stop)
        .await;
    assert!(result.expect("load failed").cancelled);
    assert_eq!(shape(&events), ["started", "tick 0", "completed true"]);
}

#[tokio::test]
async fn ac10_d_dropped_receiver_does_not_fail_the_load() {
    let l = load_api().await;
    let first = |mut rx: mpsc::Receiver<LoadEvent>| async move { rx.recv().await };
    let (result, _, first) = l
        .drive_with(
            "Ok",
            opts(1, Some(5), 1000),
            CancellationToken::new(),
            first,
        )
        .await;
    assert!(
        matches!(first, Some(LoadEvent::Started { .. })),
        "{first:?}"
    );
    let report = result.expect("load failed");
    assert!(!report.cancelled);
    assert_eq!(report.totals.requests + report.totals.dropped, 5);
    assert!(!report.buckets.is_empty());
}

#[tokio::test]
async fn ac13_d_axis_from_largest_p99_and_elapsed() {
    let l = load_api().await;
    let report = l.report("Ok", opts(1, Some(5), 1000)).await;
    let p99 = report.buckets.iter().map(|b| b.p99_us).max().unwrap_or(0);
    assert_eq!(
        report.axis,
        chart::axis(p99 as f64 / 1000.0, report.elapsed_ms)
    );
}

#[tokio::test]
async fn ac15_c_thresholds_evaluated_on_the_totals() {
    let l = load_api().await;
    let thresholds = LoadThresholds {
        max_error_rate_pct: Some(1.0),
        max_p95_ms: Some(1000),
    };
    let mut options = opts(1, Some(4), 1000);
    options.thresholds = thresholds.clone();
    let report = l.report("Assert404", options).await;
    assert_eq!(report.thresholds.len(), 2);
    assert_eq!(
        report.thresholds,
        load::evaluate_thresholds(&thresholds, &report.totals)
    );
}
