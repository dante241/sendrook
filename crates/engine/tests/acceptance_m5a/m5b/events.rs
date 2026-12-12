//! Progress events of a run (AC-12.a–e), and the iteration grouping of M5C (AC-14.a, c):
//! a stopped iteration with items closes with its `IterationDone` before `Finished`.

use sendrook_engine::{CancellationToken, mpsc};
use sendrook_model::{RunEvent, RunOptions, RunReport};

use super::support::*;

async fn two_iterations(s: &Shop) -> (RunReport, Vec<RunEvent>) {
    let options = RunOptions {
        iterations: Some(2),
        ..RunOptions::default()
    };
    let (r, events) = s.run_events(item(s.ids.shop), options).await;
    (r.unwrap(), events)
}

/// Position of the first event matching `f`.
fn pos(events: &[RunEvent], f: impl Fn(&RunEvent) -> bool) -> usize {
    events.iter().position(f).expect("no such event")
}

fn is_done(e: &RunEvent, it: u32, idx: u32) -> bool {
    matches!(e, RunEvent::RequestDone { iteration, index, .. } if (*iteration, *index) == (it, idx))
}

fn is_started(e: &RunEvent, it: u32, idx: u32) -> bool {
    matches!(e, RunEvent::RequestStarted { iteration, index, .. } if (*iteration, *index) == (it, idx))
}

#[tokio::test]
async fn ac14_a_c_bailed_iteration_closes_before_finished() {
    let s = shop().await;
    let options = RunOptions {
        iterations: Some(3),
        stop_on_failure: true,
        ..RunOptions::default()
    };
    let (r, events) = s.run_events(item(s.ids.broken), options).await;
    let report = r.unwrap();
    assert!(report.stopped);
    assert_eq!(report.iterations.len(), 1);
    let n = events.len();
    assert_eq!(events[n - 2], RunEvent::IterationDone { iteration: 0 });
    assert!(matches!(events[n - 1], RunEvent::Finished { .. }));
}

#[tokio::test]
async fn ac12_a_twenty_events_from_started_to_finished() {
    let s = shop().await;
    let (report, events) = two_iterations(&s).await;
    assert_eq!(events.len(), 20, "{events:#?}");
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
async fn ac12_b_each_send_is_a_started_done_pair() {
    let s = shop().await;
    let (report, events) = two_iterations(&s).await;
    for it in 0..2u32 {
        for idx in 0..4u32 {
            let done = pos(&events, |e| is_done(e, it, idx));
            assert_eq!(events.iter().filter(|e| is_started(e, it, idx)).count(), 1);
            let item = &report.iterations[it as usize].items[idx as usize];
            match &events[done - 1] {
                RunEvent::RequestStarted {
                    iteration,
                    index,
                    request_id,
                    name,
                } => {
                    assert_eq!((*iteration, *index), (it, idx));
                    assert_eq!(*request_id, item.request_id);
                    assert_eq!(*name, item.name);
                }
                other => panic!("before done ({it}, {idx}): {other:?}"),
            }
        }
    }
}

#[tokio::test]
async fn ac12_c_done_carries_the_report_item() {
    let s = shop().await;
    let (report, events) = two_iterations(&s).await;
    for e in &events {
        if let RunEvent::RequestDone {
            iteration,
            index,
            item,
        } = e
        {
            assert_eq!(
                item,
                &report.iterations[*iteration as usize].items[*index as usize]
            );
        }
    }
}

#[tokio::test]
async fn ac12_d_iteration_done_between_iterations() {
    let s = shop().await;
    let (_, events) = two_iterations(&s).await;
    let first = pos(&events, |e| *e == RunEvent::IterationDone { iteration: 0 });
    assert_eq!(first, pos(&events, |e| is_done(e, 0, 3)) + 1);
    assert!(first < pos(&events, |e| is_started(e, 1, 0)));
    let second = pos(&events, |e| *e == RunEvent::IterationDone { iteration: 1 });
    assert_eq!(second, events.len() - 2);
    assert!(matches!(events[second + 1], RunEvent::Finished { .. }));
}

#[tokio::test]
async fn ac12_e_dropped_receiver_does_not_stop_the_run() {
    let s = shop().await;
    let (tx, mut rx) = mpsc::channel(1);
    let options = RunOptions {
        iterations: Some(2),
        ..RunOptions::default()
    };
    let run = s
        .engine
        .run_collection(item(s.ids.shop), options, tx, CancellationToken::new());
    let watch = async move {
        rx.recv().await;
        drop(rx);
    };
    let (report, ()) = tokio::join!(run, watch);
    assert_eq!(report.unwrap().totals.requests, 8);
}
