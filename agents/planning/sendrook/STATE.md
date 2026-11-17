---
gsd_state_version: '1.0'
feature: sendrook
ticket: ""
branch: ""
status: verifying
active_phase: "M2"
next_action: confirm-needs-confirm
next_phases: ["M2"]
progress:
  total_phases: 14
  completed_phases: 3
  percent: 21
last_updated: "2026-11-17"
---

# State — Sendrook

> Bộ nhớ sống. Đọc ĐẦU TIÊN mỗi session. Giữ < 100 dòng — DIGEST không archive.
> Frontmatter ràng buộc parser: `---` ở ký tự đầu file · KHÔNG comment trong `progress:` · `next_phases` single-line `["M1"]`.
> `ticket`/`branch`: TUỲ CHỌN — điền ở `/feature new` nếu user muốn, để trống được. KHÔNG ép ticket/nhánh.

## Project Reference

See: agents/planning/sendrook/PROJECT.md · ROADMAP: agents/planning/sendrook/ROADMAP.md
**Core value:** API client local-first, mở < 1s, collection git-friendly, cùng engine Rust cho GUI và CLI/CI.
**Current focus:** M2-desktop-pro — AC-31 nhất quán giao diện PASS (T35–T41); phase CONDITIONAL 24 PASS · 0 FAIL · 7 NEEDS-CONFIRM, chờ user kiểm tay trên bản release

## Current Position

Phase: M2-desktop-pro — M0, M1, M1B shipped
Plan: phases/M2-desktop-pro/M2-01-PLAN.md (T0–T21 + TZ; engine nạp từ M2-engine-plan.json)
Status: verifying — engine 43/43; phase_gate CONDITIONAL; ROADMAP giữ `[~]`
Vì sao phase này: ROADMAP kế sau M1B; M2 (palette/phím tắt/jq/diff/docs/console/a11y) chạy song song được với M3.
Last activity: 2026-11-17 — D58: T35–T40 + TZ3, review 3 chiều → converge T41 (a9bfda0); AC-31 PASS, ảnh ở `phases/M2-desktop-pro/evidence/ui-consistency/`

## Accumulated Context

### Decisions (append, 3-5 cái gần nhất; full ở PROJECT.md — ghi CẢ lý do)
- M0: Cargo workspace, core tách UI — GUI/CLI dùng chung engine
- M0: lưu YAML 1 request/file — git diff được
- M1: Tauri 2 + Svelte 5 + CodeMirror 6 — editor code có sẵn, nhẹ hơn Electron
- M5: rquickjs — chạy script Postman JS cũ
- M0: HTTP hyper + tokio-rustls thay reqwest — đo timing từng chặng, giữ header chính xác
- ALL: luật kiến trúc ở ARCHITECTURE.md là ràng buộc cứng; chuẩn hành vi Postman

### Contract — phase sau CẦN BIẾT (append mỗi khi phase xong)
<!-- Những gì phase này để lại mà phase sau sẽ gọi/dùng. Symbol thật, không mô tả chung. -->
- M0: `sendrook_engine::Engine::{new, create_workspace, open_workspace, open_request_file, execute, execute_blocking}`, `ExecutionResult::{Completed{response,sent,warnings: Vec<Diagnostic>}, Cancelled}`, `EngineError::code()`; `sendrook_http::send(&ResolvedRequest,&SendOptions,CancellationToken)`; `sendrook_workspace::{create,open,save,read_request_file,Opened,FileIndex,MANIFEST}`; model types + `Diagnostic` (i18n)
- M2 (khi đóng): palette `palette-search.ts::searchPalette` + catalog lệnh `commands.ts`; phím tắt `shortcuts.ts::effectiveBindings` (settings có revision CAS); engine `response_filter`/`response_diff` (jq worker process), `example_save`, console `ConsoleStore` (redact khi ghi); app `window_open`/`window_detach`, `windows::navigation_allowed`, `LocalState.windows` (field lạ được giữ)
- M1B: token CSS `app/ui/src/lib/styles/{tokens,base}.css` (UI mới CHỈ dùng `var(--…)`; guard `no-hardcoded-style.test.ts` chặn màu/font literal), `styles/appearance.ts::{applyPlatform, applyAppearance, revealWindow, APPEARANCE_CHANGED}`, `lib/native-menu.ts::{openContextMenu, showContextMenu, disposeContextMenus, setMenuBackend}` (context menu native; component có menu phải `onDestroy(disposeContextMenus)`)

### Files touched (per phase, để resume verify bằng code-intel)
- M0: crates/{model,workspace,http,engine,cli}/**, Cargo.toml, deny.toml, .github/workflows/ci.yml, README.md — commit 6108073..ce5f984
- M2: crates/{model,workspace,engine}/**, app/src-tauri/{src,tests}, app/ui/src/** + tests/acceptance/m2, docs/knowledge/{modules/{engine,app}.md,flows/detach-tab.md} — commit 4737ed1..0476fae (+ docs close)
- M1B: app/ui/src/** (styles, components, cm theme), app/ui/tests/**, app/src-tauri/{src,tests,tauri.conf.json,capabilities}, docs/knowledge/modules/ui.md, scripts/shot-window.sh — commit 46baf2c..5c70b64

### Blockers/Concerns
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

## Log

- 2026-11-15..16 M0 (digest): T1–T9 + converge T10–T19 (6108073..ce5f984 + converge); SHIPPED 14/14 AC, phase_gate DONE, bản đồ `docs/knowledge/` tạo mới; chi tiết ở M0-VERIFICATION.md
- 2026-11-16 Rà soát tính năng: thêm UC39–UC50 vào v1 (M3: UC39–44, M4: UC45–46, M5: UC47–49, M7: UC50) + 6 mục v2; M3 lớn — cân nhắc tách khi plan
- 2026-11-16 Gom v2 vào v1: UC51–UC66, thêm phase M6/M8/M9/M10/M11/M12 (14 phase), ARCHITECTURE §16 (plugin/AI/mock/MCP/git)
- 2026-11-16 M1 (digest): plan --auto 26 AC/23 task → go 6b89ebe..4dae625 → ship vòng 0 14/26 → converge 2 vòng → SHIPPED có điều kiện, user xác nhận [manual] trên bản release; chi tiết ở M1-VERIFICATION.md.
- 2026-11-16 M1B plan --auto: scout UiStyleAudit + TauriMacosNative → CONTEXT 19 AC (D1–D16) + PLAN 15 task; plan-review NEEDS-FIX 10 finding → sửa; spec engine thu hẹp mệnh đề theo file từng task (M1B-engine-specs.json)
- 2026-11-16 M1B go (digest): T0–T13 + TZ (46baf2c..c6d2fa7), fix P0 cửa sổ không hiện (1efdcd2: rAF không chạy khi window ẩn → setTimeout + Rust show sau 3 s), T12 ảnh native qua Terminal.app; converge theo phản hồi user (D17 tab con Postman, D18 cửa sổ hẹp, T14–T20) — engine 24/24
- 2026-11-16 M1B ship --auto: 3 reviewer + 2 tester (mutation từng AC) → vòng 0 12 PASS · 6 FAIL (AC-02/03/11/14/16/21); cross-model review: không có model khác. Converge 1 T21–T26 + TZ4 (7dbc27f..0e6ad20): race menu native, accent ngoài chữ (D21), CodeMirror dark, theme hệ thống khi settings lỗi, lỗ test, convention, CHANGELOG + `docs/knowledge/modules/ui.md`. Re-review 11/11 RESOLVED + 2 P3 → converge 2 T27/T28 (b2b96cd..5c70b64). Gate cuối: UI 377 + 282, cargo app 59, clippy/deny ✓. D19–D21 auto. phase_gate: PASS 17 · NEEDS-CONFIRM 4 → CONDITIONAL; --auto không tự đóng, ROADMAP giữ [~]
- 2026-11-16 M1B SHIPPED: user xác nhận 4 mục [manual] (AC-07/09/10/14) trên app thật → 21/21 PASS, phase_gate DONE; ROADMAP [x]; bản đồ `docs/knowledge/modules/ui.md` đã cập nhật trong T11/TZ4
- 2026-11-16 M2 plan --auto: scout Shell/Response/Console → writer CONTEXT 30 AC · 226 mệnh đề (7 [manual]) · PLAN 21 task (tầng 5·2·7·5·2), D1–D43; plan-review vòng 1 NEEDS-FIX 7 P1 (spec thiếu Phạm vi, chu trình T9/T12, lib.rs 1 chủ, settings path API, bỏ arbitrary_precision, emit_to vẫn tới listener Any → listenWindow, task cùng crate chạy worktree) → sửa; vòng 2 2 P2 → sửa; phase_gate plan exit 0, 0 WARN. Auto-duyệt (thay gate 2)
- 2026-11-16 M2 go (digest): T0–T21 + TZ VERIFIED (engine 21/21). Bài học: acceptance cũ phải theo hợp đồng phase mới (MigrateM1Acc); `}` cột 0 trong ftl vỡ parser; engine_verify chỉ 4 lượt → chạy chuỗi tay từng bước trước; flake jq/`ps` pipe; D57 mở lại root sống chia sẻ phiên chỉ khi cửa sổ khác đang gắn.
- 2026-11-16 M2 ship --auto bắt đầu: 3 reviewer (security/correctness/convention) + 3 tester (crates / app Tauri trong worktree `/tmp/sr-ship-{crates,app}` nhánh `ship/m2-*` / UI cây chính, mutation từng AC). Cross-model review: không có model khác (models.toml roles trống)
- 2026-11-17 M2 ship vòng 0: 15 PASS · 12 FAIL (AC-01/03/08/12/13/16/19/21/26/28/29/30) · 3 NEEDS-CONFIRM [manual] (AC-23/24/27) → M2-VERIFICATION.md. Test thêm 426c1b7..e7821b7 (flake ac07_e: `ps` qua pipe bị worker jq kế thừa — sửa ở test). Converge round 1 T22–T29 + TZ2 nạp engine (append), chạy `engine_ready {worktree:true}`
- 2026-11-17 M2 converge 1 ✓ T22–T30 (engine squash-merge từng task qua review gate; T30 tách từ T27). Re-review: 19/20 RESOLVED + N1–N5 mới. TZ2 FAIL 2 test M1 (perf_response 3.4 s, ac21_a ticks) → GatePerf bisect. Converge 2: T31 (guard about:srcdoc, initial tabs, detach race/pinned, Escape kéo), T32 (write_window extra, console_copy lệch 1). Ghi chú bản đồ engine đã áp vào `docs/knowledge/modules/engine.md` khi ship
- 2026-11-17 M2 converge 2 ✓ T31 (8d83f7c), T32 (4e2fb7d), T33 (5b73fa6: GatePerf bisect — cả 2 test cổng đã fail từ 9b5462c; ac21_a = bug thật watcher dựng trên thread async → chuyển vào blocking closure; perf_response = test đo budget release ở debug → chỉ release như perf_load). TZ2 VERIFIED @5b73fa6 (engine 34/34). Re-test mutation UI (f770348 perf acceptance median) + Rust (0476fae: 2 test AC-28 race), ReReviewC2: C2-2 → T34 (mở workspace không ghi local.yaml) ✓. phase_gate: PASS 23 · FAIL 0 · NEEDS-CONFIRM 7 → CONDITIONAL. Bản đồ: modules/engine.md, modules/app.md, flows/detach-tab.md

## Session Continuity

Stopped at: M2 nhất quán giao diện xong (AC-31 PASS, `d27e560..a9bfda0`): primitive `.pane-header` `.toolbar` `.pill` `.data-table` `button.subtle` `.visually-hidden`, `Segmented` (phím mũi tên), `EmptyState`; guard `app/ui/src/lib/styles/ui-consistency.test.ts`; `DESIGN.md` mục Shared components.
Next: user kiểm tay 7 NEEDS-CONFIRM M2 (AC-16, 23, 24, 26, 27, 28, 30) trên bản release macOS → PASS: sửa verdict trong M2-VERIFICATION.md, ROADMAP M2 `[x]`, `active_phase` → phase kế (`/feature plan`); FAIL: converge. Hoặc user chấp nhận đóng có điều kiện ngay.

<!-- RESUME RULE: session mới đọc STATE xong PHẢI verify Contract bằng ground-truth
     trước khi code tiếp: `codegraph query "<symbol>"` / `xd://mcp__codebase_memory_mcp_search_graph`
     các symbol trong Contract (tồn tại thật?) + `xd://mcp__codebase_memory_mcp_detect_changes` (code đổi gì từ session
     trước). State ghi ý định, code ghi sự thật — lệch nhau thì tin code, sửa STATE. -->
<!-- DONE RULE: kết thúc phase = rewrite STATE (Position/Decisions/Contract/Files/Next)
     TRƯỚC khi báo done. Chưa rewrite = phase chưa xong. -->
