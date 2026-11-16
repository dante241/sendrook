# Run report — sendrook

- Run: 2026-11-16 00:58 → 2026-11-16 05:30
- Branch: `master` (not pushed)
- Stopped: **M1: gate not DONE — M1: PASS 16 · FAIL 0 · NEEDS-CONFIRM 10 → CONDITIONAL**
- Phases DONE: none

## Steps

| Phase | Step | Exit | Minutes | Log |
|---|---|---|---|---|
| M1 | plan | 0 | 58 | `.cache/ckit/feature-run/20261116-0058/M1-plan.log` |
| M1 | go | 0 | 122 | `.cache/ckit/feature-run/20261116-0058/M1-go.log` |
| M1 | ship | 0 | 90 | `.cache/ckit/feature-run/20261116-0058/M1-ship.log` |

## Phase gate

- M1: exit 0 · M1: PASS 16 · FAIL 0 · NEEDS-CONFIRM 10 → CONDITIONAL

## Commits

```
ea93a34 docs: M1 ship verification - 16 pass, 10 needs-confirm, converge rounds 1-3
6cd0fdc fix: M1 - T40 i18n fallback probe builds with the model dependency
5630edf fix: M1 - T39 restore i18n dependency on model with Translator::diagnostic
7ac51b6 fix: M1 - T38 clear startup settings error after save, recent workspaces owned by Rust
e512427 fix: M1 - T37 pause tab saving during workspace switch, close removed request without error toast
ea9c98c fix: M1 - T35 drop a request deleted on disk only while its file is missing, also on discard
2e0fc07 fix: M1 - T36 multipart keeps the picked file name and type when reading the resolved path
3826254 chore: M1 - T34 run acceptance suites in CI, debug-safe perf tests, drop dead code and unused dep, changelog
0036f8e test: M1 - T33 harden acceptance tests for fallback, rename cycle, watcher ignore, disabled params, source label, error details
8917488 fix: M1 - T30 testable menu labels, rebuild menu on language change, app menu titled Sendrook
3c48d87 fix: M1 - T29 surface settings load error at boot, keep broken file, log startup_ms from process start
7b889bf feat: M1 - T28 show binary body file size via workspace_file_size command
3e26c16 fix: M1 - T22 drop deleted request on take-disk, detect external change before save, item_file without session lock
941950a fix: M1 - T32 split long invalid UTF-8 lines so response pages stay within budget
c0a536c fix: M1 - T31 send files by the resolved path that passed the workspace check, reject dangling links outside root
c22d2f1 fix: M1 - T24 keep tabs opened while a workspace switch is in flight
97c7fe2 fix: M1 - T25 commit pending URL and body edits before send and save, reload clean editors on disk change
017b40f fix: M1 - T27 sidebar drop index counts position after removing dragged siblings
019d645 fix: M1 - T26 settings save merges onto latest engine copy, language list from available locales
42eeed3 fix: M1 - T24 reload open clean tabs on disk change and keep workspace on failed switch
83d01ed fix: M1 - T23 keep query param description and extra fields on URL edit
cb80582 docs: M1 go done - plan ticked, decisions D42-D44, STATE handoff to ship
4dae625 fix: M1 acceptance suite green: platform IPC origin, toast details, filter, intl units, editor load races
7959ac4 feat: M1 - T18 response viewer: pretty JSON tree, raw, preview, hex, headers, cookies, search and paging
300a0ba feat: M1 - T20 settings screen: network, display, language and data folder
5649a04 feat: M1 - T16 request editor: method, URL bar with curl paste, params, headers and auto headers
726ae47 feat: M1 - T19 sent panel with headers, redirects, TLS details and timing waterfall
904ec27 feat: M1 - T14 sidebar tree with filter, inline edits, undo delete, drag move and workspace menu
22c46ea feat: M1 - T15 tab bar with pin/close menus, drag reorder and disk conflict dialog
e6a5120 feat: M1 - T17 body editor and request settings tab with inherited values
57bcb56 docs: add M1B macOS polish phase (design system, native feel) before M2
d09669b feat: M1 - T13 UI foundation: IPC wrapper, Fluent runtime, stores, layout, shortcuts, region shells
cd65a3b feat: M1 - T21 app adapter behaviour: translated menu, recent workspaces, startup timing
fac56e5 feat: M1 - T10 engine send: drafts, user defaults layer, path params, workspace path guard, curl import/export
14059f1 feat: M1 - T12 engine watcher: reload and diff on disk changes, draft conflicts, self-write filtering
873be49 feat: M1 - T9 engine ops: drafts, item mutations with undo, settings explain, user settings io
8fe74ca feat: M1 - T11 engine response store: per-tab send, paged text views, search, byte ranges, spill cleanup
4d9ddd7 feat: M1 - T3 Tauri IPC adapter: D17 commands, typed bindings, error shape, capabilities
d6d83ba feat: M1 - T8 workspace watcher, local state, atomic write fault hook, safe rename cycles
f5cd751 feat: M1 - T6 Fluent i18n crate, en/vi locales for errors/cli/menu, CLI --lang
188856f feat: M1 - T7 http TLS info, extra roots, shared auto headers and wire body
08dbb1b feat: M1 - T5 curl import/export and token-based JSON/XML pretty printers
700f887 feat: M1 - T4 model logic: url/params sync, bulk text, settings explain, set-cookie parse, recent list
81e0878 feat: M1 - T2 IPC/engine contract skeleton: model DTOs, import surface, engine modules and error codes
505a52a test: M1 - T0 acceptance suite for desktop core
6b89ebe feat: M1 - T1 scaffold import/i18n crates, Tauri app shell and UI toolchain
7299e6c docs: M1 plan desktop core
```

## Blockers / NEEDS-CONFIRM (STATE.md)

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

Logs: `.cache/ckit/feature-run/20261116-0058`
