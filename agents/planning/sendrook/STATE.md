---
gsd_state_version: '1.0'
feature: sendrook
ticket: ""
branch: ""
status: executing
active_phase: "M1"
next_action: ship-phase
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
**Current focus:** M1-desktop-core (go xong 23/23, chờ ship)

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
- NEEDS-CONFIRM (M1 go, auto): D43 AC-07.f kích thước file binary (cần lệnh IPC mới); D44 URL bar ghép query ở TS (lệch nhẹ AR-04); D42 AC-17.h + AC-20.g toast lỗi settings lúc khởi động; AC-26.a chưa có dòng log `startup_ms`. Ship kiểm tay macOS: menu dịch + đổi ngôn ngữ (settings_set đổi language dựng lại menu — test MockRuntime bỏ bước này ở ac20_k).
- Lỡ commit `.serena/{.gitignore,project.yml}` (config tool, không phải của M1) trong 4dae625 — user quyết giữ hay `git rm --cached`.

## Log

- 2026-11-15 M0 T1 ✓ scaffold Cargo workspace (5 crate, layering test, CI, cargo-deny) [Cargo.toml, crates/*] (6108073)
- 2026-11-15 M0 T1 fix: lint panic/unwrap chỉ ở target thư viện (test helper được unwrap) (51a676f)
- 2026-11-15 M0 T2 ✓ sendrook-model + Diagnostic (i18n) [crates/model/] (5945740)
- 2026-11-15 M0 T4 ✓ sendrook-http transport: HTTP/1.1 codec riêng, h2 qua hyper, timing, timeout, cancel [crates/http/] (d66706d). Bài học: fmt test TRƯỚC engine_red
- 2026-11-15 M0 T3 ✓ sendrook-workspace: layout §4, slug ổn định theo id, ghi atomic, warnings Diagnostic [crates/workspace/] (e4f2c50)
- 2026-11-15 M0 T5 ✓ body encoder (raw/form/multipart/binary) + giải nén gzip/deflate/br + spill [crates/http/src/body.rs] (a4b0cd9)
- 2026-11-15 M0 T6 ✓ redirect (Fetch rules, bỏ credential khác origin), TLS verify off, client cert, proxy HTTP/CONNECT/SOCKS5 [crates/http/] (a348eed)
- 2026-11-15 M0 T7 ✓ sendrook-engine: runtime riêng (drop an toàn), open_workspace/open_request_file, gộp settings, resolve đường dẫn tương đối [crates/engine/] (61b579f)
- 2026-11-15 M0 T8 ✓ CLI `sendrook init/send` (-i, --timing, exit 0/1/130) [crates/cli/] (6f1166b)
- 2026-11-15 M0 T9 ✓ README + CHANGELOG (ce5f984)
- 2026-11-15 M0 full gate PASS: fmt, clippy -D warnings, 90 test (proptest 256), cargo deny; engine DONE 9/9 task, 14/14 AC có bằng chứng. Smoke tay: CLI trong workspace thật + HTTPS example.com qua h2 OK
- 2026-11-15 M0 ship bắt đầu: 3 reviewer (security/correctness/convention) + 2 tester (worktree /tmp/sr-test-http, /tmp/sr-test-core, có mutation). Cross-model review: không có model khác (models.toml roles trống) — chỉ dùng model hiện tại
- 2026-11-16 M0 ship: 14/14 verify PASS + mutation ✓, nhưng 6 AC FAIL theo review (AC-02/04/05/07/11/14) → converge round 1 T10–T16 (user duyệt; commit giữ dạng `M0 - Tn`)
- 2026-11-16 M0 converge T10 ✓ field lạ lồng (AR-12); T11 ✓ http hardening + lỗi có cấu trúc + keep-alive test; T13 ✓ workspace case-rename, quyền file, workspace.serialize, FileIndex::path
- 2026-11-16 M0 converge T12 ✓ stream body ra file khi vượt spill (AR-44); T14 ✓ open_request_file khớp đúng file, Engine::new -> Result, test param/header tắt
- 2026-11-16 M0 converge T15 ✓ CLI xoá file spill sau khi in (guard), test file bản sao cùng id
- 2026-11-16 M0 converge T16 ✓ bỏ mã kế hoạch khỏi comment + AGENTS.md Stack; gate toàn workspace PASS; re-review vòng 1: mọi FAIL đã sửa, NEEDS-FIX N1 (P2 rò file tạm khi huỷ lúc giải nén) + N2–N6 (P3) → converge round 2 T17–T19 (user duyệt)
- 2026-11-16 M0 converge T17 ✓ (huỷ lúc giải nén xoá file tạm, test giới hạn RAM), T18 ✓ (umask, chuỗi đổi tên không mất file), T19 ✓ (symlink); gate toàn workspace PASS 145 test, deny ok, không mã kế hoạch trong code
- 2026-11-16 M0 SHIPPED: 14/14 AC PASS, phase_gate DONE, bản đồ kiến thức `docs/knowledge/` tạo mới; user chốt i18n vào M1
- 2026-11-16 Rà soát tính năng: thêm UC39–UC50 vào v1 (M3: UC39–44, M4: UC45–46, M5: UC47–49, M7: UC50) + 6 mục v2; M3 lớn — cân nhắc tách khi plan
- 2026-11-16 Gom v2 vào v1: UC51–UC66, thêm phase M6/M8/M9/M10/M11/M12 (14 phase), ARCHITECTURE §16 (plugin/AI/mock/MCP/git)
- 2026-11-16 M1 plan --auto: discuss (task) → CONTEXT 26 AC + PLAN 23 task; plan-review vòng 1 NEEDS-FIX 14 điểm (tách T3/T21, khung engine T2 khoá lib.rs, verify vitest không `--`, AutoHeader.overridden, workspace_relative_path, WARNING_CODES…) → vòng 2 READY; phase_gate plan exit 0, 0 WARN. NEEDS-CONFIRM: đổi thư mục dữ liệu (UC32) dời M4
- 2026-11-16 M1 go: engine_plan nạp 23 task; spec red thu hẹp theo mệnh đề từng task (D37, `M1-clause-map.json`); D36/D38 chốt điểm vào app test + hàm liên kết Engine theo câu hỏi tester
- 2026-11-16 M1 T1 ✓ scaffold crate import/i18n, vỏ Tauri app, toolchain UI, deny CC0, CI [Cargo.toml, app/, crates/{import,i18n}, locales/] (6b89ebe)
- 2026-11-16 M1 T0 ✓ bộ nghiệm thu (engine ~138, cli 8, app 10, UI 88 test; 9 mệnh đề [manual]) [*/tests/acceptance_m1/, app/ui/tests/acceptance/] (505a52a)
- 2026-11-16 M1 T2 ✓ khung hợp đồng IPC/engine (DTO model, bề mặt import, module engine, ERROR/WARNING_CODES; `Engine.session` = `Mutex<Option<Session>>`) (81e0878). Sửa lint test sau red → BLOCKED → unblock retry + stash code để re-red (failure ghi KNOWLEDGE)
- 2026-11-16 M1 T4 ✓ logic model (url⇄params, bulk, explain, cookie, recent) (700f887) · T5 ✓ curl import/export + pretty JSON/XML (08dbb1b) · T7 ✓ http TlsInfo, extra_roots, auto_headers, wire_body (188856f) · T6 ✓ i18n Fluent + CLI --lang (f5cd751; rescue viết lại parity test cho AC-18.e) · T8 ✓ watcher, local state, fault hook, rename cycle an toàn (d6d83ba) · T3 ✓ adapter IPC 40 lệnh + bindings + capabilities (4d9ddd7). D39 specta_builder, D40 send_for_tab ở response.rs + NotFound{dir}
- 2026-11-16 M1 T11 ✓ response store theo tab (8fe74ca) · T9 ✓ engine ops/draft/undo/settings (873be49) · T12 ✓ watcher reload+diff+conflict, `Engine.session` thành Arc (D41) (14059f1) · T10 ✓ send: draft, lớp User, path params, chặn file ngoài root, curl (fac56e5). T13 red: 3 lần UNFAIR → rescue, AC-13.f phần hiển thị → [manual]
- 2026-11-16 M1 T21 ✓ menu dịch, recent, startup_ms (cd65a3b; AC-17.h ignore trên macOS — D42, kiểm tay khi ship; AC-26.a cần dòng log startup_ms — chưa có) · T13 ✓ nền UI: ipc, Fluent, stores, layout, phím tắt, khung vùng (d09669b)
- 2026-11-16 M1 T17 v body editor + tab Settings (e6a5120; D43 AC-07.f kích thuoc file -> NEEDS-CONFIRM) · T15 v thanh tab, menu, kéo, xung đot (22c46ea) · T14 v sidebar + workspace menu (904ec27) · T19 v tab Đã gui + waterfall (726ae47). T16 red qua rescue; T18 red refusal 2/3; T20 đang dev
- 2026-11-16 M1 T16 ✓ editor request (5649a04; D44 URL bar tự ghép query để hiển thị → NEEDS-CONFIRM AR-04) · T20 ✓ Settings (300a0ba) · T18 ✓ viewer (7959ac4). 22/23. TZ: engine 136/136 ✓; cli 1 lỗi (key Fluent bị coi hard-coded); app 7 lỗi (harness URL http://tauri.localhost sai trên macOS, ac24_d code Null); UI 9/91 lỗi → FixAccRust + FixAccUI đang sửa

## Session Continuity

Stopped at: M1 go xong — engine 23/23 DONE, acceptance suite xanh (4dae625)
Next: `/feature ship` (M1) — review đa lens + VERIFICATION AC-matrix; kiểm tay các mục [manual] + NEEDS-CONFIRM ở Blockers

<!-- RESUME RULE: session mới đọc STATE xong PHẢI verify Contract bằng ground-truth
     trước khi code tiếp: `codegraph query "<symbol>"` / `xd://mcp__codebase_memory_mcp_search_graph`
     các symbol trong Contract (tồn tại thật?) + `xd://mcp__codebase_memory_mcp_detect_changes` (code đổi gì từ session
     trước). State ghi ý định, code ghi sự thật — lệch nhau thì tin code, sửa STATE. -->
<!-- DONE RULE: kết thúc phase = rewrite STATE (Position/Decisions/Contract/Files/Next)
     TRƯỚC khi báo done. Chưa rewrite = phase chưa xong. -->
