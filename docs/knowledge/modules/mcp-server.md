# sendrook-mcp-server (local MCP server)

`crates/mcp-server`, layer L5 feature (rule `rust-feature-crates`): Sendrook as a local MCP server for AI apps (Claude Code, Claude Desktop). Depends on `sendrook-engine` (concrete `Engine`, errors stay `EngineError`), `sendrook-model`, `sendrook-mcp` (the transport-free `server::Dispatcher`, [mcp.md](mcp.md#server-side-server-serverlegacyrs)), `sendrook-http` (the CLI bridge's `POST`s), `sendrook-storage` (`SecretStore` of the token); hyper `server`/`http1` for the listener. Nothing below depends on it; the app and the CLI build it, and the app also hands the same `Toolbox` (as `Arc<dyn Tools>`) to `sendrook-ai`'s agent ([ai.md](ai.md)). Types: [model.md](model.md#mcp-server-mcp_serverrs); masked engine reads and sends: [engine.md](engine.md#masked-read-and-send-mcp-server).

## Shape
| File | Owns |
|---|---|
| `lib.rs` | re-exports; caps `PERMISSION_TIMEOUT` 45 s, `ACTIVITY_MAX` 100, `BODY_CAP` 32 KiB, `PAGE_SIZE` 200, `MAX_PENDING_ASKS` 8, `CLIENT_SEEN_MS` 10 min, `HEADER_READ_TIMEOUT` 30 s, `PORT_MIN` (= `MCP_SERVER_PORT_MIN`) |
| `tools.rs` + `tools/read.rs`, `tools/send.rs` | ports `Workspaces` (`trusted() -> Vec<PathBuf>`, `open(root)`) and `PermissionAsker` (`ask(PermissionAsk, cancel) -> Decision::{Allow, Deny, Timeout { seconds }, Unavailable, Busy}`; `PermissionAsk.origin` = the app window of an in-app call, `None` for an outside client); `Toolbox` (implements `sendrook_mcp::server::Tools`): `list_workspaces`, `list_collections`, `get_request`, `send_request`, `check_args`, `kind_supported`, one `McpActivity` per call (`in_app` = `CallCx.origin` is set) |
| `service.rs` | `McpServer` (`new(tools, secrets, activity)`, `apply(settings, port_override)`, `stop`, `status`, `activity`, `subscribe` → `McpServerEvent::{Status, Activity}`, `token`, `reset_token`), `Activity` (in-memory ring of the last `ACTIVITY_MAX` calls, `record` / `list` / `subscribe`), client expiry |
| `listen.rs` | `bind` (`127.0.0.1:<port>` only, `0` = free port; `mcp_server.port_in_use` / `bind_failed`), `serve`, `answer`: Host, Origin, Bearer checks in that order, then the dispatcher |
| `token.rs` | `read_token`, `ensure_token`, `new_token` (32 random bytes base64url, store key `sendrook/app/mcp_server/token`), `session_id` |
| `bridge.rs` | CLI side: `probe_blocking`, `bridge_blocking` (stdio ⇄ the app's `/mcp`), `serve_stdio_blocking` (a `Dispatcher` over `serve_lines`), CLI adapters `OneWorkspace` and `NoAsker` |

## Ports and who implements them
| Port (declared in) | App adapter | CLI adapter |
|---|---|---|
| `Tools` (`sendrook-mcp`) | `Toolbox` (`AppState.mcp_tools`, served by `AppState.mcp_server`) | `Toolbox` served by `serve_stdio_blocking` |
| `Workspaces` (here) | `mcp_asks::AppWorkspaces`: the recent workspaces that `trusted_roots` says are trusted, opened through the `WorkspaceRegistry` | `OneWorkspace`: the one root the CLI opened |
| `PermissionAsker` (here) | `mcp_asks::AppAsker` ([app.md](app.md#mcp-server)) | `NoAsker`: always `Unavailable` |

## Behaviour
- **Off by default** (`UserSettings.mcp_server.enabled`). `apply` stops the listener when disabled, keeps it when port and override are unchanged, else restarts it: `ensure_token` (no keychain → state `error` with `mcp_server.token_unavailable`), port check (`port_override` wins; settings port below `PORT_MIN` → `mcp_server.port_invalid`), `bind`, then the accept and client-expiry tasks. A failure is the status (`state: error`, `error`), never an `Err`. The status `client` is the last authenticated client name, cleared after `CLIENT_SEEN_MS` silence.
- **Listener** (`listen::answer`): `Host` must be a loopback name with this port and `Origin` absent or loopback (else 403), `Authorization: Bearer <token>` compared in constant time (else 401 + `WWW-Authenticate: Bearer`); a rejected request is answered at once and its body drained in the background. The body is read up to `MAX_MESSAGE_BYTES` within `HEADER_READ_TIMEOUT` (413 / 408). Each call runs on its own task; a dropped connection cancels it. No CORS headers. Endpoint: `http://127.0.0.1:<port>/mcp` (default port 7731).
- **Tools**: arguments must be an object of declared string properties with every required one (`mcp_server.invalid_arguments`). A `workspace` argument must be one of `Workspaces::trusted()` (else `mcp_server.not_found`) and pass `Engine::trusted_gate` now (`workspace.trust_required`). `list_workspaces` lists the trusted roots that open, with their environments (`active`); `list_collections {workspace, query?, cursor?}` pages `PAGE_SIZE` requests in tree order with their parents (masked URLs, filter on name / URL); `get_request {workspace, request_id, environment?}` returns `Engine::request_masked`; `send_request` same args. Collections, folders and WebSocket / gRPC / MCP / Socket.IO / MQTT requests → `mcp_server.kind_unsupported`. An environment names one by id or name, else the selected one.
- **Send** (`tools/send.rs`): checks request, kind and environment first, builds the masked curl (`export_snippet`), asks `PermissionAsker` passing `cx.origin`, so the app asks in the calling window (nothing goes out before `Allow`), then `Engine::send_json_masked(.., BODY_CAP)`. `Deny` → `mcp_server.permission_denied`, `Timeout` → `permission_timeout`, `Unavailable` → `permission_unavailable`, `Busy` → `busy`; a caller cancel gives no answer (outcome `cancelled`).
- **Results**: errors are tool results with `isError` and `{code, args, message}`, so the client sees the same codes as the UI. Every call lands in `Activity` (client, tool, workspace, request name, `McpOutcome`, code, HTTP status, elapsed, `in_app`); never written to disk.
- **Token** (`SecretScope::McpServer`): in the machine store the root passes (app `McpAppOptions.secrets`, CLI `keychain()` or `UnavailableStore` for `SENDROOK_SECRET_STORE=none`), never a workspace store. `reset_token` swaps it at once; old clients get 401.
- **CLI bridge** (`sendrook mcp`, [cli.md](cli.md)): `probe_blocking` pings `/mcp` (`PROBE_TIMEOUT` 3 s, 401 → `mcp_server.token_rejected`, no answer → `mcp_server.app_unreachable`); `bridge_blocking` forwards each stdin line as one `POST` with `Mcp-Method` / `Mcp-Name` and the version from `_meta` or the legacy session (`Mcp-Session-Id`), a cancel line arriving while a `POST` runs; a failed `POST` answers the request with an internal error, a notification gets nothing.

## Want to change X → touch
| Want | Change |
|---|---|
| A new tool | `defs()` in `tools.rs` (closed schema, string properties) → handler in `tools/read.rs` or `tools/send.rs` → dispatch in `Toolbox::run` → activity fields → tests in `tools/*/tests.rs` |
| A new listener check | `listen::answer` before the dispatcher (keep Host → Origin → Bearer order) |
| A new `mcp_server.*` code | `EngineError` variant + `code()` + `args()` → `ERROR_CODES` → `errors.ftl` en + vi |
| A new permission surface | implement `PermissionAsker` in the root; keep `Decision::Timeout` carrying the asker's own seconds |

## Traps
- Only `127.0.0.1` is ever bound; Host / Origin checks stop DNS rebinding and browser pages, the Bearer token stops other local processes. Don't add CORS headers.
- Every value that leaves goes through `request_masked` / `send_json_masked` / `export_snippet`; never hand a raw `engine.request` or response to a tool result.
- The CLI sends the token only when the settings enable the app's server: with it off, whatever holds the port is not Sendrook.
- `McpServer::new` starts forwarding activity only once a tokio runtime exists; `apply` retries, so build it anywhere.

## Verify
`cargo test -p sendrook-mcp-server`; app `cargo test -p sendrook-app --test run_ipc mcp_server_ipc`, acceptance `cargo test -p sendrook-app --features acceptance --test acceptance_m5a m12b::`; CLI `cargo test -p sendrook-cli --test run_cli mcp::`; layering `cargo test -p sendrook-engine --test layering m12b`.
