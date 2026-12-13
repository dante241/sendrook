# M6B-VERIFICATION — automation-gui

> Nghiệm thu phase M6B bám AC. Nguồn chân lý: REQUIREMENTS.md (UC52, UC63) + M6B-CONTEXT.md (AC-01..AC-23, `### Mệnh đề`). Không có đặc tả ngoài.
> Vòng 0 (2026-12-13, HEAD `b91e7ad`): 3 reviewer (security, correctness, convention; chỉ đọc code) + 3 tester (engine AC-01..08, app AC-09..16, UI AC-17..23) chạy "Cách verify" trong worktree riêng + một mutation mỗi AC.

## UC/AC verdicts

| UC | AC | Nguồn | Verdict | Bằng chứng |
|---|---|---|---|---|
| UC52, UC63 | AC-01 | ROADMAP, AR-60 | PASS | model `m4b_model m6b` 4/4, `bindings` 2/2, acceptance `m6b::model` 3/3; mutation `Schedule tag` bị bắt |
| UC52 | AC-02 | REQUIREMENTS | PASS | runner `load_spec::` 8/8, run_ipc `load::` 14/14; mutation `"" => Some(0)` bị bắt |
| UC63 | AC-03 | REQUIREMENTS | PASS | runner `schedule::` 7/7; mutation `find_next_occurrence(.., true)` bị bắt |
| UC63 | AC-04 | REQUIREMENTS | PASS | store `runs::` 9/9, acceptance 7/7; mutation thứ tự prune bị bắt |
| UC52, UC63 | AC-05 | REQUIREMENTS, D18 | PASS | PASS (sau converge 1-2). T17 `be3471d` khoá `(workspace_id, root)`, test `a_copy_at_another_root_neither_sees_nor_changes_the_saved_entries`; T20 nhận lại mục có root không còn (D61), test `entries_whose_root_is_gone_are_adopted_by_the_workspace_at_its_new_root`; giới hạn ghi ở D62. Vòng 0: | review security P2: monitor/load test đã lưu chỉ khoá theo `workspace_id`, bản sao không tin cậy ở root khác sửa được của bản gốc (`crates/engine/src/saved.rs:10-15,42-48,76,86`) → T17 |
| UC63 | AC-06 | REQUIREMENTS | PASS | runner `monitor_run::` 6/6, `run_history::` 4/4; mutation streak bị bắt |
| UC52, UC63 | AC-07 | REQUIREMENTS, D27 | PASS | `loadtest_window::` 7/7, `contract` 50/50, acceptance `m6b::windows` 8/8 |
| UC52, UC63 | AC-08 | REQUIREMENTS | PASS | vitest commands+sidebar 139/139, `menu` 10/10 |
| UC52 | AC-09 | REQUIREMENTS | PASS | run_ipc `load::start::` 6/6; mutation `emit` thay `emit_to` bị bắt |
| UC52 | AC-10 | REQUIREMENTS | PASS | `load::export::` 5/5 |
| UC52 | AC-11 | REQUIREMENTS | PASS | vitest loadtest 32/32 |
| UC52 | AC-12 | REQUIREMENTS | PASS | như AC-11; mutation elapsed bị bắt |
| UC52 | AC-13 | REQUIREMENTS | PASS | `chart-scale`, `line-chart`; mutation trục y bị bắt |
| UC63 | AC-14 | REQUIREMENTS | NEEDS-CONFIRM | PASS (a–e); NEEDS-CONFIRM AC-14.f [manual]. run_ipc `monitors::scheduler::` |
| UC63 | AC-15 | REQUIREMENTS, AR-84 | NEEDS-CONFIRM | PASS (sau converge 1); NEEDS-CONFIRM AC-15.b ý focus, AC-15.f [manual]. T18 `49256b6`: vẫn cảnh báo khi tắt lịch sử (test `run_ipc monitors::alert`), câu chữ số nhiều/không có environment/lỗi assertion. Vòng 0: | review security: khi history store tắt, monitor lỗi không có cảnh báo nào (`crates/engine/src/monitor.rs:134`, `app/src-tauri/src/monitors.rs:150`); câu thông báo "failed 1 times", "()" khi không có environment, nguyên nhân rỗng khi lỗi do assertion → T18. AC-15.b ý cửa sổ focus cuối và AC-15.f: NEEDS-CONFIRM [manual] |
| UC63 | AC-16 | REQUIREMENTS | PASS | PASS (sau converge 1-2). T17: `run_history_get` theo workspace (test `run_history_get_of_another_workspaces_run_is_not_found`); T20: `monitor_list` khi tắt lịch sử. Vòng 0: | review correctness: `run_history_get` không giới hạn theo workspace (`crates/engine/src/history/runs.rs:76-81`) → T17 |
| UC63 | AC-17 | REQUIREMENTS | PASS | vitest monitors 25/25 |
| UC63 | AC-18 | REQUIREMENTS | PASS | vitest monitors 23/23 |
| UC63 | AC-19 | REQUIREMENTS, D28 | PASS | PASS (sau converge 1). T17: mute từ cửa sổ bất kỳ (tests `mute_from_another_workspaces_window_…`, `mute_from_main_with_no_workspace_open_…`); T19 `905a6d0`: test tổng lỗi AC-19.e, sheet Save mount ngoài sidebar. Vòng 0: | review P1: "Mute 1 Hour" trên thẻ ở cửa sổ của workspace khác trả `saved.not_found` (`app/src-tauri/src/commands/monitor.rs:57-68`) → T17; tester P2: tổng lỗi của run collection không được assert (AC-19.e) → T19 |
| UC52, UC63 | AC-20 | REQUIREMENTS | PASS | `monitor_codes::` 3/3, `sendrook-i18n`, parity; dạng số nhiều → T18 |
| UC52, UC63 | AC-21 | REQUIREMENTS | PASS | compare.py 48/48, loadtest-light 98.79 % / 0.980, dark 98.70 % / 0.980; mask D54 đã ghi |
| UC52, UC63 | AC-22 | REQUIREMENTS | PASS | responsive `--check` PASS; màn mới chưa có fixture → T19 |
| UC52, UC63 | AC-23 | REQUIREMENTS | PASS | cả chuỗi TZ xanh (fmt, clippy, workspace tests, i18n, deny, pnpm check/test/acceptance, fidelity, responsive) |

## NEEDS-CONFIRM (đóng phase có điều kiện)
| AC | Chặn bởi gì | Ai xác nhận | Khi nào | Theo dõi |
|---|---|---|---|---|
| AC-14.f | ngủ/thức máy thật | user | lúc review app | STATE.md Blockers |
| AC-15.b (ý cửa sổ focus cuối, D60) | MockRuntime không lái focus | user | lúc review app | STATE.md Blockers |
| AC-15.f | thông báo OS thật trên bản `.app` release | user | lúc review app | STATE.md Blockers |

## Review findings
- **security:** P2 khoá `(workspace_id, root)` (AC-05) · P2 mute từ workspace khác (AC-19.b) · P2 không có cảnh báo khi history tắt (AC-15.a) · P3 mở report HTML của workspace chưa tin cậy (ghi lại, không sửa ở phase này).
- **correctness:** P1 mute từ workspace khác (AC-19.b, AC-16.c) · P2 `run_history_get` (AC-16.e) · P3 câu thông báo (AC-15.a, AC-20) · P3 race mở cửa sổ (giống mẫu Runner) · P3 mask D54 ngoài chữ của AC-21 (D54 cho phép).
- **convention:** P2 bản đồ kiến thức chưa có M6B + `runners_left_by` đổi tên · P2 CHANGELOG · P2 sheet/runs/run record chưa có fixture · P3 comment test trích mã quyết định · P3 header vi tiếng Anh · P3 helper trùng trong `run_ipc`.

## Converge rounds
| Round | AC/finding FAIL vào | Task sinh ra | Kết quả |
|---|---|---|---|
| 0 (TZ) | cổng TZ: pin của phase trước, harness T0 | T14, T15, T16 | TZ xanh |
| 1 | AC-05, AC-15, AC-16, AC-19 + convention P2 | T17, T18, T19 | merged; re-review security: hết finding (P3 report HTML để lại); correctness: 2 P2 mới |
| 2 | P2 mới: monitor của workspace đã chuyển chỗ, `monitor_list` khi tắt lịch sử | T20 (+ regenerate bindings `a630459`) | merged; re-review: cả hai RESOLVED; P2 ổ đĩa tháo ra coi như mất → D62 chấp nhận, user review; P3 kiểm tra fs đồng bộ |

## Kết luận
Sau 2 vòng converge: **PASS 21 · FAIL 0 · NEEDS-CONFIRM 2** (AC-14 ý 14.f, AC-15 ý 15.b cửa sổ focus cuối và 15.f, đều [manual], user xác nhận khi review app).
Cổng TZ cuối trên master (HEAD sau T20): fmt, clippy `-D warnings`, `cargo test --workspace`, `sendrook-i18n`, `cargo deny`, `pnpm check/test/test:acceptance` xanh; fidelity + responsive chụp lại sau khi regenerate bindings.
Để lại có ghi nhận: P3 mở report HTML của workspace chưa tin cậy; P3 race mở cửa sổ LoadTest (giống Runner); D62 ổ đĩa tháo ra.

`phase_gate --check verification`: M6B: PASS 21 · FAIL 0 · NEEDS-CONFIRM 2 → CONDITIONAL
