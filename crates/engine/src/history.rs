//! Request history: every send from a tab is recorded, masked, into the database at
//! `<data_dir>/history.sqlite`, in the background on the blocking pool.

use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use sendrook_model::{
    ConsoleScriptLog, Diagnostic, HistoryChanged, HistoryEntry, HistoryOutcome, HistoryPage,
    HistoryQuery, HistoryResponse, HistorySettings, HistoryStats, HistorySummary, HttpVersion, Id,
    Request, ResolvedBody, RunQuery, RunRecord, RunRecordSummary, SentRequest, Size, TestResult,
    Timing,
};
use sendrook_storage::{History, NewEntry, NewRun, StoreError, StoredBody};
use tokio::runtime::Handle;
use tokio::sync::{Notify, broadcast};

use crate::console::{ConsoleStore, Recording, scrub_warnings};
use crate::console_redact::{self, Secrets};
use crate::response::mime_of;
use crate::{Engine, EngineError, EngineShared, history_mask};

mod api;
mod runs;

/// The history database as the engine uses it; tests inject a failing one through
/// [`Engine::with_history_store`].
pub trait HistoryStore: Send + Sync {
    fn insert(
        &self,
        entry: NewEntry,
        limits: &HistorySettings,
        now_ms: i64,
    ) -> Result<HistorySummary, StoreError>;
    fn list(&self, workspace_id: Id, query: &HistoryQuery) -> Result<HistoryPage, StoreError>;
    fn get(&self, id: Id) -> Result<Option<HistoryEntry>, StoreError>;
    fn body(&self, id: Id) -> Result<Option<StoredBody>, StoreError>;
    /// The first `max` bytes of the stored response body.
    fn body_head(&self, id: Id, max: usize) -> Result<Option<StoredBody>, StoreError> {
        let mut body = self.body(id)?;
        if let Some(b) = &mut body {
            b.bytes.truncate(max);
        }
        Ok(body)
    }
    fn delete(&self, ids: &[Id]) -> Result<u64, StoreError>;
    fn clear(&self, workspace_id: Option<Id>) -> Result<u64, StoreError>;
    fn prune(&self, now_ms: i64, limits: &HistorySettings) -> Result<u64, StoreError>;
    fn stats(&self, workspace_id: Id) -> Result<HistoryStats, StoreError>;
    fn count(&self) -> Result<u64, StoreError>;
    fn backup_to(&self, path: &Path) -> Result<(), StoreError>;
    fn revision(&self) -> u64;
    /// Stores a recorded run and prunes old runs; stores without a run table keep nothing.
    fn insert_run(&self, _run: RunRecord, _now_ms: i64) -> Result<(), StoreError> {
        Ok(())
    }
    /// Recorded runs of `workspace_id`, newest first.
    fn list_runs(
        &self,
        _workspace_id: Id,
        _query: &RunQuery,
    ) -> Result<Vec<RunRecordSummary>, StoreError> {
        Ok(Vec::new())
    }
    fn get_run(&self, _id: Id) -> Result<Option<RunRecord>, StoreError> {
        Ok(None)
    }
}

impl HistoryStore for History {
    fn insert(
        &self,
        entry: NewEntry,
        limits: &HistorySettings,
        now_ms: i64,
    ) -> Result<HistorySummary, StoreError> {
        History::insert(self, entry, limits, now_ms)
    }

    fn list(&self, workspace_id: Id, query: &HistoryQuery) -> Result<HistoryPage, StoreError> {
        History::list(self, workspace_id, query)
    }

    fn get(&self, id: Id) -> Result<Option<HistoryEntry>, StoreError> {
        History::get(self, id)
    }

    fn body(&self, id: Id) -> Result<Option<StoredBody>, StoreError> {
        History::body(self, id)
    }

    fn body_head(&self, id: Id, max: usize) -> Result<Option<StoredBody>, StoreError> {
        History::body_head(self, id, max)
    }

    fn delete(&self, ids: &[Id]) -> Result<u64, StoreError> {
        History::delete(self, ids)
    }

    fn clear(&self, workspace_id: Option<Id>) -> Result<u64, StoreError> {
        History::clear(self, workspace_id)
    }

    fn prune(&self, now_ms: i64, limits: &HistorySettings) -> Result<u64, StoreError> {
        History::prune(self, now_ms, limits)
    }

    fn stats(&self, workspace_id: Id) -> Result<HistoryStats, StoreError> {
        History::stats(self, workspace_id)
    }

    fn count(&self) -> Result<u64, StoreError> {
        History::count(self)
    }

    fn backup_to(&self, path: &Path) -> Result<(), StoreError> {
        History::backup_to(self, path)
    }

    fn revision(&self) -> u64 {
        History::revision(self)
    }

    fn insert_run(&self, run: RunRecord, now_ms: i64) -> Result<(), StoreError> {
        let report_json = run.report.as_ref().map(serde_json::to_string).transpose()?;
        let error_json = run.error.as_ref().map(serde_json::to_string).transpose()?;
        let run = NewRun {
            summary: run.summary,
            report_json,
            error_json,
        };
        History::insert_run(self, run, now_ms)
    }

    fn list_runs(
        &self,
        workspace_id: Id,
        query: &RunQuery,
    ) -> Result<Vec<RunRecordSummary>, StoreError> {
        History::list_runs(self, workspace_id, query)
    }

    fn get_run(&self, id: Id) -> Result<Option<RunRecord>, StoreError> {
        History::get_run(self, id)
    }
}

/// Why history is off although a data folder is set.
#[derive(Debug, Clone)]
pub(crate) enum HistoryOff {
    Unavailable(String),
    TooNew { found: i64, known: i64 },
}

impl HistoryOff {
    fn of(e: StoreError) -> Self {
        match e {
            StoreError::TooNew { found, known } => Self::TooNew { found, known },
            e => Self::Unavailable(e.to_string()),
        }
    }

    fn error(&self) -> EngineError {
        match self {
            Self::Unavailable(reason) => EngineError::HistoryUnavailable {
                reason: reason.clone(),
            },
            Self::TooNew { found, known } => EngineError::HistoryTooNew {
                found: *found,
                known: *known,
            },
        }
    }
}

/// The open history store with its background writes.
pub(crate) struct HistoryState {
    pub(crate) store: Arc<dyn HistoryStore>,
    console: Arc<ConsoleStore>,
    changes: broadcast::Sender<HistoryChanged>,
    /// Writes and prunes spawned and not finished yet.
    pending: AtomicUsize,
    idle: Notify,
    /// The limits in effect; a write prunes with these, not those of its send's start.
    limits: Mutex<HistorySettings>,
}

impl HistoryState {
    pub(crate) fn new(
        store: Arc<dyn HistoryStore>,
        console: Arc<ConsoleStore>,
        changes: broadcast::Sender<HistoryChanged>,
        limits: HistorySettings,
    ) -> Self {
        HistoryState {
            store,
            console,
            changes,
            pending: AtomicUsize::new(0),
            idle: Notify::new(),
            limits: Mutex::new(limits),
        }
    }

    fn limits(&self) -> HistorySettings {
        self.limits
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Puts `limits` in effect and prunes with them on the blocking pool of `handle`
    /// without waiting; [`HistoryState::idle`] returns once the prune is done.
    pub(crate) fn set_limits(self: &Arc<Self>, handle: &Handle, limits: HistorySettings) {
        *self.limits.lock().unwrap_or_else(PoisonError::into_inner) = limits;
        self.pending.fetch_add(1, Ordering::SeqCst);
        let prune = PendingWrite(Arc::clone(self));
        handle.spawn_blocking(move || {
            let state = &prune.0;
            // A failed prune leaves extra entries until the next send prunes them.
            if (state.store)
                .prune(now_ms(), &state.limits())
                .is_ok_and(|n| n > 0)
            {
                state.changed(None);
            }
        });
    }

    /// Announces a change of the entries of `workspace_id` (`None` = several).
    pub(crate) fn changed(&self, workspace_id: Option<Id>) {
        // No receiver is fine.
        let _ = self.changes.send(HistoryChanged {
            workspace_id,
            revision: self.store.revision(),
        });
    }

    /// Writes `send` on the blocking pool of `handle` without waiting for it; a failed
    /// insert is reported as a `history.write_failed` warning on the console entry.
    pub(crate) fn record(self: &Arc<Self>, handle: &Handle, send: Recorded) {
        self.pending.fetch_add(1, Ordering::SeqCst);
        // Dropped with the task, even when the runtime shuts down before running it.
        let write = PendingWrite(Arc::clone(self));
        handle.spawn_blocking(move || write.0.write(send));
    }

    fn write(&self, send: Recorded) {
        let (console_id, workspace_id) = (send.console_id, send.workspace_id);
        match self.store.insert(send.entry(), &self.limits(), now_ms()) {
            Ok(_) => self.changed(Some(workspace_id)),
            Err(e) => {
                let reason = e.to_string();
                let warning = Diagnostic::new(
                    "history.write_failed",
                    format!("the send was not saved to history: {reason}"),
                )
                .arg("reason", reason);
                self.console.warn(console_id, warning);
            }
        }
    }

    /// Returns once no write is pending.
    pub(crate) async fn idle(&self) {
        loop {
            let notified = self.idle.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            if self.pending.load(Ordering::SeqCst) == 0 {
                return;
            }
            notified.await;
        }
    }
}

/// One pending write; finishing it (or dropping it unrun) wakes [`HistoryState::idle`].
struct PendingWrite(Arc<HistoryState>);

impl Drop for PendingWrite {
    fn drop(&mut self) {
        if self.0.pending.fetch_sub(1, Ordering::SeqCst) == 1 {
            self.0.idle.notify_waiters();
        }
    }
}

/// Opens the history of `data_dir` and applies `limits` to it; `(None, None)` without a
/// data folder.
pub(crate) fn open(
    data_dir: Option<&Path>,
    limits: &HistorySettings,
    console: &Arc<ConsoleStore>,
    changes: &broadcast::Sender<HistoryChanged>,
) -> (Option<Arc<HistoryState>>, Option<HistoryOff>) {
    let Some(dir) = data_dir else {
        return (None, None);
    };
    let opened = std::fs::create_dir_all(dir)
        .map_err(|e| StoreError::Unavailable {
            reason: e.to_string(),
        })
        .and_then(|()| History::open(&dir.join("history.sqlite")));
    match opened {
        Ok(history) => {
            // A failed prune leaves old entries until the next send prunes them.
            let _ = history.prune(now_ms(), limits);
            let state = HistoryState::new(
                Arc::new(history),
                console.clone(),
                changes.clone(),
                limits.clone(),
            );
            (Some(Arc::new(state)), None)
        }
        Err(e) => (None, Some(HistoryOff::of(e))),
    }
}

/// What the request looked like when it was sent, captured before the send.
pub(crate) struct Sending {
    pub(crate) state: Arc<HistoryState>,
    pub(crate) workspace_id: Id,
    pub(crate) request_id: Id,
    pub(crate) request_name: String,
    pub(crate) environment: Option<(Id, String)>,
    /// The collection or folder holding the request when it was sent.
    pub(crate) parent_id: Option<Id>,
    pub(crate) template: Request,
    pub(crate) limits: HistorySettings,
    /// The entry's id, made when the send starts so ids follow the send order; its
    /// time is the send's start.
    pub(crate) entry_id: Id,
    pub(crate) method: String,
    pub(crate) url: String,
    pub(crate) body: ResolvedBody,
}

impl Sending {
    /// Leading response body bytes to keep: the limit plus room for a secret cut by it.
    pub(crate) fn body_bytes(&self, secrets: &Secrets) -> u64 {
        self.limits.max_body_bytes + secrets.longest() as u64
    }

    /// Records the send as ended with `how`, in the background.
    pub(crate) fn record(self, handle: &Handle, seen: Seen, warnings: Vec<Diagnostic>, how: Ended) {
        let state = Arc::clone(&self.state);
        state.record(
            handle,
            Recorded {
                console_id: seen.console_id,
                workspace_id: self.workspace_id,
                sending: self,
                seen,
                warnings,
                how,
            },
        );
    }
}

/// What the console entry of the send knew when it ended.
pub(crate) struct Seen {
    console_id: Id,
    secrets: Secrets,
    elapsed_us: u64,
}

impl Seen {
    /// Taken just before `rec` is finished.
    pub(crate) fn of(rec: &Recording) -> Self {
        Seen {
            console_id: rec.id(),
            secrets: rec.secrets().clone(),
            elapsed_us: rec.elapsed_us(),
        }
    }
}

/// How a recorded send ended.
// One value per recorded send; boxing would only complicate matching.
#[allow(clippy::large_enum_variant)]
pub(crate) enum Ended {
    Completed {
        sent: SentRequest,
        status: u16,
        reason: String,
        version: HttpVersion,
        headers: Vec<(String, String)>,
        size: Size,
        timing: Timing,
        /// The first [`Sending::body_bytes`] bytes of the decoded body.
        body: Vec<u8>,
        /// Results and console output of the send's scripts, already masked.
        tests: Vec<TestResult>,
        script_logs: Vec<ConsoleScriptLog>,
    },
    /// `sendrook_http::send` failed with `error_code`.
    Failed { error_code: String },
}

/// A send ready to be masked and written.
pub(crate) struct Recorded {
    console_id: Id,
    workspace_id: Id,
    sending: Sending,
    seen: Seen,
    warnings: Vec<Diagnostic>,
    how: Ended,
}

impl Recorded {
    /// The masked entry: every value the console would hide is `***` here too.
    fn entry(self) -> NewEntry {
        let Recorded {
            sending: s,
            seen,
            mut warnings,
            how,
            ..
        } = self;
        let mut secrets = seen.secrets;
        let max = usize::try_from(s.limits.max_body_bytes).unwrap_or(usize::MAX);
        let mut template = s.template;
        let mut redacted = history_mask::mask_template(&mut template);
        let (mut tests, mut script_logs) = (Vec::new(), Vec::new());
        let (url, sent, response, body, body_len, outcome, error_code, search) = match how {
            Ended::Completed {
                sent,
                status,
                reason,
                version,
                headers,
                size,
                timing,
                body,
                tests: ran,
                script_logs: logs,
            } => {
                (tests, script_logs) = (ran, logs);
                let exchange = console_redact::redact_exchange(&mut secrets, &sent, &headers);
                let (body, body_hit) = history_mask::response_body(&body, &secrets, max);
                redacted |= exchange.redacted || body_hit;
                let search = (exchange.sent.headers.iter())
                    .map(|h| (h.name.as_str(), h.value.as_str()))
                    .chain(
                        exchange
                            .response_headers
                            .iter()
                            .map(|(n, v)| (n.as_str(), v.as_str())),
                    )
                    .map(|(n, v)| format!("{n}: {v}\n"))
                    .collect::<String>();
                let response = HistoryResponse {
                    status,
                    reason,
                    version,
                    mime: mime_of(&headers),
                    headers: exchange.response_headers,
                    size: size.clone(),
                    timing: Some(timing),
                };
                let url = exchange.sent.url.clone();
                (
                    url,
                    Some(exchange.sent),
                    Some(response),
                    Some(body),
                    size.body,
                    HistoryOutcome::Completed,
                    None,
                    search,
                )
            }
            Ended::Failed { error_code } => {
                let (mut url, hit) = console_redact::url(&s.url, &mut secrets);
                redacted |= hit | secrets.scrub_in_place(&mut url);
                let outcome = HistoryOutcome::Failed;
                (
                    url,
                    None,
                    None,
                    None,
                    0,
                    outcome,
                    Some(error_code),
                    String::new(),
                )
            }
        };
        let (request_body, body_hit) = history_mask::request_body(&s.body, &secrets, max);
        redacted |= body_hit | scrub_warnings(&mut warnings, &secrets);
        let truncated = body_len > s.limits.max_body_bytes;
        let (status, reason) = match &response {
            Some(r) => (Some(r.status), Some(r.reason.clone())),
            None => (None, None),
        };
        let (environment_id, environment_name) = s.environment.unzip();
        NewEntry {
            id: s.entry_id,
            workspace_id: s.workspace_id,
            request_id: s.request_id,
            request_name: s.request_name,
            environment_id,
            environment_name,
            started_unix_ms: s.entry_id.unix_ms(),
            elapsed_us: Some(seen.elapsed_us),
            method: s.method,
            url,
            outcome,
            status,
            reason,
            error_code,
            body_len,
            truncated,
            redacted,
            parent_id: s.parent_id,
            request: template,
            sent,
            request_body,
            response,
            body,
            warnings,
            tests,
            script_logs,
            search_headers: search,
        }
    }
}

pub(crate) fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

impl EngineShared {
    /// Why history is off although a data folder is set (`history.unavailable` or
    /// `history.too_new`); sends still work, unrecorded.
    pub fn history_error(&self) -> Option<EngineError> {
        (self.history_off.read())
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .map(HistoryOff::error)
    }

    /// Every later change of the history entries.
    pub fn subscribe_history(&self) -> broadcast::Receiver<HistoryChanged> {
        self.history_changes.subscribe()
    }

    /// The open history store, if any.
    pub(crate) fn history_state(&self) -> Option<Arc<HistoryState>> {
        self.history
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

impl Engine {
    /// Makes every engine over this engine's [`EngineShared`] record into `store`
    /// (and clears [`EngineShared::history_error`]).
    pub fn with_history_store(self, store: Arc<dyn HistoryStore>) -> Self {
        let shared = &self.shared;
        let state = HistoryState::new(
            store,
            shared.console.clone(),
            shared.history_changes.clone(),
            shared.user_settings().history,
        );
        *shared
            .history
            .write()
            .unwrap_or_else(PoisonError::into_inner) = Some(Arc::new(state));
        *shared
            .history_off
            .write()
            .unwrap_or_else(PoisonError::into_inner) = None;
        self
    }

    /// Returns once every pending history write of this engine's [`EngineShared`] is
    /// done (for tests, which count entries or read the database afterwards).
    #[doc(hidden)]
    pub async fn history_idle(&self) {
        if let Some(state) = self.shared.history_state() {
            state.idle().await;
        }
    }
}
