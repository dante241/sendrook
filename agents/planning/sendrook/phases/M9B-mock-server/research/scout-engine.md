# M9B-mock-server — scout: engine, CLI, IPC (2026-12-15)

Scope: ROADMAP "M9B-mock-server — Mock server local trong engine (từ spec + example đã lưu): khớp method + path + query/header, chọn response (`Prefer`), body sinh từ schema, độ trễ/lỗi giả lập, bind `127.0.0.1` (AR-132), traffic log, bật/tắt trong cửa sổ ApiDesign + `sendrook mock`. *Demo: viết spec → mock chạy → collection gọi được mock.* · cần: M9A, M2 (example) · UC: UC51".
UC51 (REQUIREMENTS): "**Mock server local**: dựng server giả từ example (UC35) hoặc OpenAPI; khớp method + path + query/header; độ trễ/lỗi giả lập; bind `127.0.0.1` mặc định; bật/tắt từ app và `sendrook mock`".
Builds on `phases/M9-api-design/research/scout.md` §4 (not repeated). M9A is shipped: `sendrook-spec`, `Engine::spec_*`, `subscribe_specs`, `spec://changed`, `CollectionLink`/`RequestLink` in `extra["openapi"]`, `format_version` 10. Spike: `/tmp/m9b-scout/hyper-srv`. Nothing in the repo was edited except this file.

## 1. Server stack

What exists:
- `Cargo.lock`: `hyper` 1.12.0 (its lock entry already lists `httpdate`, `smallvec`, `h2`, `httparse`), `hyper-util` 0.1.21, `tokio` 1.54.1, `http-body-util` 0.1.5, `tower` 0.5.3, `fastrand` 2.5.0. **No `axum`**.
- Normal graph of `sendrook-engine` (`cargo tree -e normal,features -i hyper`): hyper only has `client`, `http2`, `default`. hyper-util only has `tokio`. `httpdate` is **not** in the normal graph today. The `server` + `http1` features are enabled only in the **dev**-deps of `sendrook-engine` and `sendrook-http` (where `server-auto` is also on).
- `sendrook-http` does not use hyper for HTTP/1.1. Its client is hand-written over `httparse`. hyper is used only for h2 (`h2.rs`, `hyper::client::conn::http2`).
- Hand-written HTTP/1.1 servers exist only as test fixtures (`fixture/soap.rs` `spawn`/`serve`/`read_request`: `content-length` bodies only, `connection: close`, one request per connection). They are not fit for clients that use keep-alive, chunked bodies or `Expect: 100-continue`.
- The product already has one listening socket: `oauth2.rs` `loopback` (`std::net::TcpListener::bind(("127.0.0.1", port))`, port 0 = free, then `tokio::net::TcpListener::from_std`). That is the precedent for binding and handling port errors.
- `deny.toml`: licence allow-list MIT/Apache/ISC/BSD/…; `bans.deny` = `aws-lc-rs` only. hyper, hyper-util and httpdate are MIT/Apache.

Options:
| | Option | New crates in lock | Cost |
|---|---|---|---|
| A | `hyper::server::conn::http1::Builder` + `hyper_util::rt::TokioIo` (promote `hyper` features `server, http1` and `hyper-util` feature `server` to the engine's normal `[dependencies]`) | **0** (shipped graph gains `httpdate`, already in the lock) | small |
| B | Hand-written HTTP/1.1 over `httparse` (like the fixtures) | 0 | keep-alive, chunked, pipelining, 100-continue, HEAD, limits all by hand: bug surface |
| C | `axum` | +axum, axum-core, matchit, … | rejected: heavy, its router does not fit spec templates anyway |

**Recommend A.** Spike `/tmp/m9b-scout/hyper-srv` (hyper =1.12.0, hyper-util =0.1.21, `--offline` with the cached registry) served a pipelined chunked `POST /users?x=1` plus `GET /a` with `connection: close` on one connection correctly. Release binary of the whole spike (tokio + hyper server) is 974 KB, so the size impact is well under the binary NFR [INFERENCE: delta not measured inside the app]. HTTP/1.1 only: a plaintext mock has no ALPN, and clients reach it over h1. h2c and TLS are out of scope (NEEDS-CONFIRM if TLS mocks are wanted). `cargo deny check` must stay green; the lock should not change. Verify with `git diff Cargo.lock` empty after the `Cargo.toml` edit.

## 2. Routing and the response

### Placement
- Keep the pure work in **`sendrook_spec::mock`** (module of the existing pure crate). That crate already depends on `sendrook-model` + `sendrook-import`, so `layering.rs` `allowed` needs no change and no new crate is needed.
- The socket loop, file reads and timers go in the engine (`crates/engine/src/mock*.rs`).
- Shape of the pure API:
  - `MockTable::build(spec: Option<&Value>, examples: Vec<MockExample>) -> (MockTable, Vec<Diagnostic>)`
  - `MockTable::respond(&MockRequest, &Knobs, rng) -> MockReply { status, headers, body: Bytes, source }`
  - `MockRequest` = method + raw path + query pairs + headers.
  - `MockExample { name, request: Request, response: ExampleResponse, body: Bytes, operation: Option<String> }`: the engine fills `body` from `ExampleBody::File`.
  - Delay and the error-rate draw are decided in `respond` with an injected `rng: impl FnMut() -> f64`, so tests are deterministic. The engine only sleeps.

### Path templates
- Reuse the algorithm of engine `assertions/openapi.rs` (`server_path`, `segments`, `is_param`, `matches`, and the "most literal segments wins, ties → first declared" in `Spec::select`). Do not copy it: move these into `sendrook_spec::mock::route` (pub) and let `assertions/openapi.rs` call them. That is an engine edit with existing tests (`--test assertions*`), so it is low risk.
- Base path: strip the path of `servers[0].url` (as `Spec::select` does). Also accept the path **without** the base, so a spec with `servers: https://api.x.com/v1` answers both `/v1/users` and `/users`. NEEDS-CONFIRM: Prism strips the base only.
- Request URL → template for collection examples: today `sendrook_spec::sync::url_operation` is private and strips only a literal `{{baseUrl}}`. Generalise it to a pub `request_template(url)`:
  - drop `scheme://authority`;
  - drop a leading `{{anyVar}}` segment;
  - `:name` and a whole `{{name}}` segment become params;
  - cut at `?` / `#`.
  `sync::plan` keeps its current behaviour by calling the narrower form. Do not change sync hashes.

### Candidates and matching (in order)
1. **Saved examples** (UC35). Source: every example of every request in the source collection (`Engine::example_list` over the tree).
   - A request linked to an operation (`RequestLink.operation`, M9A) attaches its examples to that operation (same key `GET /users/{id}`).
   - Otherwise the request routes on its own method + `request_template`.
   - Constraints of an example route = the parent request's **enabled literal** query params and headers. Skip values containing `{{`, auto headers, and `sensitive::HEADERS`.
   - A route matches when method + path match and every constraint is present with an equal value. Header names compare case-insensitively.
   - Score = (literal path segments, constraints satisfied). The highest score wins; ties go to tree order.
   - `Example` stores no request of its own, so a per-example match block is not possible without a model change. NEEDS-CONFIRM: is matching through the parent request enough? It matches the artboard row `GET /users?page=1 → example "page 1"`.
2. **Spec operations** (`sendrook_import::openapi::operations` + `Resolver::parameters`). They match on method + template only when every `required: true` parameter `in: query|header` is present. A missing one disqualifies the route (counted for the 404 detail), so the mock does not validate requests (Prism-style 422 is out of scope).
3. **Path matched, method did not** → 405 with an `Allow` header. **Nothing matched** → 404 `application/problem+json` `{type:"about:blank", title, status, code:"mock.no_route", detail:"GET /x"}`. Traffic source `no_route`.

### Picking the response of a matched operation
- `Prefer` (RFC 7240, Prism names): `code=NNN`, `example=<name>` (quoted or bare up to `,`), `dynamic=true`. Unknown tokens are ignored.
  - `code` → that response key, then `NXX`, then `default`. Missing → 404 `mock.no_response {code}`.
  - `example` → a saved example of that name attached to the operation, else a named spec example (`content.<media>.examples.<name>`).
- Defaults:
  - status = the saved example of the lowest 2xx if one exists, else the spec's lowest `2XX`/`2xx` key, else `default` (as 200);
  - media = the first `content` key matching `Accept` (`*/*` and `type/*` honoured), falling back to `MEDIA_FALLBACKS`;
  - body = `example`, else the first `examples`, else generated from `schema` (`Resolver::example`, `MAX_DEPTH` 8 / `MAX_EXAMPLE_NODES` 10 000), else empty;
  - `Content-Type` set from the chosen media.
- Needed in `sendrook-import`: `Resolver::examples(media) -> Vec<(String, Value)>` (dereferenced named examples). Today `media_example` returns only the first one.
- Response headers declared in the spec are set only when they have an `example` (else left out).
- Traffic `source`:
  - `Example { name }` (saved or spec-named),
  - `SpecExample`,
  - `Generated` ("generated from schema"),
  - `Injected` ("injected error"),
  - `NoRoute`,
  - `MethodNotAllowed`.

### Delay and errors
- `latency_ms` (0–60 000, fixed; jitter is later) is slept before the reply, cancellable on stop.
- `error_rate` is 0–100 %. Reuse `load::parse_error_rate`, which already accepts `5` / `5%`.
- Draw: `rng() * 100 < rate` → 500 `application/problem+json` `{code:"mock.injected_error"}`.
- Per-call overrides (NEEDS-CONFIRM, cheap): `Prefer: delay=ms` (no `error=`: `code=500` already does that).
- CLI `--seed N` and the engine's `MockDef.seed: Option<u64>` seed `fastrand::Rng`; `None` = random.
- Request bodies are read and dropped. Cap at `MOCK_BODY_LIMIT` (e.g. 16 MiB) → 413.
- Saved-example bodies are read at build time with a per-file cap. Over the cap → warning `mock.example_skipped {name, reason}`.

## 3. Lifecycle (engine)

**Where:** per `Engine` (per workspace root). It reads that workspace's specs and examples, and it must stop when the workspace closes. Add a field `mocks: Arc<MockState>` (every `Engine` field is an `Arc`, see `Engine::share`).
- `MockState`: `Mutex<HashMap<Id, Running>>`.
- `Running { def, addr, table: Arc<RwLock<Arc<MockTable>>>, cancel: CancellationToken, traffic: VecDeque<MockHit> (ring of 200), status }`.
- `Drop for MockState` cancels all.
- **Trap:** a mock task must never hold an `Engine` share. Otherwise the `Session`, its watcher and the mock outlive the workspace (no `Drop for Engine` exists; the session ends when every `Arc` drops). Tasks hold only the table, the cancel token and a `broadcast::Sender`. The reload task holds a `Weak` of the session slot.

**API** (async, engine runtime, AR-50):
- `mock_start(def: MockDef) -> MockInfo { id, url, port, host, routes: {operations, examples}, warnings }`
- `mock_stop(id) -> bool`, `mock_stop_all()` (app: workspace close and quit)
- `mock_list() -> Vec<MockInfo>` (with `running`)
- `mock_traffic(id) -> Vec<MockHit>` (ring, for a window that opens later)
- `subscribe_mocks() -> broadcast::Receiver<MockEvent>` where `MockEvent::{Traffic(MockHit), Changed(MockInfo)}`. This is the same pattern as `subscribe_specs` / `spec_events`, and the app forwards it like `windows.rs` `forward_spec_events` (`mock://traffic`, `mock://changed`; AR-52, no polling).
- `MockHit { mock_id, seq, at_ms, method, path (query values of `sensitive::QUERY` → `***`), status, source, operation, ms }`. No headers or bodies are kept, and mock hits are not written to history.

**Source of a mock** (`MockSource`):
- `Spec { path }`: the file under `specs/`, plus the examples of the collection linked to it (`CollectionLink.spec == path`; the artboard shows "from spec + 6 saved examples");
- `Collection { id }`: examples only, which covers UC51's "từ example **hoặc** OpenAPI".
- A spec that `parse` refuses → `mock_start` fails with the `spec.*` code. `spec_lint` errors do not block (Prism also serves imperfect specs).

**Port and bind:**
- Default port **4010** (the artboard and Prism use it). `port: 0` = free port.
- Bind errors: `AddrInUse` → `mock.port_in_use {port}`; other → `mock.bind_failed {host, port, message}`.
- `mock.already_running {id}` when the same definition is already running. Two definitions on one port: the second gets `port_in_use` from the OS, no extra bookkeeping.
- Host defaults to `127.0.0.1`. Any non-loopback host requires the user setting `local_servers.allow_network` (new, AR-132; shared with the future MCP server). Otherwise → `mock.network_disabled`. When allowed, `MockInfo.warnings` carries `mock.network_exposed {host}` (UI warning; macOS firewall prompt expected).

**Reload:**
- A task per engine (started on the first `mock_start`) listens to `spec_events` (`SpecChanged { path, revision }`) and `events` (`WorkspaceEvent`, for example and collection edits).
- On a change it rebuilds the affected tables on the blocking pool and swaps the `Arc`. In-flight requests keep the old table.
- A parse failure keeps the previous table and emits `Changed` with `error: Some(Diagnostic)`. A spec deleted (`revision: None`) also keeps the table, marked `error spec.not_found`.
- The watcher's own-save filter (`spec_seen`) is fine: an app save still emits nothing on `spec_events`, so the IPC `spec_save` path must call `mock_reload_spec(path)`, or `spec_save` must notify `MockState` directly. **Recommend the latter**, inside `Engine::spec_save`, one line.

**CLI caveat:** `open_run_path` builds `Session::new(root, opened, None)`, which has no watcher. `sendrook mock` must use `open_workspace` (watcher) so reload works there too.

## 4. CLI `sendrook mock`

Shape (new `Command::Mock(mock::MockArgs)` next to `Load`; new `crates/cli/src/mock.rs`; texts `cli-mock-*` in `locales/{en,vi}/cli.ftl`):

```
sendrook mock <PATH> [--port 4010] [--host 127.0.0.1] [--latency MS] [--error-rate PCT]
              [--seed N] [--collection NAME_OR_ID] [--format human|json] [--lang ..]
```

- `PATH`:
  - a spec file (`.yaml`/`.yml`/`.json`). Inside a workspace (an ancestor has `sendrook.yaml`) its linked collection's examples are added. Outside any workspace the mock serves the spec alone (engine `mock_start_text`, no reload);
  - a workspace dir with `--collection`;
  - a collection/folder dir (like `run`'s `open_run_path`) → `MockSource::Collection`.
- Run model: foreground. It starts with the engine's `*_blocking` wrapper (`mock_start_blocking`, as the CLI Traps require: no tokio timers on the `block_on` thread). Then it drains `subscribe_mocks` on the engine runtime through a blocking `mpsc` and prints until Ctrl-C (`cancel_on_ctrlc` first, as in `send`/`run`/`load`).
- Human output: one listening line `cli-mock-listening {url} {operations} {examples}`, then one line per hit (`METHOD path → status source ms`), all through `t.message` (no letters in print macros: `no_hardcoded.rs`). Warnings go to stderr (`print_warnings`); `--host 0.0.0.0` prints `mock.network_exposed`. The CLI flag is the explicit opt-in. AR-132's Settings toggle is a GUI concept; the CLI ignores `allow_network`. NEEDS-CONFIRM.
- `--format json`: JSON Lines, built in the engine `report` (`MOCK_SCHEMA = "sendrook.mock/1"`, `mock_json(event)`): `{schema, event:"listening", url, routes}`, `{event:"hit", …MockHit}`, `{event:"reload", error}`, `{event:"stopped"}`. A setup error prints one `{schema, event:"error", error}` document.
- Exit codes (`EXIT_*` as in `load.rs`): **2** setup error (bad path, `spec.*`, `mock.port_in_use`, `mock.bind_failed`, clap usage); **130** Ctrl-C. Ctrl-C is the normal end, but the table says Ctrl-C = 130 for every command: keep that for consistency (NEEDS-CONFIRM, Prism returns 0). **1** is unused.
- Engine setup through `cli_engine(path.join(MANIFEST), ..)`. Tests must isolate `SENDROOK_DATA_DIR` / HOME and set `SENDROOK_SECRET_STORE=none`, and stop the child by killing it (the test reads the `listening` line for the port; use `--port 0`).

## 5. Model and format

Mocks are runtime processes, but the artboard sidebar "Mock servers" lists **stopped** mocks by name ("Petstore mock stopped"), so definitions must be saved somewhere.

| Where | Shared via git | Format bump | Fit |
|---|---|---|---|
| (a) `UserSettings.mock_servers: Vec<SavedMock>` scoped `(workspace_id, root)` via `saved.rs` `Scoped` (same as `load_tests`/`monitors`) | no | **none** (`UserSettings` has `#[serde(flatten)] extra`; older apps keep the key) | spec-only and collection-only mocks; CAS via `edit_settings`; adoption of moved roots for free |
| (b) collection `extra["openapi"]["mock"]` | yes | none (AR-12) | spec-only mocks with no collection have nowhere to live |
| (c) `mocks/<slug>.mock.yaml` | yes | none, but the watcher, `open` and layout need changes | most work; ports differ per machine anyway |

**Recommend (a)**:
- `SavedMock { id, workspace_id, root, name, source: MockSource, port: u16, host: String, latency_ms: u32, error_rate: f64, seed: Option<u64> }`;
- `Engine::{mock_servers, save_mock_server, delete_mock_server}` in `saved.rs`;
- `MockDef` = the runtime subset; `mock_start` accepts either a saved id or an inline def (CLI).
- `format_version` stays **10**; nothing is written under the workspace.
- A spec file's switch (artboard: `switch` with aria-label `users.openapi.yaml`) auto-creates its `SavedMock` (name = `info.title` + " mock", port 4010, else the next free port at save time) on first start.
- AR-132 toggle: `UserSettings.local_servers: LocalServers { allow_network: bool }` (default false), Settings UI owned by the UI scout.

## 6. AC estimate and task split

AC (engine + CLI + IPC; UI and fidelity are counted by `ScoutM9bUi`):

| Block | AC |
|---|---|
| Route table: spec operations, saved examples (linked + unlinked), template/base rules, query/header constraints, specificity | 4 |
| Response choice: default 2xx/media/`Accept`, `Prefer code/example/dynamic`, schema generation, 404/405 problem bodies | 3 |
| Delay + error rate (seeded, problem body, traffic source) | 2 |
| Lifecycle: start/stop/list, port 4010/0/in-use, loopback default + `allow_network` gate + warning, stop on workspace close/quit | 4 |
| Reload on `spec://changed`/app save/example edit; broken spec keeps the old table | 2 |
| Traffic events + ring + masked query | 1 |
| Saved mocks in settings (scope, CRUD, no format bump) | 2 |
| CLI `sendrook mock` (sources, flags, JSON lines, exit codes, i18n) | 4 |
| IPC (commands, events, capability) + demo E2E (spec → mock → collection request via `sendrook_http`) | 2 |
| **Engine/CLI/IPC subtotal** | **≈ 24** (UI ≈ 6–8 more → phase ≈ 30–32, under the ~40 cap: **no split**) |

Tasks (each owns its files; `lib.rs`/`mod` lines go to the task that creates the module):
- **T1 model**: `crates/model/src/mock.rs` (`MockSource`, `MockDef`, `SavedMock`, `MockInfo`, `MockHit`, `MockHitSource`, `MockEvent`, `LocalServers`) + `user.rs` fields + `lib.rs` export. specta derive.
- **T2 codes**: `crates/engine/src/error.rs` (`mock.*` variants), `WARNING_CODES`, `locales/{en,vi}/errors.ftl`, `i18n_codes` test.
- **T3 import**: `crates/import/src/openapi.rs` `Resolver::examples` + its test.
- **T4 pure router** (red-first): `crates/spec/src/mock.rs`, `mock/route.rs`, `mock/prefer.rs`, `mock/tests.rs`, plus the `mod mock` line in `crates/spec/src/lib.rs`; pub `request_template` in `sync.rs` (narrow edit). Depends on T1, T3.
- **T5 shared matcher**: `crates/engine/src/assertions/openapi.rs` uses `sendrook_spec::mock::route`. Depends on T4.
- **T6 engine server**: `crates/engine/src/mock.rs` (`MockState`, `Engine::mock_*`, `subscribe_mocks`), `mock/serve.rs` (hyper loop, sleep, injection), `mock/source.rs` (spec + linked examples + body caps), `mock/reload.rs`, the `Cargo.toml` features, a field in `lib.rs`, and the one-line notify in `spec.rs` `spec_save`. Tests `crates/engine/tests/mock.rs` send through `sendrook_http` (AR-101). Depends on T1, T2, T4.
- **T7 saved mocks**: `crates/engine/src/saved.rs` (`Scoped for SavedMock`, CRUD) + `tests/saved_mocks.rs`. Depends on T1.
- **T8 CLI**: `crates/cli/src/mock.rs`, `main.rs` (`Command::Mock`, help), `locales/{en,vi}/cli.ftl`, `crates/engine/src/report/mock.rs` (+ `mod` line in `report.rs`), `crates/cli/tests/mock_cli.rs`. Depends on T6.
- **T9 IPC**: `app/src-tauri/src/commands/mock.rs` (`mock_start/stop/list/traffic`, `mock_server_list/save/delete`), `commands/mod.rs`, `lib.rs` (register, `stop_all` on close/quit), `build.rs`, `capabilities/apidesign.json`, `windows.rs` (`forward_mock_events`), `tests/run_ipc/mock_ipc.rs`, regenerated bindings. Depends on T6, T7.
- **T10 acceptance + gate**: `crates/engine/tests/acceptance_m5a/m9b.rs` (+ `mod m9b`), CLI acceptance `m9b::`, gate steps file.

## 7. Risks

1. **Lifetime leak:** a mock task holding an `Engine` share keeps the session and watcher alive after the workspace closes, and the port stays bound. Test it: drop every `Arc<Engine>` → connecting to the port is refused.
2. **Reload blind spot:** the engine's own `spec_save` is filtered out of `spec_events` (`spec_seen`), so without the explicit notify the app's edits never reach the mock. CLI `open_run_path` has no watcher.
3. **Tauri event flake** (KNOWLEDGE 2026-12-15, `listen_with_id` pending queue): IPC tests of `mock://traffic` must assert through the engine ring (`mock_traffic`) or follow the existing fix, not race a Rust-side `listen`.
4. **Port 4010 taken** on dev/CI machines: tests always use port 0; only one test pins `port_in_use` by binding first.
5. **Scope creep** toward Prism (request validation/422, callbacks, faker data, CORS, TLS). CORS preflight for browser callers is NEEDS-CONFIRM (cheap: answer `OPTIONS` with `Access-Control-Allow-*`).
6. **Matcher extraction (T5)** touches assertion code shared with M4: run `--test assertions*` and the openapi row tests in its verify.
7. **Red-first on T6** is a large engine task: give the red spec the whole contract (KNOWLEDGE `validated:` M9A T8/T10 auditor loop).

NEEDS-CONFIRM: base-path stripping both ways, per-example match block, `Prefer: delay`, CLI exit 130 vs 0 on Ctrl-C, whether the CLI ignores `allow_network`, CORS, TLS mocks.

## Bổ sung bản đồ

- `docs/knowledge/modules/http.md`: say that the HTTP/1.1 client is hand-written over `httparse` and that hyper is used only for h2 (`h2.rs`). hyper's `server`/`http1` features are **dev-only** in `sendrook-engine` and `sendrook-http` today; `httpdate` is outside the shipped graph.
- `engine.md` Module map: the `oauth2.rs` `loopback` listener is the product's only bound socket today (`127.0.0.1`, port 0, std → tokio listener). This is the precedent for mock bind and port errors.
- `engine.md` Traps: `open_run_path` (CLI `run`/`load`) opens a `Session` with **no watcher**; only `open_workspace` starts one.
- `engine.md` Traps: `spec_seen` hides the engine's own spec saves from `spec_events`; any consumer besides the window (mock) must be notified on save.
- `engine.md` Traps: `Engine` has no `Drop`; anything spawned with `Engine::share()` keeps the session (and watcher) alive.
- `spec.md`: the private `sync::url_operation` strips only a literal `{{baseUrl}}` (no absolute URLs, no other `{{var}}` prefix).
- `import.md`: `Resolver::example` returns only the **first** named example (`media_example`); there is no API for an example by name.
- `model.md`: `UserSettings` keeps unknown keys (`#[serde(flatten)] extra`), so new saved lists there need no format bump. `Example` stores no request of its own (matching must use the parent request).
- `cli.md`: exit-code table has no server-style command; `load::parse_error_rate` is reusable for `--error-rate`.
- Design: `ApiDesign.dc.html` mock bar = a switch per spec (aria-label = spec file name), URL `http://127.0.0.1:4010`, summary "from spec + N saved examples", Latency ms (default 120), Error rate % (default 5); traffic sources "example “…”", "injected error", "generated from schema".
