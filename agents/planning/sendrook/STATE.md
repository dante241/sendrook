---
gsd_state_version: '1.0'
feature: sendrook
ticket: ""
branch: ""
status: executing
active_phase: "M1"
next_action: confirm-needs-confirm
next_phases: ["M1"]
progress:
  total_phases: 14
  completed_phases: 1
  percent: 7
last_updated: "2026-11-16"
---

# State — Sendrook

> Bộ nhớ sống. Đọc ĐẦU TIÊN mỗi session. Giữ < 100 dòng — DIGEST không archive.
> Frontmatter ràng buộc parser: `---` ở ký tự đầu file · KHÔNG comment trong `progress:` · `next_phases` single-line `["M1"]`.
> `ticket`/`branch`: TUỲ CHỌN — điền ở `/feature new` nếu user muốn, để trống được. KHÔNG ép ticket/nhánh.

## Project Reference

See: agents/planning/sendrook/PROJECT.md · ROADMAP: agents/planning/sendrook/ROADMAP.md
**Core value:** API client local-first, mở < 1s, collection git-friendly, cùng engine Rust cho GUI và CLI/CI.
**Current focus:** M1-desktop-core (ship CONDITIONAL — chờ user kiểm tay 10 AC NEEDS-CONFIRM)

## Current Position

Phase: M1 of 14 (M1-desktop-core) — M0 shipped
Plan: 1 of 1 (M1-01-PLAN: 23 task T0–T21 + TZ, tầng 2·1·6·3·9·1·1)
Status: executing — go xong, engine 23/23 DONE (TZ nghiệm thu xanh: engine 136, cli 8, app 9+1 ignore macOS, UI 91)
Vì sao phase này: mọi phase sau cần app GUI + IPC + i18n; M2/M3/M10 gắn panel vào layout store của M1.
Last activity: 2026-11-16 — /feature go --auto: T0–T21 + TZ commit (6108073..4dae625 phạm vi M1: 81e0878..4dae625)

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

### Files touched (per phase, để resume verify bằng code-intel)
- M0: crates/{model,workspace,http,engine,cli}/**, Cargo.toml, deny.toml, .github/workflows/ci.yml, README.md — commit 6108073..ce5f984

### Blockers/Concerns
- Follow-up P3 từ M0 (không chặn, gom vào plan M1): hoán đổi tên 2 request + save lỗi giữa chừng có thể mất file (`sendrook-workspace::save`); test chuỗi đổi tên chưa ép lỗi giữa chừng; test umask phụ thuộc máy; thiếu test gzip hỏng → `http.body`; symlink trỏ ra ngoài workspace dùng setting mặc định; bản trùng trên Linux với file tay viết hoa trong vòng đổi tên.
- Hoãn sang M1: chặn đường dẫn file ra ngoài root → UC67 / AR-86; engine API mở workspace đang đồng bộ — bọc/async trước khi gọi từ Tauri (việc kỹ thuật M1). Workspace trust cho script → UC48 (M5).
- NEEDS-CONFIRM (M1 plan, auto): UC32 "thư mục dữ liệu" — M1 chỉ hiện + mở, đổi vị trí dời M4 (M1-CONTEXT Chuyển phase). Follow-up P3 M0 ở trên đã gom vào M1 (T2/T7/T8/T9).
- M1 ship (auto): D43 AC-07.f + D42 AC-20.g + AC-26.a không phải "chặn ngoài tầm" mà là thiếu code → converge T28/T29; AC-17.h (D42 ghi "CI Linux chạy" là sai — runtime test `gtk_window` unimplemented) → T30. D44 so tay: escape giống `compose_url`, giữ.
- NEEDS-CONFIRM M1 AC-03 (03.n): cần người thao tác cửa sổ app thật trên macOS (run unattended, màn hình khoá) — user xác nhận: kiểm tay bản `pnpm -C app/ui tauri build --no-bundle`
- NEEDS-CONFIRM M1 AC-07 (07.i): cần người thao tác cửa sổ app thật trên macOS (run unattended, màn hình khoá) — user xác nhận: kiểm tay bản `pnpm -C app/ui tauri build --no-bundle`
- NEEDS-CONFIRM M1 AC-09 (09.i): cần người thao tác cửa sổ app thật trên macOS (run unattended, màn hình khoá) — user xác nhận: kiểm tay bản `pnpm -C app/ui tauri build --no-bundle`
- NEEDS-CONFIRM M1 AC-13 (13.f): cần người thao tác cửa sổ app thật trên macOS (run unattended, màn hình khoá) — user xác nhận: kiểm tay bản `pnpm -C app/ui tauri build --no-bundle`
- NEEDS-CONFIRM M1 AC-14 (14.i/j): cần người thao tác cửa sổ app thật trên macOS (run unattended, màn hình khoá) — user xác nhận: kiểm tay bản `pnpm -C app/ui tauri build --no-bundle`
- NEEDS-CONFIRM M1 AC-16 (16.f): cần người thao tác cửa sổ app thật trên macOS (run unattended, màn hình khoá) — user xác nhận: kiểm tay bản `pnpm -C app/ui tauri build --no-bundle`
- NEEDS-CONFIRM M1 AC-17 (17.h menu thật + đổi ngôn ngữ trực tiếp): cần người thao tác cửa sổ app thật trên macOS (run unattended, màn hình khoá) — user xác nhận: kiểm tay bản `pnpm -C app/ui tauri build --no-bundle`
- NEEDS-CONFIRM M1 AC-20 (20.j): cần người thao tác cửa sổ app thật trên macOS (run unattended, màn hình khoá) — user xác nhận: kiểm tay bản `pnpm -C app/ui tauri build --no-bundle`
- NEEDS-CONFIRM M1 AC-19 (19.i): đường dẫn kiểu Windows `..\outside` chỉ chạy trên Windows — CI xác nhận: CI `windows-latest` lần kế
- NEEDS-CONFIRM M1 AC-26 (gõ được URL bar < 1 s khi mở nguội): cần màn hình mở; flush cache cần sudo — user xác nhận: mở bản release, đọc dòng `startup_ms=` trên stderr
- Cần user quyết (M1 ship): tên test mang mã kế hoạch (`ac_NN_*` ~334 hàm, thư mục `acceptance_m1`, `send_m1.rs`, `m1_logic.rs`, tiêu đề vitest `AC-…`, comment `D42:`) — luật baseline cấm mã kế hoạch trong test nhưng D25 của plan yêu cầu; giữ nguyên tới khi user chọn đổi tên.
- Lỡ commit `.serena/{.gitignore,project.yml}` (config tool, không phải của M1) trong 4dae625 — user quyết giữ hay `git rm --cached`.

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

## Session Continuity

Stopped at: M1 ship --auto xong 3 vòng converge (T22–T40, 83d01ed..6cd0fdc); M1-VERIFICATION: 16 PASS · 0 FAIL · 10 NEEDS-CONFIRM → CONDITIONAL
Next: user kiểm tay các dòng "NEEDS-CONFIRM M1 AC-.." ở Blockers (bản `pnpm -C app/ui tauri build --no-bundle`; AC-19.i chờ CI Windows) → cập nhật verdict trong M1-VERIFICATION → `/feature ship` (M1) đóng phase: bản đồ `docs/knowledge/` (app/i18n/import/watch), ROADMAP `[x]`, STATE progress. Quyết định chờ user: tên test mang mã kế hoạch, `.serena/` đã commit.

<!-- RESUME RULE: session mới đọc STATE xong PHẢI verify Contract bằng ground-truth
     trước khi code tiếp: `codegraph query "<symbol>"` / `xd://mcp__codebase_memory_mcp_search_graph`
     các symbol trong Contract (tồn tại thật?) + `xd://mcp__codebase_memory_mcp_detect_changes` (code đổi gì từ session
     trước). State ghi ý định, code ghi sự thật — lệch nhau thì tin code, sửa STATE. -->
<!-- DONE RULE: kết thúc phase = rewrite STATE (Position/Decisions/Contract/Files/Next)
     TRƯỚC khi báo done. Chưa rewrite = phase chưa xong. -->
