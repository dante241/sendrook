# Flow: live WebSocket / SSE / gRPC / MCP session

A WebSocket or SSE request is not sent once: Connect opens a session that belongs to the **tab** (not the request, not the window), streams messages into a per-tab log until Disconnect, the server, an error or the tab's end closes it, and leaves one history entry. Code maps: [engine.md](../modules/engine.md#live-sessions-websocket-sse), [app.md](../modules/app.md#live-sessions-commandssessionrs-windowsrs), [http.md](../modules/http.md#streams-and-upgrades-websocket-sse), UI `RealtimeEditor` / `stores/session.ts` in [ui.md](../modules/ui.md).

```mermaid
sequenceDiagram
  participant U as RealtimeEditor / App.svelte (sendByKind)
  participant S as stores/session.ts
  participant A as session_* (commands/session.rs → windows.rs)
  participant E as Engine (session.rs)
  participant H as sendrook_http
  U->>S: connect(tab, requestId) (Connect button or Mod+Enter, after commitEdits)
  S->>S: listenWindow('session://<tab>') FIRST
  S->>A: session_open {tabId, id, promptAnswers: {}, remember: false}
  A->>A: check_tab, send_context; open_session: tab owned by caller? slot free? → SessionSlot{handle: None, cancel, ended}
  A->>E: open_session(tab, id, ctx, events (256), cancel)
  E->>E: kind check, Registry::claim(tab) → generation; spawn connect on the engine runtime (share())
  E->>E: connect: chain::plan (prompts), trust gate, prepare (secrets → pre-request scripts → resolve as GET, no body → auth → console begin → send options + cookie jar)
  E->>H: WebSocket: connect_upgrade (101 checked, leftover bytes) / SSE: send_streaming (head, then chunks)
  H-->>E: Upgraded / Streamed (console entry finished; history Entry built from Sending)
  E-->>A: SessionHandle (Err → slot dropped, error to the UI)
  A->>A: slot.handle = Some, Tab.owner/request set, spawn forward_session
  E-->>A: SessionEvent::Open{handshake} + Message(info open) via events
  A-->>S: emit_to(current owner of tab) session://<tab>
  S->>S: onEvent → sessions[tab]: state live, rows, count
  loop until closed
    H-->>E: frame / SSE event → Registry::log (seq, time, ring 5 000 / 32 MiB) + Entry::push (JSONL, masked)
    E-->>S: Message{seq, dir, kind, preview ≤ 64 KiB, size, sse_event, sse_id}
    U->>A: session_send {tabId, message} (Composer, WebSocket only) → SessionHandle::send → frame written, logged as sent
    U->>A: session_message {tabId, seq} (row picked) → full body ≤ 2 MiB
  end
  alt connection dropped and reconnect on
    E-->>S: Reconnecting{attempt, delay_ms} + info row; redial → connect again (new handshake, new console entry)
  end
  U->>A: session_close {tabId} (Disconnect or Mod+.) → close frame / cancel handshake, returns once ended
  E->>E: info row close, Registry::release(tab, generation), Entry::record → history (one entry)
  E-->>A: Closed{code, reason, by}
  A->>A: forward_session: ended.cancel(), drop the slot, emit
  A-->>S: session://<tab> Closed → state closed, listener stopped
```

## Steps
1. **Open** — `stores/session.ts` `connect` subscribes to `session://<tab>` before `session_open`; the `Open` event can beat the command's reply. `AppState::open_session` refuses a tab another window owns (`window.tab_not_owned`) or one with a slot (`session.busy`); the engine refuses a tab with a live session (`session.busy`) and an HTTP or GraphQL request (`send.kind_unsupported`); a gRPC or MCP request goes to its own driver ([gRPC call](#grpc-call), [MCP session](#mcp-session)).
2. **Prepare** — `Engine::connect` runs the normal send pipeline up to the transport (`Engine::prepare`, shared with `send_one`): chained dependencies, prompts (`template.prompt_required`; the GUI sends no answers), trust gate for pre-request scripts, secrets, interpolation, inherited headers, auth, a console entry, proxy/TLS/cookie jar. The request is resolved as `GET` with no body whatever its file says. Post-response scripts and assertion rows never run; when the request has either, the handshake carries `session.post_skipped`.
3. **Handshake** — WebSocket: `connect_upgrade` (TLS offers `http/1.1` only, HTTP proxies always `CONNECT`, RFC 6455 headers generated, 101 + `Sec-WebSocket-Accept` + subprotocol checked; any other status is `ws.handshake_failed {status}`, no redirect). The bytes read past the 101 (`leftover`) start the `WebSocketStream`. SSE: `send_streaming` (redirects, cookies and Digest as for a send; 204 ends the session as closed by the server; anything but 200 `text/event-stream` → `sse.bad_response`). `Set-Cookie` of the handshake goes into the jar. The console entry ends here.
4. **Events** — `Run::drive`: `Open { handshake }` then an info row `MessageKind::Open` (preview = agreed subprotocol). Each WebSocket frame (text, binary, ping, pong, close) or SSE event/comment is logged in the tab's ring and emitted as `Message` with a preview of at most 64 KiB (`PREVIEW_BYTES`, base64 for binary). Pings go out every `ping_interval_s` (WebSocket). `session_message` returns a full body (≤ 2 MiB, `truncated`); `session_clear` empties the ring.
5. **Send** — `session_send` → `SessionHandle::send`: Text as is, JSON checked first (`ws.json_invalid {line, column}`), Binary decoded from base64 (`ws.binary_invalid`), > 16 MiB `ws.message_too_large`; SSE answers `session.receive_only`. Saved messages (`RealtimeSpec.messages`) are only a composer convenience: they are request data (`RequestEdit::Realtime`), not part of the session.
6. **Reconnect** — a dropped connection with `reconnect` on (`RealtimeSpec.reconnect`, `None` = on for SSE, off for WebSocket) emits `Reconnecting { attempt, delay_ms }` + a `reconnect` info row and redials through step 2–3 again (fresh auth, cookies, pre-request scripts, a new console entry). WebSocket waits 1, 2, 4, 8, 16, 30 s (last repeats); SSE waits the server's latest `retry` (default 3 s) and sends `Last-Event-ID`. Sends while waiting are refused; Disconnect or a cancel ends the wait.
7. **Close** — Disconnect (`session_close`) sends a close frame (code 1000 by default; 3000–4999 allowed) or cancels a handshake, and returns once the session ended so the tab can reconnect at once. The server closing, an error (`CloseBy::Error`) or a cancel end it too. The engine logs a `close` info row, releases the tab (the log stays), records history, then emits `Closed { code, reason, by }`; `forward_session` drops the slot.
8. **Forget** — closing the tab (`response_close` → `close_tab`), closing the window (`release`), switching its workspace (`bind`) cancel the slot and call `Engine::forget_session` (session ended, log dropped). Opening another workspace in the engine (`set_session`) closes every session of it.
9. **History** — one entry per session that opened, written when it closes: the first handshake's request/response head, body = the message log as JSONL (masked). See [history.md](history.md#record).

## gRPC call
A gRPC request is one call per session, on the same slot, events and log as WebSocket/SSE (`Engine::open_session` → `crate::grpc::open`; UI `GrpcEditor` + `stores/session.ts`, Invoke or Mod+Enter).
1. **Ready** — `grpc_ready`, before the call: the send steps up to the transport (scripts behind the trust gate, a console entry), `h2_connect` ([http.md](../modules/http.md#http2-connection-for-grpc)), the descriptors (reflection cached per request, `.proto` compiled), the method of `grpc.method` and the first message parsed from `grpc.message` (none for a client stream with no text). Any failure ends the console entry and is the `session_open` error (`grpc.method_not_found`, `grpc.message_invalid`, …).
2. **Call** — `grpc/run.rs` `pump`: `Open { handshake }` when the response headers arrive (the console entry ends there; the call's metadata are the request headers minus the reserved `content-type`, `te`, `grpc-timeout`, each dropped with a warning). Each received message is logged as JSON. `session_send` (client / bidi stream, from the composer or Mod+Enter) parses its JSON against the input type and writes it; `session_end` (End stream) drops the request stream, which half-closes it (again: nothing). A unary or server method has no composer.
3. **End** — the final status arrives as `SessionEvent::Status(GrpcStatus)` (trailers, `details_json`), then `Closed { by: Server }`; `session_close` (Mod+.) resets the stream (`Closed { by: Client }`). No reconnect. History: one entry per call that opened, the messages plus a status line.

## MCP session
An MCP request opens a session with a server (`crate::mcp::open`); the UI side is `McpEditor` + `stores/mcp.ts` (its own store, not `stores/session.ts`), on the same `session_open` / `session_close` commands and `session://<tab>` channel.
1. **Connect** — Connect or Mod+Enter calls `sendWithTrust(() => connect(tab, id), undefined, { denyCancels: true })`. A stdio server passes `Engine::command_gate` first ([workspace-trust.md](workspace-trust.md)); then the send steps (no scripts) and the transport (a stdio process in the workspace, or Streamable HTTP at the URL). `session_open` returns once the server is started; the handshake runs on the engine's runtime and ends in `Ready` or `Closed`.
2. **Ready** — `SessionEvent::Ready { server }` (`McpServerInfo`: era, protocol version, capabilities); `stores/mcp.ts` then asks `mcp_list {tabId, kind}` for each capability. Every JSON-RPC line and stderr line is a log row (`SessionMessage.rpc`: method, id, elapsed, error code), shown by `MessageLog` in its `jsonrpc` variant.
3. **Call** — `mcp_call {tabId, call}` runs a tool / resource / prompt (arguments interpolated, then parsed) and returns `McpCallResult`; a destructive tool asks in the UI first. The editor saves the call into the request (`RequestEdit::Mcp`).
4. **End** — Disconnect / Mod+. (`session_close`), the server exiting (`mcp.server_exited`) or the tab's end close it: stdin is closed first, then the process is stopped. History: one entry per session, the JSON-RPC log masked.

## IPC and window ownership
- The session is keyed by `(window label, tab)` in `Windows.sessions` and by tab in the engine `Registry` (with a `generation` per open, so a late end of an old session never frees a newer one).
- Events go to the tab's owner at the time of each event (`forward_session` re-reads `Tab.owner`), never to a stored label. Every command checks the caller owns the tab (`check_owner`).
- A tab with a session cannot be detached (`window.transfer_failed`, [detach-tab.md](detach-tab.md)).
- Only main and `workspace-*` windows have the `session_*` capabilities (`capabilities/default.json`).

## Want to change X → touch
| Want | Change |
|---|---|
| A connection setting (timeout, header rule) | `RealtimeSpec` (model, keep `extra`) → `open_session` / `Run` in `session.rs` → `ConnectionCard.svelte` + `realtime-connection-*` keys |
| Handshake behaviour | WebSocket: `sendrook_http::ws::connect_upgrade`; SSE: `send_streaming` + `refusal` in `session.rs` |
| What a logged message carries | `SessionMessage` (model) → `Run::logged` → `MessageLog.svelte`; history line format in `session/history.rs` `Entry::push` |
| Reconnect timing | `BACKOFF_S`, `SSE_DEFAULT_RETRY_MS`, `Run::redial` |
| Log limits | `LOG_MAX_MESSAGES`, `LOG_MAX_BYTES`, `PREVIEW_BYTES`, `MESSAGE_MAX_BYTES` (`session.rs`); the UI ring `LOG_MAX_MESSAGES` in `stores/session.ts` |
| A new way a session ends | call `Engine::forget_session` (and cancel the app slot) from that path, like `close_tab` / `forget_sessions` |
| Another live protocol | [engine.md](../modules/engine.md#want-to-change-x--touch) "New live-session protocol" |

## Traps
- Listener before command: `connect` must `listenWindow('session://<tab>')` before `session_open`, or the `Open` event and first messages are lost.
- A user-cancelled handshake rejects with `http.cancelled`; `connect` treats it as no error and puts the tab back to idle.
- Prompt variables cannot be answered when connecting (the GUI sends `promptAnswers: {}`): a request that needs one fails with `template.prompt_required`.
- Keep `Upgraded.leftover`: a server that sends its first frame together with the 101 loses it otherwise.
- The engine awaits the bounded event channel (256): a slow window slows the session; never switch to a dropping `try_send`.
- Every path that drops a tab or a window must both cancel `Windows.sessions` and call `Engine::forget_session`, or the connection and its log live on unseen.
- The UI's `rows` and the engine ring both keep 5 000 messages; a body fetched by `seq` may already be gone (`session.message_not_found`).
- The history entry appears only after the session closes.

## Verify
`cargo test -p sendrook-engine --test runner -- session_ws:: session_sse:: session_history::`, `cargo test -p sendrook-http --test send_stream --test send_transport`, `cargo test -p sendrook-app --test run_ipc -- session_ipc:: session_live::`, `cargo test -p sendrook-engine --features acceptance --test acceptance_m5a m7a::`, `pnpm -C app/ui test src/lib/stores/session src/lib/components/protocols`, `pnpm -C app/ui test:acceptance tests/acceptance/m7a`; gRPC / MCP: `cargo test -p sendrook-engine --test runner -- grpc_ mcp_`, `cargo test -p sendrook-app --test run_ipc -- rpc_ipc:: rpc_live::`, `pnpm -C app/ui test src/lib/components/protocols src/lib/stores`, `pnpm -C app/ui test:acceptance tests/acceptance/m7b`. A real server end to end: run the app (`pnpm -C app/ui tauri dev`) against a local echo WebSocket server and an SSE endpoint, then check the log, Disconnect, reconnect after killing the server, and the History entry.
