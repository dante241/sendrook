# M8B scout — MQTT (codec, transport, session, fixture, import/CLI)
Scope: the MQTT half of M8B (UC55). Spikes live in `/tmp/m8b-mqtt/`, outside the repo. **[OBSERVED]** marks a command that was actually run, with its result. **[INFERENCE]** marks a conclusion drawn from reading code that was not executed.

## 1. Codec spike (N1): `rumqttc` 0.25.1, `default-features = false`

**Version.** `cargo search` / `cargo info` [OBSERVED]: the latest release is **0.25.1** (Apache-2.0, MSRV 1.64). Default features = `use-rustls`. The optional features are `use-rustls*`, `use-native-tls`, `websocket`, `proxy` and `url`. A separate `rumqttc-v5-next 0.35.0-alpha-1` exists but is alpha, so ignore it.

**Spike** (`/tmp/m8b-mqtt/src/main.rs`; `cargo run` printed `ALL OK` [OBSERVED]). Every packet below was encoded into a `BytesMut` and decoded back equal, with no `EventLoop` or `MqttOptions` involved:
- v3.1.1: CONNECT (login + LWT retained QoS1), CONNACK, SUBSCRIBE `sensors/#`, SUBACK, PUBLISH QoS2 retained, PUBREC, PUBREL, PUBCOMP, PUBACK, UNSUBSCRIBE, PINGREQ, PINGRESP, DISCONNECT.
- v5: the same packets plus properties. Also covered: a `$share/g1/…` filter, `nolocal`, and DISCONNECT 0x04 with properties.
- Partial frames: a partial frame returns `InsufficientBytes` and consumes nothing. Two packets glued in one buffer decode one by one. A frame over `max` returns `PayloadSizeLimitExceeded`. A QoS>0 publish with `pkid = 0` is refused on write (`PacketIdZero`).

**Public API** (paths in rumqttc 0.25.1):
- **v3.1.1** — `rumqttc::mqttbytes::v4::Packet`
  - `fn read(stream: &mut BytesMut, max_size: usize) -> Result<Packet, rumqttc::mqttbytes::Error>`
  - `fn write(&self, stream: &mut BytesMut, max_size: usize) -> Result<usize, Error>`
  - Variants: `Connect(Connect{protocol: Protocol::V4, keep_alive, client_id, clean_session, last_will: Option<LastWill{topic:String,message:Bytes,qos,retain}>, login: Option<Login{username,password:String}>})`, `ConnAck{session_present, code: ConnectReturnCode}`, `Publish{dup,qos,retain,topic:String,pkid,payload:Bytes}`, `PubAck/PubRec/PubRel/PubComp{pkid}`, `Subscribe{pkid, filters: Vec<SubscribeFilter{path,qos}>}`, `SubAck{pkid, return_codes: Vec<SubscribeReasonCode>}`, `Unsubscribe{pkid, topics}`, `UnsubAck`, `PingReq`, `PingResp`, `Disconnect`.
  - Helpers: `QoS`, `Protocol`, `check(Iter<u8>, usize) -> FixedHeader`, `matches(topic, filter)`, `valid_topic`, `valid_filter`, `has_wildcards`. All are under `rumqttc::mqttbytes` and re-exported at the crate root.
- **v5** — `rumqttc::v5::mqttbytes::v5::Packet`
  - `fn read(&mut BytesMut, max_size: Option<u32>)` and `fn write(&self, &mut BytesMut, Option<u32>) -> Result<usize, rumqttc::v5::mqttbytes::Error>`
  - Variants: `Connect(Connect{keep_alive, client_id, clean_start, properties}, Option<LastWill>, Option<Login>)`, `ConnAck`, `Publish{…, topic: Bytes, properties}`, `PubAck/PubRec/PubRel/PubComp{pkid, reason, properties}`, `Subscribe{pkid, filters: Vec<Filter{path,qos,nolocal,preserve_retain,retain_forward_rule}>, properties}`, `SubAck{return_codes: Vec<SubscribeReasonCode>}`, `Unsubscribe`, `UnsubAck`, `PingReq(PingReq)`, `PingResp(PingResp)`, `Disconnect(Disconnect{reason_code, properties})`, `Auth(Auth)`.
  - `QoS`, `Error` and `matches` are separate types/fns under `rumqttc::v5::mqttbytes` (not the v4 ones). The `check` used by v5 lives at `rumqttc::v5::mqttbytes::v5::check`.

**v5 properties exposed:**
- Reason codes: `ConnectReturnCode` (25 codes), `PubAckReason`, `PubRecReason`, `PubRelReason`, `PubCompReason`, `SubscribeReasonCode`, `UnsubAckReason`, `DisconnectReasonCode` (0x00–0xA2).
- User properties `Vec<(String,String)>` on every `*Properties` type.
- `PublishProperties`: `topic_alias`, `message_expiry_interval`, `content_type`, `response_topic`, `correlation_data`, `payload_format_indicator`, `subscription_identifiers`.
- `ConnectProperties`: `session_expiry_interval`, `receive_maximum`, `max_packet_size`, `topic_alias_max`, `request_response_info`, `request_problem_info`, auth method/data.
- `ConnAckProperties`: `assigned_client_identifier`, `server_keep_alive`, `topic_alias_max`, `max_qos`, `retain_available`, `receive_max`, `shared_subscription_available`, `reason_string`, `server_reference`, …
- `LastWillProperties`: `delay_interval`, expiry, content type, response topic.
- `AuthProperties` is **not** re-exported, so enhanced auth is out of scope (fine).

**Codec bugs found [OBSERVED].** The engine framer must shim these:
1. **v5 DISCONNECT with remaining length 0** (`e0 00`, the normal disconnect brokers send, and what rumqttc's own `Disconnect::new(Normal)` writes) → `read` returns `Err(PayloadRequired)`. The early return in `Packet::read` handles only PINGREQ/PINGRESP.
2. **v5 reader on a v3.1.1 CONNACK** (`20 02 00 01`, how a 3.1.1-only broker answers a v5 CONNECT) → `Err(InsufficientBytes(1))` **even though the frame is complete**. A naive "need more bytes" loop would hang until the timeout. The v4 reader decodes it as `RefusedProtocolVersion`. A v5 CONNACK `0x84` (`20 03 00 84 00`) decodes fine.
3. **v5 DISCONNECT with a reason ≠ 0 and `properties: None`** writes a malformed frame (`e0 01 8b 00`: length 1, 2 body bytes). With `properties: Some(..)` it round-trips. Rule: when sending, always set `Some(DisconnectProperties{..})` unless the reason is Normal.

The proven shim is `read5` in the spike [OBSERVED: all 4 probes behave]:
- `check(buf.iter(), Some(max))`; on `InsufficientBytes` → wait for more bytes.
- Disconnect with `frame_length() == 2` → Normal.
- ConnAck with `frame_length() == 4` → decode with `v4::Packet::read` (this is the fallback signal).
- Otherwise `split_to(frame_length())` and decode. An error on a complete frame is **malformed**, never "need more".

**Dependencies** (`cargo tree -e normal` [OBSERVED]). With defaults off it still pulls `tokio` (rt, macros, io-util, net, time), `tokio-util`, `tokio-stream`, `flume`→`spin`→`lock_api`, `futures-util`, `fixedbitset`, `log`, `thiserror 2`, `bytes`. No rustls, native-tls, tungstenite, url or http.
- Versus the repo `Cargo.lock` [OBSERVED]: `bytes 1.12.1`, `tokio 1.54.1`, `tokio-util 0.7.20`, `tokio-stream 0.1.19`, `spin 0.9.9`, `lock_api`, `log`, `thiserror 2.0.21`, `futures-util` are all already present and compatible.
- **New crates: `rumqttc`, `flume`, `fixedbitset`** (3).
 - `client.rs`/`eventloop.rs` (which dial sockets themselves) are compiled but unused. The size probe: spike release binary 691 KB.
**`cargo deny check licenses bans`** with a copy of the repo `deny.toml` (no path edits needed; the spike package is marked `license = "MIT"`) → **`bans ok, licenses ok`** [OBSERVED]. Per new dep: rumqttc Apache-2.0 ✓, flume MIT/Apache-2.0 ✓, fixedbitset MIT/Apache-2.0 ✓, spin MIT ✓, lock_api / scopeguard MIT/Apache-2.0 ✓. `cargo deny check advisories` → `advisories ok` [OBSERVED].

**Verdict: the codec is usable.** NEEDS-CONFIRM 6 is resolved: the gate passes. The in-house fallback would be about 2.1k LOC for v4 (rumqttc's own size) plus about 5k for v5 (≈ 3–4 tasks); not needed. Recommendations:
- Pin `rumqttc = { version = "=0.25.1", default-features = false }` in the root `[workspace.dependencies]`, depended on **only by `sendrook-engine`** (it is not a pure crate, so no layering change).
- Add `disallowed-types` to `clippy.toml` for `rumqttc::{EventLoop,MqttOptions,AsyncClient,Client}` and the `rumqttc::v5::` equivalents.
- Add a layering assertion that `async-tungstenite`, `async-http-proxy` and `rustls-native-certs` are absent from the graph, so nobody turns features on.
- `bytes` becomes a direct engine dependency (`bytes.workspace = true`).

## 2. Transport (N2): `sendrook-http`

Current stack (`crates/http/src`):
- **`connect::open(url, settings, opts, alpn) -> Opened{io, h2, absolute_form, dns, connect, tls, tls_info, proxy_auth}`** (`connect.rs`, crate-private).
  - TLS when `matches!(url.scheme(), "https" | "wss")`.
  - `tunnel = url.scheme() != "http" || alpn == Alpn::H2`.
  - Routes: `settings.proxy` (with `"direct"`), else `opts.proxy: ProxyResolver` (env/PAC) via `resolver.route(&http_url(url))`.
  - `first_reachable` → `via_proxy` (HTTP CONNECT through `connect_tunnel`, or SOCKS5 through `tokio_socks`) or `tcp` (hickory DNS).
  - TLS through `tls::handshake(stream, host, port, verify_tls, settings.client_cert, opts, alpn)`. The **per-host client cert** comes from `opts.client_certs` + `host_matches` (built in `engine/network.rs::send_options`), so any caller of `open` inherits proxy, PAC, CA roots and client cert.
- **`ws::connect_upgrade(req, opts, cancel) -> Upgraded{sent, head, timing, tls_info, io, leftover}`**: `Alpn::Http1`. The user's `Sec-WebSocket-Protocol` headers go out as is. A 101 that picks a protocol nobody offered → `HttpError::WsSubprotocol`; no echo is accepted. **So subprotocol `mqtt` works today**: push `Sec-WebSocket-Protocol: mqtt` in `dialect_setup`, as `Kind::GraphqlWs` does. Nothing changes in `sendrook-http` for ws/wss.
- **`h2::h2_connect`** (M7B pattern to mirror):
  - `origin(url)` rebuilds `grpc(s)` as `http(s)://authority/`, because `grpc` is not a special scheme.
  - Then `connect::open(&origin, …, Alpn::H2)`, where `Alpn::H2` forces the tunnel.
  - Wrapped as `select!{cancel → Cancelled, bounded(settings.timeout_ms, open)}`.
  - Returns a public `H2Conn{sender, timing, tls_info, origin}`.

**Traps in `url` [OBSERVED, `/tmp/m8b-mqtt/urlspike`].** For `mqtt://`:
- `port()` and `port_or_known_default()` are `None`.
- `set_scheme("http")` returns **`Err`** (non-special ↔ special). The comment on `http_url` holds only for ws ↔ http.
- An IDN host stays percent-encoded (`B%C3%9CCHER.de`), so DNS would fail.

So MQTT must rebuild the URL as h2 does; never pass a raw `mqtt://` URL to `open` or `http_url`.

**Proposal** (new file `crates/http/src/stream.rs`, re-exported from `lib.rs`):
```rust
/// A raw byte stream to `mqtt://` (1883) / `mqtts://` (8883): no ALPN, TLS for mqtts,
/// HTTP proxies always via CONNECT, SOCKS5 as configured; bounded by settings.timeout_ms.
pub struct StreamConn { pub io: Box<dyn Io>, pub timing: Timing /* dns, connect, tls */,
                        pub tls_info: Option<TlsInfo>, pub origin: Url /* scheme kept, explicit port, no userinfo */ }
pub async fn stream_connect(url: &Url, settings: &EffectiveSettings, opts: &SendOptions,
                            cancel: CancellationToken) -> Result<StreamConn, HttpError>;
```
- Name it `StreamConn`, not `Connected`: `connect.rs` already has a private `Connected`, and the engine has `session::Connected`.
- Inside: `mqtt` → `http://host:{port|1883}/`, `mqtts` → `https://host:{port|8883}/`, via `Url::parse(format!(..))`. This gives IDNA, lowercase, and a PAC/env resolver that sees http/https, as for ws. Then call `connect::open(&mapped, …, Alpn::None)`.
- **`Alpn::None`** is a new variant meaning "no ALPN; raw stream". Change `connect.rs`: `tunnel = url.scheme() != "http" || matches!(alpn, Alpn::H2 | Alpn::None)`. Change `tls.rs::build_config`: `Alpn::None => vec![]`.
- No change to the TLS match line is needed, because the mapped scheme is `https`. Discuss N2 ("add mqtts to the TLS match at `connect.rs:49`") should be **replaced** by the remap, which mirrors `h2::origin`.
- Also add `"mqtt" | "mqtts"` to `request_host` in `lib.rs` (used by `send.rs` for host/secret warnings). Leave `validate` and `request_url` untouched; the engine passes the URL.
- Error URL in messages: strip userinfo (`without_userinfo` / `Position::BeforeUsername` like `h2::origin`).
- **Layering/purity:** no change. `ac22_a` pins `internal("sendrook-http") == {model, auth}`, and `stream_connect` adds no internal deps. `tests/layering.rs` matrix and the pure-crate tokio ban are unaffected: rumqttc goes into the engine only. Do **not** create a pure `sendrook-mqtt` crate, because rumqttc pulls tokio and would fail `ac23_a_pure_crates_have_no_tokio`. A `sendrook-mqtt` crate beside grpc/mcp (allowed `{model, http}`) is possible but buys nothing.
- Tests: `crates/http/tests/` against the existing `common::http_proxy` / `socks5_proxy`. Check the CONNECT line `CONNECT host:1883`, TLS to the rcgen `localhost` cert, the client cert per host, and the timeout.

## 3. Session (engine)

Map (`crates/engine/src/session.rs`):
- `open_session` matches `RequestKind`, claims the registry (`Registry::claim` → generation), spawns `connect`, then spawns `Run::drive`.
- `connect` runs `prepare` (templates, auth, secrets, console rec) → `dialect_setup(&mut Prepared, Kind) -> Setup` → `connect_upgrade` / `send_streaming` → `Connected::Open(Opened{conn: Conn::{Ws,Sse}, dialect, handshake: SessionHandshake, entry: history::Entry})`. The history entry calls `entry.learn(&p.secrets)` to mask from the first line.
- `drive` loops `pump`/`pump_sse` → on `End::Dropped`, `redial`. Back-off `BACKOFF_S` 1→30 s; `attempts` resets on Open.
- `pump`: `select!{stop, cmds, due = dialect.deadline() → on_tick, ping tick, ws.next() → on_text/on_binary}`. Each result goes through `step(ws, Step{out: Vec<WsOut>, rows: Vec<Row>, event: Option<DialectEvent>})`.
- `Dialect {Plain, Socketio, GraphqlWs}` in `session/dialect.rs`: `start`, `on_text`, `on_binary`, `on_emit(&SioEmit)`, `on_close`, `on_tick`, `deadline`, `on_lost`, `server_close`.
- `Run::logged(dir, kind, binary, data, Tags)` → `SessionMessage{seq, dir, at_unix_us, kind, preview, size, sse_event, sse_id, rpc, event, ack_id, op_id}` + `entry.push`.
- Commands: `SessionCmd {Send, Close, EndStream, Emit(SioEmit)}` (`model/protocol.rs`) through `SessionHandle::{send, emit, close, end_stream, call}`. Tauri `session_open/send/emit/end/close/message/clear` live in `app/src-tauri/src/commands/session.rs` (registered in `lib.rs`).

**Recommendation: MQTT = `Dialect::Mqtt(Box<MqttState>)` on two carriers. Reuse `Run`; no separate driver.**
- A pure `crates/engine/src/session/mqtt.rs` (+ `mqtt/tests.rs` with byte vectors, like socketio) holds `MqttState`:
  - version (V5 or V311, chosen at connect) and `next_pkid`;
  - outgoing in-flight `pkid → {Publish, AwaitPubAck | AwaitPubRec | AwaitPubComp}`, capped by CONNACK `receive_max`;
  - incoming QoS2 `pkid` set (PUBREC sent, waiting for PUBREL);
  - topic-alias map (incoming only; we send `topic_alias_max: 0` and never send aliases);
  - keep-alive deadline (PINGREQ at `keep_alive` since the last sent packet; no PINGRESP within ½·keep_alive after it → `End{reconnect:true}`).
  - It owns the framer from §1 (`read5` + v4 read) and a `BytesMut` buffer, since TCP has no frame boundaries.
- **Over ws/wss:** `Setup::Mqtt` pushes `Sec-WebSocket-Protocol: mqtt`, leaves the URL as is, and the dialect gets binary frames through `on_binary`.
  - `WsOut` gains **`Binary(Bytes)`**. Today it is only `Text`/`Close`; `step` must write `Message::binary`.
  - One WS frame may carry part of an MQTT packet or several packets, so the same buffer applies.
- **Over mqtt/mqtts:** add `Conn::Stream(Box<dyn Io>)` and a `pump_stream` sibling of `pump_sse`: `select!{stop, cmds, due → on_tick, io.read_buf → dialect.on_bytes}`.
  - Writes: `WsOut::Binary(b)` → `write_all`; `WsOut::Close` → `shutdown()`.
  - `step` needs a small carrier abstraction (enum `Carrier<'a>{Ws(&mut Ws), Stream(&mut Box<dyn Io>)}`) so both carriers share `step`/`rows`.
  - Why not a separate driver like `grpc/run.rs` (≈450 LOC)? It would duplicate registry, redial, history, close and drain handling, and miss bug fixes made to the shared loop.
- **Handshake (CONNECT/CONNACK) inside `connect`, not in `pump`.** After `stream_connect` (or the 101), `connect` writes CONNECT and reads CONNACK, bounded by `settings.timeout_ms`.
  - A refusal (0x86 bad credentials, 0x87 not authorized, v4 4/5) returns `Err(EngineError::MqttConnectRefused{code, reason})` from `open_session`, as a WS 401 does. The console finishes with Failed.
  - **Version Auto:** a v5 CONNECT answered by a v3.1.1 CONNACK `0x01`, or v5 `0x84`, means close, reconnect once with v4 CONNECT, and log an info row "server speaks MQTT 3.1.1".
  - On success: `SessionHandshake{sent: SentRequest{method:"CONNECT", url: origin w/o userinfo, headers: [], version: Http11}, status: 0, reason: <CONNACK reason name>, headers: CONNACK v5 properties as (name, value) pairs, subprotocol: Some("mqtt/5"|"mqtt/3.1.1"), tls, timing}`.
  - MCP stdio fakes `200 OK` (`mcp.rs` `Opening`). For MQTT use `status 0`; the UI does not read `handshake.status` (only `stores/session.ts` spreads it), but re-check the realtime header chip.
  - `Dialect::start` then returns `Open` plus re-SUBSCRIBE of the remembered filters when `!session_present`.
- **State that must survive reconnects** lives in `Run` (as `last_event_id` does), because `drive` replaces `self.dialect` with the fresh one from each `connect`. It is `Run.mqtt: Mutex<MqttMemory{version_fallback: bool, subs: Vec<SubFilter>, unacked: Vec<Publish>}>`.
  - On `session_present = true`, resend unacked publishes with `DUP = 1`.
  - Otherwise drop them and log one row per lost packet through `on_lost` (as SIO does for acks).
  - Reconnect is allowed by `realtime.reconnect` / the MQTT spec (default **on** for MQTT, like SIO). It reuses `redial`, whose exhaustive `SessionCmd` match must refuse the new commands with `SessionNotOpen`.
- **Commands.** `SessionCmd::Emit` is typed `SioEmit`, so add:
  - `SessionCmd::Publish(MqttPublish{topic, payload: OutgoingMessage, qos: u8, retain: bool, props: MqttPubProps{content_type, response_topic, correlation_data, message_expiry_s, user_properties}})`;
  - `Subscribe(MqttSubscribe{filter, qos, no_local, retain_as_published, retain_handling})`;
  - `Unsubscribe{filter}`.
  - `Send` on an MQTT session → `SessionCmdUnsupported{cmd:"send"}` (already the non-plain path).
  - Generalize `Dialect::on_emit` into `on_cmd(&SessionCmd)`, or add `on_publish`/`on_subscribe`.
  - Plumbing: `SessionHandle::{publish, subscribe, unsubscribe}`; Tauri `session_publish/session_subscribe/session_unsubscribe` + `lib.rs` registration + regenerated `bindings.ts`.
  - The command reply completes when the packet is **written**. PUBACK, SUBACK and PUBCOMP arrive as log rows with the same `packet_id`, which is the demo "sees PUBACK".
- **Auth.**
  - Basic auth (`Auth::Basic`, after `prepare` resolves templates and secrets) → CONNECT `Login{username,password}`. Fallback: URL userinfo `mqtt://user:pass@host`, which is never logged.
  - Any other auth type → warning `mqtt.auth_unsupported` and ignored.
  - Over ws, take `auth` out of the request before `connect_upgrade` so the password is not also sent as an HTTP `Authorization` header (one place only).
- **LWT, clean start, keep-alive** come from the request's `MqttSpec`: `will{topic, payload, qos, retain, delay_s}`, `clean_start` (default true), `keep_alive_s` (default 60, 0 = off), `session_expiry_s` (v5), and `client_id` (empty → v5 server-assigned via `assigned_client_identifier`; v3.1.1 empty requires clean session).
- **Logging.**
  - New `SessionMessage` fields, each `#[serde(default, skip_serializing_if = "Option::is_none")]`: `topic: Option<String>`, `qos: Option<u8>`, `retain: Option<bool>`, `packet_id: Option<u16>`. Use a new `packet_id`; do not overload SIO's `ack_id: u64`.
  - `event` = packet type (`"PUBLISH"`, `"SUBACK"`, …). Kinds: reuse `Ping`/`Pong` (PINGREQ/RESP), `Ack` (PUBACK/PUBREC/PUBREL/PUBCOMP/SUBACK/UNSUBACK), `Event` (CONNACK/SUBSCRIBE/UNSUBSCRIBE/DISCONNECT), and `Text`/`Binary` for PUBLISH (payload UTF-8 or `payload_format_indicator`). No new `MessageKind`.
  - `Tags` gets the 4 fields.
  - **`Row.raw: String` cannot carry binary payloads.** Add `Row.binary: bool` with raw bytes (or a `Bytes` field) so `session_message(seq)` returns the full payload.
  - **Never log CONNECT bytes.** The CONNECT row is a JSON summary with `password: "••••"`, because `entry.learn` masks only secret-store values, not a literal Basic password.

## 4. Test fixture

- **`rumqttd` 0.20.0** (`cargo info` [OBSERVED]): Apache-2.0, but its deps are `axum`, `clap`, `config`, `metrics-exporter-prometheus`, `tracing-subscriber`, `x509-parser`, `tokio-rustls 0.25` (a duplicate of our 0.26) and `async-tungstenite`. Too heavy even as a dev-dep, and it cannot script error cases. **Reject.**
- **Recommend a self-written `fixture::mqtt`** in `crates/engine/src/fixture/mqtt.rs` (feature `fixture`, beside `sio`/`graphql_ws`), on the same codec. It reuses `fixture::Server` (thread + own runtime, `127.0.0.1`, optional rcgen TLS for `localhost`, `kill`/`restart` on the same port) and a `Record` of every decoded client packet. Estimate ≈ 300–400 LOC.
  - Listeners: plain TCP, TLS, and WS (`tokio-tungstenite` accept that echoes `mqtt`, already a fixture dependency).
  - Modes: `V5`, `V311Only` (answers CONNECT v5 with `20 02 00 01`, for the fallback AC), `RefuseAuth` (0x86 / v4 0x04), `NoPingResp` (keep-alive timeout → reconnect).
  - Behaviour: in-memory retained store, wildcard routing via `rumqttc::mqttbytes::matches`, QoS 0/1/2 both directions, publishes the LWT to other subscribers when a client drops without DISCONNECT, and records `Login` so the test can assert username/password came from Basic auth.
- **Proxy fixture: four copies already exist**, so no new one is needed:
  - `crates/http/tests/common/mod.rs::{http_proxy, socks5_proxy}`;
  - `engine/tests/acceptance_m3b/common.rs::proxy(require)` (forward + CONNECT, auth);
  - `engine/tests/acceptance_m5a/m7a/support.rs::connect_proxy` (records `CONNECT host:port`);
  - `engine/tests/runner/dialect_seam.rs::connect_proxy`.
  - Use the one in the test crate the AC lands in (m7a `connect_proxy` for the engine demo `mqtts://` through the proxy, `http_proxy` for `stream_connect`). Promoting one into `fixture::proxy` is optional cleanup and out of scope.

## 5. Import / CLI

- **Import: no MQTT item type exists.**
  - Insomnia's request types are HTTP, Event Stream, GraphQL, gRPC and WebSocket (developer.konghq.com/insomnia/requests). The MQTT request discussion Kong/insomnia#3600 is unanswered. Our `crates/import/src/insomnia.rs` dispatches `request|websocket_request|grpc_request` + `socketio-req_` ids, so nothing to add.
  - Postman added MQTT requests in Sept 2023 (blog.postman.com/postman-supports-mqtt-apis), but collection export is Format v2.1 only, and multi-protocol (WebSocket/gRPC/MQTT) requests cannot be exported (postmanlabs/postman-app-support#11252).
  - N5 stands. Export: `har.rs::kind_skipped` / openapi need `RequestKind::Mqtt => "mqtt"` in their kind-name match (`export.kind_skipped`).
- **CLI.**
  - `send.rs` rejects session kinds with `matches!(kind, Websocket|Sse|Grpc|Mcp|Socketio)` → `SendKindUnsupported` (`send.kind_unsupported`). Add `Mqtt` there.
  - `send::skipped_kind` maps every non-HTTP kind via `kind_name`, so `run`/load/monitor emit `run.kind_skipped` with `kind = "mqtt"` automatically once `kind_name` covers `Mqtt`.
  - `crates/cli/src/main.rs::send` diverts only `Grpc|Mcp` to `rpc::send`. MQTT gets the engine error: exit code and a message like WS. No `sendrook send` for MQTT in M8B; a one-shot `publish` CLI would be scope creep.
  - `RequestKind::Mqtt.min_format_version() = Some(10)` (`model/protocol.rs`).

## Bổ sung bản đồ

- **Entry points:**
  - `sendrook_http::stream_connect` (new, `crates/http/src/stream.rs`) → `connect::open(.., Alpn::None)`;
  - `session::Engine::connect` (MQTT branch: `stream_connect` | `connect_upgrade` + CONNECT/CONNACK);
  - `session/mqtt.rs::MqttState` (pure dialect);
  - `fixture::mqtt` (test broker).
- **Recipes:**
  - *Add an MQTT command:* `model/protocol.rs` `SessionCmd::X` → `SessionHandle::x` → `Run::pump`/`pump_stream` arm + `Run::redial` refusal arm → `Dialect::on_cmd` → `MqttState` → Tauri `commands/session.rs` + `lib.rs` → `bindings.ts`.
  - *Add a log field:* `SessionMessage` (serde skip-none) → `Tags` → `Run::logged` → `Row` → `Run::rows` → `history::Entry::push` (if shown in history).
  - *New raw-stream scheme:* map it to `http`/`https` in `stream_connect` (never `set_scheme` from a non-special scheme) and pass `Alpn::None` (forces CONNECT through HTTP proxies, no ALPN).
- **Traps:**
  - rumqttc v5 `Packet::read` cannot read `e0 00` (DISCONNECT) and reports `InsufficientBytes` on a complete v3.1.1 CONNACK. Frame with `v5::check` + `frame_length()` first, and treat an error on a complete frame as malformed.
  - v5 `Disconnect` with a reason and `properties: None` writes a malformed frame.
  - QoS>0 `Publish` with `pkid 0` → `PacketIdZero`.
  - v4 and v5 have **different** `QoS`/`Error`/`Login` types (v5 topic is `Bytes`, v4 `String`). Keep one engine-side enum for each.
  - `url`: `mqtt://` has no known default port, `set_scheme("http")` fails, and IDN hosts stay percent-encoded. Rebuild the URL like `h2::origin`.
  - `connect::open` decides tunnel vs absolute form from the scheme. A remapped `http` URL without `Alpn::None`/`H2` would go absolute-form through a proxy.
  - `drive` swaps `self.dialect` on each connect. MQTT subscriptions and unacked publishes must live in `Run`, not in `MqttState`.
  - `Row.raw` is a `String`; MQTT payloads are binary.
  - Never log CONNECT bytes (password).
  - `rumqttc` must stay off pure crates (it pulls tokio), and only `default-features = false`.
