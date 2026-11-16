# sendrook-engine

The one place that changes what is sent or what is on disk; CLI and Tauri app are thin callers. Rules: `agents/planning/sendrook/ARCHITECTURE.md` (layering, send pipeline, concurrency + runtime). `crates/engine/tests/layering.rs` enforces who may depend on whom.

## Shape
- `EngineShared` (one per process, `EngineShared::new(SharedOptions)`): the tokio runtime (`OwnedRuntime`, shut down with `shutdown_background` so dropping inside async never panics), user settings (`SettingsState`: settings + `revision` + load error), the request console (`ConsoleStore`), `SharedOptions { settings_path, transform_worker, transform_deadline (30 s) }`.
- `Engine` (one per open workspace root, `Engine::with_shared`; `Engine::new` = CLI, own shared state, settings in memory): `session: Arc<Mutex<Option<Session>>>` (tokio mutex, every mutation serialized through it), `paths` (root + `FileIndex` mirror so `item_file` never waits on `session`; every replacement calls `publish`), `responses: ResponseStore`, `transform: TransformState`, `events` (`subscribe`), `prune_windows`.
- `WorkspaceRegistry` (`sessions.rs`): canonical root → `Weak<Engine>`. `open(root) -> (Arc<Engine>, Option<WorkspaceSnapshot>)`: `Some` when this call loaded the root (new engine, `prune_windows` set), `None` when an engine for it is still alive (returned as is, session untouched). The caller decides what `None` means: the app shares the session when another window shows that root, else calls `Engine::open_workspace` on it again, which re-reads from disk and replaces the session (drafts and undo dropped). `create(dir, name, template)` returns the snapshot always. Two paths to the same dir (symlink, `/var` vs `/private/var`) share one engine; dropping every `Arc` ends the session and its watcher.
- File work runs via `Engine::blocking` (`spawn_blocking` on the shared runtime). Sync wrappers `execute_blocking` / `create_workspace_blocking` return `engine.blocking_in_async` inside a runtime.

## Module map
| File | Owns |
|---|---|
| `lib.rs` | `EngineShared`, `SharedOptions`, `Engine`, `Session`, open/create/`install`, `tree_of` |
| `sessions.rs` | `WorkspaceRegistry` |
| `ops.rs` | tree ops, `commit`/`refresh`/`write`, `open_request_file`, `item_file`, `format_body`, `file_size`, `apply_template`; delete/duplicate carry examples |
| `drafts.rs` | `Drafts`, `request`/`edit_request`/`save_request`/`discard_draft`/`resolve_conflict`/`dirty_requests` |
| `undo.rs` | `UndoStack` (`CAPACITY` 20, process-wide `NEXT_ID`), `Stash` of deleted example bodies under `.sendrook/undo` |
| `send.rs` | `execute`, shared `run`, private `resolve`, `fill_path_params`, path guard (`check_files`, `checked`, `real_path`), `auto_headers`, `import_curl`/`export_curl`, `workspace_relative_path` |
| `response.rs` | `ResponseStore` (current + previous `ResponseSnapshot` per tab), `send_for_tab`, `response_text`/`response_bytes`/`response_search`/`save_response_body`/`close_response` |
| `source.rs` | `resolve_source(ResponseRef)` → snapshot (tab snapshot or example) |
| `transform.rs` | `response_filter`, `response_filter_text`, `response_diff`, `response_diff_page`, `response_document_close`, `cancel_transform`, `run_worker_if_requested` |
| `examples.rs` | `example_save`/`example_list`/`example_rename`/`example_delete`/`example_open`, `body_file`, `SENSITIVE` headers |
| `docs.rs` | `item_description`, `item_set_description`, `collection_docs` |
| `console.rs` / `console_redact.rs` | `ConsoleStore`, `console_list`/`console_get`/`console_clear`/`console_copy`/`subscribe_console`; `Secrets`, masked `HEADERS`/`QUERY` |
| `settings.rs` | `set_settings`, `settings_explain`, user settings + revision (`user_settings_snapshot`, `set_user_settings_checked`, `add_recent`), `local_state`, `window_local`/`set_window_local`/`remove_window_local` |
| `watch.rs` | watcher thread, `reload`, `merge`, `subscribe` |
| `error.rs` | `EngineError`, `code()`, `args()`, `ERROR_CODES`, `WARNING_CODES` |

## Tree ops (create / rename / move / delete + undo)
```mermaid
flowchart LR
  op[create_item / rename_item / duplicate_item / move_items / delete_items / restore_deleted] --> c[Engine::commit]
  c --> r[refresh: changed_on_disk? → open → watch::merge]
  r --> w[write: read_only? no MANIFEST? → clone model, apply f, sendrook_workspace::save on blocking pool]
  w --> s[swap model + FileIndex, publish] --> t[return WorkspaceTree]
```
- `write` refuses `workspace.read_only`, and `engine.no_workspace` when the root has no `MANIFEST` (a standalone request file). On error memory and disk stay unchanged (the closure runs on a clone).
- `move_items` rejects moving a container into itself/descendants (`engine.invalid_move`).
- `delete_items` also removes the examples of deleted requests; their bodies are moved to a `Stash` first, so `restore_deleted(undo)` puts nodes, examples and bodies back with the same ids. Restore order: the tree (nodes + examples) is saved first — that recreates removed directories and gives each example its body path — then `undo::put_back` moves each stashed body to where the saved example points (`Deleted::moves`). Once the tree is back the entry is emptied of nodes/examples but kept until every body is moved, so a failed move can be retried. An expired entry drops its stash (files deleted). Unknown/expired → `engine.undo_expired`.
- `duplicate_item` copies the **saved** node with fresh ids (`renew`), examples included (bodies copied).
- `rename_item` also renames an existing draft so saving it doesn't revert the name.

## Drafts + conflicts
- Edits never touch `Session.workspace`: `edit_request` applies `RequestEdit` (incl. `Description`) to a `RequestDraft` in `Drafts`. `save_request` first `refresh`es; a conflict for this id returns the draft marked in conflict and writes nothing.
- `resolve_conflict`: `KeepMine` clears `conflict`; `TakeDisk` = `discard_draft` (a `DeletedOnDisk` draft whose file is still gone removes the request and broadcasts `removed`).
- Folder/collection descriptions have no draft: `item_set_description` writes at once (last write wins); request descriptions go through the draft like any field.

## Watcher reload + events
1. `watch::watch(root)` builds the `sendrook_workspace::watch` watcher (200 ms debounce, ignores `.sendrook/` and `.tmp*`) inside the blocking-pool closure of `open_workspace`/`create_workspace` — the recursive setup over a large tree must never run on the async thread. `watch::start(engine, root, watching)` (on install) only spawns the reload thread; it holds a `Weak` to `session`.
2. Each batch → `reload` → `merge`. Equal model and nothing deleted → **no event** (how the app's own writes are filtered). Otherwise diff per `watch::Node` (request, or container name/description/auth/settings/extra + child ids) → `WorkspaceEvent { changed, removed, conflicts }`.
3. Examples are not `watch::Node`s: an example added/edited/deleted outside makes the model unequal, so an event is sent (fresh `tree`) but `changed` does not name it; `ExampleList.svelte` re-reads `example_list` only when its request changes. `examples::follow_files` re-points example bodies after the app's own save.
4. Every engine has its own `events`; the app forwards one engine's events to every window bound to it.

## Responses: snapshots, filter, diff
- `send_for_tab(tab, id, cancel)` → `run` → builds an immutable `Arc<ResponseSnapshot>` (status, headers, version, body or spill file, wire body) on the blocking pool → `ResponseStore::rotate`: it becomes the tab's `current`, the old current becomes `previous`, the old previous is released. Returns `ResponseView` with `snapshot_id`, `previous_snapshot_id`, `source: Live`. A failed/cancelled send keeps both.
- `Drop for ResponseSnapshot` deletes the spill files it owns (`owns_body`; an example's body is only read). Readers hold an `Arc`, so a file survives until the last page read ends.
- Paging (`response_text`, `response_bytes`, `response_search`) reads the tab's current snapshot: lines cut every `MAX_LINE` (4096) bytes, ≤ `MAX_PAGE_LINES` (1000) and `PAGE_BYTES` per page, `MAX_BYTES` 1 MiB, `MAX_HITS` 10 000, bad regex → `engine.bad_regex{reason}`, unknown tab → `engine.no_response`.
- `resolve_source(ResponseRef)`: `Snapshot { id }` = any tab's current or previous (`response.snapshot_missing` once rotated out/closed); `Example { id }` = the example body read in place.
- `response_filter(job, source, FilterSpec)` / `response_diff(job, current, baseline)` register `job` (`response.job_exists` twice), run with `transform_deadline` (`transform.timeout`), return `None` when cancelled (`cancel_transform(job)`), else a `TransformView { id, total_lines, bytes }` document kept in `TransformState`. Text bodies only (`response.unsupported_body`).
- JSONPath and diff run on the blocking pool. **jq runs in a worker process**: `SharedOptions.transform_worker` or the current exe with `--sendrook-transform-worker` (`run_worker_if_requested` must be the first call in `main`), empty environment, filter + body on stdin, one compact JSON value per line on stdout; cancel/deadline kills the child and reaps it. Spawning is serialized process-wide (`SPAWN` mutex, so a concurrent spawn never inherits another child's pipe ends), and waiting for its output is bounded by the same deadline.
- Diff (`diff`) compares the **logical** lines of the raw bodies (`logical_lines`, split at `\n` only), so a long line stays one line on both sides; long lines are only cut (`MAX_LINE`) when a page is built. A filter document is split into display lines up front. Past `transform_deadline` a diff times out, never an approximate result.
- Documents: a filter result owns its text; a diff stores line indexes and a `Lease` per side — `Lease::Snapshot(id)` looks the snapshot up again on each page (the document is `response.document_missing` once that snapshot is released), `Lease::Held` keeps an example snapshot alive. `response_document_close` frees it.

## Examples + docs
- `example_save(request, source, name, keep_sensitive)`: resolves the snapshot, drops `SENSITIVE` headers unless kept (listed in `ExampleSaved.stripped_headers`), writes the body (`write_example_body`) **then** the YAML through `write`; a failed YAML write deletes the body. Read-only workspace → `workspace.read_only`.
- Example file names (`sendrook_workspace::example_rel_paths`, save/rename): `<req-stem>.<name-slug>[-n].example.yaml` + body sidecar; a slug whose YAML or body already exists on disk but is unknown to the `FileIndex` (an orphan example) is skipped for the next `-n`, so orphan files are never overwritten.
- `example_open(view_id, id)`: installs the example snapshot under `view_id` in `ResponseStore` (no previous) so the viewer pages it like a tab; `ResponseView.source = Example { example_id }`, no `timing`/`sent`. Released with `close_response(view_id)`.
- `body_file` guards example bodies like request files: outside the canonical root → `workspace.path_outside`, missing → `example.asset_missing`.
- `collection_docs(id, cursor, count)`: entries in tree order, at most `count` and `MAX_PAGE_BYTES` (1 MiB) per page, at least one entry per page.

## Console
- `ConsoleStore` lives in `EngineShared`: one console for every engine and window, for the process lifetime (not the session). `run` calls `begin` (a `Running` entry with `Origin { workspace, request, tab_id }` and resolve warnings) before the transport and `finish` with `Completed`/`Failed`/`Cancelled`; warnings are kept on failure/cancel.
- Redaction at record time: masked header names (`authorization`, `cookie`, `set-cookie`, `x-api-key`…) and query names (`token`, `api_key`, `password`…); their values (≥ `MIN_SECRET` 3 chars) are also scrubbed wherever else they appear (URL, preview, warnings, error). `finish` first learns every secret of the exchange (sent + response headers, sent URL), then scrubs the sent URL and the entry URL recorded at `begin` with all of them. Nothing unredacted is stored.
- The body preview is captured from the decoded body (first `CONSOLE_PREVIEW_MAX_BYTES` 16 KiB) before the response moves into the snapshot.
- Budgets: `CONSOLE_MAX_ENTRIES` 256, `CONSOLE_MAX_BYTES` 8 MiB (oldest evicted), `CONSOLE_ENTRY_MAX_BYTES` 64 KiB per entry (`fit` cuts strings, then halves headers, drops preview, halves warnings; `truncated` set), `CONSOLE_COPY_MAX_BYTES` 1 MiB (`engine.console_limit`). Gone id → `engine.console_missing`.
- Every change bumps `revision` and broadcasts `ConsoleChanged { revision }` (`subscribe_console`); `console_list(filter)` returns entries newest first + `revision`; `console_clear` returns the new revision.

## Settings, local state
- `set_user_settings_checked(settings, expected_revision)`: `settings.stale_revision` unless current; writes the file atomically, clears the load error, bumps `revision`. `add_recent` bumps it too (file not rewritten while it fails to load).
- `local.yaml`: `window_local(key)` / `set_window_local(key, state)` / `remove_window_local(key)` touch only that window's entry; a write keeps the stored window's and each tab's (matched by tab id) unknown `extra` fields when the incoming value carries none. `LocalState::migrate_legacy` moves pre-window `open_tabs`/`active_tab` to `windows["main"]` (tab id = request id). The first write after `WorkspaceRegistry::open` started a new session drops every window but `main` (`prune_windows`).

## path_outside guard
- `resolve` joins relative body/multipart/client-cert paths to `root`. Unless `allow_outside_workspace`, `check_files` → `checked`: `real_path` resolves symlinks (even dangling), result must `starts_with(canonical_root(root))` else `workspace.path_outside{path}`; the resolved path replaces the original. Unresolvable paths pass to the transport (`http.read_file`). User-layer client cert is not checked. Same rule in `file_size`, `workspace_relative_path`, `examples::body_file`.

## Want to change X → touch
| Want | Change |
|---|---|
| New engine op | method in the owning module; mutate only through `commit`/`write`; new IPC command → [app.md](app.md) |
| New error | variant in `EngineError` + `code()` + `args()` → `ERROR_CODES` → `locales/{en,vi}/errors.ftl` ([i18n.md](i18n.md)) |
| New watcher reaction | `merge` → `WorkspaceEvent` → UI `onChanged` in `stores/workspace.ts` |
| New response view | `TextMode` → `ResponseSnapshot::page`/`search` → `BodyView.svelte` |
| New filter language | `FilterLanguage` (model) → match in `response_filter` (in-process or worker) → `FilterBar.svelte` option |
| New console field | `ConsoleEntry` (model) → `begin`/`finish` (redact through `Secrets`) → `fit` → `ConsolePanel.svelte` |
| New send step | `resolve` in `send.rs` — `run` is the only path for CLI and GUI |

## Traps
- Holding `session` across file IO blocks `reload`; sync lookups go through `paths`. Forgetting `publish` makes `item_file` stale.
- A snapshot id outlives nothing: after two more sends (or `close_response`) it is `response.snapshot_missing`, and diff documents leasing it die with it.
- Running the app or tests without a worker executable makes jq fail; tests pass `SharedOptions.transform_worker` = the `sendrook-transform-worker` bin (`src/bin/`).
- On macOS tempdirs live under `/var` → `/private/var`; always compare canonical forms (the registry keys by canonical root).
- Undo ids are global (`NEXT_ID`), so a stale id from a previous session never restores into a new one.
- Debug builds do not enforce the release timing budgets of `perf_response`/`perf_load` (set `SENDROOK_PERF_BUDGET_MS` to force them); only the page-shape checks run.

## Verify
`cargo test -p sendrook-engine` (targeted, ran green: `--test examples --test docs --test transform --test console --test snapshots --test sessions --test window_local --test settings_revision`; also `--test ops --test watch --test path_outside --test response_store --test settings --test send_m1 --test async_open --test i18n_codes`). Perf: `cargo test --release -p sendrook-engine --test perf_load --test perf_response --test perf_transform`, console: `cargo test --release -p sendrook-engine --lib console -- --ignored perf`.
