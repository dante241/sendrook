//! The load driver: pacing and dropped ticks (AC-08.a–e), ramp-up, soft and hard stop,
//! blocking entry (AC-09.a–e), progress events (AC-10.a–d), the report's axis (AC-13.d)
//! and thresholds (AC-15.c). Timing clauses use the tolerances the clauses state.

use std::time::Duration;

use sendrook_engine::{CancellationToken, chart, mpsc};
use sendrook_load::{self as load, LoadEngine as _};
use sendrook_model::{LoadConfig, LoadEvent, LoadOptions, LoadThresholds, RunTarget};

use super::support::*;

fn ramp(vus: u32, rps: Option<u32>, duration_ms: u64, ramp_up_ms: u64) -> LoadConfig {
    LoadConfig {
        ramp_up_ms,
        ..config(vus, rps, duration_ms)
    }
}

#[tokio::test]
async fn ac08_a_pacer_sends_rps_per_second() {
    let fx = load_fx().await;
    fx.report(fx.ids.ok, options(config(5, Some(20), 2_000)))
        .await;
    let n = fx.server.count_path("/ok");
    assert!((32..=48).contains(&n), "{n} requests");
}

#[tokio::test]
async fn ac08_b_no_rps_runs_at_the_cap() {
    let fx = load_fx().await;
    let r = fx.report(fx.ids.ok, options(config(2, None, 1_000))).await;
    assert!(r.totals.requests <= 600, "{:?}", r.totals);
}

#[tokio::test]
async fn ac08_c_no_rps_without_limits_is_closed_model() {
    let fx = load_fx().await;
    let open = LoadConfig {
        no_limits: true,
        ..config(2, None, 1_000)
    };
    let r = fx.report(fx.ids.ok, options(open)).await;
    assert!(r.totals.requests > 20, "{:?}", r.totals);
}

#[tokio::test]
async fn ac08_d_busy_vus_count_dropped_ticks() {
    let fx = load_fx().await;
    let r = fx
        .report(fx.ids.slow, options(config(1, Some(10), 2_000)))
        .await;
    assert!(r.totals.requests <= 3, "{:?}", r.totals);
    assert!(r.totals.dropped >= 10, "{:?}", r.totals);
    assert_eq!(fx.server.count_path("/slow") as u32, r.totals.requests);
}

#[tokio::test]
async fn ac08_e_one_rps_for_one_second_is_one_request() {
    let fx = load_fx().await;
    let r = fx
        .report(fx.ids.ok, options(config(1, Some(1), 1_000)))
        .await;
    assert_eq!(r.totals.requests, 1);
    assert_eq!(fx.server.count_path("/ok"), 1);
}

#[tokio::test]
async fn ac09_a_ramp_up_counts_active_vus() {
    let fx = load_fx().await;
    let r = fx
        .report(fx.ids.ok, options(ramp(4, Some(20), 4_000, 3_000)))
        .await;
    let vus: Vec<u32> = r.buckets.iter().take(4).map(|b| b.vus).collect();
    assert_eq!(vus, [2, 3, 4, 4]);
}

#[tokio::test]
async fn ac09_b_vu_repeats_the_plan_in_order() {
    let fx = load_fx().await;
    fx.report(fx.ids.session, options(config(1, Some(4), 1_000)))
        .await;
    let paths = fx.server.paths();
    assert!(paths.len() >= 2, "{paths:?}");
    for (i, p) in paths.iter().enumerate() {
        assert_eq!(p, if i % 2 == 0 { "/me" } else { "/login" }, "{paths:?}");
    }
}

#[tokio::test]
async fn ac09_c_end_of_duration_is_a_soft_stop() {
    let fx = load_fx().await;
    let r = fx
        .report(fx.ids.slow, options(config(1, None, 1_000)))
        .await;
    assert_eq!(r.totals.requests, 1);
    assert!(r.elapsed_ms >= 1_200, "{}", r.elapsed_ms);
    assert!(!r.cancelled);
}

#[tokio::test]
async fn ac09_d_cancel_is_a_hard_stop() {
    let fx = load_fx().await;
    let ran = fx
        .load_stop(
            fx.ids.slow,
            options(config(1, None, 5_000)),
            Stop::Arrival("/slow"),
        )
        .await;
    let r = ran.report();
    assert!(r.cancelled);
    assert_eq!(r.totals.requests, 0);
    let after = ran.after_cancel.unwrap();
    assert!(after < Duration::from_secs(1), "{after:?}");
}

#[tokio::test]
async fn ac09_e_blocking_entry() {
    let fx = load_fx().await;
    let o = options(config(1, Some(1), 1_000));
    let (tx, _rx) = mpsc::channel(256);
    let inside = fx.engine.load_test_blocking(
        RunTarget::Item(fx.ids.ok),
        o.clone(),
        tx,
        CancellationToken::new(),
    );
    assert!(inside.is_err(), "inside a runtime: {inside:?}");
    let (engine, ok) = (&fx.engine, fx.ids.ok);
    let r = std::thread::scope(|s| {
        s.spawn(|| {
            let (tx, _rx) = mpsc::channel(256);
            engine.load_test_blocking(RunTarget::Item(ok), o, tx, CancellationToken::new())
        })
        .join()
        .unwrap()
    })
    .expect("blocking load");
    assert_eq!(r.totals.requests, 1);
    assert!(!r.cancelled);
}

#[tokio::test]
async fn ac10_a_started_first_completed_last() {
    let fx = load_fx().await;
    let ran = fx
        .load(fx.ids.session, options(config(1, Some(2), 1_000)))
        .await;
    let r = ran.report();
    match ran.events.first() {
        Some(LoadEvent::Started { requests, .. }) => assert_eq!(*requests, 2),
        other => panic!("first event {other:?}"),
    }
    let done: Vec<&LoadEvent> = ran
        .events
        .iter()
        .filter(|e| matches!(e, LoadEvent::Completed { .. }))
        .collect();
    assert_eq!(done.len(), 1);
    match ran.events.last() {
        Some(LoadEvent::Completed { totals, cancelled }) => {
            assert_eq!(totals, &r.totals);
            assert!(!cancelled);
        }
        other => panic!("last event {other:?}"),
    }
}

#[tokio::test]
async fn ac10_b_one_tick_per_second() {
    let fx = load_fx().await;
    let ran = fx.load(fx.ids.ok, options(config(1, Some(5), 2_000))).await;
    let r = ran.report();
    let ticks = ticks(&ran.events);
    assert!((2..=3).contains(&ticks.len()), "{ticks:?}");
    let at: Vec<u64> = ticks.iter().map(|t| t.at_ms).collect();
    let want: Vec<u64> = (0..ticks.len() as u64).map(|i| i * 1_000).collect();
    assert_eq!(at, want);
    assert_eq!(*at.last().unwrap(), (r.elapsed_ms - 1) / 1_000 * 1_000);
    let sum: u32 = ticks.iter().map(|t| t.requests).sum();
    assert_eq!(sum, r.totals.requests);
    assert_eq!(r.totals.requests + r.totals.dropped, 10);
}

#[tokio::test]
async fn ac10_c_cancel_at_half_a_second() {
    let fx = load_fx().await;
    let ran = fx
        .load_stop(
            fx.ids.ok,
            options(config(1, Some(5), 5_000)),
            Stop::After(Duration::from_millis(500)),
        )
        .await;
    assert_eq!(kinds(&ran.events), ["started", "tick", "completed"]);
    assert_eq!(ticks(&ran.events)[0].at_ms, 0);
    assert!(matches!(
        ran.events.last(),
        Some(LoadEvent::Completed {
            cancelled: true,
            ..
        })
    ));
}

#[tokio::test]
async fn ac10_d_dropped_receiver_does_not_fail_the_load() {
    let fx = load_fx().await;
    let (tx, mut rx) = mpsc::channel(4);
    let load = fx.engine.load_test(
        RunTarget::Item(fx.ids.ok),
        options(config(1, Some(5), 1_500)),
        tx,
        CancellationToken::new(),
    );
    let first = async move {
        let e = rx.recv().await;
        drop(rx);
        e
    };
    let (r, first) = tokio::join!(load, first);
    assert!(
        matches!(first, Some(LoadEvent::Started { .. })),
        "{first:?}"
    );
    let r = r.expect("load_test");
    assert!(!r.cancelled);
    assert!(r.totals.requests > 0);
}

#[tokio::test]
async fn ac13_d_report_axis_from_largest_p99() {
    let fx = load_fx().await;
    let r = fx
        .report(fx.ids.ok, options(config(2, Some(10), 2_000)))
        .await;
    let max_ms = r.buckets.iter().map(|b| b.p99_us).max().unwrap_or(0) as f64 / 1_000.0;
    assert_eq!(r.axis, chart::axis(max_ms, r.elapsed_ms));
    assert!(!r.axis.x_ticks.is_empty());
}

#[tokio::test]
async fn ac15_c_report_thresholds_are_evaluated() {
    let fx = load_fx().await;
    let o = LoadOptions {
        thresholds: LoadThresholds {
            max_error_rate_pct: Some(1.0),
            max_p95_ms: Some(5_000),
        },
        ..options(config(1, Some(4), 1_000))
    };
    let thresholds = o.thresholds.clone();
    let r = fx.report(fx.ids.assert404, o).await;
    assert_eq!(
        r.thresholds,
        load::evaluate_thresholds(&thresholds, &r.totals)
    );
    assert_eq!(r.thresholds.len(), 2);
    assert!(!r.thresholds[0].passed);
}
