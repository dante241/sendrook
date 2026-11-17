# ROADMAP — Sendrook

> Bản đồ phase + dependency. Thưa — chỉ tick khi phase bắt đầu/xong.
> Task chi tiết KHÔNG ở đây (ở phases/M<x>-<name>/M<x>-NN-PLAN.md). Tiến độ task ở STATE.md.

**Created:** 2026-11-15 · **Đánh số lại theo thứ tự làm:** 2026-11-16 (M0, M1 giữ nguyên; M1B→M2, M2→M3, M3→M4, M4→M5, M4B→M6, M5→M7, M5B→M8, M7→M9, M8→M10, M9→M11, M10→M12, M6→M13)

## Thực thể dữ liệu → dependency

Workspace ← Collection ← Folder ← Request ← (Auth, Body, Script) · Environment/Variable (dùng bởi Request khi gửi) · Response ← History · CookieJar (dùng bởi executor) · ImportSource → Collection.
Tầng 0: Workspace/Request model + executor (mọi thứ khác cần). Tầng 1: GUI, Variable/Auth. Tầng 2: History, Import, Script. Tầng 3: protocol mở rộng, đóng gói.

## Phases (theo dependency)

- [x] **M0-foundation** — Cargo workspace, model + file YAML, HTTP executor có timing, CLI `sendrook send`. *Demo: gửi request từ file YAML bằng CLI, thấy timing breakdown.* · UC: UC1–UC5
- [x] **M1-desktop-core** (NEEDS-CONFIRM: AC-19, AC-26) — App GUI: quản lý workspace, sidebar, tab kiểu VS Code, editor request/body/setting, viewer response + tab Đã gửi/Timeline, layout, phím tắt, theme, Settings, đa ngôn ngữ vi/en (Fluent). *Demo: dùng hằng ngày như Postman, chưa có biến, đổi được Tiếng Việt ⇄ English.* · cần: M0 · UC: UC6–UC9, UC26–UC32, UC38, UC67 (+ việc kỹ thuật từ M0: bọc API mở workspace của engine thành async cho Tauri; 6 follow-up P3 trong STATE)
- [x] **M1B-macos-polish** — Design system + cảm giác app macOS cho toàn bộ UI M1: token (màu/khoảng cách/typography/bo góc/chuyển động), font hệ thống, title bar trong suốt có đèn giao thông, sidebar vibrancy, accent + focus ring theo hệ thống, context menu native, con trỏ/selection như app native, dark mode chuyển mượt; Windows/Linux xuống cấp gọn (không vỡ layout). Kiểm bằng mắt: ảnh chụp từng màn hình light/dark làm bằng chứng. Dùng skill `impeccable`. *Demo: đặt cạnh Finder/Notes không lạc tông; mọi màn M1 dùng chung token.* · cần: M1 · UC: UC68–UC69 (mọi phase có UI sau đây xây trên design system này)
- [x] **M2-desktop-pro** (NEEDS-CONFIRM: AC-16,23,24,26,27,28,30) — Command palette + phím tắt tuỳ chỉnh, lọc JSONPath/jq + diff response, example, tài liệu Markdown, console, trợ năng. *Demo: tìm request bằng Cmd+K, so sánh 2 lần gửi.* · cần: M1B (chạy song song được với M3) · UC: UC33–UC37, UC58
- [~] **M3-env-vars** — Environment + biến global/collection, nội suy `{{var}}` + biến động, header kế thừa collection/folder, nối request không cần script, nguồn biến mở rộng (`.env`, biến OS, hỏi khi gửi, CLI `--var`/`--env-file`/`--strict`). *Demo: đổi env dev→prod, request Login cấp token cho request khác qua `{{response("Login").body.token}}`.* · cần: M0,M1B · UC: UC10, UC11, UC39, UC40, UC41
- [ ] **M3B-auth-net** — Biến secret keychain, auth (Basic→OAuth2 PKCE + mở rộng AWS SigV4/JWT/OAuth1/device code), cookie jar, mạng doanh nghiệp (proxy hệ thống/PAC/CA/client cert), cảnh báo lộ secret. *Demo: login OAuth2, gọi API có cookie qua proxy công ty.* · cần: M3 · UC: UC12, UC13, UC14, UC42, UC43, UC44
- [ ] **M4-history-import** — History SQLite, import Postman/Insomnia/OpenAPI/cURL, export cURL + snippet. *Demo: import collection Postman thật của team rồi gửi được.* · cần: M0,M1,M3,M3B · UC: UC15–UC17, UC45–UC46, UC66
- [ ] **M5-scripts-runner** — Script JS `pm.*`, test assertion, collection runner GUI + `sendrook run` CI. *Demo: chạy collection có test trong GitHub Actions, ra JUnit.* · cần: M3,M4 · UC: UC18–UC21, UC47–UC49
- [ ] **M6-automation-perf** — Load test, report HTML + GitHub Action, chạy theo lịch. *Demo: load test 50 VU ra biểu đồ p95; CI đăng report HTML.* · cần: M5 · UC: UC52, UC62, UC63
- [ ] **M7-protocols** — GraphQL, WebSocket/SSE, gRPC, MCP client. · cần: M1B,M3,M3B · UC: UC22–UC24, UC50
- [ ] **M8-protocols-extra** — MQTT, Socket.IO, SOAP/WSDL, GraphQL subscription. · cần: M7 · UC: UC55, UC65
- [ ] **M9-api-design** — Editor + lint OpenAPI, sinh/đồng bộ collection, mock server local. *Demo: viết spec → mock chạy → collection gọi được mock.* · cần: M4 (import OpenAPI), M2 (example) · UC: UC51, UC54
- [ ] **M10-git-collab** — Git trong app + trạng thái git trên sidebar. *Demo: sửa request, commit + push không rời app.* · cần: M1B · UC: UC53, UC59
- [ ] **M11-extensibility** — Plugin WASM, theme tuỳ biến, template request. *Demo: cài plugin auth tuỳ biến từ file.* · cần: M3B (auth/template), M5 (script trust) · UC: UC56, UC60, UC64
- [ ] **M12-ai** — Trợ lý AI (BYO key / model local) + MCP server. *Demo: mô tả bằng lời → ra request + assertion; Claude/Cursor gọi request qua MCP.* · cần: M5 (assertion, CLI JSON), M7 (MCP client) · UC: UC57, UC61
- [ ] **M13-distribution** — Đóng gói 3 OS, ký, auto-update, phát hành CLI. · cần: mọi phase trên (làm CUỐI) · UC: UC25

Status: `[ ]` chưa · `[~]` đang làm · `[x]` xong

## Dependency graph

```
M0 → M1 → M1B ─┬─→ M3 → M3B ─┬─→ M4 ─→ M5 ─┬─→ M6
               │       │     │       ├─→ M11 (cần M3B, M5)
               │       │     └─→ M9 ←─ M2 (example)
               │       └─→ M7 ─┬─→ M8
               │               └─→ M12 (cần M5, M7)
               ├─→ M2   (song song với M3)
               └─→ M10  (song song bất kỳ lúc nào)
mọi phase ─────────────────→ M13 (cuối)
```

M1B (design system) đứng ngay sau M1: mọi phase có UI xây trên token + quy ước của nó, nên phải xong trước M2/M3/M7/M10. M7 độc lập với M4/M5 → có thể làm song song sau M3. M2 độc lập với M3 → song song sau M1B. M10 (git) chỉ cần M1B → song song bất kỳ lúc nào sau M1B.

## Integration Contracts (khớp giữa phase — chống lệch)

- **M0 export:** `sendrook_model::{Workspace,Collection,Folder,Request,Body,Auth,RequestSettings,ResolvedRequest,Response,ResponseBody,Timing,SentRequest}` (`Environment` dời sang M3); `sendrook_workspace::{create,open,save,read_request_file}` + `Opened{workspace,file_index,read_only,warnings}` (định dạng ARCHITECTURE §4); `sendrook_http::send(&ResolvedRequest, &SendOptions, CancellationToken) -> Result<Outcome, HttpError>` (HTTP/1.1 codec riêng + h2 qua hyper); `sendrook_engine::Engine::{create_workspace, open_workspace, open_request_file, execute(request_id, cancel), execute_blocking}` (pipeline §5, M0 chưa nội suy biến) → M1–M13 dùng.
- **M1 cần thêm từ M0 (mở rộng contract, làm trong M1):** `Response.tls { version, cipher, peer_certs[] }` trong `sendrook-model` + thu thập ở `sendrook-http` (UC28); parser + xuất cURL tối thiểu (`sendrook-import::curl`) cho dán cURL/copy cURL (UC6, UC7) — M4 dùng lại, không viết lại.
- **M0 → M1 (i18n):** mọi lỗi có `code()`, mọi cảnh báo là `sendrook_model::Diagnostic { code, args, message }` (AR-120) → M1 dịch bằng Fluent.
- **M1 export:** Tauri commands `workspace_*`, `request_send`, `request_cancel`; event `response://<tab_id>`; layout store của frontend → M2, M3–M7 gắn panel vào. M1 đổi contract M0: `Engine::open_workspace`/`create_workspace` thành async (CLI dùng bản `*_blocking`); `sendrook_import::curl::{parse -> (Collection, Vec<Diagnostic>), parse_request}` (khớp AR-91, M4 dùng lại) — chi tiết M1-CONTEXT D12/D33.
- **M2 export / đổi contract M1 (M2-CONTEXT D4, D8, D10, D14, D31–D41):** `settings_get() -> SettingsSnapshot {settings, revision}`, `settings_set(settings, expected_revision)` (sai → `settings.stale_revision`) + event `settings://changed`; engine `SharedOptions {settings_path, transform_worker, transform_deadline}` + `EngineShared` (runtime, settings, `ConsoleStore` dùng chung) + `WorkspaceRegistry` (1 engine/root canonical), `Engine::{user_settings_snapshot, set_user_settings_checked, add_recent}` thay `save_user_settings`/`set_user_settings`; app `build_app(builder, AppOptions {data_dir, transform_worker})`; tab id do UI sinh ≠ request id, `response://<tab_id>`/`workspace://changed` phát `emit_to` theo webview (UI nghe `listenWindow`); `ResponseView.sent`/`timing` thành `Option` + `snapshot_id`/`previous_snapshot_id`/`source`; `.sendrook/local.yaml` tab theo cửa sổ `windows.<window_key>` (`active_env` vẫn cấp workspace); example `<req>.<slug>.example.{yaml,body}` + `format_version: 2` khi có example → M9; `ConsoleStore` + slot `script_logs` → M5; catalog lệnh `app/ui/src/lib/commands.ts` (lệnh `env-switch` tắt, M3 bật bằng `defineCommands`). M3 chạy song song: đọc/ghi settings phải qua snapshot + revision; `active_env` giữ ở `LocalState` gốc.
- **M3 export / đổi contract M0–M2 (M3-CONTEXT D5–D8, D14, D15, D17, D21):** crate thuần `sendrook_template::{resolve(&Request, &VarScopes, &mut TemplateValues) -> TemplateResolution {request, issues}, analyze(&Request, &VarScopes) -> Vec<TemplateIssue>, references(&Request, &VarScopes) -> References, tokenize}` (chỉ engine phụ thuộc); `sendrook_model::{Variable {key, value, enabled, prompt, description}, Environment, VarScopes {global, collection, folders, environment, env_file, prompt, overrides, data, local} (thấp → cao, AR-31: `--env-file`/prompt/`--var` là override cấp environment; data/local giữ chỗ M5 thắng chúng), SendContext {environment: EnvironmentSelection (Active|None|Id), env_file_vars, overrides, prompt_answers, strict}, HeaderOrigin {kind: collection|folder|request|auto, id?, name?}, SentHeader}` — `SentRequest.headers: Vec<SentHeader>`, `ResolvedRequest.headers: Vec<ResolvedHeader>`; `Engine::execute(id, ctx: SendContext, cancel)` + `send_for_tab(tab, id, ctx, cancel)` thay chữ ký M0/M1; header kế thừa collection → folder → request (tombstone) trong bước resolve riêng của engine dùng chung execute/send_for_tab/export_curl/auto_headers; cache response gần nhất theo (request, env) trong engine (`ChainCache`, bộ nhớ, có giới hạn — KHÔNG có crate `sendrook-store` ở M3) cho `{{response("<ref>"[, "<resend>"]).<sel>}}` (UC40); format workspace v3 (`variables:`/`headers:` ở manifest/meta, `environments/<slug>.env.yaml`); Tauri `env_*`, `globals_set`, `item_config_get/set`, `vars_context`, `request_inherited_headers`, `request_send(tab_id, id, prompt_answers)` (lỗi `template.prompt_required`); CLI `send --env/--var/--env-file/--strict` → M3B (auth nội suy qua resolver này + `Auth::Inherit` cùng header kế thừa), M4 (import map biến, history thay/dùng lại cache), M5 (script ghi lớp `local`, runner ghi lớp `data`), M7 (dùng biến).
- **M3B export:** `auth::apply(...)` (header kế thừa đi cùng `Auth::Inherit`), `store::CookieJar`, biến secret qua keychain (giá trị không vào file workspace) → M4 (import auth), M7 (dùng auth), M11 (plugin auth).
- **M4 export:** `store::History`, `import::{postman,insomnia,openapi,curl}::parse -> Collection`, `export::{curl,snippet}` → M5 (runner dùng collection đã import).
- **M4/M2 → M9:** importer OpenAPI + example lưu cạnh request → mock server khớp route.
- **M7 → M12:** MCP client (JSON-RPC, transport stdio/HTTP) dùng lại cho MCP server.
- **M5 export:** `script::Runtime::{run_pre,run_post}`, `runner::run(collection, opts) -> RunReport` → CLI + GUI.

## Phase log (append khi ship)

- 2026-11-16 **M0-foundation** shipped — commit `6108073..9de62d2` (19 task gồm 2 vòng converge). 14/14 AC PASS (M0-VERIFICATION.md). Export: `sendrook_engine::Engine::{new()->Result, create_workspace, open_workspace, open_request_file, execute, execute_blocking}`, `ExecutionResult`, `EngineError::code()`; `sendrook_http::send` + mã lỗi `http.*`; `sendrook_workspace::{create, open, save, read_request_file, FileIndex::path}`; model types + `Diagnostic`; CLI `sendrook init/send`.
- 2026-11-16 **M1-desktop-core** shipped có điều kiện — commit `6b89ebe..6cd0fdc` (42 task: T0–T21+TZ, 3 vòng converge T22–T40). 24/26 AC PASS, NEEDS-CONFIRM AC-19.i (CI Windows), AC-26 (số đo mở nguội) — M1-VERIFICATION.md. Export: app `sendrook-app` (IPC specta `app/ui/src/lib/bindings.ts`), `Engine` ops/drafts/watch/response paging, `sendrook-i18n::Translator` (vi/en Fluent), `sendrook-import` curl. Bản đồ: `docs/knowledge/modules/{engine,app,ui,i18n}.md`.
- 2026-11-16 **M1B-macos-polish** shipped — commit `46baf2c..5c70b64` (33 engine task: T0–T20 + TZ, 2 vòng converge T21–T28 + TZ4). 21/21 AC PASS (4 mục [manual] user xác nhận trên app thật) — M1B-VERIFICATION.md. Export: token `app/ui/src/lib/styles/{tokens,base}.css`, `styles/appearance.ts::{applyPlatform, applyAppearance, revealWindow, APPEARANCE_CHANGED}`, `lib/native-menu.ts::{openContextMenu, showContextMenu, disposeContextMenus, setMenuBackend}`, guard `no-hardcoded-style.test.ts` (cấm màu/font literal ngoài token). Bản đồ: `docs/knowledge/modules/ui.md`.
- 2026-11-17 **M2-desktop-pro** shipped có điều kiện (user chấp nhận) — commit `4c3133b..d7f7cdb` (43 engine task: T0–T21 + TZ, 3 vòng converge T22–T34 + TZ2, nhất quán giao diện T35–T41 + TZ3). 24/31 AC PASS, NEEDS-CONFIRM AC-16, 23, 24, 26, 27, 28, 30 (chỉ kiểm được trên bản release macOS) — M2-VERIFICATION.md. Export: command catalog `app/ui/src/lib/commands.ts`, phím tắt `lib/shortcuts.ts` + `settings.json`, filter JSONPath/jq + diff response (engine, worker jq), example `*.example.yaml` (format v2), mô tả Markdown an toàn, console phiên, cửa sổ phụ/tách tab (`windows.*` trong `local.yaml`), primitive UI `styles/base.css` + `common/{Segmented,EmptyState}.svelte` + guard `ui-consistency.test.ts`. Bản đồ: `docs/knowledge/modules/ui.md`.
