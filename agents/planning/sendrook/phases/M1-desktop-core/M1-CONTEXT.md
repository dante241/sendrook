# M1-CONTEXT — Desktop core

> Quyết định riêng phase M1 + hợp đồng nghiệm thu. Viết ở `/feature plan --auto` 2026-11-16 từ báo cáo discuss (task `M1Discuss`, mọi quyết định `auto` trừ chỗ nhắc lại dòng `user`/luật AR).

## 📌 Requirement scope

| UC | Mô tả REQUIREMENTS.md | Trong phase này làm gì | Không làm ở phase này |
|----|----------------------|------------------------|-----------------------|
| UC6 | **Sidebar collection**: cây collection/folder/request có màu theo method; tạo, đổi tên (inline), xoá (có undo), nhân bản, kéo-thả sắp xếp + chuyển folder, chọn nhiều để xoá/di chuyển; lọc theo tên/URL/method; thu gọn/mở tất cả; menu chuột phải (copy cURL, mở trong Finder/Explorer, copy đường dẫn file) | Đủ toàn bộ: engine `create_item/rename_item/delete_items/restore_deleted/duplicate_item/move_items` ghi đĩa ngay; sidebar ảo hoá (5.000 dòng), lọc không dấu, menu chuột phải (copy cURL qua `sendrook-import::curl::export`, reveal qua `item_reveal`, copy đường dẫn qua `item_path`) | Trạng thái git trên sidebar → M10; command palette → M2 |
| UC7 | **Editor request**: chọn method (gồm method tuỳ ý) + URL bar; dán lệnh cURL vào URL bar → tự chuyển thành request; bảng params ⇄ URL đồng bộ hai chiều; tự nhận path param `:id` thành bảng riêng; bảng key-value (headers, params, form) có bật/tắt từng dòng, cột mô tả, kéo-thả thứ tự, chế độ sửa hàng loạt dạng text; gợi ý tên header phổ biến + giá trị MIME; hiện header tự động (mờ) bật/tắt được | Đủ toàn bộ; đồng bộ URL ⇄ params ⇄ path params nằm ở Rust (`Request::apply`), parse cURL ở `sendrook-import`, header tự động lấy từ `sendrook_http::auto_headers` (hiển thị = gửi) | Biến `{{x}}` (tô màu, gợi ý, nội suy) → M3; tab Auth → M3; snippet code → M4 |
| UC26 | **Editor body**: JSON/XML/text/HTML/JavaScript có highlight, kiểm lỗi cú pháp khi gõ, format/prettify, gấp khối; form-urlencoded + multipart có chọn file; binary chọn file (hiện tên + kích thước) | Đủ toàn bộ bằng CodeMirror 6; Format gọi `sendrook_import::format` (giữ số lớn); chọn file qua dialog, lưu đường dẫn tương đối | Body GraphQL → M7; editor script → M5 |
| UC27 | **Setting từng request** trong tab riêng: timeout, redirect, verify SSL, proxy, client cert — hiện giá trị kế thừa từ folder/collection/workspace và nút "ghi đè" | Đủ toàn bộ; nguồn từng field từ `sendrook_model::explain` theo lớp `Default < User < Workspace < Collection < Folder… < Request` | Setting auth/cookie → M3 |
| UC8 | **Viewer response**: badge status/thời gian/kích thước có màu; body Pretty (JSON dạng cây gấp được + số dòng), Raw, Preview (HTML trong iframe sandbox, ảnh, PDF, audio/video), Hex cho nhị phân; tìm trong body (Cmd/Ctrl+F, regex); bật/tắt xuống dòng; copy body; lưu body ra file; tab Headers, Cookies; response lớn hiển thị không đơ (ảo hoá) | Đủ toàn bộ; body không bao giờ qua IPC nguyên khối (AR-44): ≤ giới hạn hiển thị → CM6 read-only, lớn hơn → phân trang từ `ResponseStore` của engine | Lọc JSONPath/jq, diff response → M2; history → M4; tab Tests → M5 |
| UC28 | **Tab "Đã gửi" + Timeline**: request thật đã gửi (URL đã resolve, toàn bộ header kể cả auto/auth/cookie), chuỗi redirect, thông tin TLS (version, cipher, chứng chỉ server: subject, issuer, hạn), biểu đồ thác nước DNS/connect/TLS/TTFB/download | Đủ toàn bộ; `Response.tls` thu ở `sendrook-http` (contract ROADMAP "M1 cần thêm từ M0") | Header auth/cookie chỉ xuất hiện khi M3 sinh ra chúng; cờ `reused` (chưa có connection pool) |
| UC29 | **Tab như VS Code**: tab xem trước (mở 1 click, bị thay khi click request khác; double-click/sửa → tab cố định), ghim tab, chấm báo chưa lưu, đóng tab khác/bên phải/tất cả, kéo đổi thứ tự, Cmd/Ctrl+1…9; mở lại app giữ nguyên tab, kích thước panel, env đang chọn | Đủ toàn bộ; tab + `active_env` lưu `.sendrook/local.yaml` (ARCHITECTURE §4), kích thước panel lưu settings người dùng | Chọn env thật → M3 (M1 chỉ lưu/khôi phục field `active_env`) |
| UC30 | **Layout**: panel request/response chia dọc hoặc ngang (đổi 1 phím), kéo thay đổi kích thước, ẩn/hiện sidebar; thanh trạng thái (workspace, env đang chọn, proxy đang bật) | Đủ toàn bộ; ô env trên thanh trạng thái hiện key `status-env-none` | Env thật → M3 |
| UC9 | **Phím tắt + giao diện**: Cmd/Ctrl+Enter gửi, Cmd/Ctrl+S lưu, Cmd/Ctrl+N request mới, Cmd/Ctrl+W đóng tab, Cmd/Ctrl+L focus URL, Esc huỷ request; bảng xem toàn bộ phím tắt; theme sáng/tối/theo hệ thống; đổi font + cỡ chữ editor; zoom giao diện | Đủ toàn bộ; menu app tự dựng (không có "Close Window" mặc định) để Cmd/Ctrl+W tới webview | Phím tắt tuỳ chỉnh + command palette → M2; theme tuỳ biến → M11 |
| UC31 | **Quản lý workspace**: mở thư mục, danh sách workspace gần đây, tạo workspace mới (trống hoặc mẫu có sẵn request demo), chuyển workspace; tự reload khi file đổi từ ngoài (git pull) và hỏi khi xung đột với tab chưa lưu (AR-25) | Đủ toàn bộ; watcher `notify` ở `sendrook-workspace`, phát hiện xung đột ở engine; API mở workspace của engine chuyển sang async (việc kỹ thuật từ M0) | Workspace trust cho script → M5; git → M10 |
| UC38 | **Đa ngôn ngữ (i18n) từ M1**: toàn bộ giao diện Tiếng Việt + English qua Fluent (`locales/*.ftl`, ARCHITECTURE §15); mặc định theo ngôn ngữ hệ thống, đổi trong Settings áp ngay; lỗi/cảnh báo dịch theo mã; số/kích thước/thời gian định dạng theo locale; tìm kiếm không phân biệt dấu; CLI theo `LANG`/`--lang` | Đủ toàn bộ; crate `sendrook-i18n` (Rust) + `@fluent/bundle` (frontend) đọc cùng file `locales/<lang>/<area>.ftl` | Ngôn ngữ thứ 3 (chỉ cần thêm file, không sửa code); kiểm thử RTL |
| UC67 | **Chặn file ngoài workspace**: đường dẫn file của body binary/multipart và client cert phải nằm trong thư mục workspace (sau khi giải symlink); ngoài root → lỗi `workspace.path_outside` trừ khi bật cho phép trong Settings (AR-86) | Đủ toàn bộ trong pipeline gửi duy nhất của engine (GUI + CLI); client cert đặt ở settings người dùng (máy cục bộ) không bị chặn | — |
| UC32 | **Màn hình Settings**: proxy toàn cục, chứng chỉ CA/client mặc định, timeout mặc định, giới hạn kích thước response hiển thị, theme/font, thư mục dữ liệu; thông báo lỗi dạng toast có mã lỗi và nút xem chi tiết | Proxy/CA/client cert/timeout mặc định, giới hạn hiển thị, theme/font/zoom, ngôn ngữ, cho phép file ngoài workspace; lưu `<app_data>/settings.json` (atomic); thư mục dữ liệu: **chỉ hiện đường dẫn + mở trong Finder/Explorer**; toast lỗi có `code` + nút "Chi tiết" | **Đổi vị trí thư mục dữ liệu** → M4 khi có `sendrook-store` (M1 chỉ lưu settings/log) — NEEDS-CONFIRM (auto-decided); setting history (AR-85) → M4 |

## 📖 Nguồn yêu cầu đã đọc

- Đặc tả: không có đặc tả ngoài — nguồn là `REQUIREMENTS.md` mục "M1-desktop-core" (13 UC: UC6, UC7, UC26, UC27, UC8, UC28, UC29, UC30, UC9, UC31, UC38, UC67, UC32) + mục "Đọc bắt buộc khi `/feature plan`".
- ARCHITECTURE.md đã đọc: §2 (AR-01…05), §3 (AR-10…13), §4 (layout + AR-20…26, `.sendrook/local.yaml`), §5 (AR-30, AR-33, AR-34), §6 (AR-40…44), §7 (AR-50, AR-52, AR-53), §8 IPC (AR-60…62), §10 (AR-84, AR-86), §11 (AR-91, AR-92), §12 (AR-100…103), §13 ngân sách hiệu năng, §14 (AR-112), §15 i18n (AR-120…127).
- Integration Contracts nhận từ phase trước (ROADMAP): "M0 export" (`sendrook_engine::Engine::{create_workspace, open_workspace, open_request_file, execute, execute_blocking}`, `sendrook_http::send`, `sendrook_workspace::{create,open,save,read_request_file}`, model types) — **còn khớp** Key Decisions mới nhất và code thật (code-intel ở discuss); "M1 cần thêm từ M0" (`Response.tls`, `sendrook-import::curl`) — làm trong phase này; "M0 → M1 (i18n)" (`code()` + `Diagnostic`) — còn khớp. "M1 export" (Tauri `workspace_*`, `request_send`, `request_cancel`, event `response://<tab_id>`, layout store) — giữ đúng tên. Không cần sửa ROADMAP.
- STATE.md Blockers: 6 follow-up P3 của M0 + "bọc API mở workspace thành async" — đối chiếu code ở discuss: #3 (umask) đã sửa; #1, #2, #4, #5, #6 và async còn mở → gom vào T2, T7, T8, T9.
- Bản đồ kiến thức (R16): `docs/knowledge/INDEX.md`, `docs/knowledge/modules/workspace.md` (Layout, Save, Traps), `docs/knowledge/modules/http.md` (How it works, Traps), `docs/knowledge/flows/send-request.md`, `agents/KNOWLEDGE.md`.
- Thiết kế (phase có UI): **không có Figma/mockup** — giao diện theo quy ước Postman (URL bar, bảng KV, viewer) + VS Code (tab xem trước/ghim, split, cheat sheet) và skill `impeccable` (task UI nạp skill này).

## 🎯 Goal

App desktop Tauri 2 + Svelte 5 (`app/src-tauri` = `sendrook-app`, `app/ui`) dùng hằng ngày thay Postman: mở/tạo/chuyển workspace có tự reload + hỏi xung đột, sidebar thao tác đầy đủ ghi đĩa ngay có undo, tab kiểu VS Code khôi phục khi mở lại, editor request/body/setting kế thừa, viewer response 50 MB không đơ + tab Đã gửi/TLS/thác nước, layout + phím tắt + theme, Settings, giao diện + CLI vi/en qua Fluent, chặn file ngoài workspace — mọi nghiệp vụ ở Rust qua lệnh IPC sinh type tự động; CHƯA có biến/environment, auth, cookie jar, history, import collection, script/test (M3+), command palette (M2), đổi vị trí thư mục dữ liệu (M4).

## ✅ Acceptance Criteria (UAT)

| AC | UC | Nguồn | GIVEN / WHEN / THEN (đo được) | Cách verify | Tier | Task nguồn |
|----|----|-------|-------------------------------|-------------|------|------------|
| AC-01 | UC6 | REQUIREMENTS, AR-20, AR-21, AR-10 | GIVEN workspace có collection "Users" và folder "Auth" trong nó WHEN `create_item(Collection(users), Request, "Login", None)` → `rename_item(id, "Sign in")` → `duplicate_item(id, "Sign in copy")` → `move_items([dup], Folder(auth), 0)` THEN trên đĩa có `collections/users/sign-in.req.yaml` mang đúng id lúc tạo, `collections/users/auth/sign-in-copy.req.yaml` mang id mới khác, `auth/_folder.yaml` có `order` bắt đầu bằng `sign-in-copy`; chỉ file của item bị chuyển và `order` của cha cũ/cha mới đổi; chuyển nhiều id `move_items([a, b], Folder(auth), 1)` → a, b vào `auth` đúng thứ tự tại vị trí 1 và 2 của `order`. Ví dụ: `rename "Login" → "Sign in"` → `login.req.yaml` biến mất, `sign-in.req.yaml` cùng id. Biên: chuyển folder vào chính folder con của nó → lỗi `engine.invalid_move`, không file nào đổi; request đặt thẳng dưới `Workspace` → `engine.invalid_move`; đổi thứ tự trong cùng folder → chỉ `_folder.yaml` đổi byte | `cargo test -p sendrook-engine --test ops` | must-test | T9 |
| AC-02 | UC6 | REQUIREMENTS, AR-10, AR-53 | GIVEN 3 request a, b, c được chọn WHEN `delete_items([a,b,c])` THEN 3 file biến mất, trả `DeleteReceipt{undo, tree}`; `restore_deleted(undo)` → 3 item quay lại cùng id, cùng file, đúng vị trí cũ trong `order`; UI hiện toast có nút Hoàn tác gọi `item_restore`. Ví dụ: xoá `[a,b,c]` rồi restore → `tree` giống trước khi xoá. Biên: sau 21 lần xoá khác, restore undo đầu tiên → `engine.undo_expired`; restore sau khi chuyển workspace → `engine.undo_expired` | `cargo test -p sendrook-engine --test ops && pnpm -C app/ui test sidebar` | must-test | T9, T14 |
| AC-03 | UC6 | REQUIREMENTS, AR-125, AR-04 | GIVEN cây có "Đăng nhập" (POST `/login`) và "List users" (GET `/users`) WHEN gõ lọc `dang nhap` THEN chỉ dòng "Đăng nhập" (cùng các cha) hiện; lọc `GET` khớp theo method; lọc `/users` khớp theo URL; "Thu gọn tất cả" → chỉ còn dòng collection; menu chuột phải "Copy cURL" gọi `request_export_curl` rồi ghi kết quả vào clipboard; "Mở trong Finder" gọi `item_reveal`; "Copy đường dẫn" gọi `item_path` rồi ghi clipboard; dòng request có màu theo method (`data-method`); thả (drop) các dòng đã chọn vào folder x tại vị trí i → `item_move([ids], {Folder: x}, i)`; chọn nhiều a, b + phím Delete → `item_delete([a,b])`; đổi tên inline + Enter → `item_rename(id, "Mới")`; Nhân bản → `item_duplicate(id, <câu dịch sidebar-duplicate-name>)`; Tạo request → `item_create(parent, Request, <câu dịch sidebar-request-new-name>, None)`. Biên: lọc `Đ` khớp tên bắt đầu `d`; xoá ô lọc → khôi phục trạng thái mở/đóng như trước khi lọc; đổi tên inline rồi Esc hoặc tên rỗng → không gọi `item_rename`; cảm giác kéo bằng chuột thật — kiểm tay | `pnpm -C app/ui test sidebar` | must-test | T14, T13 |
| AC-04 | UC7 | REQUIREMENTS, AR-04, AR-42 | GIVEN request url `https://api.x/users/:id` WHEN `request_edit(Url("https://api.x/users/:id?page=2&q=a%20b"))` THEN draft có `url == "https://api.x/users/:id"`, `params == [page=2, q="a b"]`, `path_params == [id=""]`; tiếp `Params([page=3])` → URL bar hiện `https://api.x/users/:id?page=3`; đặt path param `id=42` rồi gửi → dòng request trên dây `GET /users/42?page=3`. Biên: `http://h:8080/a` → không có path param; param tắt không xuất hiện trong URL bar và không gửi; property `split_url(compose_url(p)) == p` qua 256 case; path param rỗng → gửi nguyên `:id` + warning `request.path_param_empty{name:"id"}` | `cargo test -p sendrook-model --test m1_logic && cargo test -p sendrook-engine --test send_m1 && pnpm -C app/ui test editor` | must-test | T4, T10, T16 |
| AC-05 | UC7 | REQUIREMENTS, AR-91, AR-04 | GIVEN URL bar WHEN dán `curl 'https://h/p?x=1' -X POST -H 'Content-Type: application/json' --data-raw '{"a":1}' -k` THEN gọi `request_import_curl` và draft = method POST, url `https://h/p`, params `[x=1]`, header `Content-Type: application/json` giữ nguyên, body Raw Json `{"a":1}`, `settings.verify_tls == Some(false)`, id + tên request không đổi; `request_export_curl` của request đó qua `curl::parse_request` ra lại cùng method/url/params/headers/body; `curl::parse` cùng input → `Collection` có đúng 1 request đó. Biên: `curl --foo bar https://h` → request vẫn tạo + warning `import.curl_unsupported_option{option:"--foo"}`; `wget x` → lỗi `import.curl_not_curl`; thiếu dấu nháy đóng → `import.curl_syntax{position}`; không có URL → `import.curl_missing_url` | `cargo test -p sendrook-import --test curl && cargo test -p sendrook-engine --test send_m1 && pnpm -C app/ui test editor` | must-test | T5, T10, T16 |
| AC-06 | UC7 | REQUIREMENTS, AR-42 | GIVEN bảng headers WHEN tắt 1 dòng, thêm mô tả, kéo dòng 3 lên 1, nhập bulk `A: 1\n// B: 2` THEN payload `request_edit(Headers(..))` đúng thứ tự/`enabled`/`description`; bulk → `[A=1 bật, B=2 tắt]` (từ `request_bulk_from_text`); gõ `Con` ở ô tên → gợi ý có `Content-Type`, ô giá trị của nó gợi ý `application/json`; header tự động (`User-Agent: sendrook/<ver>`, `Accept: */*`, `Host`) hiện mờ từ `request_auto_headers`; tắt `Accept` → lần gửi sau không có dòng `Accept`. Biên: user đặt header `user-agent: x` → `auto_headers` trả dòng `User-Agent` với `overridden: true`, `value` = giá trị tự động `sendrook/<ver>`, UI hiện `data-overridden`; trên dây đúng 1 dòng UA = `x`; các dòng `auto_headers` không `disabled`, không `overridden` == đúng các header tự động mà `send` ghi lên dây | `cargo test -p sendrook-http --test auto_headers && cargo test -p sendrook-engine --test send_m1 && pnpm -C app/ui test editor kv` | must-test | T7, T10, T16 |
| AC-07 | UC26 | REQUIREMENTS, AR-26, AR-86 | GIVEN body JSON đang gõ `{"a":1,` THEN có diagnostic lint ở dòng 1; WHEN bấm Format trên `{"n":12345678901234567890,"a":[1,2]}` THEN text thành JSON thụt 2 dấu cách, số `12345678901234567890` giữ nguyên; chế độ XML/HTML/JavaScript/text có tô màu; có gutter gấp khối; dòng multipart file chọn file qua dialog `/w/data/a.png` → gọi `workspace_relative_path("/w/data/a.png")` → lưu `data/a.png` (frontend không tự tính đường dẫn); body binary hiện `a.bin · 1.2 KB` (định dạng `Intl`). Ví dụ: `pretty_xml("<a><b>1</b></a>")` → 3 dòng thụt 2. Biên: Format JSON lỗi → toast `format.json_invalid` kèm line/column, text không đổi; file chọn nằm ngoài root → `workspace_relative_path` trả `workspace.path_outside{path}` → toast, body không đổi; khi `allow_outside_workspace = true` → trả và lưu đường dẫn tuyệt đối | `cargo test -p sendrook-import --test format && cargo test -p sendrook-engine --test path_outside && pnpm -C app/ui test body` | must-test | T5, T10, T17 |
| AC-08 | UC27 | REQUIREMENTS, AR-43, AR-11 | GIVEN settings người dùng timeout 30000, workspace `timeout_ms: 5000`, folder `verify_tls: false`, request không đặt gì WHEN `settings_explain(Item(req))` THEN effective `timeout_ms 5000` nguồn `Workspace`, `verify_tls false` nguồn `Folder(id)`, `follow_redirects true` nguồn `Default`, `max_redirects 10` nguồn `Default`; tab Settings hiện đúng giá trị + nguồn; bật "ghi đè" timeout = 100 ở request → nguồn `Request`, server ngủ 1 s → `http.timeout`; tắt ghi đè → về 5000. Biên: workspace không đặt timeout → nguồn `User` 30000 | `cargo test -p sendrook-model --test m1_logic && cargo test -p sendrook-engine --test settings && pnpm -C app/ui test request-settings` | must-test | T4, T9, T17 |
| AC-09 | UC8 | REQUIREMENTS, AR-44, AR-125 | GIVEN response 200 `application/json` 1.5 KB 120 ms WHEN viewer mở THEN badge `200 OK` lớp màu `2xx`, thời gian `120 ms`, kích thước `1,5 KB` (vi) / `1.5 KB` (en); Pretty là cây JSON gấp được + số dòng; Raw là text chưa format; Headers liệt kê cả 2 dòng `Set-Cookie`; Cookies parse `sid=1; Path=/; HttpOnly` → `name sid, value 1, path /, http_only true`; Cmd/Ctrl+F regex `"id":\s*\d+` tô các chỗ khớp; nút xuống dòng bật/tắt; Copy ghi body vào clipboard; Save gọi `response_save` với đường dẫn từ dialog. Preview: `text/html` → `iframe` có `sandbox` không chứa `allow-scripts`; `image/png` → `<img src="blob:…">`; `application/octet-stream` → Hex. Biên: 404 → lớp `4xx`; 302 → lớp `3xx`; body rỗng → empty-state | `cargo test -p sendrook-model --test m1_logic && pnpm -C app/ui test viewer` | must-test | T4, T11, T18 |
| AC-10 | UC8 | REQUIREMENTS, AR-44, ARCHITECTURE §13 | GIVEN response JSON 50 MB WHEN `send_for_tab` xong THEN `ResponseView.body.len == 52428800` và không lệnh nào trả payload > 2 MB; `response_text(tab, Pretty, 0, 200)` trả 200 dòng trong < 3 s (kể cả dựng chỉ mục), trang kế < 50 ms (build `--release`); `response_search` trả ≤ 10 000 hit; viewer với 1.000.000 dòng render < 200 dòng DOM. Biên: `response_close(tab)` xoá file spill; gửi lại trên cùng tab xoá file của lần trước; regex sai → `engine.bad_regex`; `response_text` khi tab chưa có response → `engine.no_response` | `cargo test -p sendrook-engine --test response_store && cargo test --release -p sendrook-engine --test perf_response && pnpm -C app/ui test viewer` | must-test | T11, T18 |
| AC-11 | UC28 | REQUIREMENTS, AR-33, AR-41 | GIVEN server https rcgen, verify tắt, chuỗi 302 → 200 WHEN gửi THEN tab Đã gửi hiện URL cuối kèm query, toàn bộ header thật đã gửi gồm `Host`, `User-Agent`, `Content-Length` (khi có body); chuỗi redirect `[302 url1]`; TLS: `version TLSv1.3`, cipher không rỗng, subject chứa `localhost`, issuer, `not_after` hiện dạng ngày theo locale; thác nước có thanh dns/connect/tls/ttfb/download độ dài tỉ lệ thời gian, tổng ≤ total. Biên: http thường → mục TLS ẩn (`tls == None`); dns/connect/tls = 0 → thanh rộng 0, không có `NaN` | `cargo test -p sendrook-http --test tls_info && pnpm -C app/ui test sent` | must-test | T7, T19 |
| AC-12 | UC29 | REQUIREMENTS, AR-10, ARCHITECTURE §4 | GIVEN 3 request A, B, C WHEN click 1 lần A rồi B THEN chỉ 1 tab xem trước (chữ nghiêng, `data-preview`) giờ là B; double-click B hoặc sửa B → tab thành cố định tại chỗ; sửa → chấm chưa lưu; ghim → tab dời về trái; đóng tab khác/bên phải/tất cả đúng tập; kéo đổi thứ tự; Cmd/Ctrl+2 kích hoạt tab thứ 2; mở lại (`workspace_local_get`) khôi phục tab theo id + tab đang chọn + ghim; kích thước panel lấy từ settings người dùng; `write_local`/`read_local` round-trip `.sendrook/local.yaml` giữ field lạ. Biên: tab khôi phục có id đã bị xoá trên đĩa → bỏ qua im lặng; Cmd/Ctrl+9 → tab cuối | `cargo test -p sendrook-workspace --test local_state && pnpm -C app/ui test tabs` | must-test | T8, T15 |
| AC-13 | UC30 | REQUIREMENTS, AR-126 | GIVEN split mặc định dọc WHEN bấm `Cmd/Ctrl+Alt+L` THEN thành ngang (`data-orientation="horizontal"`); kéo splitter tới 30% → `layout.split_ratio == 0.3` được lưu qua `settings_set`; `Cmd/Ctrl+B` ẩn/hiện sidebar; thanh trạng thái hiện tên workspace, ô env hiện key `status-env-none`, host proxy khi `defaults.proxy` có giá trị. Biên: kéo ra ngoài → tỉ lệ kẹp trong 0.15–0.85; resize cửa sổ giữ nguyên tỉ lệ; không có proxy → ô proxy ẩn | `pnpm -C app/ui test layout` | must-test | T13 |
| AC-14 | UC9 | REQUIREMENTS | GIVEN tab đang mở WHEN Cmd/Ctrl+Enter THEN gọi `request_send`; Cmd/Ctrl+S → `request_save`; Cmd/Ctrl+N → `item_create`; Cmd/Ctrl+W → đóng tab (tab dirty → hỏi trước); Cmd/Ctrl+L → focus URL bar; Esc khi đang gửi → `request_cancel`, viewer hiện trạng thái Cancelled, không có toast lỗi; `?` hoặc Cmd/Ctrl+/ mở bảng phím tắt liệt kê đủ mọi shortcut id; theme Light/Dark/System đặt `data-theme` trên `<html>`; font + cỡ chữ + zoom đặt CSS var. Biên: khi modal mở chỉ Esc có hiệu lực; macOS dùng Cmd, Windows/Linux dùng Ctrl; theo theme hệ thống khi đổi theme OS và Cmd+W với menu thật — kiểm tay | `pnpm -C app/ui test shortcuts foundation tabs` | must-test | T13, T15 |
| AC-15 | UC31 | REQUIREMENTS, AR-25, AR-53 | GIVEN workspace đang mở WHEN process ngoài ghi lại `login.req.yaml` (đổi url) THEN trong 2 s có `WorkspaceEvent` (`workspace://changed`) liệt kê id đó và `request(id)` trả url mới; nếu request đó đang có draft → `conflict == Some(ChangedOnDisk)`, draft giữ nguyên; `resolve_conflict(KeepMine)` giữ draft, `TakeDisk` bỏ draft lấy bản đĩa; `save_request` của chính app không sinh event xung đột. UI: tab đang mở có draft nhận `workspace://changed` với `conflicts` chứa id → hiện `conflict-dialog`; bấm "Giữ bản của tôi"/"Lấy bản trên đĩa" → `request_resolve_conflict(id, "KeepMine"/"TakeDisk")`; đóng tab dirty chọn "Không lưu" → `request_discard(id)` rồi tab đóng. Biên: file bị xoá ngoài khi có draft → `DeletedOnDisk`, `KeepMine` + save tạo lại file; sửa trong `.sendrook/` bị bỏ qua; 50 file đổi cùng lúc (git pull) → 1 event; Esc trên `conflict-dialog` → không gọi lệnh, tab giữ draft | `cargo test -p sendrook-workspace --test watch && cargo test -p sendrook-engine --test watch && pnpm -C app/ui test tabs` | must-test | T8, T12, T15 |
| AC-16 | UC31 | REQUIREMENTS, AR-124 | GIVEN app WHEN `workspace_create(dir, "Demo", Demo)` THEN workspace mở ra có ≥ 3 request demo; `Empty` → 0 collection; danh sách gần đây (≤ 10, mới nhất trước, trùng gộp làm 1) cập nhật trong settings người dùng: sau lệnh IPC `workspace_open`/`workspace_create`, `settings.json` có đường dẫn đó ở đầu `recent_workspaces`; chuyển workspace khi còn draft (`workspace_dirty` không rỗng) → hỏi trước. Biên: mở thư mục không phải workspace → `workspace.not_found`; `format_version: 2` → banner chỉ-đọc, mọi mutation → `workspace.read_only`; hộp chọn thư mục thật — kiểm tay | `cargo test -p sendrook-engine --test ops && cargo test -p sendrook-model --test m1_logic && cargo test -p sendrook-app --test ipc && pnpm -C app/ui test workspace` | must-test | T4, T9, T21, T14 |
| AC-17 | UC38 | REQUIREMENTS, AR-120, AR-121, AR-123, AR-124, AR-125 | GIVEN locale hệ thống `vi-VN` WHEN app khởi động THEN giao diện tiếng Việt; Settings → English → render lại không reload; toast lỗi `http.timeout` hiện câu vi/en từ `errors.ftl` có điền args, phần chi tiết hiện `code`; key thiếu ở `vi` → câu `en`; thiếu ở mọi ngôn ngữ → chính `code` (không bao giờ rỗng); số/kích thước/thời lượng qua `Intl`; menu app dựng từ `menu.ftl`: `settings_set` với `language "vi"` → nhãn submenu Edit đổi sang câu tiếng Việt; CLI `sendrook send x.req.yaml --lang vi` tới cổng chết in câu tiếng Việt kèm `http.connect`; `LANG=vi_VN.UTF-8` cho kết quả như vậy. Biên: `--lang fr` → English; `LC_ALL` thắng `LANG`; `negotiate(["vi-VN"]) == "vi"` | `cargo test -p sendrook-i18n && cargo test -p sendrook-cli --test lang && cargo test -p sendrook-app --test ipc && pnpm -C app/ui test foundation settings` | must-test | T6, T21, T13, T20 |
| AC-18 | UC38 | AR-122, AR-123 | GIVEN repo WHEN chạy test parity THEN mọi message id trong `locales/en/*.ftl` có trong `locales/vi/*.ftl` và ngược lại, không lỗi cú pháp Fluent, không giá trị rỗng; mọi mã trong `sendrook_engine::ERROR_CODES` và `sendrook_engine::WARNING_CODES` có key ở cả `en` và `vi`; test no-hardcoded tìm 0 chữ cái literal trong Text node `.svelte` và thuộc tính `title`/`placeholder`/`aria-label`/`alt`/`label`, và 0 chuỗi định dạng có chữ cái trong lệnh in của CLI (trừ allowlist giao thức). Ví dụ: thêm key `app-x` chỉ ở `en` → parity fail nêu `app-x`. Biên: thêm `locales/fr/app.ftl` không cần sửa code (`build.rs` + Vite glob tự phát hiện, `available()` có `fr`); warning `request.path_param_empty` thiếu key `vi` → test mã fail nêu mã đó | `cargo test -p sendrook-i18n --test parity && cargo test -p sendrook-engine --test i18n_codes && cargo test -p sendrook-cli --test no_hardcoded && pnpm -C app/ui test no-hardcoded` | must-test | T6, T13 |
| AC-19 | UC67 | REQUIREMENTS, AR-86, AR-26 | GIVEN root `/w` và file `/outside/s.bin` WHEN body binary `data/a.bin` THEN gửi OK; `../outside/s.bin` → lỗi `workspace.path_outside{path}` trước khi mở kết nối (server ghi nhận 0 kết nối); đường dẫn tuyệt đối `/outside/s.bin` → như vậy; `data/link` là symlink → `/outside/s.bin` → như vậy; file multipart và client cert đặt ở workspace trỏ ra ngoài → như vậy; `allow_outside_workspace = true` → mọi trường hợp trên gửi được; client cert đặt ở settings **người dùng** nằm ngoài root → được phép. Biên: file thiếu trong root → `http.read_file` (như M0); đường dẫn kiểu Windows `..\\` xử lý qua `Path` | `cargo test -p sendrook-engine --test path_outside` | must-test | T10 |
| AC-20 | UC32 | REQUIREMENTS, AR-124, AR-62 | GIVEN màn hình Settings WHEN đặt proxy `http://127.0.0.1:<p>`, timeout 200, file CA, giới hạn hiển thị 1 MB, theme dark, font 14, ngôn ngữ en THEN `settings_set` ghi `<app_data>/settings.json` (atomic) và `load_user_settings` đọc lại bằng nhau; request không tự đặt proxy đi qua proxy test; server cert tự ký verify OK nhờ file CA (`SendOptions.extra_roots`); response > 1 MB dùng viewer phân trang; mọi lỗi hiện toast `{code}` + nút "Chi tiết" hiện `message`/`detail`. Biên: `settings.json` hỏng → dùng mặc định + toast `engine.settings_parse`; thư mục dữ liệu hiện chỉ-đọc + nút mở (gọi `app_reveal_data_dir`); file CA không phải PEM → `http.tls` | `cargo test -p sendrook-engine --test settings --test send_m1 && cargo test -p sendrook-http --test tls_info && cargo test -p sendrook-app --test ipc && pnpm -C app/ui test settings viewer` | must-test | T21, T7, T9, T10, T18, T20 |
| AC-21 | UC31 | REQUIREMENTS, AR-50, ARCHITECTURE §13 | GIVEN workspace 5.000 request (50 folder × 100) WHEN `open_workspace` được await trên runtime current-thread có task interval 10 ms THEN interval tick ≥ (elapsed/10 − 2) lần (không bị chặn) và open (build `--release`) < 500 ms (ngân sách đổi được bằng `SENDROOK_PERF_BUDGET_MS`). Biên: CLI `sendrook init` qua `create_workspace_blocking` vẫn chạy; gọi `create_workspace_blocking` bên trong runtime → `engine.blocking_in_async` | `cargo test -p sendrook-engine --test async_open && cargo test --release -p sendrook-engine --test perf_load` | must-test | T2, T12 |
| AC-22 | UC28 | ROADMAP Integration Contracts, AR-33 | GIVEN server rcgen TLS 1.3 + ALPN h2 WHEN `sendrook_http::send` THEN `response.tls == Some{version:"TLSv1.3", cipher bắt đầu "TLS13_", alpn Some("h2"), peer_certs[0].subject chứa "CN=localhost", not_after > now}`; http thường → `tls == None`; verify tắt vẫn thu TLS; response gzip giữ `wire_body` với độ dài == kích thước trên dây. Biên: gzip hỏng → lỗi `http.body` (P3 #4) | `cargo test -p sendrook-http --test tls_info --test send_hardening` | must-test | T7 |
| AC-23 | UC6, UC7 | ROADMAP Integration Contracts, AR-01, AR-02, AR-03, AR-91, AR-112 | GIVEN cargo workspace WHEN chạy test layering THEN pass với ma trận: `import` → {model}, `i18n` → {model}, `engine` → {model, workspace, http, import, i18n}, `cli` → {engine, model}, `app` → {engine, model}; `model`/`import`/`i18n` không có `tokio`; `cargo deny check licenses bans` pass; `curl::parse` (→ `(Collection, Vec<Diagnostic>)`, AR-91), `curl::parse_request`, `curl::export` đúng chữ ký Hợp đồng; 10 fixture (Chrome/Firefox bash, Chrome cmd, multipart `-F`, `-G`, `-u`, `$'…'`, `--data-urlencode`, `-b`, `--compressed`) qua `parse_request` ra đúng `Request` mong đợi. Biên: dòng nối `\` + `\r\n`; cmd `^` + xuống dòng | `cargo test -p sendrook-engine --test layering && cargo deny check licenses bans && cargo test -p sendrook-import --test curl` | must-test | T1, T5 |
| AC-24 | UC31, UC32 | AR-60, AR-61, AR-62, AR-84 | GIVEN crate app WHEN `cargo test -p sendrook-app --test bindings --test contract --test ipc` THEN bindings sinh ra bằng đúng `app/ui/src/lib/bindings.ts` đã commit; mọi tên lệnh khớp `^[a-z]+_[a-z_]+$` và thân hàm ≤ 20 dòng; mọi lệnh có capability `allow-<cmd>` với `_`→`-` (vd `workspace_open` → `allow-workspace-open`) trong `capabilities/default.json`, không có quyền `fs`/`shell`; CSP đúng chuỗi ở D17; `workspace_open("/nope")` trả lỗi JSON `{code:"workspace.not_found", message, detail:{path}}`; `request_send` phát `response://<tab>` với `Started` trước rồi đúng 1 sự kiện kết thúc. Biên: tab id chứa `/` → lỗi `engine.invalid_tab` | `cargo test -p sendrook-app --test bindings --test contract --test ipc` | must-test | T3, T21 |
| AC-25 | UC6, UC7 | REQUIREMENTS, AR-12, AR-53 | GIVEN file request có key lạ `x-custom: 1` trong 1 dòng header và trong body WHEN sửa qua `request_edit(Headers(..))` với JSON đi qua frontend rồi `save_request` THEN `x-custom: 1` vẫn còn trong file; chỉ request được save bị ghi (draft request khác không lên đĩa). Biên (P3 #1/#2/#6): hoán đổi tên A⇄B với lỗi ghi bơm vào sau lần ghi đầu → nội dung cả 2 vẫn khôi phục được (không mất file); chuỗi đổi tên có lỗi giữa chừng → không mất file; Linux: file tay viết hoa trong vòng đổi tên → không nhân đôi | `cargo test -p sendrook-engine --test ops && cargo test -p sendrook-workspace --test save_faults` | must-test | T8, T9 |
| AC-26 | UC31 | ARCHITECTURE §13 | GIVEN build release trên macOS M-series WHEN mở app nguội THEN tới lúc gõ được URL bar < 1 s (app log `startup_ms` ở lần gọi `app_info` đầu); RAM khi rảnh với 1 workspace < 150 MB. Biên: workspace 5.000 request vẫn mở < 1 s + thời gian load (AC-21) | chạy tay, ghi số vào M1-VERIFICATION.md | verify-only | T21 |

### Mệnh đề

- AC-01.a: `create_item` → file `collections/users/login.req.yaml` tồn tại, id trả về == id trong file
- AC-01.b: `rename_item(id,"Sign in")` → `login.req.yaml` biến mất, `sign-in.req.yaml` cùng id
- AC-01.c: `duplicate_item` → `sign-in-copy.req.yaml` có id mới ≠ id gốc, nội dung còn lại giống bản gốc
- AC-01.d: `move_items([dup], Folder(auth), 0)` → file nằm ở `collections/users/auth/sign-in-copy.req.yaml`, `auth/_folder.yaml` `order[0] == "sign-in-copy"`
- AC-01.e: sau move chỉ file của item bị chuyển + meta của cha cũ/cha mới đổi byte (file khác không đổi)
- AC-01.f: biên — chuyển folder vào folder con của nó → `engine.invalid_move`, không file nào đổi
- AC-01.g: biên — `move_items([req], Workspace, 0)` → `engine.invalid_move`
- AC-01.h: biên — đổi thứ tự trong cùng folder → chỉ `_folder.yaml` đổi byte
- AC-01.i: `move_items([a, b], Folder(auth), 1)` → a, b nằm trong `auth`, `order` của `auth` có a ở vị trí 1, b ở vị trí 2
- AC-02.a: `delete_items([a,b,c])` → 3 file biến mất, trả `DeleteReceipt` có `undo`
- AC-02.b: `restore_deleted(undo)` → 3 id giống trước, file tồn tại lại, vị trí trong `order` như cũ
- AC-02.c: UI xoá → toast có nút Hoàn tác; bấm → gọi `item_restore` với đúng `undo`
- AC-02.d: biên — sau 21 lần xoá khác, restore undo đầu → `engine.undo_expired`
- AC-02.e: biên — restore sau khi mở workspace khác → `engine.undo_expired`
- AC-03.a: lọc `dang nhap` → chỉ dòng "Đăng nhập" + các cha của nó hiện
- AC-03.b: lọc `GET` → khớp theo method; lọc `/users` → khớp theo URL
- AC-03.c: "Thu gọn tất cả" → chỉ còn dòng collection
- AC-03.d: "Copy cURL" → gọi `request_export_curl(id)` rồi `navigator.clipboard.writeText` với đúng kết quả
- AC-03.e: "Mở trong Finder" → gọi `item_reveal(id)`; "Copy đường dẫn" → gọi `item_path(id)` rồi ghi clipboard
- AC-03.f: dòng request có `data-method` đúng method (màu theo method)
- AC-03.g: biên — lọc `Đ` khớp tên bắt đầu `d`/`D`
- AC-03.h: biên — xoá ô lọc → trạng thái mở/đóng như trước khi lọc
- AC-03.i: thả (drop) các dòng đã chọn [a, b] vào folder x tại vị trí 2 → gọi `item_move([a, b], {Folder: x}, 2)` (jsdom `DragEvent` tổng hợp)
- AC-03.j: chọn nhiều a, b (Cmd/Ctrl+click) + phím Delete → gọi `item_delete([a, b])`
- AC-03.k: đổi tên inline, gõ `Mới` + Enter → gọi `item_rename(id, "Mới")`
- AC-03.l: biên — đổi tên inline rồi Esc, hoặc tên rỗng + Enter → không gọi `item_rename`
- AC-03.m: menu Nhân bản → `item_duplicate(id, <câu dịch sidebar-duplicate-name>)`; Tạo request → `item_create(parent, Request, <câu dịch sidebar-request-new-name>, None)`
- AC-03.n: cảm giác kéo-thả bằng chuột thật trong cửa sổ thật [manual] — jsdom chỉ phát sự kiện drag tổng hợp, không có pointer/webview thật
- AC-04.a: `Url("https://api.x/users/:id?page=2&q=a%20b")` → `url == "https://api.x/users/:id"`, `params == [page=2, q="a b"]`, `path_params == [id=""]`
- AC-04.b: `Params([page=3])` → URL hiển thị `https://api.x/users/:id?page=3`
- AC-04.c: path param `id=42` → dòng request trên dây `GET /users/42?page=3`
- AC-04.d: biên — `http://h:8080/a` → `path_params` rỗng
- AC-04.e: biên — param tắt không có trong URL hiển thị và không gửi
- AC-04.f: property `split_url(compose_url(p)) == p` qua 256 case
- AC-04.g: biên — path param rỗng → gửi nguyên `:id` + warning `request.path_param_empty{name:"id"}`
- AC-04.h: UI: sửa URL bar gọi `request_edit(Url)`, sửa bảng params gọi `request_edit(Params)`, URL bar hiển thị URL từ draft trả về
- AC-05.a: dán lệnh cURL mẫu → gọi `request_import_curl`; draft = POST, url `https://h/p`, params `[x=1]`, header Content-Type giữ, body Raw Json `{"a":1}`, `verify_tls == Some(false)`
- AC-05.b: id + tên request không đổi sau import
- AC-05.c: `curl::parse_request(export(r))` ra cùng method/url/params/headers/body; `curl::parse` cùng input → `Collection` có đúng 1 request đó
- AC-05.d: biên — `--foo bar` → request tạo + warning `import.curl_unsupported_option{option:"--foo"}`
- AC-05.e: biên — `wget x` → `import.curl_not_curl`
- AC-05.f: biên — nháy không đóng → `import.curl_syntax` có arg `position`
- AC-05.g: biên — không có URL → `import.curl_missing_url`
- AC-05.h: UI: dán text bắt đầu `curl ` vào URL bar → gọi `request_import_curl`, text khác → `request_edit(Url)`
- AC-06.a: tắt dòng/thêm mô tả/kéo 3→1 → payload `request_edit(Headers)` đúng thứ tự, `enabled`, `description`
- AC-06.b: bulk `A: 1\n// B: 2` → `[A=1 enabled, B=2 disabled]`
- AC-06.c: gõ `Con` → gợi ý chứa `Content-Type`; ô giá trị gợi ý `application/json`
- AC-06.d: header tự động `User-Agent: sendrook/<ver>`, `Accept: */*`, `Host` hiện mờ từ `request_auto_headers`
- AC-06.e: tắt auto `Accept` (`DisabledAutoHeaders(["Accept"])`) → lần gửi sau không có dòng `Accept`
- AC-06.f: biên — user `user-agent: x` → `auto_headers` trả dòng `User-Agent` có `overridden: true`, `value` = `sendrook/<ver>` (giá trị tự động); UI dòng đó có `data-overridden`; trên dây đúng 1 dòng UA = `x`
- AC-06.g: các dòng `auto_headers(req)` có `disabled == false` và `overridden == false` == đúng tập header tự động mà `send` ghi lên dây (so tên + giá trị, `Content-Length` giá trị `None` = tính lúc gửi)
- AC-07.a: body `{"a":1,` → có diagnostic lint ở dòng 1
- AC-07.b: Format `{"n":12345678901234567890,"a":[1,2]}` → JSON thụt 2 dấu cách, số giữ nguyên chuỗi `12345678901234567890`
- AC-07.c: `pretty_xml("<a><b>1</b></a>")` → 3 dòng thụt 2 dấu cách
- AC-07.d: chế độ XML/HTML/JavaScript/text có tô màu (CM language đúng theo `RawLang`); có gutter gấp khối
- AC-07.e: multipart file chọn qua dialog (mock) `/w/data/a.png` → gọi `workspace_relative_path("/w/data/a.png")` → lưu `data/a.png`; frontend không tự tính đường dẫn
- AC-07.f: body binary hiện tên + kích thước `a.bin · 1.2 KB` (en) qua `Intl`
- AC-07.g: biên — Format JSON lỗi → toast `format.json_invalid` có line/column, text không đổi
- AC-07.h: biên — file chọn ngoài root → `workspace_relative_path` lỗi `workspace.path_outside{path}` → toast, body không đổi; `allow_outside_workspace = true` → trả đường dẫn tuyệt đối và được lưu
- AC-07.i: hộp chọn file native thật [manual] — dialog OS không chạy được trong jsdom/mock runtime
- AC-08.a: `settings_explain(Item(req))` → `timeout_ms 5000 / Workspace`, `verify_tls false / Folder(id)`, `follow_redirects true / Default`, `max_redirects 10 / Default`
- AC-08.b: tab Settings hiện từng field với giá trị + nhãn nguồn từ `settings_explain`
- AC-08.c: ghi đè timeout 100 ở request → nguồn `Request`; server ngủ 1 s → `http.timeout`
- AC-08.d: tắt ghi đè → effective về 5000 nguồn `Workspace`
- AC-08.e: biên — workspace không đặt timeout → `30000 / User`
- AC-09.a: badge `200 OK` lớp `2xx`, thời gian `120 ms`, kích thước `1.5 KB` (en) / `1,5 KB` (vi)
- AC-09.b: Pretty = cây JSON gấp được + số dòng; Raw = text gốc
- AC-09.c: Headers liệt kê cả 2 dòng `Set-Cookie`
- AC-09.d: `parse_set_cookie("sid=1; Path=/; HttpOnly")` → `name sid, value 1, path /, http_only true`; tab Cookies hiện dòng đó
- AC-09.e: Cmd/Ctrl+F regex `"id":\s*\d+` → tô đủ số chỗ khớp
- AC-09.f: nút xuống dòng đổi trạng thái wrap; Copy ghi body vào clipboard; Save gọi `response_save(tab, path)` với path từ dialog (mock)
- AC-09.g: `text/html` → iframe `sandbox` không chứa `allow-scripts`; `image/png` → `<img src="blob:…">`; `application/octet-stream` → Hex
- AC-09.h: biên — 404 → lớp `4xx`; 302 → lớp `3xx`; body rỗng → empty-state
- AC-09.i: Preview PDF/audio/video hiển thị đúng trong webview thật [manual] — phụ thuộc WKWebView/WebView2/WebKitGTK, jsdom không render media
- AC-10.a: response 50 MB → `body.len == 52428800`; không lệnh nào trả payload > 2 MB
- AC-10.b: `response_text(Pretty,0,200)` trả 200 dòng < 3 s kể cả dựng chỉ mục (`--release`)
- AC-10.c: trang kế < 50 ms (`--release`)
- AC-10.d: `response_search` trả ≤ 10 000 hit
- AC-10.e: viewer mock 1.000.000 dòng → < 200 dòng DOM
- AC-10.f: biên — `response_close(tab)` xoá file spill; gửi lại cùng tab xoá file cũ
- AC-10.g: biên — regex sai → `engine.bad_regex`; tab chưa có response → `engine.no_response`
- AC-11.a: tab Đã gửi hiện URL cuối kèm query + mọi header đã gửi (`Host`, `User-Agent`, `Content-Length` khi có body)
- AC-11.b: chuỗi redirect hiện `[302 url1]`
- AC-11.c: TLS: `TLSv1.3`, cipher không rỗng, subject chứa `localhost`, issuer, `not_after` định dạng ngày theo locale
- AC-11.d: thác nước: độ rộng thanh tỉ lệ thời gian từng chặng, tổng ≤ total
- AC-11.e: biên — `tls == None` → mục TLS không render
- AC-11.f: biên — dns/connect/tls = 0 → thanh rộng 0, không chuỗi `NaN` trong DOM
- AC-12.a: click A rồi B → đúng 1 tab `data-preview`, là B
- AC-12.b: double-click B hoặc sửa B → tab B hết preview, giữ vị trí
- AC-12.c: sửa → tab có chấm dirty; ghim → tab về nhóm trái
- AC-12.d: đóng tab khác / bên phải / tất cả → đúng tập tab còn lại
- AC-12.e: kéo đổi thứ tự → thứ tự mới trong store
- AC-12.f: Cmd/Ctrl+2 → tab thứ 2 active; biên — Cmd/Ctrl+9 → tab cuối
- AC-12.g: khởi động lại → `workspace_local_get` khôi phục tab theo id + tab active + ghim; thay đổi tab gọi `workspace_local_set`
- AC-12.h: kích thước panel đọc từ `UserSettings.layout`
- AC-12.i: `write_local`/`read_local` round-trip `.sendrook/local.yaml`, giữ field lạ
- AC-12.j: biên — tab khôi phục có id không còn → bỏ qua, không toast
- AC-13.a: `Cmd/Ctrl+Alt+L` → `data-orientation` đổi dọc ↔ ngang
- AC-13.b: kéo splitter tới 30% → gọi `settings_set` với `layout.split_ratio == 0.3`
- AC-13.c: `Cmd/Ctrl+B` → sidebar ẩn/hiện
- AC-13.d: thanh trạng thái: tên workspace, ô env = key `status-env-none`, host proxy khi `defaults.proxy` có giá trị
- AC-13.e: biên — tỉ lệ kẹp 0.15–0.85; không proxy → ô proxy ẩn
- AC-13.f: biên — resize cửa sổ giữ tỉ lệ
- AC-14.a: Cmd/Ctrl+Enter → `request_send`; Cmd/Ctrl+S → `request_save`; Cmd/Ctrl+N → `item_create`
- AC-14.b: Cmd/Ctrl+W → đóng tab; tab dirty → hỏi trước khi đóng
- AC-14.c: Cmd/Ctrl+L → focus URL bar
- AC-14.d: Esc khi đang gửi → `request_cancel`; event `Cancelled` → viewer hiện Cancelled, không toast lỗi
- AC-14.e: `?` / Cmd/Ctrl+/ → bảng phím tắt liệt kê đủ mọi shortcut id
- AC-14.f: theme Light/Dark/System → `<html data-theme>` = `light`/`dark`/theo `prefers-color-scheme`; font, cỡ chữ, zoom → CSS var `--editor-font`, `--editor-font-size`, `--ui-zoom`
- AC-14.g: biên — modal mở → chỉ Esc có hiệu lực
- AC-14.h: biên — platform mac → phím Cmd (`metaKey`); khác → Ctrl
- AC-14.i: app theo theme khi đổi theme OS lúc đang chạy [manual] — cần OS thật đổi appearance
- AC-14.j: Cmd/Ctrl+W, Cmd/Ctrl+C/V hoạt động với menu thật [manual] — menu native chỉ có trong cửa sổ thật
- AC-15.a: ghi ngoài `login.req.yaml` → trong 2 s có `WorkspaceEvent` với id trong `changed`; `request(id)` trả url mới
- AC-15.b: request có draft → `conflict == Some(ChangedOnDisk)`, draft giữ
- AC-15.c: `KeepMine` giữ draft; `TakeDisk` bỏ draft, trả bản đĩa
- AC-15.d: `save_request` của app → không có event xung đột
- AC-15.e: biên — xoá ngoài khi có draft → `DeletedOnDisk`; `KeepMine` + save tạo lại file
- AC-15.f: biên — ghi trong `.sendrook/` → không event
- AC-15.g: biên — 50 file đổi cùng lúc → đúng 1 event
- AC-15.h: `sendrook_workspace::watch` phát batch đường dẫn trong 2 s khi file đổi, bỏ qua `.sendrook/` và file `.tmp*`
- AC-15.i: UI — tab đang mở có draft, `emitEvent("workspace://changed", {conflicts: [[id, "ChangedOnDisk"]]})` → hiện `conflict-dialog`
- AC-15.j: UI — bấm `conflict-keep-mine` → `request_resolve_conflict(id, "KeepMine")`; `conflict-take-disk` → `request_resolve_conflict(id, "TakeDisk")`
- AC-15.k: UI — đóng tab dirty, chọn `confirm-discard` ("Không lưu") → `request_discard(id)` rồi tab biến mất
- AC-15.l: biên — Esc trên `conflict-dialog` → không gọi lệnh, tab giữ draft + `data-conflict`
- AC-16.a: `create_workspace(dir,"Demo",Demo)` → ≥ 3 request demo; `Empty` → 0 collection
- AC-16.b: `UserSettings::push_recent` → ≤ 10, mới nhất trước, trùng gộp
- AC-16.c: chuyển workspace khi `workspace_dirty` không rỗng → hộp hỏi hiện trước khi gọi `workspace_open`
- AC-16.d: biên — thư mục không phải workspace → `workspace.not_found`
- AC-16.e: biên — `format_version: 2` → banner chỉ-đọc; mutation → `workspace.read_only`
- AC-16.f: hộp chọn thư mục native [manual] — dialog OS không chạy trong mock runtime
- AC-16.g: IPC — `workspace_open(p)` / `workspace_create(p, ..)` thành công → `<app_data>/settings.json` có `recent_workspaces[0] == p`, `workspace_recent()` trả cùng danh sách (test `tauri::test`)
- AC-17.a: locale hệ thống `vi-VN` (qua `app_info.system_locale`, settings `language: None`) → UI tiếng Việt
- AC-17.b: đổi sang English trong Settings → text đổi ngay, không reload trang
- AC-17.c: toast `http.timeout` hiện câu từ `errors.ftl` đã điền args; chi tiết hiện `code`
- AC-17.d: key thiếu ở `vi` → câu `en`; thiếu mọi nơi → chính `code`; không bao giờ rỗng (Rust `Translator` + frontend `t()`)
- AC-17.e: số/kích thước/thời lượng format qua `Intl` theo ngôn ngữ đang chọn
- AC-17.f: CLI `--lang vi` tới cổng chết → stderr câu tiếng Việt có `http.connect`; `LANG=vi_VN.UTF-8` như vậy
- AC-17.g: biên — `--lang fr` → English; `LC_ALL` thắng `LANG`; `negotiate(["vi-VN"]) == "vi"`
- AC-17.h: `settings_set` với `language: "vi"` → menu app dựng lại, nhãn submenu Edit = câu `menu-edit` trong `locales/vi/menu.ftl` (test `tauri::test` đọc cây menu)
- AC-18.a: parity en ⇄ vi theo message id từng file, không lỗi cú pháp, không giá trị rỗng; key chỉ có ở `en` → fail nêu đúng id
- AC-18.b: mọi mã trong `ERROR_CODES` có key (`.`→`-`) ở `en` và `vi`
- AC-18.c: no-hardcoded `.svelte` → 0 vi phạm (Text node có chữ cái, thuộc tính `title|placeholder|aria-label|alt|label` literal)
- AC-18.d: no-hardcoded CLI → 0 chuỗi định dạng có chữ cái ngoài allowlist giao thức
- AC-18.e: biên — thêm `locales/fr/app.ftl` → `available()` có `fr`, không sửa code
- AC-18.f: mọi mã trong `WARNING_CODES` có key (`.`→`-`) ở `en` và `vi`
- AC-18.g: biên — xoá key `request-path_param_empty` khỏi `vi` → test mã fail nêu `request.path_param_empty`
- AC-19.a: `data/a.bin` trong root → gửi OK
- AC-19.b: `../outside/s.bin` → `workspace.path_outside{path}`, server nhận 0 kết nối
- AC-19.c: đường dẫn tuyệt đối ngoài root → `workspace.path_outside`
- AC-19.d: symlink trong root trỏ ra ngoài → `workspace.path_outside`
- AC-19.e: file multipart / client cert (lớp workspace) ngoài root → `workspace.path_outside`
- AC-19.f: `allow_outside_workspace = true` → các trường hợp b–e gửi được
- AC-19.g: client cert ở settings người dùng ngoài root → được phép
- AC-19.h: biên — file thiếu trong root → `http.read_file`
- AC-19.i: biên — `..\\outside\\s.bin` trên Windows bị chặn như `../` (test `#[cfg(windows)]`)
- AC-20.a: Settings đổi proxy/timeout/CA/giới hạn/theme/font/ngôn ngữ → gọi `settings_set` với `UserSettings` đúng giá trị
- AC-20.b: `save_user_settings` ghi `<app_data>/settings.json` atomic; `load_user_settings` đọc lại == bản ghi
- AC-20.c: request không tự đặt proxy → đi qua proxy test (lớp `User.defaults`)
- AC-20.d: server cert tự ký verify OK khi có `extra_roots` = file CA
- AC-20.e: `display_limit_bytes = 1 MB`, response 1,5 MB → viewer phân trang (không CM6)
- AC-20.f: lỗi bất kỳ → toast có `code` + nút "Chi tiết" hiện `message` + `detail`
- AC-20.g: biên — `settings.json` hỏng → `engine.settings_parse`, app dùng mặc định + toast
- AC-20.h: biên — thư mục dữ liệu hiện chỉ-đọc; nút mở gọi `app_reveal_data_dir`
- AC-20.i: biên — file CA không phải PEM → `http.tls`
- AC-20.j: Finder/Explorer mở đúng thư mục khi bấm nút [manual] — cần OS thật
- AC-20.k: IPC — `settings_set(s)` rồi `settings_get()` == `s`; file `<app_data>/settings.json` tồn tại và parse ra `s`; `engine.user_settings()` đã áp `s` (test `tauri::test`)
- AC-21.a: open 5.000 request trên current-thread runtime → interval 10 ms tick ≥ elapsed/10 − 2
- AC-21.b: open (`--release`) < 500 ms hoặc < `SENDROOK_PERF_BUDGET_MS`
- AC-21.c: biên — CLI `sendrook init` vẫn tạo workspace mở lại được
- AC-21.d: biên — `create_workspace_blocking` trong runtime → `engine.blocking_in_async`
- AC-22.a: TLS 1.3 + h2 → `version "TLSv1.3"`, cipher bắt đầu `TLS13_`, `alpn Some("h2")`
- AC-22.b: `peer_certs[0].subject` chứa `CN=localhost`, `not_after > now`
- AC-22.c: http thường → `tls == None`; verify tắt vẫn có `tls`
- AC-22.d: gzip → `wire_body` có độ dài == byte nén trên dây
- AC-22.e: biên — gzip hỏng → `http.body`
- AC-23.a: layering pass đúng ma trận; `model`/`import`/`i18n` không có `tokio`
- AC-23.b: `cargo deny check licenses bans` pass (có `CC0-1.0`, không BSL-1.0)
- AC-23.c: 10 fixture qua `curl::parse_request` ra đúng `Request` mong đợi; `curl::parse` trả `(Collection, Vec<Diagnostic>)` (AR-91)
- AC-23.d: biên — nối dòng `\` + `\r\n` và cmd `^` + xuống dòng
- AC-24.a: bindings sinh == `app/ui/src/lib/bindings.ts`
- AC-24.b: tên lệnh khớp `^[a-z]+_[a-z_]+$`, thân ≤ 20 dòng
- AC-24.c: mọi lệnh có capability `allow-<cmd>` với `_`→`-` (vd `allow-workspace-open`) trong capabilities; không quyền `fs`/`shell`; CSP đúng chuỗi D17
- AC-24.d: `workspace_open("/nope")` → `{code:"workspace.not_found", message, detail:{path}}`
- AC-24.e: `request_send` → `response://<tab>` `Started` trước rồi đúng 1 sự kiện kết thúc (`Completed` với server local)
- AC-24.f: biên — tab id chứa `/` → `engine.invalid_tab`
- AC-25.a: key lạ `x-custom: 1` trong header + body còn sau `request_edit` + `save_request`
- AC-25.b: `save_request(a)` không ghi draft của request b
- AC-25.c: biên — hoán đổi tên A⇄B + lỗi ghi bơm vào → không mất nội dung file nào
- AC-25.d: biên — chuỗi đổi tên + lỗi giữa chừng → không mất file
- AC-25.e: biên — Linux: file tay viết hoa trong vòng đổi tên → không nhân đôi (`#[cfg(target_os = "linux")]`)
- AC-26.a: mở app nguội < 1 s tới khi gõ được URL bar (`startup_ms` trong log) [manual] — cần cửa sổ + webview thật, build release
- AC-26.b: RAM rảnh 1 workspace < 150 MB [manual] — đo Activity Monitor/Task Manager trên máy thật
- AC-26.c: `app_info` trả `startup_ms` > 0 ở lần gọi đầu (test `tauri::test`)

### Luật trích (nguyên văn từ ARCHITECTURE.md — luật các AC trích ở cột Nguồn)

| ID | Luật |
|---|---|
| AR-01 | Phụ thuộc chỉ đi **xuống**: adapter → engine → infra/domain → model. Không crate nào dưới được import crate trên. Không vòng. |
| AR-02 | `sendrook-model`, `sendrook-template`, `sendrook-import` **không IO, không async, không tokio**: input → output thuần, test bằng unit test thường. |
| AR-03 | `app` và `cli` **chỉ** phụ thuộc `sendrook-engine` (+ `model` cho type). Không gọi thẳng `http`/`workspace`/`store`. |
| AR-04 | Frontend (Svelte) **không chứa nghiệp vụ**: không nội suy biến, không dựng request, không chạy script, không parse import. Chỉ sửa model và hiển thị. Cùng một collection gửi qua GUI và qua CLI phải ra cùng một wire request. |
| AR-10 | Mọi thực thể có `id` là **ULID** sinh khi tạo, không đổi khi rename/move. History, runner, tab GUI tham chiếu bằng id, không bằng đường dẫn. |
| AR-11 | `Auth::Inherit` là mặc định của Request/Folder: tìm ngược lên folder cha → collection. |
| AR-12 | Model giữ **field lạ** khi load (`#[serde(flatten)] extra`) và ghi lại nguyên vẹn → file do bản Sendrook mới hơn hoặc người dùng sửa tay không bị mất dữ liệu. |
| AR-20 | **1 request = 1 file `*.req.yaml`**, folder = thư mục + `_folder.yaml`. Thứ tự con lưu ở `order:` của file cha → kéo-thả chỉ đổi 1 file. |
| AR-21 | Tên file = slug của tên hiển thị; trùng thì thêm hậu tố `-2`. Đổi tên request = rename file (git hiểu là move). |
| AR-25 | File watcher (`notify`): file đổi từ bên ngoài (git pull, sửa tay) → reload. Tab đang có thay đổi chưa lưu → hỏi giữ bản nào, không tự đè. |
| AR-26 | Body nhị phân/file upload lưu **đường dẫn tương đối** trong workspace, không nhúng base64 vào YAML. |
| AR-33 | Kết quả luôn kèm **bản wire request thực tế đã gửi** (URL đã resolve, header cuối cùng kể cả auth/cookie/Content-Length) để debug — giống Postman Console. |
| AR-41 | Timing đo các mốc: `dns`, `connect`, `tls`, `ttfb`, `download`, `total` (đơn vị µs). Kết nối reuse → `dns/connect/tls = 0` + cờ `reused`. |
| AR-42 | Gửi header **đúng thứ tự và casing user nhập** (HTTP/1.1). Header tự động (User-Agent, Accept, Content-Length, Host) hiển thị trong editor dạng "auto", user tắt/ghi đè được. |
| AR-43 | Mặc định: verify TLS **bật**, follow redirect bật (max 10), timeout 0 = không giới hạn, tự giải nén gzip/br/deflate (body raw vẫn giữ). Tất cả ghi đè được ở workspace → collection → request. |
| AR-44 | Body response stream ra disk khi > 10 MB; GUI nhận preview (tối đa 2 MB) + đường dẫn file. Không bao giờ đẩy 50 MB qua IPC. |
| AR-50 | `engine` sở hữu một `tokio` runtime multi-thread. API công khai của engine là `async`. |
| AR-53 | Workspace in-memory là **một nguồn sự thật** trong engine (`Arc<RwLock<..>>` hoặc actor); GUI chỉ gửi lệnh sửa (command), không giữ bản riêng rồi ghi đè. |
| AR-60 | Type TypeScript **sinh tự động** từ type Rust (`specta` + `tauri-specta`). Cấm viết tay interface TS trùng với struct Rust. CI fail nếu bindings đã sinh lệch với code. |
| AR-61 | Lệnh Tauri đặt tên `<domain>_<verb>` (`workspace_open`, `request_send`, `request_cancel`, `env_select`…). Mỗi lệnh là wrapper mỏng ≤ ~20 dòng gọi engine. |
| AR-62 | Lỗi qua IPC có dạng cố định `{ code: string, message: string, detail?: object }`; `code` ổn định (vd `http.timeout`, `workspace.parse`) để UI xử lý, `message` cho người đọc. |
| AR-84 | Tauri: bật CSP chặt, chỉ expose các command đã khai (capabilities allowlist), không bật `shell`/`fs` plugin rộng cho frontend. |
| AR-86 | **File tham chiếu từ workspace phải nằm trong root**: body file, multipart file, client cert đọc từ đường dẫn trong workspace → canonicalize (giải symlink) rồi kiểm tra nằm dưới root; ngoài root → lỗi `workspace.path_outside`, trừ khi user bật cho phép trong Settings (máy cục bộ, không ghi vào workspace). |
| AR-91 | Importer chỉ là hàm thuần `parse(bytes) -> Result<(Collection, Vec<ImportWarning>)>`. Không bỏ qua im lặng: gì không map được → warning có vị trí. |
| AR-112 | License: **MIT OR Apache-2.0** cho mọi crate và app; dependency có license không tương thích (GPL/AGPL) bị chặn bằng `cargo deny` trong CI. |
| AR-120 | **Core không sinh câu chữ cho UI hiển thị nguyên văn.** Lỗi có `code()` ổn định (`<domain>.<kind>`, AR-62) + trường có cấu trúc; cảnh báo là `Diagnostic { code, args, message }` (`sendrook-model`). `message`/`Display` tiếng Anh chỉ là fallback cho CLI + log. UI dịch theo `code` + `args`. |
| AR-121 | **Một nguồn bản dịch: Project Fluent (`.ftl`)** ở `locales/<lang>/*.ftl` (vd `locales/vi/app.ftl`, `locales/en/errors.ftl`). Rust (CLI) dùng `fluent-bundle`; frontend dùng `@fluent/bundle` đọc **cùng file**. Fluent xử lý số nhiều, giống/giới, biến — không ghép chuỗi bằng tay. |
| AR-122 | Key dịch: mã lỗi/cảnh báo dùng nguyên `code` (`http-timeout` sau khi đổi `.`→`-` theo cú pháp Fluent); chuỗi UI dùng `<màn-hình>-<phần>-<ý>` (vd `sidebar-request-new`). Cấm chuỗi hiển thị viết cứng trong component Svelte/Rust (lint trong CI: không literal hiển thị ngoài file `.ftl`). |
| AR-123 | Thiếu bản dịch → rơi về `en`, rồi về `code`; không bao giờ hiện chuỗi rỗng. CI kiểm mọi key có ở `en` thì cũng có ở `vi` (báo key thiếu/thừa). |
| AR-124 | Ngôn ngữ mặc định theo locale hệ thống (`sys-locale`), đổi trong Settings, áp ngay không cần khởi động lại. CLI: theo `LANG`/`LC_ALL`, cờ `--lang`. Lựa chọn lưu ở settings người dùng (app-data), **không** lưu vào workspace (workspace dùng chung team đa ngôn ngữ). |
| AR-125 | Định dạng theo locale qua `Intl` (frontend): số, kích thước (KB/MB), thời gian, ngày giờ, thời lượng; sắp xếp/tìm kiếm tên trong sidebar dùng `Intl.Collator` (đúng thứ tự tiếng Việt có dấu) + tìm kiếm không phân biệt dấu ("dang nhap" khớp "Đăng nhập"). |
| AR-126 | Layout chịu được độ dài chữ thay đổi (tiếng Việt dài hơn tiếng Anh ~30%): không cố định chiều rộng nút/tab theo chữ, cắt chữ có tooltip; CSS dùng thuộc tính logic (`margin-inline-start`…) để sẵn sàng RTL; font mặc định hiển thị đủ dấu tiếng Việt + CJK. |
| ARCHITECTURE §4 | `.sendrook/` — LOCAL, tự thêm vào .gitignore; `local.yaml` — env đang chọn, tab mở, biến override cá nhân. |
| ARCHITECTURE §13 | Ngân sách hiệu năng (đo trong CI/benchmark, vượt = bug): Mở app nguội (macOS M1) < 1 s tới khi gõ được · RAM khi rảnh, 1 workspace < 150 MB · Load workspace 5.000 request < 500 ms · Overhead engine so với curl (localhost) < 2 ms · Response JSON 50 MB hiển thị không đơ UI (viewer ảo hoá, preview) · Binary CLI < 20 MB, tĩnh, không cần runtime. |

### Chuyển phase (mã của phase này nhưng không có AC ở đây)

| Mã | Chuyển sang | Lý do |
|----|-------------|-------|
| UC32 phần "thư mục dữ liệu" — **đổi vị trí** | M4 | M1 chỉ lưu `settings.json` + log trong app-data; đổi vị trí có nghĩa khi `sendrook-store` (history SQLite) tồn tại. M1 hiện đường dẫn + mở trong Finder/Explorer (AC-20). NEEDS-CONFIRM (auto-decided) — trình user ở gate |
| AR-41 cờ `reused` | sau M1 (khi có connection pool) | Chưa có pool; UI thác nước xử lý chặng = 0 (AC-11.f) |
| AR-85 (setting history) | M4 | History chưa có |

## Decisions

- D1: Crate Tauri ở `app/src-tauri`, package **`sendrook-app`** (bin `sendrook-app`, productName `Sendrook`), thành viên workspace gốc (`members = ["crates/*", "app/src-tauri"]`), không áp `[lints] workspace = true` (adapter: được dùng `anyhow`, AR-70) — một `Cargo.lock` (AR-05). (auto-decided via task discuss)
- D2: Frontend `app/ui`: **Vite 8 SPA + Svelte 5 (runes) + TypeScript 6**, pnpm, không SvelteKit; Tauri CLI = devDependency npm `@tauri-apps/cli` trong `app/ui` (không cài global); `tauri.conf.json`: `build.devUrl=http://localhost:5173`, `frontendDist=../ui/dist`, `beforeDevCommand="pnpm -C ../ui dev"`, `beforeBuildCommand="pnpm -C ../ui build"`; T1 chứng minh `pnpm -C app/ui tauri info` tìm thấy app (không được thì script đặt `TAURI_APP_PATH=../src-tauri`). (auto-decided via task discuss)
- D3: Crate mới **`sendrook-import`** (thuần, deps: model; module `curl` + `format`) và **`sendrook-i18n`** (thuần, deps: model, fluent-bundle, fluent-syntax, unic-langid; nhúng `locales/**` qua danh sách sinh bởi `build.rs`); engine re-export `pub use sendrook_i18n as i18n` để adapter chỉ phụ thuộc engine (AR-03). Ma trận layering ở AC-23. (auto-decided via task discuss)
- D4: Locale: `locales/<lang>/<area>.ftl` ở gốc repo, một file mỗi vùng: `app, sidebar, workspace, tabs, shortcuts, editor, body, viewer, sent, settings, menu, errors, cli`; key có tiền tố vùng; mỗi cặp `{en,vi}/<area>.ftl` đúng 1 task sở hữu. Fluent tắt bidi isolation (`set_use_isolating(false)` / `useIsolating:false`). (auto-decided via task discuss)
- D5: CodeMirror 6 (`codemirror` + `@codemirror/{state,view,language,commands,search,lint,autocomplete,lang-json,lang-xml,lang-html,lang-javascript}`), một factory `app/ui/src/lib/cm/` dùng cho body editor và viewer response nhỏ. (auto-decided via task discuss)
- D6: Viewer (AR-44): body không bao giờ qua IPC nguyên khối. ≤ `display_limit_bytes` (mặc định 2 MiB) → lấy text 1 lần vào CM6 read-only; lớn hơn → `VirtualLines.svelte` phân trang `response_text(tab, mode, start, count)` từ chỉ mục dòng của engine, tìm bằng `response_search`; Hex = `VirtualLines` trên `response_bytes` (≤ 1 MiB/lần). Cây JSON: component riêng trên `lossless-json` (số giữ dạng chuỗi), dòng phẳng + ảo hoá, chỉ khi body ≤ giới hạn. (auto-decided via task discuss)
- D7: Ảo hoá bằng `VirtualList.svelte` tự viết (~60 dòng, chiều cao dòng cố định) cho sidebar/dòng/hex/cây JSON; `SplitPane.svelte` tự viết; không `@tanstack/svelte-virtual`, không `paneforge`. (auto-decided via task discuss)
- D8: Plugin Tauri: chỉ `tauri-plugin-dialog` (mở thư mục / chọn file / lưu file); reveal bằng Rust `tauri_plugin_opener::reveal_item_in_dir` trong lệnh `item_reveal`/`app_reveal_data_dir` (frontend không có quyền opener); clipboard = `navigator.clipboard.writeText`. **Bỏ `tauri-plugin-clipboard-manager`** vì kéo theo license BSL-1.0 (`clipboard-win`, `error-code`) bị `cargo deny` chặn. (auto-decided via task discuss)
- D9: Menu app dựng trong Rust (`app/src-tauri/src/menu.rs`): submenu Edit gồm item định sẵn (OS tự dịch), tiêu đề View/Help từ `locales/*/menu.ftl` qua `sendrook_engine::i18n`; **không** có "Close Window" định sẵn để Cmd/Ctrl+W tới webview; dựng lại khi đổi ngôn ngữ. (auto-decided via task discuss)
- D10: Chỗ đặt logic (AR-03/04/53): mọi thứ đổi *cái được gửi* hoặc *cái trên đĩa* ở Rust; frontend sửa qua lệnh + hiển thị. Đồng bộ URL ⇄ params ⇄ path params: `sendrook_model::url` + `Request::apply` (`Request.url` lưu **không có query**, params giữ giá trị **đã decode**; parse decode `%XX` (sai giữ nguyên), `+` giữ nguyên; compose chỉ encode `%`, `&`, `#`, dấu cách và `=` trong key; param tắt giữ nhưng không hiện trong URL). Path param: segment khớp `^:[A-Za-z0-9_]+$` (không bao giờ `host:8080`), field mới `Request.path_params: Vec<KeyValue>` (bỏ qua khi rỗng, `format_version` vẫn 1), giữ giá trị theo tên khi sửa URL, thay ở resolve (percent-encode). cURL: `sendrook_import::curl` (export từ request **đã resolve**). Pretty JSON/XML: `sendrook_import::format` dựa token (giữ số lớn, thứ tự key, key trùng). Bulk: `sendrook_model::bulk` (định dạng Postman `key: value`, `//` = tắt). Header tự động: `sendrook_http::auto_headers`. Lọc không dấu + sắp xếp: frontend `fold()` (`NFD` + bỏ `\p{M}` + `đ→d`/`Đ→D` + lowercase) + `Intl.Collator` (AR-125). Giải thích setting: `sendrook_model::explain`. Undo xoá: stack trong engine (≤ 20, xoá khi đổi workspace). Draft: `drafts: HashMap<Id, Request>` trong engine; `save_request` chỉ commit draft đó; frontend không bao giờ gửi cả `Request` về (giữ `extra`, AR-12). Tên bản sao/request mới: frontend truyền tên đã dịch (AR-120). Cookie: `sendrook_model::cookie::parse_set_cookie`. Tab/layout/theme/phím tắt: store frontend; tab + env lưu `.sendrook/local.yaml` qua engine; layout/theme/font/zoom/ngôn ngữ lưu settings người dùng. Dịch lỗi: frontend `t(code.replaceAll('.', '-'), detail)`, CLI qua `sendrook_engine::i18n`. (auto-decided via task discuss)
- D11: **Hợp đồng type model** (feature `specta` → `#[cfg_attr(feature = "specta", derive(specta::Type))]` trên mọi type IPC; `Id` = string qua feature `ulid`; `u64`/`i64` export `BigIntExportBehavior::Number`):
  ```rust
  pub struct TlsInfo { pub version: String, pub cipher: String, pub alpn: Option<String>, pub peer_certs: Vec<CertInfo> }
  pub struct CertInfo { pub subject: String, pub issuer: String, pub not_before: i64, pub not_after: i64, pub serial_hex: String, pub sans: Vec<String>, pub sha256_hex: String }
  // Response thêm: pub tls: Option<TlsInfo>, pub wire_body: Option<ResponseBody>   (byte nén khi encoding = Some, AR-43)
  // KeyValue thêm: #[serde(default, skip_serializing_if = "Option::is_none")] pub description: Option<String>
  // Request thêm:  #[serde(default, skip_serializing_if = "Vec::is_empty")] pub path_params: Vec<KeyValue>
  pub enum RequestEdit { Name(String), Method(String), Url(String), Params(Vec<KeyValue>), PathParams(Vec<KeyValue>), Headers(Vec<KeyValue>), DisabledAutoHeaders(Vec<String>), Body(Body), Settings(RequestSettings) }
  impl Request { pub fn apply(&mut self, edit: RequestEdit) }
  pub mod url { pub fn split_url(input: &str) -> (String, Vec<KeyValue>); pub fn compose_url(base: &str, params: &[KeyValue]) -> String; pub fn path_params(url: &str) -> Vec<String> }
  pub mod bulk { pub fn to_text(rows: &[KeyValue]) -> String; pub fn from_text(text: &str) -> Vec<KeyValue> }
  pub enum SettingsLevel { Default, User, Workspace, Collection(Id), Folder(Id), Request(Id) }
  pub struct SettingsExplain { pub effective: EffectiveSettings, pub sources: SettingsSources /* 1 SettingsLevel mỗi field */, pub levels: Vec<(SettingsLevel, String, RequestSettings)> }
  pub fn explain(layers: &[(SettingsLevel, String, RequestSettings)]) -> SettingsExplain
  pub enum SettingsTarget { Workspace, Item(Id) }   pub enum ParentRef { Workspace, Collection(Id), Folder(Id) }   pub enum NewItem { Collection, Folder, Request }
  pub struct TreeNode { pub id: Id, pub kind: NodeKind /* Collection|Folder|Request */, pub name: String, pub method: Option<String>, pub url: Option<String>, pub children: Vec<TreeNode> }
  pub struct WorkspaceTree { pub root: String, pub name: String, pub read_only: bool, pub nodes: Vec<TreeNode> }
  pub struct WorkspaceSnapshot { pub tree: WorkspaceTree, pub warnings: Vec<Diagnostic> }
  pub struct RequestDraft { pub request: Request, pub dirty: bool, pub conflict: Option<ConflictKind> }
  pub enum ConflictKind { ChangedOnDisk, DeletedOnDisk }   pub enum ConflictChoice { KeepMine, TakeDisk }
  pub struct DeleteReceipt { pub undo: UndoId /* u32 */, pub tree: WorkspaceTree }
  pub enum WorkspaceTemplate { Empty, Demo }
  pub struct AutoHeader { pub name: String, pub value: Option<String>, pub disabled: bool, pub overridden: bool /* D30 */ }
  pub struct UserSettings { pub language: Option<String>, pub theme: Theme /* System|Light|Dark */, pub editor_font: Option<String>, pub editor_font_size: u16 /* 13 */, pub ui_zoom_pct: u16 /* 100 */, pub layout: LayoutPrefs, pub defaults: RequestSettings, pub ca_cert_path: Option<String>, pub display_limit_bytes: u64 /* 2 MiB */, pub allow_outside_workspace: bool /* false */, pub recent_workspaces: Vec<String> /* ≤ 10 */, #[serde(flatten)] pub extra: Extra }
  impl UserSettings { pub fn push_recent(&mut self, path: &str) }
  pub struct LayoutPrefs { pub orientation: Orientation /* Vertical|Horizontal */, pub sidebar_visible: bool, pub sidebar_px: u32, pub split_ratio: f32 }
  pub struct LocalState { pub open_tabs: Vec<TabState>, pub active_tab: Option<Id>, pub active_env: Option<Id>, #[serde(flatten)] pub extra: Extra }
  pub struct TabState { pub id: Id, pub pinned: bool }
  pub struct ResponseView { pub status: u16, pub reason: String, pub version: HttpVersion, pub url: String, pub headers: Vec<(String, String)>, pub cookies: Vec<CookieInfo>, pub size: Size, pub timing: Timing, pub redirects: Vec<Redirect>, pub tls: Option<TlsInfo>, pub sent: SentRequest, pub encoding: Option<String>, pub body: BodyInfo, pub warnings: Vec<Diagnostic> }
  pub struct BodyInfo { pub len: u64, pub mime: Option<String>, pub is_text: bool, pub wire_len: Option<u64> }
  pub enum ResponseEvent { Started, Completed(ResponseView), Cancelled, Failed(ErrorInfo) }
  pub struct ErrorInfo { pub code: String, pub message: String, pub detail: BTreeMap<String, String> }
  pub enum TextMode { Raw, Pretty }   pub struct TextPage { pub start: u64, pub lines: Vec<String>, pub total_lines: u64 }
  pub struct SearchQuery { pub mode: TextMode, pub pattern: String, pub regex: bool, pub case_sensitive: bool }   pub struct SearchHit { pub line: u64, pub start: u32, pub end: u32 }
  pub struct WorkspaceEvent { pub tree: WorkspaceTree, pub changed: Vec<Id>, pub removed: Vec<Id>, pub conflicts: Vec<(Id, ConflictKind)> }
  pub mod cookie { pub struct CookieInfo { name, value, domain: Option<String>, path: Option<String>, expires: Option<String>, max_age: Option<i64>, secure: bool, http_only: bool, same_site: Option<String> } pub fn parse_set_cookie(v: &str) -> Option<CookieInfo> }
  ```
  (auto-decided via task discuss)
- D12: **Hợp đồng API engine** (mọi việc FS chạy `spawn_blocking` trên runtime của engine; mutation tuần tự qua một `tokio::sync::Mutex<Session>`; wrapper `*_blocking` chỉ chỗ CLI cần):
  ```rust
  pub async fn open_workspace(&self, dir: &Path) -> Result<WorkspaceSnapshot, EngineError>;   // khởi động watcher
  pub async fn create_workspace(&self, dir: &Path, name: &str, template: WorkspaceTemplate) -> Result<WorkspaceSnapshot, EngineError>;
  pub fn create_workspace_blocking(&self, dir: &Path, name: &str) -> Result<WorkspaceSnapshot, EngineError>;
  pub fn open_request_file(&self, path: &Path) -> Result<Id, EngineError>;
  pub async fn tree(&self) -> Result<WorkspaceTree, EngineError>;
  pub async fn create_item(&self, parent: ParentRef, kind: NewItem, name: &str, index: Option<usize>) -> Result<(Id, WorkspaceTree), EngineError>;
  pub async fn rename_item(&self, id: Id, name: &str) -> Result<WorkspaceTree, EngineError>;
  pub async fn delete_items(&self, ids: &[Id]) -> Result<DeleteReceipt, EngineError>;
  pub async fn restore_deleted(&self, undo: UndoId) -> Result<WorkspaceTree, EngineError>;
  pub async fn duplicate_item(&self, id: Id, name: &str) -> Result<(Id, WorkspaceTree), EngineError>;
  pub async fn move_items(&self, ids: &[Id], parent: ParentRef, index: usize) -> Result<WorkspaceTree, EngineError>;
  pub async fn set_settings(&self, target: SettingsTarget, s: RequestSettings) -> Result<SettingsExplain, EngineError>;
  pub async fn settings_explain(&self, target: SettingsTarget) -> Result<SettingsExplain, EngineError>;   // request dùng draft
  pub fn item_file(&self, id: Id) -> Result<PathBuf, EngineError>;   // tuyệt đối
  pub async fn request(&self, id: Id) -> Result<RequestDraft, EngineError>;
  pub async fn edit_request(&self, id: Id, edit: RequestEdit) -> Result<RequestDraft, EngineError>;
  pub async fn save_request(&self, id: Id) -> Result<RequestDraft, EngineError>;
  pub async fn discard_draft(&self, id: Id) -> Result<RequestDraft, EngineError>;
  pub async fn resolve_conflict(&self, id: Id, choice: ConflictChoice) -> Result<RequestDraft, EngineError>;
  pub async fn dirty_requests(&self) -> Vec<Id>;
  pub fn bulk_to_text(rows: &[KeyValue]) -> String;   pub fn bulk_from_text(t: &str) -> Vec<KeyValue>;
  pub async fn format_body(&self, lang: RawLang, text: String) -> Result<String, EngineError>;
  pub async fn local_state(&self) -> Result<LocalState, EngineError>;   pub async fn set_local_state(&self, s: LocalState) -> Result<(), EngineError>;
  pub fn load_user_settings(path: &Path) -> Result<UserSettings, EngineError>;   // thiếu → mặc định; hỏng → engine.settings_parse
  pub fn save_user_settings(path: &Path, s: &UserSettings) -> Result<(), EngineError>;   // atomic
  pub fn set_user_settings(&self, s: UserSettings);   pub fn user_settings(&self) -> UserSettings;
  pub async fn execute(&self, id: Id, cancel: CancellationToken) -> Result<ExecutionResult, EngineError>;
  pub async fn send_for_tab(&self, tab: &str, id: Id, cancel: CancellationToken) -> Result<Option<ResponseView>, EngineError>;   // None = huỷ
  pub async fn auto_headers(&self, id: Id) -> Result<Vec<AutoHeader>, EngineError>;
  pub async fn import_curl(&self, id: Id, text: &str) -> Result<(RequestDraft, Vec<Diagnostic>), EngineError>;   // giữ id + tên
  pub async fn export_curl(&self, id: Id) -> Result<String, EngineError>;
  pub async fn response_text(&self, tab: &str, mode: TextMode, start: u64, count: u32) -> Result<TextPage, EngineError>;
  pub async fn response_bytes(&self, tab: &str, offset: u64, len: u32) -> Result<Vec<u8>, EngineError>;   // len ≤ 1 MiB
  pub async fn response_search(&self, tab: &str, q: SearchQuery) -> Result<Vec<SearchHit>, EngineError>;   // ≤ 10 000 hit
  pub async fn save_response_body(&self, tab: &str, dest: &Path) -> Result<u64, EngineError>;
  pub fn close_response(&self, tab: &str);   // xoá file spill; cũng khi Drop
  pub fn subscribe(&self) -> tokio::sync::broadcast::Receiver<WorkspaceEvent>;
  impl EngineError { pub fn code(&self) -> &'static str; pub fn args(&self) -> BTreeMap<String, String> }
  pub const ERROR_CODES: &[&str];
  pub const WARNING_CODES: &[&str];   // D34
  pub async fn workspace_relative_path(&self, abs: &Path) -> Result<String, EngineError>;   // D31
  ```
  Mã lỗi mới: `workspace.path_outside{path}`, `workspace.read_only`, `engine.invalid_move`, `engine.undo_expired`, `engine.no_response`, `engine.bad_regex{reason}`, `engine.settings_parse{path,line,column}`, `engine.invalid_tab{tab}`, `format.json_invalid{line,column}`, `format.xml_invalid{line,column}`, `import.curl_not_curl`, `import.curl_syntax{position}`, `import.curl_missing_url`; warning `import.curl_unsupported_option{option}`, `request.path_param_empty{name}`. (auto-decided via task discuss; `engine.invalid_tab` đưa vào `ERROR_CODES` để test i18n phủ — writer)
- D13: Pipeline gửi (một đường, AR-30): `resolve(id)` = draft-hoặc-bản-đã-lưu → lớp `User.defaults < Workspace < Collection < Folder… < Request` → `effective()` → thay path params (percent-encode) → **AR-86** cho body binary, file multipart, client cert đến từ lớp workspace: `p = if abs {p} else {root.join(p)}` → `canonicalize` (thiếu file → `http.read_file` như cũ) → phải `starts_with(canonical root)` trừ khi `user.allow_outside_workspace`; ngược lại `workspace.path_outside{path}`. Client cert ở lớp **User** là của máy → không kiểm. `SendOptions { dns_servers: None, extra_roots: ca_cert_path.into_iter().collect() }`. (auto-decided via task discuss)
- D14: API các crate khác — `sendrook-http`: `SendOptions.extra_roots: Vec<PathBuf>` (bundle PEM thêm vào root của platform verifier; file lỗi → `http.read_file`, PEM lỗi → `http.tls`); thu TLS sau handshake qua `ClientConnection::{protocol_version, negotiated_cipher_suite, alpn_protocol, peer_certificates}` + `x509-parser` (cả khi verify tắt); `Response.wire_body` khi đã giải nén `Content-Encoding` (spill như body); `pub fn auto_headers(&ResolvedRequest) -> Vec<AutoHeader>` (D30); `HttpError::args()`. `sendrook-workspace`: `pub fn watch(root: &Path) -> Result<(WatchHandle, std::sync::mpsc::Receiver<Vec<PathBuf>>), WorkspaceError>` (notify-debouncer-full 200 ms, bỏ `.sendrook/` và file tạm `.tmp*`); `read_local(root) -> Result<LocalState, WorkspaceError>` / `write_local(root, &LocalState)` (`.sendrook/local.yaml`, YAML deterministic); `pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), WorkspaceError>`; `WorkspaceError::args()`; sửa P3 #1/#2/#6. `sendrook-import` (D33): `curl::parse(&str) -> Result<(Collection, Vec<Diagnostic>), ImportError>` (AR-91, M4 dùng lại) + `curl::parse_request(&str) -> Result<(Request, Vec<Diagnostic>), ImportError>` (M1 dùng); `curl::export(&ResolvedRequest) -> String` (POSIX single-quote, `'\''`); `format::{pretty_json, pretty_xml}(&str) -> Result<String, FormatError>`; cờ M1: `-X/--request -H/--header -d/--data/--data-raw/--data-binary/--data-ascii/--data-urlencode -F/--form -u/--user (→ header Basic) -b/--cookie -A -e -L -k/--insecure --compressed -I/--head -G/--get --url -x/--proxy -m/--max-time --cert --key -s -v`; tokenizer: `'…'`, `"…"`, `$'…'`, `\`-xuống dòng, cmd `^`-xuống dòng. `sendrook-i18n`: `pub fn available() -> Vec<&'static str>`; `pub fn negotiate(requested: &[&str]) -> &'static str` (`vi-VN`→`vi`, lạ → `en`); `pub struct Translator; impl Translator { pub fn new(lang: &str) -> Self; pub fn message(&self, id: &str, args: &BTreeMap<String, String>) -> String /* lang → en → id, không rỗng */; pub fn error(&self, code: &str, args: &BTreeMap<String, String>) -> String /* '.'→'-' */ }`. (auto-decided via task discuss; import sửa theo plan-review round 1 — D33)
- D15: Watcher dùng **`notify` 8.2 + `notify-debouncer-full` 0.7** (AR-25 nêu `notify`); `deny.toml` **thêm `CC0-1.0`** vào allowlist (license của `notify`) — thay đổi duy nhất của `deny.toml`. Tự ghi của app bị lọc bằng so node nạp lại với node trong bộ nhớ (bằng nhau → không event), không dùng cửa sổ thời gian. (auto-decided via task discuss)
- D16: Settings người dùng ở **`<app_data_dir>/settings.json`** (Tauri `path().app_data_dir()`), JSON (file máy, không cho git), ghi atomic; ngôn ngữ/theme/layout/defaults ở đây, không bao giờ trong workspace (AR-124); app nạp lúc khởi động → `engine.set_user_settings`; lệnh `settings_set` lưu + áp (+ dựng lại menu khi đổi ngôn ngữ). Workspace gần đây trong `UserSettings.recent_workspaces` (app cập nhật khi open/create). Thư mục dữ liệu (UC32): Settings hiện đường dẫn app-data + nút mở; đổi vị trí → M4 (thu hẹp phạm vi — NEEDS-CONFIRM ở gate). (auto-decided via task discuss)
- D17: Lệnh Tauri (AR-61, mỗi lệnh ≤ ~20 dòng): `workspace_open, workspace_create, workspace_tree, workspace_recent, workspace_local_get, workspace_local_set, workspace_dirty, workspace_relative_path, item_create, item_rename, item_delete, item_restore, item_duplicate, item_move, item_path, item_reveal, settings_explain, settings_set_level, request_get, request_edit, request_save, request_discard, request_resolve_conflict, request_auto_headers, request_bulk_to_text, request_bulk_from_text, request_format_body, request_import_curl, request_export_curl, request_send, request_cancel, response_text, response_bytes, response_search, response_save, response_close, settings_get, settings_set, app_info, app_reveal_data_dir`. `workspace_relative_path(path: String) -> String` (D31). `request_send(tab_id: String, id: Id) -> Result<(), ErrorInfo>` đăng ký `CancellationToken` ở `AppState.inflight[tab_id]`, spawn `send_for_tab`, phát **`response://<tab_id>`** với `ResponseEvent` (`Started` ngay, rồi `Completed|Cancelled|Failed`); `tab_id` = ULID request hoặc `[A-Za-z0-9_-]+`. `request_cancel(tab_id) -> bool`. Event `workspace://changed` payload `WorkspaceEvent`. Mọi lệnh trả `Result<T, ErrorInfo>` (`detail` = `EngineError::args()`). AR-84: `tauri_build::Attributes::new().app_manifest(AppManifest::new().commands(&[..]))`; `capabilities/default.json` gồm đúng một `allow-<cmd>` mỗi lệnh với `_`→`-` (vd `workspace_open` → `allow-workspace-open`, D32) + tập con `core:default` + `core:event:default` + `dialog:allow-open` + `dialog:allow-save`; CSP: `default-src 'self'; img-src 'self' blob: data:; media-src 'self' blob:; frame-src 'self' blob:; object-src 'none'; style-src 'self' 'unsafe-inline'; connect-src ipc: http://ipc.localhost; script-src 'self'`. `app_info() -> AppInfo { version, system_locale, settings_path, data_dir, startup_ms }`. (auto-decided via task discuss; `app_reveal_data_dir` + `startup_ms` thêm để phủ UC32 "mở thư mục dữ liệu" và AC-26 — writer; `workspace_relative_path` + id capability — plan-review round 1)
- D18: Chiến lược test (bằng chứng tự động cho phase GUI): Rust thuần `cargo test -p` + `proptest`; http dùng server local + rcgen (AR-101); workspace dùng tempdir + bơm lỗi (`#[cfg(test)]` hook hoặc quyền thư mục); engine `#[tokio::test]` + server local; adapter `tauri::test::{mock_builder, mock_context, noop_assets, get_ipc_response}` (dev-dep `tauri` feature `test`); drift bindings: `app/src-tauri/tests/bindings.rs` export bằng `specta_typescript::Typescript::default().bigint(Number)` so `assert_eq!` với `app/ui/src/lib/bindings.ts`, sinh lại bằng `UPDATE_BINDINGS=1 cargo test -p sendrook-app --test bindings`; frontend `vitest` + `jsdom` + `@testing-library/svelte` (+ `svelteTesting()`, `resolve.conditions: ['browser']`) + `mockIPC` qua helper có type `src/test/ipc-mock.ts`; parity i18n `crates/i18n/tests/parity.rs`; chuỗi viết cứng: vitest `src/lib/i18n/no-hardcoded.test.ts` (`svelte/compiler parse()`) + `crates/cli/tests/no_hardcoded.rs`; perf `--release`; `[manual]` chỉ cho cửa sổ thật (khởi động nguội, RAM, dialog native, theme OS, Finder, preview PDF/media, kéo-thả thật, menu thật, IME). (auto-decided via task discuss)
- D19: **T1 sở hữu mọi manifest + lockfile** (`Cargo.toml` gốc + mọi `Cargo.toml` crate, `Cargo.lock`, `app/ui/package.json`, `app/ui/pnpm-lock.yaml`, `deny.toml`, `.github/workflows/ci.yml`, `crates/engine/tests/layering.rs`, `tauri.conf.json`, các file `locales/<lang>/<area>.ftl` rỗng, `vite.config.ts`, `vitest.acceptance.config.ts`, `app/ui/tsconfig.json`). Sau T1 không ai sửa; thiếu dependency → báo orchestrator. `app/ui/src/lib/bindings.ts` chỉ T3 sinh (bề mặt IPC đóng băng ở T2/T3); `locales/{en,vi}/menu.ftl` thuộc T6 (D35). (auto-decided via task discuss)
- D20: Stub: T2 dựng đủ bề mặt công khai model/engine/import; thân chưa làm trả `Err(EngineError::Unimplemented)` (variant tạm, code `engine.unimplemented`, không nằm trong `ERROR_CODES`) hoặc `Default`; task sở hữu thay thế; gate cuối phase grep không còn `Unimplemented`. Pipeline `execute` M0 giữ chạy được ngay sau T2 (dời vào `send.rs`). (auto-decided via task discuss)
- D21: `specta =2.0.0-rc.28` (features `derive,ulid,serde_json`), `tauri-specta =2.0.0-rc.29`, `specta-typescript =0.0.15` **pin chính xác** (bản release candidate duy nhất cho Tauri 2; nâng = task riêng). Nếu specta không xuất được `#[serde(flatten)] Extra` → giữ sửa dạng op (`RequestEdit`) để `extra` không bao giờ đi qua TS. (auto-decided via task discuss)
- D22: **TypeScript pin `6.0.x`** (`6.0.3`), không 7.x: `svelte-check 4.7` chỉ nhận peer `^5 || ^6`. (auto-decided via task discuss)
- D23: Ngân sách perf trong test đọc **`SENDROOK_PERF_BUDGET_MS`** (ghi đè 500 ms load / 3000 ms trang đầu) để runner CI chậm không fail giả; ngân sách thật đo trên máy dev M-series, ghi vào M1-VERIFICATION. (auto-decided via task discuss)
- D24: Thêm `app/src-tauri` vào workspace → `cargo clippy/test --workspace` biên dịch Tauri; CI Linux thêm bước apt `libwebkit2gtk-4.1-dev libsoup-3.0-dev libjavascriptcoregtk-4.1-dev librsvg2-dev`; Windows có sẵn WebView2. Chấp nhận thời gian build tăng. (auto-decided via task discuss)
- D25: Bộ nghiệm thu (T0) nằm **tại chỗ, tách khỏi test của task**: Rust ở `crates/engine/tests/acceptance_m1/` (model, import, i18n, http, workspace, engine — dùng được dependency thường của engine), `crates/cli/tests/acceptance_m1/` (CLI), `app/src-tauri/tests/acceptance_m1/` (IPC), mỗi nơi là target `[[test]] name = "acceptance_m1"` với `required-features = ["acceptance"]` (T1 khai) nên `cargo test/clippy -p <crate>` của task khác không biên dịch nó; frontend ở `app/ui/tests/acceptance/` chỉ chạy bằng `pnpm -C app/ui test:acceptance` (config riêng `vitest.acceptance.config.ts`, tsconfig riêng D35; `vitest.config` mặc định chỉ `src/**/*.test.ts`). Bỏ phương án discuss "chép file T0 làm red test của task": mỗi task có file red riêng trong `[file:]` của nó. Verify của task Rust luôn gọi target cụ thể (`--test <name>`). (auto-decided, writer — thay D-e của discuss theo chỉ đạo main)
- D26: Giữ **một phase** (không tách): 13 UC dùng chung 1 task hợp đồng (T2/T3) và 1 shell (T13); tách sẽ nhân đôi churn hợp đồng hoặc ship GUI thiếu i18n/settings mà AR-120…127 và AR-86 đòi từ màn hình đầu. Kích thước quản bằng độ rộng. (auto-decided via task discuss)
- D27: Verify theo task chỉ đụng phần của task vì nhiều task chạy song song trên cùng crate/project: task engine dùng `rustfmt --check <file>` + `cargo clippy/test -p sendrook-engine --test <tên test của task>` (không `--lib`, D29); task UI T14–T20 dùng `pnpm -C app/ui test <thư mục>` (vitest filter, không `--`, D35); `pnpm -C app/ui check` + `no-hardcoded` chạy ở T13 (trước khi task vùng bắt đầu) và ở gate AR-100 cuối phase; `[verify:]` của TZ chỉ chạy bộ nghiệm thu. (auto-decided, writer — theo M0 D12; sửa plan-review round 1)
- D28: **Tách T3 cũ thành 2 task** (plan-review round 1 gọi là T3a/T3b; trong PLAN đặt id **T3** và **T21** vì `phase_gate.py` chỉ nhận id `T\d+`): T3 (vai T3a, sau T2) = mọi lệnh D17 + `AppState` + `ErrorInfo` + event wiring + `AppManifest` + capabilities + `bindings.ts` + test drift/hợp đồng (`tests/bindings.rs`, `tests/contract.rs`: tên lệnh, capability, CSP, shape lỗi, `engine.invalid_tab`) — mở khoá T13 sớm; T21 (vai T3b, sau T3, T4, T6, T9, T10, T11) = hành vi IPC cần engine thật (`tests/ipc.rs`: `request_send` → `Started`/`Completed`, `settings_set` round-trip, `recent_workspaces`, menu i18n, `startup_ms`), sở hữu `app/src-tauri/src/{menu.rs,startup.rs}` (T3 tạo stub). (auto-decided)
- D29: **Khung engine đóng băng ở T2** (plan-review round 1): T2 tạo `crates/engine/src/lib.rs` + `error.rs` (chỉ T2 sửa) và mọi module với type tối thiểu + `impl Engine` stub; field đặt type của module sở hữu: `pub struct Engine { session: tokio::sync::Mutex<Session>, user: std::sync::RwLock<UserSettings> /* settings.rs, T9 */, responses: response::ResponseStore /* T11 */, events: tokio::sync::broadcast::Sender<WorkspaceEvent> /* watch.rs, T12 */ }`; `pub(crate) struct Session { root: PathBuf, workspace: Workspace, index: FileIndex, read_only: bool, drafts: drafts::Drafts /* T9 */, undo: undo::UndoStack /* T9 */, watcher: Option<watch::WatchHandle> /* T12 */ }`; module → owner: `ops.rs`, `drafts.rs`, `undo.rs`, `settings.rs` → T9; `send.rs` (resolve, AR-86, `workspace_relative_path`) → T10; `response.rs` → T11; `watch.rs` (`watch::start(&Engine, &Path) -> Option<WatchHandle>` gọi từ `open_workspace`) → T12. Task sau chỉ sửa file module của mình, không bao giờ sửa `lib.rs`/`error.rs`; mọi variant `EngineError` + `ERROR_CODES` + `WARNING_CODES` do T2 khai. Verify engine dùng `--test <tên>`, không `--lib`. (auto-decided)
- D30: `AutoHeader.overridden: bool` — header user cùng tên (không phân biệt hoa thường) không xoá dòng tự động: `auto_headers` vẫn trả dòng đó với `overridden: true`, `value` = giá trị tự động; trên dây dùng giá trị user (1 dòng). UI hiện gạch/mờ `data-overridden`. (auto-decided, plan-review round 1)
- D31: `Engine::workspace_relative_path(abs) -> Result<String, EngineError>` + lệnh `workspace_relative_path`: canonicalize cả root và `abs`; trong root → đường dẫn tương đối dùng `/`; ngoài root → `workspace.path_outside{path}` trừ khi `allow_outside_workspace` (→ trả `abs` tuyệt đối). Frontend (T17) không tự tính đường dẫn. Cài ở `send.rs` (T10) dùng chung helper AR-86. (auto-decided, plan-review round 1)
- D32: Id capability theo quy ước Tauri: `allow-<cmd>` với `_`→`-` (`workspace_open` → `allow-workspace-open`); test hợp đồng T3 so tập id == tập lệnh đã đổi tên. (auto-decided, plan-review round 1)
- D33: Căn theo AR-91 + ROADMAP M4: `sendrook_import::curl::parse(&str) -> Result<(Collection, Vec<Diagnostic>), ImportError>` (collection 1 request, M4 dùng lại không đổi chữ ký) + helper `parse_request(&str) -> Result<(Request, Vec<Diagnostic>), ImportError>` cho M1 (`import_curl`); bỏ `ParsedCurl`. (auto-decided, plan-review round 1)
- D34: `pub const WARNING_CODES: &[&str]` trong `sendrook-engine` (T2): mọi mã `Diagnostic` warning của model/workspace/import/engine (M0: `workspace.order_missing_file`, `workspace.duplicate_id`, …; M1: `import.curl_unsupported_option`, `request.path_param_empty`); T6 thêm key `.ftl` (`.`→`-`) cho mọi mã ở `en` + `vi` (`errors.ftl`), test `i18n_codes` phủ cả hai danh sách (AC-18.f). (auto-decided, plan-review round 1)
- D35: (a) `app/ui/tsconfig.json` (T1) `exclude: ["tests/acceptance"]`; bộ nghiệm thu có `app/ui/tests/acceptance/tsconfig.json` riêng (T0 tạo, trong thư mục T0); `vitest.acceptance.config.ts` (T1) đặt `typecheck.tsconfig` trỏ file đó → `pnpm -C app/ui check` của task không quét test nghiệm thu dở. (b) `locales/{en,vi}/menu.ftl` thuộc T6 (T21 chỉ dùng key), cạnh T6 → T13. (c) Lọc vitest: `pnpm -C app/ui test <dir…>` (không `--`); T1 dùng `pnpm -C app/ui test --passWithNoTests`. (auto-decided, plan-review round 1)
- D36: Điểm vào cho test adapter: lib `sendrook_app` export `pub fn build_app<R: tauri::Runtime>(builder: tauri::Builder<R>, data_dir: std::path::PathBuf) -> tauri::Builder<R>` — đăng ký mọi lệnh D17 + `AppState` (settings ở `<data_dir>/settings.json`) + menu + forward event; `run()` gọi nó với `app_data_dir`; test đọc menu qua `app.menu()`. T3 cài, T21 bổ sung menu/startup trong cùng hàm. (auto-decided via TesterT0 question, go)
- D37: Spec `engine_red` của mỗi task red chỉ gồm các mệnh đề task đó gánh (AC dùng chung nhiều task — vd AC-23.a/.b của T1, .c/.d của T5); mệnh đề chỉ kiểm được bằng lệnh `[verify:]` (cargo deny, perf, no_hardcoded…) ghi nhãn manual-qua-verify; AC-12.h, AC-20.f chỉ do bộ nghiệm thu T0 phủ (code ở T13). Bảng gán: `M1-clause-map.json`; args `engine_plan` đã nạp: `M1-engine-plan.json` (cùng thư mục). (auto-decided via ClauseMap task, go)
- D38: Làm rõ D12: `Engine::load_user_settings(path)`, `Engine::save_user_settings(path, &s)`, `Engine::bulk_to_text(..)`, `Engine::bulk_from_text(..)` là associated fn (không `&self`); `Engine::new() -> Result<Engine, EngineError>` giữ như M0; `sendrook_model` re-export item ở gốc, riêng `url`, `bulk`, `cookie` là module, `sendrook_model::explain(..)` là hàm gốc. (auto-decided via TesterT0 question, go)
- D39: Lib `sendrook_app` export `pub fn specta_builder<R: tauri::Runtime>() -> tauri_specta::Builder<R>` mang mọi lệnh D17 + type payload + bigint→number (`specta-typescript 0.0.15` không có `.bigint()` như D18 tả — cài đặt nằm ở builder); `tests/bindings.rs` export bằng `Typescript::default()` và so với `app/ui/src/lib/bindings.ts`. D36 + D39 đã nối vào spec engine của T3/T21. (auto-decided via DevT3 red review, go)
- D40: `send_for_tab` cài ở `response.rs` (T11, gọi `self.execute`); T11 xoá stub của nó trong `send.rs` (chỉ stub đó). `sendrook_workspace::open(dir)` thiếu manifest → `NotFound{path: dir}` (T8) để `workspace_open({path:"/nope"})` trả `detail {path:"/nope"}` (AC-24.d). (auto-decided, go)
- D41: `Engine.session` thành `Arc<tokio::sync::Mutex<Option<Session>>>` (T12 sửa 3 dòng `lib.rs`) để thread watcher giữ `Weak` tới session sau khi `open` trả về. AC-13.f: tỉ lệ hiển thị sau resize cửa sổ thật = [manual] (jsdom không layout); tự động chỉ kiểm `layout.split_ratio` giữ nguyên qua resize. AC-18.e: tự động bằng bản sao crate tạm có `locales/fr`. Mệnh đề UI trong task Rust (AC-05.a, AC-06.f, AC-07.e/.h, AC-11.c) thuộc task UI; task Rust chỉ test phần dữ liệu. (auto-decided, go)
- D42: AC-17.h test `#[cfg_attr(target_os = "macos", ignore)]` — muda chỉ dựng menu trên main thread, libtest không chạy test ở main thread; chạy ở CI Linux/Windows, macOS kiểm tay khi ship. Tauri tự đẩy việc tạo menu về main thread ở runtime thật. AC-20.g phần toast thuộc UI (không lệnh IPC nào mang lỗi đọc settings lúc khởi động) → NEEDS-CONFIRM nếu cần hiện. (auto-decided, go) — **bị thay ở ship (D45)**: Linux runtime test cũng không dựng được menu (`gtk_window` unimplemented); AC-20.g là thiếu code → converge T29.
- D43: AC-07.f phần "kích thước file" → NEEDS-CONFIRM: không lệnh D17 nào trả kích thước file, danh sách lệnh đóng ở M1 (test hợp đồng T3 khoá đúng 40 lệnh); body binary chỉ hiện tên. Cần user quyết thêm lệnh IPC ở phase sau. (auto-decided, go) — **bị thay ở ship**: thiếu code không phải chặn ngoài tầm → thêm lệnh `workspace_file_size` (41 lệnh, T28). (auto-decided, ship)
- D45: AC-17.h kiểm tự động bằng hàm dựng nhãn menu thuần (theo `Translator`) + kiểm `settings_set` đổi ngôn ngữ gọi dựng lại menu, không cần `set_menu` ở test (chạy mọi OS); việc gắn menu thật vào cửa sổ vẫn kiểm tay (T30). (auto-decided, ship)
- D44: URL bar trong UI (T16) tự ghép `?query` từ params của draft, escape giống `sendrook_model::url::compose_url`, chỉ để HIỂN THỊ (AC-04.b); wire request vẫn do Rust dựng nên GUI/CLI không lệch. Lệch nhẹ AR-04 (logic ghép trùng ở TS) → NEEDS-CONFIRM: thêm lệnh IPC compose hoặc để draft trả url đã ghép ở phase sau (danh sách lệnh D17 đóng ở M1). Ship review kiểm parity escape. (auto-decided, go)

## 🗺 Bổ sung bản đồ

Điểm cắm / công thức
- Lệnh IPC mới: method `impl Engine` (trong module sở hữu `ops.rs|send.rs|response.rs|watch.rs`) → wrapper `app/src-tauri/src/commands/<domain>.rs` → thêm vào `collect_commands![…]` trong `app/src-tauri/src/lib.rs` → thêm tên vào `AppManifest::commands` trong `build.rs` và `allow-<cmd>` trong `capabilities/default.json` → `UPDATE_BINDINGS=1 cargo test -p sendrook-app --test bindings`.
- Setting mới cho request: field `RequestSettings` → `overlay` → `effective`/`EffectiveSettings` → `SettingsSources` + `explain` → nơi dùng ở http → UI `request-settings` → key `body.ftl`/`settings.ftl` en + vi.
- Mã lỗi mới: variant + `code()` + `args()` trong error của crate → thêm vào `sendrook_engine::ERROR_CODES` → key `<domain>-<kind>` trong `locales/{en,vi}/errors.ftl` (test parity + coverage ép).
- Ngôn ngữ mới: chỉ thêm `locales/<lang>/*.ftl` (`build.rs` của i18n + Vite `import.meta.glob` tự phát hiện).
- Chế độ xem response mới: variant `TextMode` → biến đổi trong `ResponseStore` → tab viewer.
- Phản ứng watcher mới: diff trong `watch.rs` (`changed/removed/conflicts`) → `WorkspaceEvent` → handler store `workspace` ở frontend.
- Bước pipeline gửi: resolve trong `send.rs` (thay `Engine::resolve` private của M0) — giữ một đường; `send_for_tab` (GUI) và `execute` (CLI) cùng đi qua nó.

Bẫy
- `Request.url` không chứa query; `request_url` của http nối `params` với encode chặt (chỉ `A-Za-z0-9-._~` để nguyên) → params phải giữ giá trị **đã decode**, nếu không `%20` thành `%2520`.
- M0 `Engine::resolve` dùng `root.join(path)`: đường dẫn tuyệt đối thay luôn root → kiểm AR-86 phải xử lý tuyệt đối + `..` + symlink (canonicalize cả 2 phía; macOS `/var`→`/private/var`).
- `ResponseBody::File` (và `wire_body` mới) do caller sở hữu: `ResponseStore` phải xoá khi thay, khi `response_close`, và khi engine `Drop`.
- Tự ghi của app kích watcher: lọc bằng so node nạp lại với node trong bộ nhớ (bằng nhau → không event), không bằng cửa sổ thời gian.
- `sendrook_workspace::save` ghi cả cây từ model: draft phải nằm ngoài model tới khi `save_request`, nếu không lưu 1 request sẽ lưu mọi tab chưa lưu.
- Fluent mặc định chèn dấu bidi (U+2068/2069) quanh placeable → `set_use_isolating(false)` (Rust) / `useIsolating:false` (JS), nếu không assert chuỗi fail.
- `NFD` không tách `đ/Đ` → map riêng trong `fold()`.
- specta: `u64/i64` mặc định lỗi BigInt → `BigIntExportBehavior::Number`; `#[serde(flatten)] extra` phải xuất dạng index signature (specta từ chối → giữ sửa dạng op để `extra` không qua TS).
- `JSON.parse` mất số nguyên > 2^53 → `lossless-json` ở cây, Rust `pretty_json` dựa token.
- jsdom thiếu `ResizeObserver`, `Range.getClientRects/getBoundingClientRect` mà CM6 dùng → polyfill ở `src/test/setup.ts`; @testing-library/svelte 5 cần plugin `svelteTesting()` + resolve condition `browser`.
- Menu mặc định macOS của Tauri gán Cmd+W cho Close Window → cần menu riêng (D9); bỏ hẳn menu làm hỏng Cmd+C/V.
- Tên event Tauri chỉ cho chữ số + `- / : _` → kiểm `tab_id`.
- Lệnh tự viết được cho phép mặc định trong Tauri 2 nếu không đặt `AppManifest::commands` → cần đặt để allowlist AR-84 có nghĩa.
- `cargo clippy --workspace` giờ biên dịch Tauri: CI Linux cần gói dev webkit2gtk-4.1; build đầu chậm.
- TypeScript 7 (tag latest) không hợp svelte-check 4 → pin 6.0.x.
- `tauri-plugin-clipboard-manager` kéo BSL-1.0 (deny fail) → dùng `navigator.clipboard`.
- Header response h2 bị hyper gom theo tên → tab Headers không được nói là thứ tự trên dây với HTTP/2.
- Tauri CLI tìm project từ `app/ui` (anh em `src-tauri`) — T1 phải kiểm; dự phòng `TAURI_APP_PATH`.
- `include_str!` của `locales/` ở gốc repo làm `sendrook-i18n` không publish crates.io được như hiện tại (chấp nhận: không publish).

Rủi ro mở
1. `tauri-specta`/`specta` là release candidate (pin chính xác); API đổi khi nâng.
2. specta với `#[serde(flatten)] Extra` và `Body` tag nội bộ — kiểm trong giờ đầu T2; dự phòng sửa dạng op đã chọn.
3. Tauri CLI không tìm thấy `app/src-tauri` từ `app/ui`.
4. Độ tin cậy watcher trên thư mục mạng/FUSE và Windows (notify debouncer); UX xung đột chỉ test qua engine + mock.
5. Preview PDF/video trên Linux WebKitGTK (kiểm tay).
6. M1 lớn: 22 task; T9, T10, T16, T18 nặng nhất.
7. UC32 "thư mục dữ liệu": đổi vị trí dời M4 (thu hẹp phạm vi; cần user OK ở gate).
8. Ngân sách 500 ms load 5k có thể fail trên runner CI → ghi đè bằng env (D23), đo thật trên máy dev M-series.

## Plan-review notes

- Round 1 — verdict NEEDS-FIX, đã sửa hết (auto-decided):
  - T2 `[file:]` thêm `crates/cli/tests/cli.rs`, `crates/cli/tests/acceptance_extra.rs`, `crates/workspace/tests/common/mod.rs`, `crates/http/tests/send_transport.rs` (vỡ vì field `Request` mới / open async / `SendOptions.extra_roots`).
  - Lọc vitest `pnpm -C app/ui test <dirs>` (bỏ `--`) ở mọi `[verify:]` và cột "Cách verify"; T1 `pnpm -C app/ui test --passWithNoTests` (D35c).
  - Tách T3 → T3 (vai T3a: lệnh, bindings + drift, shape lỗi, `engine.invalid_tab`, capabilities, CSP; sau T2; mở khoá T13) + T21 (vai T3b: hành vi IPC `request_send`, `settings_set`, `recent_workspaces`, menu i18n, `startup_ms`; sau T3, T4, T6, T9, T10, T11). Id `T21` thay `T3b` vì gate chỉ nhận `T\d+`. AC-24 → T3 + T21; AC-20, AC-26, AC-16.g, AC-17.h → T21 (D28).
  - Khung `Engine`/`Session` + module do T2 tạo, field mang type của module sở hữu; task engine sau không sửa `lib.rs`; verify engine `--test <tên>`, bỏ `--lib` (D29).
  - AC-15 thêm mệnh đề UI .i–.l (dialog xung đột → `request_resolve_conflict`; đóng tab dirty "Không lưu" → `request_discard`) giao T15; T14 dùng `workspace_tree`.
  - AC-03.i [manual] thay bằng mệnh đề tự động .i–.m (`item_move`/`item_delete`/`item_rename`/`item_duplicate`/`item_create`); chỉ còn AC-03.n [manual]; AC-01.i chuyển nhiều id.
  - `AutoHeader.overridden` (D30); AC-06.f/.g sửa.
  - `workspace_relative_path` engine + lệnh (D31; D12, D17, T2, T3, T10, T17); AC-07.e/.h sửa, AC-07 thêm T10.
  - Id capability `allow-<cmd>` với `_`→`-` (D32); AC-24.c + CSP tham chiếu D17.
  - `curl::parse` → `(Collection, Vec<Diagnostic>)` + `parse_request` (D33; D14, T2, T5, AC-05.c, AC-23.c).
  - `WARNING_CODES` (T2) + key `.ftl` (T6) + AC-18.f/.g (D34).
  - tsconfig riêng cho bộ nghiệm thu (D35a, hợp đồng T1).
  - `menu.ftl` về T6, cạnh T6 → T13 (D35b); thêm AC-17.h menu i18n (T21).
  - T11 depends T4, T5, T7 (bỏ T2 thừa). Độ rộng tính lại.
- Round 2 — verdict READY (14/14 đã sửa, không race/AC mồ côi mới). Lưu ý cho `go`: task engine chạy song song (T9∥T11; T10/T11/T12) cùng build lib engine → verify có thể đỏ ngẫu nhiên do module dở của task khác; chạy mỗi task này trong `engine_worktree` (auto-decided).
- NEEDS-CONFIRM: UC32 đổi thư mục dữ liệu chuyển sang M4 (M1 chỉ hiện + mở) — chờ user xác nhận.

---

**Phase DONE khi mọi AC PASS (ghi ở M1-VERIFICATION.md; NEEDS-CONFIRM → `ship.md` Step 2.6). AC FAIL → không ship.**
