//! AC-06: retention over every workspace — `max_entries` (oldest first), `max_days`
//! (on insert and when the database opens), lowering a limit through the settings,
//! out-of-range limits refused, FTS rows removed with their entries.

use std::sync::Arc;

use sendrook_model::{HistorySettings, Id};
use sendrook_storage::{History, HistoryStore};

use crate::m4b::common::*;

#[test]
fn ac06_a_total_capped_across_workspaces_oldest_first() {
    let h = History::memory().unwrap();
    let (cv, billing) = (Id::new(), Id::new());
    let end = now_ms();
    // 3 000 `cv-api` entries, then 2 001 `billing` entries, all one second apart.
    let cv_ids = seed(&h, cv, 3_000, end - 2_001 * 1_000);
    let billing_ids = seed(&h, billing, 2_001, end);
    assert_eq!(h.count().unwrap(), 5_000);
    assert!(h.get(cv_ids[0]).unwrap().is_none(), "oldest entry kept");
    assert!(h.get(cv_ids[1]).unwrap().is_some());
    assert!(h.get(*billing_ids.last().unwrap()).unwrap().is_some());
    assert_eq!(h.stats(cv).unwrap().entries, 2_999);
    assert_eq!(h.stats(billing).unwrap().entries, 2_001);
}

#[test]
fn ac06_b_entries_older_than_max_days_go_on_insert() {
    let h = History::memory().unwrap();
    let ws = Id::new();
    let now = now_ms();
    let old = entry(ws, Id::new(), "Old", "http://h/old", now - 31 * DAY_MS);
    let old_id = old.id;
    h.insert(old, &limits(), now - 31 * DAY_MS).unwrap();
    assert!(h.get(old_id).unwrap().is_some());
    h.insert(
        entry(ws, Id::new(), "New", "http://h/new", now),
        &limits(),
        now,
    )
    .unwrap();
    assert!(h.get(old_id).unwrap().is_none(), "31-day-old entry kept");
    assert_eq!(h.count().unwrap(), 1);
}

#[tokio::test]
async fn ac06_b_c_open_prunes_31_days_keeps_29_days_23_hours() {
    let srv = Server::fixture();
    let data = tempfile::tempdir().unwrap();
    let (ws, ids) = cv_api(&srv.base, vec![]);
    let now = now_ms();
    let (old, kept) = {
        let h = History::open(&data.path().join("history.sqlite")).unwrap();
        let t_old = now - 31 * DAY_MS;
        let t_kept = now - 29 * DAY_MS - 23 * HOUR_MS;
        let a = entry(ws.id, ids.me, "Me", "http://h/me-old", t_old);
        let b = entry(ws.id, ids.me, "Me", "http://h/me-kept", t_kept);
        let ids = (a.id, b.id);
        h.insert(a, &limits(), t_old).unwrap();
        h.insert(b, &limits(), t_kept).unwrap();
        ids
    };
    let fx = Fx::open_in((ws, ids), data).await;
    let all: Vec<Id> = fx.all().await.iter().map(|e| e.id).collect();
    assert_eq!(all, vec![kept], "31-day-old {old} kept on open");
}

#[tokio::test]
async fn ac06_d_lowering_max_entries_prunes_before_returning() {
    let srv = Server::fixture();
    let h = Arc::new(History::memory().unwrap());
    let fx = Fx::open_store(&srv.base, h.clone() as Arc<dyn HistoryStore>).await;
    let ids = seed(&h, fx.ids.workspace, 150, now_ms());
    assert_eq!(list_all(&fx.engine, None).await.len(), 150);

    let snap = fx.engine.user_settings_snapshot();
    let mut settings = snap.settings;
    settings.history.max_entries = 100;
    fx.engine
        .set_user_settings_checked(settings, snap.revision)
        .unwrap();
    // The new limit prunes in the background; `history_idle` returns once that is done.
    fx.engine.history_idle().await;
    let left: Vec<Id> = list_all(&fx.engine, None)
        .await
        .iter()
        .map(|e| e.id)
        .collect();
    let newest: Vec<Id> = ids.iter().rev().take(100).copied().collect();
    assert_eq!(left, newest);
}

#[tokio::test]
async fn ac06_e_out_of_range_limits_are_refused() {
    let srv = Server::fixture();
    let fx = Fx::open(&srv.base).await;
    type Case = (&'static str, fn(&mut HistorySettings), u64, u64);
    let cases: [Case; 4] = [
        ("max_days", |h| h.max_days = 0, 1, 365),
        ("per_request", |h| h.per_request = 1, 2, 50),
        ("max_entries", |h| h.max_entries = 50_001, 1, 50_000),
        (
            "max_body_bytes",
            |h| h.max_body_bytes = 512,
            1_024,
            10_485_760,
        ),
    ];
    for (field, set, min, max) in cases {
        let snap = fx.engine.user_settings_snapshot();
        let mut settings = snap.settings.clone();
        set(&mut settings.history);
        let err = match fx.engine.set_user_settings_checked(settings, snap.revision) {
            Ok(_) => panic!("{field} out of range accepted"),
            Err(e) => e,
        };
        assert_eq!(err.code(), "settings.invalid_history_limit", "{field}");
        let args = err.args();
        assert_eq!(args.get("field").map(String::as_str), Some(field));
        assert_eq!(args.get("min"), Some(&min.to_string()), "{field}");
        assert_eq!(args.get("max"), Some(&max.to_string()), "{field}");
        let after = fx.engine.user_settings_snapshot();
        assert_eq!(after.revision, snap.revision, "{field}: revision moved");
        assert_eq!(after.settings, snap.settings, "{field}: settings changed");
    }
}

#[test]
fn ac06_f_pruned_text_is_no_longer_found() {
    let h = History::memory().unwrap();
    let ws = Id::new();
    let now = now_ms();
    let old = entry(ws, Id::new(), "Gone", "http://h/zqxuniq", now - 40 * DAY_MS);
    h.insert(old, &limits(), now - 40 * DAY_MS).unwrap();
    assert_eq!(
        h.list(ws, &query(Some("zqxuniq"))).unwrap().entries.len(),
        1
    );
    h.prune(now, &limits()).unwrap();
    assert!(
        h.list(ws, &query(Some("zqxuniq")))
            .unwrap()
            .entries
            .is_empty()
    );
}
