I couldn't create `agents/planning/sendrook/phases/M12R-architecture/research/scout-protocols.md` because this session has no file-write tool (no write/edit, no shell). The full report is below so you can save it to that path. I also had no shell, so I couldn't use the `codegraph` CLI or `lsp references`. Everything here comes from grep and read. File sizes are taken from each file's total line count, so they include comments and blank lines.

# Scout: protocols (S6)

## Summary
- **MQTT is not a separate session.** It is one variant (`Dialect::Mqtt`) of the shared WS/SSE session loop in `session.rs` (`struct Run`). The MQTT state machine (`session/mqtt.rs`, `session/mqtt/codec.rs`) does no I/O and uses only rumqttc's packet codec. The parts that touch the network (`mqtt_open`, `connack`, `exchange`) and the setup (`dialect_setup`, its `Kind::Mqtt` arm) are written into `session.rs`.
- **The seam already exists.** `session/dialect.rs`: `enum Dialect` with synchronous `start/on_text/on_binary/on_bytes/on_publish/on_subscribe/on_unsubscribe/on_close/on_tick/deadline/on_lost`, each returning `Step { out: Vec<WsOut>, rows: Vec<Row>, event: Option<DialectEvent> }`. A synchronous `SessionDialect` trait made from these methods can live in `model`, which is pure and has no tokio (allowed by `FORBIDDEN_IN_PURE`).
- **`crates/proto-mqtt` can avoid tokio and even `http`.** Its dependencies would be `model`, `rumqttc`, `bytes`, `base64`, `serde_json`, `url`. The engine keeps one generic routine that "opens a raw stream or a WebSocket, writes the handshake bytes, reads until the protocol answers".
- **Baseline counts (`RequestKind::`):** `session.rs` = **17**, `send.rs` = **19** (17 in production code and 2 in `mod tests` at line 2170). Across all of `engine/src` there are 70.
- **Recommendation:** ship the MQTT pilot (S6 part 1) plus the registry, and put capability flags in `model`. Move `proto-realtime` and the gRPC/MCP `Protocol` implementations to the Backlog: the session loop is about 1.9k lines tied to engine services, and gRPC/MCP glue is about 2.2k lines that call the send pipeline.

## 1. `RequestKind::` inventory (`crates/engine/src`)

| File | Count | Sites → class |
|---|---|---|
| `session.rs` | **17** | 919 `refused` Sse → cap (receive-only); 1141 `redial` Sse → cap (server retry); 1571–1584 `open_session` match (Websocket, Sse, Graphql, Socketio, **Mqtt**, Grpc, Mcp, Http, Soap; 10 occurrences) → **dispatch**; 1590–1597 reconnect default (Socketio, **Mqtt**, Graphql, Sse) → cap; 1640 Websocket ping → cap; 1747 `connect` Sse vs upgrade → dispatch (transport) |
| `send.rs` | **19** | 59 `is_subscription` → cap; 70–71 `skipped_kind` → cap/format; 413–418 `execute` refuses live kinds (6, incl. **Mqtt**) → cap (one-shot send?); 1661 `scoped_work` live → GET (4, incl. **Mqtt**) → cap; 1663–1664 grpc/mcp rescope → protocol-specific; 1779 Soap envelope → protocol-specific; 2192, 2278 → tests |
| `error.rs` | 9 | 532–540 `kind_name` → formatting |
| `export.rs` | 5 | 64–68 snippet export refused → cap (incl. Mqtt) |
| `leaks.rs` | 4 | 110, 118, 124 (**Mqtt** client_id/will fields), 138 → protocol template fields |
| `session/dialect.rs` | 4 | 38–42 `Kind::of` → dispatch (incl. Mqtt 39) |
| `ai/context.rs` | 2 | 111 → cap (AI context only for Http/Graphql) |
| `history_mask.rs` | 2 | 420, 429 → tests |
| `mcp.rs` | 2 | 267 (construction), 907 (error) |
| `ops.rs` | 2 | 86, 207 → construction (Http) |
| `ai.rs`, `graphql.rs`, `soap.rs`, `trust.rs` | 1 each | 338 / 286 / 88 guards → cap; `trust.rs:227` stdio MCP → cap (spawns a process) |

**Ratchet (AC-6):** count raw text per file. Decide whether `send.rs` tests count: 19 with them, 17 without.

## 2. MQTT today

| Piece | Location | Lines |
|---|---|---|
| State machine | `session/mqtt.rs` (`Connect`, `Answer`, `Accepted`, `connack()`, `MqttState`, `userinfo`, `topic_filter`) | 1140 |
| Codec (rumqttc `mqttbytes` v4/v5 only) | `session/mqtt/codec.rs` (`Packet`, `read`, `write`, `PacketIds`, `MQTT_MAX_PACKET`) | 776 |
| Unit tests | `session/mqtt/tests.rs`, `session/mqtt/codec/tests.rs` | 385 + 249 |
| Session glue in `session.rs` | `MQTT_DEFAULT_CONNACK_WAIT`, `Conn::Stream`, `Link`, `Transport::Mqtt`, `MqttOpened`, `MqttMemory` (lines 66–150); `Setup::Mqtt` and the `Kind::Mqtt` arm of `dialect_setup` (lines 466–560); `mqtt_open`/`connack`/`exchange` (lines 662–800); `Run.mqtt`, `mqtt_refused`, `resume`/`keep` in `drive` (lines 1073, 1097); `redial` (1168–1188); `pump_stream`; `open_session` (1593, 1611); `connect` (1720, 1741, 1771 `MqttConnectRefused`) | about 250 |
| Dispatch | `session/dialect.rs`: `Kind::Mqtt`, `Dialect::Mqtt(Box<MqttState>)` | — |
| Errors | `error.rs` 352–369: 9 `Mqtt*` variants; `code()` 1171–1179; args 1387–1412; classification list around 1633 (`MqttClientIdRequired`) | — |
| Send pipeline | `send.rs` 157/248/653/806: `Prepared.mqtt: Option<MqttSpec>` (interpolated client_id and will). Also `vars.rs:960` and `leaks.rs:124` (`TemplateField::Mqtt*`), `history_mask.rs:87` | — |
| Model | `MqttSpec`, `MqttPublish`, `MqttSubscribe`, `MqttWill`, `SessionCmd::{Publish, Subscribe, Unsubscribe}` in `model/src/protocol.rs` | — |
| Dependencies | `Cargo.toml:86` `rumqttc =0.25.1`; `engine/Cargo.toml:47`; `clippy.toml:5-14` bans rumqttc `EventLoop`, `MqttOptions`, `AsyncClient`, `Client` (v4 and v5); `layering.rs:809` checks rumqttc/soap dependencies; `model/tests/m2_model.rs:471` | — |
| Fixture | `fixture/mqtt.rs` 1195 + tests 652 (moves in S1) | — |
| Acceptance tests | `engine/tests/acceptance_m5a/m8b/`: `mqtt_connect`, `mqtt_transport`, `mqtt_subscribe`, `mqtt_publish`, `mqtt_receive`, `mqtt_lifecycle`, `history`, `kinds`, `model`, `format`. These use only the public API and `code()` strings, so they are safe to keep through the refactor | — |

**Engine services MQTT uses.** All of them are reached before `mqtt_open`, through `Engine::connect`: `chain::plan`, the trust gate, `prepare` (vars/templates, pre-scripts, auth, cookie jar, proxy/TLS options), the console, `cookies::after_send`, the history `Entry`, and `p.hide`/`p.secrets` (redaction). On the transport side it uses `sendrook_http::{stream_connect, connect_upgrade}` and tungstenite `ws_stream`. The state machine itself uses only `Row`/`Step`/`WsOut`/`DialectEvent`, the `shown()` and `PREVIEW_BYTES` helpers from `session.rs`, `MqttMemory`, and `EngineError`.

**What `proto-mqtt` needs to stay off engine/store:**
- `Row`, `Step`, `WsOut`, `DialectEvent`, `shown`, and `PREVIEW_BYTES` move to `model`.
- A `ProtocolError` in `model` replaces the 9 `Mqtt*` variants. It must keep the same `code()`, args, message, and classification.
- The `MqttMemory` fields move into the protocol's per-session object. The engine still reads `v311` and `opened`, so these become handshake outputs.
- The setup step (Basic auth to login, removing userinfo from the URL, the `mqtt.auth_unsupported` warning, adding a secret, the `Sec-WebSocket-Protocol: mqtt` header) runs on `&mut ResolvedRequest` plus `Auth` plus secrets and warnings. All of these are model types.

## 3. Other protocols

| Protocol | Session code | Size (lines) | Shared dependencies |
|---|---|---|---|
| WebSocket / SSE | Written into `session.rs` (`Run::pump`, `pump_sse`, `refusal`, `ws_stream`, the `Sse`/`Ws` transports) | `session.rs` 1911 total; `session/history.rs` 152 | tokio-tungstenite (engine and http); `sendrook_http::sse` |
| Socket.IO | `session/socketio.rs` `SioState`, no I/O | 554 + 360 tests | `dialect.rs` 323 |
| GraphQL-WS | `session/graphql_ws.rs` `GqlState`, no I/O | 210 + 349 tests | `Kind::of` calls engine `crate::graphql::operation_type` |
| gRPC | `crates/grpc` (tonic/prost; allowed deps: model, http) plus engine glue `grpc.rs` 583 + `grpc/run.rs` 487 | — | `grpc::open` calls `engine.grpc_ready` (send pipeline) and `live_sessions` |
| MCP client | `crates/mcp` (allowed deps: model, http) plus engine glue `mcp.rs` 942 + `mcp/process.rs` 164 (`Command::new`) | — | `mcp::open` calls `engine.mcp_start`; `Live.mcp` |

All three open paths (`grpc::open`, `mcp::open`, `open_session`) have the same signature: `(engine, tab, id, SendContext, events, cancel) -> SessionHandle`.

## 4. Proposed contract

**Where it goes.** `model` has no tokio and no async. The contract therefore has to be synchronous and free of I/O, which is exactly the shape of the existing `Dialect` seam. Put it in a new file, `model/src/protocol_api.rs`; `protocol.rs` already holds the `RequestKind` DTOs. The engine keeps all async transport code.

**Capabilities.** I recommend making them static data per kind in `model`, because then a missing registration can't change send, run, or export behaviour:

```rust
// model
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProtocolCapabilities {
    pub one_shot_send: bool,      // send.rs:413 ; export.rs:64
    pub live_session: bool,       // send.rs:1661 scoped as GET without body
    pub receive_only: bool,       // session.rs:919 (SSE)
    pub server_retry: bool,       // session.rs:1141 (SSE)
    pub ws_ping: bool,            // session.rs:1640
    pub reconnect_default: bool,  // session.rs:1597
}
impl RequestKind { pub const fn capabilities(self) -> ProtocolCapabilities { /* table */ } }

pub struct ProtocolError {
    pub code: &'static str,
    pub args: Vec<(&'static str, String)>,
    pub message: String,
    pub user_fixable: bool,
}

pub enum Transport { Stream, WebSocket }   // mqtt:// / mqtts:// vs ws:// / wss://

pub struct SetupCx<'a> {
    pub request: &'a mut ResolvedRequest,
    pub auth: &'a Auth,
    pub secrets: &'a mut Vec<String>,
    pub warnings: &'a mut Vec<Diagnostic>,
}

pub enum HandshakeAnswer {
    Pending,
    Accepted { sent_body: Option<u64>, reason: String, headers: Vec<(String, String)>, subprotocol: Option<String> },
    Retry(Row),                                 // v5 → 3.1.1 fallback
    Refused { error: ProtocolError, first_keeps_entry: bool },
}

pub trait LiveProtocol: Send {                  // one per session; owns the old MqttMemory
    fn setup(&mut self, cx: SetupCx<'_>) -> Result<Transport, ProtocolError>;
    fn handshake(&mut self) -> Result<(Vec<u8>, Row), ProtocolError>;
    fn on_handshake_bytes(&mut self, buf: &mut Vec<u8>) -> Result<HandshakeAnswer, ProtocolError>;
    fn start(&mut self, now: Instant) -> Step;  // also does `resume`
    fn on_bytes(&mut self, data: &[u8], now: Instant) -> Step;
    fn on_cmd(&mut self, cmd: &SessionCmd, now: Instant) -> Result<Step, ProtocolError>; // publish/sub/unsub
    fn on_close(&mut self) -> Step;
    fn on_tick(&mut self, now: Instant) -> Step;
    fn deadline(&self) -> Option<Instant>;
    fn on_lost(&mut self) -> Vec<Row>;          // also does `keep`
    fn refused_while_reconnecting(&self) -> bool; // mqtt_refused → SessionNotOpen
}

pub trait Protocol: Send + Sync {
    fn kind(&self) -> RequestKind;
    fn reconnect(&self, request: &Request) -> bool;     // replaces session.rs:1590-1597 per kind
    fn validate(&self, request: &Request) -> Result<(), ProtocolError>; // Kind::of check
    fn session(&self, spec: &Request) -> Box<dyn LiveProtocol>;
}

#[derive(Clone, Default)]
pub struct ProtocolRegistry(HashMap<RequestKind, Arc<dyn Protocol>>);
impl ProtocolRegistry {
    pub fn register(&mut self, p: Arc<dyn Protocol>) -> &mut Self;
    pub fn get(&self, k: RequestKind) -> Option<&Arc<dyn Protocol>>;
}
```

`RequestKind` already derives `Hash`. `Row`, `Step`, `WsOut`, and `DialectEvent` move to `model` unchanged.

**Engine changes:**
- Add `SharedOptions.protocols: ProtocolRegistry`, stored in `EngineShared`.
- Replace `Dialect::Mqtt(Box<MqttState>)` with `Dialect::Ext(Box<dyn LiveProtocol>)`, and `Kind::Mqtt` with `Kind::Ext`.
- Rename `mqtt_open` to a generic `stream_open` (no MQTT names). `Setup::Mqtt` becomes `Setup::Ext`.
- `Run.mqtt: MqttMemory` disappears into the protocol object.
- Add `EngineError::Protocol(ProtocolError)`. Its `code()`, args, `Display`, and the classification list around line 1633 delegate to the inner error.
- Line 1771 matches `Refused { first_keeps_entry }` instead of `EngineError::MqttConnectRefused`.
- In `open_session`, a registry miss returns the existing `SendKindUnsupported`.

**Arms the pilot removes:**
- `session.rs:1573` `| RequestKind::Mqtt` and `session.rs:1593–1595` (the Mqtt reconnect arm) → `session.rs` goes 17 → 15.
- `send.rs:418` and `send.rs:1661` (Mqtt) → `send.rs` goes 19 → 17. These become `kind.capabilities().one_shot_send` and `kind.capabilities().live_session`.
- Not counted in the ratchet: `dialect.rs:39`, `export.rs:68`.

**Optional capability sweep, with no behaviour change:** convert all of `send.rs:413–418` and 1661, and `session.rs:919/1141/1597/1640`, to capability checks. That brings `send.rs` to about 9 (7 production + 2 test) and `session.rs` to about 11.

**Where Engine is constructed today (where the registry gets registered):**
- App: `app/src-tauri/src/lib.rs:510` `app_state` → `EngineShared::new(SharedOptions{..})`. `monitors.rs:220` reuses that `shared`.
- CLI (`crates/cli/src/main.rs`): line 387 `import`, 481 `export` (`Engine::new()`), 528 `init`, 585 `cli_engine` (send/run).
- `Engine::new()` in `engine/src/lib.rs:486` uses the default options and therefore an empty registry.
- Only the app opens sessions (`windows.rs:581`, `commands/session.rs` publish/subscribe). For the CLI, registration is for symmetry only.

## 5. Feasibility

| | MQTT pilot (S6 part 1) | Full realtime merge (S6 part 2) |
|---|---|---|
| Code moved | about 1.9k production + 634 test lines, as-is | `session.rs` 1911 + Socket.IO/GraphQL-WS 764 + `dialect.rs` 323 + session history 152 + tests about 709; gRPC/MCP glue 2.2k |
| Engine edits | about 300–400 lines (generic `stream_open`, `Dialect::Ext`, `ProtocolError`, registry) | The session loop needs ports for console, history entry, cookies, `prepare`, and `live_sessions`. GraphQL-WS needs `engine::graphql`. gRPC/MCP need `grpc_ready`/`mcp_start` |
| Tests | Unit tests move with the crate. The m8b acceptance suite (7 modules, codes only) checks behaviour | WS/SSE/Socket.IO acceptance tests exist, but the risk is spread across the session core |
| Risk | Medium (error codes and messages, reconnect memory) | High; effectively a redesign of the session runtime |

**Recommendation:** in S6, ship `model::protocol_api`, the static capabilities, the registry, `proto-mqtt`, and the optional capability sweep. Record `proto-realtime` and the gRPC/MCP `Protocol` implementations in the Backlog.

Possible cheap follow-up: Socket.IO and GraphQL-WS are already pure state machines that could become `Dialect::Ext` implementations in `proto-realtime`. GraphQL-WS first needs `operation_type` moved out of the engine. Note that these state machines don't use tungstenite at all; only the transport in `session.rs` does.

## Bổ sung bản đồ
- **Entry points:** `Engine::open_session` → `Engine::connect` → `dialect_setup` → `mqtt_open` / `connack` / `exchange` → `Run::drive` → `pump` / `pump_stream` / `redial`. One-shot path: `send::execute` refuses live kinds; run/load/monitor use `send::skipped_kind`.
- **To add a protocol after the pilot:** add a `RequestKind` variant and its capability row in `model`, create `crates/proto-x` with `impl Protocol` / `impl LiveProtocol`, then call `registry.register(...)` in `app_state` and `cli_engine`, and add the crate to `layering::allowed()`.
- **To change MQTT behaviour:** edit `MqttState` / `Connect` in proto-mqtt. Touch only the generic `stream_open` in the engine.
- **Traps:**
  - Engine tests and the fixture build engines with `SharedOptions::default()`, so MQTT acceptance tests must register proto-mqtt. Add it as an engine dev-dependency (dev dependencies are skipped by `violations`).
  - `MqttConnectRefused` is matched in `Engine::connect`.
  - `EngineError` has three tables that must stay in sync: `code()`, args, and the classification list.
  - `Prepared.mqtt` and `TemplateField::Mqtt*` still name MQTT in send/vars/leaks. That is fine for AC-6, which counts only `RequestKind::`.
  - Clippy's rumqttc `disallowed-types` must still apply in the new crate.
  - `layering.rs:809` and `m2_model.rs:471` check where rumqttc is a dependency; update both.
  - Codec errors used `crate::EngineError`, so their messages must stay byte-identical.