//! Filter (JSONPath, jq) and diff of responses into paged result documents; jq runs in
//! a worker process (this executable with `--sendrook-transform-worker`).
//!
//! JSONPath and diff run on the blocking pool; jq runs in a child process with an
//! empty environment that gets the filter and the body on stdin and writes one compact
//! JSON value per line on stdout, so a runaway filter is killed, not waited for.
//! A filter document is split into display lines (at `\n`, long lines cut every
//! `MAX_LINE` bytes); a diff compares the logical lines (split at `\n` only) of the raw
//! bodies, and a line too long for a page shows its start. Documents are read in pages;
//! a document derived from a tab's snapshot is gone once that snapshot is released.

use std::collections::{BTreeMap, HashMap};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

use sendrook_model::{
    DiffKind, DiffPage, DiffPart, DiffRow, FilterLanguage, FilterSpec, HttpVersion, Id,
    ResponseRef, TextPage, TransformView,
};
use similar::{Algorithm, DiffOp};

use crate::console_redact::{MASK, is_secret_header};
use crate::response::ResponseSnapshot;
use crate::{CancellationToken, Engine, EngineError};

const WORKER_FLAG: &str = "--sendrook-transform-worker";
/// Worker exit code when it reports an error as JSON on stderr.
const WORKER_ERROR: i32 = 2;
/// Longest display line in bytes; longer lines continue on the next display line.
const MAX_LINE: usize = 4096;
const MAX_PAGE_LINES: usize = 1000;
/// Serialized page size, page fields included.
const PAGE_BYTES: usize = 256 * 1024;
/// Room left for the page's own fields.
const PAGE_OVERHEAD: usize = 128;
/// Serialized size of a diff row without its text.
const ROW_OVERHEAD: usize = 112;
const BODY_CHUNK: u64 = 4 * 1024 * 1024;
const POLL: Duration = Duration::from_millis(5);
/// Held while a worker is spawned. std creates pipes without atomic close-on-exec on
/// some platforms (macOS), so a worker spawned while another job's pipes are being
/// created could inherit them and hold that job's output open until it exits.
pub(crate) static SPAWN: Mutex<()> = Mutex::new(());

/// Running jobs and the result documents they produced.
#[derive(Debug, Default)]
pub(crate) struct TransformState {
    jobs: Mutex<HashMap<Id, CancellationToken>>,
    documents: Mutex<HashMap<Id, Arc<Document>>>,
}

/// Byte range of a line, its `\n` (if any) included.
type Line = (usize, usize);

/// What keeps a document's source readable: a tab snapshot is looked up again (the
/// document dies with it); an example, history or header-lines snapshot is held.
#[derive(Debug)]
enum Lease {
    Snapshot(Id),
    Held(Arc<ResponseSnapshot>),
}

#[derive(Debug)]
enum Document {
    Text {
        source: Option<Id>,
        text: Vec<u8>,
        lines: Vec<Line>,
    },
    Diff(Arc<DiffDocument>),
}

#[derive(Debug)]
struct DiffDocument {
    old: Side,
    new: Side,
    rows: Vec<Row>,
}

/// Logical lines of one side of a diff.
#[derive(Debug)]
struct Side {
    lease: Lease,
    lines: Vec<Line>,
}

/// A diff row as 0-based line indexes into the old and new side.
#[derive(Debug, Clone, Copy)]
enum Row {
    Equal { old: usize, new: usize },
    Delete { old: usize },
    Insert { new: usize },
}

impl Row {
    fn kind(self) -> DiffKind {
        match self {
            Row::Equal { .. } => DiffKind::Equal,
            Row::Delete { .. } => DiffKind::Delete,
            Row::Insert { .. } => DiffKind::Insert,
        }
    }

    fn old_index(self) -> Option<usize> {
        match self {
            Row::Equal { old, .. } | Row::Delete { old } => Some(old),
            Row::Insert { .. } => None,
        }
    }

    fn new_index(self) -> Option<usize> {
        match self {
            Row::Equal { new, .. } | Row::Insert { new } => Some(new),
            Row::Delete { .. } => None,
        }
    }
}

impl TransformState {
    fn jobs(&self) -> MutexGuard<'_, HashMap<Id, CancellationToken>> {
        self.jobs.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn documents(&self) -> MutexGuard<'_, HashMap<Id, Arc<Document>>> {
        self.documents.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Registers `job`; it is forgotten when the guard drops.
    fn start(&self, job: Id) -> Result<(JobGuard<'_>, CancellationToken), EngineError> {
        let mut jobs = self.jobs();
        if jobs.contains_key(&job) {
            return Err(EngineError::JobExists);
        }
        let token = CancellationToken::new();
        jobs.insert(job, token.clone());
        Ok((JobGuard { state: self, job }, token))
    }
}

struct JobGuard<'a> {
    state: &'a TransformState,
    job: Id,
}

impl Drop for JobGuard<'_> {
    fn drop(&mut self) {
        self.state.jobs().remove(&self.job);
    }
}

/// When argv[1] is `--sendrook-transform-worker`, serves one job on stdin/stdout and
/// exits the process; otherwise returns. Call first thing in `main`.
pub fn run_worker_if_requested() {
    if std::env::args_os().nth(1).is_none_or(|a| a != WORKER_FLAG) {
        return;
    }
    let code = match worker::serve() {
        Ok(()) => 0,
        Err(e) => {
            let _ = writeln!(io::stderr(), "{e}");
            WORKER_ERROR
        }
    };
    std::process::exit(code);
}

impl Engine {
    /// Filters `source` with `spec` as job `job`; `None` when cancelled.
    pub async fn response_filter(
        &self,
        job: Id,
        source: ResponseRef,
        spec: FilterSpec,
    ) -> Result<Option<TransformView>, EngineError> {
        let (_guard, cancel) = self.transform.start(job)?;
        let deadline = Instant::now() + self.shared.options.transform_deadline;
        let snapshot = self.resolve_source(&source).await?;
        if !snapshot.is_text() {
            return Err(EngineError::UnsupportedBody);
        }
        let worker = match spec.language {
            FilterLanguage::JsonPath => None,
            FilterLanguage::Jq => Some(self.worker_exe()?),
        };
        let token = cancel.clone();
        let work = self.blocking(move || match worker {
            None => json_path(&snapshot, &spec.expression, deadline).map(Some),
            Some(exe) => jq(&exe, snapshot, &spec.expression, deadline, &token),
        });
        let text = tokio::select! {
            r = work => r?,
            () = cancel.cancelled() => return Ok(None),
        };
        let Some(text) = text? else {
            return Ok(None);
        };
        let lines = display_lines(&text);
        let view = TransformView {
            id: Id::new(),
            total_lines: lines.len() as u64,
            bytes: text.len() as u64,
            changed_headers: None,
        };
        let source = match source {
            ResponseRef::Snapshot { id } => Some(id),
            ResponseRef::Example { .. } | ResponseRef::History { .. } => None,
        };
        self.keep(
            view.id,
            Document::Text {
                source,
                text,
                lines,
            },
        );
        Ok(Some(view))
    }

    pub async fn response_filter_text(
        &self,
        document: Id,
        start: u64,
        count: u32,
    ) -> Result<TextPage, EngineError> {
        let doc = self.document(document)?;
        let Document::Text { text, lines, .. } = &*doc else {
            return Err(EngineError::DocumentMissing);
        };
        let total_lines = lines.len() as u64;
        let mut budget = PAGE_BYTES - PAGE_OVERHEAD;
        let mut page = Vec::new();
        for &(a, b) in page_range(lines.len(), start, count).map(|i| &lines[i]) {
            let line = String::from_utf8_lossy(strip_newline(&text[a..b])).into_owned();
            let cost = json_len(&line) + 3;
            if cost > budget && !page.is_empty() {
                break;
            }
            budget = budget.saturating_sub(cost);
            page.push(line);
        }
        Ok(TextPage {
            start,
            lines: page,
            total_lines,
        })
    }

    /// Compares `part` of `current` with that of `baseline` as job `job`; `None` when
    /// cancelled. Headers compare as `name: value` lines (lowercase names, secret values
    /// masked, in wire order); every diff, of either part, counts the header names added,
    /// removed or changed.
    pub async fn response_diff(
        &self,
        job: Id,
        current: ResponseRef,
        baseline: ResponseRef,
        part: DiffPart,
    ) -> Result<Option<TransformView>, EngineError> {
        let (_guard, cancel) = self.transform.start(job)?;
        let deadline = Instant::now() + self.shared.options.transform_deadline;
        let mut new = self.resolve_source(&current).await?;
        let mut old = self.resolve_source(&baseline).await?;
        let changed_headers = Some(changed_names(&old.headers, &new.headers));
        if part == DiffPart::Headers {
            new = Arc::new(header_lines(&new)?);
            old = Arc::new(header_lines(&old)?);
        }
        if !new.is_text() || !old.is_text() {
            return Err(EngineError::UnsupportedBody);
        }
        let lease = |r: &ResponseRef, s: &Arc<ResponseSnapshot>| match (part, *r) {
            (DiffPart::Body, ResponseRef::Snapshot { id }) => Lease::Snapshot(id),
            _ => Lease::Held(s.clone()),
        };
        let (old_lease, new_lease) = (lease(&baseline, &old), lease(&current, &new));
        let work = self.blocking(move || diff(&old, &new, deadline));
        let (old_lines, new_lines, rows, bytes) = tokio::select! {
            r = work => r??,
            () = cancel.cancelled() => return Ok(None),
        };
        let view = TransformView {
            id: Id::new(),
            total_lines: rows.len() as u64,
            bytes,
            changed_headers,
        };
        self.keep(
            view.id,
            Document::Diff(Arc::new(DiffDocument {
                old: Side {
                    lease: old_lease,
                    lines: old_lines,
                },
                new: Side {
                    lease: new_lease,
                    lines: new_lines,
                },
                rows,
            })),
        );
        Ok(Some(view))
    }

    pub async fn response_diff_page(
        &self,
        document: Id,
        start: u64,
        count: u32,
    ) -> Result<DiffPage, EngineError> {
        let doc = self.document(document)?;
        let Document::Diff(diff) = &*doc else {
            return Err(EngineError::DocumentMissing);
        };
        let diff = diff.clone();
        let old_snapshot = self.lease(&diff.old.lease)?;
        let new_snapshot = self.lease(&diff.new.lease)?;
        let range = page_range(diff.rows.len(), start, count);
        let total_rows = diff.rows.len() as u64;
        self.blocking(move || {
            let (old, new) = (&diff.old.lines, &diff.new.lines);
            let rows = &diff.rows[range];
            let old_span = Span::read(
                &old_snapshot,
                old,
                rows.iter().filter_map(|r| r.old_index()),
            )?;
            let new_span = Span::read(
                &new_snapshot,
                new,
                rows.iter().filter_map(|r| r.new_index()),
            )?;
            let mut budget = PAGE_BYTES - PAGE_OVERHEAD;
            let mut page = Vec::new();
            for &row in rows {
                let bytes = match row {
                    Row::Insert { new: i } => new_span.line(new, i),
                    Row::Equal { old: i, .. } | Row::Delete { old: i } => old_span.line(old, i),
                };
                let mut text = String::from_utf8_lossy(strip_newline(bytes)).into_owned();
                let mut cost = json_len(&text) + ROW_OVERHEAD;
                if cost > budget {
                    if !page.is_empty() {
                        break;
                    }
                    // A line longer than a whole page shows as much of its start as fits.
                    cut_json(&mut text, budget.saturating_sub(ROW_OVERHEAD));
                    cost = budget;
                }
                budget = budget.saturating_sub(cost);
                page.push(DiffRow {
                    kind: row.kind(),
                    old_line: row.old_index().map(|i| i as u64 + 1),
                    new_line: row.new_index().map(|i| i as u64 + 1),
                    newline: bytes.ends_with(b"\n"),
                    text,
                });
            }
            Ok(DiffPage {
                start,
                rows: page,
                total_rows,
            })
        })
        .await?
    }

    pub async fn response_document_close(&self, document: Id) -> Result<(), EngineError> {
        self.transform.documents().remove(&document);
        Ok(())
    }

    /// Cancels job `job`; false when no such job runs.
    pub fn cancel_transform(&self, job: Id) -> bool {
        match self.transform.jobs().get(&job) {
            Some(token) => {
                token.cancel();
                true
            }
            None => false,
        }
    }

    fn worker_exe(&self) -> Result<PathBuf, EngineError> {
        match &self.shared.options.transform_worker {
            Some(exe) => Ok(exe.clone()),
            None => std::env::current_exe().map_err(|e| EngineError::Internal(e.to_string())),
        }
    }

    /// Stores `doc` under `id`, dropping documents whose source snapshot is released.
    fn keep(&self, id: Id, doc: Document) {
        let mut docs = self.transform.documents();
        docs.retain(|_, d| self.alive(d));
        docs.insert(id, Arc::new(doc));
    }

    /// Document `id` while its sources live; a dead one is dropped.
    fn document(&self, id: Id) -> Result<Arc<Document>, EngineError> {
        let mut docs = self.transform.documents();
        let doc = docs.get(&id).ok_or(EngineError::DocumentMissing)?;
        if self.alive(doc) {
            Ok(doc.clone())
        } else {
            docs.remove(&id);
            Err(EngineError::DocumentMissing)
        }
    }

    fn alive(&self, doc: &Document) -> bool {
        match doc {
            Document::Text { source, .. } => {
                source.is_none_or(|id| self.responses.snapshot(id).is_ok())
            }
            Document::Diff(diff) => {
                self.lease(&diff.old.lease).is_ok() && self.lease(&diff.new.lease).is_ok()
            }
        }
    }

    fn lease(&self, lease: &Lease) -> Result<Arc<ResponseSnapshot>, EngineError> {
        match lease {
            Lease::Snapshot(id) => self
                .responses
                .snapshot(*id)
                .map_err(|_| EngineError::DocumentMissing),
            Lease::Held(s) => Ok(s.clone()),
        }
    }
}

/// Indexes `start..start + count` (at most `MAX_PAGE_LINES`) clamped to `len`.
fn page_range(len: usize, start: u64, count: u32) -> std::ops::Range<usize> {
    let start = usize::try_from(start).unwrap_or(usize::MAX).min(len);
    start..len.min(start + (count as usize).min(MAX_PAGE_LINES))
}

/// A header's value as compared: secret values masked.
fn shown_value<'a>(name: &str, value: &'a str) -> &'a str {
    match is_secret_header(name) {
        true => MASK,
        false => value,
    }
}

/// The headers of `snapshot` as a text document of `name: value` lines.
fn header_lines(snapshot: &ResponseSnapshot) -> Result<ResponseSnapshot, EngineError> {
    let text: String = (snapshot.headers.iter())
        .map(|(n, v)| format!("{}: {}\n", n.to_ascii_lowercase(), shown_value(n, v)))
        .collect();
    let text_type = vec![("content-type".to_owned(), "text/plain".to_owned())];
    ResponseSnapshot::in_memory(
        Id::new(),
        snapshot.status,
        String::new(),
        HttpVersion::Http11,
        text_type,
        text.into_bytes(),
    )
    .map_err(|e| EngineError::Internal(e.to_string()))
}

/// How many header names (any case) appear on one side only or with other values.
fn changed_names(old: &[(String, String)], new: &[(String, String)]) -> u32 {
    fn by_name(headers: &[(String, String)]) -> BTreeMap<String, Vec<&str>> {
        let mut map: BTreeMap<String, Vec<&str>> = BTreeMap::new();
        for (n, v) in headers {
            map.entry(n.to_ascii_lowercase())
                .or_default()
                .push(shown_value(n, v));
        }
        map
    }
    let (old, new) = (by_name(old), by_name(new));
    let names = old
        .keys()
        .chain(new.keys().filter(|n| !old.contains_key(*n)));
    let changed = names.filter(|n| old.get(*n) != new.get(*n)).count();
    u32::try_from(changed).unwrap_or(u32::MAX)
}

/// Bytes of the lines a page shows from one side, read in one go.
struct Span {
    start: usize,
    bytes: Vec<u8>,
}

impl Span {
    /// Lines `indexes` (ascending) of `snapshot`.
    fn read(
        snapshot: &ResponseSnapshot,
        lines: &[Line],
        mut indexes: impl Iterator<Item = usize>,
    ) -> Result<Span, EngineError> {
        let Some(first) = indexes.next() else {
            return Ok(Span {
                start: 0,
                bytes: Vec::new(),
            });
        };
        let last = indexes.last().unwrap_or(first);
        let (start, end) = (lines[first].0, lines[last].1);
        Ok(Span {
            start,
            bytes: snapshot.read(start as u64, (end - start) as u64)?,
        })
    }

    fn line(&self, lines: &[Line], i: usize) -> &[u8] {
        let (a, b) = lines[i];
        &self.bytes[a - self.start..b - self.start]
    }
}

fn strip_newline(line: &[u8]) -> &[u8] {
    line.strip_suffix(b"\n").unwrap_or(line)
}

/// Length of `s` as a JSON string, quotes included.
fn json_len(s: &str) -> usize {
    2 + s.chars().map(json_char_len).sum::<usize>()
}

fn json_char_len(c: char) -> usize {
    match c {
        '"' | '\\' | '\n' | '\r' | '\t' | '\u{8}' | '\u{c}' => 2,
        c if (c as u32) < 0x20 => 6,
        c => c.len_utf8(),
    }
}

/// Cuts `s` to its longest prefix whose JSON string length is at most `max`.
fn cut_json(s: &mut String, max: usize) {
    let mut len = 2;
    let end = s.char_indices().find_map(|(i, c)| {
        len += json_char_len(c);
        (len > max).then_some(i)
    });
    if let Some(end) = end {
        s.truncate(end);
    }
}

/// Logical lines of `text`: split after each `\n`.
fn logical_lines(text: &[u8]) -> Vec<Line> {
    let mut lines = Vec::new();
    let mut start = 0;
    while start < text.len() {
        let end = text[start..]
            .iter()
            .position(|&b| b == b'\n')
            .map_or(text.len(), |i| start + i + 1);
        lines.push((start, end));
        start = end;
    }
    lines
}

/// Display lines of `text`: its logical lines, those longer than `MAX_LINE` cut (at a
/// UTF-8 boundary when there is one) into several.
fn display_lines(text: &[u8]) -> Vec<Line> {
    let mut lines = Vec::new();
    for (mut start, end) in logical_lines(text) {
        let content_end = if text[end - 1] == b'\n' { end - 1 } else { end };
        while content_end - start > MAX_LINE {
            let mut cut = start + MAX_LINE;
            while cut > start && text[cut] & 0xC0 == 0x80 {
                cut -= 1;
            }
            if cut == start {
                cut = start + MAX_LINE;
            }
            lines.push((start, cut));
            start = cut;
        }
        lines.push((start, end));
    }
    lines
}

fn json_path(
    snapshot: &ResponseSnapshot,
    expression: &str,
    deadline: Instant,
) -> Result<Vec<u8>, EngineError> {
    let path =
        serde_json_path::JsonPath::parse(expression).map_err(|e| EngineError::InvalidFilter {
            language: FilterLanguage::JsonPath,
            reason: e.to_string(),
        })?;
    let body = snapshot.read(0, snapshot.len())?;
    let value: serde_json::Value =
        serde_json::from_slice(&body).map_err(|e| EngineError::InvalidJson {
            line: e.line(),
            column: e.column(),
        })?;
    drop(body);
    let out = serde_json::to_vec_pretty(&path.query(&value).all())
        .map_err(|e| EngineError::Internal(e.to_string()))?;
    if Instant::now() >= deadline {
        return Err(EngineError::TransformTimeout);
    }
    Ok(out)
}

/// Runs `filter` over `snapshot` in a worker process; `None` when cancelled. The
/// worker is killed and reaped on cancel and at `deadline`; its output is waited for
/// no longer than `deadline` either.
fn jq(
    exe: &Path,
    snapshot: Arc<ResponseSnapshot>,
    filter: &str,
    deadline: Instant,
    cancel: &CancellationToken,
) -> Result<Option<Vec<u8>>, EngineError> {
    let internal = |e: io::Error| EngineError::Internal(format!("transform worker: {e}"));
    let mut child = {
        let _spawning = SPAWN.lock().unwrap_or_else(|e| e.into_inner());
        Command::new(exe)
            .arg(WORKER_FLAG)
            .env_clear()
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(internal)?
    };
    let (Some(mut stdin), Some(mut stdout), Some(mut stderr)) =
        (child.stdin.take(), child.stdout.take(), child.stderr.take())
    else {
        let _ = child.kill();
        let _ = child.wait();
        return Err(EngineError::Internal(
            "transform worker: missing stdio pipe".into(),
        ));
    };
    let mut header =
        serde_json::to_vec(filter).map_err(|e| EngineError::Internal(e.to_string()))?;
    header.push(b'\n');
    // A worker that exits early (bad filter) closes the pipe; the write error is moot.
    thread::spawn(move || -> Result<(), EngineError> {
        stdin.write_all(&header).map_err(internal)?;
        let mut offset = 0;
        while offset < snapshot.len() {
            let chunk = snapshot.read(offset, BODY_CHUNK)?;
            stdin.write_all(&chunk).map_err(internal)?;
            offset += chunk.len() as u64;
        }
        Ok(())
    });
    let out = thread::spawn(move || {
        let mut buf = Vec::new();
        stdout.read_to_end(&mut buf).map(|_| buf)
    });
    let err = thread::spawn(move || {
        let mut buf = Vec::new();
        stderr.read_to_end(&mut buf).map(|_| buf)
    });
    // Done once the worker has exited and both pipes are closed (a process that
    // inherited a pipe end could keep one open: the deadline still applies).
    let mut exited = None;
    let status = loop {
        if exited.is_none() {
            exited = child.try_wait().map_err(internal)?;
        }
        if let Some(status) = exited
            && out.is_finished()
            && err.is_finished()
        {
            break status;
        }
        if cancel.is_cancelled() || Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return if cancel.is_cancelled() {
                Ok(None)
            } else {
                Err(EngineError::TransformTimeout)
            };
        }
        thread::sleep(POLL);
    };
    let joined = |h: thread::JoinHandle<io::Result<Vec<u8>>>| {
        h.join()
            .map_err(|_| EngineError::Internal("transform worker reader panicked".into()))?
            .map_err(internal)
    };
    let (out, err) = (joined(out)?, joined(err)?);
    if status.success() {
        return Ok(Some(out));
    }
    Err(worker_error(status, &err))
}

/// The error a failed worker reported on stderr, or `engine.internal`.
fn worker_error(status: ExitStatus, stderr: &[u8]) -> EngineError {
    let reported = (status.code() == Some(WORKER_ERROR))
        .then(|| serde_json::from_slice::<serde_json::Value>(stderr).ok())
        .flatten();
    let text = |v: &serde_json::Value, k: &str| v[k].as_str().unwrap_or_default().to_owned();
    let num = |v: &serde_json::Value, k: &str| v[k].as_u64().unwrap_or_default() as usize;
    match reported {
        Some(v) if v["kind"] == "invalid_filter" => EngineError::InvalidFilter {
            language: FilterLanguage::Jq,
            reason: text(&v, "reason"),
        },
        Some(v) if v["kind"] == "runtime" => EngineError::FilterRuntime {
            reason: text(&v, "reason"),
        },
        Some(v) if v["kind"] == "invalid_json" => EngineError::InvalidJson {
            line: num(&v, "line"),
            column: num(&v, "column"),
        },
        _ => EngineError::Internal(format!(
            "transform worker failed ({status}): {}",
            String::from_utf8_lossy(stderr).trim()
        )),
    }
}

/// Logical lines of the old and new side, the rows, and the bytes of text they show.
type Diffed = (Vec<Line>, Vec<Line>, Vec<Row>, u64);

/// Line diff of two bodies. Never an approximate diff: past `deadline` it times out.
fn diff(
    old: &ResponseSnapshot,
    new: &ResponseSnapshot,
    deadline: Instant,
) -> Result<Diffed, EngineError> {
    let (a, b) = (old.read(0, old.len())?, new.read(0, new.len())?);
    let (la, lb) = (logical_lines(&a), logical_lines(&b));
    let sa: Vec<&[u8]> = la.iter().map(|&(s, e)| &a[s..e]).collect();
    let sb: Vec<&[u8]> = lb.iter().map(|&(s, e)| &b[s..e]).collect();
    if Instant::now() >= deadline {
        return Err(EngineError::TransformTimeout);
    }
    let ops = similar::capture_diff_slices_deadline(Algorithm::Myers, &sa, &sb, Some(deadline));
    if Instant::now() >= deadline {
        return Err(EngineError::TransformTimeout);
    }
    let mut rows = Vec::new();
    let mut bytes = 0u64;
    let mut push = |row: Row| {
        let (start, end) = match row {
            Row::Insert { new: i } => lb[i],
            Row::Equal { old: i, .. } | Row::Delete { old: i } => la[i],
        };
        bytes += (end - start) as u64;
        rows.push(row);
    };
    for op in ops {
        match op {
            DiffOp::Equal {
                old_index,
                new_index,
                len,
            } => (0..len).for_each(|i| {
                push(Row::Equal {
                    old: old_index + i,
                    new: new_index + i,
                });
            }),
            DiffOp::Delete {
                old_index, old_len, ..
            } => (old_index..old_index + old_len).for_each(|old| push(Row::Delete { old })),
            DiffOp::Insert {
                new_index, new_len, ..
            } => (new_index..new_index + new_len).for_each(|new| push(Row::Insert { new })),
            DiffOp::Replace {
                old_index,
                old_len,
                new_index,
                new_len,
            } => {
                (old_index..old_index + old_len).for_each(|old| push(Row::Delete { old }));
                (new_index..new_index + new_len).for_each(|new| push(Row::Insert { new }));
            }
        }
    }
    Ok((la, lb, rows, bytes))
}

/// The worker side: jaq with the core, standard (no `env`, `input`) and JSON
/// definitions, no module loading and an empty environment. No logger is installed and
/// `stderr` writes nothing, so filter output never reaches stderr (the error channel).
mod worker {
    use std::io::{self, BufRead, BufWriter, Read, Write};

    use jaq_core::load::{Arena, File, Loader};
    use jaq_core::native::{Filter, run, v};
    use jaq_core::{Compiler, Ctx, RunPtr, Vars, data, unwrap_valr};
    use jaq_json::Val;
    use serde_json::{Value, json};

    type D = data::JustLut<Val>;

    /// Reads `"<filter>"\n<body>` from stdin, writes each output as one line.
    pub(super) fn serve() -> Result<(), Value> {
        let mut stdin = io::stdin().lock();
        let mut header = String::new();
        stdin
            .read_line(&mut header)
            .map_err(|e| json!({ "kind": "io", "reason": e.to_string() }))?;
        let filter: String = serde_json::from_str(&header)
            .map_err(|e| json!({ "kind": "io", "reason": e.to_string() }))?;
        let invalid = |reason: String| json!({ "kind": "invalid_filter", "reason": reason });

        let arena = Arena::default();
        let defs = jaq_core::defs()
            .chain(jaq_std::defs())
            .chain(jaq_json::defs());
        let silent: Filter<RunPtr<D>> = ("stderr_empty", v(0), |_| Box::new(core::iter::empty()));
        let funs = jaq_core::funs::<D>()
            .chain(jaq_std::funs().filter(|(name, ..)| !matches!(*name, "env" | "stderr_empty")))
            .chain(jaq_json::funs())
            .chain([run::<D>(silent)]);
        let modules = Loader::new(defs)
            .load(
                &arena,
                File {
                    code: &filter,
                    path: (),
                },
            )
            .map_err(|errs| invalid(load_reason(&errs)))?;
        let compiled = Compiler::default()
            .with_funs(funs)
            .compile(modules)
            .map_err(|errs| {
                invalid(
                    errs.iter()
                        .flat_map(|(_, es)| es)
                        .map(|(name, u)| format!("undefined {} {name}", u.as_str()))
                        .collect::<Vec<_>>()
                        .join("; "),
                )
            })?;

        let mut body = Vec::new();
        stdin
            .read_to_end(&mut body)
            .map_err(|e| json!({ "kind": "io", "reason": e.to_string() }))?;
        let input = jaq_json::read::parse_single(&body).map_err(|_| {
            let (line, column) = match serde_json::from_slice::<Value>(&body) {
                Err(e) => (e.line(), e.column()),
                Ok(_) => (1, 1),
            };
            json!({ "kind": "invalid_json", "line": line, "column": column })
        })?;
        drop(body);

        let ctx = Ctx::<data::JustLut<Val>>::new(&compiled.lut, Vars::new([]));
        let mut out = BufWriter::new(io::stdout().lock());
        let io_err = |e: io::Error| json!({ "kind": "io", "reason": e.to_string() });
        for value in compiled.id.run((ctx, input)).map(unwrap_valr) {
            let value = value.map_err(|e| json!({ "kind": "runtime", "reason": e.to_string() }))?;
            writeln!(out, "{value}").map_err(io_err)?;
        }
        out.flush().map_err(io_err)
    }

    fn load_reason<P>(errs: &jaq_core::load::Errors<&str, P>) -> String {
        use jaq_core::load::Error;
        let near = |s: &str| s.chars().take(20).collect::<String>();
        errs.iter()
            .flat_map(|(_, e)| match e {
                Error::Io(v) => v
                    .iter()
                    .map(|(path, why)| format!("cannot load {path}: {why}"))
                    .collect::<Vec<_>>(),
                Error::Lex(v) => v
                    .iter()
                    .map(|(expect, at)| format!("expected {} near {:?}", expect.as_str(), near(at)))
                    .collect(),
                Error::Parse(v) => v
                    .iter()
                    .map(|(expect, at)| format!("expected {} near {:?}", expect.as_str(), near(at)))
                    .collect(),
            })
            .collect::<Vec<_>>()
            .join("; ")
    }
}
