# M7 discuss — split verdict, decisions, NEEDS-CONFIRM

Inputs: `research/scout-engine.md`, `research/scout-ui.md`, `research/scout-libs.md`, ROADMAP (M7/M8/M12 lines, contract "M7 → M12", M5/M6 split precedents), REQUIREMENTS UC22–UC24, UC50, UC55, UC65, ARCHITECTURE AR-01–05, AR-12/13, AR-20–26, AR-30–34, AR-40–44, AR-52, AR-60–62, AR-82–86, AR-101, AR-112, AR-120–127, §3 model, M4R-CONTEXT D57/D62/D64/D70 (all `user`), M6B discuss D24.
Autonomous mode: every decision below is `(auto-decided via discuss)`; the user reviews afterwards.

## 1. Phase split verdict: **split into M7A → M7B**

The scouts estimate 28 (engine), 29 (UI) and 37–45 (libs) AC. Merged at M6B granularity: shared kind foundation ≈ 5, GraphQL ≈ 8, WebSocket + SSE ≈ 12, gRPC ≈ 11, MCP ≈ 11, so about 47. That is above the ~40 AC ceiling, so M7 is split. The cut follows dependency, as M5/M6 did:
- **Shared foundation first.** Every protocol needs the request kind (model, format, badge, kind switch, New Request menu, editor plug point). WS, SSE, gRPC streams and MCP all need the same long-lived session channel (prepare/fork in `send_one`, `session://<tab_id>`, command channel, message log). The streaming body seam and the SSE parser in `sendrook-http` are reused by MCP Streamable HTTP. GraphQL is HTTP and only needs the kind.
- **So M7A = kind + GraphQL + WS/SSE (session infrastructure)**, and **M7B = gRPC + MCP**, the two heavy new dependency stacks that both sit on M7A's session channel.

Rejected: (a) no split (≈47 AC); (c) M7B gRPC / M7C MCP (≈11 AC each, below the preferred 20–30, three cycles for two siblings); (d) four phases (≈12 AC each; GraphQL alone demos none of the session work). M4B/M4C showed two independent siblings can share ~20 AC.

| Phase | UC | Est. AC | Depends on | Goal | Demo |
|---|---|---|---|---|---|
| **M7A-graphql-realtime** | UC22, UC23 | ≈ 25 | M3B, M4R, M4B, M6A (`SendScope`) | `RequestKind` + format 7, kind badges/switch/New Request, GraphQL editor (introspection, completion, docs explorer), WebSocket + SSE sessions with a timestamped log, all through the shared pipeline | Open "Countries", Load Schema, type `cap` and pick `capital` from completion, Run → JSON. Open "Chat stream", Connect `wss://` through the proxy, send JSON, see ↑/↓ rows with timestamps, Disconnect. An SSE request reconnects with `Last-Event-ID` |
| **M7B-grpc-mcp** | UC24, UC50 | ≈ 22 | M7A, M5A (trust) | gRPC over our own h2 (reflection or `.proto`, unary + 3 streaming kinds) and the MCP client (stdio/Streamable HTTP, tools/resources/prompts, JSON-RPC log), new crates `sendrook-grpc`, `sendrook-mcp`, format 8 | Invoke `helloworld.Greeter/SayHelloStream` by reflection and see 3 messages + trailers. Start `npx … files-mcp` (trusted workspace), call `search_files` from the schema form, read the JSON-RPC log |

New ROADMAP lines (they replace the `[ ] M7-protocols` line):
```
- [ ] **M7A-graphql-realtime** — Loại request (`RequestKind`, `format_version` 7), badge GQL/WS/SSE, đổi loại + New Request ▸ theo loại; GraphQL (editor query + variables, introspection, autocomplete `cm6-graphql`, docs explorer, artboard GraphQL light/dark); WebSocket + SSE (phiên sống qua đường gửi chung, log message có timestamp, composer, reconnect, artboard Realtime light/dark). *Demo: "Countries" tải schema → gợi ý `capital` → Run; "Chat stream" kết nối `wss://` qua proxy, gửi JSON, thấy log ↑/↓, ngắt; SSE tự nối lại với `Last-Event-ID`.* · cần: M3B, M4R, M4B, M6A · UC: UC22, UC23
- [ ] **M7B-grpc-mcp** — gRPC (crate `sendrook-grpc`: tonic codegen-only trên h2 của mình, `prost-reflect`, `protox`, server reflection; unary + server/client/bidi streaming; artboard Grpc) + MCP client (crate `sendrook-mcp`: JSON-RPC tự viết, stdio/Streamable HTTP, hai đời spec, workspace trust cho lệnh stdio; artboard McpClient); `format_version` 8. *Demo: gọi `Greeter/SayHelloStream` qua reflection thấy 3 message + trailer; chạy `files-mcp` qua stdio, gọi `search_files` từ form schema, xem log JSON-RPC.* · cần: M7A, M5A · UC: UC24, UC50
```
Phase log line: `- 2026-12-13 tách **M7-protocols** → M7A-graphql-realtime (UC22, UC23 + nền RequestKind/session) → M7B-grpc-mcp (UC24, UC50) — auto-decided via discuss (≈47 AC > ~40, cắt theo dependency như M5/M6; scout phases/M7-protocols/research/).`

Dependency graph (replace the two M7 lines):
```
               │       └─→ M7A ─┬─→ M7B ─→ M12 (cần M5C, M7B)
               │                └─→ M8
```
and in the paragraph: "M7 tách 2026-12-13 thành M7A (kind + GraphQL + WS/SSE + hạ tầng session) → M7B (gRPC + MCP); M8 cần M7A, M12 cần M7B."

Other edits:
- **REQUIREMENTS, Phase column:** UC22 → M7A, UC23 → M7A, UC24 → M7B, UC50 → M7B. Add under "Đọc bắt buộc": `**M7A/M7B** (tách M7 2026-12-13, auto): phases/M7-protocols/research/{scout-engine,scout-ui,scout-libs,discuss}.md; artboard {GraphQL,GraphQLDark,Realtime,RealtimeDark}.png (M7A), {Grpc,McpClient}.png (M7B).`
- **`cần:`** M8 `M7` → `M7A` (subscription = GraphQL kind + WS; MQTT/Socket.IO = session channel; SOAP is HTTP). M12 `M7 (MCP client)` → `M7B (MCP client)`.
- **Contract:** `- **M7B → M12:** crate `sendrook-mcp` (JSON-RPC framing, transport stdio/Streamable HTTP, dùng `sendrook_http::sse` của M7A) dùng lại cho MCP server.` Add a new contract line `M7A → M7B, M8` (§5).
- **STATE:** ROADMAP has 22 phase lines today (STATE's `total_phases: 21` is stale by the M6 split). After this split: **`total_phases: 23`, `completed_phases: 15`, `percent: 65`**, `next_phases: ["M7A"]`.
- **ARCHITECTURE §3:** `Body … | Graphql { query, variables, operation_name }`, `RequestKind = Http | Graphql | Websocket | Sse | Grpc | Mcp` (Mcp missing today).

PROJECT Key Decisions row:
`| 2026-12-13 | M7 | Tách M7-protocols thành M7A-graphql-realtime (UC22, UC23: RequestKind + format 7, GraphQL, WebSocket/SSE + hạ tầng session/streaming trong sendrook-http) → M7B-grpc-mcp (UC24, UC50: crate mới sendrook-grpc, sendrook-mcp, format 8); M8 cần M7A, M12 cần M7B | Scout ước 28–45 AC (gộp ≈47) > trần ~40 AC/phase; cắt theo dependency như M5/M6 (research/discuss.md) | auto |`

## 2. Decisions — M7A (plan now)

**Model and file format**
- **D1 — How the kind is stored.** → `Request.kind: RequestKind` is the single source of editor + transport. It is a tagged unit enum `http | graphql | websocket | sse`, `#[serde(default, skip_serializing_if = is_http)]`, so HTTP files are byte-identical (AR-22).
  - **GraphQL payload:** `Body::Graphql { query: String, variables: String, operation_name: Option<String>, extra }`. `variables` is JSON text as typed, so `{{var}}` is allowed. This follows ARCHITECTURE §3.
  - **WS/SSE payload:** `Request.realtime: Option<RealtimeSpec { messages: Vec<SavedMessage { name, format: Text|Json|Binary, text }>, ping_interval_s: Option<u32>, reconnect: Option<bool>, extra }>`. One struct for both kinds; SSE uses only `reconnect`.
  - **Subprotocol and handshake:** the subprotocol is a normal header row `Sec-WebSocket-Protocol`. Handshake headers/auth/settings reuse the Request fields.
  - **Tree:** `TreeNode.kind: RequestKind`, so the sidebar badge needs no method hack.
  - **Unchanged:** `Item` and every `Item::Request` match (AR-20).

  Reason: method strings would collide with custom HTTP methods. Per-kind payloads keep `extra` (AR-12). (auto-decided via discuss)
- **D2 — Format version.** Add `RequestKind::min_format_version()`: Http → none, Graphql/Websocket/Sse → `PROTOCOLS_FORMAT_VERSION = 7` (M7B adds Grpc/Mcp → 8). Workspace `save` raises `format_version` to the max over requests. A `Body::Graphql` under `kind: http` also counts as 7. The version is never lowered. `CURRENT_FORMAT_VERSION = 7`.
  - **Older builds:** read-only with `workspace.format_too_new`; an unknown kind/body is the existing per-file `workspace.parse` error. "Too new" tests use `CURRENT_FORMAT_VERSION + 1`; grep earlier pins of `7` first (KNOWLEDGE TZ M5C).

  Reason: same rule as formats 3/4/6. Each sub-phase raises only when its kind is used. (auto-decided via discuss)
- **D3 — Mismatched states and the kind switch.** New `RequestEdit::Kind(RequestKind)`, converted by the engine:
  - **http → graphql:** if the body is Raw JSON with a string `query`, lift `query`/`variables`/`operationName`; otherwise use an empty `Body::Graphql`. Method becomes `POST`.
  - **graphql → http:** the body is lowered to Raw JSON (pretty, with Content-Type kept).
  - **→ websocket/sse:** the body stays in the file (no data loss) and the transport ignores it; `realtime` gets defaults.
  - **Hand-edited mismatches:** `kind: graphql` with a non-GraphQL body sends that body as HTTP would, and the editor starts an empty query. `kind: http` with `Body::Graphql` is sent lowered, and the HTTP body pop-up shows "GraphQL" (as in the Main artboard list). Choosing GraphQL there is the same `RequestEdit::Kind(graphql)`.

  Reason: one engine-owned conversion (AR-04). No silent rewrite on load. (auto-decided via discuss)
- **D4 — specta.** New types derive `specta::Type`: `RequestKind`, `RealtimeSpec`, `SavedMessage`, `MessageFormat`, `GraphqlSchemaInfo`, `Session*` (D13). `bindings.rs` gets `M7A_TYPES`; regenerate with `UPDATE_BINDINGS=1`. Reason: AR-60. (auto-decided via discuss)

**GraphQL engine**
- **D5 — Wire encoding.** In private `resolve`, `Body::Graphql` lowers to `ResolvedBody::Raw { lang: Json, text: {"query", "variables"?, "operationName"?} }`.
  - **Variables:** interpolated, then parsed; empty → omitted; invalid → `graphql.variables_invalid {line, column}` before any network. Method always `POST` (GET out).
  - **Auto headers:** `Content-Type: application/json`, `Accept: application/graphql-response+json, application/json`, overridable (AR-42). cURL/snippet/HAR/history/console work unchanged; GUI = CLI (AR-04).
  - **Templates:** new `TemplateField::{GraphqlQuery, GraphqlVariables}`, with arms in `template`, `vars.rs`, `leaks.rs`, `history_mask.rs` (`mask_json` on variables) and `Template::of`.

  Reason: GraphQL is HTTP (scout-libs §1). No Rust GraphQL parser. (auto-decided via discuss)
- **D6 — Introspection.** `Engine::graphql_schema(request_id, ctx, refresh: bool) -> Result<GraphqlSchemaInfo { fetched_unix_ms, type_count, schema_json: String }, EngineError>`.
  - **How it is sent:** the request is sent through `run_scoped` with a `Working` body override = the introspection query, and `SendScope { console: true, scripts: Skip }`, tab `None` (no history). Auth, inherited headers, proxy and TLS all apply.
  - **Query:** one conservative June-2018-spec constant ported from graphql-js (MIT notice kept); no `specifiedByURL`/`isOneOf`, no retry flavours. Returns `data.__schema` minified.
  - **Errors:** non-2xx/non-JSON/`errors` → `graphql.introspection_failed {status, message}`; over **8 MiB** → `graphql.schema_too_large {bytes, max}`.
  - **Cache:** engine memory per (request id, resolved URL, environment id), dropped on workspace replace; `refresh` bypasses; no disk.
  - **Trigger:** explicit only ("Load Schema" in the empty docs aside, then "Refetch Schema"). Opening a tab sends nothing.

  Reason: no surprise network calls with real tokens. The schema goes through a command result once per fetch, not the response preview (AR-44 is about response bodies; the cap keeps IPC bounded). (auto-decided via discuss)
- **D7 — Out for GraphQL in M7A.** Subscriptions (UC65 → M8); SDL-file schema (later, no UC); GET/persisted queries, multipart upload, schema-aware variables validation, schema persistence (not planned). A selected `subscription` is sent over HTTP as-is; the server answers. (auto-decided via discuss)

**WebSocket / SSE engine + transport**
- **D8 — Where the code lives.** No new crate in M7A (`layering.rs` unchanged): `sendrook-http` modules `ws`, `sse` (pure, no tokio, unit + proptest) and the seams; engine `session.rs`, `graphql.rs`. New deps: `tokio-tungstenite` 0.30 `default-features = false` (dev adds `handshake`), npm `graphql` 17 + `cm6-graphql` 1.0 (MIT, AR-112); `cargo deny` stays green. Reason: transports need private `connect::open`/`tls`; M7B's crates call the public seams. (auto-decided via discuss)
- **D9 — HTTP seams.**
  - **`connect::open`:** `ws`→plain, `wss`→TLS; an Upgrade through an HTTP proxy always tunnels (CONNECT); ALPN becomes a parameter (`Alpn::{H2H1, Http1, H2}`) in `ConfigKey`; `wss` forces `http/1.1`.
  - **`pub connect_upgrade(&ResolvedRequest, &SendOptions, cancel) -> Result<Upgraded { sent: SentRequest, head: ResponseHead, timing, tls_info, io, leftover: Bytes }, HttpError>`:** our `h1` codec writes the GET with exact casing/order (AR-42/33). It checks `101` + `Sec-WebSocket-Accept` (ring SHA-1) and that the subprotocol is one we offered, then returns the leftover bytes, which go to `WebSocketStream::from_partially_read`.
  - **`pub send_streaming(..) -> Result<Streamed { sent, head, timing, chunks: mpsc::Receiver<Result<Bytes, HttpError>> }, HttpError>`:** a stream-the-last-hop variant of `exchange`, so redirects, cookies and Digest/SigV4 are reused. SSE gets the auto header `Accept-Encoding: identity`.
  - `settings.timeout_ms` bounds connect + handshake only. Not in M7A: permessage-deflate, RFC 8441 (WS over h2).

  Reason: one connect path with timing/proxy/client certs (AR-40/41). (auto-decided via discuss)
- **D10 — One pipeline (AR-30).** Extract stages trust gate → secrets → pre-request scripts → resolve → root checks → auth → `console.begin` → `send_options` + jar into `pub(crate) fn prepare(..) -> Prepared`. Both `send_one` and `Engine::open_session` call it.
  - Pre-request scripts run on the handshake behind the same gate; post-response scripts and assertions are skipped (`Diagnostic session.post_skipped` if any). Console: one handshake entry (`finish` on open/failure); messages never go to the console.

  (auto-decided via discuss)
- **D11 — WebSocket behaviour.**
  - **Composer:** Text, JSON (validated: `ws.json_invalid`), Binary (base64: `ws.binary_invalid`). Auto-pong by tungstenite; `ping_interval_s` (default off) sends logged Pings.
  - **Close:** Disconnect sends 1000; received code + reason shown; 1005/1006/1015 never sent.
  - **Limits:** `max_message_size` 16 MiB, `max_frame_size` 16 MiB. Larger → `ws.message_too_large` and the session closes 1009.
  - **Reconnect:** `reconnect` (default off for WS) applies only after an unexpected close: backoff 1→2→4…30 s until Disconnect, and every attempt is logged.

  (auto-decided via discuss)
- **D12 — SSE behaviour.** WHATWG §9.2 parser: BOM strip, CR/LF/CRLF, comments logged as keep-alive, `event`/`id` (NUL-free)/`retry` (digits only), dispatch on blank line, incomplete event at EOF dropped. Non-200 or non-`text/event-stream` → `sse.bad_response {status, content_type}`, no retry; 204 → stop. `reconnect` defaults on for SSE (`retry`, default 3000 ms, + `Last-Event-ID`), each reconnect logged. Receive-only, no composer. (auto-decided via discuss)
- **D13 — Session API and log storage.**
  - **Entry point:** `Engine::open_session(tab_id, request_id, ctx, events: mpsc::Sender<SessionEvent>, cancel) -> Result<SessionHandle, EngineError>`. `SessionHandle::{send(OutgoingMessage), close(code?, reason?)}` sits over an `mpsc<SessionCmd>`.
  - **Events (AR-52):** `SessionEvent::{Open { handshake: SessionHandshake { sent, head, timing, subprotocol } }, Message(SessionMessage { seq, dir: Sent|Received|Info, at_unix_us, kind: Text|Binary|Ping|Pong|Close|Event|Comment|Reconnect, preview ≤ 64 KiB, size, sse_event?, sse_id? }), Reconnecting { attempt, delay_ms }, Closed { code?, reason?, by: Client|Server|Error(ErrorInfo)|Cancelled } }`.
  - **Log:** engine ring per session (last 5,000 messages / 32 MiB); full message via `Engine::session_message(tab_id, seq) -> MessageBody { text|base64, truncated }`, capped 2 MiB (AR-44).
  - Cancel (AR-34) → `Closed { by: Cancelled }`; every session closes when the workspace session is replaced.

  (auto-decided via discuss)
- **D14 — History.** One entry per session at close: `sent` = masked handshake, `response` = handshake head, body = JSONL transcript (`{seq, dir, at, kind, size, text}`) cut to `max_body_bytes` with `truncated`, JSON messages masked by `history_mask::mask_json`; no store migration. GraphQL = normal HTTP entry. Reason: AR-83/85 without a schema change. (auto-decided via discuss)
- **D15 — Runner, load, monitor, CLI.**
  - Runner/load/monitors: `select`/`prepare_load` skip `websocket`/`sse` with `Diagnostic run.kind_skipped {kind}` (counted in `RunTotals.skipped`); GraphQL runs like HTTP incl. scripts/assertions.
  - CLI `send`: GraphQL works (`sendrook.send/1` unchanged); WS/SSE → `send.kind_unsupported {kind}` with the setup-error exit code. Streaming CLI commands: out (no UC).

  (auto-decided via discuss)
- **D16 — Import / export.**
  - **Import:** Postman `mode: graphql`, Bruno `body:graphql` + `body:graphql:vars`, Insomnia body `mimeType` ~ `graphql` → `kind: graphql` + `Body::Graphql` (variables as text), no `graphql_as_raw`/`block_kept`. Insomnia `websocket_request`/`ws-req_*` → `kind: websocket` (name, url, headers, auth) instead of `resource_skipped`. gRPC stays skipped until M7B.
  - **Export:** Postman graphql → `mode: graphql`; cURL/snippets: graphql = lowered POST, SSE = plain GET, WS → `export.kind_unsupported`; HAR/OpenAPI: graphql as JSON POST; ws/sse in Postman/HAR/OpenAPI → `export.kind_skipped {kind}`.

  (auto-decided via discuss)

**App + UI**
- **D17 — IPC.**
  - **Commands:** `graphql_schema(request_id, refresh)`, `session_open(tab_id, request_id, draft?)`, `session_send(tab_id, message)`, `session_close(tab_id)`, `session_message(tab_id, seq)`. `item_create` gains `request_kind: Option<RequestKind>`.
  - **Event:** `session://<tab_id>` to `Tab.owner` looked up per event (detach). `SessionSlot` per tab in `Windows` (like `RunSlot`), closed on tab/window close and workspace switch; second open → `session.busy`. Registered in `collect_commands!`, `build.rs`, `capabilities/default.json`, `contract.rs`.

  Reason: `ResponseEvent` is one-shot (AR-61/62). (auto-decided via discuss)
- **D18 — Editor plug point.** `App.svelte` `requestPane` branches on `kind`: `RequestEditor` (http), `components/protocols/GraphqlEditor.svelte`, `RealtimeEditor.svelte`. All of them keep `data-testid="request-pane"` and the focus/`commitEdits`/`holdEdits` contract.
  - `RequestTabs` takes a `tabs` prop; GraphQL: Query · Variables · Headers · Auth · Scripts · Settings · Docs; response = `ResponseViewer` unchanged.
  - `send`/`cancel` dispatch by kind: ⌘↵ = Run (GraphQL) or Connect/Send composer (WS); ⌘. = Disconnect. No private keydown.

  (auto-decided via discuss)
- **D19 — Kind switch + New Request.**
  - **New Request:** sidebar `+` menu and row context `New Request ▸ HTTP ⌘N · GraphQL · WebSocket · Server-Sent Events` (native submenu). Palette commands `new-request-graphql|websocket|sse`.
  - **Switch:** GraphQL kind `PopUp` (`GQL ▾`) lists HTTP/GraphQL/WebSocket/SSE; the HTTP method pop-up gains the same kinds after a separator; Realtime `Segmented` switches WS ⇄ SSE (MQTT/Socket.IO `disabled`, M8); row context `Request Kind ▸` everywhere. All via `RequestEdit::Kind`. (auto-decided via discuss)
- **D20 — Badges + colour tokens.** `kindLook(kind, method)` in `lib/ui/method.ts`: GQL → `m-gql`, WS/SSE → `m-stream`. It is used by the sidebar, tab bar, history, palette, runner and docs. Contrast pairs are added for `--m-gql`/`--m-stream` on `--sel-bg`. This departs from the artboard source classes (`m-patch`/`m-other`) and is recorded as such. Reason: the DS tokens (UI-HANDOFF) are the documented source and already shipped. (auto-decided via discuss)
- **D21 — Artboard headers vs D57/D62/D70 (user decisions, binding).**
  - No toolbar title/subtitle over a protocol request; header strip exempt (D64).
  - GraphQL: "Refetch Schema" in the docs aside bar, caption "Schema loaded 23:01 · 18 types"; the subscription footer hint appears only when the document has a `subscription` and says it is not supported yet. Realtime: "Connected 4 min · 38 messages" in the request line after the status pill.

  (auto-decided via discuss)
- **D22 — GraphQL editor.** `graphql` + `cm6-graphql` are lazy-loaded with `import()` on the first GraphQL tab.
  - `buildClientSchema(schema_json)` feeds `updateSchema` + the docs explorer (editing aid like `tokenize`; engine owns introspection and sending, AR-04). Lint is display-only, never blocks Run. Operation picker lists document operations, writes `operation_name`. Variables: JSON CM + `variableExtensions`.
  - Completion styled as kit `.menu` (selected `--accent`/`--fg-on-accent`) via `.cm-tooltip-autocomplete` rules in `cm/index.ts` `theme`. Docs explorer: own `GraphqlDocs.svelte` (search, breadcrumb stack, field → type rows, `description` via `marked` + `dompurify`, `onShowInDocs` syncs the highlight).

  (auto-decided via discuss)
- **D23 — Realtime editor + log.**
  - **Log:** `components/protocols/MessageLog.svelte` = `VirtualList` (row-height token/constant pair) + follow-tail; filter + `Segmented` All/Sent/Received + Clear (UI view and engine ring); selection → aside with pretty JSON via `session_message`. Reused by M7B.
  - **Composer:** `Segmented` Text/JSON/Binary, "Saved messages" `PopUp` (+ "Save current…"), Send ⌘↵. Connection card: negotiated subprotocol (read-only), auth source, ping seconds, Reconnect `Switch`. Headers/Auth/Settings in a collapsed tab strip above the log (not on the artboard; recorded).

  (auto-decided via discuss)
- **D24 — Fidelity, fixtures, responsive.**
  - **Refs:** `render-refs.sh` renders `GraphQL`, `GraphQLDark`, `Realtime`, `RealtimeDark` (exports exist; add `VARIANTS` if they are `dark=true` sources).
  - **Pairs:** `graphql-light/dark`, `realtime-light/dark` with D64 regions. Fixtures `dev/screens/{graphql,realtime}.ts` use the artboard data; realtime drives `session://` with `emitEvent`. `fixture-data.ts`: `countries` → `kind: graphql`, `chat` → `kind: websocket`.
  - **Masks:** extra GraphQL tabs + `ResponseViewer` tab strip `phase:"D18"`; subscription hint `phase:"M8"`. The 24 `phase:"M7"` masks narrow to the gRPC/MCP rows, re-tagged `phase:"M7B"` (grep `app/ui/src/dev/*.test.ts` for earlier pins first, KNOWLEDGE M5C).
  - **Responsive:** `graphql`, `graphql-vi`, `realtime`, `realtime-vi` at 1024/1285/1600; panes `flex-wrap`, asides collapse below 1285. Gate ≥ 98 %/16 + SSIM ≥ 0.95 (D45); capture is the last task.

  (auto-decided via discuss)
- **D25 — i18n.** One new `locales/{en,vi}/protocols.ftl` (`graphql-*`, `realtime-*`; M7B appends `grpc-*`, `mcp-*`), palette `palette-cmd-new-request-*`, sidebar/menu keys. All new error/warning codes go in `errors.ftl` en/vi. Server data (field names, messages) is never translated (AR-127), and times go through `Intl` (AR-125). (auto-decided via discuss)
- **D26 — Tests.**
  - `mod m7a;` in existing `tests/acceptance_m5a/main.rs` (engine/cli/import/app); UI `tests/acceptance/m7a/`; transport tests in existing `sendrook-http` binaries.
  - Local servers only (AR-101): WS echo (`accept_hdr_async`, rcgen TLS, CONNECT proxy); scripted SSE over raw TCP (CRLF mixes, drop + `Last-Event-ID`, 204); hyper GraphQL with a canned introspection fixture (`SOURCE.txt` + licence).

  (auto-decided via discuss)

## 3. Decisions — M7B (fixed now; re-discussed when planned)

- **D27 — Crates.** `sendrook-grpc: {model, http}` and `sendrook-mcp: {model, http}`, with engine depending on both. `layering.rs` `allowed()` is extended. `sendrook-http` exports `h2_connect(url, settings, opts) -> H2Conn { sender, timing, tls_info }` (ALPN `h2` only; h2c prior knowledge for `http://`). (auto-decided via discuss)
- **D28 — gRPC stack.**
  - **Crates:** `tonic` `default-features = false, features = ["codegen"]` over our `SendRequest` wrapped as a tower service. A custom `DynamicCodec` over `prost-reflect` `DynamicMessage` (serde JSON mapping). `protox` for `.proto` (in `spawn_blocking`, paths under root, AR-86). `tonic-reflection` client v1 with v1alpha fallback.
  - Unary + server/client/bidi; metadata incl. `-bin`, trailers, status details; deadline via `grpc-timeout` + client timeout. Out: gRPC-Web/Connect, compression.
  - `kind: grpc`, format 8, `GrpcSpec { source: Reflection|Proto{files, import_paths}, method, messages }` (metadata = header rows).

  (auto-decided via discuss)
- **D29 — MCP client.**
  - Own JSON-RPC 2.0 client (no `rmcp`; it stays the M12 server candidate/test oracle), both revisions: 2026-07-28 (`server/discover`, `_meta`, `Mcp-Method`/`Mcp-Name`, MRTR) and legacy 2025-11-25 (+ 06-18/03-26: `initialize`, `Mcp-Session-Id`, 404 → re-init), era detection per the spec's backward-compatibility rules.
  - Transports: stdio (`tokio::process`, `SPAWN` mutex, `kill_on_drop`, stderr in the log) and Streamable HTTP (`send_streaming` + `sse`). Tools/resources/prompts list (cursor) + call/read/get; raw JSON-RPC log, masked in history.
  - Server→client: `ping` → `{}`, others → -32601 (logged); MRTR `input_required` shown, not answered. OAuth out (static headers + collection Auth). `kind: mcp`, format 8.

  (auto-decided via discuss)
- **D30 — MCP stdio trust.** `trust::census` counts stdio MCP requests. When the workspace is untrusted, the launch is refused with `workspace.trust_required` (not skipped). CLI needs `--trust`. `import_commit` untrusts when it brings a stdio command. Relative `cwd` must pass the AR-86 root check.
  - Env: `PATH` from a one-time login-shell lookup (macOS GUI) + `HOME` + interpolated user rows (secrets masked). Confirm before a tool annotated `destructiveHint`.

  (auto-decided via discuss)
- **D31 — CLI/runner.**
  - CLI `send`: gRPC unary + MCP `tools/call` one-shot (`--format json`); streaming kinds → `send.kind_unsupported`. Runner/load/monitor skip grpc/mcp (`run.kind_skipped`).
  - Fidelity `grpc-light/dark`, `mcp-light/dark` via `VARIANTS` `GrpcDark`/`McpClientDark` (as M6B D24); last protocol masks removed.

  (auto-decided via discuss)

## 4. NEEDS-CONFIRM

1. **Split itself (§1).** M7 is cut into M7A/M7B (auto). The user had set the ~40 AC ceiling, but this cut is not user-chosen.
2. **WS/SSE through a real corporate proxy/PAC and a real public server (M7A, [manual]).** Local CONNECT-proxy tests cover the code path. System proxy/PAC + real `wss://` (e.g. a public echo) can only be observed on a real machine (precedent M3B).
3. **Native `New Request ▸` / `Request Kind ▸` submenus (M7A, [manual]).** Native menus are not visible to jsdom or the fidelity capture (precedent M4C AC-16).
4. **Live session across sleep/wake and network change (M7A, [manual]).** The reconnect/close behaviour after a lid close or a Wi-Fi switch.
5. **Completion feel on a large real schema (M7A, [manual]).** Typing latency with a multi-MB schema (e.g. GitHub) in a release build. Scripts only check correctness on the fixture schema.
6. **Rule interpretations to review:** D6 schema over IPC up to 8 MiB as a command result (AR-44 read as a response-preview rule); D6 explicit-only introspection; D20 DS tokens over artboard badge classes; D11/D12 reconnect defaults (WS off, SSE on).
7. **New dependencies pass `cargo deny`/licence review:** `tokio-tungstenite` (M7A); `tonic`, `prost-reflect`, `protox`, `tonic-reflection` (M7B); npm `graphql`, `cm6-graphql` (MIT). CI checks it; listed so the planner does not assume.

No user-owned Key Decision is revisited. D21 keeps the user decisions D57/D62/D70. The only non-user rows touched are the ROADMAP structure (split) and the stale `total_phases` (STATE).

## 5. Integration contract sketch — M7A exports (→ M7B, M8)

- **model:** `RequestKind` (+ `min_format_version`, M7B adds `Grpc`/`Mcp`), `Request.{kind, realtime}`, `Body::Graphql`, `RealtimeSpec`/`SavedMessage`/`MessageFormat`, `TreeNode.kind`, `RequestEdit::Kind`, `TemplateField::{GraphqlQuery, GraphqlVariables}`, `SessionEvent`/`SessionMessage`/`SessionHandshake`/`SessionCmd`/`OutgoingMessage`/`MessageBody`, `GraphqlSchemaInfo`.
- **workspace:** `PROTOCOLS_FORMAT_VERSION = 7`, format = max of `min_format_version` over requests.
- **http:** `Alpn`, `connect_upgrade -> Upgraded`, `send_streaming -> Streamed`, pure `sse::{Parser, SseEvent}`, `connect::open` scheme map ws/wss + CONNECT for upgrades (M7B adds `h2_connect`).
- **engine:** `pub(crate) prepare -> Prepared` (shared with `send_one`), `Engine::{open_session, session_message, graphql_schema}`, `SessionHandle`, the session registry closed on workspace replace, `run.kind_skipped`, `send.kind_unsupported`, `export.kind_skipped|kind_unsupported`.
- **app:** `session_open|send|close|message`, `graphql_schema`, `item_create(.., request_kind)`, event `session://<tab_id>`, `SessionSlot`.
- **UI:** `kindLook`, `requestPane` kind branch, `RequestTabs` `tabs` prop, `components/protocols/MessageLog.svelte` (virtual + follow-tail, reused by gRPC streams and the MCP JSON-RPC log), `lib/session.ts` store (listen-before-open), `locales/*/protocols.ftl`.
