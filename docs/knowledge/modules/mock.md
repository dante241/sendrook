# Mock servers

A local HTTP/1.1 server that answers from a spec under `specs/` and the saved examples of collections, or from one collection's saved examples alone. Matching and reply building are pure (`sendrook_spec::mock`, [spec.md](spec.md)); sockets, timers, files and the reload loop live in `sendrook-mock` (`crates/mock`, layer L5: depends on `sendrook-engine`, `sendrook-model`, `sendrook-spec`, `sendrook-workspace`, hyper `server` + `http1`; nothing in engine depends on it); the app (`commands/mock.rs`) and the CLI (`crates/cli/src/mock.rs`) are thin callers. Every mock listens on `127.0.0.1` only: no host field in `MockDef` / `SavedMock` / `MockInfo`, no `--host` flag (AR-132). Window flow: [../flows/api-design.md](../flows/api-design.md#mock-server). Rules: AR-02 (pure crate), AR-04 (the UI never routes or names a mock), AR-50, AR-61.

## Types (`sendrook-model`, `mock.rs`)
- `MockSource::{Spec { path }, Collection { id }}` (tag `type`). `MockKnobs { latency_ms, error_rate }` (valid: latency up to `MOCK_LATENCY_MAX_MS` 60 000, error rate finite in `[0, 100]`).
- `MockDef { id, name, source, port, knobs, seed, collection }`: what `Mocks::mock_start` runs; `port 0` = any free port; `collection` replaces the linked collections of a spec source. Built inline by the CLI and tests; the app only starts saved mocks.
- `SavedMock { id, workspace_id, root, name, source, port, knobs, seed }` in `UserSettings.mock_servers` (scoped like saved load tests; `format_version` untouched).
- `MockInfo { id, name, source, port, url, running, knobs, operations, examples, error, warnings }`: `error` = why the last reload failed (the old routes keep answering), `warnings` = `mock.example_skipped` per example left out.
- `MockHit { mock, seq, at_ms, method, path, status, ms, source, operation }` with `MockHitSource::{Example { name }, SpecExample, Generated, Injected, NoRoute, MethodNotAllowed, NoResponse, Preflight}` (tag `kind`). `MockEvent::{Traffic { hit }, Changed { info }}` (tag `event`).
- Constants: `MOCK_DEFAULT_PORT` 4010, `MOCK_TRAFFIC_LIMIT` 200, `MOCK_EXAMPLE_LIMIT` 16 MiB.

## Pure part (`sendrook_spec::mock`)
- `route.rs`: `server_path`, `segments`, `is_param`, `matches`, `literal_count`, `MEDIA_FALLBACKS`, `request_template(url)` (drops `scheme://authority` or a leading `{{var}}` segment, turns `:name` and whole `{{name}}` segments into `{name}`). The response assertions of the engine (`assertions/openapi.rs`) use the same functions: there is one path matcher.
- `table.rs`: `MockTable::build(spec, examples)` keeps the doc, the segments of `servers[0].url`'s path (`base`), each operation (`operation_key`, method, segments, names of its `required` query and header parameters through `Resolver::parameters`) and the examples with their template segments. `MockTable::route(&MockRequest) -> RouteMatch`:
  1. Saved examples first: same method, path fits the template (as received, or with `base` stripped), every literal query pair and header pair present; best = most literal segments, then most constraints; ties go to the earlier one.
  2. Then spec operations: method, path, every `required` query / header name present; best = most literal segments.
  3. A path that fits only other methods → `RouteMatch::MethodNotAllowed { allow }` (examples count towards `Allow`); else `NoRoute { detail }` (`METHOD /path`, plus the missing parameters).
- `MockTable::respond(req, knobs, draw)`: 404 problem `NO_ROUTE` and 405 problem `METHOD_NOT_ALLOWED` + `allow` built here (delayed by the latency, never injected); matched routes go to `respond::matched`.
- `respond.rs` `matched`: `parse_prefer` over every `Prefer` header (`prefer.rs`: `code` = 3 digits, `example`, `dynamic=true`; first token of a name wins). An operation → `preferred`: a saved example of that operation named by `example=` (and fitting `code=`) is replayed, else `operation` picks the response with `select` (with `code`: key NNN, `NXX`/`Nxx`, `default`, sent as NNN; without: lowest numeric 2xx, `2XX`/`2xx`, `default` as 200), the media with `media` (`Accept`, then `MEDIA_FALLBACKS`, then the first key) and the body: the spec example named by `example=` (`Resolver::examples`), else generated from the schema when `dynamic=true` (`Resolver::generate`), else `Resolver::example` (source `Generated` when the media had no example of its own). No response, or a named example that does not exist → 404 problem `NO_RESPONSE`. A route example replays as saved (`replay`, `FRAMING` headers dropped), unless a `Prefer` is sent and it is linked to an operation: then the operation's choice applies. Then the error draw: `draw * 100 < error_rate` turns any reply but `NoResponse` into a 500 problem `INJECTED_ERROR` (operation kept). Latency goes on last.
- Problem bodies are RFC 9457 JSON (`application/problem+json`) with a `code`. The four codes are constants of this module for HTTP clients, not engine error codes (only `mock.no_response` has an `errors.ftl` key).

## Crate `sendrook-mock` (`crates/mock/src`)
The service is `Mocks` (one per engine, `Mocks::new() -> Arc<Mocks>`); every method takes the `&Engine` it serves. The roots build it and hand it to the engine as its `OwnWrites` hook (`engine.set_own_writes(Some(mocks.clone()))`): the app in `Windows::mocks_of` (one per engine, kept in `Windows.mocks` next to a `Weak<Engine>`, `engine_mocks(&window)` for commands), the CLI in `crates/cli/src/mock.rs`. The engine facade it uses: `Engine::{session_workspace, runtime_handle, downgrade, subscribe, subscribe_specs, user_settings, edit_settings, saved_scope, workspace_of}`, `examples::body_file`, `sensitive`, `console_redact::is_secret_param`, `settings::{Scope, in_scope, is}`, `OwnWrites`, `WeakEngine`.

| File | Owns |
|---|---|
| `lib.rs` | `Mocks { state: Arc<MockState> }`, `MockState` (`running` in start order, `stop_alls`, `events` broadcast, `reload`; its `Drop` stops all), `Running` (def, bound port, `live`, `table: RwLock<Arc<MockTable>>`, `error`, `warnings`, `stop` token, `task`), `check_knobs` (`mock.invalid_knobs {field}`), `Mocks::{new, mock_start, mock_start_blocking, mock_stop, mock_stop_all, mock_list}`; `impl OwnWrites for Mocks` (`spec_saved`, `workspace_written` → reload signals) |
| `source.rs` | `build(ws, root, def)`: spec source → `read_spec` + `parse` + `examples::collect(spec path or def.collection)`; collection source → that collection's examples, no doc. Blocking pool only |
| `examples.rs` | `collect` (collections linked to the spec through `link::collection_link`, or the one id; `engine.not_found` for an unknown id), `walk` (tree order, a request's examples by name), `generated` (`extra.openapi.generated`), `body` (> `MOCK_EXAMPLE_LIMIT` or unreadable → `mock.example_skipped {name, reason: too_large \| unreadable}`), `mock_example` (template of the parent request's URL, enabled literal query rows and header rows minus `AUTO_HEADERS` and `sensitive::HEADERS`, `RequestLink.operation`) |
| `serve.rs` | `bind(port)` (std listener on `127.0.0.1`, `AddrInUse` → `mock.port_in_use {port}`, else `mock.bind_failed {port, message}`), `run` (accept loop, hyper `http1` per connection, all dropped on stop), `answer` (reads the body frame by frame and drops it, CORS preflight, `MockRequest` with the raw query split on `&`, `table.respond`, sleep `delay_ms`, `Access-Control-Allow-Origin: *` + `Expose-Headers: *`, records the hit) |
| `live.rs` | `Live` (knobs, seeded `fastrand::Rng`, ring of `MOCK_TRAFFIC_LIMIT` hits + last `seq`), `draw`, `record` (time, `mask_query` over `sensitive::QUERY`, `seq`, sends `MockEvent::Traffic` under the lock so events stay in order), `changed`, `Mocks::{mock_update, mock_traffic, subscribe_mocks}` |
| `reload.rs` | `Reload` (signal sender), `ensure` (spawns `run` once, holding `MockState` and the engine weakly (`WeakEngine`); the model comes from `Engine::session_workspace()`), `Touched` (spec paths / whole workspace), `run` (batches `spec_events`, `WorkspaceEvent`s and `Signal`s), `reload` (rebuild affected tables on the blocking pool; failure keeps the old table and sets `error`; sends `Changed`), signals from `Mocks`' `OwnWrites` impl |
| `saved.rs` | `Mocks::{mock_servers, mock_server_create, mock_server_delete, mock_start_saved}`, `save_mock_knobs`; scope through the engine's `settings::{in_scope, is}` + `impl Scoped for SavedMock` (engine `settings.rs`) |
| `report.rs` (`pub mod report`) | CLI JSON lines `MOCK_SCHEMA` (`sendrook.mock/1`): `mock_listening_json`, `mock_hit_json`, `mock_reload_json`, `mock_stopped_json`, `mock_error_json` / `mock_diagnostic_error_json` |

- **Saved mocks:** `mock_server_create(spec_path)` is idempotent per spec (returns the saved one); name = the spec's `info.title` (else the file stem) + `" mock"`; port = lowest from 4010 not used by another saved mock of the workspace (0 once all are taken); knobs 0 / 0, seed `None`. `mock_start_saved(id)` runs it on its saved port with its saved knobs. `mock_server_delete` stops it first. `mock_update(id, knobs)` sets the knobs of the running mock (next request uses them, the rng sequence goes on) and writes them to the saved mock; a saved mock that does not run only gets the write and a `MockInfo` with `running: false`.
- **Lifetime:** `mock_stop` cancels the token, awaits the task and sends `Changed { running: false }`; traffic is gone with it (`mock_traffic` → `mock.not_found`). The engine holds its `Mocks` through the `OwnWrites` hook and the app's list holds them next to a `Weak<Engine>`, so dropping the engine (workspace closed) drops `MockState`, whose `Drop` stops every mock; tasks hold no strong `Engine`.

## Call flow
```mermaid
sequenceDiagram
  participant C as Caller (app command / CLI)
  participant E as Mocks (sendrook-mock)
  participant S as source::build (blocking)
  participant T as serve::run (tokio)
  participant P as MockTable (sendrook-spec)
  participant R as reload::run
  C->>E: mock_start(def) / mock_start_saved(id)
  E->>E: check_knobs, not already running
  E->>S: read_spec + parse + examples::collect → MockTable::build
  E->>E: serve::bind(port) on 127.0.0.1 → Running
  E->>T: spawn run(listener, running, events)
  E->>R: reload::ensure (first mock only)
  E-->>C: MockInfo + MockEvent::Changed
  loop each request
    T->>T: answer: drain body, preflight? else draw()
    T->>P: respond(req, knobs, draw) → route → matched / 404 / 405
    T->>T: sleep delay_ms, CORS headers, Live::record → MockEvent::Traffic
  end
  R->>R: SpecChanged / WorkspaceEvent / Signal (OwnWrites::spec_saved, workspace_written)
  R->>S: rebuild affected mocks → swap table or keep it with error → Changed
```

## Want to change X → touch
| Want | Change |
|---|---|
| New `Prefer` token | `Prefer` + `parse_prefer` (`prefer.rs`) → `preferred` / `operation` in `respond.rs` → `prefer/tests.rs`, `respond/tests.rs` |
| Different route precedence | `MockTable::route` (`table.rs`) → `table/tests.rs` |
| New hit source | `MockHitSource` (model, specta) → the reply builder (`respond.rs`, `table.rs` or `serve::answer`) → `SOURCE_KEY` in `MockTraffic.svelte` + `apidesign-mock-hit-*` in `apidesign-mock-traffic.ftl`, `source_label` + `cli-mock-source-*` in `cli.ftl` (en + vi) → regen `bindings.ts` |
| New knob | `MockKnobs` (model) → `check_knobs` → `MockTable::respond` / `matched` or `serve::answer` → field in `MockBar.svelte` + `apidesign-mock.ftl` → `MockArgs` + `prepare` + `cli-mock-*` |
| What counts as a saved example or a constraint | `examples::collect` / `walk` / `generated` / `mock_example` / `AUTO_HEADERS` |
| New reload trigger | `Signal` + `Touched` in `reload.rs` → a method on the engine's `OwnWrites` port (`crates/engine/src/ports.rs`) called at the write site, implemented by `Mocks` |
| New mock command | `Mocks::mock_*` → `commands/mock.rs` + `lib.rs` handler list + `build.rs` command list → permission under `permissions/autogenerated/` + `capabilities/apidesign.json` + command list in `tests/contract.rs` → regen `bindings.ts` → `stores/mock.ts` |
| New CLI JSON line | renderer in `crates/mock/src/report.rs` → printer in `crates/cli/src/mock.rs` |
| Traffic size | `MOCK_TRAFFIC_LIMIT` (`Live` ring); the window shows `TRAFFIC_MAX` in `stores/mock.ts` and `LAST` in `MockTraffic.svelte` |

## Traps
- Examples that spec sync draws from the spec carry `extra.openapi.generated: true` (set in `spec_sync_commit`, not by the importer); `examples::generated` skips them because the spec operations already serve them, so `MockInfo.examples` counts only examples the user saved. Examples from an OpenAPI import are not marked: they count as saved and win over the spec.
- The engine's own writes send no `WorkspaceEvent` (the watcher sees an equal model) and its spec saves are hidden by `spec_seen`. So `Engine::write` (`ops.rs`) calls `own_writes()` → `workspace_written()` and a successful `spec_save` calls `spec_saved(path)`, straight into the reload task of `Mocks`. A new engine write path that skips `write` and sends no event must call a hook too, or a freshly saved example is not served. The hooks are no-ops until a mock has started (`ensure` creates the channel) and when no `Mocks` was installed (`set_own_writes` never called: tests, CLI commands other than `mock`).
- `MockState` ends with the last `Mocks` handle: its `Drop` stops every mock. The reload task holds it and the engine only weakly and server tasks hold only their `Running`; a strong reference there keeps a closed workspace's ports open.
- The watcher seeds its last-reported revisions with every readable spec at start (`spec_revisions`, read before the watcher runs): a late file event for a spec left as it was is not a `SpecChanged`, so opening a workspace does not reload mocks or show a changed bar. A change after the read has other bytes and is still reported.
- Mock commands are allowed only on `apidesign-*` windows: their permissions are in `capabilities/apidesign.json` alone, and `forward_mock_events` emits `mock://traffic` / `mock://changed` only to API Design windows bound to the engine. Mock UI in another window kind needs both.
- Closing the last API Design window of an engine calls `mock_stop_all` (window close path in `windows.rs`): no mock runs unseen. The CLI has no window; Ctrl-C stops its mock.
- Error injection is decided after `Prefer` and only on a matched route; 404, 405, `NoResponse` and preflight never get it. A `draw` is taken for every request but preflight, so a seeded sequence counts 404s too. Latency applies to every reply but preflight.
- `Prefer` turns a matched route example linked to an operation into the operation's choice; without `Prefer` it replays as saved.
- The reply's own CORS headers lose: `serve::answer` `insert`s `Access-Control-Allow-Origin` / `Expose-Headers` after copying the example's headers.
- Query values are compared as received (not percent-decoded); header names case-insensitive, values exact.
- A failed reload (broken spec) keeps the previous table and sets `MockInfo.error`; the CLI prints it, the window's bar does not.
- `seq` restarts at 1 on every start; the window drops a mock's traffic when it stops.
- Saved mocks default to port 4010+: tests set `port: 0` on the saved mock through settings before starting, and tests that need a fixed port share a `PORT_LOCK`.

## Verify
- Pure: `cargo test -p sendrook-spec --all-features --lib mock::`; resolver `cargo test -p sendrook-import --test it openapi::`; model `cargo test -p sendrook-model --test it m3_model::m9b::`.
- Crate: `cargo test -p sendrook-mock` (unit tests in `lib.rs`, `live.rs`, `serve.rs`); engine-level (the crate is an engine dev-dependency): `cargo test -p sendrook-engine --test runner -- mock_serve:: mock_live:: mock_examples:: mock_reload:: mock_saved::`; codes `--test it codes_m4c::m9b::`; watcher `--test it watch::spec::`; shared matcher `--test it assertions::openapi::`; layering `--test layering moved_mock`.
- Acceptance: `cargo test -p sendrook-engine --features acceptance --test acceptance m9b::`, same for `sendrook-cli` and `sendrook-app`.
- CLI: `cargo test -p sendrook-cli --test run_cli mock::`. App: `cargo test -p sendrook-app --test run_ipc mock_ipc::`, `--test it contract::`, `--test it bindings::`.
- UI: `pnpm -C app/ui test src/lib/stores/mock.test.ts src/lib/components/apidesign`, acceptance `pnpm -C app/ui test:acceptance tests/acceptance/m9b`.
