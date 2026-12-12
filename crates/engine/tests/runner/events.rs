//! Progress events of a run, in order, and a run whose receiver goes away.
//!
//! Clause map:
//! - AC-12.a: `Shop`, 2 iterations → 20 events, `Started {total: 8}` … `Finished`
//! - AC-12.b: each `RequestStarted` right before the `RequestDone` of the same pair
//! - AC-12.c: `RequestDone.item` = the report's item
//! - AC-12.d: `IterationDone` after the last pair of its iteration
//! - AC-12.e: receiver dropped after the first event → run still completes

use sendrook_engine::{CancellationToken, mpsc};
use sendrook_model::{RunEvent, RunOptions, RunReport, RunTarget};

use crate::support::run::*;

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
