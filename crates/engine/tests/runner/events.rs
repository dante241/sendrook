//! Progress events of a run, in order, and a run whose receiver goes away.
//!
//! Clause map (M5C, iteration grouping):
//! - AC-14.a: 3 iterations, `stop_on_failure`, a failure in iteration 1 → `IterationDone`
//!   0 then 1, then `Finished`; 2 iterations in the report
//! - AC-14.b: cancel in the delay before the first send of iteration 1 → that iteration is
//!   not in the report and has no `IterationDone`
//! - AC-14.c: the `IterationDone` indexes = `report.iterations[].index`, all before
//!   `Finished` (complete, bail, cancel on the wire, run-stopping error)
//! - AC-14.d: a target without requests → one empty iteration, not stopped, closed by its
//!   `IterationDone`
//!
//! Clause map (M5B):
//! - AC-12.a: `Shop`, 2 iterations → 20 events, `Started {total: 8}` … `Finished`
//! - AC-12.b: each `RequestStarted` right before the `RequestDone` of the same pair
//! - AC-12.c: `RequestDone.item` = the report's item
//! - AC-12.d: `IterationDone` after the last pair of its iteration
//! - AC-12.e: receiver dropped after the first event → run still completes

use std::time::Duration;

use sendrook_engine::{CancellationToken, mpsc};
use sendrook_model::{
    AssertOp, AssertTarget, Assertion, Extra, RequestEdit, RunData, RunEvent, RunOptions,
    RunReport, RunTarget,
};

use crate::support::run::*;

/// One request, 3 iterations, 5 s delay: the cancel comes once iteration 1 (index 0) is
/// done, while the run waits the delay before the first request of iteration 2 (index 1).
#[tokio::test]
async fn ac14_b_cancel_in_the_delay_before_iteration_2_keeps_only_iteration_1() {
    let s = shop().await;
    let options = RunOptions {
        iterations: Some(3),
        delay_ms: 5000,
        ..RunOptions::default()
    };
    let cancel = CancellationToken::new();
    let token = cancel.clone();
    let driver = |mut rx: mpsc::Receiver<RunEvent>| async move {
        let mut events = Vec::new();
        while let Some(e) = rx.recv().await {
            if e == (RunEvent::IterationDone { iteration: 0 }) {
                token.cancel();
            }
            events.push(e);
        }
        events
    };
    let (result, _, events) = s
        .run_driven(RunTarget::Item(s.req("Stats")), options, cancel, driver)
        .await;
    let report = result.expect("run failed");
    assert!(report.cancelled);
    assert_eq!(report.iterations.len(), 1);
    assert_eq!(report.iterations[0].index, 0);
    assert_eq!(done_indexes(&events), [0]);
    assert_eq!(s.server.count(), 1);
    assert_grouped(&report, &events);
}

/// `iteration` of every `IterationDone`, in order.
fn done_indexes(events: &[RunEvent]) -> Vec<u32> {
    (events.iter())
        .filter_map(|e| match e {
            RunEvent::IterationDone { iteration } => Some(*iteration),
            _ => None,
        })
        .collect()
}

/// The `IterationDone` indexes equal the report's iteration indexes and `Finished` is
/// the one last event.
fn assert_grouped(report: &RunReport, events: &[RunEvent]) {
    let indexes: Vec<u32> = report.iterations.iter().map(|i| i.index).collect();
    assert_eq!(done_indexes(events), indexes, "{events:?}");
    let finished = |e: &RunEvent| matches!(e, RunEvent::Finished { .. });
    assert_eq!(
        events.iter().filter(|e| finished(e)).count(),
        1,
        "{events:?}"
    );
    assert!(events.last().is_some_and(finished), "{events:?}");
}

/// `Stats` gets a draft row `Status == {{code}}` (it answers 200); one iteration per
/// entry of `codes`, whose data row sets `code`.
async fn stats_expecting(s: &Shop, codes: &[&str]) -> RunOptions {
    let check = Assertion {
        target: AssertTarget::Status,
        op: AssertOp::Eq,
        expected: "{{code}}".into(),
        enabled: true,
        extra: Extra::new(),
    };
    (s.engine)
        .edit_request(s.req("Stats"), RequestEdit::Assertions(vec![check]))
        .await
        .unwrap();
    let rows = codes.iter().map(|c| row(&[("code", c)])).collect();
    RunOptions {
        iterations: Some(codes.len() as u32),
        data: Some(RunData {
            name: "codes.csv".into(),
            rows,
        }),
        ..RunOptions::default()
    }
}

#[tokio::test]
async fn ac14_a_bail_in_iteration_1_closes_iterations_0_and_1() {
    let s = shop().await;
    let options = RunOptions {
        stop_on_failure: true,
        ..stats_expecting(&s, &["200", "404", "200"]).await
    };
    let (report, events) = s.run_events(RunTarget::Item(s.req("Stats")), options).await;
    let report = report.expect("run failed");
    assert!(report.stopped);
    assert_eq!(report.iterations.len(), 2);
    let n = events.len();
    assert!(
        matches!(events[n - 3], RunEvent::RequestDone { iteration: 1, .. }),
        "{events:?}"
    );
    assert_eq!(events[n - 2], RunEvent::IterationDone { iteration: 1 });
    assert_eq!(done_indexes(&events), [0, 1]);
    assert_grouped(&report, &events);
}

#[tokio::test]
async fn ac14_c_complete_run_closes_every_iteration() {
    let s = shop().await;
    let options = stats_expecting(&s, &["200", "200"]).await;
    let (report, events) = s.run_events(RunTarget::Item(s.req("Stats")), options).await;
    let report = report.expect("run failed");
    assert_eq!(report.iterations.len(), 2);
    assert_grouped(&report, &events);
}

#[tokio::test]
async fn ac14_c_bail_on_the_first_item_closes_its_iteration() {
    let s = shop().await;
    let options = RunOptions {
        stop_on_failure: true,
        ..RunOptions::default()
    };
    let (report, events) = s
        .run_events(RunTarget::Item(s.collection("Broken")), options)
        .await;
    let report = report.expect("run failed");
    assert!(report.stopped);
    assert_eq!(done_indexes(&events), [0]);
    assert_grouped(&report, &events);
}

#[tokio::test]
async fn ac14_c_cancel_on_the_wire_leaves_no_iteration() {
    let s = shop().await;
    let cancel = CancellationToken::new();
    let (arrivals, token) = (s.arrivals.clone(), cancel.clone());
    let driver = |mut rx: mpsc::Receiver<RunEvent>| async move {
        let mut events = Vec::new();
        while let Some(e) = rx.recv().await {
            if matches!(&e, RunEvent::RequestStarted { name, .. } if name == "Slow") {
                arrivals.slow().await;
                tokio::time::sleep(Duration::from_millis(100)).await;
                token.cancel();
            }
            events.push(e);
        }
        events
    };
    let (result, _, events) = s
        .run_driven(
            RunTarget::Item(s.collection("Slow")),
            RunOptions::default(),
            cancel,
            driver,
        )
        .await;
    let report = result.expect("run failed");
    assert!(report.cancelled);
    assert!(report.iterations.is_empty(), "{:?}", report.iterations);
    assert_grouped(&report, &events);
}

#[tokio::test]
async fn ac14_c_run_stopping_error_closes_its_iteration() {
    let s = shop().await;
    let engine = s.locked_engine().await;
    let (tx, mut rx) = mpsc::channel(1024);
    let report = engine
        .run_collection(
            RunTarget::Item(s.collection("Shop")),
            with_env(s.env("Secure")),
            tx,
            CancellationToken::new(),
        )
        .await
        .expect("run failed");
    let mut events = Vec::new();
    while let Ok(e) = rx.try_recv() {
        events.push(e);
    }
    assert!(report.error.is_some(), "{report:?}");
    assert_eq!(done_indexes(&events), [0]);
    assert_grouped(&report, &events);
}

#[tokio::test]
async fn ac14_d_target_without_requests_keeps_one_empty_iteration() {
    let s = shop().await;
    let (report, events) = s
        .run_events(
            RunTarget::Item(s.collection("Empty")),
            RunOptions::default(),
        )
        .await;
    let report = report.expect("run failed");
    assert_eq!(report.iterations.len(), 1);
    assert!(report.iterations[0].items.is_empty());
    assert!(!report.stopped && !report.cancelled);
    assert_eq!(events[0], RunEvent::Started { total: 0 });
    assert_eq!(events[1], RunEvent::IterationDone { iteration: 0 });
    assert_grouped(&report, &events);
}

async fn shop_twice(s: &Shop) -> (RunReport, Vec<RunEvent>) {
    let options = RunOptions {
        iterations: Some(2),
        ..RunOptions::default()
    };
    let (report, events) = s
        .run_events(RunTarget::Item(s.collection("Shop")), options)
        .await;
    (report.expect("run failed"), events)
}

#[tokio::test]
async fn ac12_a_started_then_finished_with_the_totals() {
    let s = shop().await;
    let (report, events) = shop_twice(&s).await;
    assert_eq!(events.len(), 20, "{events:?}");
    assert_eq!(events[0], RunEvent::Started { total: 8 });
    assert_eq!(
        events[19],
        RunEvent::Finished {
            totals: report.totals,
            cancelled: false,
        }
    );
}

#[tokio::test]
async fn ac12_b_c_each_send_is_a_started_done_pair_matching_the_report() {
    let s = shop().await;
    let (report, events) = shop_twice(&s).await;
    let mut pairs = Vec::new();
    for (i, e) in events.iter().enumerate() {
        let RunEvent::RequestDone {
            iteration,
            index,
            item,
        } = e
        else {
            continue;
        };
        let expected = &report.iterations[*iteration as usize].items[*index as usize];
        assert_eq!(item, expected);
        assert_eq!(
            events[i - 1],
            RunEvent::RequestStarted {
                iteration: *iteration,
                index: *index,
                request_id: expected.request_id,
                name: expected.name.clone(),
            }
        );
        pairs.push((*iteration, *index));
    }
    let all: Vec<(u32, u32)> = (0..2).flat_map(|i| (0..4).map(move |x| (i, x))).collect();
    assert_eq!(pairs, all);
}

#[tokio::test]
async fn ac12_d_iteration_done_closes_each_iteration() {
    let s = shop().await;
    let (_, events) = shop_twice(&s).await;
    let done_of = |iteration: u32| {
        events
            .iter()
            .position(|e| *e == RunEvent::IterationDone { iteration })
            .unwrap_or_else(|| panic!("no iteration_done {iteration}: {events:?}"))
    };
    let first = done_of(0);
    assert!(matches!(
        events[first - 1],
        RunEvent::RequestDone {
            iteration: 0,
            index: 3,
            ..
        }
    ));
    assert!(matches!(
        events[first + 1],
        RunEvent::RequestStarted {
            iteration: 1,
            index: 0,
            ..
        }
    ));
    let second = done_of(1);
    assert!(matches!(events[second + 1], RunEvent::Finished { .. }));
    assert_eq!(second + 2, events.len());
}

#[tokio::test]
async fn ac12_e_dropped_receiver_does_not_stop_the_run() {
    let s = shop().await;
    let (tx, mut rx) = mpsc::channel(1);
    let options = RunOptions {
        iterations: Some(2),
        ..RunOptions::default()
    };
    let run = s.engine.run_collection(
        RunTarget::Item(s.collection("Shop")),
        options,
        tx,
        CancellationToken::new(),
    );
    let listener = async move {
        let first = rx.recv().await;
        drop(rx);
        first
    };
    let (report, first) = tokio::join!(run, listener);
    assert_eq!(first, Some(RunEvent::Started { total: 8 }));
    assert_eq!(report.expect("run failed").totals.requests, 8);
}
