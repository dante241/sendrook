# Run report — sendrook

- Run: 2026-11-16 12:34 → 2026-11-16 12:35
- Branch: `master` (not pushed)
- Stopped: **M1 plan: STATE next_action is not execute-phase — plan not approved**
- Phases DONE: none

## Steps

| Phase | Step | Exit | Minutes | Log |
|---|---|---|---|---|
| M1 | plan | 0 | 0 | `.cache/ckit/feature-run/20261116-1234/M1-plan.log` |

## Phase gate


## Commits

```
(none)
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

Logs: `.cache/ckit/feature-run/20261116-1234`
