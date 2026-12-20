//! AC-03: a failing history store never fails the send; the finished console entry of
//! that send gets exactly one `history.write_failed` warning, written in the background.

use std::sync::Arc;
use std::sync::atomic::Ordering;

use sendrook_model::{ConsoleFilter, ConsoleOutcome};
use sendrook_storage::HistoryStore;
use tokio::sync::broadcast::error::TryRecvError;

use crate::m4b::common::*;

fn write_failed(fx: &Fx, request: sendrook_model::Id) -> usize {
    let entry = fx
        .engine
        .console_list(ConsoleFilter::default())
        .entries
        .into_iter()
        .find(|e| e.request_id == request)
        .expect("console entry of the send");
    let full = fx.engine.console_get(entry.id).unwrap();
    assert_eq!(full.outcome, ConsoleOutcome::Completed);
    codes(&full.warnings)
        .iter()
        .filter(|c| *c == "history.write_failed")
        .count()
}

/// The tab's `response://<tab>` event carries what `send_for_tab` returns: a completed
/// view whose response the tab holds.
#[tokio::test]
async fn ac03_a_send_completes_when_insert_fails() {
    let srv = Server::fixture();
    let store = FlakyStore::new(true);
    let fx = Fx::open_store(&srv.base, store.clone() as Arc<dyn HistoryStore>).await;
    let tab = sendrook_model::Id::new().to_string();
    let view = fx
        .send_tab(&tab, fx.ids.me)
        .await
        .unwrap_or_else(|e| panic!("send failed with {}", e.code()))
        .expect("send was cancelled");
    assert_eq!(view.status, 200);
    fx.idle().await;
    assert_eq!(write_failed(&fx, fx.ids.me), 1, "the insert never failed");
    assert_eq!(store.count().unwrap(), 0);
    assert_eq!(view_text(&fx.engine, &tab).await, r#"{"id":42}"#);
}

#[tokio::test]
async fn ac03_b_one_late_warning_on_the_finished_console_entry() {
    let srv = Server::fixture();
    let store = FlakyStore::new(true);
    store.close_gate();
    let fx = Fx::open_store(&srv.base, store.clone() as Arc<dyn HistoryStore>).await;
    let mut changes = fx.engine.subscribe_console();
    let (_, view) = fx.send(fx.ids.me).await;
    assert_eq!(
        view.status, 200,
        "send returned while the write was still pending"
    );
    let before = fx.engine.console_list(ConsoleFilter::default()).revision;
    assert_eq!(write_failed(&fx, fx.ids.me), 0);
    // The channel keeps only the latest change: a `Lagged` mark still leaves one queued.
    while !matches!(changes.try_recv(), Err(TryRecvError::Empty)) {}

    store.open_gate();
    fx.idle().await;
    assert_eq!(write_failed(&fx, fx.ids.me), 1);
    let after = fx.engine.console_list(ConsoleFilter::default()).revision;
    assert!(after > before, "revision {before} → {after}");
    let event = changes
        .try_recv()
        .expect("ConsoleChanged after the warning");
    assert!(event.revision > before);
}

#[tokio::test]
async fn ac03_c_healed_store_records_without_warning() {
    let srv = Server::fixture();
    let store = FlakyStore::new(true);
    let fx = Fx::open_store(&srv.base, store.clone() as Arc<dyn HistoryStore>).await;
    fx.send(fx.ids.me).await;
    fx.idle().await;
    assert_eq!(write_failed(&fx, fx.ids.me), 1);

    store.fail.store(false, Ordering::SeqCst);
    fx.send(fx.ids.login).await;
    let all = fx.all().await;
    assert_eq!(all.len(), 1, "{all:?}");
    assert_eq!(all[0].request_id, fx.ids.login);
    assert_eq!(write_failed(&fx, fx.ids.login), 0);
}
