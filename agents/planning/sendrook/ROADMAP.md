# ROADMAP — Sendrook

> Bản đồ phase + dependency. Thưa — chỉ tick khi phase bắt đầu/xong.
> Task chi tiết KHÔNG ở đây (ở phases/M<x>-<name>/M<x>-NN-PLAN.md). Tiến độ task ở STATE.md.

**Created:** 2026-11-15

## Thực thể dữ liệu → dependency

Workspace ← Collection ← Folder ← Request ← (Auth, Body, Script) · Environment/Variable (dùng bởi Request khi gửi) · Response ← History · CookieJar (dùng bởi executor) · ImportSource → Collection.
Tầng 0: Workspace/Request model + executor (mọi thứ khác cần). Tầng 1: GUI, Variable/Auth. Tầng 2: History, Import, Script. Tầng 3: protocol mở rộng, đóng gói.

## Phases (theo dependency)

- [x] **M0-foundation** — Cargo workspace, model + file YAML, HTTP executor có timing, CLI `sendrook send`. *Demo: gửi request từ file YAML bằng CLI, thấy timing breakdown.* · UC: UC1–UC5
- [ ] **M1-desktop-core** — App GUI: quản lý workspace, sidebar, tab kiểu VS Code, editor request/body/setting, viewer response + tab Đã gửi/Timeline, layout, phím tắt, theme, Settings, đa ngôn ngữ vi/en (Fluent). *Demo: dùng hằng ngày như Postman, chưa có biến, đổi được Tiếng Việt ⇄ English.* · cần: M0 · UC: UC6–UC9, UC26–UC32, UC38
- [ ] **M1B-desktop-pro** — Command palette + phím tắt tuỳ chỉnh, lọc JSONPath/jq + diff response, example, tài liệu Markdown, console, trợ năng. *Demo: tìm request bằng Cmd+K, so sánh 2 lần gửi.* · cần: M1 (chạy song song được với M2) · UC: UC33–UC37, UC58
- [ ] **M2-env-auth** — Environment/biến/secret keychain, auth (Basic→OAuth2 PKCE), cookie jar. *Demo: đổi env dev→prod, login OAuth2, gọi API có cookie.* · cần: M0,M1 · UC: UC10–UC14, UC39–UC44 (phase lớn — cân nhắc tách khi plan: M2 env/biến/header/nối request · M2B auth/mạng/secret)
- [ ] **M3-history-import** — History SQLite, import Postman/Insomnia/OpenAPI/cURL, export cURL + snippet. *Demo: import collection Postman thật của team rồi gửi được.* · cần: M0,M1,M2 · UC: UC15–UC17, UC45–UC46, UC66
- [ ] **M4-scripts-runner** — Script JS `pm.*`, test assertion, collection runner GUI + `sendrook run` CI. *Demo: chạy collection có test trong GitHub Actions, ra JUnit.* · cần: M2,M3 · UC: UC18–UC21, UC47–UC49
- [ ] **M5-protocols** — GraphQL, WebSocket/SSE, gRPC, MCP client. · cần: M1,M2 · UC: UC22–UC24, UC50
- [ ] **M4B-automation-perf** — Load test, report HTML + GitHub Action, chạy theo lịch. *Demo: load test 50 VU ra biểu đồ p95; CI đăng report HTML.* · cần: M4 · UC: UC52, UC62, UC63
- [ ] **M5B-protocols-extra** — MQTT, Socket.IO, SOAP/WSDL, GraphQL subscription. · cần: M5 · UC: UC55, UC65
- [ ] **M7-api-design** — Editor + lint OpenAPI, sinh/đồng bộ collection, mock server local. *Demo: viết spec → mock chạy → collection gọi được mock.* · cần: M3 (import OpenAPI), M1B (example) · UC: UC51, UC54
- [ ] **M8-git-collab** — Git trong app + trạng thái git trên sidebar. *Demo: sửa request, commit + push không rời app.* · cần: M1 · UC: UC53, UC59
- [ ] **M9-extensibility** — Plugin WASM, theme tuỳ biến, template request. *Demo: cài plugin auth tuỳ biến từ file.* · cần: M2 (auth/template), M4 (script trust) · UC: UC56, UC60, UC64
- [ ] **M10-ai** — Trợ lý AI (BYO key / model local) + MCP server. *Demo: mô tả bằng lời → ra request + assertion; Claude/Cursor gọi request qua MCP.* · cần: M4 (assertion, CLI JSON), M5 (MCP client) · UC: UC57, UC61
- [ ] **M6-distribution** — Đóng gói 3 OS, ký, auto-update, phát hành CLI. · cần: mọi phase trên (làm CUỐI) · UC: UC25

Status: `[ ]` chưa · `[~]` đang làm · `[x]` xong

## Dependency graph

```
M0 ──→ M1 ──┬─→ M2 ──┬─→ M3 ──→ M4 ──┬─→ M4B
            │        │      │          ├─→ M9 (cần M2, M4)
            │        │      └─→ M7 ←── M1B (example)
            │        └─→ M5 ──┬─→ M5B
            │                 └─→ M10 (cần M4, M5)
            ├─→ M1B
            └─→ M8
mọi phase ───────────────────────→ M6 (cuối)
```

M5 độc lập với M3/M4 → có thể làm song song sau M2. M1B độc lập với M2 → song song sau M1. M8 (git) chỉ cần M1 → song song bất kỳ lúc nào sau M1.

## Integration Contracts (khớp giữa phase — chống lệch)

- **M0 export:** `sendrook_model::{Workspace,Collection,Folder,Request,Body,Auth,RequestSettings,ResolvedRequest,Response,ResponseBody,Timing,SentRequest}` (`Environment` dời sang M2); `sendrook_workspace::{create,open,save,read_request_file}` + `Opened{workspace,file_index,read_only,warnings}` (định dạng ARCHITECTURE §4); `sendrook_http::send(&ResolvedRequest, &SendOptions, CancellationToken) -> Result<Outcome, HttpError>` (HTTP/1.1 codec riêng + h2 qua hyper); `sendrook_engine::Engine::{create_workspace, open_workspace, open_request_file, execute(request_id, cancel), execute_blocking}` (pipeline §5, M0 chưa nội suy biến) → M1–M6 dùng.
- **M1 cần thêm từ M0 (mở rộng contract, làm trong M1):** `Response.tls { version, cipher, peer_certs[] }` trong `sendrook-model` + thu thập ở `sendrook-http` (UC28); parser + xuất cURL tối thiểu (`sendrook-import::curl`) cho dán cURL/copy cURL (UC6, UC7) — M3 dùng lại, không viết lại.
- **M0 → M1 (i18n):** mọi lỗi có `code()`, mọi cảnh báo là `sendrook_model::Diagnostic { code, args, message }` (AR-120) → M1 dịch bằng Fluent.
- **M1 export:** Tauri commands `workspace_*`, `request_send`, `request_cancel`; event `response://<tab_id>`; layout store của frontend → M1B, M2–M5 gắn panel vào.
- **M2 export:** `sendrook_template::resolve(&Request, &VarScopes) -> ResolvedRequest`, `sendrook_model::VarScopes` (global < collection < env < local), `auth::apply(...)`, `store::CookieJar` → M3 (import map biến), M4 (script ghi biến), M5 (dùng biến/auth).
- **M2 export (bổ sung):** kho response gần nhất theo request (`sendrook-store`) cho nối request (UC40) → M3 history dùng lại; header kế thừa đi cùng `Auth::Inherit` trong pipeline `Engine::resolve`.
- **M3 export:** `store::History`, `import::{postman,insomnia,openapi,curl}::parse -> Collection`, `export::{curl,snippet}` → M4 (runner dùng collection đã import).
- **M3/M1B → M7:** importer OpenAPI + example lưu cạnh request → mock server khớp route.
- **M5 → M10:** MCP client (JSON-RPC, transport stdio/HTTP) dùng lại cho MCP server.
- **M4 export:** `script::Runtime::{run_pre,run_post}`, `runner::run(collection, opts) -> RunReport` → CLI + GUI.

## Phase log (append khi ship)

- 2026-11-16 **M0-foundation** shipped — commit `6108073..9de62d2` (19 task gồm 2 vòng converge). 14/14 AC PASS (M0-VERIFICATION.md). Export: `sendrook_engine::Engine::{new()->Result, create_workspace, open_workspace, open_request_file, execute, execute_blocking}`, `ExecutionResult`, `EngineError::code()`; `sendrook_http::send` + mã lỗi `http.*`; `sendrook_workspace::{create, open, save, read_request_file, FileIndex::path}`; model types + `Diagnostic`; CLI `sendrook init/send`.
