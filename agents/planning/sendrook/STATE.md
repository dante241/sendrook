---
gsd_state_version: '1.0'
feature: sendrook
ticket: ""
branch: ""
status: executing
active_phase: "M10"
next_action: execute-phase
next_phases: ["M10","M11"]
progress:
  total_phases: 25
  completed_phases: 21
  percent: 84
last_updated: "2026-12-15"
---

# State — Sendrook
> Bộ nhớ sống. Đọc ĐẦU TIÊN mỗi session. Giữ < 100 dòng — DIGEST không archive.
> Frontmatter ràng buộc parser: `---` ở ký tự đầu file · KHÔNG comment trong `progress:` · `next_phases` single-line `["M1"]`.

## Project Reference

See: agents/planning/sendrook/PROJECT.md · ROADMAP: agents/planning/sendrook/ROADMAP.md
**Core value:** API client local-first, mở < 1s, collection git-friendly, cùng engine Rust cho GUI và CLI/CI.
**Current focus:** M9-api-design — editor + lint OpenAPI, sinh/đồng bộ collection, mock server local (UC51, UC54); M8B đã ship có điều kiện 2026-12-15.

## Current Position

Phase: M10-git-collab — M0…M9B shipped (M7A, M7B, M8A, M8B, M9A, M9B có điều kiện)
Plan: M10-01-PLAN.md (21 task, 30 AC, plan-review 2 vòng → READY auto) — go đang chạy
Status: planning — M10 plan --auto (M9B shipped có điều kiện 2026-12-15, 33 PASS + 1 NEEDS-CONFIRM [manual])
Prev: M7A plan --auto (user chạy `/feature --auto` 2026-12-13 → bỏ lệnh dừng sau M6B; M7 tách M7A-graphql-realtime → M7B-grpc-mcp, auto-decided via discuss, `phases/M7-protocols/research/discuss.md`)
Last activity: 2026-12-15 — M9A ship: 3 reviewer + tester → converge 1 (T28–T34, TZ2 33/33) → 32 PASS + 2 NEEDS-CONFIRM [manual], phase_gate CONDITIONAL

## Accumulated Context

### Decisions (append, 3-5 cái gần nhất; full ở PROJECT.md — ghi CẢ lý do)
- M7B: crate `sendrook-grpc`/`sendrook-mcp` trên h2/http của mình (D27); che secret history một luật cho mọi loại request; MCP stdio sau trust gate, env sạch, dừng cả process group — bảo mật xuyên phase
- M7B: khoá emit Tauri theo từng app (không static) — một listener chậm không được chặn lệnh của app khác
- ALL: luật kiến trúc ở ARCHITECTURE.md là ràng buộc cứng; chuẩn hành vi Postman
- M4: tách M4 cũ (≈38 AC) thành M4-import-export → M4B-history (+ `sendrook-store`, UC32 data dir) → M4C-interop (Bruno/HAR/Swagger2/OpenAPI export/kéo-thả) — auto; env/globals Postman kéo vào M4 để Demo chạy
- M4: `sendrook-import` thuần, không phụ thuộc template; `$ref` OpenAPI tự viết; auth không map → `Auth::None` + warning; export che header nhạy cảm gõ tay `***` (đổi hành vi copy cURL M3B) — auto, M4-CONTEXT D1–D24

### Contract — phase sau CẦN BIẾT (append mỗi khi phase xong)
<!-- Những gì phase này để lại mà phase sau sẽ gọi/dùng. Symbol thật, không mô tả chung. -->
- M0: `sendrook_engine::Engine::{new, create_workspace, open_workspace, open_request_file, execute, execute_blocking}`, `ExecutionResult::{Completed{response,sent,warnings: Vec<Diagnostic>}, Cancelled}`, `EngineError::code()`; `sendrook_http::send(&ResolvedRequest,&SendOptions,CancellationToken)`; `sendrook_workspace::{create,open,save,read_request_file,Opened,FileIndex,MANIFEST}`; model types + `Diagnostic` (i18n)
- M2 (khi đóng): palette `palette-search.ts::searchPalette` + catalog lệnh `commands.ts`; phím tắt `shortcuts.ts::effectiveBindings` (settings có revision CAS); engine `response_filter`/`response_diff` (jq worker process), `example_save`, console `ConsoleStore` (redact khi ghi); app `window_open`/`window_detach`, `windows::navigation_allowed`, `LocalState.windows` (field lạ được giữ)
- M1B: token CSS `app/ui/src/lib/styles/{tokens,base}.css` (UI mới CHỈ dùng `var(--…)`; guard `no-hardcoded-style.test.ts` chặn màu/font literal), `styles/appearance.ts::{applyPlatform, applyAppearance, revealWindow, APPEARANCE_CHANGED}`, `lib/native-menu.ts::{openContextMenu, showContextMenu, disposeContextMenus, setMenuBackend}` (context menu native; component có menu phải `onDestroy(disposeContextMenus)`)
- M3: crate `sendrook_template` (`resolve` → `TemplateResolution`, `references`; ngân sách field 10 000 lần thay / 1 MiB, 1 giá trị lớn/field đi thẳng); model `VarScopes`, `EnvironmentSelection`, `SendContext` (`crates/model/src/vars.rs`); engine `variable_context`, `headers::{merge_headers, inherited_headers}`, `chain::ChainCache` (8 MiB/body, 64 MiB LRU), `Template::hide_values` (lỗi không mang giá trị biến — M3B secret dựa vào đây); Tauri `commands/env.rs` (`env_select`, `globals_set`, …); CLI `--env/--var/--env-file/--strict`
- M3B: crate thuần `sendrook_auth::{basic, digest, sigv4, jwt, oauth1, oauth2, pkce}` + `AuthError::args()`; model `Auth`, `WireAuth`, `InheritedAuth`, `NetworkSettings`, `Variable.secret`, `ItemConfig.auth`; engine `secrets` (`SecretStore`, `KeyringStore`/`AgeFileStore`/`FallbackStore`, `secret_set/reveal/unlock`), `auth::{effective_auth, apply_auth}`, `oauth2::{access_token, oauth2_authorize, entropy, warm_preview}`, `cookies` (jar/workspace, CAS revision, `cookies://changed`), `network` (`send_options`, `user_only_host`), `leaks::scan` + `secret_extract`, `console_redact` che cả giá trị đã percent-decode; `send_one` kiểm `check_files`/`check_cert` trước `apply_auth`; http `CookieJar`, `ProxyResolver`, client cert theo host; Tauri `open_link` (http/https); CLI `--cookie-jar`, `--cacert`, `SENDROOK_SECRET_STORE`; format workspace v4. Chi tiết: ROADMAP "M3B export" + `docs/knowledge/modules/{auth,engine,http}.md`
- M4C: `sendrook_import::{parse_file, bruno::{parse, parse_collection}, har::parse, swagger2::parse, export::{har, openapi}::export}`; model `ImportFormat::{Bruno, Har, Swagger2}`, `ExportFormat::{Har, Openapi3}`, `ImportBatch`/`ImportSource`/`ImportItem`; engine `import_preview_paths` → `ImportBatch` (walk 200 file/200 MiB, không theo symlink), `import_commit(include)`, export folder HAR/OpenAPI 3.0.3 (gộp kế thừa, che secret); Tauri `import_preview_paths`; CLI `import PATH...`, `export --as har|openapi3`; UI `DropOverlay`, `lib/import/drop.ts::setDropBackend`, `export-collection.ts::EXPORT_FILES` — M9 dùng export OpenAPI 3

- M5B: `Engine::{run_collection, run_collection_blocking, open_run_path, send_json, send_error_json_blocking}`, `report::{run_junit, run_json, send_error_json, set_send_error, diagnostic}`, `load_run_data`, model `Run*`/`RunEvent` (specta) + `SendContext.{data, iteration}`, `pm.iterationData`; CLI `sendrook run`, `send --format json`, `--trust`. M5C cần: `RunOptions.requests`, `RunEvent` qua mpsc; tự quyết `IterationDone` khi dừng giữa iteration + bản nháp trong runner (D40)

### Files touched (per phase, để resume verify bằng code-intel)
- M7A/M7B: crates/{model,http,engine,grpc,mcp,import,cli,store}/**, app/src-tauri/{src,tests}, app/ui/src/lib/{components/protocols,stores}, locales/*/{protocols,grpc,mcp,errors}.ftl, docs/knowledge/{modules/grpc,mcp}.md
- M0: crates/{model,workspace,http,engine,cli}/**, Cargo.toml, deny.toml, .github/workflows/ci.yml, README.md — commit 6108073..ce5f984
- M2: crates/{model,workspace,engine}/**, app/src-tauri/{src,tests}, app/ui/src/** + tests/acceptance/m2, docs/knowledge/{modules/{engine,app}.md,flows/detach-tab.md} — commit 4737ed1..0476fae (+ docs close)
- M1B: app/ui/src/** (styles, components, cm theme), app/ui/tests/**, app/src-tauri/{src,tests,tauri.conf.json,capabilities}, docs/knowledge/modules/ui.md, scripts/shot-window.sh — commit 46baf2c..5c70b64
- M3: crates/{model,template,engine,http,cli}/**, app/src-tauri/{src,tests,capabilities}, app/ui/src/** + tests/acceptance, docs/knowledge/modules/{engine,template,model}.md, AGENTS.md — commit b87c30f..ba473d2
- M3B: crates/{model,auth,workspace,http,template,engine,cli,import}/**, app/src-tauri/{src,tests,capabilities}, app/ui/src/** + tests/acceptance/m3b, locales/**, docs/knowledge/**, ARCHITECTURE.md, CHANGELOG.md — commit 7073e49..5f779e9 (+ docs ed5b862)
- M4C: crates/{model,import,engine,cli}/**, app/src-tauri/{src,tests,capabilities}, app/ui/src/** + tests/acceptance/m4c, locales/**, tools/fidelity, docs/knowledge/**, CHANGELOG.md — commit 56dadc4..f327082

### Blockers/Concerns
- M9B closed with conditions: NEEDS-CONFIRM [manual] - M9B AC-32 (32.f: native API Design window chrome and native Switch effect with the mock bar). Checklist in `phases/M9B-mock-server/M9B-VERIFICATION.md` and USER-REVIEW.md.
- M9A closed with conditions: NEEDS-CONFIRM [manual]. M9A AC-23 (23.h: ⌘S/⌘Z from the native macOS menu reach the spec editor) and M9A AC-32 (32.e: native ApiDesign window chrome, i.e. traffic lights and vibrancy). Checklist in `phases/M9A-spec-design/M9A-VERIFICATION.md` and USER-REVIEW.md.
- M8B đóng có điều kiện: NEEDS-CONFIRM — M8B AC-03 (03.h submenu native New Request ▸ MQTT/SOAP), M8B AC-09 (09.j broker MQTT thật qua `mqtts://`/`wss://` sau proxy công ty), M8B AC-12 (12.e correctness F11: Topic Alias Maximum 0 theo hợp đồng — giữ hay báo max thật), M8B AC-20 (20.j WSDL công cộng thật), M8B AC-23 (23.j dáng editor SOAP chưa có artboard), M8B AC-26 (26.a `workspace-trust-light` 97.99 % < 98 %: a/b/c) — user, lần review app kế; checklist ở `phases/M8B-mqtt-soap/M8B-VERIFICATION.md`, USER-REVIEW.md. Còn: 7 file test app (`cookies_ipc`, `detach_draft`, `history_ipc`, `ipc`, `windows`, `workspaces`) vẫn `listen` thô — có thể chập chờn khi chạy cả workspace.
- M8A đóng có điều kiện: NEEDS-CONFIRM [manual] — M8A AC-03 (03.h submenu native New Request ▸ Socket.IO), M8A AC-05 (05.j Hasura/Apollo thật qua `wss://`), M8A AC-09 (09.i Socket.IO v4 thật sau proxy công ty), M8A AC-22 (22.f soát vi bằng mắt). Chi tiết USER-REVIEW.md.
- M7B đóng có điều kiện: NEEDS-CONFIRM [manual] — M7B AC-03 (03.h submenu native), M7B AC-04 (04.i server gRPC TLS công khai), M7B AC-06 (06.f hộp thoại chọn file native), M7B AC-12 (12.k `npx` qua PATH đăng nhập trên bản .app), M7B AC-22 (22.c soát mắt không còn chữ tiếng Anh ở màn vi).
- M7A đóng có điều kiện: NEEDS-CONFIRM [manual] — M7A AC-07 (07.j: proxy/PAC thật + `wss://` công khai), M7A AC-11 (11.j: ngủ/thức máy với phiên WS mở), M7A AC-20 (20.f: submenu native New Request ▸ kind), M7A AC-21 (21.i: gõ trong editor GraphQL với schema nhiều MB trên bản release), M7A AC-23 (đổi mạng / ngủ-thức khi đang Live), M7A AC-26 (26.e: cặp runner-light/-dark 98.08/98.12 % chỉ do khử răng cưa chữ, chờ user quyết ở `USER-REVIEW.md`) — user, lần review app kế; checklist ở `phases/M7A-graphql-realtime/M7A-VERIFICATION.md`. Câu hỏi thêm cho user: AC-09.e (data rỗng không phát event) lệch WHATWG SSE.
- M6B đóng có điều kiện: NEEDS-CONFIRM [manual] — M6B AC-14 (14.f: ngủ/thức máy thật, monitor không chạy bù, `next` đúng sau khi thức) · M6B AC-15 (15.b: cửa sổ focus cuối nhận thẻ lỗi, D60; 15.f: thông báo OS thật trên bản `.app` release macOS). User xác nhận khi review app. D62 (ổ đĩa tháo ra coi như mất root) để user xem lại.
- M6A đóng có điều kiện: NEEDS-CONFIRM [manual] — M6A AC-27 (27.f: job `action` `uses: ./` xanh trên GitHub Actions, có step summary + artifact `report.html`; cần push repo lên GitHub), M6A AC-23 (23.e: settings không có `language` + ngôn ngữ hệ thống tiếng Việt → Export HTML report có `<html lang="vi">`). Còn: trần load 100 VU/500 req/s/10 phút + `--no-limits` chờ user duyệt.
- M5A đóng có điều kiện: NEEDS-CONFIRM [manual] chờ user kiểm tay trên macOS (`pnpm tauri dev`) — M5A AC-19 (19.e gợi ý `pm.`, 19.f Cmd+S lưu script), M5A AC-21 (21.b tab Tests đỏ khi lỗi), M5A AC-22 (22.d/e Return/Esc hộp thoại trust, 22.f Review Scripts…), M5A AC-23 (23.a-e nhãn not trusted + Trust…/Revoke ở cửa sổ Workspaces), M5A AC-27 (27.d demo workspace clone thật) — checklist ở `phases/M5A-scripts/M5A-VERIFICATION.md`; phần tự động đều PASS. Còn lại P3: N1 import lỗi sau untrust không phát settings://changed, N2 cap 10.000 pm.test/ghi → script.memory (cần docs), N3 get bỏ qua biến folder sau unset env; test layout trùng (rust-tests.md), send.rs lớn, docs người dùng scripts/trust.
- M4C đóng có điều kiện: NEEDS-CONFIRM [manual] chờ user kiểm tay trên macOS (`pnpm tauri dev`) — M4C AC-14 (Choose Files…/Choose Folder… mở NSOpenPanel), M4C AC-15 (kéo-thả thật từ Finder: overlay, thả mở sheet Import, thả vào sheet đang mở, guard), M4C AC-16 (submenu native `Export as` + hộp lưu HAR/OpenAPI/Postman, Cancel, Docs Export); checklist ở `phases/M4C-interop/M4C-VERIFICATION.md` § Manual checklist. P3 chấp nhận (D43): tên env `Local (2)` khi bỏ tick env trùng; `import_preview_paths` nhận thư mục bất kỳ từ WebView. Filter `demo` của AC-20 yếu — dùng `ac20`.
- M4B đóng có điều kiện: NEEDS-CONFIRM [manual] chờ user kiểm tay trên macOS — M4B AC-13 (13.g: Change… thư mục dữ liệu → app tự khởi động lại, dữ liệu sang thư mục mới), M4B AC-19 (19.j: hộp chọn thư mục native, Show in Finder). Phần tự động PASS. Còn (không chặn): viền trắng 7 px của sidebar che mép trái vùng nội dung.
- M4R đóng có điều kiện: NEEDS-CONFIRM [manual] chờ user kiểm tay trên macOS — M4R AC-08 (Trash/Undo), M4R AC-12 (menu native), M4R AC-13 (đèn giao thông/vibrancy/kéo toolbar), M4R AC-24 (cửa sổ Settings), M4R AC-28 (inactive + so ảnh), M4R AC-30 (Put Back), M4R AC-31 (cửa sổ Workspace Settings); checklist ở `phases/M4R-ui-redesign/M4R-VERIFICATION.md` § NEEDS-CONFIRM.
- M4R còn: cảnh báo a11y `aria-activedescendant` trên `<button>` (SectionTabs, LeakFix); test `acceptance_m3b/auth.rs:940` để lại `outside.pem` trong TMPDIR; lỗi cuộn cửa sổ D71 chưa tái hiện được nguyên nhân gốc (đã khoá cuộn ở gốc). · M5B P3 còn: mutation đảo data/`--var` phía script sống sót (prelude đọc hàng data trước), 1 test gánh cả che arg lỗi + URL item lỗi.
- NEEDS-CONFIRM M1 AC-19 (19.i): đường dẫn kiểu Windows `..\outside` chỉ chạy trên Windows — CI xác nhận: CI `windows-latest` lần kế · NEEDS-CONFIRM M1 AC-26 (gõ được URL bar < 1 s khi mở nguội): cần màn hình mở; flush cache cần sudo — user xác nhận: mở bản release, đọc dòng `startup_ms=` trên stderr
- Chụp ảnh native: shell omp KHÔNG có Screen Recording dù Ghostty đã được cấp → chạy `scripts/shot-window.sh` qua Terminal.app (`open -g -a Terminal x.command`); màn hình phải mở khóa
- NEEDS-CONFIRM M2 AC-16: trên bản release, chuột phải → "Open Link" ở link mô tả không điều hướng cửa sổ; preview HTML response vẫn hiện (guard cho `about:srcdoc`) — MockRuntime không chạy điều hướng thật · NEEDS-CONFIRM M2 AC-23 (23.e/23.f): VoiceOver đọc palette/tab/cây/console/số kết quả; toàn app dùng bằng bàn phím, focus ring thấy, không bẫy focus · NEEDS-CONFIRM M2 AC-24 (24.f): chữ trên sidebar trong suốt đọc được với wallpaper sáng và tối · NEEDS-CONFIRM M2 AC-26 (26.h): cửa sổ phụ giống `main` (titlebar overlay, traffic lights, vibrancy, theme) · NEEDS-CONFIRM M2 AC-27 (27.i): 2 cửa sổ thật — đóng 1 cái không ảnh hưởng cái kia; sửa file workspace A không làm mới cây B · NEEDS-CONFIRM M2 AC-28 (28.g): kéo tab ra ngoài cửa sổ → cửa sổ mới giữ tab; Escape khi đang kéo native → tab ở yên (review C2-1) · NEEDS-CONFIRM M2 AC-30 (30.g): bản release 2 cửa sổ mở nguội < 1 s, RAM rảnh < 150 MB
- NEEDS-CONFIRM M3B AC-02 (02.i) keychain OS thật · AC-09 (09.n) đăng nhập OAuth trình duyệt thật · AC-17 (17.i) proxy hệ thống thật — user, bản release · NEEDS-CONFIRM M3B phần nhìn light/dark: AC-05 (05.g) dialog secret/unlock · AC-10 (10.g) tab Auth + panel OAuth2 · AC-16 (16.d) dialog Cookies · AC-19 (19.c) Settings → Network · AC-21 (21.f) highlight leak — user, bản release
- NEEDS-CONFIRM M4 AC-07 (07.j) import collection + env Postman thật của team · AC-09 (09.f) chạy snippet Python với server thật · AC-14 (14.g) phần nhìn dialog Import/Snippet light/dark — user, bản release (user chấp nhận đóng có điều kiện 2026-12-09)

## Log
- 2026-12-15 M10 plan --auto: 3 scout → writer → plan-review 4 lens (NEEDS-FIX) → vòng 2 (NEEDS-FIX nhỏ) → sửa → READY auto; 21 task/30 AC; go bắt đầu. T0b ✓ (ab3a4836 UI acceptance), T1 ✓ (d8e83bbe contract base + sendrook-git skeleton, gix 0.91), T5 ✓ (5bb8fdfb loader ours-side). Bẫy: module test mới chưa có `mod` → verify lọc 0 test xanh, engine_red từ chối; đừng đưa lib.rs vào [red:] (guard chặn khi impl sửa nó).
- 2026-12-15 M10 go: T2 T3 T4 (gix status/read, git CLI) ✓, T6 (status/marks/refresh/watcher; watcher phát event khi file đã đọc đổi trên đĩa dù model bằng) ✓, T6b git_init ✓, T10 IPC/window/menu/capabilities ✓, T0a acceptance engine+app ✓. AC-11.c chuyển sang T7 (cần thân git_stage/commit).

- 2026-11-15..16 M0 (digest): T1–T9 + converge T10–T19 (6108073..ce5f984 + converge); SHIPPED 14/14 AC, phase_gate DONE, bản đồ `docs/knowledge/` tạo mới; chi tiết ở M0-VERIFICATION.md
- 2026-11-16..12-09 (digest): rà soát thêm UC39–UC50; M3B/M4/M4R plan (M4 tách M4/M4B/M4C, M4R 32 AC/38 task) — chi tiết ở CONTEXT/VERIFICATION từng phase
- 2026-11-16 M1 (digest): plan --auto 26 AC/23 task → go 6b89ebe..4dae625 → ship vòng 0 14/26 → converge 2 vòng → SHIPPED có điều kiện, user xác nhận [manual] trên bản release; chi tiết ở M1-VERIFICATION.md. · 2026-11-16 M1B (digest): plan --auto 19 AC/15 task → go T0–T20 + TZ → ship --auto converge 2 vòng (T21–T28) → user xác nhận 4 [manual] → SHIPPED 21/21, phase_gate DONE · 2026-11-16..17 M2 (digest): plan --auto 30 AC/21 task → go T0–T21+TZ → ship vòng 0 15/30 → converge 2 vòng (T22–T34) → CONDITIONAL (7 NEEDS-CONFIRM [manual] ở Blockers); chi tiết M2-VERIFICATION.md · 2026-11-17..18 M3 (digest): go T0–T18+TZ (1a0ecd9..e6cf32a) → ship vòng 0 8/18 → converge 3 vòng (T19–T31, 18e4574..ba473d2) → SHIPPED 18/18, phase_gate DONE; P3 mở ở M3-VERIFICATION.md "Còn mở"
- 2026-12-11 M4B (digest): plan --auto 23 AC → go T0–T13 + TZ (d129afd..) → ship converge 1 T14–T21 → 21/23 PASS + 2 NEEDS-CONFIRM, đóng có điều kiện (cfac1df); chi tiết M4B-VERIFICATION.md
- 2026-12-11..12 M4C (digest): plan --auto 21 AC/17 task → go T0–T15 + TZ (56dadc4..fabfde0) → ship --auto: 3 reviewer (2 P2 + 12 P3) + tester vòng 0 21/21 mutation → converge 1 T16–T20 + TZ2 (20ecd7f..f327082) → 18/21 PASS + 3 NEEDS-CONFIRM [manual]; ROADMAP [x] có điều kiện; chi tiết M4C-VERIFICATION.md
- 2026-12-12 M5A digest: plan 4e56214 (29 AC, 19 task) → go T0–T21+TZ (TZ 15/15, sau khi dọn build cache trỏ worktree đã xoá) → ship: 3 reviewer + 3 tester, AC-23/AC-16 FAIL trên app thật → converge T22–T26 + TZ2 15/15, re-review 20/20 RESOLVED → đóng có điều kiện (AC-19/21/22/23/27 [manual], user review sau). Quyết định D90–D94, ngoặc kép cong tiêu đề trust, màn scripts-tests-fail.
- 2026-12-12..13 M5B (digest): plan 22 AC/10 task → go --auto T0–T8+TZ (d7fda4a..404415e) → UI D39 49fe68e → ship: vòng 0 20/22 (AC-14 test không đo che header/arg, AC-20 send --format json lỗi setup không in JSON + lộ Set-Cookie) → converge 1 T12–T16 (d7611f7..b3984b3, T17 gộp vào T12) → 22/22 PASS; chi tiết M5B-VERIFICATION.md
- 2026-12-14 M8A (digest): plan 25 AC/20 task → go --auto T0a–T17 (dc3b97d6..f6ace7ea, dev tự lái engine) → ship 3 review → converge T18 (8ac0263a) → TZ (26ee50ef) → 21 PASS + 4 NEEDS-CONFIRM; chi tiết M8A-VERIFICATION.md
- 2026-12-14..15 M8B (digest): plan --auto 28 AC/26 task (3 scout, plan-review 4 lens) → go T0a–T22 + TZ (39983354..) → ship 3 reviewer → converge 1 T23–T26 + harness listener fixes → converge 2 T27 → CONDITIONAL 22 PASS + 6 NEEDS-CONFIRM; chi tiết M8B-VERIFICATION.md
- 2026-12-15 M9 tách M9A/M9B · M9A plan --auto: 2 scout → writer 34 AC → plan-review 4 lens (16 P1 sửa hết; tách T6b/T8b, thêm T13a → 24 task) → phase_gate plan exit 0 (2c1d90ec) → engine_plan; brief `.cache/ckit/m9a-dev-brief.md`; go: T1 + T4 đang chạy


- 2026-12-15 M9A (digest): go 24 task (T8/T10 red tắt sau 5×/3× "incomplete") → TZ 33/33 (lần 3: D36 mask D65, ac15_g flake M1) → ship 3 reviewer + tester → converge 1 T28–T34 + TZ2 → CONDITIONAL 32 PASS + 2 NEEDS-CONFIRM.
- 2026-12-15 M9B (digest): plan 34 AC/21 task (2 scout, plan-review 4 lens 13 P1 sửa hết) → go 21 task + TZ (lần 2: ac25_c test gọi mock_list từ main; evidence stale vì cli.ftl) → ship → converge 1 (6 task) → TZ2 34/34 → CONDITIONAL.
## Session Continuity
- 2026-12-15 M9B SHIPPED có điều kiện `74b1cc08..HEAD`: 33 PASS + 1 NEEDS-CONFIRM [manual] (AC-32.f chrome native); ship 3 reviewer + tester → converge 1 T22–T27 + TZ2 (P1: example body ngoài workspace); D36/D37; chi tiết M9B-VERIFICATION.md, USER-REVIEW.md.
- 2026-12-15 M9A SHIPPED có điều kiện `2c1d90ec..HEAD`: 32 PASS + 2 NEEDS-CONFIRM [manual] (AC-23.h menu native ⌘S/⌘Z, AC-32.e chrome cửa sổ); chi tiết M9A-VERIFICATION.md, USER-REVIEW.md. Tiếp: M9B plan --auto.
- 2026-12-15 M8B SHIPPED có điều kiện `39983354..HEAD`: 22 PASS + 6 NEEDS-CONFIRM (03.h, 09.j, 20.j, 23.j [manual]; 12.e F11; 26.a workspace-trust 97.99 %); ship 3 reviewer → converge 1 T23–T26 (1 P1 bảo mật: header khác origin khi nạp WSDL) → TZ đỏ chập chờn 2 lần do harness (listen Tauri treo, frame M8A) → sửa harness → TZ 27/27 → mutation 10/11 → converge 2 T27 → phase_gate CONDITIONAL.
- 2026-12-14 M8A SHIPPED có điều kiện `a8af5f95..26ee50ef`: 21 PASS + 4 NEEDS-CONFIRM [manual] (AC-03.h submenu native, AC-05.j Hasura/Apollo wss thật, AC-09.i Socket.IO sau proxy công ty, AC-22.f soát vi bằng mắt). Dev tự chạy engine loop (brief mục 2/6/10/11), song song 6, sweep workspace nền bắt lỗi chéo sớm (ftl, stack overflow Box::pin prepare). Converge T18 + sửa trong gate (race subscription, ToggleChip, pin allow-session-emit). Hợp đồng sửa: AC-15.c authorization `***`; graphql_ws.url giữ params + auth query.
- 2026-12-14 M7B SHIPPED có điều kiện `63715fb3..HEAD`: 20 PASS + 5 NEEDS-CONFIRM [manual]; ship 3 reviewer song song với gate → converge 1 T21–T23 (1 P1 bảo mật: secret của mcp_call sau Connect lộ vào history); TZ bắt lỗi khoá emit M7A (khoá theo app), PATH đăng nhập về lệnh hợp đồng (D77), AC-13.j lệch dấu log (D78), miette crate-local (D79). Chi tiết M7B-VERIFICATION.md.
- 2026-12-14 M7A SHIPPED có điều kiện `b6eda271..f9385027`: 22 PASS + 6 NEEDS-CONFIRM [manual] (AC-07/11/20/21/23/26); ship: 3 reviewer + tester (mutation 14/15) → converge 1 T24–T30 (mask, SSE cap, session cleanup, op name Postman, UI draft kind, emit lock M7A-D68); docs/knowledge + CHANGELOG. Kế: M7B plan --auto (UC24 gRPC, UC50 MCP), chạy tiếp tới hết ROADMAP theo chỉ thị user.
- Chế độ (user, 2026-12-13 trong M7A go): xong M7 (M7A→M7B) thì chạy tiếp `--all --auto` tới hết ROADMAP. Điểm không tự quyết được → spawn agent model/thinking cao hơn (`ba`/`reviewer` @slow, effort high) quyết; vẫn không được → ghi NEEDS-CONFIRM vào `agents/planning/sendrook/USER-REVIEW.md` cho user xem sau, đi tiếp phần còn lại.

Stopped at: M8B shipped có điều kiện (ROADMAP [x]); tiếp M9 plan --auto. Bẫy mới (M8B): cổng chạy cả workspace có thể chập chờn — `listen` Tauri treo (harness phải xác nhận listener sống), frame fixture phải `eventually`; verify lib test của `sendrook-soap` cần `--all-features` (không thì lọc 0 test vẫn xanh). Bẫy cũ: `engine_ready limit` tính cả task đang chạy; agent sửa test có thể ghi đè evidence phase cũ (`responsive.js` mặc định ghi M4R) — luôn truyền `--evidence`; `prettier --write` không có config đổi nháy đơn → kép, chỉ format dòng mình sửa.
Chế độ (user, 2026-12-14): chạy `--all --auto` tới hết ROADMAP; điểm không tự quyết → subagent model/thinking cao hơn; vẫn không được → ghi `USER-REVIEW.md`. Chạy song song tối đa (review ship cùng lúc với gate, research phase sau sớm) để user không phải chờ.
Chế độ (user, 2026-12-14 trong M8B plan): xong M8B thì chạy tiếp mọi phase còn lại (`--all --auto`), không dừng hỏi.
Next: M10 go đang chạy (wave 2: T0a T2 T3 T4 T6b T10) -> T6 T11 -> T7 T9 T12 T13 -> T8 T14 -> T15 T17 -> T16 -> TZ -> ship

<!-- RESUME RULE: session mới đọc STATE xong PHẢI verify Contract bằng ground-truth
     trước khi code tiếp: `codegraph query "<symbol>"` / `xd://mcp__codebase_memory_mcp_search_graph`
     các symbol trong Contract (tồn tại thật?) + `xd://mcp__codebase_memory_mcp_detect_changes` (code đổi gì từ session
     trước). State ghi ý định, code ghi sự thật — lệch nhau thì tin code, sửa STATE. -->
<!-- DONE RULE: kết thúc phase = rewrite STATE (Position/Decisions/Contract/Files/Next)
     TRƯỚC khi báo done. Chưa rewrite = phase chưa xong. -->
