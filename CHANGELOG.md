# Changelog

Mọi thay đổi đáng kể ghi vào đây — format [Keep a Changelog](https://keepachangelog.com), versioning [SemVer](https://semver.org).
**8sync rule:** mỗi PR cập nhật mục `Unreleased` bên dưới.

## [Unreleased]

### Added
- `sendrook` CLI: `init` tạo workspace, `send` gửi file `.req.yaml` (`-i` in status + header, `--timing` in thời gian từng chặng).
- Workspace YAML (1 request = 1 file), tên file ổn định theo id, ghi atomic, giữ field lạ, chặn ghi khi `format_version` mới hơn.
- HTTP transport: codec HTTP/1.1 riêng giữ đúng casing/thứ tự header, HTTP/2, TLS (tắt verify, client cert), redirect theo chuẩn Fetch, proxy HTTP/CONNECT/SOCKS5, giải nén gzip/deflate/br, body lớn ghi ra file, timeout và huỷ.
- Engine dùng chung cho CLI và GUI sau này: kế thừa setting workspace → collection → folder → request.
- Kế hoạch Sendrook: roadmap M0–M6 và kiến trúc hệ thống đã chốt (`agents/planning/sendrook/ARCHITECTURE.md`).

