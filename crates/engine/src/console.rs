//! Request console: a bounded, redacted, in-memory log of sends shared by every engine
//! of the process; each change bumps the revision and is broadcast as [`ConsoleChanged`].

use std::collections::VecDeque;
use std::io;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use sendrook_model::{
    ConsoleChanged, ConsoleEntry, ConsoleFilter, ConsoleLevel, ConsoleOutcome, ConsolePreview,
    ConsoleResponse, ConsoleScriptLog, ConsoleSnapshot, ConsoleSummary, Diagnostic, ErrorInfo, Id,
    Response, SentRequest,
};
use tokio::sync::broadcast;

use crate::console_redact::{self, Secrets};
use crate::response::{is_text_mime, mime_of, sniff_text};
use crate::{Engine, EngineError};

pub const CONSOLE_MAX_ENTRIES: usize = 256;
pub const CONSOLE_MAX_BYTES: u64 = 8 * 1024 * 1024;
pub const CONSOLE_ENTRY_MAX_BYTES: u64 = 64 * 1024;
pub const CONSOLE_PREVIEW_MAX_BYTES: usize = 16 * 1024;
pub const CONSOLE_COPY_MAX_BYTES: usize = 1024 * 1024;

/// Longest kept string field of an entry cut down to fit [`CONSOLE_ENTRY_MAX_BYTES`].
const CUT_FIELD: usize = 256;

pub(crate) struct ConsoleStore {
    state: Mutex<State>,
    changes: broadcast::Sender<ConsoleChanged>,
}

#[derive(Default)]
struct State {
    revision: u64,
    /// Oldest first.
    entries: VecDeque<Slot>,
    bytes: u64,
    evicted: u64,
}

struct Slot {
    entry: ConsoleEntry,
    /// Serialized size of `entry`.
    bytes: u64,
}

impl Default for ConsoleStore {
    fn default() -> Self {
        ConsoleStore {
            state: Mutex::default(),
            // Only the newest revision matters: a lagging receiver gets one
            // `Lagged` and then the current revision.
            changes: broadcast::channel(1).0,
        }
    }
}

/// Where a send comes from, for its console entry.
pub(crate) struct Origin {
    pub workspace_id: Id,
    pub workspace_name: String,
    pub request_id: Id,
    pub request_name: String,
    pub tab_id: Option<String>,
}

/// A send in flight, recorded as a `Running` entry until [`ConsoleStore::finish`].
pub(crate) struct Recording {
    id: Id,
    started: Instant,
    secrets: Secrets,
    redacted: bool,
    /// The send has an entry; `false` for a send kept out of the console.
    kept: bool,
}

impl Recording {
    /// How many leading body bytes [`ConsoleStore::finish`] needs for the preview.
    pub(crate) fn prefix_len(&self) -> u64 {
        (CONSOLE_PREVIEW_MAX_BYTES + self.secrets.longest()).max(1024) as u64
    }

    /// Id of the console entry, for a later [`ConsoleStore::warn`].
    pub(crate) fn id(&self) -> Id {
        self.id
    }

    /// The secret values known so far: those of the request, and the inserted ones.
    pub(crate) fn secrets(&self) -> &Secrets {
        &self.secrets
    }

    /// Adds `values`, and the secret parts of the sensitive `headers` (credentials
    /// after an auth scheme, cookie values), to the secrets [`ConsoleStore::finish`]
    /// masks in this entry.
    pub(crate) fn learn(&mut self, values: &[String], headers: &[(String, String)]) {
        for v in values {
            self.secrets.add_value(v);
        }
        console_redact::learn_headers(headers, &mut self.secrets);
    }

    /// Microseconds since the entry began.
    pub(crate) fn elapsed_us(&self) -> u64 {
        self.started.elapsed().as_micros() as u64
    }
}

/// How a recorded send ended.
pub(crate) enum Finish<'a> {
    /// `prefix` = the first [`Recording::prefix_len`] bytes of the decoded body.
    Completed {
        sent: &'a SentRequest,
        response: &'a Response,
        prefix: &'a [u8],
    },
    Cancelled,
    Failed(&'a EngineError),
}

impl ConsoleStore {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Records a `Running` entry for a send of `method url` with its resolve `warnings`;
    /// `values` (inserted from `.env`/`process.env` or prompt answers) are masked
    /// wherever they show in this entry only.
    pub(crate) fn begin(
        &self,
        origin: Origin,
        method: &str,
        url: &str,
        headers: &[(String, String)],
        mut warnings: Vec<Diagnostic>,
        values: &[String],
    ) -> Recording {
        let (secrets, url, redacted) = learn(url, headers, &mut warnings, values);
        let id = Id::new();
        let entry = ConsoleEntry {
            id,
            workspace_id: Some(origin.workspace_id),
            workspace_name: origin.workspace_name,
            request_id: origin.request_id,
            request_name: origin.request_name,
            tab_id: origin.tab_id,
            started_unix_ms: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_millis() as u64),
            elapsed_us: None,
            method: method.to_owned(),
            url,
            outcome: ConsoleOutcome::Running,
            sent: None,
            response: None,
            error: None,
            warnings,
            script_logs: vec![],
            redacted,
            truncated: false,
        };
        let mut slot = Slot { entry, bytes: 0 };
        fit(&mut slot);
        let mut state = self.state();
        state.bytes += slot.bytes;
        state.entries.push_back(slot);
        self.changed(&mut state);
        Recording {
            id,
            started: Instant::now(),
            secrets,
            redacted,
            kept: true,
        }
    }

    /// A send kept out of the console: learns its secrets as [`ConsoleStore::begin`]
    /// does, adds no entry; [`ConsoleStore::finish`] of it does nothing.
    pub(crate) fn unrecorded(
        &self,
        url: &str,
        headers: &[(String, String)],
        mut warnings: Vec<Diagnostic>,
        values: &[String],
    ) -> Recording {
        let (secrets, _, redacted) = learn(url, headers, &mut warnings, values);
        Recording {
            id: Id::new(),
            started: Instant::now(),
            secrets,
            redacted,
            kept: false,
        }
    }

    /// Ends the entry of `rec` (redacted); nothing when it was cleared or evicted.
    pub(crate) fn finish(&self, rec: Recording, how: Finish<'_>) {
        let Recording {
            id,
            started,
            mut secrets,
            mut redacted,
            kept,
        } = rec;
        if !kept {
            return;
        }
        let (outcome, sent, response, error) = match how {
            Finish::Completed {
                sent,
                response,
                prefix,
            } => {
                let exchange =
                    console_redact::redact_exchange(&mut secrets, sent, &response.headers);
                let body = preview(prefix, response, &secrets);
                redacted |= exchange.redacted || body.redacted;
                let sent = exchange.sent;
                let headers = exchange.response_headers;
                let response = ConsoleResponse {
                    status: response.status,
                    reason: response.reason.clone(),
                    headers,
                    size: response.size.clone(),
                    timing: response.timing.clone(),
                    body,
                };
                (ConsoleOutcome::Completed, Some(sent), Some(response), None)
            }
            Finish::Cancelled => (ConsoleOutcome::Cancelled, None, None, None),
            Finish::Failed(e) => {
                let mut info = ErrorInfo {
                    code: e.code().to_owned(),
                    message: e.to_string(),
                    detail: e.args(),
                };
                redacted |= secrets.scrub_in_place(&mut info.message);
                for v in info.detail.values_mut() {
                    redacted |= secrets.scrub_in_place(v);
                }
                (ConsoleOutcome::Failed, None, None, Some(info))
            }
        };
        let elapsed_us = started.elapsed().as_micros() as u64;
        let mut state = self.state();
        let Some(slot) = state.entries.iter_mut().find(|s| s.entry.id == id) else {
            return;
        };
        let old = slot.bytes;
        let entry = &mut slot.entry;
        entry.outcome = outcome;
        entry.elapsed_us = Some(elapsed_us);
        entry.sent = sent;
        entry.response = response;
        entry.error = error;
        // Secrets first learned from the exchange also hide in the URL recorded at begin.
        let url_hit = secrets.scrub_in_place(&mut entry.url);
        entry.redacted |= redacted || url_hit;
        fit(slot);
        let new = slot.bytes;
        state.bytes = state.bytes - old + new;
        self.changed(&mut state);
    }

    /// Adds `warning` to the finished entry `entry_id`; nothing when it was cleared or
    /// evicted.
    pub(crate) fn warn(&self, entry_id: Id, warning: Diagnostic) {
        let mut state = self.state();
        let Some(slot) = state.entries.iter_mut().find(|s| s.entry.id == entry_id) else {
            return;
        };
        let old = slot.bytes;
        slot.entry.warnings.push(warning);
        fit(slot);
        let new = slot.bytes;
        state.bytes = state.bytes - old + new;
        self.changed(&mut state);
    }

    /// Appends the (already redacted) script `logs` to the entry `entry_id`; nothing
    /// when there are none or the entry was cleared or evicted.
    pub(crate) fn scripts(&self, entry_id: Id, logs: &[ConsoleScriptLog]) {
        if logs.is_empty() {
            return;
        }
        let mut state = self.state();
        let Some(slot) = state.entries.iter_mut().find(|s| s.entry.id == entry_id) else {
            return;
        };
        let old = slot.bytes;
        slot.entry.script_logs.extend_from_slice(logs);
        fit(slot);
        let new = slot.bytes;
        state.bytes = state.bytes - old + new;
        self.changed(&mut state);
    }

    /// Evicts the oldest entries over the count or byte budget, bumps the revision and
    /// announces it.
    fn changed(&self, state: &mut State) {
        while state.entries.len() > CONSOLE_MAX_ENTRIES
            || (state.bytes > CONSOLE_MAX_BYTES && state.entries.len() > 1)
        {
            let Some(old) = state.entries.pop_front() else {
                break;
            };
            state.bytes -= old.bytes;
            state.evicted += 1;
        }
        state.revision += 1;
        // No receiver is fine.
        let _ = self.changes.send(ConsoleChanged {
            revision: state.revision,
        });
    }
}

/// The secrets of a send (`values`, then those its `headers` and `url` show), its
/// redacted URL, and whether anything was redacted (`warnings` scrubbed in place).
fn learn(
    url: &str,
    headers: &[(String, String)],
    warnings: &mut [Diagnostic],
    values: &[String],
) -> (Secrets, String, bool) {
    let mut secrets = Secrets::default();
    for v in values {
        secrets.add_value(v);
    }
    // Learn the request's header secrets before the URL is scrubbed with them.
    let _ = console_redact::headers(headers, &mut secrets);
    let (mut url, mut redacted) = console_redact::url(url, &mut secrets);
    redacted |= secrets.scrub_in_place(&mut url);
    redacted |= scrub_warnings(warnings, &secrets);
    (secrets, url, redacted)
}

pub(crate) fn scrub_warnings(warnings: &mut [Diagnostic], secrets: &Secrets) -> bool {
    let mut hit = false;
    for w in warnings {
        hit |= secrets.scrub_in_place(&mut w.message);
        for v in w.args.values_mut() {
            hit |= secrets.scrub_in_place(v);
        }
    }
    hit
}

/// A text preview of at most [`CONSOLE_PREVIEW_MAX_BYTES`] from the body's first bytes.
fn preview(prefix: &[u8], response: &Response, secrets: &Secrets) -> ConsolePreview {
    let original_bytes = response.size.body;
    let is_text = match mime_of(&response.headers) {
        Some(m) => is_text_mime(&m),
        None => sniff_text(&prefix[..prefix.len().min(1024)]),
    };
    if !is_text {
        return ConsolePreview {
            text: None,
            original_bytes,
            truncated: false,
            omitted: true,
            redacted: false,
        };
    }
    let mut text = match std::str::from_utf8(prefix) {
        Ok(s) => s.to_owned(),
        // A character cut by the prefix end is dropped; invalid UTF-8 is replaced.
        Err(e) if e.error_len().is_none() => {
            String::from_utf8_lossy(&prefix[..e.valid_up_to()]).into_owned()
        }
        Err(_) => String::from_utf8_lossy(prefix).into_owned(),
    };
    let redacted = secrets.scrub_in_place(&mut text);
    let cut = cut_at(&mut text, CONSOLE_PREVIEW_MAX_BYTES);
    ConsolePreview {
        truncated: cut || original_bytes > prefix.len() as u64,
        text: Some(text),
        original_bytes,
        omitted: false,
        redacted,
    }
}

/// Cuts `s` to at most `max` bytes at a character boundary; true when it was longer.
pub(crate) fn cut_at(s: &mut String, max: usize) -> bool {
    if s.len() <= max {
        return false;
    }
    let mut end = max;
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    s.truncate(end);
    true
}

/// Serialized size of `entry`, without building the JSON.
fn size_of(entry: &ConsoleEntry) -> u64 {
    struct Count(u64);
    impl io::Write for Count {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.0 += buf.len() as u64;
            Ok(buf.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    let mut count = Count(0);
    // Serializing plain data into a counter cannot fail.
    let _ = serde_json::to_writer(&mut count, entry);
    count.0
}

/// Cuts `slot.entry` to [`CONSOLE_ENTRY_MAX_BYTES`] (marking it `truncated`) and stores
/// its size: long strings first, then trailing headers, the preview, the warnings.
fn fit(slot: &mut Slot) {
    let e = &mut slot.entry;
    let mut size = size_of(e);
    if size > CONSOLE_ENTRY_MAX_BYTES {
        e.truncated = true;
        let mut strings: Vec<&mut String> = vec![&mut e.url, &mut e.request_name];
        if let Some(s) = e.sent.as_mut() {
            strings.push(&mut s.url);
            strings.extend((s.headers.iter_mut()).flat_map(|h| [&mut h.name, &mut h.value]));
        }
        if let Some(r) = e.response.as_mut() {
            strings.push(&mut r.reason);
            strings.extend(r.headers.iter_mut().flat_map(|(k, v)| [k, v]));
        }
        if let Some(err) = e.error.as_mut() {
            strings.push(&mut err.message);
            strings.extend(err.detail.values_mut());
        }
        for w in &mut e.warnings {
            strings.push(&mut w.message);
        }
        for s in strings {
            cut_at(s, CUT_FIELD);
        }
        size = size_of(e);
    }
    while size > CONSOLE_ENTRY_MAX_BYTES {
        match (&mut e.response, &mut e.sent) {
            (Some(r), _) if !r.headers.is_empty() => halve(&mut r.headers),
            (_, Some(s)) if !s.headers.is_empty() => halve(&mut s.headers),
            (Some(r), _) if r.body.text.is_some() => {
                r.body.text = None;
                r.body.truncated = true;
            }
            _ if !e.warnings.is_empty() => halve(&mut e.warnings),
            _ => break,
        }
        size = size_of(e);
    }
    slot.bytes = size;
}

fn halve<T>(v: &mut Vec<T>) {
    v.truncate(v.len() / 2);
}

/// A failed send, or a script that logged a warning or an error, is an error; a send with
/// resolve warnings is a warning.
fn level(e: &ConsoleEntry) -> ConsoleLevel {
    let script_trouble = e
        .script_logs
        .iter()
        .any(|l| matches!(l.level, ConsoleLevel::Warn | ConsoleLevel::Error));
    match e.outcome {
        ConsoleOutcome::Failed => ConsoleLevel::Error,
        _ if script_trouble => ConsoleLevel::Error,
        _ if !e.warnings.is_empty() => ConsoleLevel::Warn,
        _ => ConsoleLevel::Info,
    }
}

fn matches(e: &ConsoleEntry, filter: &ConsoleFilter, query: &str) -> bool {
    filter.outcome.is_none_or(|o| o == e.outcome)
        && filter.level.is_none_or(|l| l == level(e))
        && (query.is_empty()
            || [
                Some(e.request_name.as_str()),
                Some(e.method.as_str()),
                Some(e.url.as_str()),
                e.error.as_ref().map(|x| x.code.as_str()),
            ]
            .into_iter()
            .flatten()
            .chain(e.script_logs.iter().map(|l| l.text.as_str()))
            .any(|s| s.to_lowercase().contains(query)))
}

fn summary(e: &ConsoleEntry) -> ConsoleSummary {
    ConsoleSummary {
        id: e.id,
        request_id: e.request_id,
        workspace_name: e.workspace_name.clone(),
        request_name: e.request_name.clone(),
        started_unix_ms: e.started_unix_ms,
        method: e.method.clone(),
        url: e.url.clone(),
        outcome: e.outcome,
        status: e.response.as_ref().map(|r| r.status),
        elapsed_us: e.elapsed_us,
        error_code: e.error.as_ref().map(|x| x.code.clone()),
        warning_count: e.warnings.len() as u32,
        truncated: e.truncated,
        script_logs: e.script_logs.clone(),
    }
}

impl Engine {
    /// Entries matching `filter`, newest first, with the current revision.
    pub fn console_list(&self, filter: ConsoleFilter) -> ConsoleSnapshot {
        let query = filter.query.trim().to_lowercase();
        let state = self.shared.console.state();
        ConsoleSnapshot {
            revision: state.revision,
            entries: state
                .entries
                .iter()
                .rev()
                .map(|s| &s.entry)
                .filter(|e| matches(e, &filter, &query))
                .map(summary)
                .collect(),
            retained_bytes: state.bytes,
            evicted_count: state.evicted,
        }
    }

    pub fn console_get(&self, id: Id) -> Result<ConsoleEntry, EngineError> {
        self.shared
            .console
            .state()
            .entries
            .iter()
            .find(|s| s.entry.id == id)
            .map(|s| s.entry.clone())
            .ok_or(EngineError::ConsoleMissing { id })
    }

    /// Removes every entry; returns the new revision.
    pub fn console_clear(&self) -> u64 {
        let console = &self.shared.console;
        let mut state = console.state();
        state.entries.clear();
        state.bytes = 0;
        state.evicted = 0;
        console.changed(&mut state);
        state.revision
    }

    /// The entries `ids` (in that order) as a JSON array.
    pub fn console_copy(&self, ids: Vec<Id>) -> Result<String, EngineError> {
        if ids.len() > CONSOLE_MAX_ENTRIES {
            return Err(EngineError::ConsoleLimit {
                limit: CONSOLE_MAX_ENTRIES,
            });
        }
        let entries = {
            let state = self.shared.console.state();
            // `[`, `]`, the entries and a comma between each pair.
            let mut total = 2u64;
            let mut out = Vec::with_capacity(ids.len());
            for id in ids {
                let slot = state
                    .entries
                    .iter()
                    .find(|s| s.entry.id == id)
                    .ok_or(EngineError::ConsoleMissing { id })?;
                total += slot.bytes + u64::from(!out.is_empty());
                if total > CONSOLE_COPY_MAX_BYTES as u64 {
                    return Err(EngineError::ConsoleLimit {
                        limit: CONSOLE_COPY_MAX_BYTES,
                    });
                }
                out.push(slot.entry.clone());
            }
            out
        };
        serde_json::to_string(&entries).map_err(|e| EngineError::Internal(e.to_string()))
    }

    /// Every later console change.
    pub fn subscribe_console(&self) -> broadcast::Receiver<ConsoleChanged> {
        self.shared.console.changes.subscribe()
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use sendrook_model::{HttpVersion, ResponseBody, Size, Timing};

    use super::*;

    fn origin() -> Origin {
        Origin {
            workspace_id: Id::new(),
            workspace_name: "Perf".into(),
            request_id: Id::new(),
            request_name: "Get users".into(),
            tab_id: Some("tab".into()),
        }
    }

    /// AC-18.k: recording one realistic send (begin + finish with headers, credentials
    /// and a JSON preview) costs at most 0.5 ms (median).
    #[test]
    #[ignore = "perf: run in release with --ignored"]
    fn perf_console_insert_and_finish_median_under_half_a_millisecond() {
        let store = ConsoleStore::default();
        let url = "https://api.example.com/v1/users?page=2&token=abcdef123";
        let mut request_headers = vec![
            ("Authorization".to_owned(), "Bearer abcdef123".to_owned()),
            ("Accept".to_owned(), "application/json".to_owned()),
        ];
        request_headers.extend((0..8).map(|i| (format!("X-Custom-{i}"), "v".repeat(40))));
        let sent = SentRequest {
            method: "GET".into(),
            url: url.into(),
            version: HttpVersion::Http11,
            headers: (request_headers.iter())
                .map(|(name, value)| sendrook_model::SentHeader {
                    name: name.clone(),
                    value: value.clone(),
                    origin: sendrook_model::HeaderOrigin::auto(),
                })
                .collect(),
            body_size: 0,
        };
        let body: Vec<u8> = format!(
            "[{}]",
            (0..200)
                .map(|i| format!(r#"{{"id":{i},"name":"user {i}","email":"u{i}@example.com"}}"#))
                .collect::<Vec<_>>()
                .join(",")
        )
        .into_bytes();
        let mut headers = vec![
            ("Content-Type".to_owned(), "application/json".to_owned()),
            (
                "Set-Cookie".to_owned(),
                "sid=s3cr3tvalue; Path=/".to_owned(),
            ),
        ];
        headers.extend((0..10).map(|i| (format!("X-Server-{i}"), "h".repeat(60))));
        let response = Response {
            status: 200,
            reason: "OK".into(),
            version: HttpVersion::Http11,
            url: url.into(),
            headers,
            body: ResponseBody::Memory(vec![]),
            encoding: None,
            size: Size {
                headers: 900,
                wire: body.len() as u64,
                body: body.len() as u64,
            },
            timing: Timing::default(),
            redirects: vec![],
            tls: None,
            wire_body: None,
        };
        let mut times = Vec::with_capacity(2000);
        for _ in 0..2000 {
            let t = Instant::now();
            let rec = store.begin(origin(), "GET", url, &request_headers, vec![], &[]);
            let prefix = &body[..body.len().min(rec.prefix_len() as usize)];
            store.finish(
                rec,
                Finish::Completed {
                    sent: &sent,
                    response: &response,
                    prefix,
                },
            );
            times.push(t.elapsed());
        }
        times.sort();
        let median = times[times.len() / 2];
        assert!(store.state().entries.len() == CONSOLE_MAX_ENTRIES);
        assert!(median <= Duration::from_micros(500), "median {median:?}");
    }
}
