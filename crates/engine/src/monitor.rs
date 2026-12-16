//! Running a monitor once and recording the run, and the display label of a run target.

use sendrook_model::{
    Diagnostic, EnvironmentSelection, Id, Item, Monitor, RunKind, RunOptions, RunOutcome,
    RunRecord, RunRecordOutcome, RunRecordReport, RunRecordSummary, RunReport, RunSource,
    RunTarget, SendContext, UntrustedScripts, Workspace,
};

use crate::report::diagnostic;
use crate::{CancellationToken, Engine, EngineError, mpsc};

/// Separator of the names in a target label.
const LABEL_SEPARATOR: &str = " › ";

/// Cause of a failed run whose responses were all 2xx without errors: tests failed.
const CAUSE_TESTS_FAILED: &str = "tests_failed";

/// Result of one monitor run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MonitorRun {
    pub summary: RunRecordSummary,
    /// The run was written to the run history (`false` without a data folder or while
    /// history is off).
    pub recorded: bool,
    pub failed: bool,
    /// Failed runs in a row of this monitor, this one included; 0 when it passed, 1 when
    /// a failed run is not recorded.
    pub streak: u32,
    /// First non-2xx status of a failed item, else the error code, else
    /// `tests_failed` when tests failed.
    pub cause: String,
}

impl Engine {
    /// Runs `m` once; `Err` only on an internal error, a failed run is in the record.
    pub async fn run_monitor(
        &self,
        m: &Monitor,
        now_unix_ms: u64,
    ) -> Result<MonitorRun, EngineError> {
        let mut summary = self.monitor_summary(m, now_unix_ms).await;
        let ran = match self.monitor_options(m).await {
            Ok(options) => {
                // No one listens to the progress: a closed channel drops the events.
                let (progress, _) = mpsc::channel(1);
                let cancel = CancellationToken::new();
                (self.run_collection(m.target, options, progress, cancel)).await
            }
            Err(e) => Err(e),
        };
        let (record, cause) = match ran {
            Ok(report) => {
                summary.environment_name = report.environment.clone();
                summary.duration_us = report.duration_us;
                summary.outcome = outcome(&report);
                summary.passed = report.totals.tests_passed;
                summary.failed = report.totals.tests_failed;
                summary.errors = report.totals.errors;
                let cause = cause(&report);
                let error = report.error.clone();
                let report = Some(RunRecordReport::Collection(report));
                (record(summary, report, error), cause)
            }
            Err(e) => {
                let error = diagnostic(&e);
                let cause = error.code.clone();
                (record(summary, None, Some(error)), cause)
            }
        };
        self.record_monitor_run(record, cause, now_unix_ms).await
    }

    /// Records a monitor run that could not start.
    pub async fn record_monitor_failure(
        &self,
        m: &Monitor,
        error: Diagnostic,
        now_unix_ms: u64,
    ) -> Result<MonitorRun, EngineError> {
        let summary = self.monitor_summary(m, now_unix_ms).await;
        let cause = error.code.clone();
        let record = record(summary, None, Some(error));
        self.record_monitor_run(record, cause, now_unix_ms).await
    }

    /// Names from the collection down to the target, joined with ` › `.
    pub fn target_label(&self, target: &RunTarget) -> Result<String, EngineError> {
        let slot = self.session_slot_sync()?;
        let session = slot.as_ref().ok_or(EngineError::NoWorkspace)?;
        label_in(&session.workspace, target)
    }

    /// The summary of a run of `m` that errored before sending, started at `now_unix_ms`.
    async fn monitor_summary(&self, m: &Monitor, now_unix_ms: u64) -> RunRecordSummary {
        let label = match self.session().await {
            Ok(s) => label_in(&s.workspace, &m.target).ok(),
            Err(_) => None,
        };
        RunRecordSummary {
            id: self.shared.ids.next(),
            workspace_id: m.workspace_id,
            kind: RunKind::Collection,
            source: RunSource::Monitor,
            monitor_id: Some(m.id),
            target_name: label.unwrap_or_else(|| m.target_path.clone()),
            environment_name: m.environment.clone(),
            started_unix_ms: now_unix_ms,
            duration_us: 0,
            outcome: RunRecordOutcome::Error,
            passed: 0,
            failed: 0,
            errors: 0,
        }
    }

    /// Run options of `m`: its environment, scripts of an untrusted workspace refused.
    async fn monitor_options(&self, m: &Monitor) -> Result<RunOptions, EngineError> {
        let environment = match &m.environment {
            Some(name) => EnvironmentSelection::Id(self.find_environment(name).await?),
            None => EnvironmentSelection::None,
        };
        Ok(RunOptions {
            context: SendContext {
                environment,
                untrusted_scripts: UntrustedScripts::Ask,
                ..SendContext::default()
            },
            ..RunOptions::default()
        })
    }

    async fn record_monitor_run(
        &self,
        record: RunRecord,
        cause: String,
        now_unix_ms: u64,
    ) -> Result<MonitorRun, EngineError> {
        let summary = record.summary.clone();
        let failed = summary.outcome != RunRecordOutcome::Passed;
        // History off still alerts: the run is returned unrecorded.
        let (recorded, streak) = match self.run_store() {
            Ok(Some(state)) => (
                true,
                self.insert_monitor_run(state, record, now_unix_ms).await?,
            ),
            Ok(None) | Err(_) => (false, u32::from(failed)),
        };
        Ok(MonitorRun {
            summary,
            recorded,
            failed,
            streak,
            cause,
        })
    }
}

fn record(
    summary: RunRecordSummary,
    report: Option<RunRecordReport>,
    error: Option<Diagnostic>,
) -> RunRecord {
    RunRecord {
        summary,
        report,
        error,
    }
}

/// Outcome of a whole run: an error of the run or of an item, else a failed test.
fn outcome(report: &RunReport) -> RunRecordOutcome {
    if report.error.is_some() {
        RunRecordOutcome::Error
    } else if report.cancelled {
        RunRecordOutcome::Cancelled
    } else if report.totals.errors > 0 {
        RunRecordOutcome::Error
    } else if report.totals.failed > 0 {
        RunRecordOutcome::Failed
    } else {
        RunRecordOutcome::Passed
    }
}

/// First non-2xx status of an item that did not pass, else the first error code, else
/// [`CAUSE_TESTS_FAILED`] when a test failed.
fn cause(report: &RunReport) -> String {
    if let Some(e) = &report.error {
        return e.code.clone();
    }
    let mut failing = (report.iterations.iter())
        .flat_map(|i| &i.items)
        .filter(|i| i.outcome != RunOutcome::Passed);
    (failing.clone())
        .find_map(|i| i.status.filter(|s| !(200..300).contains(s)))
        .map(|s| s.to_string())
        .or_else(|| failing.find_map(|i| i.error.as_ref().map(|e| e.code.clone())))
        .or_else(|| (report.totals.tests_failed > 0).then(|| CAUSE_TESTS_FAILED.to_owned()))
        .unwrap_or_default()
}

/// Label of `target` in `ws`: the workspace name, or the names from the collection down.
pub(crate) fn label_in(ws: &Workspace, target: &RunTarget) -> Result<String, EngineError> {
    fn walk<'a>(items: &'a [Item], id: Id, names: &mut Vec<&'a str>) -> bool {
        items.iter().any(|item| {
            let (item_id, name) = match item {
                Item::Folder(f) => (f.id, f.name.as_str()),
                Item::Request(r) => (r.id, r.name.as_str()),
            };
            names.push(name);
            let found =
                item_id == id || matches!(item, Item::Folder(f) if walk(&f.items, id, names));
            if !found {
                names.pop();
            }
            found
        })
    }
    let id = match target {
        RunTarget::Workspace => return Ok(ws.name.clone()),
        RunTarget::Item(id) => *id,
    };
    (ws.collections.iter())
        .find_map(|c| {
            let mut names = vec![c.name.as_str()];
            (c.id == id || walk(&c.items, id, &mut names)).then(|| names.join(LABEL_SEPARATOR))
        })
        .ok_or_else(|| EngineError::RunNotATarget {
            path: id.to_string(),
        })
}
