# ROADMAP — Sendrook

> Bản đồ phase + dependency. Thưa — chỉ tick khi phase bắt đầu/xong.
> Task chi tiết KHÔNG ở đây (ở phases/M<x>-<name>/M<x>-NN-PLAN.md). Tiến độ task ở STATE.md.

**Created:** 2026-11-15

## Thực thể dữ liệu → dependency

Workspace ← Collection ← Folder ← Request ← (Auth, Body, Script) · Environment/Variable (dùng bởi Request khi gửi) · Response ← History · CookieJar (dùng bởi executor) · ImportSource → Collection.
Tầng 0: Workspace/Request model + executor (mọi thứ khác cần). Tầng 1: GUI, Variable/Auth. Tầng 2: History, Import, Script. Tầng 3: protocol mở rộng, đóng gói.

## Phases (theo dependency)

- [ ] **M0-foundation** — Cargo workspace, model + file YAML, HTTP executor có timing, CLI `sendrook send`. *Demo: gửi request từ file YAML bằng CLI, thấy timing breakdown.* · UC: UC1–UC5
- [ ] **M1-desktop-shell** — App GUI: sidebar collection, editor tab, response viewer. *Demo: dùng như Postman cơ bản, không biến.* · cần: M0 · UC: UC6–UC9
- [ ] **M2-env-auth** — Environment/biến/secret keychain, auth (Basic→OAuth2 PKCE), cookie jar. *Demo: đổi env dev→prod, login OAuth2, gọi API có cookie.* · cần: M0,M1 · UC: UC10–UC14
- [ ] **M3-history-import** — History SQLite, import Postman/Insomnia/OpenAPI/cURL, export cURL + snippet. *Demo: import collection Postman thật của team rồi gửi được.* · cần: M0,M1,M2 · UC: UC15–UC17
- [ ] **M4-scripts-runner** — Script JS `pm.*`, test assertion, collection runner GUI + `sendrook run` CI. *Demo: chạy collection có test trong GitHub Actions, ra JUnit.* · cần: M2,M3 · UC: UC18–UC21
- [ ] **M5-protocols** — GraphQL, WebSocket/SSE, gRPC. · cần: M1,M2 · UC: UC22–UC24
- [ ] **M6-distribution** — Đóng gói 3 OS, ký, auto-update, phát hành CLI. · cần: M1 (chạy được song song từ sau M1, khuyến nghị làm cuối) · UC: UC25

Status: `[ ]` chưa · `[~]` đang làm · `[x]` xong

## Dependency graph

```
M0 ──→ M1 ──→ M2 ──┬─→ M3 ──→ M4
                   └─→ M5
       M1 ───────────────────────→ M6
```

M5 độc lập với M3/M4 → có thể làm song song sau M2.

## Integration Contracts (khớp giữa phase — chống lệch)

- **M0 export:** `sendrook_model::{Workspace,Collection,Folder,Request,Body,Auth,Environment}`, `sendrook_workspace::{open,save}` (định dạng ARCHITECTURE §4), `sendrook_http::send(&ResolvedRequest, CancellationToken) -> Result<Response>` + `Timing {dns,connect,tls,ttfb,download,total}`, `sendrook_engine::Engine::execute(...)` (pipeline §5, M0 chỉ có resolve-trống + send) → M1–M6 dùng.
- **M0 export:** `sendrook_model::{Workspace,Collection,Folder,Request,Body,Auth,RequestSettings,ResolvedRequest,Response,Timing,SentRequest}` (`Environment` dời sang M2), `sendrook_workspace::{open,save}` (định dạng ARCHITECTURE §4), `sendrook_http::send(&ResolvedRequest, &SendOptions, CancellationToken) -> Result<Outcome>` + `Timing {dns,connect,tls,ttfb,download,total}`, `sendrook_engine::Engine::execute(...)` (pipeline §5, M0 chỉ có resolve-trống + send) → M1–M6 dùng.
- **M1 cần thêm từ M0 (mở rộng contract, làm trong M1):** `Response.tls { version, cipher, peer_certs[] }` trong `sendrook-model` + thu thập ở `sendrook-http` (UC28); parser + xuất cURL tối thiểu (`sendrook-import::curl`) cho dán cURL/copy cURL (UC6, UC7) — M3 dùng lại, không viết lại.
- **M1 export:** Tauri commands `workspace_*`, `request_send`, `request_cancel`; event `response://<tab_id>`; layout store của frontend → M1B, M2–M5 gắn panel vào.
- **M2 export:** `sendrook_template::resolve(&Request, &VarScopes) -> ResolvedRequest`, `sendrook_model::VarScopes` (global < collection < env < local), `auth::apply(...)`, `store::CookieJar` → M3 (import map biến), M4 (script ghi biến), M5 (dùng biến/auth).
- **M3 export:** `store::History`, `import::{postman,insomnia,openapi,curl}::parse -> Collection`, `export::{curl,snippet}` → M4 (runner dùng collection đã import).
- **M4 export:** `script::Runtime::{run_pre,run_post}`, `runner::run(collection, opts) -> RunReport` → CLI + GUI.

## Phase log (append khi ship)

- (chưa có)
