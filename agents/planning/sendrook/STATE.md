---
gsd_state_version: '1.0'
feature: sendrook
ticket: ""
branch: ""
status: planning
active_phase: "M7B"
next_action: plan-phase
next_phases: ["M7B","M8"]
progress:
  total_phases: 23
  completed_phases: 16
  percent: 70
last_updated: "2026-12-14"
---

# State — Sendrook
> Bộ nhớ sống. Đọc ĐẦU TIÊN mỗi session. Giữ < 100 dòng — DIGEST không archive.
> Frontmatter ràng buộc parser: `---` ở ký tự đầu file · KHÔNG comment trong `progress:` · `next_phases` single-line `["M1"]`.

## Project Reference

See: agents/planning/sendrook/PROJECT.md · ROADMAP: agents/planning/sendrook/ROADMAP.md
**Core value:** API client local-first, mở < 1s, collection git-friendly, cùng engine Rust cho GUI và CLI/CI.
**Current focus:** M6B-automation-gui — cửa sổ LoadTest, monitor theo lịch, lịch sử run (UC52 GUI, UC63); M6A đã ship có điều kiện 2026-12-13.

## Current Position

Phase: M7A-graphql-realtime — M0…M6B shipped (M1, M2, M3B, M4, M4R, M4B, M4C, M5A, M6A, M6B có điều kiện)
Plan: `M7B-01-PLAN.md` — 25 AC / 23 task (T0a, T0b, T1–T20, TZ), base 63715fb; discuss `phases/M7B-grpc-mcp/research/discuss.md` (D27–D46, auto-decided via discuss); phase_gate plan exit 0
Status: planning — M7B-grpc-mcp plan --auto (M7A SHIPPED có điều kiện 2026-12-14)
Prev: M7A plan --auto (user chạy `/feature --auto` 2026-12-13 → bỏ lệnh dừng sau M6B; M7 tách M7A-graphql-realtime → M7B-grpc-mcp, auto-decided via discuss, `phases/M7-protocols/research/discuss.md`)
Last activity: 2026-12-13 — M5C ship: 3 reviewer + 2 tester → converge 1 (T18–T21) → 32/32 PASS, phase_gate DONE

## Accumulated Context

### Decisions (append, 3-5 cái gần nhất; full ở PROJECT.md — ghi CẢ lý do)
- M0: Cargo workspace, core tách UI — GUI/CLI dùng chung engine
- M0: lưu YAML 1 request/file — git diff được
- M1: Tauri 2 + Svelte 5 + CodeMirror 6 — editor code có sẵn, nhẹ hơn Electron
- M5: rquickjs — chạy script Postman JS cũ
- M0: HTTP hyper + tokio-rustls thay reqwest — đo timing từng chặng, giữ header chính xác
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
- M0: crates/{model,workspace,http,engine,cli}/**, Cargo.toml, deny.toml, .github/workflows/ci.yml, README.md — commit 6108073..ce5f984
- M2: crates/{model,workspace,engine}/**, app/src-tauri/{src,tests}, app/ui/src/** + tests/acceptance/m2, docs/knowledge/{modules/{engine,app}.md,flows/detach-tab.md} — commit 4737ed1..0476fae (+ docs close)
- M1B: app/ui/src/** (styles, components, cm theme), app/ui/tests/**, app/src-tauri/{src,tests,tauri.conf.json,capabilities}, docs/knowledge/modules/ui.md, scripts/shot-window.sh — commit 46baf2c..5c70b64
- M3: crates/{model,template,engine,http,cli}/**, app/src-tauri/{src,tests,capabilities}, app/ui/src/** + tests/acceptance, docs/knowledge/modules/{engine,template,model}.md, AGENTS.md — commit b87c30f..ba473d2
- M3B: crates/{model,auth,workspace,http,template,engine,cli,import}/**, app/src-tauri/{src,tests,capabilities}, app/ui/src/** + tests/acceptance/m3b, locales/**, docs/knowledge/**, ARCHITECTURE.md, CHANGELOG.md — commit 7073e49..5f779e9 (+ docs ed5b862)
- M4C: crates/{model,import,engine,cli}/**, app/src-tauri/{src,tests,capabilities}, app/ui/src/** + tests/acceptance/m4c, locales/**, tools/fidelity, docs/knowledge/**, CHANGELOG.md — commit 56dadc4..f327082

### Blockers/Concerns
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

- 2026-11-15..16 M0 (digest): T1–T9 + converge T10–T19 (6108073..ce5f984 + converge); SHIPPED 14/14 AC, phase_gate DONE, bản đồ `docs/knowledge/` tạo mới; chi tiết ở M0-VERIFICATION.md
- 2026-11-16..12-09 (digest): rà soát thêm UC39–UC50; M3B/M4/M4R plan (M4 tách M4/M4B/M4C, M4R 32 AC/38 task) — chi tiết ở CONTEXT/VERIFICATION từng phase
- 2026-11-16 M1 (digest): plan --auto 26 AC/23 task → go 6b89ebe..4dae625 → ship vòng 0 14/26 → converge 2 vòng → SHIPPED có điều kiện, user xác nhận [manual] trên bản release; chi tiết ở M1-VERIFICATION.md. · 2026-11-16 M1B (digest): plan --auto 19 AC/15 task → go T0–T20 + TZ → ship --auto converge 2 vòng (T21–T28) → user xác nhận 4 [manual] → SHIPPED 21/21, phase_gate DONE · 2026-11-16..17 M2 (digest): plan --auto 30 AC/21 task → go T0–T21+TZ → ship vòng 0 15/30 → converge 2 vòng (T22–T34) → CONDITIONAL (7 NEEDS-CONFIRM [manual] ở Blockers); chi tiết M2-VERIFICATION.md · 2026-11-17..18 M3 (digest): go T0–T18+TZ (1a0ecd9..e6cf32a) → ship vòng 0 8/18 → converge 3 vòng (T19–T31, 18e4574..ba473d2) → SHIPPED 18/18, phase_gate DONE; P3 mở ở M3-VERIFICATION.md "Còn mở"
- 2026-12-11 M4B (digest): plan --auto 23 AC → go T0–T13 + TZ (d129afd..) → ship converge 1 T14–T21 → 21/23 PASS + 2 NEEDS-CONFIRM, đóng có điều kiện (cfac1df); chi tiết M4B-VERIFICATION.md
- 2026-12-11..12 M4C (digest): plan --auto 21 AC/17 task → go T0–T15 + TZ (56dadc4..fabfde0) → ship --auto: 3 reviewer (2 P2 + 12 P3) + tester vòng 0 21/21 mutation → converge 1 T16–T20 + TZ2 (20ecd7f..f327082) → 18/21 PASS + 3 NEEDS-CONFIRM [manual]; ROADMAP [x] có điều kiện; chi tiết M4C-VERIFICATION.md
- 2026-12-12 M5A digest: plan 4e56214 (29 AC, 19 task) → go T0–T21+TZ (TZ 15/15, sau khi dọn build cache trỏ worktree đã xoá) → ship: 3 reviewer + 3 tester, AC-23/AC-16 FAIL trên app thật → converge T22–T26 + TZ2 15/15, re-review 20/20 RESOLVED → đóng có điều kiện (AC-19/21/22/23/27 [manual], user review sau). Quyết định D90–D94, ngoặc kép cong tiêu đề trust, màn scripts-tests-fail.
- 2026-12-12..13 M5B (digest): plan 22 AC/10 task → go --auto T0–T8+TZ (d7fda4a..404415e) → UI D39 49fe68e → ship: vòng 0 20/22 (AC-14 test không đo che header/arg, AC-20 send --format json lỗi setup không in JSON + lộ Set-Cookie) → converge 1 T12–T16 (d7611f7..b3984b3, T17 gộp vào T12) → 22/22 PASS; chi tiết M5B-VERIFICATION.md

- 2026-12-13 M7A T1 ✓ model kind + codes + deps contract (b6eda27, +9143fba wire sse tests); red audit: đổi bố cục test red sang submodule nhỏ (auditor đọc nguyên file, cắt 60 000 ký tự) + spec red kèm `### Hợp đồng chung`
- 2026-12-13 M7A T6 ✓ SSE parser (5f44879) · T4 ✓ format 7 (e89cc5c) · T2 ✓ IPC contract + protocols.ftl (d0f51d0) · T5 ✓ http upgrade/stream (a36bfff; red làm lại sau sửa test Path=/ cookie). Clause sửa: AC-03.h (edit không phát workspace://changed), AC-05.d (secret theo mẫu, không theo giá trị)
- 2026-12-13 M7A T7 ✓ GraphQL send · T8 ✓ introspection · T14 ✓ UI kinds · T3 ✓ fixtures + 4 cặp fidelity. Clause tách: AC-19.f (T18), AC-20.g (T15), AC-20.e → T18. Dev sửa file red sau audit (thứ tự test / kiểu TS / lint allow) → ghi lại red: cất code vào `.cache/ckit/t*-stash/files.tar`, engine_red, giải nén. T9: reconnect chạy lại `prepare` (D41), `Engine::share()` + state bọc `Arc` trong `lib.rs`.
- 2026-12-13/14 M7A T10 ✓ SSE + history phiên · T13 ✓ IPC phiên/schema · T15 ✓ editor GraphQL · T16 ✓ docs explorer (M7A-D63 aside ≥1285 px, D64 interactionDelay 0) · T17 ✓ MessageLog · T18 ✓ editor Realtime (rescue agent sau 4 lần audit; hợp đồng bổ sung testid/Segmented) · T0b ✓ · T20 (converge sớm: ⌘. hủy, lint cú pháp không schema, GraphqlDocs dùng kit Button, sửa harness nghiệm thu). AC-14.f thành [manual] (không có tracing). M7A-D65: sidebar sát mép theo commit user c051fd7d → T19 đo lại vùng mọi cặp fidelity.

## Session Continuity
- 2026-12-14 M7A SHIPPED có điều kiện `b6eda271..f9385027`: 22 PASS + 6 NEEDS-CONFIRM [manual] (AC-07/11/20/21/23/26); ship: 3 reviewer + tester (mutation 14/15) → converge 1 T24–T30 (mask, SSE cap, session cleanup, op name Postman, UI draft kind, emit lock M7A-D68); docs/knowledge + CHANGELOG. Kế: M7B plan --auto (UC24 gRPC, UC50 MCP), chạy tiếp tới hết ROADMAP theo chỉ thị user.
- 2026-12-14 M7A go xong: T23 converge TZ (AC-03.e draft không dirty, log tin nhắn tuyến tính, pin contract/UI); TZ sửa thêm `wait_reporting` (OAuth2 race dưới tải), pin `realtime-log-open` select, gate pathspec `:(glob)`. Kế: `/feature ship --auto` M7A → M7B.
- Chế độ (user, 2026-12-13 trong M7A go): xong M7 (M7A→M7B) thì chạy tiếp `--all --auto` tới hết ROADMAP. Điểm không tự quyết được → spawn agent model/thinking cao hơn (`ba`/`reviewer` @slow, effort high) quyết; vẫn không được → ghi NEEDS-CONFIRM vào `agents/planning/sendrook/USER-REVIEW.md` cho user xem sau, đi tiếp phần còn lại.
- 2026-12-13 M6A SHIPPED có điều kiện `d32e108..1e01596`: 26 PASS + 2 NEEDS-CONFIRM [manual] (AC-27.f GitHub, AC-23.e locale hệ thống); converge T10–T13 (Console khi lấy token OAuth2, host secret, fixture dùng chung); docs/knowledge + flows/load-test.md, flows/github-action.md.

Stopped at: [sau ship M6B, theo góp ý user: c051fd7 gợi ý code trong Scripts hiện đủ dòng, ô method về select gốc macOS, sidebar sát mép không đổ bóng; evidence fidelity/responsive của M6B sẽ stale với các màn có sidebar, chụp lại ở phase sau] M6B shipped 2026-12-13 (CONDITIONAL, ROADMAP [x]); DỪNG theo yêu cầu user để review app (`pnpm -C app/ui tauri dev`), KHÔNG sang M7 cho tới khi user bảo. Bẫy mới: hash nguồn của fidelity/responsive gồm cả file test và `bindings.ts` → mọi sửa sau khi chụp làm evidence stale; đổi doc comment của lệnh phải regenerate bindings (UPDATE_BINDINGS=1).
Chế độ (user, 2026-12-13): DỪNG sau khi ship M6B, mở app (`pnpm -C app/ui tauri dev`) cho user review, KHÔNG sang M7. Trước đó: sau ship M5B chạy `--all --auto` tới hết ROADMAP; điểm cần hỏi → spawn subagent discuss tự quyết (ghi `auto-decided`), không hỏi user. Phase chỉ còn NEEDS-CONFIRM `[manual]`/ngoài tầm → đóng có điều kiện rồi đi tiếp (user cho phép); còn FAIL sau converge → dừng.
Next: M6B go --auto (plan-review 2 vòng đã sửa; D25–D48 writer auto-decided) → ship --auto → M7. NEEDS-CONFIRM dự kiến: AC-14.f sleep/wake, AC-15.f thông báo bản .app.

<!-- RESUME RULE: session mới đọc STATE xong PHẢI verify Contract bằng ground-truth
     trước khi code tiếp: `codegraph query "<symbol>"` / `xd://mcp__codebase_memory_mcp_search_graph`
     các symbol trong Contract (tồn tại thật?) + `xd://mcp__codebase_memory_mcp_detect_changes` (code đổi gì từ session
     trước). State ghi ý định, code ghi sự thật — lệch nhau thì tin code, sửa STATE. -->
<!-- DONE RULE: kết thúc phase = rewrite STATE (Position/Decisions/Contract/Files/Next)
     TRƯỚC khi báo done. Chưa rewrite = phase chưa xong. -->
