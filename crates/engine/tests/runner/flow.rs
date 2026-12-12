//! Delay, stop on failure and cancellation of a run.
//!
//! Clause map:
//! - AC-09.a: `Shop`, 2 iterations, `delay_ms = 200` → the 7 gaps between the 8 arrivals
//!   are all ≥ 200 ms (the iteration boundary included)
//! - AC-09.b: one request, `delay_ms = 1000` → returns in < 900 ms
//! - AC-09.c: `delay_ms = 5000`, cancel right after the first `RequestDone` → returns
//!   < 1 s after the cancel, `cancelled`, 1 item
//! - AC-10.a: `Broken` + `stop_on_failure` → `[Missing]`, `stopped`, `skipped = 6`, no
//!   `error`, no `/plain`
//! - AC-10.b: `requests = [Down, Ping]` + `stop_on_failure` → `[Down]`, `skipped = 1`
//! - AC-10.c: `Shop` + `stop_on_failure`, every test passes → 4 items, not `stopped`
//! - AC-11.a: cancel while `Slow` is on the wire → `Ok` < 1 s after the cancel,
//!   `cancelled`, no item, `skipped = 2`, no `error`
//! - AC-11.b: `after=1` never sent; last event `Finished {cancelled: true}`
//! - AC-11.c: token cancelled before the call → `Ok`, no item, `cancelled`, nothing sent
//! - AC-11 row: cancel after the last send's response → still `cancelled`, last event
//!   `Finished {cancelled: true}`
//! - `run_collection_blocking` from a thread without a runtime honours the delay
//! - M5C AC-14.c: a stopped iteration with items stays in the report and closes with its
//!   `IterationDone` before `Finished`; one stopped with no item is left out

use std::time::{Duration, Instant};

use sendrook_engine::{CancellationToken, mpsc};
use sendrook_model::{RunEvent, RunOptions, RunTarget};

use crate::support::data_scope::query_of;
use crate::support::run::*;

fn delayed(delay_ms: u64, iterations: Option<u32>) -> RunOptions {
    RunOptions {
        delay_ms,
        iterations,
        ..RunOptions::default()
    }
}

fn bail() -> RunOptions {
    RunOptions {
        stop_on_failure: true,
        ..RunOptions::default()
    }
}

/// Gaps between consecutive arrivals at the server.
fn gaps(s: &Shop) -> Vec<Duration> {
    let times: Vec<Instant> = s.arrivals.all().into_iter().map(|(_, t)| t).collect();
    times.windows(2).map(|w| w[1] - w[0]).collect()
}

/// Reads every event; cancels `cancel` (once) right after the first event `when` accepts,
/// returning the events and the instant of the cancel.
async fn cancel_after(
    mut rx: mpsc::Receiver<RunEvent>,
    cancel: CancellationToken,
    when: impl Fn(&RunEvent) -> bool,
) -> (Vec<RunEvent>, Option<Instant>) {
    let (mut events, mut at) = (Vec::new(), None);
    while let Some(e) = rx.recv().await {
        if at.is_none() && when(&e) {
            cancel.cancel();
            at = Some(Instant::now());
        }
        events.push(e);
    }
    (events, at)
}

#[tokio::test]
async fn ac09_a_delay_separates_every_send_across_iterations() {
    let s = shop().await;
    let report = s
        .report(RunTarget::Item(s.collection("Shop")), delayed(200, Some(2)))
        .await;
    assert_eq!(report.totals.requests, 8);
    let gaps = gaps(&s);
    assert_eq!(gaps.len(), 7);
    assert!(
        gaps.iter().all(|g| *g >= Duration::from_millis(200)),
        "{gaps:?}"
    );
}

#[tokio::test]
async fn ac09_b_no_delay_before_the_first_nor_after_the_last_send() {
    let s = shop().await;
    let start = Instant::now();
    let report = s
        .report(RunTarget::Item(s.req("Stats")), delayed(1000, None))
        .await;
    let took = start.elapsed();
    assert_eq!(report.totals.requests, 1);
    assert!(took < Duration::from_millis(900), "{took:?}");
}

#[tokio::test]
async fn ac09_c_the_delay_is_cancelled_at_once() {
    let s = shop().await;
    let cancel = CancellationToken::new();
    let (result, returned, (events, at)) = s
        .run_driven(
            RunTarget::Item(s.collection("Shop")),
            delayed(5000, None),
            cancel.clone(),
            |rx| cancel_after(rx, cancel, |e| matches!(e, RunEvent::RequestDone { .. })),
        )
        .await;
    let report = result.expect("run failed");
    let at = at.expect("never cancelled");
    assert!(
        returned - at < Duration::from_secs(1),
        "{:?}",
        returned - at
    );
    assert!(report.cancelled);
    assert_eq!(items(&report).len(), 1);
    let n = events.len();
    assert_eq!(events[n - 2], RunEvent::IterationDone { iteration: 0 });
    assert!(matches!(events[n - 1], RunEvent::Finished { .. }));
}

#[tokio::test]
async fn ac10_a_bail_stops_after_the_first_failed_item() {
    let s = shop().await;
    let report = s
        .report(RunTarget::Item(s.collection("Broken")), bail())
        .await;
    assert_eq!(names(&report), ["Missing"]);
    assert!(report.stopped);
    assert_eq!(report.iterations.len(), 1);
    assert_eq!(report.totals.skipped, 6);
    assert_eq!(report.error, None);
    assert_eq!(s.server.count_path("/plain"), 0);
}

#[tokio::test]
async fn ac10_b_bail_stops_after_an_item_error() {
    let s = shop().await;
    let options = RunOptions {
        requests: Some(s.reqs(&["Down", "Ping"])),
        ..bail()
    };
    let report = s
        .report(RunTarget::Item(s.collection("Broken")), options)
        .await;
    assert_eq!(names(&report), ["Down"]);
    assert!(report.stopped);
    assert_eq!(report.totals.skipped, 1);
    assert_eq!(s.server.count_path("/plain"), 0);
}

#[tokio::test]
async fn ac10_c_bail_without_failures_runs_everything() {
    let s = shop().await;
    let report = s
        .report(RunTarget::Item(s.collection("Shop")), bail())
        .await;
    assert_eq!(items(&report).len(), 4);
    assert!(!report.stopped);
    assert_eq!(report.totals.skipped, 0);
}

#[tokio::test]
async fn ac11_a_b_cancel_while_a_request_is_on_the_wire() {
    let s = shop().await;
    let cancel = CancellationToken::new();
    let (arrivals, token) = (s.arrivals.clone(), cancel.clone());
    let driver = |mut rx: mpsc::Receiver<RunEvent>| async move {
        let (mut events, mut at) = (Vec::new(), None);
        while let Some(e) = rx.recv().await {
            if at.is_none() && matches!(&e, RunEvent::RequestStarted { name, .. } if name == "Slow")
            {
                let started = tokio::time::Instant::now();
                // The request is on the wire once the server got it.
                arrivals.slow().await;
                tokio::time::sleep_until(started + Duration::from_millis(200)).await;
                token.cancel();
                at = Some(Instant::now());
            }
            events.push(e);
        }
        (events, at)
    };
    let (result, returned, (events, at)) = s
        .run_driven(
            RunTarget::Item(s.collection("Slow")),
            RunOptions::default(),
            cancel.clone(),
            driver,
        )
        .await;
    let report = result.expect("run failed");
    let at = at.expect("never cancelled");
    assert!(
        returned - at < Duration::from_secs(1),
        "{:?}",
        returned - at
    );
    assert!(report.cancelled);
    assert!(report.iterations.is_empty(), "{:?}", report.iterations);
    assert_eq!(report.totals.skipped, 2);
    assert_eq!(report.error, None);
    assert!(
        !(events.iter()).any(|e| matches!(e, RunEvent::IterationDone { .. })),
        "{events:?}"
    );

    assert!(
        s.server
            .hits()
            .iter()
            .all(|h| query_of(h, "after").is_none()),
        "{:?}",
        s.server.paths()
    );
    assert_eq!(
        events.last(),
        Some(&RunEvent::Finished {
            totals: report.totals,
            cancelled: true,
        })
    );
}

#[tokio::test]
async fn ac11_c_cancelled_before_the_call_sends_nothing() {
    let s = shop().await;
    let cancel = CancellationToken::new();
    cancel.cancel();
    let (result, _, _) = s
        .run_driven(
            RunTarget::Item(s.collection("Shop")),
            RunOptions::default(),
            cancel,
            |_rx| async {},
        )
        .await;
    let report = result.expect("run failed");
    assert!(report.iterations.is_empty(), "{:?}", report.iterations);
    assert!(report.cancelled);
    assert_eq!(s.server.count(), 0);
}

#[tokio::test]
async fn ac11_cancel_after_the_last_response_still_cancels() {
    let s = shop().await;
    let cancel = CancellationToken::new();
    // Room for one event: the run cannot get past the event after `RequestDone` (and so
    // cannot finish) before the reader below has seen `RequestDone` and cancelled.
    let (tx, mut rx) = mpsc::channel(1);
    let run = s.engine.run_collection(
        RunTarget::Item(s.req("Stats")),
        RunOptions::default(),
        tx,
        cancel.clone(),
    );
    let read = async {
        let mut events = Vec::new();
        while let Some(e) = rx.recv().await {
            if matches!(e, RunEvent::RequestDone { .. }) {
                cancel.cancel();
            }
            events.push(e);
        }
        events
    };
    let (report, events) = tokio::join!(run, read);
    let report = report.unwrap();
    assert_eq!(names(&report), ["Stats"]);
    assert!(report.cancelled);
    assert!(report.error.is_none());
    assert!(
        matches!(
            events.last(),
            Some(RunEvent::Finished {
                cancelled: true,
                ..
            })
        ),
        "{events:?}"
    );
}

#[tokio::test]
async fn blocking_run_outside_a_runtime_waits_the_delay() {
    let s = shop().await;
    let target = RunTarget::Item(s.collection("Shop"));
    let result = std::thread::scope(|scope| {
        scope
            .spawn(|| {
                let (tx, _rx) = mpsc::channel(1024);
                s.engine.run_collection_blocking(
                    target,
                    delayed(100, None),
                    tx,
                    CancellationToken::new(),
                )
            })
            .join()
            .expect("the blocking run panicked")
    });
    assert_eq!(result.expect("run failed").totals.requests, 4);
    let gaps = gaps(&s);
    assert_eq!(gaps.len(), 3);
    assert!(
        gaps.iter().all(|g| *g >= Duration::from_millis(100)),
        "{gaps:?}"
    );
}
