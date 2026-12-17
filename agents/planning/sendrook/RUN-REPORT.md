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

## M12R-architecture — đo cuối phase (2026-12-17, cây sau T30 `f3efbe41`)

Base = `db3f0b80` (trước commit plan M12R). Số đo từ cây hiện tại; số AC-05/06/03/04 khớp `cargo test -p sendrook-engine --test layering` (159 passed).

| Chỉ số | Base | Sau M12R | Ghi chú |
|---|---|---|---|
| LOC engine (`crates/engine/src`, mọi `.rs`, `wc -l`) | 49 006 (124 file; plan ghi 48.9k) | 34 918 (82 file) | −14 088 (−29%) |
| 4 cạnh ngược có tên (`assertions → send`, `history → send`, `history → monitor`, `monitor → history`) | 4 | 0 | `cycles::ac05_a_named_back_edges_are_gone` |
| Cạnh ra của `session` | 14 module | 14 (không thêm) | `cycles::ac05_a_session_edges_did_not_grow` |
| Cỡ SCC module lớn nhất của engine | 26 | 24 = `PIN_LARGEST_SCC` | monitor/report rời nhóm, `run` vào; chỉ được hạ |
| `RequestKind::` trong `session.rs` / `send.rs` (code prod) | 17 / 17 | 9 / 7 = `PIN_SESSION` / `PIN_SEND` | `ratchet::ac06_g_request_kind_ratchet` (send.rs có thêm 2 trong `mod tests`) |
| `RequestKind::` toàn `crates/engine/src` (mọi chỗ / bỏ khối `#[cfg(test)] mod`) | 70 / 66 | 49 / 45 | còn lại nhiều nhất: session 9, send 9, error 9, export 5, leaks 4 |
| Static thay đổi được trong code prod | — | 1 (`SPAWN_LOCK`, `crates/process/src/lib.rs`) | `statics::ac04_a_*`, allowlist 1 mục |
| Chỗ spawn process ngoài `sendrook-process` (code prod) | — | 0 | `spawns::ac03_a_*`; còn `Command::new` chỉ trong `#[cfg(test)]` của `engine/src/git.rs` và `git/src/testkit.rs` |

LOC crate mới (`wc -l`, `src/` + `tests/`):

| Crate | Lớp | `src` | `tests` |
|---|---|---|---|
| `sendrook-test-support` | dev | 4 567 | 0 |
| `sendrook-process` | L2 | 342 | 0 |
| `sendrook-storage` (thay `store`) | L2 | 1 920 | 1 165 |
| `sendrook-proto-mqtt` | L3 | 2 935 | 0 |
| `sendrook-ai` | L5 | 2 790 | 0 |
| `sendrook-mock` | L5 | 1 370 | 0 |
| `sendrook-load` | L5 | 986 | 0 |
| `sendrook-monitor` | L5 | 425 | 0 |
| `sendrook-report` | L5 | 907 | 0 |
| `sendrook-platform` | L6a | 649 | 0 |

SCC 24 module còn lại: `assertions, auth, chain, config, console, drafts, examples, graphql, headers, history, history_mask, leaks, oauth2, ops, plugins, response, run, scripts, send, settings, trust, undo, vars, watch`; cạnh giữ nhóm: `drafts ↔ send`, `vars ↔ assertions`, `send → history` (Backlog ROADMAP, đợt hai).
