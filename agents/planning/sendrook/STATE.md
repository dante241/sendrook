---
gsd_state_version: '1.0'
feature: sendrook
ticket: ""
branch: ""
status: executing
active_phase: "M0"
next_action: ship-phase
next_phases: ["M0"]
progress:
  total_phases: 8
  completed_phases: 0
  percent: 0
last_updated: "2026-11-15"
---

# State — Sendrook

> Bộ nhớ sống. Đọc ĐẦU TIÊN mỗi session. Giữ < 100 dòng — DIGEST không archive.
> Frontmatter ràng buộc parser: `---` ở ký tự đầu file · KHÔNG comment trong `progress:` · `next_phases` single-line `["M1"]`.
> `ticket`/`branch`: TUỲ CHỌN — điền ở `/feature new` nếu user muốn, để trống được. KHÔNG ép ticket/nhánh.

## Project Reference

See: agents/planning/sendrook/PROJECT.md · ROADMAP: agents/planning/sendrook/ROADMAP.md
**Core value:** API client local-first, mở < 1s, collection git-friendly, cùng engine Rust cho GUI và CLI/CI.
**Current focus:** M0-foundation (gate 1 đã duyệt)

## Current Position

Phase: M0 of 8 (M0-foundation)
Plan: 1 of 1 (M0-01-PLAN, 9 task)
Status: executing
Vì sao phase này: mọi phase sau cần model + executor; không có core thì GUI/CLI không có gì để gọi.
Last activity: 2026-11-15 — /feature new: điền PROJECT/REQUIREMENTS/ROADMAP

## Accumulated Context

### Decisions (append, 3-5 cái gần nhất; full ở PROJECT.md — ghi CẢ lý do)
- M0: Cargo workspace, core tách UI — GUI/CLI dùng chung engine
- M0: lưu YAML 1 request/file — git diff được
- M1: Tauri 2 + Svelte 5 + CodeMirror 6 — editor code có sẵn, nhẹ hơn Electron
- M4: rquickjs — chạy script Postman JS cũ
- M0: HTTP hyper + tokio-rustls thay reqwest — đo timing từng chặng, giữ header chính xác
- ALL: luật kiến trúc ở ARCHITECTURE.md là ràng buộc cứng; chuẩn hành vi Postman

### Contract — phase sau CẦN BIẾT (append mỗi khi phase xong)
<!-- Những gì phase này để lại mà phase sau sẽ gọi/dùng. Symbol thật, không mô tả chung. -->
- M0: `sendrook_engine::Engine::{new, create_workspace, open_workspace, open_request_file, execute, execute_blocking}`, `ExecutionResult::{Completed{response,sent,warnings: Vec<Diagnostic>}, Cancelled}`, `EngineError::code()`; `sendrook_http::send(&ResolvedRequest,&SendOptions,CancellationToken)`; `sendrook_workspace::{create,open,save,read_request_file,Opened,FileIndex,MANIFEST}`; model types + `Diagnostic` (i18n)

### Files touched (per phase, để resume verify bằng code-intel)
- M0: crates/{model,workspace,http,engine,cli}/**, Cargo.toml, deny.toml, .github/workflows/ci.yml, README.md — commit 6108073..ce5f984

### Blockers/Concerns
None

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

## Session Continuity

Stopped at: M0 go xong (engine DONE); chưa ship
Next: /feature ship (review đa góc + test theo AC → M0-VERIFICATION.md). Ghi chú cho ship: (1) AC-11 nhánh `send` file trong workspace chỉ có test ở engine + smoke tay; (2) `Engine::new()` có 1 `expect` (allow + comment) vì chữ ký `-> Engine` cố định; (3) file spill chưa có dọn dẹp; (4) h2 header gom theo tên (hyper); (5) multipart test dựa feature `io` của tokio-util bật gián tiếp

<!-- RESUME RULE: session mới đọc STATE xong PHẢI verify Contract bằng ground-truth
     trước khi code tiếp: `codegraph query "<symbol>"` / `xd://mcp__codebase_memory_mcp_search_graph`
     các symbol trong Contract (tồn tại thật?) + `xd://mcp__codebase_memory_mcp_detect_changes` (code đổi gì từ session
     trước). State ghi ý định, code ghi sự thật — lệch nhau thì tin code, sửa STATE. -->
<!-- DONE RULE: kết thúc phase = rewrite STATE (Position/Decisions/Contract/Files/Next)
     TRƯỚC khi báo done. Chưa rewrite = phase chưa xong. -->
