# M8A ship review: correctness and AC trace

Range: `a8af5f95..a62b87a7` (committed code only). T8 (history) and T15 (live IPC) are still in the working tree, so AC-15 and the run_ipc half of AC-19 are reported as "pending", not as defects. T16 (fidelity and responsive capture) has not landed either. Tests were not run (read-only review). Each finding comes from reading the code, the contract and the pinned tests.

Counts: **P1 1 · P2 2 · P3 6**

## Findings

### P1-1 The `file` row `size` leaves out the attachment bytes, which breaks AC-13 and its pinned acceptance test
- Where: `crates/engine/src/session.rs:610` (`self.logged(row.dir, row.kind, false, Bytes::from(row.raw), tags)`) together with `:541` (`size: data.len() as u64`). `crates/engine/src/session/socketio.rs:275` passes only `binary.raw`, the text packet, to `received()`. The attachment byte count (`binary.bytes`, counted at `:254`) is thrown away.
- The open point is **confirmed**. For `451-/admin,["file",{"_placeholder":true,"num":0}]` plus `[1,2,3]`, the row's `size` is `FILE_PACKET.len()` (51). The AC-13 table row says `size` must be "3 + độ dài phần chữ" (3 plus the text length, 54). `crates/engine/tests/acceptance_m5a/m8a/sio_binary.rs:20` pins `assert_eq!(file.size, 3 + FILE_PACKET.len() as u64)`, so `m8a::sio_binary::ac13_a_binary_event_one_row` fails at HEAD. As a result the AC-25 gate (`cargo test --workspace --all-features`) cannot be green. The T7 tests (`runner/sio_events.rs:268-290`, `session/socketio/tests.rs:197`) never assert `size`, which is why T7 passed its own verify. STATE.md already notes the gap ("AC-13 size file row (3+len) chưa assert (T7)").
- User impact: the Size column of `MessageLog` (`MessageLog.svelte:323` `formatSize(m.size)`) shows the text length for a binary event, so a 16 MiB upload reads as about 50 B.
- Fix: carry the wire size on the row.
  1. Add `pub size: u64` to `dialect::Row`. Set it to `raw.len()` in `row()`/`send()`. In `SioState::attached` set it to `raw.len() + binary.bytes` (pass `binary.bytes` into `received`).
  2. Add `size: Option<u64>` to `Tags` and use it in `logged` (`size: tags.size.unwrap_or(data.len() as u64)`).
  3. Add a `size` assert to the T7 lib test `binary_event_inlines_its_attachments_into_one_row`.

### P2-1 With protocol `Legacy` and no subprotocol in the 101, the client speaks graphql-transport-ws
- Where: `crates/engine/src/session.rs:1268` reads `let legacy = subprotocol.as_deref() == Some("graphql-ws");`. `Setup::GraphqlWs` (`:436`) drops `spec.protocol`.
- What goes wrong: the user set `graphql_ws.protocol: legacy`, so only `graphql-ws` is offered. If the server or a proxy answers 101 without `Sec-WebSocket-Protocol` (allowed; `connect_upgrade` accepts it), the state machine sends `{"type":"subscribe",...}` to a subscriptions-transport-ws server. That server does not know `subscribe`, so the session ends in an `error` frame or never streams. The rule "no subprotocol → graphql-transport-ws" (D5, AC-06.e) is about `Auto`. An explicit choice should win. Not tested: AC-06.e is tested only with `Auto`.
- Fix: put `protocol: GraphqlWsProtocol` into `Setup::GraphqlWs`, then use `let legacy = match subprotocol.as_deref() { Some(p) => p == "graphql-ws", None => protocol == GraphqlWsProtocol::Legacy };`. Add a runner test with `GqlOptions { accept: vec![] }` and `Legacy` that expects a `start` frame.

### P2-2 A Socket.IO server's WebSocket close frame ends the session instead of reconnecting
- Where: `crates/engine/src/session.rs:912-926`. `Message::Close` returns `End::Closed(code, reason, CloseBy::Server)` for every dialect. `server_close` only maps graphql-ws codes.
- What goes wrong: D6 says "mất transport → nối lại (mặc định bật)" (a lost transport reconnects, on by default), and only a server `41` means `Closed {by: server}`. A graceful Socket.IO restart (`io.close()`, a deploy, a load balancer sending 1001 Going Away) closes the WebSocket with a close frame and no `41`. socket.io-client treats that as "transport close" and reconnects. Sendrook ends the session, so the phase goal ("server khởi động lại → tự nối lại", the server restarts and the client reconnects) only works when the TCP connection is dropped. The fixture `kill()` aborts the task (`fixture.rs:181-191`) and sends no close frame, so AC-14.a passes but this path is not tested.
- Fix: in the `Message::Close` arm, when the dialect is `Socketio`, `self.reconnect` is true and `server_close` is `None`, log the close row and return `End::Dropped`. Add a fixture option, or a test, that closes with 1001.

### P3-1 `is_subscription` and `Kind::of` disagree on `operation_name: ""`
- `send.rs:60` passes `operation_name.as_deref()` unchanged, while `session/dialect.rs:45` filters out the empty name. With a single `subscription` document and `operation_name: ''` (a hand-edited YAML file; importers and the UI never write `""`), `send` and runner/load/monitor treat it as not a subscription and POST it over HTTP, while `open_session` treats it as one. D28 says "only `Ok(Subscription)` is a subscription", and the two paths should agree.
- Fix: one shared helper, `fn chosen_operation(request) -> Result<OperationType, _>`, with the `filter(|n| !n.is_empty())`, used by both.

### P3-2 graphql-ws close codes outside 4400/4401/4403/4429 are reported as a normal server close
- `dialect.rs:221-231`. graphql-ws also closes with 4500 (internal error, the reason holds the message), 4408 (init timeout), 4409 (subscriber already exists) and 4499 (terminated). These end as `CloseBy::Server`, so the pane shows a plain close and no coded error. This is outside the letter of D5, so P3.
- Fix: map any `4400..=4999` close to `graphql.subscription_rejected {code, reason}`, or keep the four but cover 4500.

### P3-3 Reconnect back-off resets after every successful upgrade, even when Socket.IO CONNECT never succeeds
- `session.rs:712`: `redial` starts `attempt` at 0 on every call. A server that upgrades the WebSocket but times out or ignores `40` (`sio.connect_timeout`, `reconnect: true`) is redialed every `connect_wait + 1 s` forever. The 1→30 s back-off of D16 never grows.
- Fix: keep the attempt count in `Run` and reset it only on `DialectEvent::Open`.

### P3-4 Pending Socket.IO acks are dropped without a timeout row on reconnect
- `drive` swaps in a fresh `SioState` (`session.rs:659`), so `acks` awaiting an answer disappear. The user never sees `sio.ack_timeout` for an emit that was lost when the connection dropped.
- Fix: on `End::Dropped`, emit `info`/`ack`/`sio.ack_timeout` rows for the pending ids, or document that this is intended.

### P3-5 `graphql_ws.url` does not replace "the whole URL": request param rows are still appended
- `session.rs` `dialect_setup` swaps `request.url` but keeps `request.params`. `sendrook_http::request_url` (`crates/http/src/lib.rs:785-796`) then appends them to the custom ws URL. The contract wording is "Prepared.graphql_ws.url nếu khác rỗng thay cả URL" (it replaces the whole URL when non-empty). The tests use URLs without params. Low confidence that this is unintended: it may be the desired auth carry-over.
- Fix: decide, and either clear `request.params` when the override is set or reword the contract and add a test.

### P3-6 The "editor foot" region reason still says "subscription hint"
- `tools/fidelity/screens.json` (HEAD, `graphql-light/dark` → `regions[6]`): "variables and subscription hint under the editor…". It is a region pair, not a mask, so AC-23.b holds as written, but a grep-style check for the string would flag it, and no committed test pins AC-23.b. T16's compare run is the only automated check.
- Fix: reword the reason to "variables and subscription footer…" when T16 re-captures.

## Checked areas with no defect found
- **graphql-transport-ws state machine.** `connection_init` with or without `payload` (template already interpolated and checked as an object before the network). `subscribe` id `"1"` is sent only after `connection_ack`. `Open` comes only on ack. Server `ping` gets a `pong`. `next` gives a `data` row with `op_id` and the one-line `payload`. Server `complete` gives `Closed {by: server}` plus close 1000. `error` gives `graphql.subscription_error` with `message` (array joined by `; `). Ack timeout is exactly `GQL_ACK_WAIT` from `start`, gives `graphql.ack_timeout {ms:"10000"}` and close 1000. User Stop sends `complete` then close with the user code (default 1000). Subscriptions never reconnect (`reconnect=false` for `Graphql`; a dropped connection gives `CloseBy::Error`).
- **Legacy.** `start`/`stop`, `ka` gives a Ping row, `connection_error` gives `subscription_error` with `payload.message`.
- **Socket.IO packet codec.** `parse()` handles type 0–6, `N-` attachments only for 5/6, `/ns,` prefix, digit ack id, optional JSON. A namespace other than the session's is ignored. `4zz` gives `sio.packet_invalid` with a 64-char preview and no reconnect. Emit encoding: `42[/ns,][id]["name",…args as typed]`; reserved, `not_array` and `empty` are checked before anything is sent. `maxPayload` is checked on the full EIO frame. The ack counter goes up only for ack emits that were sent. `43` clears the pending ack and logs `ack_id`. Server-requested `42/ns,7[...]` is logged with `ack_id` 7 and gets no answer. Binary `45`/`46` collects attachments (≤64, ≤16 MiB gives `ws.message_too_large`). A placeholder with no attachment gives `packet_invalid`. EIO `2` gets `3` (rows only after Open), and the ping timer is `pingInterval+pingTimeout` from `0{}` and from each `2`. The connect timer is `timeout_ms`, or 20 s when it is 0. Timeouts reconnect when on and close by error when off. `44` gives `connect_error` with no reconnect. `41` gives `Closed {by: server}`. User close sends `41[/ns,]` then 1000.
- **`operation_type` lexer.** Handles comments, strings with escapes, block strings with `\"""`, fragments, shorthand, variable defaults with objects, directives, `extend type Subscription`, and unterminated strings with no slice panic. A name lookup on a missing or ambiguous name gives `operation_not_found {name}` (`""` when there is no name).
- **Format 9.** `CURRENT_FORMAT_VERSION=9`. `Socketio.min_format_version()=Some(9)`. `uses_graphql_ws` ignores kind. `save_with` only `max`es on `ws.format_version.max(index.3)`, so the version never lowers.
- **Import.** v5 `meta.id` and v4 `_id` with the `socketio-req_` prefix are mapped before the `_type` dispatch (so no `resource_skipped`). Path, listeners, one `SavedEmit` (json and text args, bad JSON gives a string plus `import.value_coerced{location}`), and disabled headers all map.
- **Runner/CLI skip.** `skipped_kind` drives runs, load tests and monitors. `run_scoped` refuses `Socketio` and subscriptions before any network call (`SendSubscriptionUnsupported` → `send.kind_unsupported{kind:graphql_subscription}`). Export lists include Socketio.
- **Dependencies (AC-25.b/c/d).** `Cargo.lock` is unchanged. `crates/http/src` and `layering.rs` are unchanged. No new `tests/*.rs` binary.

## AC clause trace (AC-01..AC-24)

Coverage key: **S** = strong (exact assert on the clause), **W** = weak (partial or indirect), **—** = untested, **pend** = the task has not landed.

| AC | Code | Tests (engine runner / lib · acceptance) | Coverage, gaps |
|----|------|------------------------------------------|----------------|
| 01.a–g | `model/protocol.rs` (+99), `model/lib.rs` Request fields after `mcp` | `model/tests/m3_model/m8a.rs` ac01_a–g · `acceptance_m5a/m8a/model.rs` ac01_a–g | S |
| 01.h | `app/ui/src/lib/bindings.ts`, `lib.rs` specta | `app/src-tauri/tests/bindings.rs` M8A_TYPES/COMMANDS | S |
| 02.a–e,g | `workspace/lib.rs:404-412,1523` | `workspace/.../format_dialects.rs` ac02_a–g · `m8a/format.rs`, `codes_m4c/m8a.rs` ac02_e | S |
| 02.f | old pins moved to the constant (`m7a.rs`, `m7b.rs`, `format_rpc.rs`, `m7b/format.rs`, `m2_model.rs`, `scripts_types.rs`) | the same files | S |
| 03.a–d | `model/edit.rs` change_kind, `new_of_kind` | `m3_model/m8a.rs` ac03_a–d · `m8a/kinds.rs` | S |
| 03.e | app `item_create`, `request_edit` | `app/.../m8a/kinds.rs` ac03_e (2 tests) | S |
| 03.f–g | `Sidebar.svelte`, `commands.ts`, `method.ts` `socketio:['m-stream','SIO']` | `sio-kinds.test.ts`, `ui/tests/acceptance/m8a/kinds.test.ts`, `m2/palette.test.ts` | S |
| 03.h | native menu | manual | [manual] |
| 04.a–f,h | `engine/graphql.rs` `operation_type`/`operations`/`tokens` | `runner/gql_operation.rs` (13 tests) · `m8a/operation.rs` | S. Edges not tested: variable defaults with `{}`, directives, an unterminated block string |
| 04.g | `dialect.rs:30-53` `Kind::of` | `dialect_seam.rs` ac04_g · `m8a/operation.rs` ac04_g | S |
| 05.a | `session.rs` `dialect_setup` (ws_scheme, `offered`) | `dialect_seam.rs` ac05_a · `gql_modern.rs` ac05_a | S |
| 05.b–f | `graphql_ws.rs` start/on_text/on_close; `session.rs` Close arm | `gql_subscription.rs` ac05_b_to_f · lib `graphql_ws/tests.rs` · `gql_modern.rs` | S. Event order is Message(subscribe) **before** `Open` (the AC prose says Open then subscribe; this is not observable on the wire) |
| 05.g–i | complete gives End(Server); ping gives pong; Send gives cmd_unsupported | gql_subscription ac05_g/h/i · gql_modern | S |
| 05.j | real Hasura/Apollo server | manual | [manual] |
| 06.a | `offered()` | dialect_seam ac06_a · gql_legacy ac06_a | S |
| 06.b–d,f | legacy branch of `graphql_ws.rs` | gql_subscription ac06_b_c_d, ac06_f · gql_legacy | S |
| 06.e | `session.rs:1268` | gql_subscription ac06_e · gql_legacy ac06_e | S for `Auto` only. **— for Legacy/TransportWs with no subprotocol (P2-1)** |
| 07.a | `dialect.rs:221` `server_close` | gql_subscription ac07_a · gql_errors ac07_a | W: only 4403 tested; **4400/4401/4429 untested** |
| 07.b | `on_tick` + `GQL_ACK_WAIT` | ac07_b (both suites, 9.9–11 s window) | S |
| 07.c–g | `message()`; prepare `graphql.variables_invalid`; `json_object`; `Kind::of` | gql_subscription, dialect_seam ac07_d–f, gql_errors ac07_c–g | S |
| 07.h | `session.rs:677-687` Dropped gives Error | gql_subscription ac07_h · gql_errors ac07_h | S |
| 08.a–e | `dialect_setup`, `sio_url`, shared `prepare` (proxy, TLS, scripts) | `dialect_seam.rs` ac08_a (2), ac08_b, ac08_c, ac08_d_e · `m8a/handshake.rs` · sio_session/gql_subscription ac08_e | S. P3-5: a `graphql_ws.url` override plus param rows is untested |
| 09.a–b | `sio_url`, params `EIO`/`transport`, Sec-WebSocket-Protocol removed | dialect_seam · `sio_connect.rs` ac09_a/b | S |
| 09.c–e,g | `on_open`, `on_packet` 0/4 | sio_session ac09_c/d/e/g · sio_connect | S |
| 09.f | `session.rs` `HttpError::WsHandshake` → `SioHandshakeFailed` | sio_connect ac09_f | S |
| 09.h | `json_object` → `SioAuthInvalid` | sio_connect ac09_h, dialect_seam | S |
| 09.i | real server behind a proxy | manual | [manual] |
| 10.a–d | `on_text` `2`, `on_tick` ping_due | sio_session ac10_a–d · sio_heartbeat | S |
| (D29) | connect timeout | sio_session `connect_wait_expiry_…`, lib `connect_wait_expires…` | S |
| 11.a–f | `on_emit`, `received` | `sio_events.rs` ac11_a–f · `sio_emit.rs` | S |
| 11.g–h | `refused()`, `Dialect::on_emit`, grpc/mcp Emit arms | sio_emit ac11_g/h, dialect_seam | S |
| 12.a–d | `next_ack`, `acks`, `on_tick` timeout row | sio_events ac12_* · `sio_ack.rs` | S |
| 13.a | `attached`/`inline` | sio_events ac13_a_b (preview only) · **`sio_binary.rs:20` asserts `size` = 3+text and fails (P1-1)** | **FAIL** at HEAD |
| 13.b–c | raw = packet text; `invalid()` | sio_events, sio_binary ac13_b/c, lib tests | S. Binary ack `46`, the >64-attachment limit and the 16 MiB attachment limit are untested |
| 14.a–d | `redial`, `on_packet` `41`, `on_close` | sio_session · `sio_reconnect.rs` | S for TCP drop only. **— for a server close frame (P2-2)** |
| 15.a–f | `session/history.rs` unchanged at HEAD | `runner/dialect_history.rs` is a 1-line stub · `m8a/history.rs` (T0a) | **pend T8**: JSONL has no `event`/`ack_id`/`op_id` yet. Not judged |
| 16.a–b | `run_scoped` refusal; CLI exit | `cli/tests/run_cli/dialect_send.rs`, `cli/.../m8a/cli.rs`, `codes_m4c` ac16_a | S |
| 16.c–f | `is_subscription`/`skipped_kind`, `run.rs` Node.skip, `load.rs` | `dialect_skip.rs` ac16_c–e · `m8a/skip.rs` ac16_c–f | S. Empty `operation_name` mismatch (P3-1) untested |
| 17.a–g | `insomnia.rs` `socketio`/`emit` | `import/tests/format/m8a.rs` · `import/.../m8a/interop.rs` ac17_a–g | S |
| 18.a–c | `har.rs` `kind_skipped`, `export.rs` `check_exportable` | dialect_skip ac18_a–c · `m8a/interop.rs` | S |
| 19.a–e | `commands/session.rs` `session_emit`, capability, build.rs | `app/.../m8a/ipc.rs` ac19_a–e (T0b) · `bindings.rs` ac19_d | code S. **run_ipc `dialect_ipc.rs` pend T15** (1-line stub at HEAD) |
| 20.a–i | `RealtimeEditor`, `Composer`, `ConnectionCard`, `MessageLog`, `stores/session.ts` `emit` | `sio-editor.test.ts` · `ui/tests/acceptance/m8a/realtime-sio.test.ts` | S. Code read: namespace from the last info `open` row; `connection-ping` hidden for SIO |
| 21.a–g | `GraphqlEditor.svelte` (runLabel, showLog, wsSettings, closeError), `App.svelte` `sendByKind` | `graphql-subscribe.test.ts` · `ui/tests/acceptance/m8a/graphql-subscribe.test.ts` | S. The UI picks subscription vs query with its own CodeMirror parser; if it ever disagrees with the engine, the engine refuses with a coded error, so the mismatch is not silent |
| 22.a–c | `locales/{en,vi}/{protocols,errors,sidebar,palette}.ftl` | `cargo test -p sendrook-i18n`, `codes_m4c/m8a.rs` ac22_b, `m8a/i18n.test.ts` | S. All 17 new codes have en and vi keys (checked by grep) |
| 22.d–e | `contrast.test.ts` (+20), no-hardcoded-style | the same | S |
| 22.f | full-screen scan for leftover English | manual | [manual] |
| 23.a | fidelity capture | `compare.py` | **pend T16** |
| 23.b–c | `screens.json` @HEAD: 0 masks with `"phase":"M8"`, 6 with `M8B` and the new reason, subscription-hint masks removed | no committed automated check for b/c | W (P3-6 wording) |
| 23.d–e | `dev/fixture.test.ts`, `design-fixture-screens.test.ts`, `m4r/fixture.test.ts` | the same | S |
| 24.a | `responsive.js` lists the 4 screens | `responsive.js --check` | **pend T16** |
| 24.b | `message-log-event` `title`, `sio-namespace` `title` | `sio-editor.test.ts:540` ac24_b | S |

### Weak or untested clauses (summary)
- **AC-13.a fails** (P1-1). Binary ack (`46`) and both attachment limits are untested.
- **AC-07.a** covers only 4403. 4400/4401/4429 have no test (`server_close` has no unit test).
- **AC-06.e** is tested only with `Auto`. Legacy/TransportWs with no subprotocol is untested and wrong (P2-1).
- **AC-14.a** covers only a TCP drop. A server close frame is untested and does not reconnect (P2-2).
- **AC-16 / D28**: `operation_name: ""` is untested and inconsistent (P3-1).
- **AC-08.a**: the `graphql_ws.url` override with param rows is untested (P3-5).
- **AC-23.b/c** have no automated check outside the T16 capture. **AC-15**, the run_ipc half of **AC-19**, **AC-23.a** and **AC-24.a** are pending (T8, T15, T16).
