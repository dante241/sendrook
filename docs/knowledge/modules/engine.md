# sendrook-engine

The one place that changes what is sent or what is on disk; CLI and Tauri app are thin callers. Rules: `agents/planning/sendrook/ARCHITECTURE.md` (layering, send pipeline, concurrency + runtime). `crates/engine/tests/layering.rs` enforces who may depend on whom.

## Shape
- `EngineShared` (one per process, `EngineShared::new(SharedOptions)`): the tokio runtime (`OwnedRuntime`, shut down with `shutdown_background` so dropping inside async never panics), user settings (`SettingsState`: settings + `revision` + load error), the request console (`ConsoleStore`), `SharedOptions { settings_path, transform_worker, transform_deadline (30 s), dynamic_values }` (`dynamic_values: Option<DynamicSource>` injects `$uuid`/`$timestamp`/`$randomInt` values for tests; `None` = uuid v4, Unix seconds, `fastrand` 0..=1000).
- `Engine` (one per open workspace root, `Engine::with_shared`; `Engine::new` = CLI, own shared state, settings in memory): `session: Arc<Mutex<Option<Session>>>` (tokio mutex, every mutation serialized through it), `paths` (root + `FileIndex` mirror so `item_file` never waits on `session`; every replacement calls `publish`), `responses: ResponseStore`, `transform: TransformState`, `events` (`subscribe`), `prune_windows`. A `Session` also holds the chain cache (`chain: ChainCache`), `vars_revision` and `active_env` (read from `local.yaml` when the session starts) — all reset when the workspace is opened again.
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
| `send.rs` | `execute`, shared `run` (dependencies, then the request) + `send_one`, private `resolve`, `fill_path_params`, path guard (`check_files`, `checked`, `real_path`), `auto_headers` / `export_curl` via `preview`, `import_curl`, `workspace_relative_path` |
| `vars.rs` | `SendFiles` (`local.yaml` `active_env` + root `.env`, read per call), `interpolate`, `scopes`, `effective_env`, `send_inputs`, `merged_headers`, `missing_prompts`, `variable_context`, `read_env_file`, `DynamicSource` |
| `headers.rs` | `merge_headers` → `MergedHeaders { headers, origins, inherited }`, `inherited_headers` |
| `chain.rs` | `ChainCache` (`BODY_LIMIT`, `TOTAL_LIMIT`), `plan` → `Plan { env, sends, prompts }`, `Plan::values`, `target` (ref lookup), `select` |
| `config.rs` | `environments`, `select_environment`, `create_environment`, `save_environment`, `delete_environment`, `set_globals`, `item_config`, `set_item_config`, `find_environment(_blocking)`; `write_vars` (CAS on `vars_revision`), `vars_changed`, `vars_event`, `active_env` |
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
2. Each batch → `reload` → `merge`. Equal model and nothing deleted → **no event** (how the app's own writes are filtered). Otherwise diff per `watch::Node` (request, or container name/description/auth/settings/extra + child ids) → `WorkspaceEvent { changed, removed, conflicts, active_env, vars_revision }`. When `config::vars_changed` (globals, environments, container variables/headers differ) the reload bumps `vars_revision` first.
3. Examples are not `watch::Node`s: an example added/edited/deleted outside makes the model unequal, so an event is sent (fresh `tree`) but `changed` does not name it; `ExampleList.svelte` re-reads `example_list` only when its request changes. `examples::follow_files` re-points example bodies after the app's own save.
4. Every engine has its own `events`; the app forwards one engine's events to every window bound to it.

## Responses: snapshots, filter, diff
- `send_for_tab(tab, id, ctx, cancel)` → `run` → builds an immutable `Arc<ResponseSnapshot>` (status, headers, version, body or spill file, wire body) on the blocking pool → `ResponseStore::rotate`: it becomes the tab's `current`, the old current becomes `previous`, the old previous is released. Returns `ResponseView` with `snapshot_id`, `previous_snapshot_id`, `source: Live`, `warnings`. A failed/cancelled send keeps both. `ResponseStore` is per tab and only for display; chaining reads its own `ChainCache` (below), never a tab's snapshot.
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
- `ConsoleStore` lives in `EngineShared`: one console for every engine and window, for the process lifetime (not the session). `send_one` calls `begin` (a `Running` entry with `Origin { workspace, request, tab_id }` and resolve warnings) before the transport and `finish` with `Completed`/`Failed`/`Cancelled`; warnings are kept on failure/cancel. Every dependency a chained send makes gets its own entry (no `tab_id`).
- Redaction at record time: masked header names (`authorization`, `cookie`, `set-cookie`, `x-api-key`…) and query names (`token`, `api_key`, `password`…); their values (≥ `MIN_SECRET` 3 chars) are also scrubbed wherever else they appear (URL, preview, warnings, error). `begin` also takes the send's `secrets` (values inserted from `.env`/`process.env` and prompt answers) and masks them in that entry only (`Secrets::add_value`); such a value shorter than `MIN_SECRET` is not hunted in free text but is still masked where it is a whole header or query value. `finish` first learns every secret of the exchange (sent + response headers, sent URL), then scrubs the sent URL and the entry URL recorded at `begin` with all of them; sent headers keep their `origin`. Nothing unredacted is stored.
- The body preview is captured from the decoded body (first `CONSOLE_PREVIEW_MAX_BYTES` 16 KiB) before the response moves into the snapshot.
- Budgets: `CONSOLE_MAX_ENTRIES` 256, `CONSOLE_MAX_BYTES` 8 MiB (oldest evicted), `CONSOLE_ENTRY_MAX_BYTES` 64 KiB per entry (`fit` cuts strings, then halves headers, drops preview, halves warnings; `truncated` set), `CONSOLE_COPY_MAX_BYTES` 1 MiB (`engine.console_limit`). Gone id → `engine.console_missing`.
- Every change bumps `revision` and broadcasts `ConsoleChanged { revision }` (`subscribe_console`); `console_list(filter)` returns entries newest first + `revision`; `console_clear` returns the new revision.

## Variables, environments, chaining
```mermaid
flowchart LR
  f[send_files: local.yaml active_env + root .env] --> p[chain::plan: refs, targets, cycles, prompts]
  p --> d[dependencies first: send_one each, child cancel token, cached]
  d --> i[interpolate: ancestry → scopes → merged headers → references → prompt check → template resolve → strict]
  i --> r[resolve: fill_path_params, settings, ResolvedHeader with origin] --> g[path guard] --> h[sendrook_http::send] --> c[ChainCache insert]
```
- **One resolve path.** `interpolate` (in `vars.rs`) serves `execute`, `send_for_tab`, `auto_headers` and `export_curl` (the last two through `preview`: `SendContext::default()` = active environment, no dynamic values, no responses); `variable_context` builds the same `scopes` and calls the same template `resolve` on the request's own rows. Only a real send (`dynamic: Some`) fails on unanswered prompts (`template.prompt_required`) or `ctx.strict` + warnings (`EngineError::Strict { warnings }`; its args carry only `count`); previews keep `{{otp}}` / `{{$uuid}}` literal with no error.
- **Scopes** (`scopes`): global < collection < folders (outer → inner, via `ancestry`) < environment (`effective_env`: `EnvironmentSelection::Active` = `local.yaml` `active_env` if that environment exists, `None`, `Id`) < `env_file_vars` < `prompt_answers` < `overrides` (CLI `--var`). `{{process.env.KEY}}`: root `.env`, then the OS environment; the process environment is never modified.
- **Send files** (`SendFiles::read`, re-read on every call, never fails): an unparsable `local.yaml` means no active environment (as on open). Root `.env`: missing → empty; unreadable (IO error, not UTF-8) → empty + `vars.env_file_unreadable {path}`; bad entries → `vars.env_line_invalid {path, line}` (skipped, parsing goes on). These `dotenv_warnings` are reported only when the request uses `{{process.env.*}}`. `parse_env` feeds the whole file to one dotenvy parser (so `${A}` sees an earlier `A` and quoted values may span lines). A bad entry is reported at the line it starts on and parsing resumes on the next line (`LineCursor::resume_after`), so a stray quote (`P=pa'ss`) loses only its own entry, not everything after it. Inside `${A}` substitution an OS environment variable `A` wins over an earlier `A` in the file (dotenvy behaviour), while `{{process.env.K}}` reads `.env` first. `read_env_file` (CLI `--env-file`) uses the same parser but fails on the first bad entry (at its start line) or an unreadable file (`vars.env_file_invalid {path, line?}`).
- **Error args stay un-interpolated:** `send_one` passes every error of the request's own send through `Template::hide_values`, so no variable value reaches an error: `http.invalid_url {url}` carries the URL template as written; `http.invalid_request` names an offending header as written (sent and written headers pair up one-to-one); `http.read_file {path}` carries the path template when the path contains `{{`, else the resolved path (a literal path holds no value); `http.dns {host}`, `http.connect {addr}` (IP literal host) and `http.tls` messages carry the written authority. `check_files` reports `workspace.path_outside {path}` with the body/multipart path template, not the resolved path.
- **Header warning index:** in a send (`ExecutionResult::Completed.warnings`, `ResponseView.warnings`) a header warning's `index` is the position in the merged wire header list (inherited rows first, as the Sent tab shows); in `variable_context` it is the position in the request's own header rows (as the editor shows).
- **Inherited headers** (`headers::merge_headers`): collection → folders outer → inner → request; names compare case-insensitively; a lower row with the same name hides every row above it — enabled = replace, disabled = tombstone. Wire order: live ancestor rows in ancestor order, then the request's enabled rows. `inherited_headers(id)` returns each ancestor row with `InheritedState` (`active`/`overridden`/`suppressed`); the origins travel in `ResolvedHeader.origin` into `SentRequest.headers`.
- **Chaining** (`chain.rs`): `plan` resolves every `response("<ref>", …)` of the request and, through resend policies, of its dependencies (`target`: request name in the same collection, then `Collection/Folder/Name` path, then id; several matches → `template.chain_ambiguous`; a loop → `template.chain_cycle {path}`). Dependencies whose policy asks for a send given the cache (`missing`: not cached; `expired:N`: not cached or completed ≥ N minutes ago; `never`: cache only) are sent first, each once, post-order, with the same `SendContext` and a child cancel token; their prompts join the request's in one `template.prompt_required`. A failing dependency → `template.chain_failed {ref, code}` (strict and prompt errors pass through unchanged); a cancelled one cancels the whole send. With `strict`, every planned send is interpolated before any network so a known warning stops everything. Dependency body files are deleted after the send (`discard`).
- **Chain cache** (`ChainCache` on the `Session`): key = (request id, effective environment id); the latest completed response's status, headers and a body **copy** (`Arc<[u8]>`) — bodies over `BODY_LIMIT` (8 MiB) are not cached (and drop the older entry), total `TOTAL_LIMIT` 64 MiB with least-recently-used eviction. Independent of tabs and of `ResponseStore`; cleared when the workspace is opened again (new `Session`); never written to disk. `Plan::values` → `ChainValue` per ref: `.status`, `.header(name)` (case-insensitive), `.body` (lossy UTF-8), JSONPath via `serde_json_path` on the parsed body (`Parsed` caches the parse per send): one match → unquoted string / compact JSON; none → `template.chain_no_match`, several → `template.chain_multiple`, not JSON → `template.chain_not_json`; unknown ref → `template.chain_unknown`, no cached response → `template.chain_no_response`.
- **Environments + config** (`config.rs`): every write (`create_environment`, `save_environment`, `delete_environment`, `set_globals`, `set_item_config`) goes through `write_vars`: refuses `workspace.read_only`, `refresh`es (an outside change bumps the revision first), compares `expected_revision` with `vars_revision` (`vars.stale_revision`, nothing written), writes atomically via `write`, bumps `vars_revision`, publishes `vars_event` to every window. Names: trimmed, blank → `env.invalid_name`, case-insensitive clash → `env.duplicate_name`. Deleting the active environment clears `active_env`. `select_environment` writes only `local.yaml` `active_env` (keeps the rest of the file) and publishes, **without** bumping `vars_revision`. `find_environment` (CLI `--env`): id, else case-insensitive name; several → `env.ambiguous`, none → `env.not_found`.
- **`vars_revision`**: starts at 0 for each session (each open), +1 per variables/environments/container-config write or reload that changes them; selection never bumps it. It is the CAS token of `EnvironmentSnapshot`, `ItemConfig`, `VariableContext`.
- **`variable_context(id)`**: winning definitions with their `VarLayer` (value `None` for prompt rows), request names for `response(` completion (`request_names`: bare names in the same collection, paths elsewhere), and `issues` with UTF-16 spans (`to_utf16`). Never carries `.env`/OS values or prompt answers (`process.env` keys only count as defined).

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
| New watcher reaction | `merge` → `WorkspaceEvent` → UI `onChanged` in `stores/workspace.ts` (variable/environment changes: `vars_changed` → `vars_revision` → `env` / `vars` stores) |
| New variable source / layer | `VarScopes` (model) → `scopes` in `vars.rs`; secrets it inserts → `Interpolated.secrets`; keep it out of `variable_context` if it is secret |
| New chain selector / resend policy | `sendrook_template` parse → `chain::select` / `resend` |
| New environment/config operation | method in `config.rs` through `write_vars` (CAS + event) → IPC command ([app.md](app.md)) |
| New response view | `TextMode` → `ResponseSnapshot::page`/`search` → `BodyView.svelte` |
| New filter language | `FilterLanguage` (model) → match in `response_filter` (in-process or worker) → `FilterBar.svelte` option |
| New console field | `ConsoleEntry` (model) → `begin`/`finish` (redact through `Secrets`) → `fit` → `ConsolePanel.svelte` |
| New send step | `resolve` / `interpolate` — `run` is the only path for CLI and GUI, `preview` the only one for previews |

## Traps
- Holding `session` across file IO blocks `reload`; sync lookups go through `paths`. Forgetting `publish` makes `item_file` stale.
- A snapshot id outlives nothing: after two more sends (or `close_response`) it is `response.snapshot_missing`, and diff documents leasing it die with it.
- Running the app or tests without a worker executable makes jq fail; tests pass `SharedOptions.transform_worker` = the `sendrook-transform-worker` bin (`src/bin/`).
- On macOS tempdirs live under `/var` → `/private/var`; always compare canonical forms (the registry keys by canonical root).
- Undo ids are global (`NEXT_ID`), so a stale id from a previous session never restores into a new one.
- Debug builds do not enforce the release timing budgets of `perf_response`/`perf_load` (set `SENDROOK_PERF_BUDGET_MS` to force them); only the page-shape checks run.
- Do not resolve templates anywhere but `interpolate`: `auto_headers`, `export_curl` and the editor context must see the same request the transport gets.
- A dependency send must stay on `send_one` with the caller's `SendContext`; resolving it with a different environment would cache it under the wrong key.
- `.env` is re-read on every send and every `variable_context` call; there is no watcher for it (the watcher sees no model change).

## Verify
`cargo test -p sendrook-engine` (`--test examples --test docs --test transform --test console --test snapshots --test sessions --test window_local --test settings_revision --test ops --test watch --test path_outside --test response_store --test settings --test send_m1 --test execute --test async_open --test i18n_codes`; variables: `--test vars_send --test env_config --test headers --test chain`), `cargo test -p sendrook-engine --features acceptance --test acceptance_m3`. Perf: `cargo test --release -p sendrook-engine --test perf_load --test perf_response --test perf_transform`, console: `cargo test --release -p sendrook-engine --lib console -- --ignored perf`.
