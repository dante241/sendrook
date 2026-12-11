---
gsd_state_version: '1.0'
feature: sendrook
ticket: ""
branch: ""
status: executing
active_phase: "M4C"
next_action: converge
next_phases: ["M4C","M5"]
progress:
  total_phases: 18
  completed_phases: 9
  percent: 50
last_updated: "2026-12-11"
---

# State — Sendrook

> Bộ nhớ sống. Đọc ĐẦU TIÊN mỗi session. Giữ < 100 dòng — DIGEST không archive.
> Frontmatter ràng buộc parser: `---` ở ký tự đầu file · KHÔNG comment trong `progress:` · `next_phases` single-line `["M1"]`.
> `ticket`/`branch`: TUỲ CHỌN — điền ở `/feature new` nếu user muốn, để trống được. KHÔNG ép ticket/nhánh.

## Project Reference

See: agents/planning/sendrook/PROJECT.md · ROADMAP: agents/planning/sendrook/ROADMAP.md
**Core value:** API client local-first, mở < 1s, collection git-friendly, cùng engine Rust cho GUI và CLI/CI.
**Current focus:** M4B-history — lập plan (`/feature plan`): crate `sendrook-store` (SQLite + FTS5), history mọi request đã gửi (che secret), tìm kiếm, mở lại, so sánh response, đổi thư mục dữ liệu. M4R vừa ship có điều kiện (7 NEEDS-CONFIRM [manual] ở Blockers).

## Current Position

Phase: M4B-history — M0, M1, M1B, M2, M3, M3B, M4, M4R shipped (M1, M2, M3B, M4, M4R có điều kiện)
Plan: `phases/M4B-history/M4B-CONTEXT.md` (23 AC, D1–D39) + `M4B-01-PLAN.md` (T0–T13 + TZ), user duyệt 2026-12-11
Status: executing — `/feature go` M4B: engine plan nạp 2026-12-11 (15 task); vòng 1 T0/T1/T7/T8 đang dev (worktree)
Last activity: 2026-12-10 — M4R go --auto xong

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

### Files touched (per phase, để resume verify bằng code-intel)
- M0: crates/{model,workspace,http,engine,cli}/**, Cargo.toml, deny.toml, .github/workflows/ci.yml, README.md — commit 6108073..ce5f984
- M2: crates/{model,workspace,engine}/**, app/src-tauri/{src,tests}, app/ui/src/** + tests/acceptance/m2, docs/knowledge/{modules/{engine,app}.md,flows/detach-tab.md} — commit 4737ed1..0476fae (+ docs close)
- M1B: app/ui/src/** (styles, components, cm theme), app/ui/tests/**, app/src-tauri/{src,tests,tauri.conf.json,capabilities}, docs/knowledge/modules/ui.md, scripts/shot-window.sh — commit 46baf2c..5c70b64
- M3: crates/{model,template,engine,http,cli}/**, app/src-tauri/{src,tests,capabilities}, app/ui/src/** + tests/acceptance, docs/knowledge/modules/{engine,template,model}.md, AGENTS.md — commit b87c30f..ba473d2
- M3B: crates/{model,auth,workspace,http,template,engine,cli,import}/**, app/src-tauri/{src,tests,capabilities}, app/ui/src/** + tests/acceptance/m3b, locales/**, docs/knowledge/**, ARCHITECTURE.md, CHANGELOG.md — commit 7073e49..5f779e9 (+ docs ed5b862)

### Blockers/Concerns
- M4B đóng có điều kiện: NEEDS-CONFIRM [manual] chờ user kiểm tay trên macOS — M4B AC-13 (13.g: Change… thư mục dữ liệu → app tự khởi động lại, dữ liệu sang thư mục mới), M4B AC-19 (19.j: hộp chọn thư mục native, Show in Finder). Phần tự động PASS. Còn (không chặn): viền trắng 7 px của sidebar che mép trái vùng nội dung.
- M4R đóng có điều kiện: NEEDS-CONFIRM [manual] chờ user kiểm tay trên macOS — M4R AC-08 (Trash/Undo), M4R AC-12 (menu native), M4R AC-13 (đèn giao thông/vibrancy/kéo toolbar), M4R AC-24 (cửa sổ Settings), M4R AC-28 (inactive + so ảnh), M4R AC-30 (Put Back), M4R AC-31 (cửa sổ Workspace Settings); checklist ở `phases/M4R-ui-redesign/M4R-VERIFICATION.md` § NEEDS-CONFIRM.
- M4R còn: cảnh báo a11y `aria-activedescendant` trên `<button>` (SectionTabs, LeakFix); test `acceptance_m3b/auth.rs:940` để lại `outside.pem` trong TMPDIR; lỗi cuộn cửa sổ D71 chưa tái hiện được nguyên nhân gốc (đã khoá cuộn ở gốc).
- Follow-up P3 từ M0 (không chặn, gom vào plan M1): hoán đổi tên 2 request + save lỗi giữa chừng có thể mất file (`sendrook-workspace::save`); test chuỗi đổi tên chưa ép lỗi giữa chừng; test umask phụ thuộc máy; thiếu test gzip hỏng → `http.body`; symlink trỏ ra ngoài workspace dùng setting mặc định; bản trùng trên Linux với file tay viết hoa trong vòng đổi tên.
- Hoãn sang M1: chặn đường dẫn file ra ngoài root → UC67 / AR-86; engine API mở workspace đang đồng bộ — bọc/async trước khi gọi từ Tauri (việc kỹ thuật M1). Workspace trust cho script → UC48 (M5).
- NEEDS-CONFIRM (M1 plan, auto): UC32 "thư mục dữ liệu" — M1 chỉ hiện + mở, đổi vị trí dời M4 (M1-CONTEXT Chuyển phase). Follow-up P3 M0 ở trên đã gom vào M1 (T2/T7/T8/T9).
- M1 ship (auto): D43 AC-07.f + D42 AC-20.g + AC-26.a không phải "chặn ngoài tầm" mà là thiếu code → converge T28/T29; AC-17.h (D42 ghi "CI Linux chạy" là sai — runtime test `gtk_window` unimplemented) → T30. D44 so tay: escape giống `compose_url`, giữ.
- NEEDS-CONFIRM M1 AC-19 (19.i): đường dẫn kiểu Windows `..\outside` chỉ chạy trên Windows — CI xác nhận: CI `windows-latest` lần kế
- NEEDS-CONFIRM M1 AC-26 (gõ được URL bar < 1 s khi mở nguội): cần màn hình mở; flush cache cần sudo — user xác nhận: mở bản release, đọc dòng `startup_ms=` trên stderr
- Chụp ảnh native: shell omp KHÔNG có Screen Recording dù Ghostty đã được cấp → chạy `scripts/shot-window.sh` qua Terminal.app (`open -g -a Terminal x.command`); màn hình phải mở khóa
- NEEDS-CONFIRM M2 AC-16: trên bản release, chuột phải → "Open Link" ở link mô tả không điều hướng cửa sổ; preview HTML response vẫn hiện (guard cho `about:srcdoc`) — MockRuntime không chạy điều hướng thật
- NEEDS-CONFIRM M2 AC-23 (23.e/23.f): VoiceOver đọc palette/tab/cây/console/số kết quả; toàn app dùng bằng bàn phím, focus ring thấy, không bẫy focus
- NEEDS-CONFIRM M2 AC-24 (24.f): chữ trên sidebar trong suốt đọc được với wallpaper sáng và tối
- NEEDS-CONFIRM M2 AC-26 (26.h): cửa sổ phụ giống `main` (titlebar overlay, traffic lights, vibrancy, theme)
- NEEDS-CONFIRM M2 AC-27 (27.i): 2 cửa sổ thật — đóng 1 cái không ảnh hưởng cái kia; sửa file workspace A không làm mới cây B
- NEEDS-CONFIRM M2 AC-28 (28.g): kéo tab ra ngoài cửa sổ → cửa sổ mới giữ tab; Escape khi đang kéo native → tab ở yên (review C2-1)
- NEEDS-CONFIRM M2 AC-30 (30.g): bản release 2 cửa sổ mở nguội < 1 s, RAM rảnh < 150 MB
- NEEDS-CONFIRM M3B AC-02 (02.i) keychain OS thật · AC-09 (09.n) đăng nhập OAuth trình duyệt thật · AC-17 (17.i) proxy hệ thống thật — user, bản release
- NEEDS-CONFIRM M3B phần nhìn light/dark: AC-05 (05.g) dialog secret/unlock · AC-10 (10.g) tab Auth + panel OAuth2 · AC-16 (16.d) dialog Cookies · AC-19 (19.c) Settings → Network · AC-21 (21.f) highlight leak — user, bản release
- NEEDS-CONFIRM M4 AC-07 (07.j) import collection + env Postman thật của team · AC-09 (09.f) chạy snippet Python với server thật · AC-14 (14.g) phần nhìn dialog Import/Snippet light/dark — user, bản release (user chấp nhận đóng có điều kiện 2026-12-09)

## Log

- 2026-11-15..16 M0 (digest): T1–T9 + converge T10–T19 (6108073..ce5f984 + converge); SHIPPED 14/14 AC, phase_gate DONE, bản đồ `docs/knowledge/` tạo mới; chi tiết ở M0-VERIFICATION.md
- 2026-11-16 Rà soát tính năng: thêm UC39–UC50 vào v1 (M3: UC39–44, M4: UC45–46, M5: UC47–49, M7: UC50) + 6 mục v2; M3 lớn — cân nhắc tách khi plan
- 2026-11-16 Gom v2 vào v1: UC51–UC66, thêm phase M6/M8/M9/M10/M11/M12 (14 phase), ARCHITECTURE §16 (plugin/AI/mock/MCP/git)
- 2026-11-16 M1 (digest): plan --auto 26 AC/23 task → go 6b89ebe..4dae625 → ship vòng 0 14/26 → converge 2 vòng → SHIPPED có điều kiện, user xác nhận [manual] trên bản release; chi tiết ở M1-VERIFICATION.md.
- 2026-11-16 M1B (digest): plan --auto 19 AC/15 task → go T0–T20 + TZ → ship --auto converge 2 vòng (T21–T28) → user xác nhận 4 [manual] → SHIPPED 21/21, phase_gate DONE
- 2026-11-16..17 M2 (digest): plan --auto 30 AC/21 task → go T0–T21+TZ → ship vòng 0 15/30 → converge 2 vòng (T22–T34) → CONDITIONAL (7 NEEDS-CONFIRM [manual] ở Blockers); chi tiết M2-VERIFICATION.md
- 2026-11-17..18 M3 (digest): go T0–T18+TZ (1a0ecd9..e6cf32a) → ship vòng 0 8/18 → converge 3 vòng (T19–T31, 18e4574..ba473d2) → SHIPPED 18/18, phase_gate DONE; P3 mở ở M3-VERIFICATION.md "Còn mở"
- 2026-11-18 M3B plan --auto: 3 research (secrets/auth/net) → writer CONTEXT 22 AC + PLAN 26 task (tầng 2·4·4·8·5·1·2), D1–D29 auto; plan-review vòng 1 NEEDS-FIX 6 P1 → sửa; vòng 2 3 sửa nhỏ → READY; phase_gate plan exit 0. Auto-duyệt (thay gate 2) (e5193df)
- 2026-11-18 M3B go (digest): T0–T24 + TZ, engine 26/26 (7073e49..8f7846c); quyết định auto + nợ đã biết ở M3B-VERIFICATION.md
- 2026-12-08 M3B ship --auto: vòng 0 3 reviewer + 3 tester (worktree riêng, mutation) → 9 PASS · 7 NC · 6 FAIL (AC-03/07/09/10/18/22) → converge 1 T25–T32 (374fe1e..816577f, re-review 19/19 RESOLVED) → converge 2 T33/T34 (ad80984..5f779e9) → TZ3 11/11 xanh → 14 PASS · 8 NEEDS-CONFIRM [manual] · 0 FAIL; phase_gate CONDITIONAL; user chấp nhận → ROADMAP [x] có điều kiện. Cross-model review: không có model khác
- 2026-12-08 M4 plan --auto: discuss tách 3 phase (M4/M4B/M4C, R13: ROADMAP/REQUIREMENTS/PROJECT/STATE) + 3 research (import/export/history) → writer CONTEXT 15 AC + PLAN 20 task; plan-review vòng 1 NEEDS-FIX 4 P1 (caller cutover, `-u`→Auth vỡ M1, che trùng `***` auth, env cho export_snippet) → sửa; vòng 2 READY; phase_gate plan exit 0. Tự duyệt
- 2026-12-08 M4 go --auto (digest): engine 20/20, 15/15 AC có evidence (TZ verify 15 check xanh). Commit 6064483..6de49d9: T1 6064483 · T4 0a6ac55 · T5 304e012 · T2 96acb76 · T6 d41b181 · T9 a0123fa · T3 1123e4b · T0 1e2667f · T7 5e6e255 · T8 4afdf31 · T11 18a1eba · T10 18139dc · T12 fc4e94c · T13 e522d92 · T14 879ec12 · T16 43811ad · T15 2810972 · T17 bf719f6 · T18 7ea00f2 · TZ 6de49d9. engine_red: T5/T8/T16 ESCALATE → rescue viết lại test. Quyết định auto: AC-08.b transport form mã hoá space `%20` (trước `+`; `sendrook-http` body.rs, test `send_body` cập nhật); snippet text không kèm `\n` cuối, CLI thêm đúng 1 (AC-13.d, 77 golden bless lại); `detect` format lowercase (AC-04.h); `-d` payload form-encoded → body form (round-trip AC-08.d); TZ: tester sửa 2 test trái spec (ac14_a commit id cũ, ac14_f thiếu args D10) + 3 lint
- 2026-12-08 M4 ship --auto: vòng 0 3 reviewer + 3 tester (worktree `.cache/ckit/ship/wt-*`, 100+ mutation) → 7 PASS · 8 FAIL (AC-01/03/06/08/10/11/12/13) → test bổ sung 17f6cd0 → converge 1 T19–T24 (993946c..d443b42, re-review 13/13 RESOLVED + N1 P2 mới) → converge 2 T25–T26 (383d394..f690551, re-review 5/5 RESOLVED) → cổng toàn bộ xanh (146 target cargo + UI) → 12 PASS · 3 NEEDS-CONFIRM [manual] · 0 FAIL; phase_gate CONDITIONAL; `--auto` không tự đóng → ROADMAP giữ [~]. Cross-model review: không có model khác. Quyết định auto: Insomnia `_id` trùng chỉ nhập lần đầu; OpenAPI cảnh báo `import.example_truncated` (ngân sách 10 000 node + chạm giới hạn sâu); Postman export ghi `protocolProfileBehavior`/`tokenRequestParams`, còn lại `export.field_dropped`; toast warning giữ tới khi đóng
- 2026-12-09 M4 đóng có điều kiện (user chấp nhận): ROADMAP [x] (NEEDS-CONFIRM AC-07, AC-09, AC-14), Phase log `6064483..f690551`, bản đồ `docs/knowledge/` + CHANGELOG cập nhật. User chốt redesign UI: phase mới M4R-ui-redesign chen trước M4B (ROADMAP + graph); bộ thiết kế chuyển vào `docs/design/sendrook-ui/`. Quyết định user: phạm vi = vẽ lại mọi màn hình đã có M0–M4 (bố cục + hành vi đã chốt trong UI-HANDOFF §5), artboard tính năng chưa làm là chuẩn UI cho phase đó; áp dụng env ở status bar (⌃E), thông báo status bar + thẻ lỗi, xoá vào Trash + Undo, Settings có hiệu lực ngay, bộ chuyển sidebar (History ẩn tới M4B), icon Lucide; token đổi sang tên `mac.css` (`--bg`/`--fg`…) thay toàn bộ `--color-*`
- 2026-12-09 M4R plan: 2 research (bản đồ UI hiện có ↔ artboard, token cũ ↔ `mac.css` + contrast) → writer CONTEXT + PLAN → plan-review vòng 1 NEEDS-FIX (5 P1 · 9 P2 · 5 P3) → sửa → vòng 2 READY (orchestrator sửa T22 deps + `lang` fixture) → gate 2 user: kính mô phỏng theo thiết kế (sửa PRODUCT.md), miễn 3:1 cho viền nút có chữ + đường chia, thêm Onboarding + WorkspaceSettings vào phase → 32 AC, 38 task (T0–T36 + TZ, tầng `4·3·1·1·1·8·2·2·5·3·1·2·2·1·1·1`); phase_gate plan exit 0. User duyệt
- 2026-12-09 M4R go (đang chạy, --auto): xong T5 `1ff14b8`, T1 (tách thành T1b không red sau 6 lần audit red bị từ chối; worktree T1 bị xoá kèm việc chưa commit, khôi phục từ bản sao `/tmp`), T0, T3, T2, T4 (6/38). Lỗi công cụ ghi vào KNOWLEDGE: unblock split xoá worktree; plan import cắt dải `AC-xx.a–g`. Mọi spec red còn chờ đã được mở rộng đủ mệnh đề.

## Session Continuity

Stopped at: M4B-history shipped có điều kiện 2026-12-11 (`d129afd..cfac1df`, 23 task, converge vòng 1 T14–T21). VERIFICATION: 21/23 PASS + NEEDS-CONFIRM AC-13.g/AC-19.j (Blockers). Gate cuối xanh; fidelity 41/41 (thấp nhất auth-types-light 98.03%), responsive PASS. CHANGELOG + docs/knowledge (store.md, flows/history.md) cập nhật.
Next: `/feature go --auto` M4C ĐANG CHẠY (engine_plan nạp 17 task; vòng 1: T0/T1/T14 worktree). Plan auto-duyệt 2026-12-11 qua plan-review 1 vòng: 14 lỗi đã sửa, D1–D39; 17 task T0–T15+TZ).

<!-- RESUME RULE: session mới đọc STATE xong PHẢI verify Contract bằng ground-truth
     trước khi code tiếp: `codegraph query "<symbol>"` / `xd://mcp__codebase_memory_mcp_search_graph`
     các symbol trong Contract (tồn tại thật?) + `xd://mcp__codebase_memory_mcp_detect_changes` (code đổi gì từ session
     trước). State ghi ý định, code ghi sự thật — lệch nhau thì tin code, sửa STATE. -->
<!-- DONE RULE: kết thúc phase = rewrite STATE (Position/Decisions/Contract/Files/Next)
     TRƯỚC khi báo done. Chưa rewrite = phase chưa xong. -->

- 2026-12-11 M4B T7 ✓ VirtualList chiều cao theo mục [app/ui/src/lib/ui/VirtualList.svelte] (aab5935)
- 2026-12-11 M4B T1 ✓ DTO history + settings [crates/model/src/history.rs] (2df0486)
- 2026-12-11 M4B T8 ✓ ref + cặp fidelity History/SettingsData, render-refs exit fix, untrack __pycache__ [tools/fidelity] (d131ebd)
- 2026-12-11 M4B T2 ✓ crate sendrook-store (rusqlite bundled, FTS5 trigram) [crates/store] (9141f3d)
- 2026-12-11 M4B T0 ✓ bộ nghiệm thu engine/cli/app/ui [acceptance_m4b, tests/acceptance/m4b] (5123c02)
- 2026-12-11 M4B T3 ✓ ghi history + che secret + mã lỗi mới + móc test [crates/engine/src/history*.rs, send.rs] (d8ae2bd)
- 2026-12-11 M4B note: acceptance_m4b/data_dir.rs gọi `data_dir()` như &Path và `pending.target` như &Path — lệch hợp đồng (Option<PathBuf>/Option<String>); sửa ở TZ (tester).
- 2026-12-11 M4B T4 ✓ API history engine, bản nháp từ history, diff Body/Headers [crates/engine/src/history/api.rs, transform.rs, drafts.rs] (b49b2e5)
- 2026-12-11 M4B T5 ✓ dời thư mục dữ liệu lúc khởi động + xoá history khi trash [crates/engine/src/data_dir.rs] (d512399)
- 2026-12-11 M4B note: acceptance_m4b ac13_i dùng destroy() cửa sổ main dưới MockRuntime (không gỡ khỏi registry) — sửa ở TZ: dựng app chỉ có cửa sổ settings.
- 2026-12-11 M4B T6 ✓ lệnh Tauri history + event + IPC thư mục dữ liệu, bindings [app/src-tauri/src/commands/history.rs] (6f89bfa)
- 2026-12-11 M4B note: acceptance m4b ac19_h đọc lastArg('history_clear','scope')==='all' nhưng binding gửi {scope:{scope:'all'}} — sửa ở TZ.
- 2026-12-11 M4B T11 ✓ Settings › Data + WorkspaceSettings History [SettingsScreen.svelte, WorkspaceDetail.svelte] (b03fc1d)
- 2026-12-11 M4B T10 ✓ Compare (Unified/Side by Side, Body/Headers) + baseline history ở viewer [HistoryCompare.svelte, diff-core] (3dc53e8)
- 2026-12-11 M4B T9 ✓ sidebar History (3 nút, danh sách nhóm ngày, tìm debounce, ⌘Y/Ctrl+H), --err #b52114, HistoryCompare dùng PopUp/Empty [HistoryList.svelte, stores/history.ts] (bb5e62b)
- 2026-12-11 M4B T12 ✓ màn History, Open → tab chưa lưu, Save to Collection, ⌘S, compare-previous sửa, tab chưa lưu không ghi local.yaml [HistoryView.svelte, App.svelte, tabs.ts] (2335f01)
- 2026-12-11 M4B note: viền trắng 7px của sidebar (App.svelte) che 7px đầu vùng nội dung mọi view (thấy ở nền đỏ/xanh dòng diff) — chưa sửa, ngoài phạm vi T13; xét ở ship.
- 2026-12-11 M4B T13 ✓ fixture history/settings-data, fidelity 41/41 (thấp nhất auth-types-light 98.03/0.953, 58 WARN), responsive 0 finding; sửa DiffView .row [evidence/fidelity, evidence/responsive] (3fd9d95)
- 2026-12-11 M4B T14 ✓ đích trong cookies/ bị từ chối (set + startup), probe không theo symlink, history.sqlite 0600 (89fbf92)
- 2026-12-11 M4B T20 ✓ ac13_a event thật + bindings, ac15_l cuộn DOM, ac03_a response khi store lỗi (44c36fc)
- 2026-12-11 M4B T15 ✓ che mật khẩu URL, 7 field auth, cắt body form + index tiền tố (9d0fac1)
- 2026-12-11 M4B T16 ✓ Id::monotonic lúc bắt đầu gửi, giới hạn hiện hành khi ghi, settings.json sai → mặc định + cảnh báo, prune nền, preview đọc 64 KiB (91e39d4)
- 2026-12-11 M4B T17 ✓ chain target() lấy collection của bản nháp qua Unsaved parent (f57b67b)
- 2026-12-11 M4B T18 ✓ changed_headers mọi diff, ResponseView.history_id, viewer không so với chính nó (5e43e4a)
- 2026-12-11 M4B T19 ✓ undo cURL tab chưa lưu, window_detach draft, reset chọn history, helper nhãn thời gian, fixture save-to-collection (1cffa93)
- 2026-12-11 M4C T14 v ref DragDrop + cặp drag-drop-light + responsive drag-drop (aa1cfd1)
- 2026-12-11 M4C T1 v model ImportFormat/ExportFormat mới, detect Bruno→HAR→Swagger2, mã + Fluent, khung module (443db47)
- 2026-12-11 M4C T4 v Swagger 2.0 → OpenAPI 3 qua openapi::{decode,from_value}, golden petstore (cb369fb)
- 2026-12-11 M4C T2 v importer Bruno: parser khối viết tay, parse + parse_collection, golden ramen-api/echo_json (eb5e4fc)
- 2026-12-11 M4C T0 v bộ nghiệm thu m4c (86a23de)
- 2026-12-11 M4C T3 v importer HAR: folder theo host, example từ response, bỏ pseudo-header, golden chrome/firefox (2bd90ad)
- 2026-12-11 M4C T5 v exporter HAR: gấp header/auth kế thừa, che secret, round-trip qua har::parse (c152794)
- 2026-12-11 M4C T6 v exporter OpenAPI 3.0.3: servers, tag theo folder, {p}, example, security, golden cv_api (8ef3510)
- 2026-12-11 M4C T12 v UI export: submenu Export as, Docs export, save dialog theo đinh dang, toast export-done (9cf0fa5)
- 2026-12-11 M4C T8 v import hàng loat engine: walk thu muc (201 file/200 MiB truoc khi đoc), ImportBatch, import_commit chon muc (5527bdb)
- 2026-12-11 M4C T7 v export engine: folder gop header/auth/bien ke thua cho HAR/OpenAPI, che header collection/folder; Postman giu nguyen (25cbdc8)
- 2026-12-11 M4C T9 v IPC: import_preview_paths thay import_preview_file, import_commit chon muc, bindings; UI check vo cho toi T10 (8aa37e2)
- 2026-12-11 M4C T13 v CLI: import nhieu file/thu muc, 1 dong/nguon, nguon loi ra stderr; export --as har|openapi3 (85f2a37)
- 2026-12-11 M4C note: CLI import mo secret store mac đinh (khong theo SENDROOK_SECRET_STORE) — interop_cli_r2 cli_import khong set bien; 1 lan treo khi advance T13 (nghi keychain prompt) — xem lai khi ship.
- 2026-12-11 M4C T10 v sheet Import nhieu nguon: bang checkbox, Add Files, include khi commit; m4c ac14_o can sua o TZ (3e5f963)
- 2026-12-11 M4C TZ note: tests/acceptance/m4c/import.test.ts ac14_o dung review() cho >=1 import-row roi mong 0 dong — sua helper o TZ.
- 2026-12-11 M4C T11 v tha file vao cua so: overlay DragDrop, mo sheet Import voi paths / addPaths (c5fe822)
- 2026-12-11 M4C T15 v fixture import/drag-drop, fidelity 42/42 (import 99.1, drag-drop 98.67), responsive 0, sua tan goc ▾/▸, bo Back, chu canh bao (e5d7263)
- 2026-12-11 M4C TZ v cong cuoi xanh: workspace 2895, UI 1983/992, fidelity 42/42, responsive 0; CLI import theo SENDROOK_SECRET_STORE (fabfde0)
- 2026-12-11 M4C T18 v Bruno @file tuyet đoi/.. -> import.file_outside_workspace nhu Postman (ham dung chung) (6c0cd9e)
- 2026-12-11 M4C T19 v addPaths bo qua khi dang preview; o buoc Done mo lo moi chi voi duong dan moi (366a939)
- 2026-12-11 M4C T17 v exporter: auth_unsupported du lang/auth, che mat khau userinfo, field_dropped cho moi khoa extra (504ccfb)
- 2026-12-11 M4C T16 v walk Bruno chi doc bruno.json + .bru, ignore truoc khi dem, O_NOFOLLOW|O_NONBLOCK, tran doc theo ngan sach lo, libc (20ecd7f)
- 2026-12-11 M4C converge1: T18 6c0cd9e, T19 366a939, T17 504ccfb, T16 20ecd7f (libc unix dep, file_skipped reason unreadable)
- 2026-12-11 M4C T20 v CHANGELOG + docs/knowledge M4C, bo id task trong comment test (04c3054)
