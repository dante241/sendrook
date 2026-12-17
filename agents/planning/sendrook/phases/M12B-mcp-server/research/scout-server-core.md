# Scout: MCP server core (M12B, UC61)

**Inputs:** `ARCHITECTURE.md` (AR-01/03/06/07/08/80/82/83/132, crate table), `.omp/rules/{architecture-index,rust-feature-crates,rust-protocol-crates,rust-composition-root}.md`, skill `sendrook-architecture`, `docs/knowledge/modules/mcp.md`, `flows/workspace-trust.md`, and the prior work in `M12-ai/research/{discuss.md §M12B outline, scout-mcp-server.md}`. All of it was re-checked against the code at HEAD.

**Method note:** no shell, so the codegraph CLI wasn't available; I used `read`/`grep` on the lines I had located. No builds or tests were run.

## 1. Findings

### 1.1 `sendrook-mcp` (L3, the M7B client): what a server can reuse

Deps (`crates/mcp/Cargo.toml`): `sendrook-model`, `sendrook-http`, `serde_json`, `tokio` with `["process","io-util"]` (pinned by `codes_m4c/m7b.rs` `ac25_e`), `tokio-util`. The `fixture` feature is pinned to `[]`.

| Item | Reuse for the server |
|---|---|
| `client::{MODERN_VERSION="2026-07-28", LEGACY_VERSION, LEGACY_ACCEPTED, PROBE_TIMEOUT, LIST_CAP}` (pub) | Yes: the server advertises `supportedVersions:[MODERN_VERSION]` and answers legacy `initialize` with a version from the accepted list. |
| `VERSION_KEY` / `CLIENT_INFO_KEY` / `CAPABILITIES_KEY` (private consts, `client.rs`) | Make them `pub(crate)` and share them with `server`. The server reads `clientInfo.name` from them for "Connected: <name>". |
| `transport::MAX_MESSAGE_BYTES` (16 MiB, pub) | Yes: the size cap on what the server accepts. |
| `stdio::read_line` (private, `stdio.rs:73`, capped `AsyncBufRead`) | Yes: make it `pub(crate)` for the server's stdio loop. |
| `Transport` / `Incoming`, `StdioTransport`, `split_command` | No: client-shaped. |
| `http::HttpTransport::new(ResolvedRequest, SendOptions)` | Yes, **for the CLI bridge upstream**: it POSTs, keeps `Mcp-Session-Id` and reads JSON or SSE answers. |
| `client::Client::connect` | Yes in tests: our own client against our own server, both eras, end to end. |
| `error::McpError` + `code()` / `args()` | It's the client's error type. Server errors become new `EngineError` variants (rule `rust-feature-crates`). |
| `fixture.rs` `answer()` | Reference only: it already writes the server side of both handshakes, the legacy `Sessions` (400/404/DELETE→204) and `-32601`. |
| `sendrook_http::sse::Parser` (`crates/http/src/sse.rs`) | A parser only, with no SSE writer. A server can answer `application/json` on every POST and return 405 to GET, so it needs no SSE. |

**Can `server` stay in L3?** Yes, if it is transport-free:
- `server::Dispatcher<T: Tools>::handle(msg: Value, session: &mut SessionCtx) -> Option<Value>`.
- A stdio loop over generic `AsyncBufRead`/`AsyncWrite`. tokio `io-util` is already there; `io-std` is only needed where real stdin is used, which is in L5.
- An HTTP answer function that is pure over bytes: `answer(HttpIn{method, headers, body}) -> HttpOut{status, headers, body}`.
- It adds no `sendrook-*` edge, so `allowed()` for mcp stays `{model, http}`.
- Rule `rust-protocol-crates` lets grpc/mcp keep `thiserror` until they move behind `Protocol`, so a server module there is consistent with the rule.

### 1.2 Placement: a new L5 crate `sendrook-mcp-server`

- `ARCHITECTURE.md` AR-01 already reserves an L5 slot "`mcp-server` (là chỗ dành sẵn, chưa có crate)", i.e. "reserved, no crate yet". The old outline's engine module `mcp_server/` is no longer allowed: rule `rust-feature-crates` and test `ac02_a_feature_modules_left_the_engine` keep features out of the engine.
- **Deps:** `sendrook-engine`, `sendrook-model`, `sendrook-mcp` (L3 → server + HttpTransport), `sendrook-http` (SendOptions for the bridge). Third-party: `hyper` `["server","http1"]`, `hyper-util` `["server","tokio"]`, `http-body-util`, `bytes`, `tokio` (+ `io-std`), `serde_json`.
- **Pieces that sit in another L5 crate** (L5→L5 is forbidden):
  - `sendrook_ai::context::mask_leaks` (`crates/ai/src/context.rs:84`, `pub(crate)`) with `CONTEXT_PATTERNS` and the `LEAKS` `LazyLock<Vec<(Regex,&str)>>` (read-only, so AR-07 allows it). It is built only from engine items: `sendrook_engine::leaks::PATTERNS` and `console_redact::MASK`.
    - **Move it down** to `crates/engine/src/leaks.rs` as `pub fn mask_text(text:&str)->(String,u32)` together with `CONTEXT_PATTERNS`.
    - The ai crate then calls `sendrook_engine::leaks::mask_text`. Clean cutover, no shim.
  - `sendrook_mock::serve::{bind, run}` (`crates/mock/src/serve.rs`, `pub(crate)`). The mock-specific parts (`answer`, the CORS `*`, the body drop, `MockPortInUse`) must not be reused.
    - **Option A (recommended): copy** about 40 lines into `mcp-server/src/listen.rs`: `bind` to `Ipv4Addr::LOCALHOST`, mapped to `McpServerPortInUse`/`BindFailed`; `run` with `http1::Builder` + `TokioTimer` + a 30 s `header_read_timeout` + a stop `CancellationToken`.
    - **Option B:** move a generic `bind_loopback(port)->io::Result<TcpListener>` + `serve(listener, stop, service)` down to `sendrook-http`. Then mock and mcp-server share it, but L2 http gains the hyper `server` feature and the mock crate gets edited (more risk, and the pins change differently).

### 1.3 Engine APIs for the tools (public status at HEAD)

| Need | API | Status / gap |
|---|---|---|
| Open a workspace by path | `Engine::open_workspace(&Path)->WorkspaceSnapshot` (`lib.rs:624`); app: `WorkspaceRegistry::open(root)->(Arc<Engine>, Option<Snapshot>)` (`sessions.rs:32`), pattern `app/src-tauri/src/monitors.rs::engine_of` | pub |
| Tree | `Engine::tree()->WorkspaceTree{root,name,read_only,nodes:Vec<TreeNode{id,kind,name,method,url,request_kind,children}>}` (`ops.rs:592`) | pub. `url` is the raw template and may contain a typed credential: pass it through `console_redact::url(url,&mut Secrets)` (pub). |
| Environments | `Engine::environments()` (`config.rs:337`) | pub. Expose names and ids only. |
| Read a request (masked) | `Engine::request(id)->RequestDraft` (`drafts.rs:59`, literal values) + `history_mask::mask_template(&mut Request)` (pub) + `mask_text` (after the move). This is the same recipe as `ai::context::write_request`. Or `export_snippet_unresolved(id, SnippetLang::Curl)` (`export.rs:38`, sensitive headers/query → `***`, tokens kept). | pub. Containers → `export.not_a_request`; WS/gRPC/MCP/SIO/MQTT → `export.kind_unsupported`. |
| Masked request shown in the permission prompt | `export_snippet(id, lang, EnvironmentSelection)` (`export.rs:21`), which builds `SendContext{environment, ..Default}` | pub. It does **not** take a full `SendContext`. If `send_request` takes only `{workspace, id, environment}`, the preview matches the send exactly. `preview(id,&ctx)` (`send.rs:1521`) and `export_mask` (`export.rs:125`) are `pub(crate)`. |
| Send → JSON | `send_json(id, ctx, cancel)->Value` (`send_doc.rs:82`): `redact_exchange` on `sent` and the headers, URL/warnings/logs/tests scrubbed. `send_error_json(Option<(Id,&str)>, &Diagnostic)` (pub). | pub, but the **response body is not scrubbed or capped** (`body_json`). The fix needs a new engine function: `Ran.secrets` and `history_mask::response_body(prefix,&Secrets,max)` (`history_mask.rs:292`) are `pub(crate)`. |
| Trust | `trusted_roots(&[String])->Vec<bool>` (pub, `trust.rs:86`); `workspace_trust()->WorkspaceTrust{state,..}` (pub); `gate` / `command_gate` / `state_of` are private or `pub(crate)` | No public "Trusted only" check. `command_gate` passes `UntrustedScripts::Run` (CLI `--trust`), so it can't be used here. |
| Blocking helpers | `Engine::blocking`, `runtime_handle()`, `*_blocking` wrappers that refuse to run inside a runtime | pub. The CLI has no tokio; it uses its own `block_on` (`main.rs:364`). |

### 1.4 Token and settings

- **Key helper:** `sendrook_storage::secret_key(ws, &SecretScope, key)` (`storage/src/secrets.rs:126`). `SecretScope` is in `model/src/auth.rs:329`: `Globals | Environment | Collection | Folder | ClientCert{host} | Proxy{host} | Ai{provider}`. Add `McpServer` → `"sendrook/app/mcp_server/token"`. Every exhaustive `match` must then be updated: `engine/src/{import.rs:585, leaks.rs:469}`, `storage secret_key`, and the specta bindings.
- **Problem:** stores are per root. `SecretStores::for_root(root)` → `PlatformSecretStores` = `FallbackStore(keychain, <root>/.sendrook/secrets.age)`. The AI key uses the open workspace's store (`Engine::ai_api_key`, `lib.rs:767`). The MCP server runs with **no workspace**, so it needs a machine store.
- **Proposal:** the composition roots inject `Arc<dyn SecretStore>` = `sendrook_platform::secrets::keychain()` (`platform/src/secrets.rs:260`).
  - App: a new field `AppOptions.app_secrets`, `MemoryStore` in app tests. `ac02_h` requires that only the roots build stores.
  - CLI: `keychain()`, or `UnavailableStore` when `SENDROOK_SECRET_STORE=none`.
  - No keychain → `mcp_server.token_unavailable`: the server can't be enabled, and the bridge falls back.
- **Settings:** add `UserSettings.mcp_server: McpServerSettings { enabled: bool (false), port: u16 (7731), #[serde(flatten)] extra }` with `skip_serializing_if = is_default`, following `AiSettings` (`model/src/ai.rs:103`) and `MOCK_DEFAULT_PORT` (`model/src/mock.rs:8`). The token never goes in `settings.json`.

### 1.5 CLI `sendrook mcp [path]`

- **Structure:** clap `enum Command` (`crates/cli/src/main.rs:44`), dispatched in `main` (`:139`); long-running commands return an `ExitCode` (`Command::Mock(args) => return mock::mock(&t,args)`). Helpers: `cli_engine()` (`:583`), `secret_options()` (`:755`, `stores_for_mode` + `protocols::registry()`), `settings_path()` (`:543`, `SENDROOK_DATA_DIR` or the default data dir), `cancel_on_ctrlc()` (`:573`). The root is found by walking ancestors to `sendrook.yaml` (`mock.rs::prepare`). The CLI depends on no tokio (comment in `mock.rs`).
- **Add:** `crates/cli/src/mcp.rs` with `McpArgs { path: Option<PathBuf>, --env }`. The edge `sendrook-cli → sendrook-mcp-server` goes in `allowed()` and the 3 other tables.
- **Bridge:** `sendrook_mcp_server::bridge_blocking(port, token, stdin, stdout, cancel)`.
  - Port from `UserSettings.mcp_server.port`, read through the engine's `user_settings()`; token from the injected keychain store.
  - Each stdin line is forwarded through `HttpTransport` (base `ResolvedRequest` `POST http://127.0.0.1:<port>/mcp` + `Authorization: Bearer`). Each `Incoming::Message.raw` is written to stdout as one line.
  - Stdout carries JSON-RPC only; human text goes to stderr through `cli.ftl` (`no_hardcoded.rs` print guard).
- **Fallback** (connection refused, or 401 meaning a stale token):
  - Requires `path` (or the cwd root) to be trusted: `Engine::trusted_roots`, then `open_workspace` + `trusted_gate`; otherwise exit 2 with `workspace.trust_required`.
  - Serves the same `Tools` in-process with read-only tools only. `send_request` → `isError`, `mcp_server.permission_unavailable`. No client elicitation (a host may auto-accept).

### 1.6 Cancellation, timeouts, limits, errors, layering pins

- **Cancel:** `notifications/cancelled {requestId}` → the dispatcher keeps `HashMap<RequestId, CancellationToken>` per session. The token goes to `send_json(..., cancel)` (AR-34 → `"cancelled": true`) and to the pending permission prompt (it closes, answer Deny). An HTTP client that disconnects drops the hyper service future: wrap the call in a drop guard that cancels.
- **Timeouts:** permission 60 s → `mcp_server.permission_timeout`. Header read 30 s (copied from mock). Sends follow the request's own timeout settings. The engine's MCP client `DEFAULT_TIMEOUT` is 60 s (`engine/src/mcp.rs:47`), so test clients need a longer timeout than the permission wait.
- **Limits:** request body ≤ `MAX_MESSAGE_BYTES` (413). One pending permission prompt per app (a second one → `mcp_server.busy`, as with `ai.busy`). Response body cap 1 MiB with `truncated: true`. `tools/list` is one page.
- **JSON-RPC errors:** -32700 parse, -32600 invalid request, -32601 method, -32602 params, -32022 modern request without the `_meta` version (same as `files-mcp.mjs`). Tool failures return `result {isError:true, content:[text], structuredContent: Diagnostic{code,args,message}}`. HTTP: 401 no/bad token, 403 foreign `Origin`, 405 GET, 404 expired legacy session.
- **Error codes:** new `EngineError::McpServer*` variants. `code()` → `mcp_server.{port_in_use,bind_failed,token_unavailable,untrusted,permission_denied,permission_timeout,permission_unavailable,busy,...}` (`error.rs:1013`). Add them to `ERROR_CODES` (`error.rs:540`) and to `locales/{en,vi}/errors.ftl`. `crates/engine/tests/i18n_codes.rs::every_error_code_has_a_key_in_en_and_vi` checks this automatically; a `M12B_CODES` list test is optional.
- **Pins a new crate must update in one commit:**
  1. `crates/engine/tests/layering.rs::allowed()`: new row, plus `sendrook-mcp-server` in the cli and app sets.
  2. `layering/arch.rs::LAYERS` `("sendrook-mcp-server","L5")`, and **remove** `assert!(!layers.contains_key("sendrook-mcp-server"))` (line 229).
  3. The `ARCHITECTURE.md` crate table, AR-01 text (drop "chưa có crate", i.e. "no crate yet") and the §1 diagram.
  4. `acceptance_m1/layering.rs::ac23_a_layering_matrix`: new row, plus the cli and app sets.
  5. `layering.rs::only_the_mock_has_a_normal_hyper_dependency_with_server` and `layering/m12r.rs::ac02_c_only_mock_and_test_support_run_a_hyper_server`: add `sendrook-mcp-server` (option A).
  6. `crates/model/tests/m2_model.rs`: a new `M12B_RUST_DEPS: ["sendrook-mcp-server"]` const chained into `ac30_d_new_rust_deps_are_exactly...` (root `[workspace.dependencies]` gains `sendrook-mcp-server = { path = "crates/mcp-server", version = "0.1.0" }`).
  7. `.omp/rules/architecture-index.md`: L5 row glob `crates/mcp-server/**`; `.omp/rules/rust-feature-crates.md` description and scope.
  8. `docs/knowledge/modules/mcp-server.md` + INDEX.

## 2. Proposed shape

1. **Engine (L4), small public additions:**
   - `Engine::trusted_gate() -> Result<(), EngineError>`: `state_of == Trusted` only, else `workspace.trust_required` (or `mcp_server.untrusted`). It ignores `UntrustedScripts`.
   - `Engine::send_json_masked(id, ctx, cancel, body_cap) -> Value` (or a `body: BodyPolicy` arg on `send_json`): the body goes through `history_mask::response_body` with `Secrets::of(&ran.secrets)`, then `leaks::mask_text`, with a `truncated` flag.
   - `leaks::mask_text` (moved from ai).
   - Optionally `Engine::request_masked(id) -> Request` (`mask_template` + text-leak pass), so ai and mcp-server share one masked-read path.
2. **`sendrook_mcp::server` (L3, transport-free):**
   - `trait Tools: Send + Sync { fn list(&self) -> Vec<ToolDef>; fn call(&self, name, args: Value, cx: CallCx{client, cancel}) -> impl Future<Output=ToolResult> + Send }`.
   - A `Dispatcher` with the modern `server/discover` + `_meta` and legacy `initialize`/`notifications/initialized`/sessions/DELETE.
   - `answer_http(HttpIn)->HttpOut` and `serve_lines(reader, writer, &Dispatcher, cancel)`.
3. **`sendrook-mcp-server` (L5):**
   - `Toolbox` (implements `Tools`): `list_workspaces` (app only), `list_collections`/`list_requests`, `get_request`, `list_environments`, `send_request`. Annotations: `readOnlyHint` on the read tools; `destructiveHint` + `openWorldHint` on send.
   - `trait PermissionAsker` (declared **here**, AR-06): `ask(PermissionAsk{client, workspace, request_name, snippet}) -> Decision`. The app implements it with an Alert; the CLI fallback refuses.
   - `McpServer` service: start/stop/status, activity ring + `broadcast`, `Drop` stops everything (the `Mocks` pattern).
   - Listener: loopback bind, `Origin` must be absent or a loopback origin, `Bearer` compared in constant time.
   - `bridge_blocking` / `serve_stdio_blocking` for the CLI.
4. **App (L6b):**
   - `AppState.mcp_server: Arc<McpServer>`, started in `setup` when `settings.mcp_server.enabled`, stopped in `on_exit`.
   - Commands `mcp_server_{status,set,token_reset,activity,permission_answer}`.
   - The `PermissionAsker` impl emits `mcp_server://ask` to the focused main window.
5. **M12C contract:** `sendrook-ai` can't reach `sendrook-mcp-server`. Options:
   - (a) `ai` depends on `sendrook-mcp` (L5→L3, allowed) and the app passes `Arc<dyn Tools>` (the Toolbox) into `AiService`. One more `allowed()` edge for ai.
   - (b) Declare the tool port in `sendrook-ai` and have the app bridge it.
   - Decide in M12B so that `Tools` takes no transport types.

## 3. Risks
- **Unsaved drafts get sent:** `send_json`/`request` use the live draft (`current(&s,id)`), and `WorkspaceRegistry::open` returns the engine the window already has open. So unsaved tab edits are what gets sent and read. Decide whether that is acceptable, and say so in the permission prompt.
- **No keychain, no token:** on machines without an OS keychain there's nowhere to keep a token (AR-80 has no machine-level age file). This needs a NEEDS-CONFIRM. Default: the server can't be enabled.
- **Bridge protocol header:** a modern-era client sends `_meta` per request, but `HttpTransport` adds `MCP-Protocol-Version` only after `set_protocol`. The server must not require the header when `_meta` carries the version, or the bridge must parse the handshake answer.
- **Existing pins:** five tests/pins written in M12R (two hyper-server pins, the `arch.rs:229` assertion, the m1 matrix, the m2 dep set) fail until they are updated in the same commit.
- **Old outline:** its "reuse `mock/serve.rs`" and "`ai/context.rs` masking" now cross L5↔L5. Move first (mask) or copy (listener).
- **Flaky test:** `m7b::mcp_eras::ac13_j` is timing-flaky under full load (KNOWLEDGE, M12A TZ). Don't mistake it for a regression caused by mcp changes.
- **AR-01 text:** changing it from "reserved" to an actual crate may need a Key Decision line in `PROJECT.md`. Strictly speaking it fills a reserved slot rather than changing a rule.

## 4. Rough ACs (testable)
1. Our own `Client::connect` reaches the server over HTTP in the modern era (`server/discover`) and with a legacy-only client (`initialize`, version from `LEGACY_ACCEPTED`).
2. Stdio: every stdout line is one JSON-RPC object; logs go to stderr.
3. Malformed JSON → -32700; unknown method → -32601; bad tool args → -32602.
4. The listener binds `127.0.0.1` only; a busy port → `mcp_server.port_in_use`.
5. No or wrong bearer → 401; `Origin: http://evil.example` → 403; a loopback or absent Origin is accepted; the reply has no `Access-Control-Allow-Origin: *`.
6. The token lives under the key `sendrook/app/mcp_server/token` in the injected store; `token_reset` replaces it; `settings.json` never contains it.
7. Settings `mcp_server {enabled:false, port:7731}` by default; the settings file round-trips the field.
8. An untrusted workspace is refused for every tool, even when the CLI is run with `--trust`.
9. Revoking trust while the server runs takes effect at the next call.
10. `get_request` output contains no planted secret (env secret, `Authorization`, `?api_key=`, a JWT in the body, a PEM key).
11. `send_request`: with no answer, nothing reaches the fixture server before Allow; Deny → `isError` `mcp_server.permission_denied` with no request sent; 60 s with no answer → `permission_timeout`.
12. `notifications/cancelled` during a permission prompt or a send → the prompt closes and the send is cancelled.
13. Allow → a `sendrook.send/1` document where headers **and body** are masked, the body is capped at 1 MiB with `truncated`, and the prompt shows the `export_snippet` of the same environment.
14. `sendrook mcp` with the app running forwards both eras through the bridge; with the app down it serves the read tools for a trusted root, and a send → `mcp_server.permission_unavailable`; an untrusted path → exit 2.
15. Every `mcp_server.*` code has en and vi keys; layering tests pass with the new crate.

## Bổ sung bản đồ

**Entry points**
- `sendrook_mcp::client::{MODERN_VERSION, LEGACY_*}`
- `sendrook_mcp::http::HttpTransport::new`
- `sendrook_mcp::transport::MAX_MESSAGE_BYTES`
- `stdio::read_line` (private)
- `sendrook_mock::serve::{bind, run}` (template)
- `Engine::{open_workspace, tree, environments, request, export_snippet, send_json, trusted_roots}`
- `WorkspaceRegistry::open`
- `history_mask::{mask_template (pub), response_body (pub(crate))}`
- `console_redact::{Secrets, url, MASK}`
- `leaks::PATTERNS`
- `ai::context::mask_leaks` (to move)
- `storage::secret_key`
- `platform::secrets::keychain`
- CLI `Command`, `cli_engine`, `settings_path`, `cancel_on_ctrlc`, `block_on`
- App `app_state`, `AppOptions`, `AppState`, `.setup`, `on_exit`, `monitors::engine_of`

**To do X, change A → B → C**
- **New tool:** `ToolDef` + JSON Schema in `mcp-server/tools.rs` → mask through `request_masked` / `export_snippet` / `send_json_masked` → a new failure is an `EngineError::McpServer*` variant + `code()` → `ERROR_CODES` → `errors.ftl` en/vi → a lib test through `Client` against `answer_http`.
- **New crate edge:** `allowed()` → `LAYERS` → ARCHITECTURE table → `acceptance_m1` matrix → (crate added) `m2_model` const → architecture-index glob + rule scope.
- **Machine-level secret:** `SecretScope` variant (model) → `secret_key` arm (storage) → exhaustive matches (`engine/src/import.rs`, `leaks.rs`) → inject the store from the roots (`AppOptions`, CLI) → AR-80 text.

**Traps**
- `command_gate` lets `UntrustedScripts::Run` through; MCP needs a gate that checks `Trusted` only.
- `send_json` does not scrub the response body (`body_json`).
- `TreeNode.url` and `RequestDraft` hold literal values.
- Don't copy the mock's CORS `*`.
- The CLI has no tokio and must not print literal text to stdout.
- `SharedOptions` has no `Default`: any new field needs a value in `SharedOptions::new`.
- `PlatformSecretStores` is per root, so it's the wrong store for an app-wide token.
- The two hyper-server pins and `arch.rs:229` were deliberately written to fail when this crate appears.
