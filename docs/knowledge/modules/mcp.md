# sendrook-mcp

MCP client used by the engine (`crates/engine/src/mcp.rs`). Library only, no Tauri, no engine types: two transports and the JSON-RPC session (handshake, list, call). Items are used through their module path. The request model (`McpSpec`, `McpTransport`, `McpCall`, `McpEntry`, `McpServerInfo`, `McpCallResult`, `RpcInfo`) is in [model.md](model.md); live sessions in [../flows/live-session.md](../flows/live-session.md#mcp-session).

## How it works
- **Transports** (`transport::Transport`: send one JSON-RPC message, receive `Incoming`):
  - `stdio::StdioTransport` speaks one JSON-RPC message per line on the stdin/stdout of a process the engine started (the process stays with the caller); stderr lines (each cut at 4 KiB) arrive as `Incoming::Stderr` and go into the session log. `stdio::split_command` splits the command line the POSIX way (`'…'`, `"…"`, `\`, no expansion); the engine interpolates each word on its own afterwards, so a value never adds or breaks words.
  - `http::HttpTransport` is Streamable HTTP over `sendrook-http`: every message is one `POST` of the base request (headers, auth, proxy, TLS of the request); the answer is JSON or an event stream read on its own task, so later messages (answers to server requests, cancel notifications) go out while a stream is open. `Mcp-Session-Id` is kept and sent back; a 404 re-initialises a legacy session.
- **Client** (`client::Client`): `connect` probes the modern era with `server/discover` (`MODERN_VERSION`); a JSON-RPC error, HTTP 400/404/405 or no answer within `PROBE_TIMEOUT` (3 s) falls back to legacy `initialize` (`LEGACY_VERSION`, accepting the versions in `LEGACY_ACCEPTED`). The outcome is `McpServerInfo { era, protocol_version, … }`. `list(kind)` follows the `cursor` of `tools/list` / `resources/list` / `prompts/list` up to `LIST_CAP` entries; `call(McpCall)` runs `tools/call` / `resources/read` / `prompts/get` and returns `McpCallResult` (`is_error`, `input_required`, `elapsed_ms`). Every JSON-RPC line sent or received is a `LogLine` (the session log); client warnings are logged as info lines `{"warning": <code>, "args": {..}}`.
- **Errors:** `McpError::code()` → `mcp.spawn_failed`, `mcp.server_exited`, `mcp.http_status`, `mcp.rpc_error`, `mcp.arguments_invalid`, `mcp.timeout`, `mcp.version_unsupported`, `mcp.call_missing`, … translated in `errors.ftl`.
- **Fixture** (feature `fixture`, tests only): `fixture::http()` serves Streamable HTTP on `std::net` (`POST /mcp` modern era, `POST /legacy` legacy era with a session) and records requests; `fixture::stdio_script()` is the Node stdio server `fixtures/files-mcp.mjs`.

## Engine side
- A stdio server only starts in a trusted workspace (or with CLI `--trust`): `Engine::command_gate` answers `workspace.trust_required` with `ScriptCensus.commands` = the local commands of the workspace ([../flows/workspace-trust.md](../flows/workspace-trust.md)). Its `cwd` stays inside the root unless the user allows otherwise.
- `mcp_list` / `mcp_call` act on the tab's open session; `mcp_once` (CLI `send`) connects, runs the saved `call` and disconnects. Secret values a call inserts are masked in history and errors.

## Want to change X → touch
| Want | Change |
|---|---|
| A new transport | `McpTransport` variant (model, keep `extra`) → a `Transport` impl → engine `Starting` / `mcp_spawn` (`mcp.rs`) → `McpEditor` transport control + `mcp-transport-*` keys |
| A new protocol revision | `MODERN_VERSION` / `LEGACY_ACCEPTED` in `client.rs`; the fixture's eras |
| A new error | `McpError` variant + `code()` → `ERROR_CODES` in engine `error.rs` → `errors.ftl` en + vi |

## Traps
- The trust gate must run before the process starts: a local command is code from the workspace, like a script.
- Closing a stdio server closes stdin first and only then signals the process, so well-behaved servers exit cleanly.
- A legacy HTTP server forgets its session (404): the next request re-initialises with the saved `initialize` params before it goes out.

## Verify
`cargo test -p sendrook-mcp --features fixture`, `cargo test -p sendrook-engine --test runner mcp_`, `cargo test -p sendrook-engine --features acceptance --test acceptance_m5a m7b::mcp_`.
