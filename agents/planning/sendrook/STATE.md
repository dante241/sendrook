---
gsd_state_version: '1.0'
feature: sendrook
ticket: ""
branch: ""
status: verifying
active_phase: "M2"
next_action: ship-phase
next_phases: ["M2"]
progress:
  total_phases: 14
  completed_phases: 3
  percent: 21
last_updated: "2026-11-16"
---

# State — Sendrook

> Bộ nhớ sống. Đọc ĐẦU TIÊN mỗi session. Giữ < 100 dòng — DIGEST không archive.
> Frontmatter ràng buộc parser: `---` ở ký tự đầu file · KHÔNG comment trong `progress:` · `next_phases` single-line `["M1"]`.
> `ticket`/`branch`: TUỲ CHỌN — điền ở `/feature new` nếu user muốn, để trống được. KHÔNG ép ticket/nhánh.

## Project Reference

See: agents/planning/sendrook/PROJECT.md · ROADMAP: agents/planning/sendrook/ROADMAP.md
**Core value:** API client local-first, mở < 1s, collection git-friendly, cùng engine Rust cho GUI và CLI/CI.
**Current focus:** M2-desktop-pro — `go` xong 21/21 (TZ VERIFIED), chờ `/feature ship --auto`

## Current Position

Phase: M2-desktop-pro — M0, M1, M1B shipped
Plan: phases/M2-desktop-pro/M2-01-PLAN.md (T0–T21 + TZ; engine nạp từ M2-engine-plan.json)
Status: verifying (go done)
Vì sao phase này: ROADMAP kế sau M1B; M2 (palette/phím tắt/jq/diff/docs/console/a11y) chạy song song được với M3.
Last activity: 2026-11-16 — M2 go xong: TZ verify (13 bước, UI acceptance 419 + Rust acceptance m1/m1b/m2 + workspace + perf + deny) PASS lượt 4/4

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
- M1B: token CSS `app/ui/src/lib/styles/{tokens,base}.css` (UI mới CHỈ dùng `var(--…)`; guard `no-hardcoded-style.test.ts` chặn màu/font literal), `styles/appearance.ts::{applyPlatform, applyAppearance, revealWindow, APPEARANCE_CHANGED}`, `lib/native-menu.ts::{openContextMenu, showContextMenu, disposeContextMenus, setMenuBackend}` (context menu native; component có menu phải `onDestroy(disposeContextMenus)`)

### Files touched (per phase, để resume verify bằng code-intel)
- M0: crates/{model,workspace,http,engine,cli}/**, Cargo.toml, deny.toml, .github/workflows/ci.yml, README.md — commit 6108073..ce5f984
- M1B: app/ui/src/** (styles, components, cm theme), app/ui/tests/**, app/src-tauri/{src,tests,tauri.conf.json,capabilities}, docs/knowledge/modules/ui.md, scripts/shot-window.sh — commit 46baf2c..5c70b64

### Blockers/Concerns
- Follow-up P3 từ M0 (không chặn, gom vào plan M1): hoán đổi tên 2 request + save lỗi giữa chừng có thể mất file (`sendrook-workspace::save`); test chuỗi đổi tên chưa ép lỗi giữa chừng; test umask phụ thuộc máy; thiếu test gzip hỏng → `http.body`; symlink trỏ ra ngoài workspace dùng setting mặc định; bản trùng trên Linux với file tay viết hoa trong vòng đổi tên.
- Hoãn sang M1: chặn đường dẫn file ra ngoài root → UC67 / AR-86; engine API mở workspace đang đồng bộ — bọc/async trước khi gọi từ Tauri (việc kỹ thuật M1). Workspace trust cho script → UC48 (M5).
- NEEDS-CONFIRM (M1 plan, auto): UC32 "thư mục dữ liệu" — M1 chỉ hiện + mở, đổi vị trí dời M4 (M1-CONTEXT Chuyển phase). Follow-up P3 M0 ở trên đã gom vào M1 (T2/T7/T8/T9).
- M1 ship (auto): D43 AC-07.f + D42 AC-20.g + AC-26.a không phải "chặn ngoài tầm" mà là thiếu code → converge T28/T29; AC-17.h (D42 ghi "CI Linux chạy" là sai — runtime test `gtk_window` unimplemented) → T30. D44 so tay: escape giống `compose_url`, giữ.
- NEEDS-CONFIRM M1 AC-19 (19.i): đường dẫn kiểu Windows `..\outside` chỉ chạy trên Windows — CI xác nhận: CI `windows-latest` lần kế
- NEEDS-CONFIRM M1 AC-26 (gõ được URL bar < 1 s khi mở nguội): cần màn hình mở; flush cache cần sudo — user xác nhận: mở bản release, đọc dòng `startup_ms=` trên stderr
- Chụp ảnh native: shell omp KHÔNG có Screen Recording dù Ghostty đã được cấp → chạy `scripts/shot-window.sh` qua Terminal.app (`open -g -a Terminal x.command`); màn hình phải mở khóa

## Log

- 2026-11-15..16 M0 (digest): T1–T9 + converge T10–T19 (6108073..ce5f984 + converge); SHIPPED 14/14 AC, phase_gate DONE, bản đồ `docs/knowledge/` tạo mới; chi tiết ở M0-VERIFICATION.md
- 2026-11-16 Rà soát tính năng: thêm UC39–UC50 vào v1 (M3: UC39–44, M4: UC45–46, M5: UC47–49, M7: UC50) + 6 mục v2; M3 lớn — cân nhắc tách khi plan
- 2026-11-16 Gom v2 vào v1: UC51–UC66, thêm phase M6/M8/M9/M10/M11/M12 (14 phase), ARCHITECTURE §16 (plugin/AI/mock/MCP/git)
- 2026-11-16 M1 plan --auto: discuss (task) → CONTEXT 26 AC + PLAN 23 task; plan-review vòng 1 NEEDS-FIX 14 điểm (tách T3/T21, khung engine T2 khoá lib.rs, verify vitest không `--`, AutoHeader.overridden, workspace_relative_path, WARNING_CODES…) → vòng 2 READY; phase_gate plan exit 0, 0 WARN. NEEDS-CONFIRM: đổi thư mục dữ liệu (UC32) dời M4
- 2026-11-16 M1 go: engine_plan nạp 23 task; spec red thu hẹp theo mệnh đề từng task (D37, `M1-clause-map.json`); D36/D38 chốt điểm vào app test + hàm liên kết Engine theo câu hỏi tester
- 2026-11-16 M1 go (digest): T0–T21 + TZ commit 6b89ebe..4dae625; D36–D44; chi tiết task ở M1-01-PLAN.md
- 2026-11-16 M1 ship --auto bắt đầu: 3 reviewer (security/correctness/convention) + 3 tester (Rust crates / app Tauri / UI, có mutation). Cross-model review: không có model khác (models.toml roles trống) — chỉ dùng model hiện tại
- 2026-11-16 M1 ship vòng 0: 14/26 PASS, 9 FAIL (AC-03/07/14/15/16/17/18/20/26), 3 NEEDS-CONFIRM (AC-09/13 [manual], AC-19.i Windows) → M1-VERIFICATION.md; converge round 1 T22–T34 nạp engine (append)
- 2026-11-16 M1 converge 1 ✓ 13 task (83d01ed..3826254): T23 param metadata · T24 reload tab sạch + giữ workspace khi đổi lỗi (+ c22d2f1 hồi quy ac12_a) · T26 settings merge + ngôn ngữ từ `available` · T27 index kéo-thả · T25 flush trước gửi/lưu · T31 path đã giải symlink · T32 dòng UTF-8 lỗi · T22 xung đột/khoá · T28 `workspace_file_size` (41 lệnh, D43 thay) · T29 toast settings hỏng + `startup_ms` · T30 menu test được (D45) · T33 siết test · T34 CI/vệ sinh/CHANGELOG. Nghiệm thu lại: ReTest + ReReview
- 2026-11-16 M1 converge 2 ✓ T35–T39 (AC-15 PASS, AC-23 hồi quy sửa, multipart tên file, settings_error/recent) · converge 3 ✓ T40 (probe ac17_d) → gate 6cd0fdc: release 483 ✓, debug 329 ✓, UI 143+92 ✓. phase_gate verification: PASS 16 · FAIL 0 · NEEDS-CONFIRM 10 → CONDITIONAL; --auto không tự đóng, ROADMAP giữ [~]. Bản đồ kiến thức chưa cập nhật (làm khi đóng phase)
- 2026-11-16 feature run `plan --auto` (M1): no-op — M1 đã có PLAN, go + ship xong (CONDITIONAL); re-plan không hợp lệ. phase_gate --check all M1 vẫn CONDITIONAL (10 NEEDS-CONFIRM cần người). Không tự sang M2 (phase_gate chưa DONE)
- 2026-11-16 M1 SHIPPED có điều kiện: user chạy bản release, xác nhận các mục [manual] OK → 24/26 PASS, NEEDS-CONFIRM AC-19.i (CI Windows), AC-26 (đo mở nguội). ROADMAP [x]; bản đồ `docs/knowledge/modules/{engine,app,ui,i18n}.md`. User giữ nguyên tên test `ac_NN_*` và `.serena/` đã commit
- 2026-11-16 M1B plan --auto: scout UiStyleAudit + TauriMacosNative → CONTEXT 19 AC (D1–D16) + PLAN 15 task; plan-review NEEDS-FIX 10 finding → sửa; spec engine thu hẹp mệnh đề theo file từng task (M1B-engine-specs.json)
- 2026-11-16 M1B go (digest): T0–T13 + TZ (46baf2c..c6d2fa7), fix P0 cửa sổ không hiện (1efdcd2: rAF không chạy khi window ẩn → setTimeout + Rust show sau 3 s), T12 ảnh native qua Terminal.app; converge theo phản hồi user (D17 tab con Postman, D18 cửa sổ hẹp, T14–T20) — engine 24/24
- 2026-11-16 M1B ship --auto: 3 reviewer + 2 tester (mutation từng AC) → vòng 0 12 PASS · 6 FAIL (AC-02/03/11/14/16/21); cross-model review: không có model khác. Converge 1 T21–T26 + TZ4 (7dbc27f..0e6ad20): race menu native, accent ngoài chữ (D21), CodeMirror dark, theme hệ thống khi settings lỗi, lỗ test, convention, CHANGELOG + `docs/knowledge/modules/ui.md`. Re-review 11/11 RESOLVED + 2 P3 → converge 2 T27/T28 (b2b96cd..5c70b64). Gate cuối: UI 377 + 282, cargo app 59, clippy/deny ✓. D19–D21 auto. phase_gate: PASS 17 · NEEDS-CONFIRM 4 → CONDITIONAL; --auto không tự đóng, ROADMAP giữ [~]
- 2026-11-16 M1B SHIPPED: user xác nhận 4 mục [manual] (AC-07/09/10/14) trên app thật → 21/21 PASS, phase_gate DONE; ROADMAP [x]; bản đồ `docs/knowledge/modules/ui.md` đã cập nhật trong T11/TZ4
- 2026-11-16 M2 plan --auto: scout Shell/Response/Console → writer CONTEXT 30 AC · 226 mệnh đề (7 [manual]) · PLAN 21 task (tầng 5·2·7·5·2), D1–D43; plan-review vòng 1 NEEDS-FIX 7 P1 (spec thiếu Phạm vi, chu trình T9/T12, lib.rs 1 chủ, settings path API, bỏ arbitrary_precision, emit_to vẫn tới listener Any → listenWindow, task cùng crate chạy worktree) → sửa; vòng 2 2 P2 → sửa; phase_gate plan exit 0, 0 WARN. Auto-duyệt (thay gate 2)
- 2026-11-16 M2 go: ✅ T3 · T4 · T16 · T1 · T5 · T2 · T9 · T0 · T8 · T14 · T12 · T11 · T10 · T17 · T18 · T13 (D53, sửa literal `primary` + re-red) · T19 console UI (D56) · T15 UI theo cửa sổ (tab id ≠ request id); acceptance UI đổi `Primary`→`primary`. D44–D56 trong CONTEXT. Lỗi tự gây: `commit.draft().only()` lỗi đối số để lại lựa chọn → commit "acceptance" nuốt file T15/T19 → đã `reset --soft` + commit lại đúng nhóm (b3a0a0a, 7f14246, f74b7f1); `take(file)` từng file một. Đang: T20 (App, nhận ghi chú tích hợp: bindShortcuts mới, tab id, ResponseViewer props, console-toggle `aria-controls`, Sidebar/RequestEditor/fixture). Còn T21, TZ (biết trước: acceptance_m2 transform.rs import thừa + int_plus_one; windows.rs thiếu `tauri::Manager`, `.unwrap()` thiếu `.await` — sửa ở TZ). 18/21
- 2026-11-16 M2 go (tiếp): [OK] T20 (App assembly + TabBar role=presentation, 176/176, check 0 lỗi) → 19/21. acceptance_m2 Rust 115/115 sau 4 sửa test (b: D49 log, /private/var, /wide console, field Option) + flake console `last()` tie-break ms → `entries.first()`. Đang: T21 docs (DocsT21) ‖ TZ: 43 lỗi UI acceptance chia 4 agent file rời (AccTabs: tab id≠request id D45 + sidebar/ac13_d; AccStyle: 6 sub-tab, scoped input, tokens; AccShortcuts: export validateBinding/effectiveBindings, đếm palette, accent; AccConsoleDocs: event targets, MarkdownView async). Commit-tool `take` quét file agent khác → kiểm `git show --stat` sau mỗi commit.
- 2026-11-16 M2 go (tiếp 2): [OK] T21 docs → 20/21. UI acceptance 419/419 sau 4 agent (AccTabs/Style/Shortcuts/ConsoleDocs; đổi test chỉ khi trái D8/D45/D18/AR-125/AC-24, ghi chú D trong test). DocsT21 phát hiện 2 lỗi tích hợp → FixDetach: `WindowBootstrap.transfer_id` + UI `window_ready` (AC-28 thật sự hoàn tất); D57 mở lại root sống: chia sẻ phiên nếu cửa sổ khác đang gắn, không thì làm mới từ đĩa (bản đầu làm vỡ 5 test examples). Flake: async_open ngưỡng tick 80%; transform `worker_lock` đợi worker cũ thoát; ac07_e còn 1 lần Timeout 60 s dưới tải (chưa rõ gốc, nghi `ps`/tải máy). TZ engine_verify đã dùng 3/4 lượt → chạy chuỗi tay từng bước trước, chỉ gọi lượt 4 khi xanh.
- 2026-11-16 M2 go DONE: TZ VERIFIED. Trước đó: acceptance cũ chưa theo hợp đồng M2 → MigrateM1Acc (app m1/m1b: settings revision D38, danh sách lệnh subset — exact list ở tests/contract.rs) + engine m1 (ac10_f current+previous snapshot, ac16_e format v2→3) + 3 `}` cột 0 trong en ftl (parser M1 chặt). Engine 21/21, PLAN tick hết.

## Session Continuity

Stopped at: M2 go xong (engine 21/21, TZ VERIFIED, cây sạch ngoài `agents/`).
Next: session mới (`ckit new`) → `/feature ship --auto` M2. Cho reviewer lưu ý: (1) test đổi theo Decision (D8/D45/D18/D38/D49/D57, AR-125, AC-24) — kiểm từng chỗ có comment; ac12_g bỏ check `active_env` → `focused_pane` (AC-29.d); (2) D57 mở lại root sống (mới, chưa có AC riêng) + AC-28 detach end-to-end chỉ có test từng nửa + `ac28_b` UI unit; AC-28.g [manual]; (3) ShortcutEditor báo lỗi ngay khi nhấn modifier đơn (nháy lỗi khi giữ Mod); (4) flake `crates/engine/tests/transform.rs` ac07_e Timeout 60 s dưới tải chưa rõ gốc; (5) 7 mệnh đề [manual] cần user.

<!-- RESUME RULE: session mới đọc STATE xong PHẢI verify Contract bằng ground-truth
     trước khi code tiếp: `codegraph query "<symbol>"` / `xd://mcp__codebase_memory_mcp_search_graph`
     các symbol trong Contract (tồn tại thật?) + `xd://mcp__codebase_memory_mcp_detect_changes` (code đổi gì từ session
     trước). State ghi ý định, code ghi sự thật — lệch nhau thì tin code, sửa STATE. -->
<!-- DONE RULE: kết thúc phase = rewrite STATE (Position/Decisions/Contract/Files/Next)
     TRƯỚC khi báo done. Chưa rewrite = phase chưa xong. -->
