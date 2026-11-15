# Changelog

Mọi thay đổi đáng kể ghi vào đây — format [Keep a Changelog](https://keepachangelog.com), versioning [SemVer](https://semver.org).
**8sync rule:** mỗi PR cập nhật mục `Unreleased` bên dưới.

## [Unreleased]

### Added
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

