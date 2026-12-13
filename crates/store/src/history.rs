//! The history database: entries, their full-text rows, retention and paging.

use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use rusqlite::types::{Type, Value};
use rusqlite::{Connection, OptionalExtension, Row, Transaction, params, params_from_iter};
use sendrook_model::{
    ConsoleScriptLog, Diagnostic, HistoryBody, HistoryCursor, HistoryEntry, HistoryOutcome,
    HistoryPage, HistoryQuery, HistoryResponse, HistorySettings, HistoryStats, HistorySummary, Id,
    Request, SentRequest, TestResult,
};

use crate::{StoreError, schema};

pub(crate) const DAY_MS: i64 = 86_400_000;
/// Leading bytes of each body that go into the search index.
const INDEXED_BODY_BYTES: usize = 64 * 1024;
pub(crate) const DEFAULT_LIMIT: u32 = 50;
pub(crate) const MAX_LIMIT: u32 = 200;
/// Shorter search text matches the URL and request name only.
const MIN_FTS_CHARS: usize = 3;

const SUMMARY_COLUMNS: &str = "id, workspace_id, request_id, request_name, environment_id, \
    environment_name, started_unix_ms, elapsed_us, method, url, outcome, status, reason, \
    error_code, body_len, truncated, redacted";

/// A send to record. `search_headers` holds the (already masked) header lines to index.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewEntry {
    pub id: Id,
    pub workspace_id: Id,
    pub request_id: Id,
    pub request_name: String,
    pub environment_id: Option<Id>,
    pub environment_name: Option<String>,
    pub started_unix_ms: i64,
    pub elapsed_us: Option<u64>,
    pub method: String,
    pub url: String,
    pub outcome: HistoryOutcome,
    pub status: Option<u16>,
    pub reason: Option<String>,
    pub error_code: Option<String>,
    pub body_len: u64,
    pub truncated: bool,
    pub redacted: bool,
    pub parent_id: Option<Id>,
    pub request: Request,
    pub sent: Option<SentRequest>,
    pub request_body: HistoryBody,
    pub response: Option<HistoryResponse>,
    pub body: Option<Vec<u8>>,
    pub warnings: Vec<Diagnostic>,
    /// Results of the send's post-response scripts, already masked.
    pub tests: Vec<TestResult>,
    /// Console output of the send's scripts, already masked.
    pub script_logs: Vec<ConsoleScriptLog>,
    pub search_headers: String,
}

/// A stored response body: possibly cut, with its media type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredBody {
    pub bytes: Vec<u8>,
    pub truncated: bool,
    pub mime: Option<String>,
}

/// History database shared by every workspace. Synchronous: callers run it off async tasks.
pub struct History {
    conn: Mutex<Connection>,
    revision: AtomicU64,
}

impl History {
    /// Opens (creating if needed) the database at `path` and brings its schema up to date.
    /// A database written by a newer version is refused without being modified.
    pub fn open(path: &Path) -> Result<History, StoreError> {
        let unavailable = |e: rusqlite::Error| StoreError::Unavailable {
            reason: e.to_string(),
        };
        let mut conn = Connection::open(path).map_err(unavailable)?;
        let found = schema::user_version(&conn).map_err(unavailable)?;
        if found > schema::VERSION {
            return Err(StoreError::TooNew {
                found,
                known: schema::VERSION,
            });
        }
        conn.busy_timeout(Duration::from_secs(2))
            .map_err(unavailable)?;
        conn.pragma_update_and_check(None, "journal_mode", "WAL", |r| r.get::<_, String>(0))
            .map_err(unavailable)?;
        schema::migrate(&mut conn, found)?;
        private(path)?;
        Ok(Self::new(conn))
    }

    /// An in-memory database with the same schema.
    pub fn memory() -> Result<History, StoreError> {
        let mut conn = Connection::open_in_memory().map_err(|e| StoreError::Unavailable {
            reason: e.to_string(),
        })?;
        schema::migrate(&mut conn, 0)?;
        Ok(Self::new(conn))
    }

    fn new(conn: Connection) -> Self {
        Self {
            conn: Mutex::new(conn),
            revision: AtomicU64::new(0),
        }
    }

    pub(crate) fn lock(&self) -> MutexGuard<'_, Connection> {
        self.conn.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn changed(&self, rows: u64) {
        if rows > 0 {
            self.revision.fetch_add(1, Ordering::SeqCst);
        }
    }

    /// Increases after every insert, delete, prune or clear that changed rows.
    pub fn revision(&self) -> u64 {
        self.revision.load(Ordering::SeqCst)
    }

    /// Stores `entry` and applies `limits` in the same transaction.
    pub fn insert(
        &self,
        entry: NewEntry,
        limits: &HistorySettings,
        now_ms: i64,
    ) -> Result<HistorySummary, StoreError> {
        let text = search_text(&entry);
        let mut conn = self.lock();
        let tx = conn.transaction()?;
        tx.execute(
            "INSERT INTO entry (id, workspace_id, request_id, request_name, environment_id, \
             environment_name, started_unix_ms, elapsed_us, method, url, outcome, status, reason, \
             error_code, body_len, truncated, redacted, parent_id, request_json, sent_json, \
             request_body_json, response_json, warnings_json, mime, body, tests_json, \
             script_logs_json) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, \
             ?18, ?19, ?20, ?21, ?22, ?23, ?24, ?25, ?26, ?27)",
            params![
                entry.id.to_string(),
                entry.workspace_id.to_string(),
                entry.request_id.to_string(),
                entry.request_name,
                entry.environment_id.map(|id| id.to_string()),
                entry.environment_name,
                entry.started_unix_ms,
                entry.elapsed_us.map(to_i64),
                entry.method,
                entry.url,
                outcome_text(entry.outcome),
                entry.status,
                entry.reason,
                entry.error_code,
                to_i64(entry.body_len),
                entry.truncated,
                entry.redacted,
                entry.parent_id.map(|id| id.to_string()),
                serde_json::to_string(&entry.request)?,
                entry.sent.as_ref().map(serde_json::to_string).transpose()?,
                serde_json::to_string(&entry.request_body)?,
                entry
                    .response
                    .as_ref()
                    .map(serde_json::to_string)
                    .transpose()?,
                serde_json::to_string(&entry.warnings)?,
                entry.response.as_ref().and_then(|r| r.mime.as_deref()),
                entry.body.as_deref(),
                serde_json::to_string(&entry.tests)?,
                serde_json::to_string(&entry.script_logs)?,
            ],
        )?;
        tx.execute(
            "INSERT INTO entry_fts (rowid, text) VALUES (?1, ?2)",
            params![tx.last_insert_rowid(), text],
        )?;
        prune_in(&tx, now_ms, limits)?;
        tx.commit()?;
        self.changed(1);

        Ok(HistorySummary {
            preview: url_path(&entry.url),
            id: entry.id,
            workspace_id: entry.workspace_id,
            request_id: entry.request_id,
            request_name: entry.request_name,
            environment_id: entry.environment_id,
            environment_name: entry.environment_name,
            started_unix_ms: entry.started_unix_ms,
            elapsed_us: entry.elapsed_us,
            method: entry.method,
            url: entry.url,
            outcome: entry.outcome,
            status: entry.status,
            reason: entry.reason,
            error_code: entry.error_code,
            body_len: entry.body_len,
            truncated: entry.truncated,
            redacted: entry.redacted,
        })
    }

    /// One page of a workspace's entries, newest first, optionally filtered by request and text.
    pub fn list(&self, workspace_id: Id, query: &HistoryQuery) -> Result<HistoryPage, StoreError> {
        let limit = match query.limit {
            0 => DEFAULT_LIMIT,
            n => n.min(MAX_LIMIT),
        };
        let mut sql = format!("SELECT {SUMMARY_COLUMNS} FROM entry WHERE workspace_id = ?");
        let mut args = vec![Value::Text(workspace_id.to_string())];
        if let Some(request_id) = query.request_id {
            sql.push_str(" AND request_id = ?");
            args.push(Value::Text(request_id.to_string()));
        }
        if let Some(before) = query.before {
            sql.push_str(" AND (started_unix_ms < ? OR (started_unix_ms = ? AND id < ?))");
            args.push(Value::Integer(before.started_unix_ms));
            args.push(Value::Integer(before.started_unix_ms));
            args.push(Value::Text(before.id.to_string()));
        }
        let text = query.text.as_deref().map(str::trim).unwrap_or_default();
        if text.chars().count() >= MIN_FTS_CHARS {
            sql.push_str(" AND rowid IN (SELECT rowid FROM entry_fts WHERE entry_fts MATCH ?)");
            args.push(Value::Text(format!("\"{}\"", text.replace('"', "\"\""))));
        } else if !text.is_empty() {
            sql.push_str(r" AND (url LIKE ? ESCAPE '\' OR request_name LIKE ? ESCAPE '\')");
            let pattern = format!("%{}%", escape_like(text));
            args.push(Value::Text(pattern.clone()));
            args.push(Value::Text(pattern));
        }
        sql.push_str(" ORDER BY started_unix_ms DESC, id DESC LIMIT ?");
        args.push(Value::Integer(i64::from(limit) + 1));

        let conn = self.lock();
        let mut entries = conn
            .prepare(&sql)?
            .query_map(params_from_iter(args), summary)?
            .collect::<Result<Vec<_>, _>>()?;
        let next = if entries.len() > limit as usize {
            entries.truncate(limit as usize);
            entries.last().map(|s| HistoryCursor {
                started_unix_ms: s.started_unix_ms,
                id: s.id,
            })
        } else {
            None
        };
        Ok(HistoryPage {
            entries,
            next,
            revision: self.revision(),
        })
    }

    pub fn get(&self, id: Id) -> Result<Option<HistoryEntry>, StoreError> {
        let conn = self.lock();
        let row = conn
            .query_row(
                &format!(
                    "SELECT {SUMMARY_COLUMNS}, parent_id, request_json, sent_json, \
                     request_body_json, response_json, warnings_json, tests_json, \
                     script_logs_json FROM entry WHERE id = ?1"
                ),
                [id.to_string()],
                |r| {
                    Ok((
                        summary(r)?,
                        opt_id(r, 17)?,
                        r.get::<_, String>(18)?,
                        r.get::<_, Option<String>>(19)?,
                        r.get::<_, String>(20)?,
                        r.get::<_, Option<String>>(21)?,
                        r.get::<_, String>(22)?,
                        (r.get::<_, String>(23)?, r.get::<_, String>(24)?),
                    ))
                },
            )
            .optional()?;
        drop(conn);
        let Some((summary, parent_id, request, sent, request_body, response, warnings, scripts)) =
            row
        else {
            return Ok(None);
        };
        let (tests, script_logs) = scripts;
        Ok(Some(HistoryEntry {
            summary,
            parent_id,
            request: serde_json::from_str(&request)?,
            sent: sent.as_deref().map(serde_json::from_str).transpose()?,
            request_body: serde_json::from_str(&request_body)?,
            response: response.as_deref().map(serde_json::from_str).transpose()?,
            warnings: serde_json::from_str(&warnings)?,
            script_logs: serde_json::from_str(&script_logs)?,
            tests: serde_json::from_str(&tests)?,
        }))
    }

    /// The stored response body; `None` when the entry is gone or has no body.
    pub fn body(&self, id: Id) -> Result<Option<StoredBody>, StoreError> {
        self.body_head(id, usize::MAX)
    }

    /// The first `max` bytes of the stored response body, read without the rest.
    pub fn body_head(&self, id: Id, max: usize) -> Result<Option<StoredBody>, StoreError> {
        let max = i64::try_from(max).unwrap_or(i64::MAX);
        let row = self
            .lock()
            .query_row(
                "SELECT substr(CAST(body AS BLOB), 1, ?2), truncated, mime FROM entry \
                 WHERE id = ?1",
                params![id.to_string(), max],
                |r| Ok((r.get::<_, Option<Vec<u8>>>(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;
        Ok(row.and_then(|(bytes, truncated, mime)| {
            bytes.map(|bytes| StoredBody {
                bytes,
                truncated,
                mime,
            })
        }))
    }

    pub fn delete(&self, ids: &[Id]) -> Result<u64, StoreError> {
        let mut conn = self.lock();
        let tx = conn.transaction()?;
        let mut removed = 0;
        for id in ids {
            removed += delete_where(&tx, "id = ?1", params![id.to_string()])?;
        }
        tx.commit()?;
        self.changed(removed);
        Ok(removed)
    }

    /// Removes one workspace's entries, or every entry when `workspace_id` is `None`.
    pub fn clear(&self, workspace_id: Option<Id>) -> Result<u64, StoreError> {
        let mut conn = self.lock();
        let tx = conn.transaction()?;
        let removed = match workspace_id {
            Some(id) => delete_where(&tx, "workspace_id = ?1", params![id.to_string()])?,
            None => delete_where(&tx, "1", params![])?,
        };
        tx.commit()?;
        self.changed(removed);
        Ok(removed)
    }

    /// Applies `limits` over every workspace: drops entries older than `max_days`, then all
    /// but the newest `max_entries`.
    pub fn prune(&self, now_ms: i64, limits: &HistorySettings) -> Result<u64, StoreError> {
        let mut conn = self.lock();
        let tx = conn.transaction()?;
        let removed = prune_in(&tx, now_ms, limits)?;
        tx.commit()?;
        self.changed(removed);
        Ok(removed)
    }

    /// Entry count and stored bytes of one workspace.
    pub fn stats(&self, workspace_id: Id) -> Result<HistoryStats, StoreError> {
        let conn = self.lock();
        let (entries, bytes) = conn.query_row(
            "SELECT count(*), coalesce(sum(coalesce(length(body), 0) + length(request_json) \
             + coalesce(length(sent_json), 0) + length(request_body_json) \
             + coalesce(length(response_json), 0) + length(warnings_json)), 0) \
             FROM entry WHERE workspace_id = ?1",
            [workspace_id.to_string()],
            |r| Ok((r.get::<_, u32>(0)?, u64_at(r, 1)?)),
        )?;
        Ok(HistoryStats { entries, bytes })
    }

    /// Entries over every workspace.
    pub fn count(&self) -> Result<u64, StoreError> {
        Ok(self
            .lock()
            .query_row("SELECT count(*) FROM entry", [], |r| u64_at(r, 0))?)
    }

    /// Writes a compacted copy of the database to `path`, which must not exist.
    pub fn backup_to(&self, path: &Path) -> Result<(), StoreError> {
        let target = path.to_str().ok_or_else(|| StoreError::Path {
            path: path.to_owned(),
        })?;
        self.lock().execute("VACUUM INTO ?1", [target])?;
        private(path)
    }
}

/// Makes the database at `path` and its journal files readable by the owner only (a
/// no-op off Unix): entries keep request and response bodies.
fn private(path: &Path) -> Result<(), StoreError> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        for suffix in ["", "-wal", "-shm"] {
            let mut name = path.as_os_str().to_owned();
            name.push(suffix);
            match std::fs::set_permissions(&name, std::fs::Permissions::from_mode(0o600)) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                    return Err(StoreError::Unavailable {
                        reason: e.to_string(),
                    });
                }
                _ => {}
            }
        }
    }
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}

/// Deletes the entries matching `condition` together with their search rows.
fn delete_where(
    tx: &Transaction<'_>,
    condition: &str,
    args: &[&dyn rusqlite::ToSql],
) -> Result<u64, StoreError> {
    tx.execute(
        &format!(
            "DELETE FROM entry_fts WHERE rowid IN (SELECT rowid FROM entry WHERE {condition})"
        ),
        args,
    )?;
    let removed = tx.execute(&format!("DELETE FROM entry WHERE {condition}"), args)?;
    Ok(removed as u64)
}

fn prune_in(
    tx: &Transaction<'_>,
    now_ms: i64,
    limits: &HistorySettings,
) -> Result<u64, StoreError> {
    let cutoff = now_ms.saturating_sub(i64::from(limits.max_days).saturating_mul(DAY_MS));
    delete_where(
        tx,
        "started_unix_ms < ?1 OR rowid IN (SELECT rowid FROM entry \
         ORDER BY started_unix_ms DESC, id DESC LIMIT -1 OFFSET ?2)",
        params![cutoff, i64::from(limits.max_entries)],
    )
}

/// Indexed text: URL, name, header lines, and the leading text of both bodies.
fn search_text(entry: &NewEntry) -> String {
    let mut text = String::new();
    for part in [&entry.url, &entry.request_name, &entry.search_headers] {
        text.push_str(part);
        text.push('\n');
    }
    match &entry.request_body {
        HistoryBody::Text { text: body, .. } => {
            text.push_str(leading(body));
            text.push('\n');
        }
        HistoryBody::Form { fields } => {
            for (name, value) in fields {
                text.push_str(name);
                text.push('=');
                text.push_str(leading(value));
                text.push('\n');
            }
        }
        HistoryBody::Multipart { parts } => {
            for part in parts {
                if let Some(value) = &part.text {
                    text.push_str(&part.name);
                    text.push('=');
                    text.push_str(leading(value));
                    text.push('\n');
                }
            }
        }
        HistoryBody::None | HistoryBody::File { .. } => {}
    }
    if let Some(body) = &entry.body {
        let head = &body[..body.len().min(INDEXED_BODY_BYTES)];
        // A NUL byte marks binary content, which is not indexed.
        if !head.contains(&0) {
            text.push_str(&String::from_utf8_lossy(head));
        }
    }
    text
}

/// The first `INDEXED_BODY_BYTES` of `text`, cut at a character boundary.
fn leading(text: &str) -> &str {
    let mut end = text.len().min(INDEXED_BODY_BYTES);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

fn escape_like(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if matches!(c, '%' | '_' | '\\') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// Path part of `url`, without query or fragment.
fn url_path(url: &str) -> String {
    let rest = match url.find("://") {
        Some(i) => {
            let after = &url[i + 3..];
            after.find(['/', '?', '#']).map_or("", |j| &after[j..])
        }
        None => url,
    };
    let path = &rest[..rest.find(['?', '#']).unwrap_or(rest.len())];
    if path.is_empty() {
        "/".to_owned()
    } else {
        path.to_owned()
    }
}

fn outcome_text(outcome: HistoryOutcome) -> &'static str {
    match outcome {
        HistoryOutcome::Completed => "completed",
        HistoryOutcome::Failed => "failed",
    }
}

pub(crate) fn to_i64(n: u64) -> i64 {
    i64::try_from(n).unwrap_or(i64::MAX)
}

pub(crate) fn conversion(idx: usize, message: String) -> rusqlite::Error {
    rusqlite::Error::FromSqlConversionFailure(idx, Type::Text, message.into())
}

pub(crate) fn u64_at(row: &Row<'_>, idx: usize) -> rusqlite::Result<u64> {
    let n: i64 = row.get(idx)?;
    u64::try_from(n).map_err(|e| conversion(idx, e.to_string()))
}

pub(crate) fn id_at(row: &Row<'_>, idx: usize) -> rusqlite::Result<Id> {
    let text: String = row.get(idx)?;
    text.parse().map_err(|e| conversion(idx, format!("{e}")))
}

pub(crate) fn opt_id(row: &Row<'_>, idx: usize) -> rusqlite::Result<Option<Id>> {
    match row.get::<_, Option<String>>(idx)? {
        Some(text) => text
            .parse()
            .map(Some)
            .map_err(|e| conversion(idx, format!("{e}"))),
        None => Ok(None),
    }
}

/// Maps a row selected with `SUMMARY_COLUMNS`.
fn summary(r: &Row<'_>) -> rusqlite::Result<HistorySummary> {
    let url: String = r.get(9)?;
    let outcome = match r.get::<_, String>(10)?.as_str() {
        "completed" => HistoryOutcome::Completed,
        "failed" => HistoryOutcome::Failed,
        other => return Err(conversion(10, format!("unknown outcome `{other}`"))),
    };
    Ok(HistorySummary {
        id: id_at(r, 0)?,
        workspace_id: id_at(r, 1)?,
        request_id: id_at(r, 2)?,
        request_name: r.get(3)?,
        environment_id: opt_id(r, 4)?,
        environment_name: r.get(5)?,
        started_unix_ms: r.get(6)?,
        elapsed_us: match r.get::<_, Option<i64>>(7)? {
            Some(_) => Some(u64_at(r, 7)?),
            None => None,
        },
        method: r.get(8)?,
        preview: url_path(&url),
        url,
        outcome,
        status: r.get(11)?,
        reason: r.get(12)?,
        error_code: r.get(13)?,
        body_len: u64_at(r, 14)?,
        truncated: r.get(15)?,
        redacted: r.get(16)?,
    })
}
