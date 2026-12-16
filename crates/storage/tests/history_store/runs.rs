//! Run history table: migration from version 2, insert/get, listing, and retention per
//! group, kept apart from the request history.

use sendrook_model::{
    Diagnostic, RunKind, RunQuery, RunRecord, RunRecordOutcome, RunRecordReport, RunRecordSummary,
    RunSource,
};
use sendrook_storage::{NewRun, RUN_KEEP_DAYS, RUN_KEEP_PER_GROUP, SCHEMA_VERSION, StoreError};

use super::*;

const MIN: i64 = 60_000;

fn health() -> Id {
    id(7_000_001)
}

fn nightly() -> Id {
    id(7_000_002)
}

/// A passed runner run of collection `Smoke` in `cv-api`; tests adjust the rest.
fn summary(n: u64, at: i64) -> RunRecordSummary {
    RunRecordSummary {
        id: id(n),
        workspace_id: cv_api(),
        kind: RunKind::Collection,
        source: RunSource::Runner,
        monitor_id: None,
        target_name: "Smoke".to_owned(),
        environment_name: Some("dev".to_owned()),
        started_unix_ms: u64::try_from(at).unwrap(),
        duration_us: 1500,
        outcome: RunRecordOutcome::Passed,
        passed: 3,
        failed: 0,
        errors: 0,
    }
}

fn bare(summary: RunRecordSummary) -> NewRun {
    let (report_json, error_json) = (None, None);
    NewRun {
        summary,
        report_json,
        error_json,
    }
}

fn by_monitor(n: u64, monitor: Id, at: i64) -> NewRun {
    let mut s = summary(n, at);
    (s.source, s.monitor_id) = (RunSource::Monitor, Some(monitor));
    bare(s)
}

fn put(h: &History, run: NewRun, now: i64) {
    h.insert_run(run, now).unwrap();
}

fn has(h: &History, n: u64) -> bool {
    h.get_run(id(n)).unwrap().is_some()
}

fn ids(h: &History, ws: Id, monitor_id: Option<Id>, kind: Option<RunKind>, limit: u32) -> Vec<Id> {
    let q = RunQuery {
        monitor_id,
        kind,
        limit,
    };
    h.list_runs(ws, &q)
        .unwrap()
        .into_iter()
        .map(|s| s.id)
        .collect()
}

fn report() -> RunRecordReport {
    let totals = serde_json::json!({ "requests": 2, "passed": 2, "failed": 0, "errors": 0,
        "skipped": 0, "tests": 3, "tests_passed": 3, "tests_failed": 0 });
    serde_json::from_value(serde_json::json!({ "kind": "collection", "report": {
        "target": { "kind": "collection", "id": id(42).to_string(), "name": "Smoke" },
        "environment": "dev", "iteration_count": 1, "data_file": null, "data_rows": 0,
        "delay_ms": 0, "stop_on_failure": false, "request_ids": [], "started_unix_ms": NOW,
        "finished_unix_ms": NOW + 2, "duration_us": 1500, "iterations": [], "totals": totals,
        "cancelled": false, "stopped": false, "error": null } }))
    .unwrap()
}

#[test]
fn ac04_a_version_2_database_upgrades_to_3_and_keeps_entries() {
    assert_eq!(SCHEMA_VERSION, 3);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("history.sqlite");
    let before = {
        let h = History::open(&path).unwrap();
        for n in 1..=3u64 {
            let e = entry(n, cv_api(), "Me", "/me", NOW - n as i64);
            h.insert(e, &limits(), NOW).unwrap();
        }
        h.list(cv_api(), &super::query(None, 0)).unwrap().entries
    };
    let conn = rusqlite::Connection::open(&path).unwrap();
    conn.execute_batch("DROP TABLE IF EXISTS run; PRAGMA user_version = 2")
        .unwrap();
    drop(conn);
    assert_eq!(user_version(&path), 2);

    let h = History::open(&path).unwrap();
    assert_eq!(user_version(&path), SCHEMA_VERSION);
    assert_eq!(h.count().unwrap(), 3);
    assert_eq!(
        h.list(cv_api(), &super::query(None, 0)).unwrap().entries,
        before
    );
    put(&h, by_monitor(10, health(), NOW), NOW);
    assert_eq!(ids(&h, cv_api(), None, None, 0), [id(10)]);
}

#[test]
fn ac04_b_get_run_returns_the_inserted_record() {
    let h = History::memory().unwrap();
    let (ok, report) = (summary(1, NOW), report());
    let report_json = Some(serde_json::to_string(&report).unwrap());
    put(
        &h,
        NewRun {
            summary: ok.clone(),
            report_json,
            error_json: None,
        },
        NOW,
    );

    let mut bad = summary(2, NOW);
    (bad.kind, bad.outcome) = (RunKind::Load, RunRecordOutcome::Error);
    let diag = Diagnostic::new("run.target_missing", "target is gone");
    let error_json = Some(serde_json::to_string(&diag).unwrap());
    put(
        &h,
        NewRun {
            summary: bad.clone(),
            report_json: None,
            error_json,
        },
        NOW,
    );

    let want = RunRecord {
        summary: ok,
        report: Some(report),
        error: None,
    };
    assert_eq!(h.get_run(id(1)).unwrap(), Some(want));
    let want = RunRecord {
        summary: bad,
        report: None,
        error: Some(diag),
    };
    assert_eq!(h.get_run(id(2)).unwrap(), Some(want));
}

#[test]
fn a_trust_error_recorded_before_commands_were_counted_reads_as_zero_commands() {
    let h = History::memory().unwrap();
    let mut bad = summary(1, NOW);
    bad.outcome = RunRecordOutcome::Error;
    let old = Diagnostic::new("workspace.trust_required", "ops-api has 1 script")
        .arg("name", "ops-api")
        .arg("total", "1");
    let error_json = Some(serde_json::to_string(&old).unwrap());
    put(
        &h,
        NewRun {
            summary: bad,
            report_json: None,
            error_json,
        },
        NOW,
    );

    let got = h.get_run(id(1)).unwrap().unwrap().error.unwrap();
    assert_eq!(got.args.get("commands").map(String::as_str), Some("0"));
    assert_eq!(got.args.get("total").map(String::as_str), Some("1"));
}

#[test]
fn ac04_c_list_runs_newest_first_with_filters_and_limits() {
    let h = History::memory().unwrap();
    put(&h, by_monitor(1, health(), NOW - 3 * MIN), NOW);
    put(&h, by_monitor(2, nightly(), NOW - MIN), NOW);
    put(&h, by_monitor(3, health(), NOW - MIN), NOW);
    let mut load = summary(4, NOW - 2 * MIN);
    load.kind = RunKind::Load;
    put(&h, bare(load), NOW);
    let mut other = summary(5, NOW);
    other.workspace_id = billing();
    put(&h, bare(other), NOW);

    let all = ids(&h, cv_api(), None, None, 0);
    assert_eq!(
        all,
        [id(3), id(2), id(4), id(1)],
        "newest first, ties by id"
    );
    assert_eq!(ids(&h, cv_api(), Some(health()), None, 0), [id(3), id(1)]);
    assert_eq!(ids(&h, cv_api(), None, Some(RunKind::Load), 0), [id(4)]);
    assert_eq!(ids(&h, billing(), None, None, 0), [id(5)]);
}

#[test]
fn ac04_c_limit_zero_is_50_and_caps_at_200() {
    let h = History::memory().unwrap();
    for g in 0..3u64 {
        for i in 0..90u64 {
            let at = NOW - (i * 3 + g) as i64 * MIN;
            put(
                &h,
                by_monitor(100 + g * 1000 + i, id(8_000_000 + g), at),
                NOW,
            );
        }
    }
    let first = h.list_runs(
        cv_api(),
        &RunQuery {
            monitor_id: None,
            kind: None,
            limit: 0,
        },
    );
    let starts: Vec<u64> = first.unwrap().iter().map(|s| s.started_unix_ms).collect();
    assert_eq!(starts.len(), 50);
    assert!(starts.windows(2).all(|w| w[0] >= w[1]), "not newest first");
    assert_eq!(ids(&h, cv_api(), None, None, 500).len(), 200);
}

#[test]
fn ac04_d_keeps_100_newest_per_monitor() {
    assert_eq!(RUN_KEEP_PER_GROUP, 100);
    let h = History::memory().unwrap();
    for n in 0..3 {
        put(
            &h,
            by_monitor(5000 + n, nightly(), NOW - (200 + n as i64) * MIN),
            NOW,
        );
    }
    for n in 0..101u64 {
        put(
            &h,
            by_monitor(1000 + n, health(), NOW - (100 - n as i64) * MIN),
            NOW,
        );
    }
    let kept = ids(&h, cv_api(), Some(health()), None, 200);
    assert_eq!(kept.len(), 100);
    assert!(!has(&h, 1000), "oldest run kept");
    assert_eq!(ids(&h, cv_api(), Some(nightly()), None, 200).len(), 3);
}

// Runs without a monitor are grouped by workspace, kind and target name.
#[test]
fn ac04_d_group_without_monitor_is_workspace_kind_and_target() {
    let h = History::memory().unwrap();
    let old = NOW - 300 * MIN;
    let mut load = summary(1, old);
    load.kind = RunKind::Load;
    let mut elsewhere = summary(2, old);
    elsewhere.workspace_id = billing();
    let mut target = summary(3, old);
    target.target_name = "Other".to_owned();
    for s in [load, elsewhere, target] {
        put(&h, bare(s), NOW);
    }
    for n in 0..101u64 {
        put(
            &h,
            bare(summary(1000 + n, NOW - (100 - n as i64) * MIN)),
            NOW,
        );
    }
    assert!(!has(&h, 1000), "oldest run kept");
    assert!(has(&h, 1001));
    for other in [1, 2, 3] {
        assert!(has(&h, other), "run {other} of another group pruned");
    }
}

#[test]
fn ac04_e_runs_older_than_30_days_are_dropped() {
    assert_eq!(RUN_KEEP_DAYS, 30);
    let h = History::memory().unwrap();
    let (old, young) = (NOW - 31 * DAY, NOW - 29 * DAY);
    put(&h, by_monitor(1, health(), old), old);
    put(&h, by_monitor(2, health(), young), young);
    assert_eq!(h.prune_runs(NOW).unwrap(), 1);
    assert!(!has(&h, 1));
    assert!(has(&h, 2));

    put(&h, by_monitor(3, nightly(), old), old);
    put(&h, by_monitor(4, nightly(), NOW), NOW);
    assert!(!has(&h, 3), "insert_run did not prune");
    assert!(has(&h, 2));
}

#[test]
fn ac04_f_request_and_run_retention_are_separate() {
    let h = History::memory().unwrap();
    seeded(&h);
    let revision = h.revision();
    put(&h, by_monitor(1, health(), NOW), NOW);
    assert_eq!(
        h.revision(),
        revision,
        "run insert moved the request revision"
    );

    h.prune(NOW + 400 * DAY, &limits()).unwrap();
    h.clear(None).unwrap();
    assert_eq!(h.count().unwrap(), 0);
    assert!(has(&h, 1), "request retention removed a run");

    seeded(&h);
    assert_eq!(h.prune_runs(NOW + 40 * DAY).unwrap(), 1);
    assert_eq!(h.count().unwrap(), 5);
}

#[test]
fn ac04_g_unknown_run_is_none_and_version_4_is_too_new() {
    let h = History::memory().unwrap();
    assert_eq!(h.get_run(id(999)).unwrap(), None);

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("history.sqlite");
    drop(History::open(&path).unwrap());
    let conn = rusqlite::Connection::open(&path).unwrap();
    conn.execute_batch("PRAGMA user_version = 4").unwrap();
    drop(conn);
    let before = std::fs::read(&path).unwrap();
    let err = History::open(&path).err().expect("version 4 is refused");
    assert!(matches!(err, StoreError::TooNew { .. }), "{err:?}");
    assert_eq!(err.code(), "history.too_new");
    assert_eq!(std::fs::read(&path).unwrap(), before, "file was modified");
}
