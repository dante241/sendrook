# M0-CONTEXT — Foundation

> Quyết định riêng phase M0 + hợp đồng nghiệm thu. Viết ở `/feature plan --auto` 2026-11-15.

## 📌 Requirement scope

| UC | Mô tả REQUIREMENTS.md | Trong phase này làm gì | Không làm ở phase này |
|----|----------------------|------------------------|-----------------------|
| UC1 | Tạo/mở workspace là 1 thư mục; collection, folder, request lưu YAML (1 request = 1 file), load/save round-trip không mất dữ liệu | crate `sendrook-model` + `sendrook-workspace`: create/open/save đúng layout ARCHITECTURE §4, ghi atomic + deterministic, giữ field lạ, `order:`, kiểm `format_version` | File watcher (AR-25) → M1 (chỉ GUI cần). Environment file → M2 |
| UC2 | Gửi HTTP request: method bất kỳ, URL, query params, headers, body (none / raw / form-urlencoded / multipart file / binary) | crate `sendrook-http`: build + gửi đủ các loại body, header auto có thể ghi đè | Biến `{{x}}`, auth → M2 |
| UC3 | Nhận response: status, headers, body, size, thời gian + breakdown DNS/connect/TLS/TTFB/download | `Response` + `Timing` + `SentRequest` (bản wire, AR-33); giải nén gzip/br/deflate; body lớn ghi ra file (AR-44) | Viewer → M1. Connection pool/`reused` (luôn `false` ở M0) |
| UC4 | Timeout, follow redirect, proxy HTTP/SOCKS, tắt verify SSL, client certificate, huỷ request | Đủ tất cả trong `sendrook-http`; kế thừa setting workspace → collection → folder → request trong `sendrook-engine` | Cookie jar → M2 |
| UC5 | CLI `sendrook send <file.yaml>` | crate `sendrook-cli`: `init`, `send` (`-i`, `--timing`), exit code | `sendrook run` → M4 |

## 📖 Nguồn yêu cầu đã đọc

- Đặc tả: không có đặc tả ngoài — nguồn là `REQUIREMENTS.md` (UC1–UC5) + `ARCHITECTURE.md` (đã chốt, luật AR-xx bắt buộc).
- Integration Contracts nhận từ phase trước: không có (phase đầu). Contract M0 export trong ROADMAP đã sửa: `Environment` dời sang M2 (UC10).
- Bản đồ kiến thức (R16): chưa có — repo greenfield, không có code để dò.
- Thiết kế (phase có UI): không có UI.

## 🎯 Goal

Cargo workspace với 5 crate (`model`, `workspace`, `http`, `engine`, `cli`) cho phép tạo/mở/lưu workspace YAML đúng định dạng §4 và gửi mọi loại HTTP request kèm timing, redirect, proxy, TLS tuỳ chọn, huỷ — dùng được qua `sendrook send`; CHƯA có GUI, biến, auth, cookie, script, history, import (các crate `template`/`auth`/`script`/`store`/`import` chưa tạo).

## ✅ Acceptance Criteria (UAT)

| AC | UC | Nguồn | GIVEN / WHEN / THEN (đo được) | Cách verify | Tier | Task nguồn |
|----|----|-------|-------------------------------|-------------|------|------------|
| AC-01 | UC1 | REQUIREMENTS, AR-20, AR-21, AR-103 | GIVEN thư mục rỗng WHEN `create(dir, "Demo")` rồi thêm collection "Users Service" → folder "Auth" → request "Login" và `save` THEN tồn tại đúng `sendrook.yaml` (có `format_version: 1`), `collections/users-service/_collection.yaml`, `collections/users-service/auth/_folder.yaml`, `collections/users-service/auth/login.req.yaml`, và `.gitignore` chứa dòng `.sendrook/`; `open(dir)` trả cây bằng cây đã lưu (so `==`, id giữ nguyên). Biên: "List", "List", "List 2" trong 1 folder → 3 file khác nhau, không trùng; "Đăng nhập" → `dang-nhap.req.yaml`; "登录" hoặc "!!!" → slug không rỗng; "CON" → không ra tên dành riêng của Windows; "API" và "api" → 2 file khác nhau khi so không phân biệt hoa thường | `cargo test -p sendrook-workspace` | must-test | T3 |
| AC-02 | UC1 | AR-12, AR-13, AR-22, AR-23, AR-24, AR-102 | GIVEN workspace đã lưu WHEN `open` rồi `save` lại không sửa gì THEN mọi file không đổi một byte; property test ≥ 256 cây ngẫu nhiên (tên gồm Unicode/hoa thường/ký tự đặc biệt): save→open bằng nhau và save lần 2 byte-identical. Ví dụ: body raw `"a\nb"` ghi dạng block `|`; key lạ `x-custom: 1` trong file `.req.yaml` còn nguyên sau save; enum ghi dạng tag `type: raw`; file kết thúc bằng `\n`, không có `\r`. Biên: `format_version: 2` → `open` thành công với `read_only = true` và `save` trả lỗi code `workspace.format_too_new`, không ghi file nào; sau save không còn file tạm trong thư mục | `cargo test -p sendrook-model -p sendrook-workspace` | must-test | T2, T3 |
| AC-03 | UC1 | AR-20, AR-21, AR-71 | GIVEN folder có 3 request WHEN đổi thứ tự rồi save THEN chỉ `_folder.yaml` đổi nội dung (`order: [c, a, b]`), 3 file request không đổi byte; đổi thứ tự 2 request cùng tên "List" → chỉ `_folder.yaml` đổi. Rename "Login" → "Sign in" → `login.req.yaml` biến mất, `sign-in.req.yaml` có cùng id; xoá request khỏi cây → file của nó bị xoá. Biên: file `z.req.yaml` thêm tay không có trong `order` → nạp vào cuối theo tên; tên trong `order` không có file → bỏ qua + 1 warning; 2 file cùng id → 1 warning, giữ file đầu theo thứ tự; YAML hỏng → lỗi code `workspace.parse` chứa đường dẫn file + dòng + cột | `cargo test -p sendrook-workspace` | must-test | T3 |
| AC-04 | UC2 | REQUIREMENTS, AR-42 | GIVEN server bắt byte thô local (TCP) WHEN gửi THEN byte nhận được đúng: method GET/POST/PUT/PATCH/DELETE/HEAD/OPTIONS và method tuỳ ý `PURGE` ở request line; param bật `q=a b` → `?q=a%20b`, param tắt không gửi; header user gửi **đúng casing và thứ tự đã nhập, kể cả trùng tên không liền nhau** (`x-Trace: 1`, `Accept: a`, `x-Trace: 2` → 3 dòng đúng thứ tự đó, nguyên casing). Biên: user đặt `User-Agent: x` → đúng 1 dòng User-Agent = `x`; tắt header auto `Accept` → không có dòng Accept; header auto mặc định có `Host`, `User-Agent: sendrook/<ver>`, `Accept: */*`, `Accept-Encoding` | `cargo test -p sendrook-http --test send_transport` | must-test | T4 |
| AC-05 | UC3 | REQUIREMENTS, AR-33, AR-41 | GIVEN server local WHEN nhận response THEN có status + reason, headers giữ cả 2 dòng `Set-Cookie`, body, `size.wire` và `size.body`, `Timing {dns, connect, tls, ttfb, download, total}` (µs) với `connect > 0`, `ttfb > 0`, `total ≥ ttfb`, `tls = 0` khi http; URL dạng hostname `localhost` → `dns > 0`; `SentRequest` chứa URL cuối + toàn bộ header thật đã gửi đúng byte (so tên không phân biệt hoa thường: `host`, `user-agent`); body response dạng `Content-Length`, `chunked` và đọc-tới-đóng-kết-nối đều đọc đủ | `cargo test -p sendrook-http --test send_transport` | must-test | T4 |
| AC-06 | UC4 | REQUIREMENTS, AR-34, AR-43, AR-101 | GIVEN server ngủ 2 s WHEN timeout 200 ms THEN lỗi code `http.timeout` trả về trong < 1 s; timeout `0` với server ngủ 300 ms → thành công (không giới hạn); WHEN huỷ token sau 100 ms THEN kết quả `Cancelled` trong < 500 ms, không phải lỗi. Biên: cổng không ai nghe → `http.connect`; resolver override không có name server + host lạ → `http.dns` trong < 1 s (không truy vấn DNS thật) | `cargo test -p sendrook-http --test send_transport` | must-test | T4 |
| AC-07 | UC4 | REQUIREMENTS, AR-43, AR-80 | GIVEN chuỗi 302 → 200 WHEN follow bật THEN response cuối 200 và `redirects` liệt kê URL + status từng hop; follow tắt → trả 302. Biên: max 2 với chuỗi 3 redirect → lỗi `http.too_many_redirects`; POST + 302/301 → GET không body; PUT + 302 → vẫn PUT; POST + 303 → GET; HEAD + 303 → HEAD; 307/308 giữ method + body; 302 sang host/cổng/scheme khác → đích **không** nhận `Authorization`, `Cookie`, `Proxy-Authorization`, và `Host` tính lại | `cargo test -p sendrook-http --test send_options` | must-test | T6 |
| AC-08 | UC4 | REQUIREMENTS, AR-43 | GIVEN server HTTPS cert tự ký (rcgen) WHEN verify bật THEN lỗi `http.tls`; verify tắt → 200 và `Timing.tls > 0`; server bật ALPN h2 → `version = HTTP/2`. Biên: server đòi client cert → có cert PEM + key → 200, không cert → lỗi `http.tls` | `cargo test -p sendrook-http --test send_options` | must-test | T6 |
| AC-09 | UC4 | REQUIREMENTS | GIVEN proxy HTTP test và SOCKS5 test chạy local WHEN gửi qua proxy THEN đích http đi qua proxy HTTP (absolute-form), đích https đi qua `CONNECT`, đích http đi qua SOCKS5; proxy ghi nhận đúng 1 kết nối mỗi lần gửi. Biên: proxy không nghe → lỗi `http.proxy` | `cargo test -p sendrook-http --test send_options` | must-test | T6 |
| AC-10 | UC1, UC4 | AR-03, AR-26, AR-30, AR-43, AR-50, AR-53, AR-71 | GIVEN workspace có `timeout_ms: 5000` ở workspace và `timeout_ms: 100` ở request, server ngủ 1 s WHEN `Engine::open_workspace(dir)` rồi `Engine::execute_blocking(request_id, cancel)` từ `#[test]` thường THEN lỗi `http.timeout` (setting gần nhất thắng); request không đặt gì → kế thừa folder → collection → workspace → mặc định (verify TLS bật, redirect bật max 10, spill 10 MB); body binary `path: data/a.bin` (tương đối) → server nhận đúng byte của `<root>/data/a.bin`; `Engine::open_request_file(path)` với file ngoài workspace → đường dẫn tương đối tính theo thư mục của file. `#[tokio::test]` await `execute` rồi drop `Engine` trong test → không panic; gọi `execute_blocking` bên trong runtime → `EngineError` code `engine.blocking_in_async`, không panic. Thành công → `ExecutionResult { response, sent, warnings: Vec<Diagnostic> }` | `cargo test -p sendrook-engine` | must-test | T7 |
| AC-11 | UC5 | REQUIREMENTS, AR-03 | GIVEN server local WHEN `sendrook init demo` THEN tạo workspace hợp lệ (mở lại được); `sendrook send demo/.../x.req.yaml` → stdout = body, exit 0; `-i` in dòng `HTTP/1.1 200 OK` + header trước body; `--timing` in breakdown ra stderr. File `.req.yaml` đứng ngoài workspace vẫn gửi được với setting mặc định. Biên: cổng chết → exit 1, stderr chứa `http.connect`; file không tồn tại → exit 1, stderr nêu đường dẫn; HTTP 500 vẫn exit 0 (đã nhận response) | `cargo test -p sendrook-cli` | must-test | T8 |
| AC-12 | UC1–UC5 | AR-01, AR-02, AR-03, AR-05, AR-71, AR-100, AR-112 | GIVEN workspace WHEN chạy test layering THEN pass với ma trận phụ thuộc cho phép: `model` → không crate `sendrook-*` nào và không `tokio`; `workspace` → {model}; `http` → {model}; `engine` → {model, workspace, http}; `cli` → {engine, model}; lệch bất kỳ → fail. `cargo clippy --workspace --all-targets -- -D warnings` pass với `unwrap_used`/`expect_used`/`panic` = deny ở crate thư viện (test được phép); `cargo deny check licenses bans` pass; chỉ một crypto provider rustls (`cargo tree -i aws-lc-rs` không có kết quả) | `cargo test -p sendrook-engine --test layering && cargo clippy --workspace --all-targets -- -D warnings && cargo deny check licenses bans` | must-test | T1 |
| AC-13 | UC2 | REQUIREMENTS | GIVEN server bắt byte thô WHEN gửi body THEN raw JSON tự thêm `Content-Type: application/json`, XML → `application/xml`, text → `text/plain` nếu user không đặt (user đặt → giữ của user); form-urlencoded `a=1`,`b=x y` → body `a=1&b=x+y`; multipart 1 phần text + 1 phần file → server parse được 2 phần, phần file có `filename` + content-type đoán theo đuôi (`.png` → `image/png`); binary file → body = nội dung file, `Content-Length` = kích thước file. Biên: POST body none → `Content-Length: 0`; GET body none → không có `Content-Length` | `cargo test -p sendrook-http --test send_body` | must-test | T5 |
| AC-14 | UC3 | AR-43, AR-44 | GIVEN response nén WHEN nhận THEN gzip, br, deflate của `{"ok":true}` → body đã giải nén `{"ok":true}` và `encoding` ghi đúng thuật toán. Biên: ngưỡng spill 1 KB, body 4 KB → body ở dạng file trên đĩa, nội dung đúng 4 KB; body 512 B → ở bộ nhớ | `cargo test -p sendrook-http --test send_body` | must-test | T5 |

### Chuyển phase (mã của phase này nhưng không có AC ở đây)

| Mã | Chuyển sang | Lý do |
|----|-------------|-------|
| AR-25 (file watcher) | M1 | Chỉ GUI cần reload khi file đổi ngoài; CLI đọc 1 lần |
| AR-60 (specta bindings) | M1 | Chưa có app Tauri |
| AR-43 phần "body raw (chưa giải nén) vẫn giữ" | M1 | Chỉ viewer Raw/Hex cần; M0 ghi `encoding` + `size.wire` |
| AR-121…AR-124 (Fluent, CLI `--lang`) | M1 | M0 chỉ cần code + Diagnostic (D15); bản dịch đi cùng UI |
| AR-41 cờ `reused` | M1 | Chưa có connection pool ở M0, luôn `false` |

## Decisions

- D1: Chỉ tạo 5 crate cần cho M0 (`model`, `workspace`, `http`, `engine`, `cli`). `template`/`auth`/`script`/`store`/`import` tạo ở phase dùng chúng — không để crate rỗng. (auto-decided, ponytail YAGNI)
- D2: **Mọi type dữ liệu nằm trong `sendrook-model`** gồm cả `ResolvedRequest`, `Response`, `Timing`, `SentRequest`, `RequestSettings` (kèm default duy nhất: timeout 0, follow redirect, max 10, verify TLS, spill 10 MB) — `http`, `engine`, GUI dùng chung, không phụ thuộc chéo. (auto-decided)
- D3: T1 khai **đủ dependency M0 cho mọi crate** (danh sách ở PLAN T1) và sinh `Cargo.lock` một lần → task sau không sửa `Cargo.toml`/`Cargo.lock`. Task thiếu crate → báo orchestrator, không tự sửa. (auto-decided)
- D4: `order:` lưu **slug file con** (không đuôi), không lưu ULID. Tên file **ổn định theo id**: `open` trả `FileIndex` (id → đường dẫn), `save(&Workspace, dir, &mut FileIndex)` giữ đường dẫn cũ cho item đã biết, chỉ sinh slug cho item mới, rename file khi tên đổi, xoá file của item đã bị xoá. Slug = `deunicode` → chữ thường ASCII `[a-z0-9-]`, rỗng → `untitled`, tên dành riêng Windows (`con`, `nul`, `com1`…) → thêm hậu tố, kiểm trùng không phân biệt hoa thường. (auto-decided, plan-review)
- D5: Engine tự tạo tokio multi-thread runtime (AR-50); `async fn` spawn lên runtime đó; `Drop` gọi `shutdown_background()` (không panic khi drop trong async); `execute_blocking` kiểm `Handle::try_current()` → trả `engine.blocking_in_async` thay vì panic. Engine giữ `{root, workspace, file_index}` sau `Arc<RwLock>` (AR-53), API: `create_workspace`, `open_workspace`, `open_request_file`, `execute(request_id, cancel)`, `execute_blocking`. Đường dẫn tương đối (AR-26) resolve theo root ở engine trước khi tới `http`. (auto-decided, plan-review)
- D6: Timing của chuỗi redirect: `Timing` là của hop cuối, `total` tính cả chuỗi; `redirects` giữ URL + status từng hop. Không connection pool ở M0. Redirect theo Fetch/RFC 9110: 301/302 chỉ đổi POST → GET; 303 đổi mọi method trừ HEAD → GET; khác origin → bỏ `Authorization`/`Cookie`/`Proxy-Authorization`. (auto-decided, plan-review)
- D7: Lỗi mỗi crate là enum `thiserror` có `fn code(&self) -> &'static str` dạng `<domain>.<kind>` (AR-62), CLI in `error[<code>]: <message>`. (auto-decided)
- D8: T1 không red-first: test layering cần các crate tồn tại mới chạy được; T1 chính là bước tạo chúng. (auto-decided)
- D9: TLS gốc tin cậy: `rustls-platform-verifier`. Chỉ dùng crypto provider `ring`, dựng config bằng `builder_with_provider` (tránh panic khi 2 provider cùng bật). (auto-decided)
- D10: YAML dùng **`serde-saphyr` 2.1** (pure Rust, không panic với input hỏng, giữ `|` cả khi dòng có khoảng trắng cuối/tab, quote `"yes"`); map field lạ dùng `serde_json::Value` với feature `preserve_order`, bật `strict_booleans`. `serde_yaml` deprecated; `serde_norway`/`serde_yaml_ng` dựa trên `unsafe-libyaml`, ngừng phát triển từ 2024. (auto-decided via task M0DesignDiscuss)
- D11: **Giữ đúng AR-42 bằng codec HTTP/1.1 tự viết**: hyper 1.12 không có API public để gửi casing tên header theo user (`HeaderCaseMap` là `pub(crate)`) và gom header trùng tên. Vì vậy HTTP/1.1 ghi request head trực tiếp lên stream (giữ nguyên casing/thứ tự/trùng lặp), đọc response bằng `httparse` + tự xử lý body `Content-Length`/`chunked`/đọc-tới-đóng. HTTP/2 (ALPN `h2`) dùng `hyper::client::conn::http2` (h2 bắt buộc chữ thường theo RFC). Phù hợp tinh thần AR-40 (kiểm soát wire, không reqwest); hyper vẫn là transport h2. `SentRequest` = đúng byte đã ghi. (auto-decided — thay phương án Title-Case để không phá luật user đã chốt)
- D12: Verify từng task chạy theo crate (`cargo fmt -p`, `clippy -p`, `test -p`) thay vì cả workspace (AR-100) vì nhiều task chạy song song trên cùng cây; cuối phase chạy đủ AR-100 một lần. (auto-decided)
- D13: `rust-version = "1.98"` (stable hiện tại 1.100.0 ngày 2026-11-09 − 2, AR-05); CI có job build trên 1.98. Máy dev `rustup update stable`. (auto-decided)
- D15: **i18n (AR-120)**: M0 không tạo câu chữ cho UI — lỗi có `code()`, cảnh báo (`Opened.warnings`, `ExecutionResult.warnings`) là `Vec<sendrook_model::Diagnostic { code, args, message }>`; `message` tiếng Anh chỉ là fallback cho CLI/log. Bản dịch Fluent + CLI `--lang` làm ở M1 (UC38). Test chỉ assert theo `code`, không theo câu chữ. (user yêu cầu 2026-11-15; chi tiết auto-decided)
- D16: DNS: `dns_servers: None` dùng resolver hệ thống (`tokio::net::lookup_host` — tôn trọng hosts file, split DNS macOS/VPN công ty); `Some(servers)` dùng hickory với đúng các server đó. Thử lần lượt mọi địa chỉ đã phân giải. (auto-decided bởi dev T4, orchestrator chấp nhận)
- D14: Test DNS không chạm mạng: `SendOptions` có `dns_servers: Option<Vec<SocketAddr>>` (rỗng = không name server) để test `http.dns`; test `dns > 0` dùng `localhost` (hosts file / RFC 6761). (auto-decided, plan-review)

## 🗺 Bổ sung bản đồ

- Greenfield — chưa có bản đồ. `/feature ship` M0 ghi `docs/knowledge/` cho: layout file workspace (§4) → `sendrook-workspace`; pipeline gửi → `sendrook-engine::Engine::execute` → `sendrook-http::send`.

## Plan-review notes

- Vòng 1 (reviewer `M0PlanReview`): NEEDS-FIX — 5 P1, 9 P2, 7 P3. Đã sửa hết (auto-decided):
  - Engine sở hữu workspace + root, CLI chỉ gọi engine (AC-10, D5).
  - Bỏ phương án Title-Case lệch AR-42 → codec HTTP/1.1 riêng (D11, AC-04 kiểm byte thô).
  - Redirect: bỏ credential khi khác origin, method theo Fetch (AC-07, D6).
  - Runtime engine không panic trong async (AC-10, D5).
  - Test DNS không chạm mạng (AC-06, D14).
  - Tên file ổn định theo id + slug an toàn đa OS (AC-01, AC-03, D4); `.gitattributes` LF; ma trận layering đầy đủ + `clippy::panic` + cho phép unwrap trong test; danh sách dependency + 1 crypto provider + `deny.toml` allowlist (D3, D9); br/deflate + spill tách AC-14; timeout 0; content-type xml/text (AC-13); fmt theo task (D12); MSRV thật (D13); spill default một chỗ (D2).
  - Tách `http` thành 3 task tuần tự (transport → body → tuỳ chọn) để mỗi task vừa sức.


---

**Phase DONE khi mọi AC PASS (ghi ở M0-VERIFICATION.md; NEEDS-CONFIRM → `ship.md` Step 2.6). AC FAIL → không ship.**
