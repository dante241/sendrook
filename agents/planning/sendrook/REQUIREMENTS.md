# REQUIREMENTS — Sendrook

> Ý ĐỊNH (làm gì + ranh giới), KHÔNG phải bản ghi đã-làm.
> Chỉ sửa khi ý định đổi (thêm/bỏ UC). "Đã code tới đâu" → ROADMAP + STATE, KHÔNG ở đây.
> UC-ID là khóa traceability: ROADMAP phase → M<x>-CONTEXT Requirement scope → AC → PLAN task → VERIFICATION. KHÔNG đổi UC-ID sau khi đã plan/code nếu không cập nhật toàn bộ trace.

**Nguồn yêu cầu:** chính file này (không có đặc tả ngoài). Mô tả gốc của user (2026-11-15): "ứng dụng tương tự Postman & Insomnia, code bằng Rust".

## Đọc bắt buộc khi `/feature plan` một phase

**Chung cho mọi phase:** `ARCHITECTURE.md` (luật AR-xx — bắt buộc), `PROJECT.md` (Key Decisions mới nhất thắng), `ROADMAP.md` (dòng phase + Integration Contracts).

## v1 (làm ngay)

### Nền tảng + gửi request
| UC | Mô tả | Phase |
|----|-------|-------|
| UC1 | Tạo/mở workspace là 1 thư mục; collection, folder, request lưu dạng file YAML (1 request = 1 file), load/save round-trip không mất dữ liệu | M0 |
| UC2 | Gửi HTTP request: method bất kỳ, URL, query params, headers, body (none / raw JSON·XML·text / form-urlencoded / multipart file / binary) | M0 |
| UC3 | Nhận response: status, headers, body, size, tổng thời gian + breakdown DNS/connect/TLS/TTFB/download | M0 |
| UC4 | Cấu hình gửi: timeout, follow redirect (on/off, max), proxy HTTP/SOCKS, tắt verify SSL, client certificate, huỷ request đang chạy | M0 |
| UC5 | CLI `sendrook send <file.yaml>` in response (dùng để test core trước khi có GUI) | M0 |

### Giao diện desktop
| UC | Mô tả | Phase |
|----|-------|-------|
| UC6 | Sidebar cây collection/folder/request: tạo, đổi tên, xoá, kéo-thả sắp xếp, nhân bản, tìm kiếm | M1 |
| UC7 | Editor request dạng tab: method + URL bar, bảng params ⇄ URL đồng bộ hai chiều, headers, body với code editor có highlight | M1 |
| UC8 | Viewer response: pretty JSON/XML/HTML (fold, tìm kiếm), raw, preview HTML/ảnh, headers, cookies, timing; lưu body ra file | M1 |
| UC9 | Phím tắt (Cmd/Ctrl+Enter gửi, Cmd+S lưu…), theme sáng/tối, nhớ tab đang mở khi mở lại app | M1 |

### Environment, biến, auth
| UC | Mô tả | Phase |
|----|-------|-------|
| UC10 | Environment (dev/staging/prod) + biến global + biến collection; chọn env đang dùng; thứ tự ưu tiên rõ ràng | M2 |
| UC11 | Nội suy `{{var}}` ở URL/header/body/auth; biến động `{{$uuid}}`, `{{$timestamp}}`, `{{$randomInt}}`; highlight biến chưa định nghĩa trong editor | M2 |
| UC12 | Biến secret lưu OS keychain, không ghi giá trị vào file workspace | M2 |
| UC13 | Auth: No auth, Basic, Bearer, API Key (header/query), Digest, OAuth 2.0 (client credentials, authorization code + PKCE, refresh token); kế thừa auth từ folder/collection | M2 |
| UC14 | Cookie jar tự lưu/gửi cookie theo domain, xem/sửa/xoá cookie | M2 |

### History + Import/Export
| UC | Mô tả | Phase |
|----|-------|-------|
| UC15 | History mọi request đã gửi (request + response rút gọn), tìm kiếm, mở lại, lưu vào collection | M3 |
| UC16 | Import collection Postman v2.1, Insomnia export (v4/v5), OpenAPI 3.x (sinh request từ path), cURL | M3 |
| UC17 | Export request thành cURL + code snippet (Rust reqwest, JS fetch, Python requests, Go net/http); export collection sang Postman v2.1 | M3 |

### Script, test, runner
| UC | Mô tả | Phase |
|----|-------|-------|
| UC18 | Pre-request script + post-response script JS ở cấp request/folder/collection; API tập con `pm.*` (`pm.environment`, `pm.variables`, `pm.request`, `pm.response`, `pm.test`, `pm.expect`, `pm.sendRequest`) để chạy script Postman cũ | M4 |
| UC19 | Kết quả test hiển thị pass/fail từng assertion + console log của script | M4 |
| UC20 | Collection runner trong GUI: chạy cả collection/folder theo thứ tự, iterations, file dữ liệu CSV/JSON, delay | M4 |
| UC21 | CLI `sendrook run <workspace> --env <name>` (thay Newman), exit code ≠ 0 khi test fail, report JUnit XML + JSON | M4 |

### Giao thức nâng cao
| UC | Mô tả | Phase |
|----|-------|-------|
| UC22 | GraphQL: editor query + variables, introspection schema, autocomplete + docs explorer | M5 |
| UC23 | WebSocket + Server-Sent Events: kết nối, gửi/nhận message, log có timestamp | M5 |
| UC24 | gRPC: nạp `.proto` hoặc server reflection, gọi unary + streaming (tonic + prost-reflect) | M5 |

### Phân phối
| UC | Mô tả | Phase |
|----|-------|-------|
| UC25 | Đóng gói macOS (dmg, ký + notarize), Windows (msi), Linux (AppImage/deb); auto-update; binary CLI riêng qua GitHub Releases / Homebrew / cargo install | M6 |

## v2 (sau — không làm milestone này)

- UC-v2-1: Mock server local từ collection/OpenAPI.
- UC-v2-2: Load test nhẹ (N VU, RPS, biểu đồ latency).
- UC-v2-3: Đồng bộ team qua git (pull/commit/push ngay trong app).
- UC-v2-4: Thiết kế/lint OpenAPI (Insomnia "Design").
- UC-v2-5: MQTT, Socket.IO, SOAP/WSDL.
- UC-v2-6: Plugin system (WASM) cho auth/template tuỳ biến.
- UC-v2-7: Trợ lý AI sinh request/test từ mô tả.

## Out-of-scope (KHÔNG làm — ranh giới cứng)

> Agent KHÔNG tự ý làm các mục dưới. Vượt ranh giới = dừng, hỏi user.

- Tài khoản người dùng, cloud sync, server backend của Sendrook.
- Telemetry/analytics bật mặc định.
- Bản web/mobile.
- Marketplace / thanh toán.
