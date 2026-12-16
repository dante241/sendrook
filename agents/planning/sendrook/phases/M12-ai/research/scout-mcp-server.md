I couldn't write `agents/planning/sendrook/phases/M12-ai/research/scout-mcp-server.md`: this session has no file-write tool and no shell. For the same reason I couldn't run the `codegraph` CLI that R10 asks for, so I used `mcp__codegraph_explore` plus targeted reads instead. The full report is below for you to save at that path.

**Summary**
- **Reuse from `sendrook-mcp`:** about 30% carries over to a server. The useful parts are the line framing (`read_line`), the size cap `MAX_MESSAGE_BYTES`, the protocol-version constants, the `McpError` codes and the test fixture (`fixture.rs` already answers both handshakes). `Client`, `Transport`, `StdioTransport`, `HttpTransport` and `split_command` are client-only.
- **Where the server code goes:** the layering rule (AR-03) lets the CLI and the app depend only on the engine and the model. So the tool logic has to live in the engine (new module `mcp_server.rs`). A small transport-free JSON-RPC part (`sendrook_mcp::server`) can sit in `sendrook-mcp`.
- **How it runs:** both, as the mockup suggests. The app hosts Streamable HTTP on `127.0.0.1:7731`, with a bearer token kept in the keychain and an `Origin` check. `sendrook mcp` speaks stdio and forwards to the running app when it can. Without the app it falls back to asking through the client (MCP elicitation, or the new protocol era's `input_required`), and refuses a send when neither is available.
- **Trust:** the server serves only trusted workspaces (AR-132). `--trust` must not get around this.
- **Asking before a send:** the request shown for approval and the read tools use `export_snippet`, so credentials show as `***`. Send results come from `send_json`.
- **Leak in `send_json`:** it does not scrub secrets from the response body. The MCP path must scrub and cap the body itself.
- **Reusable local listener:** the mock server's `mock/serve.rs` (`127.0.0.1`, hyper http1, header-read timeout, stop token). Its `Access-Control-Allow-Origin: *` must not be copied.
- **AC estimate for UC61 alone:** about 24–30. With UC57 that is above the ~40-AC phase cap, so I'd split it into M12A (AI assistant) and M12B (MCP server).

---

# Scout — MCP server (UC61) for M12-ai

Inputs: `docs/knowledge/INDEX.md`, `modules/{mcp,mock,cli,engine,app}.md`, `flows/workspace-trust.md`; REQUIREMENTS UC61; ARCHITECTURE AR-01/03/72/80/82/83/86/131/132; M7B `research/discuss.md` D29; ROADMAP contract "M7B → M12"; mockup `docs/design/sendrook-ui/source/Assistant.dc.html`. Code checked: `crates/mcp/src/*`, `crates/engine/src/{trust.rs,report.rs,send.rs,export.rs,drafts.rs,ops.rs,mock/serve.rs}`, `crates/engine/tests/layering.rs`, `crates/model/src/{tree.rs,vars.rs,user.rs}`.

**Method note:** there was no shell, so the `codegraph` CLI (R10) couldn't be run; `mcp__codegraph_explore` and line-range reads were used instead. The knowledge-map file `workspace.md` was not read; only `user.rs` field names were checked.

## 1. What the requirement and rules say
- **UC61:** Sendrook acts as a local MCP server for AI assistants. It lists collections, reads requests and sends requests in a trusted workspace. It listens locally only and asks permission before sending.
- **AR-132:** local servers (mock, MCP server) bind only to `127.0.0.1` by default. Opening one to the network needs an explicit Settings switch and a warning. The MCP server serves only trusted workspaces (AR-82) and asks permission before **every** real request.
- **AR-03 / `layering.rs` `allowed()`:** `sendrook-cli` and `sendrook-app` may depend on `{engine, model}` only. `sendrook-mcp` may depend on `{model, http}` only, and only the engine uses it.
- **AR-72:** no secret values or bodies in logs. **AR-80:** a machine-wide secret goes in the keychain under `sendrook/app/...`. **AR-83:** masking with `***`.
- **ROADMAP contract "M7B → M12":** `sendrook-mcp` (JSON-RPC framing, stdio / Streamable HTTP transports) is to be reused for the server.
- **M7B D29:** two protocol eras. The modern era is `2026-07-28`: `server/discover`, a `_meta` with `io.modelcontextprotocol/protocolVersion|clientInfo|clientCapabilities` on every request, and the HTTP headers `MCP-Protocol-Version`, `Mcp-Method`, `Mcp-Name`. The legacy era is `2025-11-25`: `initialize` → `notifications/initialized`, `Mcp-Session-Id`, DELETE to close; it also accepts `2025-06-18`, `2025-03-26` and `2024-11-05`. The client shows MRTR `resultType: "input_required"` but never answers it.
- **Mockup (Assistant.dc.html):** a settings box with "MCP server — `127.0.0.1:7731` · trusted workspaces only" and an on/off switch, plus "Connected: Claude Desktop — Asks you before it sends any request" and an `Activity…` button. This points to a server hosted by the app, with the connected client's name taken from `clientInfo`.

## 2. `sendrook-mcp` (M7B): what a server can reuse

| Piece | File | Reusable for a server? |
|---|---|---|
| `MAX_MESSAGE_BYTES` (16 MiB) | `transport.rs` | **Yes.** Same cap on incoming messages. |
| `Transport` trait, `Incoming` | `transport.rs` | **No.** Client-shaped: `send` + `set_protocol` + `close`, where `Incoming::Closed` means the server process exited. A server needs the reverse direction: read a message from the client, write the answer. |
| `stdio::read_line` (private) | `stdio.rs` | **Yes, once made `pub(crate)`/shared.** Reads a capped line without holding an over-long line in memory. The server's stdin loop needs exactly this. Making it public means a small API change in the crate. |
| `StdioTransport` | `stdio.rs` | **No.** Wraps `tokio::process::Child*` pipes; the server runs on its own stdin/stdout. |
| `split_command` | `stdio.rs` | No; client only. |
| `HttpTransport` (Streamable HTTP client over `sendrook-http`) | `http.rs` | **No** for serving. Header names and logic are worth copying: `Mcp-Session-Id`, `MCP-Protocol-Version`, `Accept: application/json, text/event-stream`. |
| `client::{MODERN_VERSION, LEGACY_VERSION, LEGACY_ACCEPTED}` | `client.rs` | **Yes.** The server advertises `supportedVersions: [MODERN_VERSION]` and answers `initialize` with the client's version when it is in `LEGACY_ACCEPTED`, else `LEGACY_VERSION`. The `_meta` key strings (`VERSION_KEY` …) are private `const`s; make them `pub`. |
| `Client` (handshake, list, call, `LogLine`, read/write loops) | `client.rs` | **No** in production. **Yes in tests:** `Client::connect` pointed at our own server gives a real end-to-end test of both eras. |
| `entry()` / `prompt_schema()` (JSON → `McpEntry`) | `client.rs` | No; this is the parsing side. |
| `McpError` + `code()` | `error.rs` | Partly. `mcp.version_unsupported`, `mcp.arguments_invalid` and `mcp.timeout` fit. Server problems need new `mcp_server.*` codes. |
| `fixture.rs` `answer()` | `fixture.rs` | **Yes, as a reference.** It already writes the server side of both handshakes, for example `server/discover → {supportedVersions:[MODERN_VERSION], serverInfo, capabilities:{tools:{},resources:{},prompts:{}}}` and `initialize → {protocolVersion, serverInfo, capabilities}`, plus `-32601` and legacy session handling (`Sessions { issued, current, expired }`, 400 for a missing or wrong `Mcp-Session-Id`, 404 for an expired one, DELETE → 204). `files-mcp.mjs` returns modern errors such as `-32022` when the `_meta` version is missing. |

**Framing facts the server has to match**, from the client and the fixture:
- **stdio:** one JSON object per line on stdout. Stray stdout text is treated by the client as a diagnostic, so logs go to stderr only.
- **HTTP, legacy era:** the answer to `initialize` carries the `Mcp-Session-Id` header. Notifications and answers from the client get `202`. A `GET` may get `405`. DELETE ends the session with `204`.
- **HTTP, modern era:** stateless. Every request carries `_meta` and the `MCP-Protocol-Version` header. Our own client treats JSON-RPC errors and HTTP 400/404/405 as "fall back to legacy" (`PROBE_TIMEOUT` is 3 s), so a server that supports only legacy still works with it.
- **Answer form:** a plain `application/json` answer per POST is enough. The mock's `Full<Bytes>` reply type works, so no server-side SSE is needed unless progress notifications are wanted.
- **Server → client:** sending `ping` is optional. The modern-era permission round trip (§5, option C) uses `resultType: "input_required"` + `inputRequests: {confirm: {method: "elicitation/create"}}`, the same shape `files-mcp.mjs` produces.

**Proposed split:**
- `sendrook-mcp::server` (new module, still within the allowed `{model, http}` dependencies): the JSON-RPC dispatcher, handshake for both eras, error envelopes (`-32700` parse error, `-32600` invalid request, `-32601` method not found, `-32602` invalid params) and cursors for `tools/list`. It sits behind a `trait Tools { async fn list(); async fn call(name, args, cx) -> CallOutcome }` so it never sees the engine. Plus a stdio loop over generic `AsyncBufRead`/`AsyncWrite` and a Streamable HTTP `answer(request) -> response` that is pure over bytes.
- **Engine `mcp_server.rs` + `mcp_server/`:** implements `Tools` on top of the engine API, plus `serve` (bind), state, activity ring and events.

## 3. Where the server should live

| Option | How | Strengths | Weaknesses |
|---|---|---|---|
| **A. CLI `sendrook mcp` over stdio** | A new `Command::Mcp(McpArgs { path, --env })` runs an engine stdio loop (`Engine::mcp_serve_stdio_blocking(stdin, stdout, cancel)`, the same `*_blocking` style as `mock`). | Claude Desktop, Cursor and VS Code start stdio servers from a config entry, with no port and no token. Trust is read from `<data dir>/settings.json` (`SENDROOK_DATA_DIR`). | No GUI, so asking permission is hard (§5). One workspace per process. The CLI has no tokio of its own (engine runtime only). tokio's `io-std` feature is off in the root `Cargo.toml`, so use std stdin/stdout on threads or turn the feature on. The `no_hardcoded.rs` print guard means the CLI must not print JSON itself; the engine writes to the stream. |
| **B. App-hosted Streamable HTTP on `127.0.0.1`** | Settings switch, default port 7731 (from the mockup), bearer token. Started in the app's `setup` like `monitors::start`, lives on `AppState`, stopped in `on_exit`. | Permission can be a real GUI dialog. Serves every trusted workspace. Matches the mockup (`Connected: <clientInfo.name>`, `Activity…`). | Needs auth: token plus `Origin` check (the MCP Streamable HTTP rules: check `Origin`, bind to localhost, authenticate) to stop DNS rebinding and other local processes. Some clients (Claude Desktop) cannot reach HTTP servers without a bridge. Only runs while the app runs. |
| **C. Both (recommended)** | B is the main server. `sendrook mcp` is a stdio entry that (1) forwards to the app's HTTP server when it is running (reads port and token from settings and keychain), else (2) serves headless with read-only tools, and a send only with permission obtained through the client (§5 options C/D), else refuses. | One tool set (engine `Tools` impl) behind both transports. Works for every client type. | More ACs; needs a decision on the forwarding design. There is no CLI↔app IPC precedent today (no single-instance or local-socket code under `app/src-tauri`). |

## 4. Trust model
- **Where trust is stored:** `UserSettings.trusted_workspaces: Vec<TrustedWorkspace { id, root (canonical), trusted_unix_ms }>` (`model/src/user.rs`). Never read from workspace files. A copied or moved root is not trusted, because id and root must both match.
- **Engine checks:** `Engine::state_of(s)` gives `Trusted | Denied (this session only) | Unknown`. `Engine::gate(s, chain_blocks, UntrustedScripts)` covers scripts. `Engine::command_gate(s, mode)` (M7B) covers local MCP stdio commands and fails with `workspace.trust_required { census, origin, name }` unless trusted or mode is `Run`. `Engine::trusted_roots(&[String])` checks roots without opening them.
- **Rule for the MCP server (stricter than scripts):** serve only `TrustState::Trusted`. `UntrustedScripts::Run` (CLI `--trust`) must **not** open the server to an untrusted workspace. Add `Engine::trusted_gate(s)` (or `mcp_server_gate`) that ignores `mode`. Do not reuse `command_gate`, which lets `Run` through.
- **Effects on tools:**
  - `list_workspaces` (app) lists only `trusted_workspaces` entries whose canonical root still resolves.
  - Every other tool takes a `workspace` (id or root), checks trust, then opens the root through `WorkspaceRegistry::open(root)`, the same way monitors' `engine_of` does in `app/src-tauri/src/monitors.rs`.
  - `stdio` with one path refuses to start with `workspace.trust_required` (exit 2) when the path is not trusted.
  - Sends run with `UntrustedScripts::Run`, which is safe because the workspace is trusted. Revoking trust while serving must take effect at the next call: re-check per call, never cache.
- **Import drops trust** (`import_commit` → `untrust`): the server stops serving that workspace at the next call. Good.
- **Local MCP-command requests** (stdio `mcp:` transport) stay out of `send_request` for now (see §6).

## 5. Asking permission before each send

| # | Mechanism | Where | Verdict |
|---|---|---|---|
| A | **GUI dialog in the app** (pending promise, like `TrustAlert` + `sendWithTrust`). Shows the request preview (§6) with Allow / Deny, optionally "Allow for this session". Goes to the focused or last main window (same as `windows::alert_target`, used by the monitor failure card). With no window open: show an OS notification (`OsNotifier`), open a window, or time out → deny. | App-hosted (B) and forwarded stdio (C1). | **Recommended main path.** Needs a timeout (e.g. 60 s → `mcp_server.permission_timeout`) and a cancel when the client sends `notifications/cancelled`. |
| B | **Forward stdio to the app** (CLI acts as a byte bridge stdin/stdout ↔ `POST http://127.0.0.1:<port>/mcp` with the token). | `sendrook mcp` when the app runs. | Lets stdio-only clients get the GUI dialog. The CLI may call only engine/model, so the bridge must be an engine function (the engine already has an HTTP client via `sendrook-http`). |
| C | **Ask through the client.** Legacy era: `elicitation/create` (2025-06-18+), only when the client declared `capabilities.elicitation`. Modern era: answer `tools/call` with `resultType: "input_required"`, `inputRequests: {confirm: {method: "elicitation/create", params:{message, requestedSchema:{allow: boolean}}}}`, then accept the retry that carries `inputResponses`. | Headless stdio. | Viable fallback. Weakness: Sendrook cannot tell whether a human answered; the host might auto-accept. Should be a user choice in Settings (e.g. "Allow sends approved in the AI client"), off by default. |
| D | **Read from `/dev/tty`.** | Headless stdio. | **Not viable.** MCP hosts start servers without a terminal, and stdin/stdout are the JSON-RPC pipe. |
| E | **Pre-approval flags** (`--allow-send`, a per-collection allow-list in settings). | Either. | Conflicts with AR-132 "before **every** real request". Only possible if the user records a Key Decision changing it. |
| F | **No way to ask → refuse** with `isError: true`, code `mcp_server.permission_unavailable`, telling the user to open the Sendrook app. | Headless stdio without app or elicitation. | Always the safe default. |

The client's own tool-approval prompt (hosts ask before calling a tool marked `destructiveHint`) does **not** count as Sendrook's permission. Still, set `annotations: {destructiveHint: true, openWorldHint: true}` on `send_request` and `readOnlyHint: true` on the read tools.

## 6. Engine APIs to expose as tools

| Tool (proposed) | Engine API | Notes / masking |
|---|---|---|
| `list_workspaces` (app only) | `UserSettings.trusted_workspaces` + `Engine::trusted_roots` | Name, root, id. |
| `list_collections` / `list_requests {workspace, folder?}` | `Engine::open_workspace(&Path) -> WorkspaceSnapshot` (CLI), or `WorkspaceRegistry::open(root)` (app), then `Engine::tree() -> WorkspaceTree { root, name, read_only, nodes: Vec<TreeNode { id, kind, name, method, url, request_kind, children }> }` (`model/src/tree.rs`) | The URL in `TreeNode` is the raw template (`{{var}}` kept), but a literal credential typed into the URL would leak. Pass the URL through `console_redact::url` / `Secrets::hides`, or omit it. |
| `get_request {id, environment?}` | `Engine::export_snippet(id, SnippetLang::Curl?, EnvironmentSelection)` (resolved with `preview` + `export_mask`: sensitive headers/query `***`, secret variables stay `{{name}}`, store never read) or `export_snippet_unresolved(id, lang)` (tokens kept) | **Do not** return `Engine::request(id) -> RequestDraft` raw: it contains literal header, auth and body values. If structured JSON is wanted, build it from `preview(id, ctx)` (`pub(crate)`) + `export_mask` (`pub(crate)`), or reuse `history_mask::mask_template`. Container ids → `export.not_a_request`. |
| `list_environments {workspace}` | `Engine::environments() -> EnvironmentSnapshot` | Names and ids only; never variable values (or mask every `secret: true` value and sensitive names). |
| `send_request {workspace, id, environment?, overrides?}` | Permission preview: `export_snippet` / `preview`. Send: `Engine::send_json(id, ctx, cancel) -> sendrook.send/1` | `send_json` already masks `sent` and the response headers through `redact_exchange` and re-scrubs tests, logs and warnings. **Its response body is not scrubbed** (`report.rs`, `body_json`). Scrub the body with the send's `Secrets` (history does this in `history_mask::response_body`) and cap it (e.g. 1 MiB, like history AR-85, with a `truncated` flag). `ctx.untrusted_scripts = Run` (trusted only). `overrides` can change the destination, so the permission preview must be built with the same `ctx`. Prompt variables → `PromptRequired` → `isError` with the prompt keys (the AI could pass `prompt_answers`; decision needed). Kinds other than HTTP/GraphQL/SOAP → `send.kind_unsupported` (`run_scoped` already refuses them). gRPC/MCP one-shot calls (`grpc_call` / `mcp_once`, used by `report.rs` and CLI `rpc.rs`) are a later step; MCP over a local stdio command also needs `command_gate`. Cancel: `notifications/cancelled {requestId}` → the `CancellationToken`. History: `send_json` uses `tab: None`, so **nothing is recorded**. Decide whether MCP sends go to history (with origin "mcp") or only to the server's activity ring. |
| `run_collection {workspace, target, environment?, iterations?}` (optional) | `Engine::run_collection(...)` → `RunReport`; `run_preflight` for the questions asked up front | One permission for the whole run listing every request (`RunPlan`), or leave out of v1. The items are already masked (`send_item`: `redact_exchange`, `mask_test`, `discard`, no bodies). |
| Resources (optional) | `sendrook://<ws>/<request id>` → same output as `get_request` | Not needed for UC61; adds ACs. |

## 7. Local listener code to reuse (mock server, M9B)
- `engine/src/mock/serve.rs`:
  - `bind(port)`: std listener on `(Ipv4Addr::LOCALHOST, port)`, non-blocking. `AddrInUse` → `mock.port_in_use {port}`, otherwise → `mock.bind_failed {port, message}`. Copy as `mcp_server.port_in_use` / `bind_failed`, or factor out a shared `local_bind(port, codes)`.
  - `run(listener, running, events)`: hyper `http1::Builder` with `TokioTimer`, `header_read_timeout(30 s)`, accept loop, `stop` `CancellationToken`, one spawned task per connection, `service_fn`. Reusable as-is apart from the handler.
  - `answer` reads and **drops** the body and adds `Access-Control-Allow-Origin: *` plus an OPTIONS preflight. **Do not reuse** the body handling (MCP must read the body, capped at `MAX_MESSAGE_BYTES`) or the CORS (MCP must reject requests whose `Origin` is not local, and send no `*` CORS).
- `engine/src/mock.rs` lifecycle to mirror: `MockState` with a `Drop` that stops everything, a `broadcast` of events, `Running { stop, task }`. `mock/live.rs` has a ring of `MOCK_TRAFFIC_LIMIT` hits with `seq`, masking through `mask_query` → a pattern for the MCP "Activity…" log (`McpServerHit { seq, at_ms, client, tool, workspace, request, decision, status }`).
- App wiring precedent:
  - `forward_mock_events` only reaches API Design windows; MCP events would go to main and settings windows.
  - Monitors run with no window: `monitors::start` in setup and `on_exit` stop.
  - Saved settings in `UserSettings.mock_servers`. MCP server settings would be `UserSettings.mcp_server { enabled: false, port: 7731 }`. The token goes in the keychain (`sendrook/app/mcp_server/token`, AR-80), never in `settings.json`.

## 8. Proposed shape (for discuss)
1. `sendrook-mcp::server`: dispatcher + both-era handshake + JSON-RPC errors + generic stdio loop + Streamable HTTP request→response (sessions for legacy, stateless for modern). Lib tests use `client::Client` against it.
2. Engine `mcp_server.rs`:
   - `McpServerState`, `Engine`/`EngineShared` `mcp_server_start{,_blocking}`, `mcp_server_stop`, `mcp_serve_stdio_blocking`.
   - `Tools` impl (§6) with a `PermissionAsker` trait. App implementation: dialog. CLI implementation: forward, else elicitation, else refuse.
   - Activity ring + `subscribe_mcp_server`.
   - `trusted_gate`.
   - Error codes `mcp_server.*` → `ERROR_CODES` (`engine/src/error.rs`) + `errors.ftl` en + vi.
3. CLI: `Command::Mcp(McpArgs { path?, --env, --lang })`, exit 0 on stdin EOF / Ctrl-C, 2 on setup errors (untrusted, no workspace). Nothing printed to stdout except JSON-RPC from the engine. Human text on stderr through `cli.ftl`.
4. App: `commands/mcp_server.rs` (`mcp_server_status|set|token_reset|activity`, `mcp_server_permission_answer`), event `mcp_server://ask` (targeted) + `mcp_server://activity`, capability entries, `bindings.ts`. UI: Assistant panel MCP box (mockup), permission Alert (kit `Alert`, `holdModal`), Settings section, `Activity…` sheet. `assistant.ftl` / `mcp-server-*` keys en + vi.

## 9. AC estimate — UC61 alone: about 24–30
1. Handshake: modern `server/discover`.
2. Handshake: legacy `initialize` + version negotiation.
3. stdio framing (stdout carries only JSON-RPC).
4. HTTP legacy session (`Mcp-Session-Id`, 400/404, DELETE).
5. JSON-RPC error envelopes.
6. `tools/list` (schemas, annotations).
7. `list_workspaces` trusted only.
8. `list_collections` / tree.
9. `get_request` masked.
10. `list_environments` with no values.
11. Untrusted workspace refused (incl. `--trust` does not bypass).
12. Trust revoked while serving.
13. Permission dialog shows the masked preview.
14. Allow → `sendrook.send/1` masked (headers + **body**).
15. Deny → `isError`, nothing sent.
16. Permission timeout or window closed.
17. Cancel via `notifications/cancelled`.
18. `send.kind_unsupported`.
19. `PromptRequired`.
20. Body cap / truncation.
21. Bind to `127.0.0.1` only + `port_in_use`.
22. Token required (401).
23. Foreign `Origin` rejected (403).
24. Off by default; Settings toggle, port and token reset persist; token in keychain.
25. CLI `sendrook mcp` start/exit codes.
26. Headless permission path (forward / elicitation / refuse).
27. Activity log + "Connected: <client>".
28. i18n en + vi + codes.
29. Mockup fidelity of the MCP box + permission Alert.
30. Optional `run_collection` with one permission.

With UC57 (an estimated 20–30 ACs, not scouted here) the phase would exceed the ~40-AC cap used in the M5 and M7 splits. Proposal: **M12A-ai-assistant (UC57) → M12B-mcp-server (UC61)**, independent of each other apart from the shared Assistant panel.

## Bổ sung bản đồ
**Hook points**
- `trust.rs`: `Engine::command_gate` lets `UntrustedScripts::Run` through. An MCP-server gate must check `state_of(s) == Trusted` only.
- `report.rs`: `Engine::send_json` scrubs `sent`, headers, tests, logs, warnings and the URL, **but not the response body** (`body_json`). Any caller passing output to a third party (AI, MCP) must scrub the body with `Secrets::of(&ran.secrets)`, as `history_mask::response_body` does.
- `export.rs`: `Engine::export_snippet` / `export_snippet_unresolved` is the ready-made "masked resolved request" (`preview` + `export_mask`), usable for permission previews and read-only tool output. `preview` and `export_mask` are `pub(crate)`.
- `ops.rs`: `Engine::tree()` → `WorkspaceTree` (`TreeNode.url` is the raw template; may contain literal credentials).
- `drafts.rs`: `Engine::request(id)` returns a draft with literal values; do not expose it unmasked.
- `mock/serve.rs`: `bind` / `run` is the loopback hyper server template; `answer` is mock-specific (drops body, CORS `*`).
- `sendrook-mcp`:
  - `stdio::read_line` (private) is the capped line reader a stdio server needs.
  - `client::{MODERN_VERSION, LEGACY_VERSION, LEGACY_ACCEPTED}` are public; the `_meta` key consts are private.
  - `fixture::answer` already writes server-side handshake JSON for both eras.

**Recipes**
- New MCP-server tool → `Tools` impl in engine `mcp_server/tools.rs` (JSON Schema + annotations) → masking through `export_snippet` / `redact_exchange` + body scrub → error code in `ERROR_CODES` + `errors.ftl` en/vi → lib test through `sendrook_mcp::client::Client` against our own server.
- New local listener → copy the `mock/serve.rs` `bind` + `run` pattern (LOCALHOST, `header_read_timeout`, stop token) → own `*.port_in_use` / `*.bind_failed` codes → state with a `Drop` that stops → app start in `setup`, stop in `on_exit`.
- CLI long-running server command → `Command` variant → `cli_engine` + `open_workspace` → engine `*_blocking` serve → Ctrl-C via `cancel_on_ctrlc` → exit-code row in cli.md.

**Traps**
- Layering: CLI and app may depend only on engine + model, so the server tool logic cannot live in `sendrook-mcp` (it cannot see the engine). Put it in the engine behind a trait.
- `no_hardcoded.rs` scans CLI print macros. The JSON-RPC stream must be written by the engine, or built with `format!`, never with letters in `println!`.
- stdio server: anything on stdout that is not JSON-RPC breaks clients (our own client turns it into Stderr diagnostics). `tracing` and human text go to stderr.
- tokio `io-std` is not enabled in the root `Cargo.toml`, so use std stdin/stdout threads or add the feature.
- `send_json` records no history (`tab: None`) and refuses WebSocket/SSE/gRPC/MCP/Socket.IO/MQTT/GraphQL-subscription kinds.
- `SendContext.overrides` can change the target host; build the permission preview with the same `ctx` the send will use.
- Mock CORS `Access-Control-Allow-Origin: *` must not be copied: a browser page could drive a local MCP server (DNS rebinding). Check `Origin` and require a token.

## Verify (once built)
- `cargo test -p sendrook-mcp --features fixture` (server lib tests: own `Client` ↔ own server, both eras).
- `cargo test -p sendrook-engine --test layering`.
- Engine runner topic `mcp_server::`.
- `cargo test -p sendrook-cli --test run_cli mcp::` (stdio with `SENDROOK_DATA_DIR` isolated, `SENDROOK_SECRET_STORE=none`).
- `cargo test -p sendrook-app --test run_ipc mcp_server_ipc::` + `--test contract --test bindings`.
- UI acceptance `tests/acceptance/m12`.