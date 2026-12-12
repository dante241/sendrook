# sendrook-store

`crates/store`: the request history database. Synchronous, no async runtime; depends only on `sendrook-model` (+ `rusqlite` with `default-features = false, features = ["bundled"]`, `serde_json`, `thiserror`). Only `sendrook-engine` uses it (`crates/engine/tests/layering.rs`: `allowed`, `sendrook-store` also in `FORBIDDEN_IN_PURE` with `tokio`). Engine side (what is recorded, masking, API): [engine.md](engine.md#history-recording-masking-api-data-folder).

## Shape
- `History` (one per process, shared by every workspace): `Mutex<rusqlite::Connection>` + an in-memory `revision` (`AtomicU64`, +1 after every insert/delete/clear/prune that changed rows; starts at 0 each process). Every method blocks: callers run it on the blocking pool.
- `History::open(path)`: refuses a database whose `PRAGMA user_version` is above `schema::VERSION` without touching it (`StoreError::TooNew`), sets `busy_timeout` 2 s and WAL, migrates, then makes the file and its `-wal` / `-shm` readable by the owner only (`private`, 0600 on Unix). `History::memory()`: same schema in memory (tests).
- `NewEntry`: what the engine hands over, **already masked**: summary fields, `parent_id`, `request` (template), `sent`, `request_body: HistoryBody`, `response: HistoryResponse` (no body), `body` (response bytes, already cut), `warnings`, `search_headers` (masked `name: value` lines to index). `StoredBody { bytes, truncated, mime }`.
- `StoreError` → codes via `StoreError::code`: `Unavailable` → `history.unavailable`, `TooNew` → `history.too_new`, `Sqlite` / `Encode` / `Path` → `history.io` (engine maps them into `EngineError`).

## Schema (`schema.rs`)
- `MIGRATIONS[n]` upgrades version `n` to `n + 1`; `VERSION = MIGRATIONS.len()`; `migrate` applies the missing ones in one transaction and sets `user_version`.
- Table `entry`: `rowid`, unique `id` (ULID text), `workspace_id`, `request_id`, `request_name`, environment id/name, `started_unix_ms`, `elapsed_us`, `method`, `url`, `outcome`, `status`, `reason`, `error_code`, `body_len`, `truncated`, `redacted`, `parent_id`, JSON columns (`request_json`, `sent_json`, `request_body_json`, `response_json`, `warnings_json`), `mime`, `body` BLOB. Indexes by workspace, by request and by start, each `(… started_unix_ms DESC, id DESC)`.
- `user_version` 2 (scripts, `MIGRATIONS[1]`): `tests_json` and `script_logs_json` columns, default `'[]'`, so rows written before it read with no tests and no logs; `NewEntry.tests` / `script_logs` arrive masked like the rest. Old `request_json` with Postman `scripts: [events]` still reads (lenient `Scripts` deserializer in the model).
- `entry_fts`: FTS5, `content = ''`, `contentless_delete = 1`, `tokenize = 'trigram'`, keyed by the entry's `rowid`. Indexed text (`search_text`): URL, request name, `search_headers`, the leading `INDEXED_BODY_BYTES` (64 KiB) of the request body (text, form/multipart text values) and of the response body (skipped when it holds a NUL byte).

## Operations
| Method | Notes |
|---|---|
| `insert(entry, limits, now_ms)` | row + search row + `prune_in` in one transaction → `HistorySummary` |
| `list(workspace_id, &HistoryQuery)` | newest first by `(started_unix_ms, id)`; `request_id` filter; `before` cursor; `limit` 0 → 50, capped at 200 (reads one extra row to know whether `next` exists); text ≥ 3 chars (`MIN_FTS_CHARS`) → FTS phrase match, shorter → `LIKE` on `url` / `request_name` only; `HistoryPage { entries, next, revision }` |
| `get(id)` / `body(id)` / `body_head(id, max)` | full `HistoryEntry`; response body (whole / first `max` bytes) |
| `delete(ids)` / `clear(Some(workspace) \| None)` | through `delete_where`, which deletes the search rows first |
| `prune(now_ms, limits)` | over **every** workspace: older than `max_days`, then all but the newest `max_entries` |
| `stats(workspace_id)` | `HistoryStats { entries, bytes }` (stored body + JSON columns) |
| `count()` / `backup_to(path)` | total rows; `VACUUM INTO` a new file (made private) — used by the data folder move |

## Want to change X → touch
| Want | Change |
|---|---|
| New stored column | append a migration to `MIGRATIONS` (never edit a shipped one) → `NewEntry` + `insert` → `summary` / `get` mapping → model type ([model.md](model.md)) |
| Index more text | `search_text` (only masked data; the engine masks before `insert`) |
| New retention rule | `prune_in` + a field on `HistorySettings` (model) with its range in `validate` |

## Traps
- `contentless_delete = 1` tables only lose rows when deleted through them: every delete must go through `delete_where` (search row first), or old text keeps matching ids that no longer exist.
- Trigram cannot match fewer than 3 characters; the `LIKE` fallback covers URL and name only, by design.
- `Connection` is not `Sync`: never hold the lock across an `.await` (the engine only calls the store inside `spawn_blocking`).
- Two app processes may open the same file: WAL + `busy_timeout`; `prune` is idempotent.
- `revision` is per process, not stored: compare it only within one run.
- The store never masks anything: it indexes and stores what it gets.

## Verify
`cargo test -p sendrook-store` (`--test history_store`); layering: `cargo test -p sendrook-engine --test layering`.
