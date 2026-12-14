# M8A plan review 1: `M8A-CONTEXT.md` + `M8A-01-PLAN.md`

Reviewed 2026-12-14. Inputs: `../M8-protocols-extra/research/discuss.md` (D1–D17, M8B notes), `ARCHITECTURE.md` (AR-01–05, 12, 13, 22, 24, 30, 33, 34, 40–44, 52, 60–62, 72, 82–86, 91, 101, 112, 120–127), `agents/KNOWLEDGE.md` `failure:` entries (M5B–M7B), precedent `M7B-01-PLAN.md`, `.cache/ckit/m7b-gate.sh`, `M7A/research/plan-review-1.md`, and the code at HEAD `a8af5f95` (matches `M8A_BASE`). Symbols checked with `codegraph query` and targeted reads: `RequestKind`/`min_format_version` (`protocol.rs:12-35`), `MessageKind` (`protocol.rs:391`, already has `Open`/`Event`/`Data`/`Ping`/`Pong`), `kinds_format_version`/`uses_assertions` (`workspace/src/lib.rs:1517-1532`), `Prepared` (`send.rs:90`), `connect_upgrade` (`http/src/ws.rs:37`), `redact_exchange` + `url` (`console_redact.rs:164, 280-300`), `mask_json` (`history_mask.rs:194`), `session::history::Entry::push` (`session/history.rs:64`), `Node::kind_skipped` (`run.rs:54`), `har::kind_skipped` (`import/src/export/har.rs:475`), `AppState::session` (`windows.rs:546`), `build.rs` `COMMANDS`, `TemplateField` (`model/src/vars.rs:182`).

**Verdict: NEEDS-FIX**: 3 P1 · 11 P2 · 10 P3.

**What holds up.** Every AC carries a verify command and a task. The 4 `[manual]` clauses (AC-03.h, AC-05.j, AC-09.i, AC-22.f) give real reasons. The layering holds: `connect_upgrade` already takes the caller's headers, checks an offered `Sec-WebSocket-Protocol`, goes through proxy CONNECT and TLS, and keeps `leftover`. The dialects need nothing from `sendrook-http`, and `base64`/`serde_json` are already engine deps. Masking of CONNECT and `connection_init` really is the one rule. `mask_json` is a byte scanner that does not need valid JSON, so `40/admin,{"token":"…"}` is masked through the `token` entry in `sensitive::QUERY`. The learned secrets cover other key names. No new crate: `Cargo.lock` already lists `rcgen`, `tokio-rustls` and `tokio-tungstenite` under `sendrook-engine` (they are dev-deps today), so D22's optional normal deps leave the lock unchanged. The `M8` mask pins are only `app/ui/src/dev/fixture.test.ts:361,469`, and T14 owns them. The 8 `"phase": "M8"` masks in `screens.json` match the 2 + 6 of AC-23. All named host binaries and `--test` filters exist (`runner/{graphql_send,kind_skip,export_kinds,session_*}`, `run_ipc/session_live`, `codes_m4c`, `acceptance_extra`, `m3_model`, `format`). The `[red:]` files of T1 and T4–T15 are new modules under existing hosts. The gate copies the M7B pattern (`:(glob)` pathspecs, `set -o pipefail`, i18n with `env -u CARGO_BUILD_BUILD_DIR`).

---

## P1: blocks coding

### P1-1 · PLAN T1 `[file:]` + CONTEXT AC-02.f · T1 cannot compile or pass its own verify inside its file list
**Wrong.** T1 adds two fields to `Request`, three to `SessionMessage` and a variant to `SessionCmd`. Its `[file:]` covers only `model/src`, `m3_model*`, `acceptance_extra*`, a handful of engine files, and the `mod` hosts. The compile breaks fall outside that list:
- **`Request` struct literals.** Checked with `rg -U "grpc: …\n mcp:"`. There are 56 files: `crates/import/src/{postman,curl,har,openapi,insomnia,bruno/map}.rs`, `crates/engine/src/assertions.rs`, 19 files under `crates/engine/tests`, 12 under `crates/cli/tests`, 7 under `app/src-tauri/tests`, 2 under `crates/import/tests`, 2 under `crates/template/tests`, `crates/workspace/tests/{common/mod.rs,roundtrip_prop.rs}`, and `crates/model/tests/{edit_scripts,m1_logic,m2_model,m3b_model,model_serde}.rs`. `Request` has no `Default`, so each literal must name the new fields.
- **`SessionMessage` literals** in `crates/engine/src/{grpc/run.rs,mcp.rs}`, `crates/engine/tests/runner/session_ws.rs` and `crates/engine/tests/acceptance_m5a/{m7a,m7b}/{model,support}.rs`.
- **`SessionCmd` match.** `crates/engine/src/grpc/run.rs:369-397` matches `Send`/`EndStream`/`Close` with no catch-all, so it fails to compile once `Emit` exists.
- **`RequestKind` match.** `crates/import/src/export/har.rs:476` `kind_skipped` is an exhaustive match. The plan says T1 handles "export collection", but that logic lives in the import crate, not in `export_collection.rs`.
- **Version pins.** `cargo test -p sendrook-model` (in T1's verify) fails on two more pins that AC-02.f does not list: `crates/model/tests/m2_model.rs:219-224` (`Grpc.min_format_version() == Some(CURRENT_FORMAT_VERSION)`) and `crates/model/tests/scripts_types.rs:27-31` (`Mcp…`). Both become `Some(8) != Some(9)`.

**Fix.** Replace T1's `[file:]` with:
> `[file: crates/model/src/, crates/model/tests/, crates/workspace/src/lib.rs, crates/workspace/tests/, crates/template/src/, crates/template/tests/, crates/engine/Cargo.toml, crates/engine/src/error.rs, crates/engine/src/lib.rs, crates/engine/src/graphql.rs, crates/engine/src/send.rs, crates/engine/src/export.rs, crates/engine/src/export_collection.rs, crates/engine/src/vars.rs, crates/engine/src/leaks.rs, crates/engine/src/history_mask.rs, crates/engine/src/assertions.rs, crates/engine/src/grpc/run.rs, crates/engine/src/mcp.rs, crates/engine/src/session.rs, crates/engine/src/session/dialect.rs, crates/engine/src/session/socketio.rs, crates/engine/src/session/socketio/, crates/engine/src/session/graphql_ws.rs, crates/engine/src/session/graphql_ws/, crates/engine/src/fixture.rs, crates/engine/src/fixture/, crates/engine/tests/, crates/cli/Cargo.toml, crates/cli/tests/, crates/import/src/, crates/import/tests/, app/src-tauri/Cargo.toml, app/src-tauri/tests/, locales/en/errors.ftl, locales/vi/errors.ftl]`

In T1's description add: "thêm `graphql_ws: None, socketio: None` vào mọi literal `Request {…}` và `event: None, ack_id: None, op_id: None` vào mọi literal `SessionMessage {…}` (bước green, không đổi assertion); `har::kind_skipped` nhánh `Socketio => "socketio"`". This follows M7B T1, whose `[file:]` named the same crate test dirs.

Replace AC-02.f with:
> AC-02.f: pin cũ `CURRENT_FORMAT_VERSION == 8` (`crates/model/tests/m3_model/{m7a,m7b}.rs`, `crates/workspace/tests/acceptance_extra/format_rpc.rs`, `crates/engine/tests/acceptance_m5a/m7b/format.rs`) chuyển sang so với hằng / 9; pin "kind mới nhất = `CURRENT_FORMAT_VERSION`" (`crates/model/tests/m2_model.rs` `format_versions_read_current_create_one`, `crates/model/tests/scripts_types.rs` `ac01_d_current_format_version_is_the_newest_kind_version`) đổi sang `RequestKind::Socketio`; `Grpc`/`Mcp` vẫn `Some(8)`; `RPC_FORMAT_VERSION` vẫn 8 (thay M7B AC-02.d `== 8`)

### P1-2 · CONTEXT Hợp đồng chung › Engine + PLAN T1/T5/T9 · interpolation of `init_payload`/`auth`/`graphql_ws.url` must live in `prepare` (`send.rs`), which T5 does not own and T9 edits in parallel
**Wrong.** Spec fields are templated inside `prepare`, so they share the variable scope (including locals that a pre-request script sets) and report their secrets. The precedent is `Prepared.grpc_message` and `Prepared.mcp` at `send.rs:106-109`, with `Prepared.secrets` feeding `Entry::learn`. D1/D8/D20 require the same for `graphql_ws.init_payload` and `socketio.auth` ("giá trị secret đã nội suy … đưa vào `Entry::learn`"), but no contract names a `Prepared` field. T5 owns only `session.rs` and `dialect.rs`. T9 owns `send.rs` and runs in the same layer as T5 (both depend on T1, T2, T4). T5 would have to either edit `send.rs` (a race and an ownership breach) or interpolate outside `prepare`, which drops script locals and the secret list. `graphql_ws.url` has no template rule at all: AC-08 only uses a literal URL.
**Fix.** Add to **Hợp đồng chung › Engine**:
> - `prepare` (`send.rs`): `Prepared` thêm `pub(crate) graphql_ws: Option<GraphqlWsSpec>` và `pub(crate) socketio: Option<SocketioSpec>` = bản đã nội suy (`graphql_ws.url` nội suy như URL request, `init_payload` = `TemplateField::GraphqlInitPayload`, `auth` = `TemplateField::SocketioAuth`; cùng phạm vi biến với URL/header, kể cả biến local do pre-request script đặt); secret đã chèn vào `Prepared.secrets` (như `Prepared.mcp`). `prepare` không kiểm JSON; kiểm "JSON object" (`graphql.init_payload_invalid`/`sio.auth_invalid`) là việc của `open_session` sau `prepare`, trước `connect_upgrade`.

Add that bullet to T1's description: T1 writes it in full, not as a skeleton, because `send.rs` is already in its list. Add to T5: "đọc `Prepared.{graphql_ws, socketio}`, không sửa `send.rs`".

### P1-3 · CONTEXT AC-15 / AC-15.a · the expected history `sent.url` contradicts the shipped masking rule
**Wrong.** History entries of live sessions go through `history.rs:443` → `console_redact::redact_exchange` → `console_redact::url`. That function replaces the value of any query parameter whose name is in `sensitive::QUERY`, and `token` is the first entry (`sensitive.rs:17`). So a `?token=1` handshake is stored as `?token=***&EIO=4&transport=websocket`. AC-15.a expects `?token=1&…`. The T0a/T8 red test could pass only by breaking the one masking rule (AR-83), which D8 forbids. Note that `1` is not learned as a secret: `MIN_SECRET = 3`, so the JSONL body is not affected.
**Fix.** Replace AC-15.a with:
> AC-15.a: phiên SIO đóng → history đúng 1 mục mới; `sent.url` = `ws://127.0.0.1:<ps>/socket.io/?token=***&EIO=4&transport=websocket` (tham số `token` che bởi luật có sẵn `console_redact::url`, AR-83; handshake trên dây vẫn `?token=1`, AC-09.a)

In the AC-15 row, change "SIO `sent.url` = `ws://…/?token=1&EIO=4&transport=websocket`" to "SIO `sent.url` = `ws://127.0.0.1:<ps>/socket.io/?token=***&EIO=4&transport=websocket`". Also change T8's contract line "`sent.url` = URL WS thật đã gửi" to "`sent.url` = URL WS đã gửi sau che (`token=***`)".

---

## P2: fix before coding

### P2-1 · PLAN T11 · the palette catalogue pin has no owner
`app/ui/tests/acceptance/m2/palette.test.ts:264-292` asserts `expect([...COMMAND_IDS].sort()).toEqual([...planned].sort())`. Adding `new-request-socketio` breaks it, no task lists the file, and only TZ would find it (the KNOWLEDGE 2026-12-14 "pin chéo phase" pattern).
**Fix.** T11: add `app/ui/tests/acceptance/m2/palette.test.ts` to `[file:]`. Add to the description "pin catalogue M2 thêm `// M8A AC-03.f` `'new-request-socketio'`", and append `&& pnpm -C app/ui test:acceptance tests/acceptance/m2/palette.test.ts` to `[verify:]`.

### P2-2 · PLAN T14 + CONTEXT AC-23.d · the M4R fixture screen table has no owner
`app/ui/tests/acceptance/m4r/fixture.test.ts:82` asserts `expect([...ids].sort()).toEqual(SCREENS.map(([s]) => s).sort())` over `FIXTURE_SCREENS`. Registering `realtime-sio` and `graphql-subscribe` breaks it. Its `SCREENS` table also drives `ac28_a_ready_with_root`, so it needs rows `['realtime-sio', 'realtime-editor']` and `['graphql-subscribe', 'graphql-editor']`, or whatever root the modules declare.
**Fix.** Add `app/ui/tests/acceptance/m4r/fixture.test.ts` to T14's `[file:]` and append `&& pnpm -C app/ui test:acceptance tests/acceptance/m4r/fixture.test.ts` to its `[verify:]`. Replace AC-23.d with:
> AC-23.d: pin mask phase ở `app/ui/src/dev/fixture.test.ts` (dòng có `'M8'`) đổi sang `'M8B'`; bảng màn `app/ui/src/dev/fixture.test.ts` (`TABLE`), `tests/acceptance/design-fixture-screens.test.ts` và `tests/acceptance/m4r/fixture.test.ts` (`SCREENS`) thêm `realtime-sio`, `graphql-subscribe` với root testid của module

### P2-3 · PLAN T11 ∥ T12 · race on `app/ui/tests/acceptance/m7a/kinds.test.ts`
This file holds T11-side pins: exact lists `KINDS.map(k => 'new-menu-request-'+k)` (l.176), `ctx-request-kind-*` (l.208), and the tail of the method pop-up (l.221). It also holds the T12-side pin, socketio `aria-disabled` (l.179). T12 owns the file and runs `test:acceptance tests/acceptance/m7a` in its verify, but both tasks depend only on T3 and run in parallel. Whether T12's verify passes then depends on whether T11 has merged.
**Fix.** T12 `[depends: T3, T11]`, and add to T12's description: "bước green cũng thêm `'socketio'` vào `KINDS` của `tests/acceptance/m7a/kinds.test.ts` (pin danh sách loại do T11 đổi)". Update the width line: `tầng: 1·4·6·4·3·1·1`.

### P2-4 · PLAN T3 + CONTEXT › IPC · the new permission comes from `build.rs`, not a hand-written file in `permissions/`
`app/src-tauri/permissions/` holds only `autogenerated/*.toml`. Each comes from the `COMMANDS` array in `app/src-tauri/build.rs` (l.170-180 list `session_*`), and `acceptance_m1b` checks every grant against that array. T3's `[file:]` lacks `build.rs`.
**Fix.** Add `app/src-tauri/build.rs` to T3's `[file:]`. In **Hợp đồng chung › IPC** replace "(permission khai trong `app/src-tauri/permissions/` như các lệnh khác)" with "(thêm `"session_emit"` vào `COMMANDS` của `app/src-tauri/build.rs`, sinh `permissions/autogenerated/session_emit.toml`, commit cả file sinh)".

### P2-5 · CONTEXT › Engine + PLAN T1/T5 · `emit` on gRPC/MCP sessions has no owner and returns the wrong code
The contract says "`emit` trên phiên không phải SIO → `session.cmd_unsupported {cmd: "emit"}`". The MCP loop (`mcp.rs:886-893`) has a catch-all that replies `send.kind_unsupported {kind: mcp}`. The gRPC loop (`grpc/run.rs:369`) needs a new arm (see P1-1). Neither file belongs to T5.
**Fix.** Add to T1's description: "nhánh `SessionCmd::Emit(_)` trong `grpc/run.rs` và `mcp.rs` trả `EngineError::SessionCmdUnsupported { cmd: "emit" }`". Add clause:
> AC-11.h: `SessionHandle::emit` trên phiên gRPC (`Greeter.SayHello` stream) hoặc MCP → `session.cmd_unsupported {cmd: "emit"}`; phiên vẫn mở

### P2-6 · CONTEXT › Feature `fixture` · tests would have to invent two fixture methods
AC-07.h ("server `kill` giữa phiên subscription") needs `GqlFixture::kill()`, which the contract does not have. AC-14.d ("server nhận `41/admin,` rồi close 1000") needs the close codes the SIO server saw, but `SioFixture` has no `closes()`.
**Fix.** In **› Feature `fixture`** change `GqlFixture { addr, ca_pem, url(), handshakes(), frames(), closes() -> Vec<(u16, String)> }` to `GqlFixture { addr, ca_pem, url(), handshakes(), frames(), closes() -> Vec<(u16, String)>, kill() }`, and add `closes() -> Vec<(u16, String)> /* close frame client gửi */` to `SioFixture`.

### P2-7 · CONTEXT D16 + › Hằng + › Mã · `SIO_CONNECT_WAIT` "mặc định 20 s" is false, and a timeout has no code
The effective `timeout_ms` defaults to `0`, which means no limit (`model/src/settings.rs:91`, AR-43). An SIO server that never answers `0{…}` or `40` would therefore keep the session in Connecting forever. No code in D15 covers a CONNECT or open-packet timeout, so a test or driver would invent one. The precedent is `mcp.rs:103-106`, where `0 → DEFAULT_TIMEOUT`.
**Fix.** D16 and the Hằng bullet: "`SIO_CONNECT_WAIT` = `settings.timeout_ms`, hoặc 20 s khi `timeout_ms` = 0 (như `mcp::DEFAULT_TIMEOUT`); hết hạn chờ `0{…}` hoặc trả lời `40` → `Closed {by: error}` `sio.connect_timeout {ms}`, có nối lại nếu bật". Add `sio.connect_timeout {ms}` to **› Mã**, D15 and T7's contract line, and a lib vector test in `session/socketio/tests.rs` (T7, green). No fixture change is needed.

### P2-8 · CONTEXT D3/D10 + AC-04/AC-16 · `send`/runner behaviour when `operation_type` fails is undefined
T9 makes `Engine::send` and the runner call `operation_type`. AC-04.f returns `graphql.operation_not_found` for an ambiguous document, and nothing says what happens for zero operations: `""`, which is what `Request::new_of_kind(Graphql)` creates, or a fragment-only document. As written, `send` of a new empty GraphQL request, or of a two-operation document without a chosen name, could now fail. M7A posted those over HTTP and let the server answer.
**Fix.** Add to D10 and to the **› Engine** `send` bullet: "chỉ `operation_type == Ok(Subscription)` là subscription; `Err` (gồm tài liệu không có operation) → `send`/runner/load/monitor xử lý như query (HTTP như M7A); `open_session` trả chính lỗi đó". Add clauses:
> AC-04.h: `""` và `fragment F on P { a }` + `None` → `graphql.operation_not_found {name: ""}`
> AC-16.f: `Engine::send` của GraphQL có query `""`, và của tài liệu hai operation không chọn tên → POST HTTP như M7A (không `send.kind_unsupported`)

### P2-9 · CONTEXT D4 + › Engine (URL) · the URL rewrite stage is "trước `prepare`", which cannot work
D4 says "`connect` đổi URL (…) trước `prepare` → `connect_upgrade`". Before `prepare` the URL is still a template (`{{sioUrl}}/admin?token=1`) and the request params have not been merged. `connect_upgrade` requires a resolved `ws`/`wss` URL (`request_url(req, &["ws","wss"])`). The namespace and the `EIO=4&transport=websocket` suffix also need the resolved path and query.
**Fix.** D4: replace "`connect` đổi URL (http->ws, https->wss; SIO thêm `path` + `?EIO=4&transport=websocket` vào query của user) trước `prepare` -> `connect_upgrade`" with "`connect` gọi `prepare`, rồi đổi URL **đã nội suy** của `Prepared.request` (http→ws, https→wss; SIO: namespace = path đã nội suy, path thay bằng `socketio.path` hoặc `/socket.io/`, query của user (gồm params) giữ trước `EIO=4&transport=websocket`; GraphQL: `Prepared.graphql_ws.url` nếu khác rỗng thay cả URL) rồi `connect_upgrade`". Mirror this in the **› Engine** "URL:" bullet.

### P2-10 · CONTEXT AC-02.e · the clause is checked at two layers that return different codes
AC-02's verify lists `sendrook-workspace --test acceptance_extra format_dialects` (T1) and `m8a::format`. At the workspace layer `save` returns `workspace.format_too_new` (`format_rpc.rs:151`). Only the engine maps a read-only workspace to `workspace.read_only` (`acceptance_m5a/m7b/format.rs:145`, M1 AC-16.e).
**Fix.** Replace AC-02.e with:
> AC-02.e: `CURRENT_FORMAT_VERSION == 9`, `sendrook_workspace::WS_DIALECTS_FORMAT_VERSION == 9`; manifest `CURRENT_FORMAT_VERSION + 1` → mở chỉ-đọc kèm cảnh báo `workspace.format_too_new`; `sendrook_workspace::save` trả `workspace.format_too_new`, save qua `Engine` trả `workspace.read_only`; file không đổi

### P2-11 · CONTEXT AC-10 / AC-10.b · the ping-timeout window is inconsistent and the lower bound will flake
The row says "trong 500–1 500 ms sau ping cuối", but the clause says "sau CONNECT". With `silent_ping` there is no ping at all. An EIO 4 client arms the timer on the `0` packet and on each `2`, which is before CONNECT. Measured from CONNECT, the fire time can therefore fall below 500 ms. That is the exact-lower-bound trap of KNOWLEDGE 2026-12-14 (`mcp_connect::ac13_j` failed by 0.76 ms).
**Fix.** Row: "`silent_ping` (300 + 200 ms) → `Reconnecting {attempt: 1, delay_ms: 1000}` trong 400–1 500 ms sau hàng info `open`". Replace AC-10.b with:
> AC-10.b: `silent_ping` + reconnect mặc định → `Reconnecting {attempt: 1, delay_ms: 1000}` trong 400–1 500 ms sau hàng info `open` (hẹn giờ ping đặt từ gói `0` và mỗi `2`; cận dưới chừa 100 ms cho độ trễ đóng dấu)

Add the timer rule to D24 (see P3-5).

---

## P3: notes

- **P3-1 · PLAN "Sở hữu file dùng chung".** It says "`crates/engine/src/session.rs` … chỉ T5 (sau T1)", but T8's `[file:]` also lists `session.rs`. They run one after the other, so this is safe, but the wording is wrong. Replace with "`crates/engine/src/session.rs` T1 → T5 → T8 (tuần tự)".
- **P3-2 · PLAN T3 `[red: app/src-tauri/tests/bindings.rs]`.** This is an existing file (5.6 KB) and the binary root, so it breaks the plan's own rule "test mới trong file con mới". M7B T3 did the same and it passed audit. Keep it, with a note in T3: "red sửa file có sẵn nhỏ (precedent M7B T3)". No other `[red:]` has this problem.
- **P3-3 · CONTEXT AC-02.** `uses_graphql_ws` ignores the kind, while `socketio:` counts only for `kind: socketio` (AC-02.d). A `kind: http` request that kept `graphql_ws:` from an earlier kind change (AC-03.b) therefore raises the format to 9, and no clause pins this. Add "AC-02.g: request `kind: http` còn khối `graphql_ws:` (sau đổi loại) → vẫn nâng lên 9 (`uses_graphql_ws` không theo kind)", or make `uses_graphql_ws` require `kind: graphql` and write the opposite clause.
- **P3-4 · CONTEXT AC-20.f (`sio-namespace`).** Reading the namespace "từ URL" in the UI means parsing a templated URL (`{{sioUrl}}/admin` does not parse), and the CONTEXT conventions forbid that ("UI … không suy URL WebSocket", AR-04). Replace with "`sio-namespace` = `event` của hàng info `open` gần nhất (namespace do engine báo), trước `open` hiện `/`, chỉ đọc". The fixture still shows `/admin`.
- **P3-5 · D24.** It does not say whether the client answers `2` before CONNECT succeeds. If it ignored those pings, a slow CONNECT reply would let a real server time it out. Append: "client trả `3` cho mọi `2` kể cả trước CONNECT thành công; chỉ ghi hàng `ping`/`pong` sau `Open`; hẹn giờ ping = `pingInterval + pingTimeout` đặt lại ở gói `0` và mỗi `2`".
- **P3-6 · AC-07.h / AC-14.c.** The error after transport loss with reconnect off is not named. Append to both: "(mã lỗi transport có sẵn `ws.*`/`http.*`; test chỉ kiểm `by.kind == "error"`)".
- **P3-7 · › Hằng (D16 "tổng ≤ trần WS").** The total-attachment cap and the error for exceeding the cap or the count are missing. Add: "tổng attachment một event ≤ 16 MiB → `ws.message_too_large`; > `SIO_MAX_ATTACHMENTS` → `sio.packet_invalid`".
- **P3-8 · Fixture chung "Proxy … của support (như M7A)".** The `runner` binary has no proxy helper; it exists only in `acceptance_m5a/m7a/support`. State where T5 writes its proxy: "proxy CONNECT tối giản viết trong `runner/dialect_seam.rs` (T5); nghiệm thu dùng `acceptance_m5a/m7a/support`".
- **P3-9 · PLAN TZ.** AC-25.b requires an unchanged `[workspace.dependencies]`, but no gate step checks it. There is also no guard that fixture deps stay out of the shipped trees. Add `run root-cargo "git diff --quiet $M8A_BASE -- Cargo.toml"` (M8A changes no workspace member or shared dependency, so the root manifest must not change), plus `run deps-fixture "! cargo tree -p sendrook-app -e normal | rg -q 'rcgen' && ! cargo tree -p sendrook-cli -e normal | rg -q 'rcgen'"`.
- **P3-10 · › Engine.** `SessionCmd::EndStream` (`session_end`) on a dialect session is not specified. Add: "`end_stream` trên phiên dialect → lỗi như phiên WS hiện nay (`session.receive_only`/`send.kind_unsupported` giữ nguyên)".

---

## D18–D25 (writer decisions)

| D | Sound? | Note |
|---|--------|------|
| D18 `session_emit` | Yes | Keeps `session_send` and its pins; one capability. Needs `build.rs` (P2-4). |
| D19 lifecycle | Yes | `Ok` after upgrade and `Open` after the application ack match the WS pipeline and AC-20.i/21.c. Depends on P2-7 for a bounded wait. |
| D20 auth JSON, args untemplated | Yes | Matches M7A raw WS frames. The interpolation home is missing (P1-2). |
| D21 log rows | Yes, with a note | Carrying the warning code in `event` of an `info`/`ack` row works because the UI can also key on `dir: info` + `kind: ack`. `sio.packet_invalid {preview}` is capped at 64 chars. |
| D22 fixture in engine feature | Yes | `Cargo.lock` unchanged (verified). `layering.rs` checks only `sendrook-*` edges. Follows the M7B grpc/mcp `fixture` precedent. Add a gate guard (P3-9). |
| D23 client close `41` | Yes | Matches socket.io-client `disconnect()`. |
| D24 server-only heartbeat | Partly | Correct for EIO 4, but the pre-CONNECT pong and the timer start are missing (P3-5, P2-11). |
| D25 base sha | Yes | HEAD = `a8af5f95`. |

## Verdict

**NEEDS-FIX.** P1-1 (T1's file list and version pins), P1-2 (`Prepared` interpolation home) and P1-3 (history `token=***`) must be applied before `/feature go`. The P2s are text fixes to CONTEXT and PLAN.
