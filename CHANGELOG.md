# Changelog

Mọi thay đổi đáng kể ghi vào đây — format [Keep a Changelog](https://keepachangelog.com), versioning [SemVer](https://semver.org).
**8sync rule:** mỗi PR cập nhật mục `Unreleased` bên dưới.

## [Unreleased]

### Added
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

