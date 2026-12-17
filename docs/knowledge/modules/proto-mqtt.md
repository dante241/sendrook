# sendrook-proto-mqtt (MQTT protocol)

`crates/proto-mqtt`, layer L3 protocol: MQTT 3.1.1 and 5 as a registry protocol, without IO. Depends on `sendrook-model` only (+ `rumqttc` packet codec, `bytes`, `base64`, `serde_json`, `url`, `thiserror`); never on `engine`, `storage` or another protocol crate. Registered by `sendrook_platform::protocols::registry()` ([platform.md](platform.md)); the engine drives it through `sendrook_model::protocol_api::LiveProtocol` over a raw TCP/TLS stream (`mqtt`/`mqtts`, `sendrook_http::stream_connect`) or a WebSocket (`ws`/`wss`, subprotocol `mqtt`). Flow: [../flows/live-session.md](../flows/live-session.md). Rule: `rule://rust-protocol-crates`; protocol API: [model.md](model.md).

## Shape
| File | Owns |
|---|---|
| `lib.rs` | `MqttProtocol` (`impl Protocol`: `kind` = `RequestKind::Mqtt`, `reconnect` = `request.mqtt.reconnect` (default on), `validate`, `session` → `MqttSession`), private `MqttSession` (`impl LiveProtocol`: `setup` picks the transport and login — Basic auth as interpolated, else URL userinfo, never sent as HTTP auth; `handshake` = CONNECT bytes + a JSON row (never the bytes: they carry the password); `on_handshake_bytes` = CONNACK, a v5 CONNECT the broker refuses is retried once as 3.1.1 and kept for later connects; `handshake_wait` (request timeout, else `DEFAULT_CONNACK_WAIT` 20 s); `on_cmd` publish / subscribe / unsubscribe, other commands `session.cmd_unsupported {cmd}`; `on_close` sends DISCONNECT so the broker drops the will; `on_lost` keeps subscriptions, pending publishes and packet ids for the next connection; `refused_while_reconnecting` = true) |
| `error.rs` | private `Error` → `ProtocolError` (`From`): `mqtt.connect_refused {code, reason}`, `mqtt.connack_timeout {ms}`, `mqtt.packet_invalid {preview}`, `mqtt.payload_too_large {bytes, max}`, `mqtt.ping_timeout {ms}`, `mqtt.topic_invalid`, `mqtt.filter_invalid`, `mqtt.qos_invalid`, `mqtt.client_id_required`, plus `ws.json_invalid` / `ws.binary_invalid` for publish payloads; codes, args and messages are the ones the engine had, and the engine maps them through `EngineError::Protocol` |
| `state.rs` | `Connect` (the CONNECT of a spec, interpolated and checked: will topic, filters, QoS, client id; login), `connack` (→ `Answer`: `Accepted` / `Unsupported` = v5 refused, retry as 3.1.1), `MqttState`: MQTT 3.1.1 / 5 state machine (`start` subscribes or resumes, publish QoS 0/1/2 with PUBACK / PUBREC / PUBREL / PUBCOMP, received publishes acked, SUBACK / UNSUBACK rows, topic aliases, keep-alive PINGREQ and ping timeout, server DISCONNECT, `resume` from `MqttMemory`), `userinfo` (percent-decoded URL login); `DEFAULT_KEEP_ALIVE_S` |
| `codec.rs` | `Packet` (one shape for 3.1.1 and 5, reason codes as the wire byte) + `QoS`, `read` (frames with rumqttc `check` + `frame_length` first, then decodes; `read5` works around the codec's gaps), `write`, reason tables (`CONNACK`, `PUBACK`, …), `PacketIds` (1…65 535, skips ids in flight, never 0); `MQTT_MAX_PACKET` (16 MiB) |

## Behaviour
- **Carrier:** a WebSocket (`ws`/`wss`, `Sec-WebSocket-Protocol: mqtt`, bytes as `WsOut::Binary`) or a raw stream (`mqtt`/`mqtts` through `sendrook_http::stream_connect`, read by the engine's `pump_stream`); the same `MqttState` steps run on both.
- **Login:** `setup` takes it from Basic auth (as interpolated) or the URL's userinfo (`userinfo`, percent-decoded), never sends it as HTTP auth; any other auth → `mqtt.auth_unsupported` warning.
- **Handshake:** CONNECT / CONNACK is part of the engine's `connect` (`stream_open`), so a refused CONNACK (`mqtt.connect_refused`) or no CONNACK within the wait (`mqtt.connack_timeout`) makes `open_session` return `Err` like a WebSocket 401. A v5 CONNECT the broker does not support is retried once as 3.1.1 (`mqtt.version_fallback`), remembered for later connects.
- **Reconnect:** what must outlive a reconnect (subscriptions, unacked QoS 1/2 publishes, the 3.1.1 fallback, packet ids) lives in `MqttSession.memory` (`MqttMemory`), not in `MqttState`, because each connection gets a fresh state; a kept broker session resends the unacked publishes with DUP, otherwise each one becomes an `mqtt.publish_lost` row.
- **Commands:** `SessionHandle::{publish, subscribe, unsubscribe}` arrive as `SessionCmd` in `on_cmd`; `send` and `emit` are `session.cmd_unsupported`. Log rows carry `topic` / `qos` / `retain` / `packet_id`, and so do the history JSONL lines.

## Engine seam (what stays in `crates/engine`)
- `session/dialect.rs`: `Kind::of` asks `protocols.get(request.kind)` first (→ `Kind::Ext` after `validate`); `Dialect::Ext(Mutex<Box<dyn LiveProtocol>>)` forwards `start` / `on_bytes` / `on_cmd` / `on_close` / `on_tick` / `deadline`.
- `session.rs`: `Setup::Ext(Wire)` from `LiveProtocol::setup`; `stream_open` (handshake bytes → `on_handshake_bytes` until `Accepted`, `handshake_wait` / `handshake_timeout_error`) → `Transport::Ext`; no registered protocol → `send.kind_unsupported`.
- `SharedOptions.protocols: ProtocolRegistry` → `EngineShared`; `EngineError::Protocol(ProtocolError)` carries code / args / message / `user_fixable`.
- `SessionHandle::{publish, subscribe, unsubscribe}` stay generic (`SessionCmd`); the UI and IPC are unchanged.

## Want to change X → touch
| Want | Change |
|---|---|
| New MQTT feature (property, packet, option) | `MqttSpec` (model) → `Connect::new` / `MqttState` (`state.rs`) → `codec.rs` tables if a packet field is new |
| New MQTT error | `Error` variant + its code/args in `error.rs` → `ERROR_CODES` (engine) + `errors.ftl` |
| A new protocol crate like this one | skill `sendrook-architecture` §4 |

## Traps
- rumqttc's v5 `Packet::read` cannot read an empty DISCONNECT (`e0 00`) and reports `InsufficientBytes` on a complete 3.1.1 CONNACK: frame with `v5::check` + `frame_length` first, then treat a decode error on a complete frame as an invalid packet (`read`, `read5` in `codec.rs`). A v5 DISCONNECT with a reason must carry properties; a QoS > 0 publish with packet id 0 is refused; rumqttc's v4 and v5 `QoS` / `Error` / `Login` are different types, hence the one crate-side `Packet` / `QoS`.
- `clippy.toml` `disallowed-types` bans rumqttc clients and event loops: only the codec is used, on the engine's connection.
- The handshake row must never hold the CONNECT bytes or the password.

## Verify
`cargo test -p sendrook-proto-mqtt` (`codec/tests.rs`, `state/tests.rs`); end to end against the broker fixture: `cargo test -p sendrook-engine --features acceptance --test acceptance_m5a m8b::` and `cargo test -p sendrook-engine --test runner mqtt_`; layer pin: `cargo test -p sendrook-engine --test layering m12r`.
