//! Run history table of `sendrook_storage::History` (`ac04_*`). The migration test opens the older
//! `fixtures/history-v1.sqlite` (this binary has no SQLite driver to write a version-2
//! file); the exact version 2 → 3 step is covered by `sendrook-storage`
//! `history_store/runs.rs` `ac04_a_*`.

use std::fs;
use std::path::{Path, PathBuf};

use sendrook_model::{
    Diagnostic, HistorySettings, Id, RunKind, RunQuery, RunRecord, RunRecordOutcome,
    RunRecordReport, RunRecordSummary, RunSource,
};
use sendrook_storage::{History, NewRun, SCHEMA_VERSION};

use super::support::*;

const NOW: u64 = 1_797_178_500_000;

fn user_version(path: &Path) -> i64 {
    let b = fs::read(path).unwrap();
    i64::from(u32::from_be_bytes([b[60], b[61], b[62], b[63]]))
}

fn db() -> (tempfile::TempDir, PathBuf, History) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("history.sqlite");
    let h = History::open(&path).unwrap();
    (dir, path, h)
}

fn summary(ws: Id, monitor: Option<Id>, target: &str, at: u64) -> RunRecordSummary {
    RunRecordSummary {
        id: Id::new(),
        workspace_id: ws,
        kind: RunKind::Collection,
        source: if monitor.is_some() {
            RunSource::Monitor
        } else {
            RunSource::Runner
        },
        monitor_id: monitor,
        target_name: target.into(),
        environment_name: Some("Production".into()),
        started_unix_ms: at,
        duration_us: 9_000,
        outcome: RunRecordOutcome::Passed,
        passed: 1,
        failed: 0,
        errors: 0,
    }
}

fn put(h: &History, s: &RunRecordSummary, now: u64) {
    let run = NewRun {
        summary: s.clone(),
        report_json: None,
        error_json: None,
    };
    h.insert_run(run, now as i64).unwrap();
}

fn query(monitor_id: Option<Id>, kind: Option<RunKind>, limit: u32) -> RunQuery {
    RunQuery {
        monitor_id,
        kind,
        limit,
    }
}

fn ids(list: &[RunRecordSummary]) -> Vec<Id> {
    list.iter().map(|s| s.id).collect()
}

#[test]
fn ac04_a_older_database_upgrades_and_keeps_entries() {
    assert_eq!(SCHEMA_VERSION, 3);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("history.sqlite");
    fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/acceptance_m5a/fixtures/history-v1.sqlite"),
        &path,
    )
    .unwrap();
    assert!(user_version(&path) < SCHEMA_VERSION);
    // Closing checkpoints the WAL so the header holds the new version.
    drop(History::open(&path).unwrap());
    assert_eq!(user_version(&path), SCHEMA_VERSION);
    let h = History::open(&path).unwrap();
    assert_eq!(h.count().unwrap(), 1);
    let s = summary(Id::new(), None, "Team API", NOW);
    put(&h, &s, NOW);
    assert_eq!(h.get_run(s.id).unwrap().map(|r| r.summary), Some(s));
}

#[test]
fn ac04_b_insert_then_get_returns_the_record() {
    let (_d, _p, h) = db();
    let s = summary(Id::new(), Some(Id::new()), "Auth › Me", NOW - 1000);
    let report = RunRecordReport::Load(spike());
    // A record in the current shape (the trust error counts local commands since
    // M7B), so it reads back unchanged.
    let error = Diagnostic::new("workspace.trust_required", "m").arg("commands", "0");
    let run = NewRun {
        summary: s.clone(),
        report_json: Some(serde_json::to_string(&report).unwrap()),
        error_json: Some(serde_json::to_string(&error).unwrap()),
    };
    h.insert_run(run, NOW as i64).unwrap();
    let want = RunRecord {
        summary: s.clone(),
        report: Some(report),
        error: Some(error),
    };
    assert_eq!(h.get_run(s.id).unwrap(), Some(want));
}

#[test]
fn ac04_c_list_newest_first_filters_and_limits() {
    let (_d, _p, h) = db();
    let (ws, other, health) = (Id::new(), Id::new(), Id::new());
    let mut all = vec![];
    for n in 0..30u64 {
        let s = summary(ws, Some(health), "Auth › Me", NOW - DAY_MS + n * MINUTE_MS);
        put(&h, &s, NOW);
        all.push(s);
    }
    let mut load = summary(ws, None, "Team API › Orders", NOW - 10);
    (load.kind, load.source) = (RunKind::Load, RunSource::Load);
    put(&h, &load, NOW);
    for g in 0..5u64 {
        for n in 0..50u64 {
            let at = NOW - 2 * DAY_MS + (g * 50 + n) * 1000;
            put(&h, &summary(ws, None, &format!("T{g}"), at), NOW);
        }
    }
    put(&h, &summary(other, None, "Elsewhere", NOW - 5), NOW);

    let mine = h.list_runs(ws, &query(Some(health), None, 200)).unwrap();
    let mut want = ids(&all);
    want.reverse();
    assert_eq!(ids(&mine), want);
    let loads = h
        .list_runs(ws, &query(None, Some(RunKind::Load), 0))
        .unwrap();
    assert_eq!(ids(&loads), [load.id]);
    let page = h.list_runs(ws, &query(None, None, 0)).unwrap();
    assert_eq!(page.len(), 50);
    assert_eq!(page[0].id, load.id);
    assert!(
        page.windows(2)
            .all(|w| w[0].started_unix_ms >= w[1].started_unix_ms)
    );
    assert_eq!(h.list_runs(ws, &query(None, None, 500)).unwrap().len(), 200);
    assert!(
        h.list_runs(ws, &query(None, None, 200))
            .unwrap()
            .iter()
            .all(|s| s.workspace_id == ws)
    );
}

#[test]
fn ac04_d_keeps_100_per_monitor() {
    let (_d, _p, h) = db();
    let (ws, health, nightly) = (Id::new(), Id::new(), Id::new());
    let night: Vec<_> = (0..3u64)
        .map(|n| summary(ws, Some(nightly), "Team API", NOW - DAY_MS + n))
        .collect();
    for s in &night {
        put(&h, s, NOW);
    }
    let runs: Vec<_> = (0..101u64)
        .map(|n| {
            summary(
                ws,
                Some(health),
                "Auth › Me",
                NOW - 200 * MINUTE_MS + n * MINUTE_MS,
            )
        })
        .collect();
    for s in &runs {
        put(&h, s, NOW);
    }
    h.prune_runs(NOW as i64).unwrap();
    let kept = h.list_runs(ws, &query(Some(health), None, 200)).unwrap();
    assert_eq!(kept.len(), 100);
    assert_eq!(h.get_run(runs[0].id).unwrap(), None);
    assert!(h.get_run(runs[1].id).unwrap().is_some());
    assert_eq!(
        h.list_runs(ws, &query(Some(nightly), None, 200))
            .unwrap()
            .len(),
        3
    );
}

#[test]
fn ac04_e_older_than_30_days_is_pruned() {
    let (_d, _p, h) = db();
    let ws = Id::new();
    let old = summary(ws, Some(Id::new()), "Auth › Me", NOW - 31 * DAY_MS);
    let young = summary(ws, Some(Id::new()), "Auth › Me", NOW - 29 * DAY_MS);
    put(&h, &old, old.started_unix_ms);
    put(&h, &young, young.started_unix_ms);
    h.prune_runs(NOW as i64).unwrap();
    assert_eq!(h.get_run(old.id).unwrap(), None);
    assert!(h.get_run(young.id).unwrap().is_some());

    let late = summary(ws, Some(Id::new()), "Auth › Me", NOW - 31 * DAY_MS);
    put(&h, &late, NOW);
    assert_eq!(h.get_run(late.id).unwrap(), None);
}

#[test]
fn ac04_f_request_history_and_runs_are_apart() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("history.sqlite");
    fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/acceptance_m5a/fixtures/history-v1.sqlite"),
        &path,
    )
    .unwrap();
    let h = History::open(&path).unwrap();
    let entries = h.count().unwrap();
    let s = summary(Id::new(), Some(Id::new()), "Auth › Me", NOW);
    put(&h, &s, NOW);
    h.prune_runs(NOW as i64 + 365 * DAY_MS as i64).unwrap();
    assert_eq!(h.count().unwrap(), entries);

    let s = summary(Id::new(), Some(Id::new()), "Auth › Me", NOW);
    put(&h, &s, NOW);
    h.prune(
        NOW as i64 + 365 * DAY_MS as i64,
        &HistorySettings::default(),
    )
    .unwrap();
    h.clear(None).unwrap();
    assert_eq!(h.count().unwrap(), 0);
    assert!(h.get_run(s.id).unwrap().is_some());
}

#[test]
fn ac04_g_unknown_id_and_newer_database() {
    let (_d, path, h) = db();
    assert_eq!(h.get_run(Id::new()).unwrap(), None);
    drop(h);
    let mut bytes = fs::read(&path).unwrap();
    bytes[60..64].copy_from_slice(&4u32.to_be_bytes());
    fs::write(&path, &bytes).unwrap();
    let e = History::open(&path)
        .err()
        .expect("a newer database must not open");
    assert_eq!(e.code(), "history.too_new");
    assert_eq!(fs::read(&path).unwrap(), bytes);
}
