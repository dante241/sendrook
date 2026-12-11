# M4B-VERIFICATION — history

Phạm vi: UC15, UC46, UC32 (phần thư mục dữ liệu). Range: `d129afd..cfac1df`. Ngày: 2026-12-11.

## UC/AC verdicts (nguồn: REQUIREMENTS.md + M4B-CONTEXT)
| UC | AC | Nguồn | Verdict | Bằng chứng (command → result; mutation: file:line, what broke → FAIL ✓) |
|----|----|-------|---------|-----------------------------------------------------------------------|
| UC15 | AC-01 | REQUIREMENTS, AR-01, AR-03, AR-05, AR-70, AR-71, AR-112 | PASS | (untouched) `E` ac01 ×7 ok; `sendrook-store` history_store 29 ok; layering 14 ok; `cargo deny check` advisories/bans/licenses/sources ok |
| UC15 | AC-02 | REQUIREMENTS, AR-10, AR-30, AR-50 | PASS | (untouched) `E` ac02 ×7 ok; cli acceptance_m4b 1 ok |
| UC15 | AC-03 | REQUIREMENTS, AR-50 | PASS | `E write_failed` ac03_a,b,c ok (10/10 runs) |
| UC15 | AC-04 | REQUIREMENTS, AR-83 | PASS | `E mask` ac04 ×7 ok; history_record 27 ok; secrets 14, secrets_auth 10, secrets_send 13 ok. Mutation crates/engine/src/history_mask.rs:29 `mask_url_userinfo(..)`→`false` → history_record::a_password_typed_into_the_url_is_masked_in_the_template FAILED ✓ (`E mask` 9 ok: userinfo clause only pinned in history_record) |
| UC15 | AC-05 | REQUIREMENTS, AR-85, AR-44 | PASS | `E body` ac05 ×6 ok; history_record 27 ok |
| UC15 | AC-06 | REQUIREMENTS, AR-85 | PASS | `E retention` ac06 ×6 ok; history_limits 6 ok; settings 6 ok. Mutation crates/engine/src/lib.rs:176 drop `user.history = HistorySettings::default()` → history_limits::invalid_history_limits_in_the_settings_file_fall_back_to_the_defaults FAILED ✓ |
| UC46 | AC-07 | REQUIREMENTS | PASS | `E search` ac07 ×10 ok in each of 10 consecutive full `E` runs (ac07_d 10/10); history_limits 6 ok. Mutation crates/engine/src/send.rs:348 `Id::monotonic()`→`Id::new()` → history_limits::rapid_sends_get_increasing_ids_in_send_order FAILED ✓ and `E ac07` loop: ac07_d FAILED on run 5 ✓ |
| UC15 | AC-08 | REQUIREMENTS | PASS | (untouched) `E` ac08 ×8 ok; history_api 41 ok; history_ipc 20 ok |
| UC15 | AC-09 | REQUIREMENTS | PASS | `E open` ac09 ×10 ok; chain 27 ok; history_api 41 ok. Mutation crates/engine/src/chain.rs:237 drop `.or_else(ancestry_of(..))` draft home → open::ac09_c_draft_resolves_response_refs_in_its_collection FAILED ✓ |
| UC15 | AC-10 | REQUIREMENTS | PASS | (untouched) `E` ac10 ×5 ok |
| UC46 | AC-11 | REQUIREMENTS | PASS | (untouched) `E` ac11 ×6 ok; transform 30 ok; body_diff_headers 1 ok |
| UC32 | AC-12 | REQUIREMENTS | PASS | `E data_dir` ac12 ×11 ok; data_dir 21 ok; history_store 29 ok. Mutation crates/engine/src/data_dir.rs:331 `in_jars`→`false && …` → data_dir::a_target_inside_the_jar_folder_of_the_current_one_is_the_same_folder + a_pending_move_into_the_old_jar_folder_is_abandoned FAILED ✓ (`E data_dir` 11 ok: cookies/ clause only pinned in data_dir) |
| UC15, UC32 | AC-13 | REQUIREMENTS, AR-03, AR-60, AR-61, AR-62 | NEEDS-CONFIRM | phần tự động PASS:  `cargo test -p sendrook-app --features acceptance --test acceptance_m4b` 9 ok; bindings 1 ok; detach_draft 2 ok. AC-13.g [manual native] → checklist |
| UC15 | AC-14 | REQUIREMENTS, AR-10 | PASS | (untouched) `E` ac14 ×4 ok; trash_history 9 ok |
| UC15, UC46 | AC-15 | REQUIREMENTS, AR-04, AR-125 | PASS | `A` (sidebar.test.ts) ok; `vitest run src/lib/components/history src/lib/components/viewer src/lib/stores src/lib/i18n src/lib/styles src/dev src/lib/windows src/lib/components/editor` 40 files / 714 ok (1 skipped); fidelity history-light 99.67 %/0.989, history-dark 99.67 %/0.990 PASS |
| UC15 | AC-16 | REQUIREMENTS, AR-04 | PASS | `A` (view.test.ts) ok; scoped vitest 714 ok |
| UC46 | AC-17 | REQUIREMENTS, AR-04 | PASS | `A` (compare.test.ts) ok; body_diff_headers 1 ok; scoped vitest 714 ok |
| UC46 | AC-18 | REQUIREMENTS | PASS | `A` compare.test.ts ac18 ok; response_history_id 2 ok; diff.test.ts ok. Mutation app/ui/src/lib/components/viewer/DiffView.svelte:71 drop `h.id !== self &&` → diff.test.ts ac18_a ×3 + ac18_c FAILED ✓ |
| UC32 | AC-19 | REQUIREMENTS, AR-04, AR-61 | NEEDS-CONFIRM | phần tự động PASS:  (untouched) `A` settings.test.ts ok (in m4b 57 ok). AC-19.j [manual native] → checklist |
| UC15, UC46, UC32 | AC-20 | REQUIREMENTS, AR-120, AR-122, AR-123 | PASS | i18n_codes 11 ok; `E codes` ac20 ×3 ok; scoped vitest src/lib/i18n ok |
| UC15, UC46, UC32 | AC-21 | REQUIREMENTS | PASS | `compare.py --evidence …/fidelity` → 41/41 pass, rc 0; lowest pixel auth-types-light 98.03 %; 58 WARN on 29 screens; REPORT.md unchanged after run |
| UC15, UC32 | AC-22 | REQUIREMENTS | PASS | `responsive.js --check --evidence …/responsive` → "PASS (committed report, current source)", rc 0 |
| UC15, UC46, UC32 | AC-23 | REQUIREMENTS, AR-112 | PASS | fmt, clippy -D warnings, deny, perf_response release 2 ok; `$TMPDIR sendrook-*` 0→0; `cargo test --workspace --all-features` exit 0 (2616 ok, sau T21 sửa danh mục contract ac26_e); `pnpm check` 0 lỗi; `pnpm test` 1915 ok; `test:acceptance` 953 ok / 1 skip (sau T21 sửa m4r ac28_a); build ok — HEAD cfac1df |

Ghi chú: AC-13.g và AC-19.j có phần `[manual]` native macOS (khởi động lại app, hộp chọn thư mục, Finder); phần tự động của hai AC đã PASS, phần tay nằm ở checklist dưới (chủ: user).

## Review findings (per dimension) — đã fix / còn lại
Chi tiết: `research/ship-review-1.md`. Ma trận vòng 0: `research/ac-matrix-round0.md` (21/23 PASS; AC-07 flaky → AC-23).
- **security** (4 P2 + 2 P3): đích dời thư mục trong `cookies/` xoá dữ liệu → T14; mật khẩu userinfo URL + 7 field auth chưa che → T15; body form không cắt → T15; quyền file 0600 + probe theo symlink → T14. Đã fix hết.
- **correctness** (5 P2 + 4 P3 + test yếu): giới hạn sai trong settings.json xoá history (T16); prune IO trên thread async (T16); bản nháp mất tham chiếu response() (T17); hoàn tác dán cURL xoá request (T19); changed_headers thiếu ở Body (T18); so response với chính nó (T18); giới hạn chụp lúc bắt đầu gửi, preview đọc 1 MiB/dòng (T16); tab chưa lưu mất draft khi chuyển cửa sổ, chọn history không reset (T19); test ac13_a/ac15_l/AC-03.a đo nguồn (T20). Đã fix hết.
- **convention** (3 P2 + 3 P3): CHANGELOG + bản đồ kiến thức (đóng phase); sheet Save to Collection thiếu fixture/responsive (T19); nhãn thời gian dựng tay ×3 (T19); cặp màu PopUp vào contrast test, key app-data-dir sang app.ftl, `.error` trùng (T19). Đã fix hết.
- Còn lại (không chặn): 2 cảnh báo a11y `aria-activedescendant` có từ M4R (`SectionTabs.svelte`, `LeakFix.svelte`); viền trắng 7 px của sidebar che mép trái vùng nội dung (ghi ở STATE).

## Converge rounds
- Vòng 1 (user duyệt): T14 `fix` thư mục dữ liệu · T15 che secret · T16 history engine (Id::monotonic, giới hạn khi load/ghi, prune nền, preview 64 KiB) · T17 chain bản nháp · T18 compare (changed_headers, `ResponseView.history_id`) · T19 UI (undo cURL, `window_detach` draft, reset chọn, helper nhãn, fixture save-to-collection) · T20 test đo thật · T21 danh mục test cũ (contract ac26_e, m4r ac28_a). Mutation sau vòng 1: AC-04, 06, 07, 09, 12, 18 — đều FAIL khi phá ✓. AC-07: `acceptance_m4b` 10/10 lần liền.

## NEEDS-CONFIRM
| AC | Chặn bởi | Ai xác nhận | Khi nào / ở đâu | Bằng chứng đã có |
|---|---|---|---|---|
| AC-13.g | app tự khởi động lại + dời dữ liệu chỉ thấy trên bản native | user | lần mở app tiếp theo (`pnpm tauri dev` hoặc bản build) | engine `data_dir` 21 ok + acceptance ac12 ×11 ok (dời lúc khởi động, rollback, D40) |
| AC-19.j | hộp chọn thư mục native + Show in Finder | user | cùng lúc trên | UI `settings.test.ts` (m4b) ok cho luồng sau khi chọn |

## Manual checklist
- AC-13.g · In the built app: Settings › Data › Change…, choose an empty folder, confirm `data-dir-alert` → app quits and relaunches by itself · relaunched app shows the new path in Settings › Data; the new folder holds `history.sqlite` (+ `cookies/`); old folder no longer has `history.sqlite*`/`cookies/`; History sidebar still lists earlier sends; status message "Data folder moved…" once.
- AC-19.j · Settings › Data › Change… · the native macOS folder picker opens (cancel → nothing changes, no restart).
- AC-19.j · Settings › Data › Show in Finder · Finder opens a window on the effective data folder (default `~/Library/Application Support/Sendrook`, or the custom folder after a move).

## Kết luận: 21/23 PASS, 2 NEEDS-CONFIRM (AC-13.g, AC-19.j kiểm tay native; phần tự động PASS), 0 FAIL. phase_gate: `M4B: PASS 21 · FAIL 0 · NEEDS-CONFIRM 2 → CONDITIONAL`. Phase done? YES-có-điều-kiện.
