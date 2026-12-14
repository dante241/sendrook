# Ship review M8B: correctness

Scope: `git diff 075a6da8..HEAD` (code, `agents/` excluded). Lens: MQTT protocol vs spec and contract clauses, codec shim, `stream_connect`, SOAP loader/envelope/fault/headers/export, format 10, skip codes, UI wiring. Known gate failures already being fixed (rustfmt, soap_send ac21_h, app ipc ac15_a, layering matrix, 7 UI acceptance tests) are not repeated here.

Checked and fine (no finding): codec framing (`read` leaves partial frames, consumes bad complete frames, 16 MiB cap before buffering, `read5` DISCONNECT without body/properties, 4-byte 3.1.1 CONNACK to a v5 CONNECT), v5 DISCONNECT write (`e0 00` / `e0 02 rr 00`), PacketIds (1.., skip in-flight, wrap to 1, never 0), v5 to 3.1.1 fallback once on `0x01`/`0x84` and remembered in `MqttMemory.v311`, CONNACK wait = `timeout_ms` (20 s on 0) with cancel, server DISCONNECT = `Closed{server}` without reconnect, ping timeout = 1.5 x keep-alive then `End{reconnect:true}`, user close writes DISCONNECT (will dropped), QoS 0/1/2 both directions within one connection, inbound QoS 2 logged once, `stream_connect` (default ports, IDN via the http(s) re-parse, userinfo stripped from origin and errors, CONNECT tunnel for `mqtt` too via `Alpn::None`, PAC/NO_PROXY see `http(s)://`, TLS config cache keyed by ALPN), WSDL `Location::join`/`../` to `workspace.path_outside`, D24 auth origins, size/doc limits, Fault 1.1/1.2 parse + 4096 cut, `soap.fault` pushed before history/report capture, SOAP auto headers override/disable in send + export (`soap_as_http`), `skipped_kind` (Soap none, Mqtt `mqtt`), format 10 only by kind, SoapEditor confirm only when the envelope differs from the last filled one, App routing (soap to `sendTab`, mqtt to composer), session store `session_publish/subscribe/unsubscribe` arg names match the Tauri commands.

## Findings

### F1 — P2 · AC-13 (D3 "QoS 0/1/2 đủ luồng … qua được nối lại"), MQTT 3.1.1 §4.3.3/§4.4, MQTT 5 §4.3.3/§4.4
`crates/engine/src/session/mqtt.rs:322-345` (`resend`) with `:665-680` (PubRec).
Evidence: an outbound QoS 2 publish stays in `unacked` after its PUBREC (only PUBCOMP or a refused PUBREC calls `done`). On reconnect with `session_present`, `resend` writes the whole `unacked` list as PUBLISH with `dup = 1`, including publishes whose PUBREL was already sent. The spec says the sender MUST NOT resend the PUBLISH once it sent PUBREL and must resend the PUBREL instead. A broker that already completed that packet id treats the duplicate PUBLISH as a new message: delivered twice, so exactly-once breaks.
Fix: record the PUBREC per entry (e.g. `unacked: Vec<(u16, MqttPublish, bool /* released */)>`, set on a successful PUBREC). In `resend`, write `Packet::PubRel { pkid, reason: 0 }` (row `sent`/`ack`/`PUBREL`) for released entries and the dup PUBLISH only for the rest.

### F2 — P2 · AC-13.f (clean start false + kept session), D3 "clean session/start", MQTT 5 §3.1.2.11.2
`crates/engine/src/session/mqtt.rs:42-71` (`Connect::new` ignores `spec.session_expiry_s`), `crates/engine/src/session/mqtt/codec.rs:409-428` (`to5` Connect: `ConnectProperties::new()`, session expiry never set).
Evidence: `MqttSpec.session_expiry_s` (model, "v5 only") is read nowhere in the engine (grep shows only the model and the fixture/codec literal `session_expiry_interval: None`). In MQTT 5, an absent Session Expiry Interval means 0, so the broker ends the session when the connection closes, whatever Clean Start says. With the default v5, `clean_start: false` therefore never gives `session_present = 1` on Mosquitto/EMQX/HiveMQ: no subscription kept, every QoS 1/2 publish in flight is reported `mqtt.publish_lost` instead of being resent. AC-13.f passes only because the fixture keeps sessions regardless of expiry. A user-set `session_expiry_s` is silently dropped.
Fix: carry `session_expiry_s` into `Connect` and write it as `ConnectProperties.session_expiry_interval` on v5 (3.1.1 has none). Either document a default for `clean_start: false` without a value (e.g. `u32::MAX` or a fixed value) or have `Connect::new` treat `clean_start: false` + v5 + no expiry as needing one. Make the fixture honour expiry 0 so the test pins it.

### F3 — P2 · AC-13 (keep-alive), MQTT 5 §3.2.2.3.14 ("Client MUST use this value")
`crates/engine/src/session/mqtt/codec.rs:238-243` (`from5` ConnAck keeps only `assigned_client_identifier`), `crates/engine/src/session/mqtt.rs:214` (`keep_alive` = the CONNECT value).
Evidence: a v5 broker that caps keep-alive (Server Keep Alive in CONNACK, e.g. EMQX `server_keepalive`, Azure Event Grid, HiveMQ max) expects PINGREQ within its value. The client keeps pinging after its own `keep_alive_s` (60 by default). If the server value is below 2/3 of that, the broker closes for keep-alive timeout during quiet periods (1.5 x server value), and the session flaps through reconnects.
Fix: add `server_keep_alive: Option<u16>` to `Packet::ConnAck` and fill it from `ConnAckProperties`. In `connack`, set `MqttState.keep_alive` from it when present, and show it in the CONNACK summary/handshake properties.

### F4 — P2 · AC-10.h (`mqtt.filter_invalid`, "broker không nhận gói"), AC-07 (check before the network), AC-24.e/j (UI does not check filters)
`crates/engine/src/session/mqtt.rs:56-58` (`Connect::new` checks only the QoS of `spec.subscriptions`), `:310-317` (`restart` subscribes them unchecked).
Evidence: the UI saves a filter into `mqtt.subscriptions` without checking it (`MqttSubscriptions.add` calls `onchange` before and regardless of the live `subscribe`; AC-24.j says the UI must not check). A file edit can do the same. A saved `sens+ors`, `sensors/#/x` or `""` is then sent in the SUBSCRIBE right after every CONNACK. A 3.1.1 broker (and Mosquitto on v5) drops the connection on a malformed filter, `End::Dropped` triggers a reconnect, and the same SUBSCRIBE goes out again: a reconnect loop for as long as the session is open, with `Open`/`Reconnecting` churn and one console entry per attempt. The live path checks filters (`on_subscribe`); the spec path skips that check.
Fix: in `Connect::new`, check each `spec.subscriptions` filter with `topic_filter` and return `EngineError::MqttFilterInvalid { filter }` before the network (like the will topic).

### F5 — P2 · Goal ("broker khởi động lại → tự nối lại và subscribe lại"), D3 (two carriers, same reconnect), AC-09.f/g (`Sensors ws`)
`crates/engine/src/session.rs:1352-1371` (WS pump `Message::Close` branch; only `Dialect::Socketio` maps to `End::Dropped` at `:1362`).
Evidence: for MQTT over `ws(s)://`, a WebSocket close frame from the broker (graceful broker restart/shutdown, a 3.1.1 broker dropping the client, which has no DISCONNECT to send) returns `End::Closed(.., CloseBy::Server)`, so the session ends with no reconnect. The same event on `mqtt(s)://` (TCP FIN, `pump_stream` `Ok(0)`) is `End::Dropped` and reconnects, and so does Socket.IO (the comment there gives the same reason). For MQTT the server-initiated end is the MQTT DISCONNECT packet, which `on_packet` already maps to `Closed{server}` without reconnect.
Fix: treat `Dialect::Mqtt(_)` like Socket.IO in that branch: `if matches!(self.dialect, Dialect::Socketio(_) | Dialect::Mqtt(_)) && self.reconnect { return End::Dropped; }`.

### F6 — P2 · AC-07.e (spec subscriptions subscribed after `Open`), D3 (clean start false)
`crates/engine/src/session/mqtt.rs:273-277` (`start`: `mem::take(&mut self.subscriptions)` then `resend` when `session_present`).
Evidence: on the session's first connection with `clean_start: false`, a broker still holding an older session (3.1.1 `clean_session = 0` keeps it by default; v5 once F2 is fixed) answers `session_present = 1`. `start` then drops the spec's filters without subscribing them. Filters added to the request since that older session (or after a broker-side unsubscribe) are never subscribed in this session, and no row or error shows it. `MqttMemory.subs` is empty on the first connection, so a later clean reconnect cannot restore them either until one happens. The "no resubscribe" rule of AC-13.f only applies to reconnects within one `Run`.
Fix: on the first connection of a `Run` (e.g. `!memory.opened` or `self.subs.is_empty() && memory empty`), subscribe the spec filters even when `session_present` (SUBSCRIBE is idempotent and replaces the QoS). Keep `resend` only for in-run reconnects.

### F7 — P2 · AC-17 (loader on remote input), "no panic on network input"
`crates/soap/src/wsdl/dom.rs:77-120` (`read` builds an unbounded-depth tree), `crates/soap/src/wsdl.rs:482-496` (`collect_imports` recursion), recursive drop of `Node.children`, `xsd.rs` `Form::collect` recursion.
Evidence: `dom::read` has no element-depth cap. A WSDL or XSD fetched from a server (or a workspace file) with about 30,000 nested elements (roughly 200 KB, far below `WSDL_MAX_BYTES`) makes `collect_imports` recurse once per level, and dropping the tree recurses the same way. That runs on a 2 MiB tokio worker stack (no custom stack size in engine/app), overflows it and aborts the whole app process: no `soap.wsdl_invalid`, and the user loses the session. `soap_operations` reaches it with one Load click.
Fix: track `stack.len()` in `dom::read` and return `pos.invalid("elements nested deeper than N")` (e.g. N = 256) when a Start pushes past it. That bounds every later recursion (collect_imports, absorb/collect, drop).

### F8 — P3 · AC-18 (skeleton depth 3), unbounded growth
`crates/soap/src/envelope.rs:155-172` (`element`/`decl` recursion).
Evidence: depth is capped at 3, but breadth is not. A complex type with N complex children of complex types (recursive or not) emits about N^3 lines. N=200 gives about 8M lines (hundreds of MB) in one `String`, built on `soap_envelope`, and the UI then pushes it into CodeMirror and `request_edit`. Nothing bounds the output.
Fix: cap the output (e.g. stop expanding into `<x/>` once `out.len()` passes 1 MiB, or count elements) and keep the envelope valid XML.

### F9 — P3 · AC-17.e ("mỗi location nạp một lần")
`crates/soap/src/wsdl.rs:91-97` (`Loader::new` keeps the root as given), `:47-66` (`join` normalises import targets).
Evidence: import targets of `Location::File` are normalised (`./`, `..`, empty segments removed), but the root is not. With `soap.wsdl: ./wsdl/currency.wsdl` (or `wsdl//currency.wsdl`), an import cycle back to `currency.wsdl` joins to `wsdl/currency.wsdl`, which is not in `seen`, so the root is fetched and added twice. `Wsdl::build` then pushes every service twice, and the tree shows duplicate `CurrencyConverter` services.
Fix: normalise a `File` root in `Loader::new` with the same segment logic as `join` (e.g. `Location::File(String::new()).join(path)`), and use the normalised form for the cache key too.

### F10 — P3 · AC-11.f ("lệnh `publish` trả `Ok` khi gói đã ghi")
`crates/engine/src/session.rs:941-959` (`Run::answer`).
Evidence: `answer` sends `reply Ok(())` after `self.step(..)` even when `step` returned `Some(End::Dropped)` because the write failed. A publish, subscribe or unsubscribe on a connection that just died reports success: a QoS 0 publish is lost silently, and QoS 1/2 later shows only as `mqtt.publish_lost` or a resend. The plain WebSocket `Send` path answers `Err(SessionNotOpen)` in the same situation.
Fix: `let end = self.step(..).await; let _ = reply.send(match end { Some(End::Dropped) => Err(EngineError::SessionNotOpen), _ => Ok(()) }); end`.

### F11 — P3 · D3 / AC-12.e (receive topic alias), MQTT 5 §3.1.2.11.5, §3.3.2.3.4
`crates/engine/src/session/mqtt/codec.rs:420` (`topic_alias_max: Some(0)`), `crates/engine/src/session/mqtt.rs:766-783` (`topic`).
Evidence: the CONNECT announces Topic Alias Maximum 0, which tells a compliant broker never to send aliases. Receiving aliases (scope row "topic alias nhận", AC-12.e) therefore only works with the fixture, which ignores the property. Conversely, `topic()` accepts any alias value (including 0 and values above the announced max) instead of treating it as a protocol error. This follows the contract text ("CONNECT gửi `topic_alias_max: 0`"), but the contract contradicts itself.
Fix: announce a real maximum (e.g. 16 or 1024, which also bounds `aliases`) and reject `alias == 0 || alias > max` with `mqtt.packet_invalid`. Or drop "alias nhận" from scope and say so.

### F12 — P3 · AC-23.c (Load with the new WSDL)
`app/ui/src/lib/stores/soap.ts:19-31` (`loadOperations`).
Evidence: a pending non-refresh load is reused regardless of `draft`. If the user changes `soap-wsdl` and presses Load while the previous load is still running, the call returns the old promise, so the tree shows the previous WSDL's services and the new location is not fetched until another Load.
Fix: key the in-flight map by `(id, draft?.soap?.wsdl)` or only share when the WSDL is unchanged.

## Counts
P1: 0 · P2: 7 (F1–F7) · P3: 5 (F8–F12)
