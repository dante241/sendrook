# M8A ship review: conventions, docs, changelog

Scope: committed range `a8af5f95..HEAD` (`a62b87a7`). T8 (history/masking) and T15 (live IPC) are uncommitted and were not reviewed.
Checked: Fluent en/vi parity and Vietnamese wording, hard-coded UI strings, raw colours, test layout and names (`.omp/rules/rust-tests.md`, contract › Bố cục test), doc comments on new `pub` items, plan/phase ids in code comments, leftover `#[allow(dead_code)]`, `docs/knowledge/` drift, CHANGELOG.

## Summary
| Severity | Count |
|---|---|
| P1 | 0 |
| P2 | 4 |
| P3 | 5 |

## Clean (checked, nothing to fix)
- **Fluent parity:** every key added in `locales/en/*.ftl` is also in `locales/vi/*.ftl` (`comm` over all key names: no difference). Every `t('…')`/`labelKey` in the changed Svelte files resolves in both languages. Every new code in `ERROR_CODES`/`WARNING_CODES` has an `errors.ftl` key. No em dash in the added `.ftl` lines.
- **Hard-coded UI strings:** none in `Composer`, `ConnectionCard`, `MessageLog`, `RealtimeEditor`, `GraphqlEditor`, `App.svelte`, `Sidebar`, `CheatSheet`. `SIO_DEFAULT_PATH = '/socket.io/'` is a path and carries a comment saying so.
- **Design tokens:** no hex, `rgb()`, `hsl()`, `oklch()` or px values in the added Svelte CSS. All the new tokens (`--badge-bg/fg`, `--link`, `--sh-sel-mark`, `--lh-tag`, `--r-xs`, `--field-bg`, `--fs-mono`) exist in `lib/styles/tokens.css`. `contrast.test.ts` covers the event chip, the ack label and the listener chips (AC-22.d).
- **Test layout:** no new `tests/*.rs`, no new `tests/<dir>/main.rs`, no new `[[test]]` (the self-check in the rule finds nothing). Engine, CLI, import and app suites are `mod m8a;` in the existing `acceptance_m5a`. Runner modules that need the fixture are `#[cfg(feature = "fixture")]`.
- **Test names:** every `#[test]` in `acceptance_m5a/m8a/*`, `runner/{dialect_seam,dialect_skip,gql_operation,gql_subscription}.rs`, `run_cli/dialect_send.rs`, `codes_m4c/m8a.rs`, `format/m8a.rs`, `m3_model/m8a.rs`, `format_dialects.rs`, `bindings.rs` and the UI `m8a/*.test.ts` and `sio-*.test.ts`/`graphql-subscribe.test.ts` is `acNN_x_…`. The two runner exceptions are under P3-4. Lib state-machine tests (`session/{socketio,graphql_ws}/tests.rs`, `fixture/tests.rs`) use descriptive names, like the earlier lib tests.
- **Plan ids in comments:** none in `crates/*/src`, `app/src-tauri/src` or `app/ui/src` (tests excluded). The `AC-NN` tables in the suite headers and `M8A_COMMANDS` in `contract.rs` follow the M7A/M7B precedent. The `"M8B"` strings in `tools/fidelity/screens.json` are data the contract requires (AC-23.c).
- **Doc comments:** the model types, `TemplateField::{GraphqlInitPayload, SocketioAuth}`, `WS_DIALECTS_FORMAT_VERSION`, `uses_graphql_ws`, `OperationType`/`operation_type`, `SessionHandle::emit`, `session_emit` and the new `EngineError` codes are documented. The gaps are under P3-3.

## P2

### P2-1 Socket.IO and GraphQL subscriptions have no CHANGELOG entry, and one existing line is now wrong
`CHANGELOG.md:16` (`[Unreleased] › Added`, the GraphQL line) still ends with "Subscription chưa hỗ trợ (có ghi chú dưới editor)". The phase makes that false. No commit in the range touches `CHANGELOG.md`. The plan has no task for it either: T17's `[file:]` list leaves it out, even though M7A and M7B both shipped a changelog with their knowledge map. The 8sync rule at the top of the file requires an `Unreleased` update for every PR.
Fix (add to T17 or to the close commit), written in Vietnamese in the file's own style:
- Change the GraphQL line: replace "Subscription chưa hỗ trợ…" with a pointer to the new subscription entry.
- Add a GraphQL subscription entry. Subscribe/Stop (Cmd+Enter / Cmd+.) on a `subscription` operation opens a WebSocket that uses the request's header, auth, proxy and TLS. It speaks `graphql-transport-ws` or the legacy `graphql-ws`; Auto picks whichever the server chose. Settings › Subscription has the WebSocket URL (empty means the request URL with ws/wss), the protocol and the init payload. The message log shows each `next` in the result pane. A refusal or error shows a coded message. There is no automatic reconnect.
- Add a Socket.IO entry. New Request ▸ Socket.IO, the palette and the sidebar menu create one, with an `SIO` badge. The Socket.IO segment of the Realtime editor is now enabled. It uses Engine.IO 4 over WebSocket, the namespace comes from the URL path, and the Path field defaults to `/socket.io/`. Auth payload goes with CONNECT. The composer takes an event name, a JSON-array argument list and an Ack switch, and messages can be saved. Listener chips filter the log. The log shows event and ack rows, and received binary is inlined. Reconnect is on by default.
- Add one line on storage and tooling. A workspace with a Socket.IO request or a `graphql_ws` block is saved as `format_version: 9`; older builds open it read-only. History keeps one entry per session with secrets masked (only after T8 lands). Insomnia `socketio-req_*` imports, and args that are not valid JSON come in as text with `import.value_coerced`. `sendrook send` refuses both kinds with a setup error (`send.kind_unsupported {kind: socketio|graphql_subscription}`). Runs, load tests and monitors skip them with `run.kind_skipped`. Postman, HAR and OpenAPI exports skip Socket.IO (`export.kind_skipped`), and cURL/snippet refuse it.

### P2-2 English label on the vi Socket.IO screen (AC-22.f at risk)
`locales/vi/protocols.ftl:91` `sio-sid = Session ID` is the English value unchanged, and it is shown in the Connection card of `realtime-sio-vi`. AC-22.f (manual) requires no English app text on that screen. Fix: `sio-sid = Mã phiên`. The cookies screen already uses "Phiên" for session.

### P2-3 vi error messages name fields by English names that differ from the vi labels
`locales/vi/errors.ftl:356` says "Init payload không phải…", but the field label is `graphql-ws-init = Payload khởi tạo`. `errors.ftl:372` says "Auth payload không phải…", but the label is `sio-auth = Payload xác thực`. A Vietnamese user cannot match the error to the field. Fix: `Payload khởi tạo không phải một object JSON (tại …)` and `Payload xác thực không phải một object JSON (tại …)`.

### P2-4 T17's file list misses five docs the phase made stale
T17 covers `flows/live-session.md`, `modules/{engine,model,ui,tests,workspace}.md` and `ARCHITECTURE.md`. These also describe behaviour that changed in this range and are not on the list:
- `docs/knowledge/INDEX.md:28` "Live session: WebSocket/SSE…" needs Socket.IO and GraphQL subscription (dialects over WS) and `session_emit`. Lines 7, 10 and 16 need format 9 and dialects. Line 21 needs the `fixture` feature.
- `modules/app.md:66,70` needs `session_emit(tab_id, emit: SioEmit)` → `SessionHandle::emit`, and `allow-session-emit` in the capability list.
- `modules/cli.md:15` needs `send` on Socket.IO or a GraphQL subscription → `send.kind_unsupported {kind: socketio|graphql_subscription}` with the setup exit code (not exit 1). JSON output carries `error.args.kind`.
- `modules/import.md:13,19,30` needs Insomnia `socketio-req_` (v4 `_id`, v5 `meta.id`) → `SocketioSpec` (`settings.path`, `eventListeners[].eventName`, `body` → one `SavedEmit`, args `application/json` → JSON otherwise a string, invalid JSON → `import.value_coerced {location}`). Exports: `kind_skipped` for socketio. A subscription exports like GraphQL and `graphql_ws` is dropped.
- `modules/i18n.md:15` needs the key families `graphql-ws-*`, `graphql-subscribe`/`-stop`, `sio-*`, `realtime-log-ack`, `realtime-log-sio-open`, and codes `graphql-*`/`sio-*`/`session-cmd_unsupported`/`import-value_coerced`. The info row of an expired ack renders `tCode(row.event)`, so the warning code doubles as a log text key.
- Also `flows/send-request.md:62` (a subscription is refused, not sent), `flows/run-collection.md:46` and `flows/load-test.md:39` (skip list + `kind` arg `graphql_subscription`), and `flows/history.md` (JSONL lines gain `event`/`ack_id`/`op_id`, once T8 lands).
Fix: add these paths to T17's `[file:]` list and give each the change listed above.

## P3

### P3-1 Four `#[allow(dead_code)]` left from the T1/T5 stubs, all used now
- `crates/engine/src/session/dialect.rs:134-135` (`// Built by the state machines.` + `#[allow(dead_code)]` on `WsOut`): `WsOut::Text` and `WsOut::Close` are built in `socketio.rs`/`graphql_ws.rs` and matched in `session.rs:588-589`.
- `dialect.rs:235-236` on `DialectEvent`: `Open` and `End` are built by both state machines and matched in `session.rs:613-628`.
- `crates/engine/src/send.rs:144` and `:147` on `Prepared.graphql_ws` / `Prepared.socketio`: both are read in `session.rs:415,442` (`dialect_setup`).
Why: an enum-level allow hides any variant that later becomes dead. Fix: delete all four attributes and the two `// Built by the state machines.` lines.

### P3-2 Vietnamese polish
- `vi/protocols.ftl:97` `sio-listeners = Lắng nghe` is a verb; the label names the chips. Use `Sự kiện lắng nghe` to match `sio-listener-add`.
- `vi/protocols.ftl:20` `graphql-ws-group = Subscription` is the same as en. The term is accepted elsewhere ("Subscription chạy qua WebSocket"), but a Settings heading reads better as `Subscription (WebSocket)` or `Đăng ký (WebSocket)`. Optional.
- `vi/errors.ftl:373-377` mixes English verbs: "không emit được event", "ack cho message". Suggest `Kết nối này không gửi được event Socket.IO` and `Không nhận được ack cho message { $id } kịp thời` → `Message { $id } không nhận được ack kịp thời`. Keep `ack` as the protocol term.

### P3-3 New public fixture API has no doc comments
`crates/engine/src/fixture.rs:17-18` (`pub mod graphql_ws; pub mod sio;`), `fixture/graphql_ws.rs:20` `GqlOptions` (and field `tls`), `:41` `GqlFixture` (`addr`), `:54` `handshakes`, `:74` `spawn`; `fixture/sio.rs:17` `SioOptions` (`tls`, `ping_interval_ms`, `ping_timeout_ms`, `max_payload`), `:44` `SioFixture`, `:57` `handshakes`, `:91` `spawn`; `crates/model/src/protocol.rs` `GraphqlWsProtocol::is_auto`; `SioEmit.{event, ack}`, `SavedEmit.{name, event, ack}`, `SocketioSpec.{listeners, messages}`.
Why: the engine and cli/app suites call these as an API, and M7A made doc comments on protocol types a convention. Fix: one line each, for example `/// Starts the Socket.IO server described by the "Fixture chung" contract on its own thread; dropped = stopped.`, `/// Defaults to a 300 ms ping interval (ms).`.

### P3-4 Two runner tests break the clause-name pattern
- `crates/engine/tests/runner/sio_session.rs:397` `connect_wait_expiry_is_connect_timeout_with_the_request_timeout`. D29 has no AC clause; name it after the code it pins, as the codes suites do, for example `sio_connect_timeout_uses_the_request_timeout`, or leave it with a comment naming D29's behaviour. It currently looks like a missed clause.
- `crates/engine/tests/runner/sio_events.rs:292` `ac13_placeholder_without_its_attachment_is_packet_invalid` has no clause letter, so `ac13_c` filters do not find it. Rename it `ac13_c_placeholder_without_its_attachment_is_packet_invalid`; AC-13.c is the `sio.packet_invalid` clause.

### P3-5 `docs/knowledge` facts already stale before M8A, to fix while T17 edits these files
- `modules/engine.md:260` names `Node::is_realtime`. This range renamed it `Node::is_skipped` (`run.rs:46`), fed by `send::skipped_kind`.
- `modules/model.md:39` says "`min_format_version` → 7 for any non-HTTP kind", and `:112` says `CURRENT_FORMAT_VERSION` is 7. Both have been wrong since M7B, and the value is now 9.
- `agents/planning/sendrook/ARCHITECTURE.md:60` `RequestKind = Http | GraphQL | WebSocket | Sse | Grpc` is missing `Mcp`. T17 should write `… | Grpc | Mcp | Socketio`.

## What T17 must say in `docs/knowledge/flows/live-session.md`
Title and intro: "live WebSocket / SSE / Socket.IO / GraphQL subscription / gRPC / MCP session". Socket.IO and graphql-ws are **dialects** of the WebSocket session (the same `Run`, slot, registry, log, history and reconnect), not new transports. The code map links `session/dialect.rs`, `session/socketio.rs` and `session/graphql_ws.rs`.
1. **Open:** the engine accepts `kind: socketio`, and `kind: graphql` only when `operation_type(query, operation_name)` is `Subscription`. `dialect::Kind::of` checks this before the network. A query or mutation → `send.kind_unsupported {kind: graphql}`. An unknown or ambiguous name → `graphql.operation_not_found {name}` (`""` when there are several operations and none is chosen). UI: `GraphqlEditor` reports the chosen operation through `setSubscription(requestId)`. `App.sendByKind` then sends Run/Mod+Enter to `stores/session.ts connect` (listen first, then `session_open`) instead of `request_send`, and Stop/Mod+. calls `session_close`.
2. **Prepare + setup:** after `prepare`, `dialect_setup` rewrites the **interpolated** `Prepared.request`:
   - graphql-ws: `Prepared.graphql_ws.url`, or the request URL when that is empty, with http→ws and https→wss. `Sec-WebSocket-Protocol` is `graphql-transport-ws, graphql-ws` (Auto) or the single chosen one. The lowered GraphQL JSON body becomes the `subscribe`/`start` payload, and the handshake has no body.
   - Socket.IO: the URL path is the namespace (`/` when empty). The path is replaced by `socketio.path` or `/socket.io/`. The user's query and params stay first, then `EIO=4&transport=websocket`. Any user `Sec-WebSocket-Protocol` is removed.
   - `init_payload`/`auth` must be blank or a JSON object, else `graphql.init_payload_invalid`/`sio.auth_invalid {line, column}`. This is checked before the network, the console entry ends as failed, and the server sees no handshake.
   - `init_payload` (`TemplateField::GraphqlInitPayload`) and `auth` (`SocketioAuth`) are interpolated with the same scope as the URL, including variables set by pre-request scripts.
3. **Handshake:** the same `connect_upgrade` as WebSocket (proxy CONNECT, TLS, `leftover` kept). A non-101 on Socket.IO → `sio.handshake_failed {status}`. graphql-ws picks legacy only when the 101 agrees `graphql-ws`; none agreed → graphql-transport-ws.
4. **Open is late:** `session_open` returns after the 101, but `SessionEvent::Open` waits for the application handshake. For graphql-ws that is `connection_ack`, after which the `subscribe`/`start` is sent and an info `open` row shows the subprotocol. For Socket.IO it is the CONNECT answer `40…{"sid"}`, which adds an info `open` row with `event` = namespace and preview = sid (`realtime-log-sio-open`). Refusals and timeouts end as `Closed {by: error}`, never as `Open`:
   - graphql-ws: `graphql.ack_timeout {ms}` (10 s), `graphql.subscription_rejected {code, reason}` (close 4400/4401/4403/4429), `graphql.subscription_error {message}`.
   - Socket.IO: `sio.open_invalid`, `sio.connect_error {message}` (`44`, no reconnect), `sio.connect_timeout {ms}` (the request timeout or 20 s; reconnects if on), `sio.ping_timeout {ms}` (pingInterval + pingTimeout; reconnects if on), `sio.packet_invalid {preview}`.
5. **Events / rows** (D7/D21 mapping):
   - SIO event → `kind: event`, `event` = name, preview = args array.
   - `43` → `kind: ack`, `ack_id`.
   - `2`/`3` → ping/pong, with the server's ping answered by `3` and logged only after CONNECT.
   - A binary event (`45…` + attachments) is one row with the attachments inlined (`{"_binary":{size, base64}}`); `session_message(seq)` returns the text packet.
   - An expired ack (10 s) is an info row with `event: "sio.ack_timeout"`, and the session stays open.
   - graphql-ws `next`/`data` → `kind: data`, `event` = type, `op_id`, preview = payload. `ping`/`ka` → ping, with `pong` answered on graphql-transport-ws. Every other frame → `text` with `event` = type.
   - `SessionMessage.{event, ack_id, op_id}` are new; `MessageLog` shows the event chip and `ack <id>`.
6. **Emit:** add a step for `session_emit {tabId, emit: SioEmit}` → `SessionHandle::emit` → `SessionCmd::Emit`. Ack ids count from 1 per connection (the dialect state is new on each reconnect). Errors, none of which writes anything: `sio.emit_invalid {reason: reserved|not_array|empty}` and `sio.payload_too_large {bytes, max}` (server `maxPayload`). `session_send` on a dialect → `session.cmd_unsupported {cmd: send}`. `emit` on WS/SSE/gRPC/MCP → `{cmd: emit}`. `emit` while reconnecting → `session.not_open`. Capability `allow-session-emit`.
7. **Reconnect:** Socket.IO uses `SocketioSpec.reconnect` (`None` = on) with the existing 1→30 s back-off, a new handshake and CONNECT with the same auth, and a new sid on the info row. A subscription never reconnects. A dialect connection lost without reconnect ends as `Closed {by: error}` (I/O error), not `by: server`. `41` from the server → `by: server`, no reconnect.
8. **Close:** `session_close` lets the dialect speak first: Socket.IO sends `41[/ns,]`, graphql-ws sends `complete` (legacy: `stop`) when it has subscribed. Then close 1000, drain for at most 1 s, `by: client`.
9. **History** (after T8): one entry per session. JSONL lines carry `event`/`ack_id`/`op_id`. The interpolated secrets of `init_payload`/`auth` are learnt before the first line, so the CONNECT and `connection_init` lines are masked, and the URL `token` query is masked by `console_redact::url`.
- **Want → touch:** add the row "Another protocol over WebSocket": a `Dialect` variant + a pure state machine in `session/<name>.rs` (`start/on_text/on_binary/on_emit/on_close/on_tick/deadline` → `Step {out, rows, event}`) + a `Setup` branch in `dialect_setup` + `Kind::of`. `drive`/`redial`/registry/history stay as they are. Add "A Socket.IO/graphql-ws limit": `SIO_*`/`GQL_*` consts.
- **Traps:**
  - `Open` comes after the app-level handshake, not after the 101; UI code waiting on `open` must allow up to 10 s.
  - The URL rewrite works on the interpolated URL; never rewrite the template.
  - The UI never builds frames or WS URLs (AR-04).
  - `isSubscription` is a module-level set filled by the mounted `GraphqlEditor`.
  - Adding fields to `Request`/`Prepared` grew the `prepare` future, which is why `send_one` boxes it (`0fc86f6a`: a debug test thread has a 2 MiB stack). Box any new large future on the send chain. This trap belongs in `modules/engine.md` › Traps as well.
- **Verify:** add these commands:
  - `cargo test -p sendrook-engine --features fixture --test runner -- gql_operation:: dialect_seam:: gql_subscription:: sio_session:: sio_events:: dialect_history:: dialect_skip::`. Without `--features fixture` these modules are compiled out.
  - `cargo test -p sendrook-engine --features fixture --lib -- session::socketio session::graphql_ws fixture::`
  - `cargo test -p sendrook-app --test run_ipc dialect_ipc::`
  - `cargo test -p sendrook-cli --test run_cli dialect_send::`
  - `cargo test -p <engine|cli|import|app> --features acceptance --test acceptance_m5a m8a::`
  - `pnpm -C app/ui test src/lib/components/protocols` (the `sio-*` and `graphql-subscribe` tests)
  - `pnpm -C app/ui test:acceptance tests/acceptance/m8a`
