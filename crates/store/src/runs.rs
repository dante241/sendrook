//! Run history: one row per collection or load run, with its report, kept apart from the
//! request history and pruned per group.

use rusqlite::{OptionalExtension, Row, Transaction, params};
use sendrook_model::{
    Diagnostic, Id, RunKind, RunQuery, RunRecord, RunRecordOutcome, RunRecordSummary, RunSource,
};

use crate::StoreError;
use crate::history::{
    DAY_MS, DEFAULT_LIMIT, History, MAX_LIMIT, conversion, id_at, opt_id, to_i64, u64_at,
};

/// Runs kept per group (a monitor, or one target of one kind in one workspace).
pub const RUN_KEEP_PER_GROUP: u64 = 100;
/// Runs older than this many days are dropped.
pub const RUN_KEEP_DAYS: i64 = 30;

const SUMMARY_COLUMNS: &str = "id, workspace_id, kind, source, monitor_id, target_name, \
    environment_name, started_unix_ms, duration_us, outcome, passed, failed, errors";

/// A run to record; `report_json` is a serialized `RunRecordReport`, `error_json` a
/// serialized `Diagnostic`. Values are stored as given.
#[derive(Debug, Clone)]
pub struct NewRun {
    pub summary: RunRecordSummary,
    pub report_json: Option<String>,
    pub error_json: Option<String>,
}

impl History {
    /// Records a run, then prunes the run history in the same transaction.
    pub fn insert_run(&self, run: NewRun, now_ms: i64) -> Result<(), StoreError> {
        let s = &run.summary;
        let mut conn = self.lock();
        let tx = conn.transaction()?;
        tx.execute(
            &format!(
                "INSERT INTO run ({SUMMARY_COLUMNS}, report_json, error_json) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)"
            ),
            params![
                s.id.to_string(),
                s.workspace_id.to_string(),
                kind_text(s.kind),
                source_text(s.source),
                s.monitor_id.map(|id| id.to_string()),
                s.target_name,
                s.environment_name,
                to_i64(s.started_unix_ms),
                to_i64(s.duration_us),
                outcome_text(s.outcome),
                s.passed,
                s.failed,
                s.errors,
                run.report_json,
                run.error_json,
            ],
        )?;
        prune_in(&tx, now_ms)?;
        tx.commit()?;
        Ok(())
    }

    /// Runs of one workspace, newest first; `limit` 0 means 50, at most 200.
    pub fn list_runs(
        &self,
        workspace_id: Id,
        query: &RunQuery,
    ) -> Result<Vec<RunRecordSummary>, StoreError> {
        let limit = match query.limit {
            0 => DEFAULT_LIMIT,
            n => n.min(MAX_LIMIT),
        };
        let conn = self.lock();
        let mut stmt = conn.prepare(&format!(
            "SELECT {SUMMARY_COLUMNS} FROM run WHERE workspace_id = ?1 \
             AND (?2 IS NULL OR monitor_id = ?2) AND (?3 IS NULL OR kind = ?3) \
             ORDER BY started_unix_ms DESC, id DESC LIMIT ?4"
        ))?;
        let rows = stmt.query_map(
            params![
                workspace_id.to_string(),
                query.monitor_id.map(|id| id.to_string()),
                query.kind.map(kind_text),
                limit,
            ],
            summary,
        )?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// The recorded run with its report and error, if it exists.
    pub fn get_run(&self, id: Id) -> Result<Option<RunRecord>, StoreError> {
        let row = self
            .lock()
            .query_row(
                &format!(
                    "SELECT {SUMMARY_COLUMNS}, report_json, error_json FROM run WHERE id = ?1"
                ),
                [id.to_string()],
                |r| {
                    let report: Option<String> = r.get(13)?;
                    let error: Option<String> = r.get(14)?;
                    Ok((summary(r)?, report, error))
                },
            )
            .optional()?;
        let Some((summary, report, error)) = row else {
            return Ok(None);
        };
        let error: Option<Diagnostic> = error.as_deref().map(serde_json::from_str).transpose()?;
        Ok(Some(RunRecord {
            summary,
            report: report.as_deref().map(serde_json::from_str).transpose()?,
            error: error.map(upgrade_error),
        }))
    }

    /// Drops runs older than `RUN_KEEP_DAYS`, then all but the newest `RUN_KEEP_PER_GROUP`
    /// of each group. Returns the number of runs removed.
    pub fn prune_runs(&self, now_ms: i64) -> Result<u64, StoreError> {
        let mut conn = self.lock();
        let tx = conn.transaction()?;
        let removed = prune_in(&tx, now_ms)?;
        tx.commit()?;
        Ok(removed)
    }
}

/// Runs recorded before local MCP commands were counted carry a trust error without
/// `commands`; the sentence selects on it, so such a record reads as zero commands.
fn upgrade_error(mut e: Diagnostic) -> Diagnostic {
    if e.code == "workspace.trust_required" {
        e.args
            .entry("commands".into())
            .or_insert_with(|| "0".into());
    }
    e
}

/// A group is the monitor when there is one, else workspace, kind and target name.
fn prune_in(tx: &Transaction<'_>, now_ms: i64) -> Result<u64, StoreError> {
    let cutoff = now_ms.saturating_sub(RUN_KEEP_DAYS.saturating_mul(DAY_MS));
    let removed = tx.execute(
        "DELETE FROM run WHERE started_unix_ms < ?1 OR rowid IN ( \
           SELECT rowid FROM ( \
             SELECT rowid, row_number() OVER ( \
               PARTITION BY monitor_id, \
                 iif(monitor_id IS NULL, workspace_id, NULL), \
                 iif(monitor_id IS NULL, kind, NULL), \
                 iif(monitor_id IS NULL, target_name, NULL) \
               ORDER BY started_unix_ms DESC, id DESC) AS n \
             FROM run) \
           WHERE n > ?2)",
        params![cutoff, to_i64(RUN_KEEP_PER_GROUP)],
    )?;
    Ok(removed as u64)
}

fn kind_text(kind: RunKind) -> &'static str {
    match kind {
        RunKind::Collection => "collection",
        RunKind::Load => "load",
    }
}

fn source_text(source: RunSource) -> &'static str {
    match source {
        RunSource::Runner => "runner",
        RunSource::Monitor => "monitor",
        RunSource::Load => "load",
    }
}

fn outcome_text(outcome: RunRecordOutcome) -> &'static str {
    match outcome {
        RunRecordOutcome::Passed => "passed",
        RunRecordOutcome::Failed => "failed",
        RunRecordOutcome::Error => "error",
        RunRecordOutcome::Cancelled => "cancelled",
    }
}

fn unknown(idx: usize, text: &str) -> rusqlite::Error {
    conversion(idx, format!("unknown value `{text}`"))
}

/// Maps a row selected with `SUMMARY_COLUMNS`.
fn summary(r: &Row<'_>) -> rusqlite::Result<RunRecordSummary> {
    let kind = match r.get::<_, String>(2)?.as_str() {
        "collection" => RunKind::Collection,
        "load" => RunKind::Load,
        other => return Err(unknown(2, other)),
    };
    let source = match r.get::<_, String>(3)?.as_str() {
        "runner" => RunSource::Runner,
        "monitor" => RunSource::Monitor,
        "load" => RunSource::Load,
        other => return Err(unknown(3, other)),
    };
    let outcome = match r.get::<_, String>(9)?.as_str() {
        "passed" => RunRecordOutcome::Passed,
        "failed" => RunRecordOutcome::Failed,
        "error" => RunRecordOutcome::Error,
        "cancelled" => RunRecordOutcome::Cancelled,
        other => return Err(unknown(9, other)),
    };
    Ok(RunRecordSummary {
        id: id_at(r, 0)?,
        workspace_id: id_at(r, 1)?,
        kind,
        source,
        monitor_id: opt_id(r, 4)?,
        target_name: r.get(5)?,
        environment_name: r.get(6)?,
        started_unix_ms: u64_at(r, 7)?,
        duration_us: u64_at(r, 8)?,
        outcome,
        passed: r.get(10)?,
        failed: r.get(11)?,
        errors: r.get(12)?,
    })
}
