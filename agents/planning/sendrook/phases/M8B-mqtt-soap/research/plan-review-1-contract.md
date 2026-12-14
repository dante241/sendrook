# M8B plan-review vòng 1: lens hợp đồng + mệnh đề (`contract`)

Phạm vi: dòng `Hợp đồng:` của từng task trong `M8B-01-PLAN.md`, **Hợp đồng chung**, **Fixture chung**, Mệnh đề, `### Luật trích`. Tên trong hợp đồng được dò với code thật (`codegraph node/query`, đọc tại chỗ).

**Phần đã ổn:**
- Mọi mã ở cột Nguồn (AR-01…AR-127, D1…D24) đều có nguyên văn ở `### Luật trích`. Đã so bằng script: không thiếu mã nào. AR-70 và AR-101 có thêm ở Luật trích mà không có ở cột Nguồn, như vậy không sao.
- Các tên bám vào symbol đang có đều khớp code: `Dialect`/`Step`/`WsOut`/`Row`/`DialectEvent::{Open{sid},End{by,reconnect}}`/`Kind::of` (`session/dialect.rs:24-260`); `Run`/`Tags`/`Run::logged(.., binary, ..)`/`Conn`/`BACKOFF_S`/`Engine::session_message -> MessageBody{format,data,size,truncated}` (`session.rs`); `SessionCmd`/`SessionMessage`/`SessionEvent::{Open{handshake},Reconnecting{attempt,delay_ms},Closed{code,reason,by}}`/`SessionHandshake` (`protocol.rs`); `connect::open(url, settings, opts, alpn)`, `Alpn::{H2H1,Http1,H2}`, `h2::origin`, `request_host`, mã `http.*`; `SendScope{console,jar,scripts,body}`/`ScopeScripts::Skip`/`skipped_kind`/`Prepared.secrets`/`Engine::auto_headers(id) -> Vec<AutoHeader{name,value,disabled,overridden}>`/`canonical_root`; `graphql::SchemaCache` + `graphql_schemas.clear()` (`lib.rs:585`); `RequestKind::min_format_version`, `CURRENT_FORMAT_VERSION = 9` (`model/lib.rs:133`), `WS_DIALECTS_FORMAT_VERSION`, `kinds_format_version`; `fixture::{Server, RecordedHandshake{path_and_query,headers,offered}, tls_acceptor}`; `commands/grpc.rs` `adopt`, `M8A_TYPES`/`M8A_COMMANDS`/168, `LATER_COMMANDS`, `all_commands()`; testid và key Fluent đang có (`realtime-kind`, `composer-*`, `connection-*`, `message-log*`, `new-menu-request-${kind}`, `ctx-request-kind-${kind}`, `request-kind-socketio`, `palette-cmd-new-request-socketio`); `kindLook`/`KINDS`.
- Các mệnh đề `[manual]` AC-03.h (menu popup native), AC-09.j, AC-20.j (broker/WSDL/proxy thật) và AC-23.j (dáng vẻ chưa có artboard) có lý do thật. Phần đo được của SOAP vẫn đi qua script: responsive (AC-27), contrast (AC-25.d). Không mệnh đề thị giác nào bị đổi thành test đọc CSS/DOM. SOAP không có artboard thì không tạo cặp fidelity mới (mục Chuyển phase, D11/D12), đúng cách xử lý.

---

## P1: chặn

### P1-1 · T4 (`codec/tests.rs` là `[red:]`): hợp đồng không định nghĩa enum gói
PLAN L25 chỉ nêu `read(buf, v5) -> Result<Option<Packet>, EngineError>`, `write(&Packet, v5, out)`, `PacketIds`. CONTEXT L319 chỉ ghi "enum gói phía engine". Test red của AC-06/AC-12.f phải dựng và so `Packet`, nhưng hợp đồng không nêu tên biến thể, field, kiểu `QoS`, kiểu lý do, `Login`. Cụ thể: DISCONNECT lý do normal (AC-06.a), "tín hiệu CONNACK v3.1.1" (AC-06.b, biểu diễn ra sao?), DISCONNECT `0x04` (AC-06.g), round-trip CONNECT/PUBLISH/SUBSCRIBE… v4+v5 (AC-06.h), PUBLISH không alias (AC-12.f). Phần mô tả task còn ghi `read5`/`read4`, lệch với `read(.., v5)` của dòng hợp đồng. Đây đúng là kiểu lỗi đã ghi ở KNOWLEDGE (2026-11-17 T7: auditor coi import không có trong hợp đồng là UNFAIR, bị từ chối 6 lần). T7–T9 cũng dùng enum này.
**Sửa:** thêm vào **Hợp đồng chung › Engine** một khối đóng băng: `pub(crate) enum QoS { AtMostOnce, AtLeastOnce, ExactlyOnce }`; `pub(crate) enum Packet { Connect { v5: bool, client_id: String, clean: bool, keep_alive: u16, login: Option<(String, String)>, will: Option<(String, Vec<u8>, QoS, bool)> }, ConnAck { session_present: bool, code: u8 /* v4 return code | v5 reason */, v311: bool, assigned_client_id: Option<String> }, Publish { topic: String, payload: Bytes, qos: QoS, retain: bool, dup: bool, pkid: u16, alias: Option<u16> }, PubAck { pkid, reason: u8 }, PubRec {..}, PubRel {..}, PubComp {..}, Subscribe { pkid, filters: Vec<(String, QoS)> }, SubAck { pkid, codes: Vec<u8> }, Unsubscribe { pkid, filters: Vec<String> }, UnsubAck { pkid, reasons: Vec<u8> }, PingReq, PingResp, Disconnect { reason: u8 } }` (hoặc dạng tương đương do orchestrator chốt). Ghi rõ: AC-06.b = `Ok(Some(Packet::ConnAck { v311: true, code: 1, .. }))`, AC-06.a = `Disconnect { reason: 0 }`. Bỏ `read5`/`read4` khỏi mô tả T4, hoặc ghi rõ đó là helper riêng tư.

---

## P2: nên sửa

### P2-1 · AC-07.f `Open { sid: Some("auto-1") }`: không có quan sát viên công khai
`SessionEvent::Open` chỉ có `handshake` (`protocol.rs:404`). `sid` nằm ở `DialectEvent::Open { sid }` nội bộ, và `Run::step` bỏ nó đi (`session.rs:610`, `:624` `DialectEvent::Open { .. }`). Test red `runner/mqtt_connect.rs` (T7) và T0a `mqtt_connect.rs` không assert được. CONTEXT L316 "`Open { sid }` sau CONNACK" cũng gây hiểu nhầm.
**Sửa:** viết lại AC-07.f thành "client id rỗng (v5) → broker ghi CONNECT `client_id: ""`; hàng CONNACK preview có `"assigned_client_id":"auto-1"`" (đã có trong Ánh xạ hàng log). Ở L316 ghi `DialectEvent::Open { sid }` (nội bộ, không public).

### P2-2 · Proxy cho T7/T14 trỏ vào helper riêng tư và chỉ làm tunnel
Fixture chung › Proxy (L35) và hợp đồng T7 (PLAN L31) ghi "`connect_proxy` của `runner/dialect_seam.rs`". Thực tế đó là `struct ConnectProxy` + `async fn connect_proxy` **private** (`dialect_seam.rs:188-199`). Module anh em `mqtt_connect.rs` không gọi được, và T7 không sở hữu `dialect_seam.rs`. Helper này cũng chỉ tunnel `CONNECT`. AC-20.f (T14, GET WSDL `http://` qua proxy, dạng absolute-form) thì không có helper nào được nêu.
**Sửa:** thay bằng `crate::support::proxy(None) -> Proxy { port, url, log() -> Vec<ProxyHit { method, target, proxy_authorization }> }` (`acceptance_m3b/common.rs:571-601`, runner tới được qua `support::data_scope` → `acceptance_m5a/support.rs`). Helper này vừa tunnel `CONNECT` vừa forward absolute-form. Ghi vào Fixture chung › Proxy, Hợp đồng T7 và Hợp đồng T14.

### P2-3 · Broker fixture thiếu quan sát viên/bộ bơm cho các mệnh đề đã định
- AC-09.g "broker không nhận frame text nào": `MqttFixture` (L325) không có bản ghi frame WS.
- AC-12.g "alias chưa biết (topic rỗng + alias 9)": `alias: true` chỉ phát alias `1` hợp lệ. Không có cách nào để broker gửi alias 9.
- T0a (PLAN L15) nhận "AC-01–AC-14", tức gồm cả AC-06.a–i và AC-12.f. Nhưng `read`/`write`/`PacketIds` là `pub(crate)`, nên black-box không chạm được AC-06.e/f/g/i.

**Sửa:** thêm `MqttFixture::send_raw(&self, bytes: &[u8])` (ghi nguyên byte cho mọi kết nối) và `MqttFixture::text_frames(&self) -> usize` vào › Engine › Feature `fixture` + Fixture chung. AC-12.g dùng `send_raw(30 07 00 00 03 23 00 09 …)`. Ở T0a ghi rõ "trừ AC-06.a–i, AC-12.f (chỉ lib test T4, không quan sát công khai)", như cách `codes_m4c/m8a.rs` đã ghi chú.

### P2-4 · D24 (`Authorization` chỉ gửi cho cùng origin) không có cơ chế trong hợp đồng và không có mệnh đề
`SendScope` (do T1 sở hữu) chỉ thêm `get: Option<String>` (L322). `run_scoped` luôn gắn auth của request, mà T14 không sở hữu `send.rs` nên không bỏ auth được cho `wsdl:import` khác origin. AC-20.e chỉ kiểm trường hợp cùng origin.
**Sửa:** thêm `SendScope.auth: bool` (T1, mặc định `true`). T14 đặt `false` khi origin tài liệu ∉ {origin URL request, origin URL WSDL gốc}. Thêm mệnh đề AC-20.k: WSDL ở fixture A import XSD trên fixture B (`basic`) → GET tới B không có `authorization`.

### P2-5 · AC-17.f mâu thuẫn với AC-17.h
`wsdl::parse(CURRENCY_WSDL)` (không import) phải ra 2 port. Nhưng `tns:ConvertCurrency` nằm trong `types.xsd` (Fixture chung › WSDL mẫu), còn `element="tns:Missing"` thì phải ra `soap.wsdl_invalid`. Hợp đồng không nói element QName được giải ở đâu, nên một bản cài đúng AC-17.h sẽ làm đỏ AC-17.f.
**Sửa:** thêm vào › SOAP crate: "`parse`/`Wsdl::services()` không giải element (input = QName chuỗi); `Loader::finish` (đủ tài liệu) và `envelope::skeleton` báo element không có → `soap.wsdl_invalid`". Ở AC-17.h ghi `tns:Missing` qua `Loader::finish`.

### P2-6 · Mệnh đề UI dùng testid không có trong hợp đồng
T0b chỉ được bám **› UI**. Nhưng AC-24.c/d (điền payload) cần ô payload của Composer, là `composer-text` (có sẵn, `Composer.svelte`). AC-23.g (hàng auto `SOAPAction`) cần `auto-header-row` (có sẵn, `RequestEditor`). AC-23.a (PopUp loại chữ `SOAP`) cần testid của PopUp: `GraphqlEditor` dùng `graphql-kind`, còn SOAP thì chưa có tên.
**Sửa:** thêm `soap-kind` vào testid SOAP mới; thêm `composer-text`, `auto-header-row` vào danh sách "có sẵn dùng lại".

### P2-7 · Mệnh đề gán cho task red nhưng bằng chứng nằm ngoài `[red:]`
Theo KNOWLEDGE 2026-11-18, auditor đòi mọi mệnh đề phải được phủ bởi file đã đăng ký.
- T1 "Mệnh đề: AC-04.a–f": a/b/d/e/f là `cargo tree`/`deny`/lock/clippy.toml, kiểm ở verify + bước gate. AC-04.c nằm trong `layering.rs`, file này không có trong `[red:]`.
- AC-02.g và AC-22.g nằm trong các file pin cũ.
- T3 "AC-15.g, AC-25.a, AC-25.c": `contract.rs`, capabilities, i18n, không phải `bindings.rs`.
- T15 "AC-21.a–i": AC-21.h đòi stderr CLI, nhưng red là test runner của engine và T15 không sở hữu `run_cli/`.

**Sửa:**
- Thêm `crates/engine/tests/layering.rs` vào `[red:]` của T1. Chuyển AC-04.a/b/d/e/f, AC-02.g, AC-22.g sang ghi chú "bằng chứng: `[verify:]`/TZ", ra khỏi danh sách mệnh đề red.
- T3: chỉ để AC-01.h, AC-15.g (phần `bindings.rs`) trong mệnh đề red.
- T15: bỏ phần CLI của AC-21.h (giao T0a `cli.rs`), hoặc thêm `crates/cli/tests/run_cli/m8b_send.rs` vào `[file:]`/`[red:]` (chuỗi T11 → T15 đã có).

### P2-8 · AC-25.f `[manual]` né một kiểm tra quan sát được trong browser
`realtime-mqtt-vi` và `soap-vi` là màn fixture render trong browser với IPC giả. plan.md Step 1 mục 4: "Thứ hiện được trong browser render (… chữ …) → test tự động". M8A AC-22.f đã để manual, nhưng đó là tiền lệ chứ không phải lý do.
**Sửa:** thành mệnh đề tự động trong T0b `i18n.test.ts`: render hai màn với bundle `vi`, rồi assert không text node nào bằng giá trị `en` của key `protocols`/`sidebar`/`palette`/`errors` mà bản `vi` khác `en`. Dữ liệu người dùng của Fixture GUI (topic, payload, tên operation) được trừ ra (AR-127).

---

## P3: nit

- **P3-1** · Dòng header › Model ghi "enum `rename_all = "snake_case"`". Nhưng `SessionCmd` có sẵn không có rename (`protocol.rs:526`, externally tagged `Send`/`Close`/`EndStream`/`Emit`), và AC-01.f "serialize theo › Model" không cho dạng JSON. **Sửa:** ghi `SessionCmd` giữ tên biến thể: `{"Publish":{…}}`, `{"Subscribe":{…}}`, `{"Unsubscribe":{"filter":…}}`; AC-01.f chỉ kiểm round-trip, như `m3_model/m8a.rs`.
- **P3-2** · `SavedPublish.format` có `#[serde(default)]` nhưng `MessageFormat` không có `Default` (`protocol.rs:378`). Hợp đồng cũng không nói `format: text` có được ghi không (AC-01.b "mặc định không ghi khoá"). **Sửa:** thêm "`MessageFormat` thêm `#[default] Text`; `format` có `skip_serializing_if = MessageFormat::is_text`" (hoặc ghi rõ là luôn ghi).
- **P3-3** · T0a viết test khi chưa có code nhưng hợp đồng thiếu mấy điều. Thứ nhất: method của `MqttFixture`/`SoapFixture` là đồng bộ (thread riêng như `fixture::Server`) hay `async`? Thứ hai: derive của `wsdl::Location` (`Debug, Clone, PartialEq, Eq, Hash`, cần cho assert `pending()`) và `Wsdl: Debug` (cần cho `unwrap_err`). Thứ ba: args của `soap.wsdl_too_large` khi vượt số tài liệu (AC-17.j, tài liệu thứ 33), ví dụ `{bytes: "33", max: "32"}`? **Sửa:** ghi đủ ba điểm.
- **P3-4** · › Mã không nhắc `ERROR_CODES`/`WARNING_CODES` (`engine/src/error.rs:373`, `:594`, pub), trong khi mẫu `codes_m4c` assert mã nằm trong hai danh sách đó. **Sửa:** "mỗi mã lỗi vào `ERROR_CODES`, mỗi mã cảnh báo vào `WARNING_CODES`". Hợp đồng T1 có `Engine::send` mqtt → `send.kind_unsupported` (AC-16.b), nhưng `[AC:]`/Mệnh đề của T1 không có AC-16: thêm AC-16.b vào T1.
- **P3-5** · Có ví dụ trong AC mà không có mệnh đề: AC-04 "`use rumqttc::EventLoop` → clippy lỗi" và AC-06 "buffer rỗng → không gói". **Sửa:** thêm "buffer rỗng → `Ok(None)`" vào AC-06.c. Với AC-04, bỏ ví dụ đó hoặc thêm bước gate biên dịch một file thử.
- **P3-6** · T1 thêm dev-dep `sendrook-soap` (feature `fixture`) "nếu nghiệm thu cần". Nhưng T0a (cli) và T0b (app) phải chép `wsdl/` của workspace từ `sendrook_soap::fixture`. **Sửa:** ghi là bắt buộc cho `sendrook-cli` và `sendrook-app`.
- **P3-7** · AC-23.c `soap_operations({id, refresh: false, draft})` không nói `draft` là gì (`null` hay request hiện tại?), nên T0b không assert được. **Sửa:** ghi giá trị cụ thể, theo cách `GrpcServices` đang gọi.

## Verdict
**NEEDS-FIX.** P1-1 sẽ làm `engine_red` của T4 bị từ chối. P2-1…P2-7 là tên hoặc quan sát viên mà test red/nghiệm thu cần nhưng hợp đồng không có. P2-8 là `[manual]` né việc viết test.
