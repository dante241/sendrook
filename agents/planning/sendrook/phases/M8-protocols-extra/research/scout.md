# M8-protocols-extra — scout (2026-12-14)

Scope: UC55 MQTT (pub/sub, QoS, retained), Socket.IO (emit/on, namespace), SOAP/WSDL (load WSDL, build envelope)
`agents/planning/sendrook/REQUIREMENTS.md:119`; UC65 GraphQL subscription over WS (graphql-ws /
subscriptions-transport-ws) `REQUIREMENTS.md:129`. Roadmap: needs M7A `agents/planning/sendrook/ROADMAP.md:32`;
contract "M7A → M7B, M8" `ROADMAP.md:76`. Handed over from M7A: `M7A-CONTEXT.md:11-12,366,368,392 (D7),404 (D19)`;
from M7B: `M7B-CONTEXT.md:375`.

## 1. What M7A/M7B already give M8

| Asset | Where | What M8 does with it |
|---|---|---|
| `RequestKind {Http, Graphql, Websocket, Sse, Grpc, Mcp}` + `min_format_version` (7 / 8) | `crates/model/src/protocol.rs:12-35` | Add `Mqtt`, `SocketIo`, `Soap` → `Some(9)` (and `Some(10)` if split, see §4). GraphQL subscription keeps `Graphql` (no new kind). |
| `Request.{kind, realtime, grpc, mcp}` | `crates/model/src/lib.rs:325-346` | Add `mqtt: Option<MqttSpec>`, `socketio: Option<SocketIoSpec>`, `soap: Option<SoapSpec>`, following the `grpc`/`mcp` pattern (written after `realtime`, M7B AC-01 `M7B-CONTEXT.md:52`). |
| `RealtimeSpec {messages, ping_interval_s, reconnect, extra}`, `SavedMessage`, `MessageFormat {Text, Json, Binary}` | `protocol.rs:244-275` | Reuse for saved MQTT publishes / Socket.IO emits (add topic/event + QoS/retain fields, or a per-kind spec). |
| `SessionEvent {Open, Message, Reconnecting, Closed, Status, Ready}` | `protocol.rs:291-311` | MQTT CONNACK → `Open` (or `Ready`); SUBACK/PUBACK → `Message` of `MessageDir::Info`. |
| `SessionHandshake`, `SessionMessage {seq, dir, at_unix_us, kind, preview, size, sse_event, sse_id, rpc}` | `protocol.rs:316-347` | Add optional fields `topic`/`qos`/`retain` (MQTT) and `event`/`namespace`/`ack_id` (Socket.IO), like `rpc` was added for MCP. |
| `MessageKind` (… `Data`, `Rpc`, `Stderr`) | `protocol.rs:388-410` | Add e.g. `Publish`, `Emit`, `Ack`; graphql-ws `next`/`complete` can be `Text` + info. |
| `SessionCmd {Send, Close, EndStream}`, `OutgoingMessage {format, text}` | `protocol.rs:423-440` | Add `Subscribe{topic, qos}` / `Unsubscribe`, `Publish{topic, qos, retain}`, `Emit{event, ns, ack}`. |
| Session registry `Registry` (claim/cmds/log/release/mcp), log limits 5 000 msgs / 32 MiB, preview 64 KiB, message ≤ 2 MiB, back-off 1…30 s | `crates/engine/src/session.rs:1-3,42-53,152-230` | The new drivers plug in exactly like `crate::grpc::open` `grpc.rs:473` and `crate::mcp::open` `mcp.rs:533`. |
| `Engine::open_session` kind dispatch | `session.rs:749-775` | Add arms; today `Graphql` → `SendKindUnsupported` (`session.rs:765-768`), which M8 changes for subscription documents. |
| Shared send path: chain plan → prompts → trust gate `self.gate(&s, blocks, ctx.untrusted_scripts)` → `prepare` (secrets, pre-request scripts, auth, cookies) | `session.rs:838-865` | The trust gate and scripts are free for new kinds. The WS path already appends headers (`Last-Event-ID` example at `session.rs:866`). |
| Trust store / `workspace.trust_required` | `crates/engine/src/trust.rs:1-67`, `error.rs:467,724` | Unchanged. |
| WS transport `connect_upgrade(req, opts, cancel) -> Upgraded {sent, head, timing, tls_info, io, leftover}` | `crates/http/src/ws.rs:19-60` (only `ws`/`wss` accepted, `ws.rs:52`); `MAX_MESSAGE_BYTES` 16 MiB `ws.rs:140` | Reuse as is for graphql-ws, Socket.IO (EIO=4 websocket) and MQTT-over-WS (subprotocol `mqtt`). |
| Raw connect: `connect::open(url, settings, opts, alpn)` (proxy routes, PAC, CONNECT tunnel, TLS), `connect::tcp` | `crates/http/src/connect.rs:35-60,316` — `pub(crate)` | MQTT needs a public `mqtt(s)://` entry point, as M7B added `h2_connect` (`crates/http/src/h2.rs:34`, re-exported `lib.rs:39`). Note: `https` is matched on `"https"`/`"wss"` only (`connect.rs:49`); `mqtts` must be added. |
| SSE parser, `send_streaming` | `crates/http/src/sse.rs`, `stream.rs:33` | Not needed (Socket.IO polling is out of scope, see Decisions). |
| Session history: one masked entry per session | `crates/engine/src/session/history.rs:79` | Reuse for MQTT/SIO/graphql-ws sessions. SOAP uses the normal HTTP history. |
| Runner/load/monitor skip `run.kind_skipped`; CLI `send.kind_unsupported` | `run.rs:53-57`, `error.rs:620,762` | Apply to MQTT/SIO; SOAP can run in runner and CLI (it is plain HTTP). |
| Format rule: `format = max(min_format_version)`, never lowered; `PROTOCOLS_FORMAT_VERSION = 7`, `RPC_FORMAT_VERSION = 8` | `crates/workspace/src/lib.rs:47-53,385-406` (`kinds_format_version`) | Add a `9` const (M7B precedent: `CURRENT_FORMAT_VERSION + 1` → read-only + `workspace.format_too_new`, `M7B-CONTEXT.md:53`). |
| Layering test | `crates/engine/tests/layering.rs:93-134` | New crates must be added (e.g. `sendrook-soap: {model}`). |
| UI: `MessageLog.svelte`, `RealtimeEditor.svelte`, `stores/session.ts` (listens on `session://<tab_id>` before `session_open`) | `app/ui/src/lib/components/protocols/`, `app/ui/src/lib/stores/session.ts` | The editor already has `mqtt`/`socketio` segments as `disabled: true` (`RealtimeEditor.svelte:50-55`). GraphQL subscription hint at `GraphqlEditor.svelte:150,459`; UI operation type includes `subscription` (`app/ui/src/lib/cm/graphql.ts:92-94`). |
| Emit lock (M7A-D68: every emit goes through the lock) | `app/src-tauri/src/windows.rs` (being fixed by another agent now) | The new session kinds must use the same emit path. |

## 2. Artboards

- `screens/Realtime.png` / `RealtimeDark.png` (`source/Realtime.dc.html:25`): `Segmented` WebSocket · SSE · **MQTT** · **Socket.IO**; log columns Time / Message / Size with All/Sent/Received filter; composer Text/JSON/Binary + Saved messages; Connection aside (Subprotocol, Auth, Ping every, Reconnect). The board is titled "WebSocket · SSE · MQTT · Socket.IO — UC23, 55" (`source/canvas.json`; `UI-HANDOFF.md:237`).
- No artboard shows an MQTT, Socket.IO or SOAP editor. The MQTT topic/QoS/retain controls, Socket.IO event/namespace/ack controls and the whole SOAP UI (WSDL load, operation tree, envelope editor) are undesigned. They need a design decision, or an extension of the Realtime layout plus an HTTP-like layout for SOAP.
- Sidebar rows on every protocol board: `MQTT Sensors`, `SIO Notifications`, `SOAP CurrencyConverter` (`source/{GraphQL,Realtime,Grpc,McpClient}.dc.html:20`).
- `screens/GraphQL.png`: the query contains `subscription OnPrice { price(symbol: "BTC") { value at } }` (`source/GraphQL.dc.html:48`) and the footer says "Subscriptions run over WebSocket (graphql-ws)". There is no design for a subscription result view; the realtime `MessageLog` in the response pane is the natural choice.
- Fidelity: 8 masks `"phase": "M8"` in `tools/fidelity/screens.json` (lines 50986, 51034, 52198, 52246, 53410, 54621, 56256, 57440) — the Protocols rows MQTT/SIO/SOAP (M7A D44 `M7A-CONTEXT.md:424`) and the subscription hint. M8 must remove them once the rows exist.

## 3. Candidate crates (deny.toml: licence allow-list MIT/Apache-2.0/BSD/ISC/MPL-2.0/Zlib…, ban `aws-lc-rs`, `deny.toml:15-38`; M7A gate also expects no `webpki-roots`/`reqwest` in the normal dependency tree, `M7A-CONTEXT.md:78`; MSRV of the workspace is 1.98 `Cargo.toml:8`; WS stack is `tokio-tungstenite` 0.30 `Cargo.toml:104`, `tungstenite` 0.30.0 in `Cargo.lock:7598`)

| Protocol | Option | Licence / MSRV / version | Fit | Verdict |
|---|---|---|---|---|
| MQTT | `rumqttc` 0.25.1 (bytebeam) | Apache-2.0, rust-version 1.64, tokio-native | Default `use-rustls` → `tokio-rustls/default` → **aws-lc-rs (banned)**. Must use `default-features=false` (+ `use-rustls-no-provider`, which pulls `rustls-webpki` 0.102, a second copy beside our 0.103.17 `Cargo.lock:5461`). It dials sockets itself (own eventloop, `async-http-proxy`, `async-tungstenite` 0.29) and bypasses our proxy/PAC/CA/client-cert stack (`crates/engine/src/network.rs`). Forks `rumqttc-next`/`-v5-next` suggest slow upstream [INFERENCE]. | Use only its `mqttbytes` codec (v4 + v5) with `default-features=false` over our own connection. |
| MQTT | `mqtt-protocol-core` 0.7.9 (redboltz) | MIT, rust-version 1.86, sans-I/O, v3.1.1 + v5 | Clean I/O fit, but heavy macro deps (`derive_builder`, `getset`, `enum_dispatch`, `strum`, `hashbrown` 0.15); small project (12★). | Fallback. |
| MQTT | In-house codec | — | CONNECT/CONNACK/PUBLISH/PUBACK/PUBREC/PUBREL/PUBCOMP/SUBSCRIBE/SUBACK/UNSUB/PING/DISCONNECT for v3.1.1 is about 500 lines; v5 properties add more. | Viable if v5 is limited to reason codes and user properties. |
| Socket.IO | `rust_socketio` 0.6.0 + `rust_engineio` 0.6.0 | MIT, edition 2021 | Engine.IO pulls `reqwest` 0.12 (native-tls, blocking), `native-tls`, `tokio-tungstenite` 0.21: violates the no-reqwest / ring-only rule and conflicts with WS 0.30. | **Reject.** |
| Socket.IO | `socketio-next` 0.1 | not checked | Brand-new. | Watch only. |
| Socket.IO | In-house EIO v4 + SIO v5 over `connect_upgrade` (`/socket.io/?EIO=4&transport=websocket`) | — | Packets: `0{sid,pingInterval,pingTimeout}`, server `2` ping → client `3` pong, `40/ns,{auth}`, `42/ns,[ev,…]`, `43` ack, `44` connect_error, `41` disconnect, `45-`/`46-` binary attachments. All over the existing WS session; no new dependency. | **Recommend.** Needs `http(s)` → `ws(s)` URL mapping (today `ws.rs:52`). |
| GraphQL sub | `graphql-ws-client` 0.13.0 (obmarg) | Apache-2.0, rust-version 1.85, edition 2024 | Tungstenite features cap at 0.28 (we use 0.30); only `graphql-transport-ws`, not the legacy `graphql-ws` that UC65 also names. | **Reject.** |
| GraphQL sub | In-house over the WS session | — | `graphql-transport-ws`: `connection_init/ack`, `subscribe`, `next`, `error`, `complete`, `ping/pong`. Legacy `graphql-ws`: `connection_init`, `start`, `data`, `stop`, `ka`. Pick by subprotocol. | **Recommend.** |
| SOAP/WSDL | `quick-xml` 0.42.0 | MIT; already in `Cargo.lock:5036` (via `plist`/tauri) | Streaming reader + writer; also writes the envelope. | **Recommend** (no new licence). |
| SOAP/WSDL | `roxmltree` 0.21.2 | Apache-2.0 per GitHub (crate metadata not checked) | Easier DOM walk for WSDL/XSD; new dependency. | Alternative. |
| SOAP/WSDL | `rsoap` 0.4.1 | MIT, MSRV 1.75 | Compile-time codegen from WSDL; useless for runtime loading. | Reject. |

SOAP itself is plain HTTP: POST with `text/xml` + `SOAPAction` (1.1) or `application/soap+xml; action=` (1.2). It can go through `sendrook_http::send` with a generated `Body::Raw`, keeping history, runner and CLI for free. The work is WSDL 1.1 parsing (types/XSD → message → portType → binding → service), `wsdl:import` / `xsd:import` resolution (URL fetch through `send`, local files under the workspace root as in the M7B `.proto` rule, `workspace.path_outside`), skeleton generation (M7B `grpc_skeleton` precedent, depth limit 3, `M7B-CONTEXT.md:61`), and parsing `soap:Fault` into a readable error.

## 4. Size estimate and recommended split

Precedent: M7A had 28 AC (`M7A-CONTEXT.md:51-78`), M7B 25 AC (`M7B-CONTEXT.md:52-76`). Each phase repeats about 7 cross-cutting AC: model round-trip, format version, change kind, IPC MockRuntime, editor, i18n, fidelity, responsive, gate.

Rough M8 AC estimate:

| Item | AC |
|---|---|
| Shared (model ×3 kinds, format, kind switch, IPC, i18n, gate) | 7–8 |
| GraphQL subscription (2 subprotocols, init payload/auth, multiple ops, complete/error, history, UI result log, hint removed) | 6–7 |
| Socket.IO (EIO handshake/ping, namespaces, emit/on/ack, binary, connect_error, reconnect, UI) | 7–8 |
| MQTT (transport tcp/tls/ws + proxy, CONNECT options/LWT/auth, pub/sub QoS 0/1/2 + retain, v3.1.1/v5, keep-alive/reconnect, UI, CLI/runner) | 9–10 |
| SOAP/WSDL (load from URL/file + imports, operation tree, envelope 1.1/1.2, fault, history/CLI/runner, import/export?, UI) | 8–9 |
| Fidelity/responsive for new screens | 3–4 |
| **Total** | **≈ 44–52 AC** (over 40) |

Recommended split (same style as M7A/M7B; ROADMAP + PROJECT Key Decisions to be updated):

- **M8A-ws-protocols** — GraphQL subscription + Socket.IO. Both ride `connect_upgrade` and the existing WS driver; no new crate dependency; `RequestKind::SocketIo` → `min_format_version 9`. Enables the `socketio` segment and removes the subscription-hint mask. ≈ 22–25 AC.
- **M8B-mqtt-soap** — MQTT (new public `sendrook_http` connect entry for `mqtt(s)://`, codec dependency or in-house, WS subprotocol `mqtt`) + SOAP/WSDL (new crate e.g. `sendrook-soap: {model}` on `quick-xml`; send through the HTTP path). Kinds `Mqtt`, `Soap` → `min_format_version 10`. The bump is needed because an M8A build that reads v9 would fail on the unknown kind; this follows the M7A=7 → M7B=8 precedent. ≈ 22–26 AC. Needs M8A only for the shared Realtime UI work.

Alternative split by kind of work (M8A = all realtime: subscription + SIO + MQTT; M8B = SOAP) gives an unbalanced ≈ 32 / 14.

## 5. Open points for discuss

1. MQTT v5 depth: properties, topic alias, shared subscriptions? MQTT through an HTTP proxy (CONNECT tunnel) or proxy ignored like rumqttc?
2. Socket.IO: v4 only (EIO=4), or also v2/v3 (EIO=3)? Is the HTTP long-polling transport out of scope (proposed: yes, WS only, clear error code)?
3. GraphQL subscription result UI: reuse `MessageLog` inside the GraphQL response pane; whether runner/CLI skip it (proposed: yes, like M7A D15).
4. SOAP UI has no artboard: ask the user for a mockup or reuse the HTTP editor + aside operation tree (gRPC Services aside precedent).
5. Import/export: Insomnia/Postman exports with socket.io/mqtt/soap items — which formats carry them? (not checked).
6. Every new dependency goes through `cargo deny`; record it as NEEDS-CONFIRM as M7B did (`M7B-CONTEXT.md:381`).
