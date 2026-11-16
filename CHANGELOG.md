# Changelog

Mọi thay đổi đáng kể ghi vào đây — format [Keep a Changelog](https://keepachangelog.com), versioning [SemVer](https://semver.org).
**8sync rule:** mỗi PR cập nhật mục `Unreleased` bên dưới.

## [Unreleased]

### Added
- Command palette (Mod+K): tìm request (không dấu, theo tên/URL/thư mục cha, cả request đang ẩn trong cây), tab đang mở và mọi lệnh của app; lệnh không dùng được hiện lý do. Palette, phím tắt, menu và nút cùng chạy một danh mục lệnh.
- Tuỳ chỉnh phím tắt trong Settings: ghi tổ hợp mới, tắt, về mặc định; chặn tổ hợp chỉ có phím bổ trợ và tổ hợp trùng lệnh khác (`settings.shortcut_invalid` / `settings.shortcut_conflict`); lưu trong `settings.json` (`shortcuts`), áp ngay ở mọi cửa sổ.
- Lọc body response bằng JSONPath hoặc jq (jq chạy ở tiến trình con có thể huỷ, quá 30 s thì dừng), kết quả đọc theo trang phía trên body gốc; so sánh dòng (diff) với response trước của tab hoặc với example đã lưu, có số dòng thêm/xoá.
- Example: lưu response thành example của request (bỏ header nhạy cảm trừ khi chọn giữ, liệt kê header đã bỏ), danh sách example trong tab con Examples (mở, đổi tên, xoá), mở example như một response để xem/lọc/so sánh. Lưu ở `<request>.<tên>.example.yaml` + body `.example.body` cạnh file request; workspace có example ghi `format_version: 2` (bản cũ mở chỉ-đọc).
- Mô tả Markdown cho request, folder, collection (tab con Docs: sửa / xem trước, Mod+S lưu); trang docs của collection theo thứ tự cây, phân trang. Markdown được làm sạch (không script, style, ảnh, HTML thô); link http(s) mở bằng trình duyệt.
- Console request: nhật ký các lần gửi trong phiên (đang chạy, xong, lỗi, huỷ) dùng chung mọi cửa sổ, lọc theo chữ/kết quả/mức, xem chi tiết, copy JSON; header/query nhạy cảm và giá trị bí mật của chúng bị che `***`; giới hạn 256 mục / 8 MiB, preview body 16 KiB.
- Trợ năng bàn phím: cây sidebar theo WAI-ARIA (mũi tên, Home/End, Shift+F10 mở menu), thanh tab focus luân phiên, thanh chia kéo bằng phím, dialog giữ focus bên trong và trả focus khi đóng, toast và console thông báo lịch sự cho trình đọc màn hình; contrast token kiểm cả bề mặt mới.
- Nhiều cửa sổ: mở workspace hoặc request ở cửa sổ mới, tách tab sang cửa sổ mới (kéo ra ngoài hoặc lệnh), hai request cạnh nhau trong một cửa sổ; mỗi cửa sổ nhớ tab riêng, hai cửa sổ cùng workspace dùng chung một engine; đóng cửa sổ có tab chưa lưu thì hỏi trước.
- Editor request thêm tab con Docs và Examples (Params · Headers · Body · Settings · Docs · Examples).
- macOS: title bar trong suốt với nút đèn giao thông nằm trong nội dung, kéo cửa sổ từ vùng title, sidebar nền vibrancy, màu accent và focus ring theo cài đặt hệ thống (đổi accent lúc app đang chạy cũng cập nhật), theme cửa sổ native theo Settings; cửa sổ chỉ hiện sau khi đã áp theme nên mở app không nháy. Windows/Linux giữ title bar hệ thống và nền đặc.
- Menu chuột phải native (sidebar, tab, bảng key-value, body response) thay menu HTML tự vẽ; menu bảng key-value (copy key/value, bật/tắt, lên/xuống, xoá) và body response (copy, lưu, tìm, xuống dòng) là mới.
- Design system: một bộ token duy nhất (`app/ui/src/lib/styles/tokens.css`: màu OKLCH light/dark, font hệ thống 13px, khoảng cách, bo góc, bóng, chuyển động ≤ 200 ms), quy tắc chung trong `base.css`; chrome không bôi đen được và dùng con trỏ mặc định, dữ liệu (body, header, giá trị Đã gửi, chi tiết toast) vẫn chọn được. Test chặn giá trị hard-code và test contrast WCAG AA ở light, dark, tăng tương phản. Bật Reduce Motion tắt mọi chuyển động. Mô tả ở `PRODUCT.md` + `DESIGN.md`.
- Highlight cú pháp body editor và cây JSON của viewer dùng chung màu token; chế độ fixture dev `?fixture=<màn>&theme=light|dark` để chụp ảnh từng màn hình (không có trong bản build).
- Editor request dạng tab con kiểu Postman: Params · Headers (n) · Body · Settings, mỗi tab chiếm trọn chiều cao và cuộn riêng; số đếm dòng đang bật trên nhãn; header tự động thu sau nút "N tự động"; tab con đã chọn nhớ theo từng tab request.
- Cửa sổ hẹp (800×500): dải tab con cuộn ngang (cả bằng bánh xe dọc), ô method vừa nội dung, ô key-value dài có dấu … kèm tooltip, nhóm "Start from" một cột.
- Chỉnh giao diện: dòng chọn ở sidebar theo tab đang mở (không còn tab thì không chọn dòng nào); menu tab tắt "Đóng tab khác"/"Đóng bên phải" khi không có gì để đóng; "Xuống dòng" ở viewer là mục có dấu tích; bôi chọn chữ theo accent hệ thống; Settings vừa màn hình và cuộn bên trong; hộp xác nhận focus nút Huỷ trước; placeholder ô lọc ngắn.
- Accent hệ thống chỉ tô nền, viền, focus ring và vùng chọn; chữ link giữ màu theme đạt WCAG AA, focus ring quay về màu theme khi accent không đủ tương phản. Tooltip lỗi, panel tìm kiếm và ngoặc khớp của editor theo token ở cả light và dark. Không đọc được Settings lúc mở app thì theme theo hệ thống.
- App desktop Sendrook (Tauri 2 + Svelte 5): mở/tạo/chuyển workspace, danh sách gần đây, tự reload khi file đổi từ ngoài và hỏi khi xung đột với tab chưa lưu.
- Sidebar collection: tạo, đổi tên, xoá có undo, nhân bản, kéo-thả, chọn nhiều, lọc không dấu; menu chuột phải copy cURL / mở trong Finder/Explorer.
- Editor request: method tuỳ ý, dán cURL vào URL bar, params ⇄ URL đồng bộ hai chiều, path param, sửa hàng loạt dạng text, header tự động; body JSON/XML/HTML/JS/text có format, form, multipart, binary; tab setting từng request hiện giá trị kế thừa.
- Viewer response: Pretty/Raw/Preview/Hex, tìm (regex), response 50 MB không đơ, lưu body ra file; tab Đã gửi, TLS và biểu đồ thời gian từng chặng.
- Tab kiểu VS Code (xem trước, ghim, khôi phục khi mở lại), chia panel dọc/ngang, phím tắt + bảng phím tắt, theme sáng/tối/hệ thống, font, zoom.
- Settings: proxy, CA/client cert, timeout mặc định, giới hạn hiển thị response, ngôn ngữ; toast lỗi có mã + nút Chi tiết.
- Giao diện, menu app và CLI (`--lang`) tiếng Việt + English qua Fluent; mặc định theo ngôn ngữ hệ thống.
- Chặn file ngoài workspace (body binary/multipart, client cert) trừ khi bật cho phép trong Settings.
- `sendrook` CLI: `init` tạo workspace, `send` gửi file `.req.yaml` (`-i` in status + header, `--timing` in thời gian từng chặng).
- Workspace YAML (1 request = 1 file), tên file ổn định theo id, ghi atomic, giữ field lạ, chặn ghi khi `format_version` mới hơn.
- HTTP transport: codec HTTP/1.1 riêng giữ đúng casing/thứ tự header, HTTP/2, TLS (tắt verify, client cert), redirect theo chuẩn Fetch, proxy HTTP/CONNECT/SOCKS5, giải nén gzip/deflate/br, body lớn ghi ra file, timeout và huỷ.
- Engine dùng chung cho CLI và GUI sau này: kế thừa setting workspace → collection → folder → request.
- Kế hoạch Sendrook: roadmap M0–M6 và kiến trúc hệ thống đã chốt (`agents/planning/sendrook/ARCHITECTURE.md`).

### Changed
- Settings có revision: `settings_get` trả `SettingsSnapshot { settings, revision }`, `settings_set` nhận `expected_revision` và từ chối bản cũ bằng `settings.stale_revision` (UI tự gộp lại và gửi lại); mỗi thay đổi phát `settings://changed` tới mọi cửa sổ. `settings.json` thêm `shortcuts` và `layout.request_split_ratio`, file cũ đọc được như trước.
- `.sendrook/local.yaml` lưu tab theo cửa sổ (`windows.<key>`: `tabs[{tab_id, request_id, pinned}]`, `active_tab`, `secondary_tab`, `focused_pane`); `open_tabs`/`active_tab` cũ được chuyển vào `windows.main` ở lần ghi đầu. Tab id do UI sinh, khác request id; `workspace_local_get/set` nhận/trả `WindowLocalState` của cửa sổ gọi.
- `ResponseView` thêm `snapshot_id`, `previous_snapshot_id`, `source` (`{type: "live"}` / `{type: "example", example_id}`), `version`; `timing` và `sent` thành tuỳ chọn (example không có).
- `build_app(builder, AppOptions { data_dir, transform_worker })` thay cho tham số thư mục dữ liệu; file chạy của app đồng thời là jq worker (`--sendrook-transform-worker`, gọi `sendrook_engine::transform::run_worker_if_requested` đầu `main`). Engine chia thành `EngineShared` (runtime, user settings, console) + một `Engine` mỗi workspace root qua `WorkspaceRegistry`.
- Event `response://<tab>`, `workspace://changed`, `window://*` chỉ gửi tới cửa sổ liên quan; lệnh lấy engine theo cửa sổ gọi (Tauri inject), không theo nhãn webview gửi lên.

