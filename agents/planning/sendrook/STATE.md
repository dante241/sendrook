---
gsd_state_version: '1.0'
feature: sendrook
ticket: ""
branch: ""
status: planned
active_phase: "M1"
next_action: execute-phase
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
**Current focus:** M1-desktop-core (đã plan, chờ go)

## Current Position

Phase: M1 of 14 (M1-desktop-core) — M0 shipped
Plan: 1 of 1 (M1-01-PLAN: 23 task T0–T21 + TZ, tầng 2·1·6·3·9·1·1)
Status: planned
Vì sao phase này: mọi phase sau cần app GUI + IPC + i18n; M2/M3/M10 gắn panel vào layout store của M1.
Last activity: 2026-11-16 — /feature plan --auto: M1-CONTEXT (26 AC, D1–D35) + M1-01-PLAN, plan-review READY (vòng 2), phase_gate plan exit 0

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

## Session Continuity

Stopped at: M1 plan xong (status planned)
Next: /feature go (M1) — feed M1-01-PLAN vào engine_plan; T0 (tester) ∥ T1 scaffold; task engine song song (T9∥T11, T10/T11/T12) chạy trong `engine_worktree` để verify không đỏ ngẫu nhiên (Plan-review notes vòng 2)

<!-- RESUME RULE: session mới đọc STATE xong PHẢI verify Contract bằng ground-truth
     trước khi code tiếp: `codegraph query "<symbol>"` / `xd://mcp__codebase_memory_mcp_search_graph`
     các symbol trong Contract (tồn tại thật?) + `xd://mcp__codebase_memory_mcp_detect_changes` (code đổi gì từ session
     trước). State ghi ý định, code ghi sự thật — lệch nhau thì tin code, sửa STATE. -->
<!-- DONE RULE: kết thúc phase = rewrite STATE (Position/Decisions/Contract/Files/Next)
     TRƯỚC khi báo done. Chưa rewrite = phase chưa xong. -->
