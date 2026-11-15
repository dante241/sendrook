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
| AC-01 | UC1 | REQUIREMENTS, AR-20, AR-21 | GIVEN thư mục rỗng WHEN `create(dir, "Demo")` rồi thêm collection "Users Service" → folder "Auth" → request "Login" và `save` THEN tồn tại đúng `sendrook.yaml` (có `format_version: 1`), `collections/users-service/_collection.yaml`, `collections/users-service/auth/_folder.yaml`, `collections/users-service/auth/login.req.yaml`, và `.gitignore` chứa dòng `.sendrook/`; `open(dir)` trả cây bằng cây đã lưu (so `==`, id giữ nguyên). Biên: hai request cùng tên "List" trong 1 folder → `list.req.yaml` và `list-2.req.yaml` | `cargo test -p sendrook-workspace` | must-test | T3 |
| AC-02 | UC1 | AR-12, AR-13, AR-22, AR-23, AR-24, AR-102 | GIVEN workspace đã lưu WHEN `open` rồi `save` lại không sửa gì THEN mọi file không đổi một byte; property test ≥ 256 cây ngẫu nhiên: save→open bằng nhau và save lần 2 byte-identical. Ví dụ: body raw `"a\nb"` ghi dạng block `|`; key lạ `x-custom: 1` trong file `.req.yaml` còn nguyên sau save; enum ghi dạng tag `type: raw`. Biên: `format_version: 2` → `open` thành công ở chế độ chỉ-đọc và `save` trả lỗi code `workspace.format_too_new`, không ghi file nào; ghi file dùng file tạm + rename (không còn file `.tmp` sau save) | `cargo test -p sendrook-model -p sendrook-workspace` | must-test | T2, T3 |
| AC-03 | UC1 | AR-20, AR-71 | GIVEN folder có 3 request WHEN đổi thứ tự rồi save THEN chỉ `_folder.yaml` đổi nội dung (`order: [c, a, b]`), 3 file request không đổi byte. Biên: file `z.req.yaml` thêm tay không có trong `order` → nạp vào cuối theo tên; tên trong `order` không có file → bỏ qua + 1 warning; YAML hỏng → lỗi code `workspace.parse` chứa đường dẫn file + dòng + cột | `cargo test -p sendrook-workspace` | must-test | T3 |
| AC-04 | UC2 | REQUIREMENTS, AR-42 | GIVEN server echo local WHEN gửi THEN server nhận đúng: method GET/POST/PUT/PATCH/DELETE/HEAD/OPTIONS và method tuỳ ý `PURGE`; param bật `q=a b` → query `q=a%20b`, param tắt không gửi; header (tên khác nhau) giữ thứ tự user nhập, tên header gửi dạng Title-Case (`x-trace-id` → `X-Trace-Id`, xem D11); raw JSON tự thêm `Content-Type: application/json` nếu user không đặt; form-urlencoded `a=1`,`b=x y` → body `a=1&b=x+y`; multipart có 1 phần text + 1 phần file (filename + content-type đoán theo đuôi) parse được ở server; binary file → body = nội dung file, `Content-Length` = kích thước file. Biên: user đặt `User-Agent: x` → server nhận đúng 1 header User-Agent = `x`; POST body none → `Content-Length: 0` | `cargo test -p sendrook-http --test send_basic` | must-test | T4 |
| AC-05 | UC3 | REQUIREMENTS, AR-33, AR-41, AR-43, AR-44 | GIVEN server local WHEN nhận response THEN có status + reason, headers giữ cả 2 dòng `Set-Cookie`, body, `size.wire` và `size.body`, `Timing {dns, connect, tls, ttfb, download, total}` (µs) với `total ≥ ttfb` và `tls = 0` khi http; `SentRequest` chứa URL cuối + toàn bộ header thật đã gửi (gồm `host`, `user-agent`, `content-length`). Ví dụ: response gzip `{"ok":true}` → body đã giải nén `{"ok":true}`, `size.wire` < `size.body` không bắt buộc nhưng `encoding = gzip` được ghi. Biên: ngưỡng spill đặt 1 KB, body 4 KB → body ở dạng file trên đĩa, nội dung đúng 4 KB | `cargo test -p sendrook-http --test send_basic` | must-test | T4 |
| AC-06 | UC4 | REQUIREMENTS, AR-34 | GIVEN server ngủ 2 s WHEN timeout 200 ms THEN lỗi code `http.timeout` trả về trong < 1 s; WHEN huỷ token sau 100 ms THEN kết quả `Cancelled` trong < 500 ms, không phải lỗi. Biên: cổng không ai nghe → lỗi code `http.connect`; host không phân giải được → `http.dns` | `cargo test -p sendrook-http --test send_basic` | must-test | T4 |
| AC-07 | UC4 | REQUIREMENTS, AR-43 | GIVEN chuỗi 302 → 200 WHEN follow bật THEN response cuối 200 và `redirects` liệt kê URL đã đi; follow tắt → trả 302. Biên: max 2 với chuỗi 3 redirect → lỗi `http.too_many_redirects`; 303 sau POST → GET không body; 307 giữ method + body | `cargo test -p sendrook-http --test send_options` | must-test | T5 |
| AC-08 | UC4 | REQUIREMENTS, AR-43 | GIVEN server HTTPS cert tự ký (rcgen) WHEN verify bật THEN lỗi `http.tls`; verify tắt → 200 và `Timing.tls > 0`; server bật ALPN h2 → `version = HTTP/2`. Biên: server đòi client cert → có cert PEM + key → 200, không cert → lỗi `http.tls` | `cargo test -p sendrook-http --test send_options` | must-test | T5 |
| AC-09 | UC4 | REQUIREMENTS | GIVEN proxy HTTP test và SOCKS5 test chạy local WHEN gửi qua proxy THEN đích http đi qua proxy HTTP (absolute-form), đích https đi qua `CONNECT`, đích http đi qua SOCKS5; proxy ghi nhận đúng 1 kết nối mỗi lần gửi. Biên: proxy không nghe → lỗi `http.proxy` | `cargo test -p sendrook-http --test send_options` | must-test | T5 |
| AC-10 | UC1, UC4 | AR-30, AR-43, AR-50 | GIVEN workspace có `timeout_ms: 5000` ở workspace và `timeout_ms: 100` ở request, server ngủ 1 s WHEN `Engine::execute(&workspace, request_id, cancel)` gọi từ `#[test]` thường (không có tokio runtime) THEN lỗi `http.timeout` (setting gần nhất thắng); request không đặt gì → kế thừa folder → collection → workspace → mặc định (verify TLS bật, redirect bật max 10). Thành công → `ExecutionResult` có `response` + `sent` + `warnings` | `cargo test -p sendrook-engine` | must-test | T6 |
| AC-11 | UC5 | REQUIREMENTS | GIVEN server local WHEN `sendrook init demo` THEN tạo workspace hợp lệ (mở lại được); `sendrook send demo/.../x.req.yaml` → stdout = body, exit 0; `-i` in dòng `HTTP/1.1 200 OK` + header trước body; `--timing` in breakdown ra stderr. File `.req.yaml` đứng ngoài workspace vẫn gửi được với setting mặc định. Biên: cổng chết → exit 1, stderr chứa `http.connect`; file không tồn tại → exit 1, stderr nêu đường dẫn; HTTP 500 vẫn exit 0 (đã nhận response) | `cargo test -p sendrook-cli` | must-test | T7 |
| AC-12 | UC1–UC5 | AR-01, AR-03, AR-05, AR-71, AR-100 | GIVEN workspace WHEN chạy test layering THEN pass với phụ thuộc hiện tại và fail nếu `sendrook-model` phụ thuộc bất kỳ crate `sendrook-*` nào, hoặc `cli` phụ thuộc crate khác ngoài `engine`/`model`; `cargo clippy --workspace --all-targets -- -D warnings` pass với `unwrap_used`/`expect_used` = deny cho crate thư viện | `cargo test -p sendrook-engine --test layering && cargo clippy --workspace --all-targets -- -D warnings` | must-test | T1 |

### Chuyển phase (mã của phase này nhưng không có AC ở đây)

| Mã | Chuyển sang | Lý do |
|----|-------------|-------|
| AR-25 (file watcher) | M1 | Chỉ GUI cần reload khi file đổi ngoài; CLI đọc 1 lần |
| AR-60 (specta bindings) | M1 | Chưa có app Tauri |

## Decisions

- D1: Chỉ tạo 5 crate cần cho M0 (`model`, `workspace`, `http`, `engine`, `cli`). `template`/`auth`/`script`/`store`/`import` tạo ở phase dùng chúng — không để crate rỗng. (auto-decided, ponytail YAGNI)
- D2: **Mọi type dữ liệu nằm trong `sendrook-model`** gồm cả `ResolvedRequest`, `Response`, `Timing`, `SentRequest`, `RequestSettings` — để `http`, `engine`, `store`/GUI sau này dùng chung mà không phụ thuộc chéo. `http` chỉ phụ thuộc `model`. (auto-decided)
- D3: T1 khai **đủ dependency M0 cho mọi crate** trong các `Cargo.toml` và sinh `Cargo.lock` một lần → các task sau không sửa `Cargo.toml`/`Cargo.lock` (tài nguyên dùng chung), chạy song song không đụng nhau. Task cần thêm crate → báo orchestrator, không tự sửa. (auto-decided)
- D4: `order:` trong `_collection.yaml`/`_folder.yaml`/`sendrook.yaml` lưu **tên file con không đuôi** (slug), không lưu ULID — diff đọc được; rename cập nhật cả file cha. (auto-decided)
- D5: Engine tự tạo `tokio` multi-thread runtime riêng (AR-50); method `async` của engine spawn lên runtime đó nên gọi được từ runtime của Tauri/CLI lẫn từ thread thường (qua `Engine::execute_blocking`). (auto-decided)
- D6: Timing của chuỗi redirect: `Timing` là của hop cuối, `total` tính cả chuỗi; `redirects` giữ danh sách URL + status từng hop. Không có connection pool ở M0 → mỗi hop kết nối mới. (auto-decided)
- D7: Lỗi mỗi crate là enum `thiserror` có `fn code(&self) -> &'static str` dạng `<domain>.<kind>` (AR-62), CLI in `error[<code>]: <message>`. (auto-decided)
- D8: T1 không red-first: test layering cần các crate tồn tại mới chạy được; T1 chính là bước tạo chúng. (auto-decided)
- D10: YAML dùng **`serde-saphyr` 2.1** (pure Rust, không panic với input hỏng, giữ `|` cả khi dòng có khoảng trắng cuối/tab, quote `"yes"`); map field lạ dùng `serde_json::Value` với feature `preserve_order`, bật `strict_booleans`. `serde_yaml` đã deprecated; `serde_norway`/`serde_yaml_ng` dựa trên `unsafe-libyaml` và ngừng phát triển từ 2024. (auto-decided via task M0DesignDiscuss)
- D11: **Lệch AR-42 ở M0 — NEEDS-CONFIRM**: hyper 1.12 không có API public để gửi casing tên header theo user (`HeaderCaseMap` là `pub(crate)`), nên M0 bật `title_case_headers(true)`; header trùng tên không liền nhau bị gom lại; hyper có thể tự chỉnh `Transfer-Encoding`/`Content-Length`. HTTP/2 vốn bắt buộc chữ thường. Đạt AR-42 đầy đủ cần codec HTTP/1.1 riêng (~0.5–1k dòng, `httparse`) — đề xuất làm ở M2, cần user chốt. `SentRequest` vẫn ghi đúng header thật đã gửi. Dựng `HeaderMap` mới theo thứ tự user, không `remove` (tránh `swap_remove` đảo thứ tự). (auto-decided via task M0DesignDiscuss)
- D9: TLS gốc tin cậy: `rustls-platform-verifier` (dùng kho cert hệ điều hành → chạy được sau proxy công ty có CA riêng). (auto-decided)

## 🗺 Bổ sung bản đồ

- Greenfield — chưa có bản đồ. Sau M0, ghi `docs/knowledge/` cho: layout file workspace (§4) → `sendrook-workspace`; pipeline gửi → `sendrook-engine::Engine::execute` → `sendrook-http::send`.

## Plan-review notes

- (chưa có)

---

**Phase DONE khi mọi AC PASS (ghi ở M0-VERIFICATION.md; NEEDS-CONFIRM → `ship.md` Step 2.6). AC FAIL → không ship.**
