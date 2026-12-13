//! Schema migrations, applied in order by `PRAGMA user_version`.

use rusqlite::Connection;

use crate::StoreError;

/// `MIGRATIONS[n]` upgrades a database from version `n` to `n + 1`.
const MIGRATIONS: &[&str] = &[
    r"
CREATE TABLE entry (
    rowid INTEGER PRIMARY KEY,
    id TEXT NOT NULL UNIQUE,
    workspace_id TEXT NOT NULL,
    request_id TEXT NOT NULL,
    request_name TEXT NOT NULL,
    environment_id TEXT,
    environment_name TEXT,
    started_unix_ms INTEGER NOT NULL,
    elapsed_us INTEGER,
    method TEXT NOT NULL,
    url TEXT NOT NULL,
    outcome TEXT NOT NULL,
    status INTEGER,
    reason TEXT,
    error_code TEXT,
    body_len INTEGER NOT NULL,
    truncated INTEGER NOT NULL,
    redacted INTEGER NOT NULL,
    parent_id TEXT,
    request_json TEXT NOT NULL,
    sent_json TEXT,
    request_body_json TEXT NOT NULL,
    response_json TEXT,
    warnings_json TEXT NOT NULL,
    mime TEXT,
    body BLOB
);
CREATE INDEX entry_workspace ON entry (workspace_id, started_unix_ms DESC, id DESC);
CREATE INDEX entry_request ON entry (request_id, started_unix_ms DESC, id DESC);
CREATE INDEX entry_started ON entry (started_unix_ms DESC, id DESC);
CREATE VIRTUAL TABLE entry_fts USING fts5 (
    text,
    content = '',
    contentless_delete = 1,
    tokenize = 'trigram'
);
",
    r"
ALTER TABLE entry ADD COLUMN tests_json TEXT NOT NULL DEFAULT '[]';
ALTER TABLE entry ADD COLUMN script_logs_json TEXT NOT NULL DEFAULT '[]';
",
    r"
CREATE TABLE run (
    rowid INTEGER PRIMARY KEY,
    id TEXT NOT NULL UNIQUE,
    workspace_id TEXT NOT NULL,
    kind TEXT NOT NULL,
    source TEXT NOT NULL,
    monitor_id TEXT,
    target_name TEXT NOT NULL,
    environment_name TEXT,
    started_unix_ms INTEGER NOT NULL,
    duration_us INTEGER NOT NULL,
    outcome TEXT NOT NULL,
    passed INTEGER NOT NULL,
    failed INTEGER NOT NULL,
    errors INTEGER NOT NULL,
    report_json TEXT,
    error_json TEXT
);
CREATE INDEX run_workspace ON run (workspace_id, started_unix_ms DESC, id DESC);
CREATE INDEX run_monitor ON run (monitor_id, started_unix_ms DESC, id DESC);
",
];

pub(crate) const VERSION: i64 = MIGRATIONS.len() as i64;

pub(crate) fn user_version(conn: &Connection) -> rusqlite::Result<i64> {
    conn.query_row("PRAGMA user_version", [], |r| r.get(0))
}

/// Brings a database at `from` (≤ `VERSION`) up to `VERSION` in one transaction.
pub(crate) fn migrate(conn: &mut Connection, from: i64) -> Result<(), StoreError> {
    if from >= VERSION {
        return Ok(());
    }
    let unavailable = |e: rusqlite::Error| StoreError::Unavailable {
        reason: e.to_string(),
    };
    let tx = conn.transaction().map_err(unavailable)?;
    for sql in MIGRATIONS.iter().skip(usize::try_from(from).unwrap_or(0)) {
        tx.execute_batch(sql).map_err(unavailable)?;
    }
    tx.pragma_update(None, "user_version", VERSION)
        .map_err(unavailable)?;
    tx.commit().map_err(unavailable)
}
