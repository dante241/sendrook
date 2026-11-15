# PROJECT — Sendrook

> Vision + ràng buộc + decisions. Gần như bất biến. "Tại sao + luật chơi" của feature.

## What This Is

Sendrook là API client desktop (tương tự Postman / Insomnia) viết bằng Rust: soạn và gửi request HTTP/GraphQL/WebSocket/gRPC, quản lý collection + environment, chạy script/test, import từ Postman/Insomnia/OpenAPI/cURL, và chạy collection trong CI bằng CLI. Dành cho dev backend/QA muốn một tool **local-first, nhẹ, nhanh, không bắt đăng nhập cloud**, dữ liệu lưu dạng file text để commit vào git.

Done toàn bộ khi: một dev bỏ được Postman cho công việc hàng ngày (gửi request, env, auth, test, import collection cũ) và chạy được cùng collection đó trong CI qua `sendrook run`.

## Core Value

API client local-first, mở trong < 1s, RAM thấp, collection là file text git-friendly — cùng một engine Rust cho cả GUI lẫn CLI/CI.

## Khác biệt so với Postman / Insomnia (lý do tồn tại)

| Điểm đau của Postman/Insomnia | Sendrook |
|---|---|
| Electron: khởi động chậm, RAM 500MB+ | Core Rust; shell nhẹ (Tauri dùng webview hệ thống hoặc native UI) |
| Bắt đăng nhập / ép cloud sync (Insomnia 8, Postman scratchpad bị cắt) | Local-first, không account, không telemetry mặc định |
| Collection là JSON khổng lồ 1 file, diff git khó đọc | 1 request = 1 file YAML, thư mục = folder → diff/review được |
| Newman là tool Node riêng | `sendrook` CLI dùng chung engine với GUI, 1 binary tĩnh |
| Secret lẫn trong export | Secret ở OS keychain, file chỉ giữ tham chiếu |

## Cắm vào codebase (brownfield)

> Repo `sendrook` hiện **greenfield** (chỉ có scaffold ckit `agents/`, `AGENTS.md`, `.codegraph/` rỗng, chưa git init). Không có module cũ để dùng lại.

- **Dùng lại module:** không có.
- **Tham khảo:** `AGENTS.md` (convention ckit), `agents/DECISIONS.md` (đang trống).
- **Module/thành phần mới (Cargo workspace):**
  - `crates/core` — domain model: Workspace, Collection, Folder, Request, Environment, Variable, Auth; load/save file YAML.
  - `crates/http` — executor trên `reqwest` + `rustls`: timing (DNS/connect/TLS/TTFB/download), redirect, proxy, cookie jar, client cert, HTTP/2.
  - `crates/template` — nội suy `{{var}}`, biến động (`{{$uuid}}`, `{{$timestamp}}`, `{{$randomInt}}`), thứ tự ưu tiên scope.
  - `crates/import` — Postman v2.1, Insomnia v4/v5, OpenAPI 3.x, cURL ⇄ request; export cURL + code snippet.
  - `crates/script` — pre-request / post-response script JS (engine nhúng), API tương thích tập con `pm.*`, assertion.
  - `crates/store` — SQLite (`rusqlite`): history, cookie, cache response; `keyring` cho secret.
  - `crates/cli` — binary `sendrook`: `send`, `run` (collection runner), report JUnit/JSON.
  - `app/` — GUI desktop Tauri 2 (`app/src-tauri` Rust commands mỏng gọi crates; `app/ui` Svelte 5 + CodeMirror 6).
- **KHÔNG đụng:** `agents/` ngoài memory files; `.codegraph/`.

## Ràng buộc / Architecture Decisions

- **Ngôn ngữ:** Rust stable (máy dev: rustc 1.95), edition 2024, workspace 1 `Cargo.lock`.
- **Kiến trúc:** core thuần (không phụ thuộc UI) → GUI và CLI chỉ là 2 adapter mỏng. Mọi logic gửi request/script/import nằm trong crate, test được không cần GUI.
- **Async:** `tokio` multi-thread; request huỷ được (cancel token).
- **Data:** workspace = thư mục; `sendrook.yaml` (meta) + `requests/**/*.yaml` + `environments/*.yaml`. Dữ liệu runtime (history, cookie) ở SQLite trong app-data dir, KHÔNG commit.
- **Secret:** giá trị biến đánh dấu `secret: true` lưu OS keychain (`keyring`), file chỉ giữ key.
- **TLS:** `rustls` mặc định (binary tĩnh, cross-platform), tuỳ chọn tắt verify per-request.
- **Bảo mật script:** sandbox — không fs/process; network chỉ qua `pm.sendRequest` đi qua executor; timeout + memory limit.
- **Convention:** theo `AGENTS.md` + `agents/DECISIONS.md` + `agents/PREFERENCES.md`; `cargo fmt` + `cargo clippy -D warnings` + `cargo test` là verify-gate.

## Key Decisions (table — append khi chốt)

> Cột "Ai quyết": `user` (user chốt rõ trong hội thoại / `ask`) · `đề xuất` (AI đề xuất, user chưa chốt) · `auto` (auto-mode tự quyết). Chỉ dòng `user` mới là ràng buộc; dòng `đề xuất`/`auto` phải trình lại user khi chạm tới.

| Ngày | Phase | Quyết định | Lý do | Ai quyết |
|------|-------|-----------|-------|----------|
| 2026-11-15 | M0 | Ngôn ngữ Rust | Yêu cầu ban đầu | user |
| 2026-11-15 | M0 | Cargo workspace: core/http/template/import/script/store/cli + app | Core test độc lập UI; GUI và CLI dùng chung engine | user (gate 1: duyệt phase, uỷ quyền AI chọn stack) |
| 2026-11-15 | M1 | GUI: Tauri 2 + Svelte 5 + TypeScript + Vite + CodeMirror 6 | Editor code/JSON/GraphQL chất lượng có sẵn; bundle ~10MB, RAM thấp hơn Electron nhiều; Rust giữ toàn bộ logic | user (gate 1: duyệt phase, uỷ quyền AI chọn stack) |
| 2026-11-15 | M0 | Lưu workspace dạng YAML mỗi request 1 file | Git-friendly, diff đọc được (giống Bruno) | user (gate 1: duyệt phase, uỷ quyền AI chọn stack) |
| 2026-11-15 | M4 | Script engine: `rquickjs` (QuickJS) | Script Postman là JS → cần JS thật; QuickJS nhỏ, nhanh khởi động, sandbox dễ; Boa còn chậm, Rhai không tương thích Postman | user (gate 1: duyệt phase, uỷ quyền AI chọn stack) |
| 2026-11-15 | M0 | HTTP: `reqwest` + `rustls` + `hickory-dns` | Ổn định, HTTP/2, đo timing được qua connector tuỳ biến | user (gate 1: duyệt phase, uỷ quyền AI chọn stack) |

## Requirements

### Validated (đã ship, xác nhận giá trị)
<!-- tick khi phase ship xong, map UC -->
- (chưa có)

### Active (đang làm — chi tiết ở REQUIREMENTS.md)
- [ ] UC1–UC24 theo REQUIREMENTS.md (v1)
