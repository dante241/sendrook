# sendrook-engine

The one place that changes what is sent or what is on disk; CLI and Tauri app are thin callers. Rules: `agents/planning/sendrook/ARCHITECTURE.md` (layering, send pipeline, concurrency + runtime). `crates/engine/tests/layering.rs` enforces who may depend on whom.

## Shape
- `Engine` owns its tokio runtime (`OwnedRuntime`, shut down with `shutdown_background` so dropping inside async never panics). File work runs via `Engine::blocking` (`spawn_blocking` on that runtime). Sync wrappers `execute_blocking` / `create_workspace_blocking` return `engine.blocking_in_async` inside a runtime.
- `session: Arc<Mutex<Option<Session>>>` (tokio mutex) — every mutation is serialized through it. `Session { root, workspace, index, read_only, drafts, undo, _watcher }`; replaced whole on open (`Engine::install` → `set_session`), dropping the old watcher.
- `paths` (`Paths` = `RwLock<Option<(PathBuf, FileIndex)>>`) mirrors root + index so `item_file` never waits on a save/reload holding `session`. Every place that replaces the session or its index calls `publish`.
- `user: RwLock<UserSettings>` (`set_user_settings` / `user_settings`; file IO via associated fns `load_user_settings` / `save_user_settings`, atomic through `sendrook_workspace::write_atomic`; missing file → defaults, bad JSON → `engine.settings_parse{path,line,column}`).
- `responses: ResponseStore`, `events: broadcast::Sender<WorkspaceEvent>` (`subscribe`).

## Module map
| File | Owns |
|---|---|
| `lib.rs` | `Engine`, `Session`, open/create, `tree_of` |
| `ops.rs` | tree ops, `commit`/`refresh`/`write`, `open_request_file`, `item_file`, `format_body`, `file_size`, `apply_template` |
| `drafts.rs` | `Drafts`, `request`/`edit_request`/`save_request`/`discard_draft`/`resolve_conflict`/`dirty_requests` |
| `undo.rs` | `UndoStack` (`CAPACITY` 20, process-wide `NEXT_ID`) |
| `send.rs` | `execute`, private `resolve`, `fill_path_params`, path guard (`check_files`, `checked`, `real_path`), `auto_headers`, `import_curl`/`export_curl`, `workspace_relative_path` |
| `response.rs` | `ResponseStore`, `send_for_tab`, `response_text`/`response_bytes`/`response_search`/`save_response_body`/`close_response` |
| `settings.rs` | `set_settings`, `settings_explain` (layer chain), `local_state`/`set_local_state`, user settings |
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
- `delete_items` pushes `Removed { parent, index, node }` list onto `UndoStack`; `restore_deleted(undo)` re-inserts in reverse with the same ids, then drops the entry; unknown/expired → `engine.undo_expired`. Undo history dies with the session.
- `rename_item` also renames an existing draft so saving it doesn't revert the name.
- `duplicate_item` copies the **saved** node with fresh ids (`renew`), inserted right after the original.

## Drafts + conflicts
- Edits never touch `Session.workspace`: `edit_request` applies `RequestEdit` via `Request::apply` to a `RequestDraft` in `Drafts`. `sendrook_workspace::save` writes the whole model, so a draft inside the model would be saved with any other request.
- `save_request` first `refresh`es; if that raised a conflict for this id it returns the draft marked in conflict and writes nothing. Otherwise writes only that request and drops the draft.
- `resolve_conflict`: `KeepMine` clears `conflict`, keeps the draft; `TakeDisk` = `discard_draft`.
- `discard_draft` of a draft with `ConflictKind::DeletedOnDisk` whose file is still absent from the index removes the request from the model and broadcasts a `WorkspaceEvent` with `removed`. If the file came back meanwhile, the request stays.
- `dirty_requests` lists dirty drafts whose request is still in the model.

## Watcher reload + publish
1. `watch::start` (on open/create) wraps `sendrook_workspace::watch` (200 ms debounce, ignores `.sendrook/` and `.tmp*`) and spawns a thread holding a `Weak` to `session`; it exits when the session's `WatchHandle` drops or the engine is gone.
2. Each batch → `reload`: `blocking_lock` the session (skip if root changed), `sendrook_workspace::open`; parse failure = file mid-write, skip (the next batch completes it).
3. `merge`: drafted requests missing on disk are re-inserted (`reinsert`) so saving recreates them; index/read_only updated and `publish`ed even when the model is equal. Equal model and nothing deleted → **no event** (this is how the app's own writes are filtered — no time window).
4. Otherwise diff per `Node` (request, or container fields + child ids) → `changed`, `removed`, `conflicts` (`ChangedOnDisk` for drafted ids, `DeletedOnDisk` for drafted ids whose file was indexed) → `events.send(WorkspaceEvent{..})`. No subscriber is fine.

## Response store paging
- `send_for_tab(tab, id, cancel)` → `execute`; `None` = cancelled. Builds `ResponseView` (cookies via `parse_set_cookie`, `BodyInfo.is_text` from MIME else `sniff_text` of the first 1 KiB) and stores `Stored` per tab; replacing/`close_response` drops it, and `Drop for Stored` deletes spilled `ResponseBody::File` (body and `wire`).
- `response_text(tab, TextMode, start, count)`: display-line index built lazily (`index`, cached per mode in `raw`/`pretty`); lines split at `\n` and cut every `MAX_LINE` (4096) bytes on a UTF-8 boundary; page ≤ `MAX_PAGE_LINES` (1000) and `PAGE_BYTES`.
- `response_bytes` caps at `MAX_BYTES` (1 MiB); `response_search` ≤ `MAX_HITS` (10 000), non-regex patterns escaped, bad regex → `engine.bad_regex{reason}`. Unknown tab → `engine.no_response`.

## path_outside guard
- `resolve` joins relative body/multipart/client-cert paths to `root` (absolute paths replace it). In `execute`, unless `allow_outside_workspace`, `check_files` runs `checked` on each: `real_path` resolves symlinks even for missing/dangling targets; result must `starts_with(canonical_root(root))` else `workspace.path_outside{path}`; the resolved path replaces the original (no TOCTOU via a swapped link). Unresolvable paths pass through for the transport to report `http.read_file`.
- Client cert from the user layer is machine-owned and not checked (`workspace_cert` false).
- Same rule in `file_size` and `workspace_relative_path` (inside → `/`-joined relative; outside + allowed → absolute).

## Want to change X → touch
| Want | Change |
|---|---|
| New engine op | method in the owning module above; mutate only through `commit` (never write `Session.workspace` directly); new IPC command → see [app.md](app.md) |
| New error | variant in `EngineError` + `code()` + `args()` → `ERROR_CODES` → key in `locales/{en,vi}/errors.ftl` (see [i18n.md](i18n.md)) |
| New warning code | emit a `Diagnostic` → `WARNING_CODES` → `errors.ftl` keys |
| New watcher reaction | `merge` (`changed/removed/conflicts`) → `WorkspaceEvent` → UI `onChanged` in `stores/workspace.ts` |
| New response view | variant of `TextMode` → transform in `Stored` (`page`/`search`) → viewer mode in `BodyView.svelte` |
| New send step | `resolve` in `send.rs` — `send_for_tab` (GUI) and `execute` (CLI) share it |

## Traps
- Holding `session` across file IO blocks `reload`; sync lookups must go through `paths`.
- Forgetting `publish` after replacing the index makes `item_file` return stale paths (e.g. after an outside rename).
- On macOS tempdirs live under `/var` → `/private/var`; always compare canonical forms.
- Undo ids are global (`NEXT_ID`), so a stale id from a previous session never restores into a new one.

## Verify
`cargo test -p sendrook-engine` (targeted: `--test ops`, `--test watch`, `--test path_outside`, `--test response_store`, `--test settings`, `--test send_m1`, `--test async_open`, `--test i18n_codes`). Perf: `cargo test --release -p sendrook-engine --test perf_load --test perf_response` (budget override `SENDROOK_PERF_BUDGET_MS`).
