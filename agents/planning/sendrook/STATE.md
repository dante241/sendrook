---
gsd_state_version: '1.0'
feature: sendrook
ticket: ""
branch: ""
status: planned
active_phase: "M5B"
next_action: plan-phase
next_phases: ["M5B","M5C","M6"]
progress:
  total_phases: 20
  completed_phases: 11
  percent: 55
last_updated: "2026-12-12"
---

# State — Sendrook

> Bộ nhớ sống. Đọc ĐẦU TIÊN mỗi session. Giữ < 100 dòng — DIGEST không archive.
> Frontmatter ràng buộc parser: `---` ở ký tự đầu file · KHÔNG comment trong `progress:` · `next_phases` single-line `["M1"]`.
> `ticket`/`branch`: TUỲ CHỌN — điền ở `/feature new` nếu user muốn, để trống được. KHÔNG ép ticket/nhánh.

## Project Reference

See: agents/planning/sendrook/PROJECT.md · ROADMAP: agents/planning/sendrook/ROADMAP.md
**Core value:** API client local-first, mở < 1s, collection git-friendly, cùng engine Rust cho GUI và CLI/CI.
**Current focus:** M5A-scripts — plan viết xong 2026-12-12 (`phases/M5A-scripts/M5A-CONTEXT.md` + `M5A-01-PLAN.md`, 29 AC, 19 task T0-T17 + TZ; phase_gate --check plan exit 0; plan-review vòng 1 NEEDS-FIX đã sửa, D70–D89), chờ user duyệt (gate 2) rồi `/feature go`. M5 đã tách: M5A-scripts → M5B-runner-cli → M5C-runner-gui (user chốt 2026-12-12).

## Current Position

Phase: M5B-runner-cli — M0, M1, M1B, M2, M3, M3B, M4, M4R, M4B, M4C, M5A shipped (M1, M2, M3B, M4, M4R, M4B, M4C, M5A có điều kiện)
Plan: chưa có — chạy `/feature plan` M5B
Status: planned
Last activity: 2026-12-12 — M5A đóng có điều kiện (24 PASS · 5 NEEDS-CONFIRM [manual] user review sau · 0 FAIL), converge T22–T26, TZ2 15/15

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

### Files touched (per phase, để resume verify bằng code-intel)
- M0: crates/{model,workspace,http,engine,cli}/**, Cargo.toml, deny.toml, .github/workflows/ci.yml, README.md — commit 6108073..ce5f984
- M2: crates/{model,workspace,engine}/**, app/src-tauri/{src,tests}, app/ui/src/** + tests/acceptance/m2, docs/knowledge/{modules/{engine,app}.md,flows/detach-tab.md} — commit 4737ed1..0476fae (+ docs close)
- M1B: app/ui/src/** (styles, components, cm theme), app/ui/tests/**, app/src-tauri/{src,tests,tauri.conf.json,capabilities}, docs/knowledge/modules/ui.md, scripts/shot-window.sh — commit 46baf2c..5c70b64
- M3: crates/{model,template,engine,http,cli}/**, app/src-tauri/{src,tests,capabilities}, app/ui/src/** + tests/acceptance, docs/knowledge/modules/{engine,template,model}.md, AGENTS.md — commit b87c30f..ba473d2
- M3B: crates/{model,auth,workspace,http,template,engine,cli,import}/**, app/src-tauri/{src,tests,capabilities}, app/ui/src/** + tests/acceptance/m3b, locales/**, docs/knowledge/**, ARCHITECTURE.md, CHANGELOG.md — commit 7073e49..5f779e9 (+ docs ed5b862)
- M4C: crates/{model,import,engine,cli}/**, app/src-tauri/{src,tests,capabilities}, app/ui/src/** + tests/acceptance/m4c, locales/**, tools/fidelity, docs/knowledge/**, CHANGELOG.md — commit 56dadc4..f327082

### Blockers/Concerns
- M5A đóng có điều kiện: NEEDS-CONFIRM [manual] chờ user kiểm tay trên macOS (`pnpm tauri dev`) — M5A AC-19 (19.e gợi ý `pm.`, 19.f Cmd+S lưu script), M5A AC-21 (21.b tab Tests đỏ khi lỗi), M5A AC-22 (22.d/e Return/Esc hộp thoại trust, 22.f Review Scripts…), M5A AC-23 (23.a-e nhãn not trusted + Trust…/Revoke ở cửa sổ Workspaces), M5A AC-27 (27.d demo workspace clone thật) — checklist ở `phases/M5A-scripts/M5A-VERIFICATION.md`; phần tự động đều PASS. Còn lại P3: N1 import lỗi sau untrust không phát settings://changed, N2 cap 10.000 pm.test/ghi → script.memory (cần docs), N3 get bỏ qua biến folder sau unset env; test layout trùng (rust-tests.md), send.rs lớn, docs người dùng scripts/trust.
- M4C đóng có điều kiện: NEEDS-CONFIRM [manual] chờ user kiểm tay trên macOS (`pnpm tauri dev`) — M4C AC-14 (Choose Files…/Choose Folder… mở NSOpenPanel), M4C AC-15 (kéo-thả thật từ Finder: overlay, thả mở sheet Import, thả vào sheet đang mở, guard), M4C AC-16 (submenu native `Export as` + hộp lưu HAR/OpenAPI/Postman, Cancel, Docs Export); checklist ở `phases/M4C-interop/M4C-VERIFICATION.md` § Manual checklist. P3 chấp nhận (D43): tên env `Local (2)` khi bỏ tick env trùng; `import_preview_paths` nhận thư mục bất kỳ từ WebView. Filter `demo` của AC-20 yếu — dùng `ac20`.
- M4B đóng có điều kiện: NEEDS-CONFIRM [manual] chờ user kiểm tay trên macOS — M4B AC-13 (13.g: Change… thư mục dữ liệu → app tự khởi động lại, dữ liệu sang thư mục mới), M4B AC-19 (19.j: hộp chọn thư mục native, Show in Finder). Phần tự động PASS. Còn (không chặn): viền trắng 7 px của sidebar che mép trái vùng nội dung.
- M4R đóng có điều kiện: NEEDS-CONFIRM [manual] chờ user kiểm tay trên macOS — M4R AC-08 (Trash/Undo), M4R AC-12 (menu native), M4R AC-13 (đèn giao thông/vibrancy/kéo toolbar), M4R AC-24 (cửa sổ Settings), M4R AC-28 (inactive + so ảnh), M4R AC-30 (Put Back), M4R AC-31 (cửa sổ Workspace Settings); checklist ở `phases/M4R-ui-redesign/M4R-VERIFICATION.md` § NEEDS-CONFIRM.
- M4R còn: cảnh báo a11y `aria-activedescendant` trên `<button>` (SectionTabs, LeakFix); test `acceptance_m3b/auth.rs:940` để lại `outside.pem` trong TMPDIR; lỗi cuộn cửa sổ D71 chưa tái hiện được nguyên nhân gốc (đã khoá cuộn ở gốc).
- Follow-up P3 từ M0 (không chặn, gom vào plan M1): hoán đổi tên 2 request + save lỗi giữa chừng có thể mất file (`sendrook-workspace::save`); test chuỗi đổi tên chưa ép lỗi giữa chừng; test umask phụ thuộc máy; thiếu test gzip hỏng → `http.body`; symlink trỏ ra ngoài workspace dùng setting mặc định; bản trùng trên Linux với file tay viết hoa trong vòng đổi tên. · Hoãn sang M1: chặn đường dẫn file ra ngoài root → UC67 / AR-86; engine API mở workspace đang đồng bộ — bọc/async trước khi gọi từ Tauri (việc kỹ thuật M1). Workspace trust cho script → UC48 (M5). · NEEDS-CONFIRM (M1 plan, auto): UC32 "thư mục dữ liệu" — M1 chỉ hiện + mở, đổi vị trí dời M4 (M1-CONTEXT Chuyển phase). Follow-up P3 M0 ở trên đã gom vào M1 (T2/T7/T8/T9). · M1 ship (auto): D43 AC-07.f + D42 AC-20.g + AC-26.a không phải "chặn ngoài tầm" mà là thiếu code → converge T28/T29; AC-17.h (D42 ghi "CI Linux chạy" là sai — runtime test `gtk_window` unimplemented) → T30. D44 so tay: escape giống `compose_url`, giữ.
- NEEDS-CONFIRM M1 AC-19 (19.i): đường dẫn kiểu Windows `..\outside` chỉ chạy trên Windows — CI xác nhận: CI `windows-latest` lần kế · NEEDS-CONFIRM M1 AC-26 (gõ được URL bar < 1 s khi mở nguội): cần màn hình mở; flush cache cần sudo — user xác nhận: mở bản release, đọc dòng `startup_ms=` trên stderr
- Chụp ảnh native: shell omp KHÔNG có Screen Recording dù Ghostty đã được cấp → chạy `scripts/shot-window.sh` qua Terminal.app (`open -g -a Terminal x.command`); màn hình phải mở khóa
- NEEDS-CONFIRM M2 AC-16: trên bản release, chuột phải → "Open Link" ở link mô tả không điều hướng cửa sổ; preview HTML response vẫn hiện (guard cho `about:srcdoc`) — MockRuntime không chạy điều hướng thật · NEEDS-CONFIRM M2 AC-23 (23.e/23.f): VoiceOver đọc palette/tab/cây/console/số kết quả; toàn app dùng bằng bàn phím, focus ring thấy, không bẫy focus · NEEDS-CONFIRM M2 AC-24 (24.f): chữ trên sidebar trong suốt đọc được với wallpaper sáng và tối · NEEDS-CONFIRM M2 AC-26 (26.h): cửa sổ phụ giống `main` (titlebar overlay, traffic lights, vibrancy, theme) · NEEDS-CONFIRM M2 AC-27 (27.i): 2 cửa sổ thật — đóng 1 cái không ảnh hưởng cái kia; sửa file workspace A không làm mới cây B · NEEDS-CONFIRM M2 AC-28 (28.g): kéo tab ra ngoài cửa sổ → cửa sổ mới giữ tab; Escape khi đang kéo native → tab ở yên (review C2-1) · NEEDS-CONFIRM M2 AC-30 (30.g): bản release 2 cửa sổ mở nguội < 1 s, RAM rảnh < 150 MB
- NEEDS-CONFIRM M3B AC-02 (02.i) keychain OS thật · AC-09 (09.n) đăng nhập OAuth trình duyệt thật · AC-17 (17.i) proxy hệ thống thật — user, bản release · NEEDS-CONFIRM M3B phần nhìn light/dark: AC-05 (05.g) dialog secret/unlock · AC-10 (10.g) tab Auth + panel OAuth2 · AC-16 (16.d) dialog Cookies · AC-19 (19.c) Settings → Network · AC-21 (21.f) highlight leak — user, bản release
- NEEDS-CONFIRM M4 AC-07 (07.j) import collection + env Postman thật của team · AC-09 (09.f) chạy snippet Python với server thật · AC-14 (14.g) phần nhìn dialog Import/Snippet light/dark — user, bản release (user chấp nhận đóng có điều kiện 2026-12-09)

## Log

- 2026-11-15..16 M0 (digest): T1–T9 + converge T10–T19 (6108073..ce5f984 + converge); SHIPPED 14/14 AC, phase_gate DONE, bản đồ `docs/knowledge/` tạo mới; chi tiết ở M0-VERIFICATION.md
- 2026-11-16 Rà soát tính năng: thêm UC39–UC50 vào v1 (M3: UC39–44, M4: UC45–46, M5: UC47–49, M7: UC50) + 6 mục v2; M3 lớn — cân nhắc tách khi plan · 2026-11-16 Gom v2 vào v1: UC51–UC66, thêm phase M6/M8/M9/M10/M11/M12 (14 phase), ARCHITECTURE §16 (plugin/AI/mock/MCP/git)
- 2026-11-16 M1 (digest): plan --auto 26 AC/23 task → go 6b89ebe..4dae625 → ship vòng 0 14/26 → converge 2 vòng → SHIPPED có điều kiện, user xác nhận [manual] trên bản release; chi tiết ở M1-VERIFICATION.md. · 2026-11-16 M1B (digest): plan --auto 19 AC/15 task → go T0–T20 + TZ → ship --auto converge 2 vòng (T21–T28) → user xác nhận 4 [manual] → SHIPPED 21/21, phase_gate DONE · 2026-11-16..17 M2 (digest): plan --auto 30 AC/21 task → go T0–T21+TZ → ship vòng 0 15/30 → converge 2 vòng (T22–T34) → CONDITIONAL (7 NEEDS-CONFIRM [manual] ở Blockers); chi tiết M2-VERIFICATION.md · 2026-11-17..18 M3 (digest): go T0–T18+TZ (1a0ecd9..e6cf32a) → ship vòng 0 8/18 → converge 3 vòng (T19–T31, 18e4574..ba473d2) → SHIPPED 18/18, phase_gate DONE; P3 mở ở M3-VERIFICATION.md "Còn mở"
- 2026-11-18 M3B plan --auto: 3 research (secrets/auth/net) → writer CONTEXT 22 AC + PLAN 26 task (tầng 2·4·4·8·5·1·2), D1–D29 auto; plan-review vòng 1 NEEDS-FIX 6 P1 → sửa; vòng 2 3 sửa nhỏ → READY; phase_gate plan exit 0. Auto-duyệt (thay gate 2) (e5193df) · 2026-11-18 M3B go (digest): T0–T24 + TZ, engine 26/26 (7073e49..8f7846c); quyết định auto + nợ đã biết ở M3B-VERIFICATION.md · 2026-12-08 M3B ship --auto: vòng 0 3 reviewer + 3 tester (worktree riêng, mutation) → 9 PASS · 7 NC · 6 FAIL (AC-03/07/09/10/18/22) → converge 1 T25–T32 (374fe1e..816577f, re-review 19/19 RESOLVED) → converge 2 T33/T34 (ad80984..5f779e9) → TZ3 11/11 xanh → 14 PASS · 8 NEEDS-CONFIRM [manual] · 0 FAIL; phase_gate CONDITIONAL; user chấp nhận → ROADMAP [x] có điều kiện. Cross-model review: không có model khác
- 2026-12-08 M4 plan --auto: discuss tách 3 phase (M4/M4B/M4C, R13: ROADMAP/REQUIREMENTS/PROJECT/STATE) + 3 research (import/export/history) → writer CONTEXT 15 AC + PLAN 20 task; plan-review vòng 1 NEEDS-FIX 4 P1 (caller cutover, `-u`→Auth vỡ M1, che trùng `***` auth, env cho export_snippet) → sửa; vòng 2 READY; phase_gate plan exit 0. Tự duyệt · 2026-12-08 M4 go --auto (digest): engine 20/20, 15/15 AC có evidence (TZ verify 15 check xanh). Commit 6064483..6de49d9: T1 6064483 · T4 0a6ac55 · T5 304e012 · T2 96acb76 · T6 d41b181 · T9 a0123fa · T3 1123e4b · T0 1e2667f · T7 5e6e255 · T8 4afdf31 · T11 18a1eba · T10 18139dc · T12 fc4e94c · T13 e522d92 · T14 879ec12 · T16 43811ad · T15 2810972 · T17 bf719f6 · T18 7ea00f2 · TZ 6de49d9. engine_red: T5/T8/T16 ESCALATE → rescue viết lại test. Quyết định auto: AC-08.b transport form mã hoá space `%20` (trước `+`; `sendrook-http` body.rs, test `send_body` cập nhật); snippet text không kèm `\n` cuối, CLI thêm đúng 1 (AC-13.d, 77 golden bless lại); `detect` format lowercase (AC-04.h); `-d` payload form-encoded → body form (round-trip AC-08.d); TZ: tester sửa 2 test trái spec (ac14_a commit id cũ, ac14_f thiếu args D10) + 3 lint · 2026-12-08 M4 ship --auto: vòng 0 3 reviewer + 3 tester (worktree `.cache/ckit/ship/wt-*`, 100+ mutation) → 7 PASS · 8 FAIL (AC-01/03/06/08/10/11/12/13) → test bổ sung 17f6cd0 → converge 1 T19–T24 (993946c..d443b42, re-review 13/13 RESOLVED + N1 P2 mới) → converge 2 T25–T26 (383d394..f690551, re-review 5/5 RESOLVED) → cổng toàn bộ xanh (146 target cargo + UI) → 12 PASS · 3 NEEDS-CONFIRM [manual] · 0 FAIL; phase_gate CONDITIONAL; `--auto` không tự đóng → ROADMAP giữ [~]. Cross-model review: không có model khác. Quyết định auto: Insomnia `_id` trùng chỉ nhập lần đầu; OpenAPI cảnh báo `import.example_truncated` (ngân sách 10 000 node + chạm giới hạn sâu); Postman export ghi `protocolProfileBehavior`/`tokenRequestParams`, còn lại `export.field_dropped`; toast warning giữ tới khi đóng · 2026-12-09 M4 đóng có điều kiện (user chấp nhận): ROADMAP [x] (NEEDS-CONFIRM AC-07, AC-09, AC-14), Phase log `6064483..f690551`, bản đồ `docs/knowledge/` + CHANGELOG cập nhật. User chốt redesign UI: phase mới M4R-ui-redesign chen trước M4B (ROADMAP + graph); bộ thiết kế chuyển vào `docs/design/sendrook-ui/`. Quyết định user: phạm vi = vẽ lại mọi màn hình đã có M0–M4 (bố cục + hành vi đã chốt trong UI-HANDOFF §5), artboard tính năng chưa làm là chuẩn UI cho phase đó; áp dụng env ở status bar (⌃E), thông báo status bar + thẻ lỗi, xoá vào Trash + Undo, Settings có hiệu lực ngay, bộ chuyển sidebar (History ẩn tới M4B), icon Lucide; token đổi sang tên `mac.css` (`--bg`/`--fg`…) thay toàn bộ `--color-*`
- 2026-12-09 M4R plan: 2 research (bản đồ UI hiện có ↔ artboard, token cũ ↔ `mac.css` + contrast) → writer CONTEXT + PLAN → plan-review vòng 1 NEEDS-FIX (5 P1 · 9 P2 · 5 P3) → sửa → vòng 2 READY (orchestrator sửa T22 deps + `lang` fixture) → gate 2 user: kính mô phỏng theo thiết kế (sửa PRODUCT.md), miễn 3:1 cho viền nút có chữ + đường chia, thêm Onboarding + WorkspaceSettings vào phase → 32 AC, 38 task (T0–T36 + TZ, tầng `4·3·1·1·1·8·2·2·5·3·1·2·2·1·1·1`); phase_gate plan exit 0. User duyệt · 2026-12-09 M4R go (đang chạy, --auto): xong T5 `1ff14b8`, T1 (tách thành T1b không red sau 6 lần audit red bị từ chối; worktree T1 bị xoá kèm việc chưa commit, khôi phục từ bản sao `/tmp`), T0, T3, T2, T4 (6/38). Lỗi công cụ ghi vào KNOWLEDGE: unblock split xoá worktree; plan import cắt dải `AC-xx.a–g`. Mọi spec red còn chờ đã được mở rộng đủ mệnh đề.
- 2026-12-11 M4B (digest): plan --auto 23 AC → go T0–T13 + TZ (d129afd..) → ship converge 1 T14–T21 → 21/23 PASS + 2 NEEDS-CONFIRM, đóng có điều kiện (cfac1df); chi tiết M4B-VERIFICATION.md
- 2026-12-11..12 M4C (digest): plan --auto 21 AC/17 task → go T0–T15 + TZ (56dadc4..fabfde0) → ship --auto: 3 reviewer (2 P2 + 12 P3) + tester vòng 0 21/21 mutation → converge 1 T16–T20 + TZ2 (20ecd7f..f327082) → 18/21 PASS + 3 NEEDS-CONFIRM [manual]; ROADMAP [x] có điều kiện; chi tiết M4C-VERIFICATION.md

## Session Continuity

Stopped at: M5A-scripts đóng có điều kiện 2026-12-12 (`4e56214..d880011`, 28 task gồm converge T22–T26; VERIFICATION 24 PASS · 5 NEEDS-CONFIRM [manual] · 0 FAIL). User sẽ review sau: checklist trong `phases/M5A-scripts/M5A-VERIFICATION.md` + D92 (tab Sent giữ wire thật), D93 (trust/revoke chỉ workspace đang mở), D94 (Revoke không "…", không icon khiên), export Postman bỏ khoá phụ `event`, mask script log = đúng tập console.
Next: `/feature plan` M5B-runner-cli (UC20 phần engine, UC21, UC49: `Engine::run_collection`, `sendrook run`, `--trust`, `--format json`, JUnit/JSON, exit code 0/1/2/130). Đọc ROADMAP dòng M5B + contract M5B export, `phases/M5A-scripts/research/scout-engine.md` (phần split M5B).

<!-- RESUME RULE: session mới đọc STATE xong PHẢI verify Contract bằng ground-truth
     trước khi code tiếp: `codegraph query "<symbol>"` / `xd://mcp__codebase_memory_mcp_search_graph`
     các symbol trong Contract (tồn tại thật?) + `xd://mcp__codebase_memory_mcp_detect_changes` (code đổi gì từ session
     trước). State ghi ý định, code ghi sự thật — lệch nhau thì tin code, sửa STATE. -->
<!-- DONE RULE: kết thúc phase = rewrite STATE (Position/Decisions/Contract/Files/Next)
     TRƯỚC khi báo done. Chưa rewrite = phase chưa xong. -->

- 2026-12-12 M5A digest: plan 4e56214 (29 AC, 19 task) → go T0–T21+TZ (TZ 15/15, sau khi dọn build cache trỏ worktree đã xoá) → ship: 3 reviewer + 3 tester, AC-23/AC-16 FAIL trên app thật → converge T22–T26 + TZ2 15/15, re-review 20/20 RESOLVED → đóng có điều kiện (AC-19/21/22/23/27 [manual], user review sau). Quyết định D90–D94, ngoặc kép cong tiêu đề trust, màn scripts-tests-fail.
