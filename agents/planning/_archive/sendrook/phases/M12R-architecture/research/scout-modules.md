I couldn't create `agents/planning/sendrook/phases/M12R-architecture/research/scout-modules.md` because I have no write tool. The full report is below; please save it to that path. I also had no shell, so the `codegraph` CLI and `lsp references` couldn't run, and the codegraph MCP connection dropped on its first call. I found the edges with grep over `crate::x`, `super::`, grouped `use crate::{…}` imports, inline `crate::x::y` paths, and the `pub use` list in `lib.rs`. Line counts come from the read tool's total-line figures, so they include comments and tests.

**Summary**
- **All four cycles in the brief are real, and three of them hang on one small pure helper each.** `assertions→send` is `send::{canonical_root, checked}`. `history→send` is `send::parent_of`. `history↔monitor` is `monitor::label_in` one way, and `Engine::run_store` / `insert_monitor_run` (in `history/runs.rs`) the other way. Moving these helpers inside engine breaks the cycles without any new trait.
- **The brief's claim that nothing in engine uses ai/mock/load is wrong.**
  - `ops.rs` calls `mock_workspace_written` and `spec.rs` calls `mock_spec_saved`.
  - `saved.rs` calls `load::validate`/`spec_config` and `schedule::validate`, and `mock/saved.rs` calls back into `saved`.
  - `lib.rs` holds the `Engine.mocks`/`Engine.ai` fields plus `SharedOptions.ai_limits`/`AiLimits`.
  - `ai`, `mock` and `monitor` all call `report::diagnostic`.
  - `error.rs` holds the Ai/Mock/Load/Monitor error variants.
- **`fixture` (4,575 lines) depends on nothing else in engine.** It only uses `super::`, `sendrook_soap::fixture` and outside crates (rcgen, wat, rumqttc, tokio-rustls, hyper, tungstenite). So `sendrook-test-support` does not need to depend on engine; no dev-dependency cycle. The `fixture` feature is enabled by the dev-deps of app and cli and by engine's own `acceptance` feature; 72 test files import it.
- **`sendrook-store` is SQLite history only** (`History`, `NewEntry`, `NewRun`, `StoredBody`, `StoreError`, `SCHEMA_VERSION`), and only engine uses it. Rename it to `sendrook-storage` and extend it.
- **Only the "port" parts of `history`, `cookies` and `data_dir` can move down.** These are the `HistoryStore` trait, the cookie file I/O and the data-folder move routine. The rest (recording, the `Engine` API, the cookie runtime, `history_mask`) is wired into send/session/grpc/mcp and has to stay. AC-2 taken literally ("no `cookies`/`history` module in engine") would mean renaming what stays. **Decision needed.**
- **`saved` cannot go down to storage.** It depends on `Engine` settings and on `load`/`schedule` above it. It should split by feature and move up.
- **load and ai need an engine facade before they can move.** load uses about 15 `pub(crate)` items (`run_scoped`, `SendScope`, `run::select…`); ai reaches into the private field `Engine.responses`. monitor needs only one new public method.
- **Making `SharedOptions.secret_store` required breaks every `..SharedOptions::default()` caller.** That covers the CLI, the app and about 78 test files that also import `MemoryStore` and friends from `sendrook_engine`. Either re-export the store types from engine (a shim) or update all of those files.

---

# Report

## 1. Size per module (lines, `crates/engine/src`)
| Module | Files (lines) | Total |
|---|---|---|
| fixture | fixture.rs 324, ai 680, mqtt 1195 + mqtt/tests 652, tests 539, soap 266 + soap/tests 274, sio 262, graphql_ws 208, plugins 114, trace 61 | **4,575** |
| secrets | secrets.rs | 519 |
| cookies | cookies.rs | 410 |
| data_dir | data_dir.rs | 461 |
| saved | saved.rs | 230 |
| ai | ai.rs 722, wire 321 + wire/tests 592, context 267 + context/tests 51, output 193 + output/tests 299, models 185, artifacts 93, prompt 26, tests 19 | **2,768** |
| mock | mock.rs 297, serve 246, live 210, reload 203, examples 142, saved 128, source 31 | 1,257 |
| load | load.rs 568, metrics 235, parse 61, spec 40 | 904 |
| history | history.rs 593, history/api 426, history/runs 127 | 1,146 |
| history_mask | history_mask.rs | 480 |
| monitor | monitor.rs | 231 |
| schedule | schedule.rs | 68 |
| report | report.rs 586, report/html 538, report/mock 62 | 1,186 |
| assertions | assertions.rs 329, openapi 218, schema 241 | 788 |
| send | send.rs | 2,349 |
| session | session.rs 1911, mqtt 1140, mqtt/codec 776 (+tests 249), mqtt/tests 385, socketio 554 (+tests 360), dialect 323, graphql_ws 210 (+tests 349), history 152 | **6,409** |

The AC-2 list adds up to about 13.8k lines, or 14.2k with `history_mask`. What actually leaves engine is smaller, because the `Engine` methods and the recording code stay (section 4).

## 2. Outbound edges (what each module uses inside engine)
| Module | Uses |
|---|---|
| fixture | **nothing in engine** (only `super::`; `sendrook_soap::fixture`; rcgen, wat, rumqttc, tokio-rustls, hyper, tungstenite) |
| secrets | `Engine`, `EngineError`, `Session`, `config::container_vars` (`checked_key`); `vars_revision`/`publish_vars` |
| cookies | `Engine` (`cookies`, `shared.data_dir`, `blocking`, `engine_events`), `EngineEvent`; `sendrook_http::CookieJar`, `sendrook_workspace::write_atomic` |
| data_dir | `Engine`, `EngineShared`, `SharedOptions` (`data_dir`, `data_dir_fs`, `settings_path`), `WorkspaceRegistry` (`live_roots`, `live`, `dirty_requests`, `set_user_settings_checked`), `path_str`, `root_of`; `sendrook_store::History` |
| saved | `Engine` (`user_settings`, `user_settings_snapshot`, `set_user_settings_checked`, `session`), **`load::{validate, spec_config}`**, **`schedule::validate`**, `path_str` |
| history.rs | `console::{ConsoleStore, Recording, scrub_warnings}`, `console_redact`, `response::mime_of`, `history_mask`, `Engine`, `EngineShared` |
| history/api.rs | `HistoryState`, `console_redact::MASK`, `drafts::{Unsaved, current}`, `examples::body_info`, `leaks`, `ops::items_mut`, `response::ResponseSnapshot`, `vars::container_ancestry`, **`send::parent_of`** (line 108, inline path), `Session`, `Engine::{commit, session, blocking}` |
| history/runs.rs | **`monitor::label_in`** |
| history_mask | `EngineError`, `console::cut_at`, `console_redact::{MASK, Secrets, is_secret_header, is_secret_param}`, `leaks::{AUTH_KEYS, auth_secret_mut}`, `path_str`, `sensitive::QUERY` |
| monitor | **`report::diagnostic`**, `Engine::{run_collection, find_environment, session, session_slot_sync}`, **`run_store`, `insert_monitor_run`** (from history/runs) |
| schedule | `EngineError::ScheduleInvalid` only (+ croner, chrono) |
| report | `console_redact::{Secrets, redact_exchange}`, `drafts::current`, `send::{ExecutionResult, Ran}`, `assertions::mask_test`, `chart`, `GrpcReply`, `McpOnce`, `Engine::{run, discard, session, handle, grpc_call, mcp_once}` |
| ai | `console_redact::{MASK, Secrets, headers}`, `drafts::Unsaved`, `network::send_options`, `secret_key`, `assertions::{evaluate, mask_test, Files, REGEX_SIZE_LIMIT}`, `chain::BODY_LIMIT`, `history_mask::{mask_json, mask_template}`, `leaks::PATTERNS`, `response::ResponseSnapshot`, **`report::diagnostic`**, `Engine::{session, secret_store, blocking, user_settings(_snapshot), request, console_list, console_get}`, private field `engine.responses` |
| mock | `saved::{mock_in_scope, mock_is}`, `examples::body_file`, `sensitive`, `console_redact::is_secret_param`, **`report::diagnostic`**, `Engine::{session, blocking, handle, spec_events, events, user_settings, edit_settings, saved_scope, workspace_of}`, `Session` (weak reference held by `reload`) |
| load | `chain::plan`, `console_redact`, `drafts::current`, `run::{Node, diagnostic, environment, prompts, select, sendable, stops_run, unix_ms}`, `scripts::Blocks`, `send::{ExecutionResult, Ran, ScopeScripts, SendScope}`, `vars::{SendFiles, ancestry_of}`, `chart`, `cookies::fresh_jar`, `Engine::{run_scoped, discard, preview_url, send_files, session, handle}` |
| assertions | `console_redact::Secrets`, `vars::Ancestry`, **`send::{canonical_root, checked}`** (assertions/schema.rs), `Engine.schemas` |
| send | `assertions`, `history::{Ended, Seen, Sending}`, `secrets::SecretError`, `cookies::{jar, after_send}`, `graphql`; **does not use `session`** |
| session | `send::{Prepare, Prepared, SendScope}`, `history::{Ended, Seen}` (+ `Sending` in session/history.rs), `cookies::after_send` (line 1766), `chain`, `console::Finish`, `drafts::current`, `scripts::Blocks`, `vars::ancestry_of`, `mcp::McpLive`, `history_mask::mask_json`, `graphql` |

**The cycle edges and the exact symbols on them:**
- `history → send`: `send::parent_of(&Session, Id) -> Option<Id>` (history/api.rs:108). Reverse direction (`send → history`): `Sending`, `Seen`, `Ended`, `HistoryState` via `shared.history_state()`.
- `history → monitor`: `monitor::label_in(&Workspace, &RunTarget)` (history/runs.rs:11, :33). `monitor → history`: `Engine::run_store()` and `Engine::insert_monitor_run()` (monitor.rs:141, :144). **This is a real two-way cycle.**
- `assertions → send`: `canonical_root(&Path)` and `checked(&Path, &mut PathBuf)` (assertions/schema.rs:16). `send → assertions`: `evaluate`, `mask_test`, `owner`, `probe`, `probed`, `file_rows`. **Also a two-way cycle.**
- `session → send / history / cookies`: `Prepare`, `Prepared`, `SendScope`; `Ended`, `Seen`, `Sending`; `cookies::after_send`. One-way only: send does not use session. grpc and mcp also use `session::{Live, Cmd, history::{Entry, Head}, PREVIEW_BYTES}`.

## 3. Inbound edges
**Uses from inside engine:**
- **secrets:** `error.rs` (`SecretError`), `import.rs`, `leaks.rs`, `scripts.rs`, `vars.rs` (`secret_key`), `run.rs`, `send.rs` (`SecretError`), `workspaces.rs` (`workspace_secret_keys`, `secret_store`), `ai.rs` (`secret_key`, `secret_store`).
- **cookies:** `send.rs` (`jar`, `after_send`), `session.rs` (`after_send`), `load.rs` (`fresh_jar`), `workspaces.rs` (`take_saved`), `lib.rs` (`Engine.cookies`).
- **data_dir:** `lib.rs` (`data_dir::start`, re-exports `DataDirFs`, `MoveStep`).
- **saved:** `mock/saved.rs`; `mock/live.rs` → `mock_servers`.
- **history:** `send.rs`, `session.rs`, `session/history.rs`, `mcp.rs`, `grpc/run.rs` (`Sending`, `Seen`, `Ended`); `workspaces.rs` (`HistoryState`, `.store.clear`); `settings.rs:315`, `source.rs:23` (`history_snapshot`); `lib.rs` (fields `history`, `history_off`, `history::open`, re-export `HistoryStore`).
- **history_mask:** `history`, `session/history`, `mcp`, `grpc` (`scrub_error`), `ai/context`.
- **monitor:** `history/runs.rs`, `lib.rs` (re-export `MonitorRun`).
- **schedule:** `saved.rs`.
- **report:** `ai/models.rs`, `mock/reload.rs`, `monitor.rs` (`diagnostic`).
- **ai:** `lib.rs` only (field, `AiLimits`, `SharedOptions.ai_limits`, re-exports). `secrets.rs::ai_key_state` is an AI method that lives in the secrets module.
- **mock:** `ops.rs:525` (`mock_workspace_written`), `spec.rs:137` (`mock_spec_saved`), `lib.rs` (`Engine.mocks`).
- **load:** `saved.rs`.
- **assertions:** `send`, `run`, `report`, `ai`, `vars.rs:580`, `lib.rs` (`Engine.schemas`).

**Imports from outside engine:**
| Module | app/src-tauri src | cli src | engine tests | app/cli tests |
|---|---|---|---|---|
| fixture | – | – | ~38 files (`plugin_wasm`, `ai::{FakeProvider, FakeScript, Recorder, Stall, closed_port, EchoServer}`, `trace`, `sio`, `graphql_ws`, `mqtt`, `soap`) | ~34 files (app 14, cli ~10); 72 in total |
| secrets types | – | `main.rs` (`FallbackStore`, `KeyringStore`, `SecretStore`, `UnavailableStore`, `secret_options`/`keychain`) | ~60 files (`MemoryStore`, `SecretStore`, `AgeFileStore`, `FallbackStore`, `UnavailableStore`, `SecretError`, `secret_key`) | app/cli support files |
| `HistoryStore`, `DataDirFs`, `MoveStep` | – | – | acceptance_m4b (common, data_dir, retention, search, write_failed) | – |
| `sendrook_store::*` | – | – | ~15 files (`History`, `NewEntry`, `NewRun`, `StoredBody`, `StoreError`, `SCHEMA_VERSION`) | – |
| ai | `commands/ai.rs` (`ai_prepare`, `ai_send`, `ai_key_state`, `open_unsaved`, `ai_models`, `ai_test_connection`) | – | m12a: `ai::{output, wire, prompt}` + `fixture::ai` | app `fixture::ai` |
| mock | `commands/mock.rs` (`mock_start_saved`, `mock_stop`, `mock_list`, `mock_traffic`, `mock_update`, `mock_servers`, `mock_server_create`, `mock_server_delete`), `windows.rs` (`mock_stop_all`) | `mock.rs` (`mock_start_blocking`, `mock_stop`, `load::parse_error_rate`, `report::mock`) | – | – |
| load | `commands/load.rs` (`load_plan`, `load_test`, `load_tests`, `save_load_test`, `delete_load_test`, `record_load_run`) | `load.rs` (`DEFAULT_VUS`, `parse_duration`, `parse_error_rate`, `load_test_blocking`) | runner/load_* (`Metrics`, `Sample`, `evaluate_thresholds`, `nearest_rank`, `spec_config`, `parse_*`), m6b | app m6b (`MAX_VUS`, `spec_config`, `validate`) |
| schedule | `monitors.rs` (`next_fire`) | – | runner/schedule, m6b/schedule (`validate`, `next_fire_in`, `MAX_INTERVAL_MINUTES`) | – |
| monitor | `monitors.rs` (`MonitorRun`, `run_monitor`, `record_monitor_failure`), `commands/monitor.rs` (`save_monitor`, `delete_monitor`, `mute_saved_monitor`, `run_history_list`, `run_history_get`, `all_monitors`, `monitors`, `target_label`), `lib.rs:531` | – | m6b | – |
| report | `monitors.rs` (`report`) | `main.rs`, `load.rs`, `mock.rs`, `rpc.rs`, `run.rs` (`ReportKind`, `run_json`, `write_*`, `grpc_json`, `mcp_json`, `send_error_json`, …) plus Engine methods `send_json_blocking`, `send_error_json_blocking`, `request_kind_blocking`, `grpc_call_blocking`, `mcp_once_blocking` | ~10 files | app 4 files, cli 2 files |

## 4. Classification and what blocks each move
| Module | Class | What blocks it | Smallest fix |
|---|---|---|---|
| fixture | **separate dev crate** | nothing | `sendrook-test-support` (no engine dependency) |
| secrets | **split**: port → storage (down), keychain → platform | engine `default_store`/`STORES`; `checked_key`, `secret_set`/`reveal`/`unlock`, `ai_key_state` and `workspace_secret_keys` use `Session` | storage gets `SecretStore`, `SecretError`, `MemoryStore`, `UnavailableStore`, `AgeFileStore`, `FallbackStore`, `secret_key` (model `SecretScope`). platform gets `KeyringStore`, `os_store`, `keyring_error` and the keyring deps. The `Engine` secret methods stay in engine; `secret_store()` reads a required injected store |
| cookies | **split**: file I/O down, runtime stays | `CookieState`, `jar`, `after_send` and `fresh_jar` are used by send, session and load; they need `Engine` and `EngineEvent` | storage port `CookieFiles { fn load(&self, ws: Id) -> Option<String>; fn save(&self, ws: Id, json: &str) -> io::Result<()>; fn take(&self, ws: Id) -> io::Result<Option<(PathBuf, Vec<u8>)>> }`, built over the data folder and passing JSON strings, so storage needs no `sendrook-http` dependency. The runtime part stays in engine (AC-2 conflict, see below) |
| data_dir | **split**: down | `EngineError::{InvalidDataDir, Internal}`, `path_str`, `root_of`, settings save through `sendrook_workspace::write_atomic`, `WorkspaceRegistry::set_data_dir` | storage gets `DataDirFs`, `MoveStep`, `start(default, setting, pending, fs, save: &dyn Fn(&UserSettings) -> io::Result<()>) -> Startup`, `check`, `writable`, `jars`, `occupied`, with its own error mapped to the same codes. `EngineShared::data_dir*` and `set_data_dir` stay in engine |
| saved | **up, split per feature** | `Engine` settings API; `load` and `schedule` | `load_tests` → sendrook-load, `monitors` → sendrook-monitor, saved mocks (`mock_in_scope`, `mock_is`) → sendrook-mock. Engine makes `edit_settings`, `saved_scope` and `workspace_of` public (now `pub(crate)`), plus the `Scope` type |
| history | **split**: `HistoryStore` trait down, rest stays | `HistoryState` (console warnings), `Sending`/`Seen`/`Ended`/`Recorded` (console, `history_mask`) and api.rs (drafts, ops, vars) | move `HistoryStore` and `impl HistoryStore for History` into storage (types are model + store only). Bridge the cycles: move `parent_of` to `drafts.rs` or `vars.rs`, and `label_in` to `run.rs` (or a pure function in model returning `Option<String>`) |
| history_mask | **stays** | used by send-side code, grpc, mcp and session | none |
| monitor | **up (L5)** | `label_in` used by history/runs; needs `run_store`/`insert_monitor_run` (`pub(crate)`); `report::diagnostic` | after relocating `label_in`, give engine one public method `Engine::record_run_record(rec: RunRecord, now_ms: u64) -> Result<Option<u32>, EngineError>` (streak, `None` when history is off), replacing `run_store` + `insert_monitor_run`. Plus `EngineError::diagnostic()` (below) |
| schedule | **up** (with monitor) or **down** to a pure crate | `saved.rs` (`save_monitor`); `EngineError::ScheduleInvalid` | goes up together with `saved::monitors`. Smallest option: put it inside sendrook-monitor |
| report | **split, up** | ai, mock and monitor call `diagnostic`; `send_json`, `request_name`, `body_json` and the `*_blocking` methods are `Engine` methods using `run`, `Ran`, `discard` | move `diagnostic` into `error.rs` as `EngineError::diagnostic(&self) -> Diagnostic`; move the `Engine` methods into `send.rs` or a new `send_doc.rs`; the pure formatters (json, junit, html, load, mock) go up. Needs public `chart`, `GrpcReply`, `McpOnce` (all already public) |
| ai | **up** | `lib.rs` fields and `SharedOptions.ai_limits`; private `responses`; `pub(crate)` `session`, `secret_store`, `blocking`, `network::send_options`, `assertions::*`, `history_mask`, `leaks::PATTERNS`, `console_redact`, `chain::BODY_LIMIT` | facade in section 5; `open_unsaved` stays in engine (it writes drafts) |
| mock | **up**, but needs a port first | `ops.rs` and `spec.rs` call its hooks; `Engine.mocks`; reload holds `Weak<Mutex<Option<Session>>>` | port `trait OwnWrites: Send + Sync { fn spec_saved(&self, path: &str); fn workspace_written(&self); }` in engine, as `Option<Arc<dyn OwnWrites>>` or a `broadcast<OwnWrite>` next to `spec_events`. Reload builds from a public `Engine::workspace_and_root()` instead of holding the `Session` |
| load | **up**, needs a facade | about 15 `pub(crate)` items | facade in section 5 |
| assertions | **stays** (core) | cycle with send | move `canonical_root`, `checked` and `real_path` out of send.rs into `paths.rs`; no trait needed |
| send / session | **stay** | the `match RequestKind` branches (S6) | none here; S6 handles them |

## 5. Engine API each L5 crate needs (items that must become public are marked *)
- **monitor:** `run_collection`, `find_environment`, `target_label` (already public); `record_run_record`* (replaces `run_store`/`insert_monitor_run`); `EngineError::diagnostic`*; `edit_settings`*, `saved_scope`*, `workspace_of`* (for saved monitors); `user_settings`; `MonitorRun` moves into the crate.
- **report:** the error codes/args, `GrpcReply`, `McpOnce`, `chart` (public); `EngineError::diagnostic`*. The `Engine` methods stay in engine.
- **schedule:** nothing (only `EngineError`, or its own error).
- **load:** recommended facade instead of opening up internals:
  - `Engine::load_prepare(target: RunTarget, opts: &RunOptions, ctx: &SendContext) -> Result<(RunTargetInfo, Vec<LoadTargetRequest>, Option<String> /*env*/, Vec<Id> /*sent*/, bool /*scripted*/, Vec<Diagnostic> /*skipped*/), EngineError>`*
  - `Engine::send_isolated(id, ctx, cancel, jar: Arc<CookieJar>) -> (Result<ExecutionResult, EngineError>, Vec<String> /*secret values*/)`* (wraps `run_scoped` with `ScopeScripts::Skip`, no console)
  - `discard`*, `preview_url`* (or folded into `load_prepare`), `fresh_jar`*, `run::diagnostic`/`unix_ms`*, `console_redact::{Secrets, url}`*
  - without the facade, the items to make public are `SendScope`, `ScopeScripts`, `Ran`, `run_scoped`, `send_files`, `SendFiles`, `run::{Node, select, sendable, environment, prompts, stops_run}`, `chain::plan`, `scripts::Blocks`, `vars::ancestry_of`, `Session`
- **mock:** `session_workspace()`* returning `(Workspace, PathBuf)`; `blocking`*; `runtime_handle()`*; `subscribe_specs` and `subscribe` (public); `OwnWrites` registration*; `examples::body_file`*, `sensitive::*`*, `console_redact::is_secret_param`*; `user_settings`, `edit_settings`*, `saved_scope`*, `workspace_of`*; `EngineError::diagnostic`*.
- **ai:** `user_settings(_snapshot)`, `request` (public); `response_snapshot(id)`* replacing `engine.responses`; `workspace_secret(key) -> Result<Option<String>>`* or `secret_store_for_session()`*; `send_options_for(&UserSettings)`*; `blocking`*; `console_list`, `console_get` (public); `assertions::{evaluate, mask_test, Files, REGEX_SIZE_LIMIT}`*; `history_mask::{mask_json, mask_template}`*; `leaks::PATTERNS`*; `console_redact::{MASK, Secrets, headers}`*; `chain::BODY_LIMIT`*; `EngineError::diagnostic`*. `AiLimits` and `ai_limits` leave `SharedOptions` and become options of the AI service. `ai_key_state` moves into the crate.
- **All L5 crates:** the Ai/Mock/Load/Monitor/RunHistory variants stay in `EngineError` so the error codes stay identical (AR-62). Moving them would need a mapping layer.

## 6. `crates/store` (`sendrook-store`)
- **Contents:** lib.rs (`StoreError` with `code()` "history.unavailable" / "history.too_new" / "history.io", `SCHEMA_VERSION`), history.rs 603 lines (`History`, `NewEntry`, `StoredBody`), runs.rs 224 (`NewRun`, `RUN_KEEP_*`), schema.rs 97.
- **Dependencies:** `sendrook-model`, `rusqlite`, `serde_json`, `thiserror`; no tokio. `layering.rs` lists it in `FORBIDDEN_IN_PURE` (no tokio).
- **Used by:** engine src (`data_dir`, `error` (`From<StoreError>`), `history`, `history/api`) and about 15 engine test files. app and cli don't use it.
- **Recommendation: rename it to `sendrook-storage` and extend it.** It already is the history storage, and the new parts (secrets, age file, cookie files, data-folder move) are all synchronous file I/O, so the no-tokio rule still holds. New dependencies: `age`, plus `sendrook-workspace` (`write_atomic`) or a closure passed in.
- **The rename touches:** the root `Cargo.toml` workspace deps, the engine `Cargo.toml`, `layering.rs` (`allowed()` keys plus the `FORBIDDEN_IN_PURE` row), about 15 test `use` lines, `architecture-index.md`, the ARCHITECTURE table and the docs/knowledge mentions.

## 7. The `fixture` feature
- **Who enables it:**
  - engine: `[features] fixture = [tokio-tungstenite/handshake, dep:rcgen, dep:tokio-rustls, sendrook-soap/fixture, sendrook-spec/fixture, dep:wat]` and `acceptance = ["fixture"]` (the acceptance test targets require it)
  - app (`app/src-tauri/Cargo.toml` dev-deps): `sendrook-engine = { features = ["fixture"] }`
  - cli (`crates/cli/Cargo.toml` dev-deps): the same
- **Its dependencies inside engine: none.** No `crate::` use; `lib.rs` only has `#[cfg(feature = "fixture")] pub mod fixture;`. Engine's own source never uses it apart from `fixture/mqtt/tests.rs` (`crate::fixture::Io`), which moves with it.
- **It only uses outside crates:** `sendrook_soap::fixture`, `rumqttc`, `tokio-rustls`, `rcgen`, `wat`, `hyper`, `http-body-util`, `bytes`, `tokio-tungstenite`, `futures-util`, `serde_json`, `base64`. `plugins.rs` compiles `.wat` files from `crates/plugin/tests/fixtures/`, a path that must be re-anchored from the new crate. `sendrook-spec/fixture` showed no use inside `fixture/`, so check whether the engine tests rely on it through this feature.
- **test-support therefore needs no engine dependency, so there is no cycle.** Even if it did depend on engine, cargo accepts a dev-dependency back onto engine for integration tests (`tests/`, which share one engine library). Only `#[cfg(test)]` unit tests inside `src` would see a second copy of engine's types, and none of those use fixture.
- `trace.rs` (a global tracing subscriber with a mutable static) is test-only, which AC-4 allows; give test-support an exemption in the static-scan test.
- **Changes needed:** remove the `fixture` and `acceptance` features from engine; change the `acceptance` targets' `required-features` to plain `acceptance = []`; add `sendrook-test-support` as a dev-dep in engine, app and cli; rewrite 72 import paths from `sendrook_engine::fixture::` to `sendrook_test_support::`.

## Move order (what must come before what)
1. **S1 test-support** has no prerequisite. Touches: engine `Cargo.toml` (features, deps rcgen/wat/tokio-rustls), `lib.rs` (the `mod fixture` line), app and cli `Cargo.toml`, the root `Cargo.toml`, `layering.rs::allowed()`, 72 test files.
2. **S2 process** is independent of the rest. Touches: engine `git.rs`, `mcp/process.rs`, `transform.rs`, `crates/git/cli.rs`, app `shell_path.rs`, `clippy.toml`, manifests, `layering.rs`.
3. **S3 storage, then platform.** Rename store → storage; move the `HistoryStore` trait, the secret ports and stores, the `CookieFiles` port and the data-folder mover; then move `KeyringStore` into platform; drop `default_store`/`STORES`; make `secret_store` required (app `lib.rs:510`, cli `main.rs:386/528/584`, and `secret_store()` at cli `main.rs:776`). Touches `lib.rs` (re-exports, `SharedOptions`, `Default`), `error.rs` (`From<SecretError>`, `From<StoreError>`), `secrets.rs`, `cookies.rs`, `data_dir.rs`, `history.rs`, `workspaces.rs`, engine/app/cli `Cargo.toml`, `layering.rs`, `deny.toml` (new crates).
4. **S5a bridges inside engine, no new crate** (must come before S4):
   - move `canonical_root`, `checked` and `real_path` from send to `paths.rs` (users: auth, grpc, mcp, ops, soap, assertions);
   - move `parent_of` from send to drafts or vars;
   - move `label_in` from monitor to `run.rs`;
   - add `EngineError::diagnostic()` and point `report::diagnostic` callers at it;
   - move the `Engine` methods out of `report.rs` (`send_json*`, `send_error_json_blocking`, `request_kind_blocking`, `grpc_call_blocking`, `mcp_once_blocking`);
   - replace `run_store`/`insert_monitor_run` with `record_run_record`.
   This removes all four cycles (AC-5).
5. **S5b facade and ports:** the `OwnWrites` port for mock; the load and ai facades; make the `edit_settings`, `saved_scope` and `workspace_of` items public; split `saved.rs`.
6. **S4 L5 crates, one per commit**, in dependency order:
   - schedule + monitor + monitor saving + `MonitorRun` (`sendrook-monitor`), followed by report (`sendrook-report`, or folded in);
   - load + load-test saving (`load` uses `chart`; `report::write_load_report` sits higher, so report depends on load, or `LoadReport` formatting stays in report);
   - mock + mock saving + `report::mock`;
   - ai (field `Engine.ai`, `SharedOptions.ai_limits`, `ai_key_state`).
   Each one touches `lib.rs` (mod line, field, re-exports), `error.rs` (variants stay), engine `Cargo.toml` (hyper `server` moves to mock: update the test `only_the_engine_has_a_normal_hyper_dependency_with_server`; croner/chrono move to monitor; boon stays because assertions stay), app and cli `Cargo.toml` + imports, `layering.rs` (`allowed()`, and AR-03: app/cli may depend on L5 crates).
7. **S6 protocols** after all of the above.

**Files every slice touches, so slices can't run in parallel:** `crates/engine/src/lib.rs`, `crates/engine/Cargo.toml`, root `Cargo.toml`, `crates/engine/tests/layering.rs` (`allowed()`, `FORBIDDEN_IN_PURE`, the hyper/boon tests), `crates/engine/src/error.rs`, app and cli `Cargo.toml`, `.omp/rules/architecture-index.md`, `ARCHITECTURE.md`.

## Decisions needed
- **AC-2 versus reality:** the cookie runtime, the history recording code (`Sending`, `Seen`, `Ended`, `HistoryState`, `history/api`) and the `Engine` secret methods must stay in engine. Either rename what stays (for example `cookie_jar.rs`, `recorder.rs`) or restate AC-2 as "no storage/keychain implementation in engine".
- **Required `secret_store`:** `SharedOptions::default()` can no longer supply a store without changing behaviour. Options: an explicit `SharedOptions::new(secret_store)`, or a `Default` with `UnavailableStore` (a behaviour change for tests that relied on the keychain default; there should be none, since tests inject `MemoryStore`).
- **Re-exports versus clean cutover:** about 78 test files import `MemoryStore`, `SecretStore` etc. from `sendrook_engine`. The repo rule says no re-export shims, which means rewriting those imports mechanically.

## Bổ sung bản đồ
- **Entry points:** `EngineShared::new` (calls `data_dir::start`, then `history::open`, then `plugins::load`); `Engine::with_shared` and `Engine::share` (every `Engine` field is listed in both); `Engine::secret_store` (the only place that reads `options.secret_store`, falling back to `default_store`); `cookies::jar`/`after_send` (the hooks send and session call for cookies); `HistoryState::record` (the background write for history).
- **To move a module up to L5:**
  1. remove `mod x` and `pub use x::…` from `lib.rs`;
  2. remove the field from `Engine`, `with_shared` and `share` together;
  3. turn every `pub(crate)` accessor the module needs into a public facade;
  4. keep its `EngineError` variants;
  5. update `allowed()` in `layering.rs` and the ARCHITECTURE table in the same commit;
  6. update app and cli `Cargo.toml` and their `use` lines.
- **To break a cycle that rests on a pure helper:** move the helper into the lower module (`paths.rs`, `drafts.rs`, `run.rs`). A trait is only needed when the dependency calls back with state (mock's `OwnWrites`).
- **To change the secret store:** composition roots are app `lib.rs` (the `EngineShared::new` call) and cli `main.rs` (`secret_options`, `secret_store`, `keychain`). Engine tests go through each suite's `common.rs`/`support.rs` (`opts`, `store`).
- **Traps:**
  - `mock_spec_saved` and `mock_workspace_written` are called from `spec.rs` and `ops.rs`, which grep for `mock::` doesn't find.
  - `report::diagnostic` and `run::diagnostic` are two different functions (the run one also masks secrets).
  - `history/api.rs` reaches send through an inline `crate::send::parent_of`, not a `use` line.
  - `saved.rs` reaches up into load and schedule.
  - `secrets.rs::ai_key_state` is an AI method.
  - `fixture/plugins.rs` uses a path relative to engine.
  - engine's `acceptance` feature turns on `fixture`.
  - `layering.rs` pins the hyper-with-`server` user to engine, and the boon users to engine + spec.
  - `FORBIDDEN_IN_PURE` refers to `sendrook-store` by name.