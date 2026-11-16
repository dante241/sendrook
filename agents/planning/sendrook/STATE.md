---
gsd_state_version: '1.0'
feature: sendrook
ticket: ""
branch: ""
status: executing
active_phase: "M1B"
next_action: ship-phase
next_phases: ["M1B"]
progress:
  total_phases: 14
  completed_phases: 2
  percent: 14
last_updated: "2026-11-16"
---

# State — Sendrook

> Bộ nhớ sống. Đọc ĐẦU TIÊN mỗi session. Giữ < 100 dòng — DIGEST không archive.
> Frontmatter ràng buộc parser: `---` ở ký tự đầu file · KHÔNG comment trong `progress:` · `next_phases` single-line `["M1"]`.
> `ticket`/`branch`: TUỲ CHỌN — điền ở `/feature new` nếu user muốn, để trống được. KHÔNG ép ticket/nhánh.

## Project Reference

See: agents/planning/sendrook/PROJECT.md · ROADMAP: agents/planning/sendrook/ROADMAP.md
**Core value:** API client local-first, mở < 1s, collection git-friendly, cùng engine Rust cho GUI và CLI/CI.
**Current focus:** M1B-macos-polish — plan xong (auto), đang `go`

## Current Position

Phase: M1B-macos-polish — M0, M1 shipped
Plan: 1 of 1 (M1B-01-PLAN: 15 task T0–T13 + TZ, tầng 3·4·4·1·1·2; 19 AC; plan-review vòng 1 NEEDS-FIX → đã sửa 10 finding, gate plan exit 0)
Status: executing — engine_plan đang nạp
Vì sao phase này: mọi phase có UI sau (M2/M3/M7/M10) xây trên token + quy ước macOS của M1B.
Last activity: 2026-11-16 — /feature --auto: plan M1B (CONTEXT D1–D16, auto-decided via scout UiStyleAudit + TauriMacosNative)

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
- NEEDS-CONFIRM M1 AC-19 (19.i): đường dẫn kiểu Windows `..\outside` chỉ chạy trên Windows — CI xác nhận: CI `windows-latest` lần kế
- NEEDS-CONFIRM M1 AC-26 (gõ được URL bar < 1 s khi mở nguội): cần màn hình mở; flush cache cần sudo — user xác nhận: mở bản release, đọc dòng `startup_ms=` trên stderr
- NEEDS-CONFIRM M1B AC-09 (09.e kéo cửa sổ từ vùng title) — user, bản build macOS
- NEEDS-CONFIRM M1B AC-10 (10.e cửa sổ Windows/Linux 800×500 tiếng Việt) — user/CI trên máy thật
- NEEDS-CONFIRM M1B AC-14 (14.h không nháy khi mở/đổi theme) — user, bản build macOS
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
- 2026-11-16 M1B T2 ✓ shell config macOS (46baf2c) · T4 ✓ native-menu adapter + key menu (72cd0fa) · T3 ✓ appearance + AppInfo.platform + native theme (07b0097; red chạy lại vì sửa lint test sau red)
- 2026-11-16 M1B T1 ✓ tokens/base/guard/contrast (867bc6a) · T0 ✓ bộ nghiệm thu (bae29fc) · T8 ✓ (d36e94b) · T5 ✓ (5c28165; rescue viết lại test splitter) · T11 ✓ docs (59b04bf) · T7 ✓ (f3daf4b) · T13 ✓ (+@lezer/highlight, 1ffb820) · T6 ✓ (70af42b) — 11/15
- 2026-11-16 M1B T9 ✓ app shell (c6d2fa7) · T10 ✓ fixture `?fixture=<screen>&theme=` (dev-only) · TZ ✓ sau fix gate (Modal focus ring, `--gutter`→min-inline-size, race `allBytes` BodyView, `apply_shell` cho settings_set ≤20 dòng, test M1 cập nhật 2 permission) — 14/15. T12: 24 ảnh browser + `scripts/shot-window.sh` (agent tự commit e5b84b5/755e40f); 0/9 ảnh native: terminal không có quyền Screen Recording + cửa sổ app thật KHÔNG hiện (nghi rAF không chạy khi window ẩn) → FixReveal đang sửa
- 2026-11-16 M1B fix P0 cửa sổ không hiện (1efdcd2): WKWebView không chạy rAF khi window ẩn → `revealWindow` dùng setTimeout khi `document.hidden` + Rust tự show sau 3 s nếu vẫn ẩn; chứng minh trên app thật (CG onscreen, theme light + dark). Tự-soát M1B-VERIFICATION: 13 PASS · 5 NEEDS-CONFIRM · 1 FAIL (AC-18) — phase_gate NOT DONE
- 2026-11-16 M1B T12 ✓ 9 ảnh native (qua Terminal.app) + sửa `shot-window.sh` (phát hiện thiếu quyền sai, file tạm) — engine 15/15. Tự-soát: 15 PASS · 3 NEEDS-CONFIRM (AC-09/10/14) · 1 FAIL (AC-18 thị giác)
- 2026-11-16 M1B converge theo phản hồi user ("UI còn chồng lấn, tham khảo Postman/Insomnia"): D17 tab con kiểu Postman (T14), sửa REVIEW (T15), fixture riêng + `workspace.reset` (T16), D18 cửa sổ hẹp (T18), ẩn scrollbar dải tab + wheel ngang (T20); ảnh lại T17/T19 + 5 ảnh vòng 3 — engine 24/24, TZ3 8/8. Tự-soát 18 PASS · 3 NEEDS-CONFIRM · 0 FAIL

## Session Continuity

Stopped at: M1B go + converge 1–3 xong — engine 24/24; ảnh 800×500 en/vi sạch (`evidence/native/window-min-*.png`, REVIEW `## Converge round 3`). M1B-VERIFICATION tự-soát 18/3/0.
Next: `/feature ship` M1B ở session mới (review multi-lens security/correctness/convention + phase_gate). Nhỏ còn lại (quyết ở ship): vi "Header" số ít; không có dấu hiệu tab tràn ngoài nhãn bị cắt ở mép. Manual cho user: AC-09 kéo title, AC-10.e Windows/Linux, AC-14 không nháy. Engine: `.cache/ckit/engine/state.json`; spec: `M1B-engine-specs.json`.

<!-- RESUME RULE: session mới đọc STATE xong PHẢI verify Contract bằng ground-truth
     trước khi code tiếp: `codegraph query "<symbol>"` / `xd://mcp__codebase_memory_mcp_search_graph`
     các symbol trong Contract (tồn tại thật?) + `xd://mcp__codebase_memory_mcp_detect_changes` (code đổi gì từ session
     trước). State ghi ý định, code ghi sự thật — lệch nhau thì tin code, sửa STATE. -->
<!-- DONE RULE: kết thúc phase = rewrite STATE (Position/Decisions/Contract/Files/Next)
     TRƯỚC khi báo done. Chưa rewrite = phase chưa xong. -->
