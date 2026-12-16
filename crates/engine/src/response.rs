//! Responses kept per tab, read by the UI in pages.
//!
//! The body stays where the transport left it (memory or a spilled temp file); text
//! views index it into display lines (split at `\n`, long lines cut every
//! `MAX_LINE` bytes) so every call returns a bounded payload.

use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

use sendrook_model::cookie::parse_set_cookie;
use sendrook_model::{
    BodyInfo, HttpVersion, Id, ResponseBody, ResponseSource, ResponseView, SearchHit, SearchQuery,
    SendContext, TestResult, TextMode, TextPage,
};
use sendrook_workspace::WorkspaceError;

use crate::send::Ran;
use crate::{CancellationToken, Engine, EngineError, ExecutionResult};

/// Longest display line in bytes; longer lines continue on the next display line.
const MAX_LINE: u64 = 4096;
/// Text bytes per page; with JSON escaping the page stays well under 2 MB.
const PAGE_BYTES: u64 = 256 * 1024;
const MAX_PAGE_LINES: u32 = 1000;
const MAX_BYTES: u32 = 1024 * 1024;
const MAX_HITS: usize = 10_000;

/// The current and previous successful response of each tab (or view key).
#[derive(Debug, Default)]
pub(crate) struct ResponseStore {
    tabs: Mutex<HashMap<String, Snapshots>>,
}

#[derive(Debug)]
struct Snapshots {
    current: Arc<ResponseSnapshot>,
    previous: Option<Arc<ResponseSnapshot>>,
}

impl ResponseStore {
    fn tabs(&self) -> MutexGuard<'_, HashMap<String, Snapshots>> {
        self.tabs.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn get(&self, tab: &str) -> Result<Arc<ResponseSnapshot>, EngineError> {
        self.tabs()
            .get(tab)
            .map(|s| s.current.clone())
            .ok_or(EngineError::NoResponse)
    }

    /// Makes `snapshot` the current response of `tab` and the old current its
    /// previous; returns the previous id. The snapshot rotated out is released.
    fn rotate(&self, tab: &str, snapshot: Arc<ResponseSnapshot>) -> Option<Id> {
        let mut tabs = self.tabs();
        let (previous, released) = match tabs.remove(tab) {
            Some(old) => (Some(old.current), old.previous),
            None => (None, None),
        };
        let previous_id = previous.as_ref().map(|p| p.id);
        tabs.insert(
            tab.to_owned(),
            Snapshots {
                current: snapshot,
                previous,
            },
        );
        drop(tabs);
        // Deletes its files outside the lock (unless a reader still holds it).
        drop(released);
        previous_id
    }

    /// The current or previous snapshot `id` of any tab.
    pub(crate) fn snapshot(&self, id: Id) -> Result<Arc<ResponseSnapshot>, EngineError> {
        self.tabs()
            .values()
            .flat_map(|s| [Some(&s.current), s.previous.as_ref()])
            .flatten()
            .find(|s| s.id == id)
            .cloned()
            .ok_or(EngineError::SnapshotMissing)
    }

    /// Shows `snapshot` (described by `view`) under `key`, with no previous.
    pub(crate) fn install(&self, key: &str, snapshot: Arc<ResponseSnapshot>, view: ResponseView) {
        debug_assert_eq!(view.snapshot_id, snapshot.id, "the view shows the snapshot");
        let _released = self.tabs().insert(
            key.to_owned(),
            Snapshots {
                current: snapshot,
                previous: None,
            },
        );
    }

    /// Forgets the snapshots of `tab`; their files go with the last reader.
    fn remove(&self, tab: &str) {
        let _released = self.tabs().remove(tab);
    }
}

/// Temp files owned by the live snapshots of every engine over one
/// [`crate::EngineShared`]: a quitting app drops nothing, so it deletes them here.
#[derive(Debug, Default)]
pub(crate) struct ResponseFiles(Mutex<HashSet<PathBuf>>);

impl ResponseFiles {
    fn paths(&self) -> MutexGuard<'_, HashSet<PathBuf>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Deletes every file still owned by a snapshot.
    pub(crate) fn remove_all(&self) {
        let paths = std::mem::take(&mut *self.paths());
        for path in paths {
            let _ = std::fs::remove_file(path);
        }
    }
}

/// An immutable response (id, metadata, body) kept for paging, filter, diff and
/// examples; the temp files it owns are deleted when the last reader lets go.
#[derive(Debug)]
pub struct ResponseSnapshot {
    pub(crate) id: Id,
    #[expect(dead_code, reason = "the request this answers; nothing reads it yet")]
    pub(crate) request_id: Id,
    pub(crate) status: u16,
    pub(crate) reason: String,
    pub(crate) headers: Vec<(String, String)>,
    pub(crate) version: HttpVersion,
    pub(crate) mime: Option<String>,
    pub(crate) body: ResponseBody,
    pub(crate) wire: Option<ResponseBody>,
    /// Values the send of this response hid (secrets, auth values): an example
    /// saved from it masks them.
    pub(crate) secrets: Vec<String>,
    /// Test results of the send that produced this response (scripts and assertions).
    pub(crate) tests: Vec<TestResult>,
    /// Body bytes as received (before any content decoding); the decoded length
    /// unless a send says otherwise.
    pub(crate) received: u64,
    /// Where the files of `body` and `wire` are registered; `None` when `body` is a
    /// file the snapshot only reads (an example's body in the workspace): it is never
    /// deleted.
    files: Option<Arc<ResponseFiles>>,
    len: u64,
    is_text: bool,
    raw: Mutex<Option<Arc<Text>>>,
    pretty: Mutex<Option<Arc<Text>>>,
}

impl Drop for ResponseSnapshot {
    fn drop(&mut self) {
        let Some(files) = &self.files else { return };
        let mine: Vec<&Path> = {
            let mut registered = files.paths();
            // Unregistered = already deleted by `ResponseFiles::remove_all`.
            self.owned_files()
                .filter(|p| registered.remove(*p))
                .collect()
        };
        for path in mine {
            let _ = std::fs::remove_file(path);
        }
    }
}

/// Display-line index over the raw body or a formatted copy of it.
#[derive(Debug)]
struct Text {
    /// `None` = the body itself.
    formatted: Option<Vec<u8>>,
    len: u64,
    /// Byte offset where each display line starts.
    starts: Vec<u64>,
}

impl ResponseSnapshot {
    /// A new snapshot (fresh id) owning `body` and `wire`, registered in `files` until
    /// dropped; reads the body's length and, without a mime type, its first KiB, so
    /// call it off the async threads.
    #[allow(clippy::too_many_arguments, reason = "crate-private; one caller")]
    pub(crate) fn new(
        request_id: Id,
        status: u16,
        reason: String,
        version: HttpVersion,
        headers: Vec<(String, String)>,
        body: ResponseBody,
        wire: Option<ResponseBody>,
        files: &Arc<ResponseFiles>,
    ) -> io::Result<ResponseSnapshot> {
        Self::build(
            request_id,
            status,
            reason,
            version,
            headers,
            body,
            wire,
            Some(Arc::clone(files)),
        )
    }

    /// A new snapshot reading its body from `path`, which it never deletes (see
    /// [`ResponseSnapshot::new`]).
    pub(crate) fn borrowing(
        request_id: Id,
        status: u16,
        reason: String,
        version: HttpVersion,
        headers: Vec<(String, String)>,
        path: PathBuf,
    ) -> io::Result<ResponseSnapshot> {
        let body = ResponseBody::File(path);
        Self::build(
            request_id, status, reason, version, headers, body, None, None,
        )
    }

    /// A new snapshot of `body` kept in memory (a stored history response, or header
    /// lines to compare); it owns no file.
    pub(crate) fn in_memory(
        request_id: Id,
        status: u16,
        reason: String,
        version: HttpVersion,
        headers: Vec<(String, String)>,
        body: Vec<u8>,
    ) -> io::Result<ResponseSnapshot> {
        let body = ResponseBody::Memory(body);
        Self::build(
            request_id, status, reason, version, headers, body, None, None,
        )
    }

    #[allow(
        clippy::too_many_arguments,
        reason = "private; one call per constructor"
    )]
    fn build(
        request_id: Id,
        status: u16,
        reason: String,
        version: HttpVersion,
        headers: Vec<(String, String)>,
        body: ResponseBody,
        wire: Option<ResponseBody>,
        files: Option<Arc<ResponseFiles>>,
    ) -> io::Result<ResponseSnapshot> {
        let mime = mime_of(&headers);
        let mut snapshot = ResponseSnapshot {
            id: Id::new(),
            request_id,
            status,
            reason,
            version,
            headers,
            len: 0,
            is_text: false,
            mime,
            body,
            wire,
            secrets: Vec::new(),
            tests: Vec::new(),
            received: 0,
            files,
            raw: Mutex::new(None),
            pretty: Mutex::new(None),
        };
        // Registered before anything can fail: an error drops (and deletes) them.
        if let Some(files) = &snapshot.files {
            let mut registered = files.paths();
            registered.extend(snapshot.owned_files().map(Path::to_path_buf));
        }
        snapshot.len = match &snapshot.body {
            ResponseBody::Memory(bytes) => bytes.len() as u64,
            ResponseBody::File(path) => std::fs::metadata(path)?.len(),
        };
        snapshot.received = snapshot.len;
        snapshot.is_text = match &snapshot.mime {
            Some(m) => is_text_mime(m),
            None => sniff_text(&snapshot.read_body(0, 1024)?),
        };
        Ok(snapshot)
    }

    /// The files this snapshot deletes when dropped.
    fn owned_files(&self) -> impl Iterator<Item = &Path> {
        let body = self.files.as_ref().map(|_| &self.body);
        let wire = self.files.as_ref().and(self.wire.as_ref());
        [body, wire].into_iter().flatten().filter_map(|b| match b {
            ResponseBody::File(path) => Some(path.as_path()),
            ResponseBody::Memory(_) => None,
        })
    }

    /// Body bytes `start..start + len`, clamped to the body.
    pub fn read(&self, start: u64, len: u64) -> Result<Vec<u8>, EngineError> {
        self.read_body(start, len).map_err(io_err)
    }

    /// Body length in bytes (decoded).
    pub fn len(&self) -> u64 {
        self.len
    }

    /// The body is empty.
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn is_text(&self) -> bool {
        self.is_text
    }

    /// HTTP status code.
    pub fn status(&self) -> u16 {
        self.status
    }

    /// Reason phrase of the status line.
    pub fn reason(&self) -> &str {
        &self.reason
    }

    pub fn version(&self) -> HttpVersion {
        self.version
    }

    /// Response headers in wire order.
    pub fn headers(&self) -> &[(String, String)] {
        &self.headers
    }

    /// Values the send of this response hid (secrets, auth values).
    pub fn secrets(&self) -> &[String] {
        &self.secrets
    }

    /// Test results of the send that produced this response.
    pub fn tests(&self) -> &[TestResult] {
        &self.tests
    }

    /// Body bytes as received (before any content decoding).
    pub fn received(&self) -> u64 {
        self.received
    }

    fn read_body(&self, offset: u64, len: u64) -> io::Result<Vec<u8>> {
        let end = self.len.min(offset.saturating_add(len));
        let offset = offset.min(end);
        match &self.body {
            ResponseBody::Memory(bytes) => Ok(bytes[offset as usize..end as usize].to_vec()),
            ResponseBody::File(path) => {
                let mut file = File::open(path)?;
                file.seek(SeekFrom::Start(offset))?;
                let mut out = Vec::with_capacity((end - offset) as usize);
                file.take(end - offset).read_to_end(&mut out)?;
                Ok(out)
            }
        }
    }

    fn whole_body(&self) -> io::Result<Vec<u8>> {
        match &self.body {
            ResponseBody::Memory(bytes) => Ok(bytes.clone()),
            ResponseBody::File(path) => std::fs::read(path),
        }
    }

    fn text(&self, mode: TextMode) -> io::Result<Arc<Text>> {
        let raw = cached(&self.raw, || self.index_body().map(Arc::new))?;
        if mode == TextMode::Raw {
            return Ok(raw);
        }
        cached(&self.pretty, || {
            Ok(match self.formatted()? {
                Some(bytes) => Arc::new(Text {
                    len: bytes.len() as u64,
                    starts: index(&mut bytes.as_slice())?,
                    formatted: Some(bytes),
                }),
                None => raw,
            })
        })
    }

    fn index_body(&self) -> io::Result<Text> {
        let starts = match &self.body {
            ResponseBody::Memory(bytes) => index(&mut bytes.as_slice())?,
            ResponseBody::File(path) => index(&mut File::open(path)?)?,
        };
        Ok(Text {
            formatted: None,
            len: self.len,
            starts,
        })
    }

    /// Pretty-printed JSON/XML by mime type; `None` = show the raw text.
    fn formatted(&self) -> io::Result<Option<Vec<u8>>> {
        let mime = self.mime.as_deref().unwrap_or("");
        let format: fn(&str) -> Result<String, _> = if mime.contains("json") {
            sendrook_import::format::pretty_json
        } else if mime.contains("xml") {
            sendrook_import::format::pretty_xml
        } else {
            return Ok(None);
        };
        let body = self.whole_body()?;
        Ok(std::str::from_utf8(&body)
            .ok()
            .and_then(|s| format(s).ok())
            .map(String::into_bytes))
    }

    fn read_text(&self, text: &Text, start: u64, end: u64) -> io::Result<Vec<u8>> {
        match &text.formatted {
            Some(bytes) => Ok(bytes[start as usize..end as usize].to_vec()),
            None => self.read_body(start, end - start),
        }
    }

    /// Display lines `first..last` of `text`, newline stripped.
    fn lines(&self, text: &Text, first: usize, last: usize) -> io::Result<Vec<String>> {
        if first >= last {
            return Ok(vec![]);
        }
        let start_of = |i: usize| text.starts.get(i).copied().unwrap_or(text.len);
        let base = start_of(first);
        let bytes = self.read_text(text, base, start_of(last))?;
        Ok((first..last)
            .map(|i| {
                let mut line =
                    &bytes[(start_of(i) - base) as usize..(start_of(i + 1) - base) as usize];
                if let Some(rest) = line.strip_suffix(b"\n") {
                    line = rest.strip_suffix(b"\r").unwrap_or(rest);
                }
                String::from_utf8_lossy(line).into_owned()
            })
            .collect())
    }

    fn page(&self, mode: TextMode, start: u64, count: u32) -> io::Result<TextPage> {
        let text = self.text(mode)?;
        let total = text.starts.len();
        let first = usize::try_from(start).unwrap_or(usize::MAX).min(total);
        let mut last = first;
        let limit = first + count.min(MAX_PAGE_LINES) as usize;
        let start_of = |i: usize| text.starts.get(i).copied().unwrap_or(text.len);
        while last < limit.min(total)
            && (last == first || start_of(last + 1) - start_of(first) <= PAGE_BYTES)
        {
            last += 1;
        }
        Ok(TextPage {
            start: first as u64,
            lines: self.lines(&text, first, last)?,
            total_lines: total as u64,
        })
    }

    fn search(&self, mode: TextMode, re: &regex::Regex) -> io::Result<Vec<SearchHit>> {
        let text = self.text(mode)?;
        let total = text.starts.len();
        let start_of = |i: usize| text.starts.get(i).copied().unwrap_or(text.len);
        let mut hits = Vec::new();
        let mut first = 0;
        while first < total {
            let mut last = first + 1;
            while last < total && start_of(last + 1) - start_of(first) <= 4 * PAGE_BYTES {
                last += 1;
            }
            for (offset, line) in self.lines(&text, first, last)?.iter().enumerate() {
                for m in re.find_iter(line) {
                    hits.push(SearchHit {
                        line: (first + offset) as u64,
                        start: m.start() as u32,
                        end: m.end() as u32,
                    });
                    if hits.len() == MAX_HITS {
                        return Ok(hits);
                    }
                }
            }
            first = last;
        }
        Ok(hits)
    }
}

/// Start offsets of the display lines in `reader`.
fn index(reader: &mut impl Read) -> io::Result<Vec<u64>> {
    let mut starts = vec![0];
    let (mut pos, mut line_start) = (0u64, 0u64);
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = reader.read(&mut buf)?;
        if n == 0 {
            return Ok(starts);
        }
        for &b in &buf[..n] {
            // Cut long lines at a UTF-8 character boundary (at most 3 bytes late; invalid
            // UTF-8 may have none), never before their `\n`.
            let len = pos - line_start;
            if b != b'\n' && (len >= MAX_LINE + 3 || (len >= MAX_LINE && b & 0xC0 != 0x80)) {
                starts.push(pos);
                line_start = pos;
            }
            pos += 1;
            if b == b'\n' {
                starts.push(pos);
                line_start = pos;
            }
        }
    }
}

/// The text in `slot`, built by `build` on first use.
fn cached(
    slot: &Mutex<Option<Arc<Text>>>,
    build: impl FnOnce() -> io::Result<Arc<Text>>,
) -> io::Result<Arc<Text>> {
    let mut slot = slot.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(text) = slot.as_ref() {
        return Ok(text.clone());
    }
    let text = build()?;
    *slot = Some(text.clone());
    Ok(text)
}

pub(crate) fn mime_of(headers: &[(String, String)]) -> Option<String> {
    headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("content-type"))
        .map(|(_, v)| {
            v.split(';')
                .next()
                .unwrap_or("")
                .trim()
                .to_ascii_lowercase()
        })
        .filter(|m| !m.is_empty())
}

pub(crate) fn is_text_mime(mime: &str) -> bool {
    mime.starts_with("text/")
        || ["json", "xml", "javascript", "x-www-form-urlencoded", "yaml"]
            .iter()
            .any(|t| mime.contains(t))
}

/// No mime type: text when the first KiB is UTF-8 (a cut last character allowed)
/// without NUL bytes.
pub(crate) fn sniff_text(head: &[u8]) -> bool {
    !head.contains(&0)
        && match std::str::from_utf8(head) {
            Ok(_) => true,
            Err(e) => e.error_len().is_none(),
        }
}

fn io_err(e: io::Error) -> EngineError {
    EngineError::Internal(e.to_string())
}

impl Engine {
    /// Sends `id` and keeps the response for `tab`; `None` = cancelled.
    pub async fn send_for_tab(
        &self,
        tab: &str,
        id: Id,
        ctx: SendContext,
        cancel: CancellationToken,
    ) -> Result<Option<ResponseView>, EngineError> {
        let mut ran = Ran::default();
        let result = self.run(id, ctx, cancel, Some(tab), &mut ran).await?;
        let Ran {
            secrets,
            history_id,
        } = ran;
        let (response, sent, warnings, tests, script_logs) = match result {
            ExecutionResult::Completed {
                response,
                sent,
                warnings,
                tests,
                script_logs,
            } => (response, sent, warnings, tests, script_logs),
            ExecutionResult::Cancelled => return Ok(None),
        };
        let wire_len = response.wire_body.is_some().then_some(response.size.wire);
        let received = response.size.wire;
        let kept_tests = tests.clone();
        let (status, reason, headers) = (
            response.status,
            response.reason.clone(),
            response.headers.clone(),
        );
        let version = response.version;
        let (body, wire) = (response.body, response.wire_body);
        let files = Arc::clone(&self.shared.response_files);
        let snapshot = Arc::new(
            self.blocking(move || {
                let snapshot =
                    ResponseSnapshot::new(id, status, reason, version, headers, body, wire, &files);
                snapshot.map(|mut s| {
                    s.secrets = secrets;
                    s.tests = kept_tests;
                    s.received = received;
                    s
                })
            })
            .await?
            .map_err(io_err)?,
        );
        let view = ResponseView {
            snapshot_id: snapshot.id,
            previous_snapshot_id: None,
            history_id,
            source: ResponseSource::Live,
            status: response.status,
            reason: response.reason,
            version: response.version,
            url: response.url,
            cookies: response
                .headers
                .iter()
                .filter(|(k, _)| k.eq_ignore_ascii_case("set-cookie"))
                .filter_map(|(_, v)| parse_set_cookie(v))
                .collect(),
            headers: response.headers,
            body: BodyInfo {
                len: snapshot.len(),
                mime: snapshot.mime.clone(),
                is_text: snapshot.is_text(),
                wire_len,
            },
            size: response.size,
            timing: Some(response.timing),
            redirects: response.redirects,
            tls: response.tls,
            sent: Some(sent),
            encoding: response.encoding,
            warnings,
            script_logs,
            tests,
        };
        let previous_snapshot_id = self.responses.rotate(tab, snapshot);
        Ok(Some(ResponseView {
            previous_snapshot_id,
            ..view
        }))
    }

    /// At most 1000 lines per call (fewer when the lines are long).
    pub async fn response_text(
        &self,
        tab: &str,
        mode: TextMode,
        start: u64,
        count: u32,
    ) -> Result<TextPage, EngineError> {
        let stored = self.responses.get(tab)?;
        self.blocking(move || stored.page(mode, start, count))
            .await?
            .map_err(io_err)
    }

    /// At most 1 MiB per call.
    pub async fn response_bytes(
        &self,
        tab: &str,
        offset: u64,
        len: u32,
    ) -> Result<Vec<u8>, EngineError> {
        let stored = self.responses.get(tab)?;
        let len = u64::from(len.min(MAX_BYTES));
        self.blocking(move || stored.read(offset, len)).await?
    }

    /// At most 10 000 hits.
    pub async fn response_search(
        &self,
        tab: &str,
        q: SearchQuery,
    ) -> Result<Vec<SearchHit>, EngineError> {
        let stored = self.responses.get(tab)?;
        let pattern = if q.regex {
            q.pattern
        } else {
            regex::escape(&q.pattern)
        };
        let re = regex::RegexBuilder::new(&pattern)
            .case_insensitive(!q.case_sensitive)
            .build()
            .map_err(|e| EngineError::BadRegex {
                reason: e.to_string(),
            })?;
        self.blocking(move || stored.search(q.mode, &re))
            .await?
            .map_err(io_err)
    }

    /// Copies the body to `dest`; returns the bytes written.
    pub async fn save_response_body(&self, tab: &str, dest: &Path) -> Result<u64, EngineError> {
        let stored = self.responses.get(tab)?;
        let dest = dest.to_path_buf();
        self.blocking(move || {
            match &stored.body {
                ResponseBody::Memory(bytes) => std::fs::write(&dest, bytes).map(|()| stored.len),
                ResponseBody::File(path) => std::fs::copy(path, &dest),
            }
            .map_err(|source| WorkspaceError::Io { path: dest, source })
        })
        .await?
        .map_err(EngineError::from)
    }

    /// Releases the current and previous response of `tab`; their spilled files are
    /// deleted once no reader holds them.
    pub fn close_response(&self, tab: &str) {
        self.responses.remove(tab);
    }

    /// The current or previous response snapshot `id` of any tab;
    /// [`EngineError::SnapshotMissing`] once it is gone.
    pub fn response_snapshot(&self, id: Id) -> Result<Arc<ResponseSnapshot>, EngineError> {
        self.responses.snapshot(id)
    }
}
