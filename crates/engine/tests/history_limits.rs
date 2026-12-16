//! History limits and ordering under load: ids in send order, a send in flight while
//! the limit drops, a lower limit pruning off the calling thread and a hand-edited
//! settings file with limits out of range. Fixtures live in `history_limits_support`.

#[path = "history_limits_support/mod.rs"]
mod support;

use std::sync::Arc;
use std::thread;

use sendrook_model::{HistoryCursor, HistoryQuery, HistorySettings};
use sendrook_storage::HistoryStore;
use support::*;
use tokio::sync::Notify;

/// Entries sent in the same millisecond are ordered by id, so ids follow the order the
/// sends started in, not the order their writes finish in.
#[tokio::test]
async fn ids_follow_the_send_order_even_when_an_earlier_send_finishes_last() {
    // AC-07.d
    let arrived = Arc::new(Notify::new());
    let srv = slow_server(arrived.clone());
    let slow = request("Slow", "GET", "{{baseUrl}}/slow");
    let fast = request("Fast", "GET", "{{baseUrl}}/fast");
    let (slow_id, fast_id) = (slow.id, fast.id);
    let fx = Hx::open_extra(&srv.base, vec![slow, fast]).await;
    tokio::join!(fx.send(slow_id), async {
        arrived.notified().await;
        fx.send(fast_id).await;
        fx.idle().await;
    });
    let all = fx.all().await;
    assert_eq!(names(&all), ["Fast", "Slow"]);
    let (fast_entry, slow_entry) = (&all[0], &all[1]);
    assert!(
        slow_entry.id < fast_entry.id,
        "the earlier send has the smaller id: {} vs {}",
        slow_entry.id,
        fast_entry.id
    );
}

/// Entries sharing one millisecond, paged 2 at a time through `next`: each appears
/// exactly once, newest (largest id) first.
#[tokio::test]
async fn the_cursor_pages_entries_of_the_same_millisecond_by_id() {
    // AC-07.d cursor
    let srv = fixture();
    let store = PruneThreads::new();
    let fx = Hx::open_store(&srv.base, store.clone() as Arc<dyn HistoryStore>).await;
    let mut ids = seed_same_ms(&store.inner, fx.ids.workspace, 7, now_ms());
    ids.sort_by(|a, b| b.cmp(a));
    let (mut seen, mut before) = (vec![], None::<HistoryCursor>);
    loop {
        let query = HistoryQuery {
            text: None,
            request_id: None,
            before: before.take(),
            limit: 2,
        };
        let page = fx.engine.history_list(query).await.unwrap();
        assert!(page.entries.len() <= 2, "page over the limit");
        seen.extend(page.entries.iter().map(|e| e.id));
        before = page.next;
        if before.is_none() {
            break;
        }
    }
    assert_eq!(seen, ids, "every entry once, id desc");
}

/// 20 back-to-back sends to an instant endpoint, mostly within one millisecond: the
/// list (newest first) is exactly the reverse send order, ids strictly decreasing.
#[tokio::test]
async fn rapid_sends_get_increasing_ids_in_send_order() {
    // AC-07.d same ms
    let srv = fixture();
    let reqs: Vec<_> = (0..20)
        .map(|i| request(&format!("R{i}"), "GET", "{{baseUrl}}/fast"))
        .collect();
    let mut sent: Vec<_> = reqs.iter().map(|r| r.id).collect();
    let fx = Hx::open_extra(&srv.base, reqs).await;
    for &id in &sent {
        fx.send(id).await;
    }
    fx.idle().await;
    let query = HistoryQuery {
        text: None,
        request_id: None,
        before: None,
        limit: 50,
    };
    let all = fx.engine.history_list(query).await.unwrap().entries;
    assert!(
        all.windows(2).all(|w| w[0].id > w[1].id),
        "ids not strictly decreasing: {:?}",
        names(&all)
    );
    sent.reverse();
    let listed: Vec<_> = all.iter().map(|e| e.request_id).collect();
    assert_eq!(listed, sent, "list order is the reverse send order");
}

#[tokio::test]
async fn a_send_in_flight_when_max_entries_drops_respects_the_new_limit() {
    // AC-06 write path
    let arrived = Arc::new(Notify::new());
    let srv = slow_server(arrived.clone());
    let slow = request("Slow", "GET", "{{baseUrl}}/slow");
    let slow_id = slow.id;
    let fx = Hx::open_extra(&srv.base, vec![slow]).await;
    for _ in 0..3 {
        fx.send(fx.ids.me).await;
    }
    assert_eq!(fx.all().await.len(), 3);
    tokio::join!(fx.send(slow_id), async {
        arrived.notified().await;
        fx.set_settings(|s| s.history.max_entries = 2).unwrap();
    });
    let all = fx.all().await;
    assert!(all.len() <= 2, "{} entries: {:?}", all.len(), names(&all));
    assert_eq!(all[0].request_id, slow_id, "the newest entry is kept");
}

/// The prune a lower limit triggers runs off the caller's (async) thread; waiting for
/// the history to be idle sees it done.
#[tokio::test]
async fn lowering_a_limit_prunes_off_the_calling_thread() {
    // D9 prune off-thread
    let srv = fixture();
    let store = PruneThreads::new();
    let fx = Hx::open_store(&srv.base, store.clone() as Arc<dyn HistoryStore>).await;
    seed(&store.inner, fx.ids.workspace, 5);
    fx.set_settings(|s| s.history.max_entries = 2).unwrap();
    fx.idle().await;
    let threads = store.threads.lock().unwrap().clone();
    assert!(!threads.is_empty(), "no prune ran");
    let caller = thread::current().id();
    assert!(
        threads.iter().all(|t| *t != caller),
        "pruned on the calling thread"
    );
    assert_eq!(fx.list().await.len(), 2);
}

/// A hand-edited `settings.json` with a history limit out of range: the history limits
/// fall back to their defaults with `settings.invalid_history_limit`, the rest of the
/// file still applies, no entry is lost and other settings can still be changed.
#[tokio::test]
async fn invalid_history_limits_in_the_settings_file_fall_back_to_the_defaults() {
    // AC-06 load defaults
    let srv = fixture();
    let cases = [
        ("max_entries", serde_json::json!({ "max_entries": 0 })),
        ("max_days", serde_json::json!({ "max_days": 0 })),
        (
            "max_body_bytes",
            serde_json::json!({ "max_body_bytes": 10 }),
        ),
        ("per_request", serde_json::json!({ "per_request": 0 })),
        ("per_request", serde_json::json!({ "per_request": 51 })),
    ];
    for (field, history) in cases {
        let fx = Hx::open_settings_file(&srv.base, history).await;
        let err = fx
            .engine
            .shared()
            .settings_error()
            .unwrap_or_else(|| panic!("{field}: no warning"));
        assert_eq!(err.code(), "settings.invalid_history_limit", "{field}");
        assert_eq!(
            err.args().get("field").map(String::as_str),
            Some(field),
            "{field}"
        );
        let user = fx.engine.user_settings();
        assert_eq!(user.history, HistorySettings::default(), "{field}");
        assert_eq!(user.editor_font_size, 15, "{field}");
        assert_eq!(fx.list().await.len(), 3, "{field}: entries lost");

        fx.send(fx.ids.me).await;
        assert_eq!(fx.all().await.len(), 4, "{field}: the new entry is kept");

        fx.set_settings(|s| s.editor_font_size = 16)
            .unwrap_or_else(|e| panic!("{field}: {}", e.code()));
    }
}
