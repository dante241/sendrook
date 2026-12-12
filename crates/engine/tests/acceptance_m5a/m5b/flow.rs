//! Delay between sends (AC-09.a–c), stop on failure (AC-10.a–c) and cancel (AC-11.a–c),
//! with the iteration grouping of M5C (AC-14.b, c): an iteration stopped before its first
//! send is not in the report.

use std::time::{Duration, Instant};

use sendrook_engine::{CancellationToken, EngineError, mpsc};
use sendrook_model::{RunEvent, RunOptions, RunReport, RunTarget};

use super::support::*;

/// Result, events and the time from the cancel to the return of a run cancelled at the
/// first event matching `when` (after the server received `arrival`, if given).
async fn run_cancelled(
    s: &Shop,
    target: RunTarget,
    options: RunOptions,
    when: impl Fn(&RunEvent) -> bool,
    arrival: Option<&str>,
) -> (Result<RunReport, EngineError>, Vec<RunEvent>, Duration) {
    let (tx, mut rx) = mpsc::channel(1024);
    let cancel = CancellationToken::new();
    let run = async {
        let r = s
            .engine
            .run_collection(target, options, tx, cancel.clone())
            .await;
        (r, Instant::now())
    };
    let watch = async {
        let mut events = vec![];
        let mut at = None;
        while let Some(e) = rx.recv().await {
            if at.is_none() && when(&e) {
                if let Some(path) = arrival {
                    s.arrived(path).await;
                }
                cancel.cancel();
                at = Some(Instant::now());
            }
            events.push(e);
        }
        (events, at.expect("the run never reached the cancel point"))
    };
    let ((r, end), (events, at)) = tokio::join!(run, watch);
    (r, events, end.saturating_duration_since(at))
}

fn bail() -> RunOptions {
    RunOptions {
        stop_on_failure: true,
        ..RunOptions::default()
    }
}

#[tokio::test]
async fn ac09_a_delay_between_every_two_sends() {
    let s = shop().await;
    let options = RunOptions {
        iterations: Some(2),
        delay_ms: 200,
        ..RunOptions::default()
    };
    s.report(item(s.ids.shop), options).await;
    let times: Vec<Instant> = s.arrivals().iter().map(|(t, _)| *t).collect();
    assert_eq!(times.len(), 8);
    for pair in times.windows(2) {
        let gap = pair[1] - pair[0];
        assert!(gap >= Duration::from_millis(200), "gap {gap:?}");
    }
}

#[tokio::test]
async fn ac09_b_no_delay_before_the_first_or_after_the_last_send() {
    let s = shop().await;
    let options = RunOptions {
        delay_ms: 1000,
        ..RunOptions::default()
    };
    let start = Instant::now();
    s.report(item(s.ids.stats), options).await;
    assert!(
        start.elapsed() < Duration::from_millis(900),
        "{:?}",
        start.elapsed()
    );
}

#[tokio::test]
async fn ac09_c_cancel_interrupts_the_delay() {
    let s = shop().await;
    let options = RunOptions {
        delay_ms: 5000,
        ..RunOptions::default()
    };
    let done = |e: &RunEvent| matches!(e, RunEvent::RequestDone { .. });
    let (r, events, after) = run_cancelled(&s, item(s.ids.shop), options, done, None).await;
    let report = r.unwrap();
    assert!(after < Duration::from_secs(1), "{after:?}");
    assert!(report.cancelled);
    assert_eq!(all_items(&report).len(), 1);
    let n = events.len();
    assert_eq!(events[n - 2], RunEvent::IterationDone { iteration: 0 });
}

#[tokio::test]
async fn ac10_a_bail_stops_after_the_first_failure() {
    let s = shop().await;
    let report = s.report(item(s.ids.broken), bail()).await;
    assert_eq!(item_names(&report), ["Missing"]);
    assert!(report.stopped);
    assert_eq!(report.totals.skipped, 6);
    assert_eq!(report.error, None);
    assert!(hits_on(&s.server, "/plain").is_empty());
}

#[tokio::test]
async fn ac10_b_bail_stops_after_an_error() {
    let s = shop().await;
    let options = RunOptions {
        requests: Some(vec![s.ids.down, s.ids.ping]),
        ..bail()
    };
    let report = s.report(item(s.ids.broken), options).await;
    assert_eq!(item_names(&report), ["Down"]);
    assert_eq!(report.totals.skipped, 1);
}

#[tokio::test]
async fn ac10_c_bail_without_failures_runs_everything() {
    let s = shop().await;
    let report = s.report(item(s.ids.shop), bail()).await;
    assert_eq!(all_items(&report).len(), 4);
    assert!(!report.stopped);
}

fn slow_started(s: &Shop) -> impl Fn(&RunEvent) -> bool {
    let slow = s.ids.slow;
    move |e| matches!(e, RunEvent::RequestStarted { request_id, .. } if *request_id == slow)
}

#[tokio::test]
async fn ac11_a_cancel_drops_the_request_in_flight() {
    let s = shop().await;
    let target = item(s.ids.slow_collection);
    let (r, _, after) = run_cancelled(
        &s,
        target,
        RunOptions::default(),
        slow_started(&s),
        Some("/slow"),
    )
    .await;
    let report = r.unwrap();
    assert!(after < Duration::from_secs(1), "{after:?}");
    assert!(report.cancelled);
    assert!(report.iterations.is_empty(), "{:?}", report.iterations);
    assert_eq!(report.totals.skipped, 2);
    assert_eq!(report.error, None);
}

#[tokio::test]
async fn ac11_b_nothing_is_sent_after_cancel_and_finished_says_cancelled() {
    let s = shop().await;
    let target = item(s.ids.slow_collection);
    let (r, events, _) = run_cancelled(
        &s,
        target,
        RunOptions::default(),
        slow_started(&s),
        Some("/slow"),
    )
    .await;
    r.unwrap();
    assert!(!s.received("after=1"));
    assert!(
        matches!(
            events.last(),
            Some(RunEvent::Finished {
                cancelled: true,
                ..
            })
        ),
        "{:?}",
        events.last()
    );
}

#[tokio::test]
async fn ac11_c_cancelled_before_the_call() {
    let s = shop().await;
    let (tx, _rx) = mpsc::channel(1024);
    let cancel = CancellationToken::new();
    cancel.cancel();
    let report = s
        .engine
        .run_collection(item(s.ids.shop), RunOptions::default(), tx, cancel)
        .await
        .unwrap();
    assert!(report.iterations.is_empty(), "{:?}", report.iterations);
    assert!(report.cancelled);
    assert_eq!(s.server.count(), 0);
}
