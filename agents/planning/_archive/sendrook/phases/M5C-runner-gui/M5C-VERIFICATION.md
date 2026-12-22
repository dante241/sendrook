# M5C-VERIFICATION — runner-gui

> Nghiệm thu phase M5C bám AC. Nguồn chân lý: REQUIREMENTS.md (UC20, UC47, UC48) + M5C-CONTEXT.md (AC-01..AC-32, `### Mệnh đề`). Không có đặc tả ngoài.
> Vòng 0 (2026-12-13, HEAD `1f6327b`): 3 reviewer (security, correctness, convention; chỉ đọc code) + 2 tester (worktree riêng, chạy "Cách verify" + mutation mỗi AC) + gate AC-32. Converge 1: T18-T21 (`3f6d028`..`ca67efd`), evidence fidelity/responsive chụp lại `a61cf1d`, re-review security + correctness RESOLVED.

## UC/AC verdicts

| UC | AC | Nguồn | Verdict | Bằng chứng (output/SQL/file:line) |
|----|----|-------|---------|-----------------------------------|
| UC47 | AC-01 | REQUIREMENTS, AR-90, AR-110 | PASS | `scripts_types` 21/21, `scripts_store` 16/16, engine acc m5c 60/60; mutation: bỏ `format_version.max(ASSERTIONS_FORMAT_VERSION)` (workspace/src/lib.rs) → FAIL ✓ |
| UC47 | AC-02 | REQUIREMENTS, AR-120 | PASS | `--test assertions` 42/42 + acc m5c; mutation: header `eq_ignore_ascii_case`→`==` (assertions.rs) → FAIL ✓ |
| UC47 | AC-03 | REQUIREMENTS, AR-120 | PASS | `--test assertions` + acc m5c; mutation: mảng `contains` `.any`→`.all` → FAIL ✓ |
| UC47 | AC-04 | REQUIREMENTS, AR-30, AR-82 | PASS | pipeline + acc m5c; mutation: rows trước script tests (send.rs) → FAIL ✓ (guard dependency sống sót: vô hại, response dependency bị bỏ, `ac04_f` đo kết quả) |
| UC47 | AC-05 | REQUIREMENTS, AR-31, AR-83 | PASS | Vòng 0 FAIL (P1 security+correctness: giá trị cookie jar lọt `reason.args` ở send/runner/`send_json`). Converge 1 T18 `ff38bf6`: `--test assertions` 43/43 (`ac05_c_jar_cookie_echoed_*`), `--test runner` 134/134 (`ac05_e_*` có ca echo), acc m5c 60/60; revert fix → test mới FAIL ✓; re-review security + correctness RESOLVED |
| UC47 | AC-06 | REQUIREMENTS, AR-86 | PASS | `--test assertions schema` 7/7 + acc m5c; mutation: `return Ok(())` đầu `validate` (schema.rs) → FAIL ✓ |
| UC47 | AC-07 | REQUIREMENTS, AR-86, AR-90 | PASS | `--test assertions openapi` 10/10 + acc m5c; mutation: đếm segment literal → 0 (openapi.rs) → FAIL ✓ |
| UC47 | AC-08 | REQUIREMENTS, AR-62, AR-120, AR-121, AR-122 | PASS | `i18n_codes` 21/21 + eval + acc m5c::codes; mutation: `reason: outcome.err()`→`None` → FAIL ✓ |
| UC47 | AC-09 | REQUIREMENTS, AR-90 | PASS | `--test bruno` 23/23 (converge T20 `3f6d028`: Bruno không toán tử = eq, cảnh báo đúng toán tử), import acc m5c 8/8; mutation: `"neq"`→`Eq` → FAIL ✓ |
| UC47 | AC-10 | REQUIREMENTS, AR-90 | PASS | `postman_export` 24/24, `har_export` 14/14, `openapi_export` 15/15 + acc m5c; mutation: bỏ cảnh báo `assertions_dropped` postman → FAIL ✓ |
| UC47 | AC-11 | REQUIREMENTS, ROADMAP, AR-30 | PASS | `run_cli assertions` 5/5, `send_scripts assertion` 4/4 (lọc sửa D66), cli acc m5c 7/7; mutation: `TestSource::Assertion`→`Script` → FAIL ✓ |
| UC47 | AC-12 | REQUIREMENTS, AR-53, AR-120 | PASS | vitest `scripts`+`viewer` 121/121, UI acc m5c 61/61; mutation: `update()` chỉ gửi hàng sửa (AssertionsTable.svelte) → FAIL ✓ |
| UC47 | AC-13 | REQUIREMENTS | PASS | `compare.py`: `scripts-tests-light` 98.53%/0.952, không còn mask `M5C`; evidence mới `a61cf1d` 46/46 |
| UC20 | AC-14 | REQUIREMENTS, AR-52 | PASS | `--test runner events` 11/11; mutation: bỏ `halt && items.is_empty()` (run.rs) → FAIL ✓ |
| UC20 | AC-15 | REQUIREMENTS, AR-03, AR-82 | PASS | engine `--test runner` 134/134, cli `run_cli reports` 7/7, `exit` 13/13, app `run_ipc export` 6/6; mutation `target_path "."→"ws"` → FAIL ✓ |
| UC20 | AC-16 | REQUIREMENTS, AR-60, AR-61, AR-84 | PASS | app `windows runner` 11/11, `contract` 43/43, `bindings` 1/1; mutation: `open_runner` không dùng lại cửa sổ → FAIL ✓ |
| UC20 | AC-17 | REQUIREMENTS | PASS | vitest `commands`+`sidebar`, `--test menu` 9/9, UI acc m5c (`ac17_b/c` sửa theo `MenuEntry.label`, f7bfab8); mutation: `runTarget` dùng chính request → FAIL ✓ |
| UC20 | AC-18 | REQUIREMENTS, AR-31 | PASS | vitest runner; mutation: `keepOrder` đảo → 6 FAIL ✓; converge T19 `dd29bb3`: retarget chờ run cũ kết thúc (test `d57_confirmed_retarget_*`, revert → FAIL ✓) |
| UC20 | AC-19 | REQUIREMENTS, AR-30, AR-53 | PASS | vitest runner; mutation: `dirty` không lọc theo plan → FAIL ✓; converge T21 `ca67efd`: `ac19_a_one_draft_shows_the_singular_notice` (DOM) |
| UC20 | AC-20 | REQUIREMENTS, ROADMAP | PASS | Vòng 0: theo chữ AC nhưng trái D14 (GUI 1 iteration + 3 hàng → CLI chạy 3). D65 sửa AC-20; converge T19 `dd29bb3`: `ci-hint` ghi `--iterations N` khi khác số CLI tự chọn, 4 test CI revert → FAIL ✓; re-review RESOLVED |
| UC20 | AC-21 | REQUIREMENTS, ROADMAP, AR-30, AR-52, AR-61 | PASS | app `run_ipc progress` 2/2, vitest runner; mutation Rust `requests: None` → FAIL ✓; vòng 0 mutation UI `requests: s.order` sống sót (P2) → converge T21 `ca67efd` `ac21_run_start_sends_only_the_ticked_requests_in_the_users_order`, mutation → FAIL ✓ |
| UC20 | AC-22 | REQUIREMENTS, AR-34 | PASS | app `run_ipc cancel` 3/3, vitest runner; mutation: `cancel_run` không huỷ → FAIL ✓ |
| UC20 | AC-23 | REQUIREMENTS, ROADMAP, AR-125 | PASS | vitest runner (`d60_fixture_runner_reads_failed_2_*`); mutation: `notPassed`→`outcome==='failed'` → FAIL ✓ |
| UC20 | AC-24 | REQUIREMENTS, AR-33, AR-83 | PASS | vitest runner + `app-commands`; mutation: điều kiện fallback `window_open` đảo → FAIL ✓ |
| UC20 | AC-25 | REQUIREMENTS, ROADMAP, AR-83 | PASS | app `run_ipc export` 6/6; mutation: `default_path` bỏ `sendrook-reports` → FAIL ✓ |
| UC20 | AC-26 | REQUIREMENTS, AR-82 | PASS | app `run_ipc gate` 5/5; mutation: bỏ `run_preflight` → FAIL ✓ |
| UC20 | AC-27 | REQUIREMENTS | PASS | vitest `menu-bridge`, UI acc `ac27_b` (⌘W qua `close-tab`, f7bfab8); mutation: mọi lệnh forward → FAIL ✓ |
| UC20, UC47, UC48 | AC-28 | REQUIREMENTS, AR-120, AR-121, AR-122, AR-123 | PASS | `sendrook-i18n` 17/17, `i18n_codes` 21/21, vitest i18n; mutation đổi tên key vi → parity FAIL ✓; `runner.ftl` `}` thụt lề (f7bfab8) |
| UC20 | AC-29 | REQUIREMENTS | PASS | `compare.py` 46/46 (evidence `a61cf1d` sau converge): `runner-light` 98.33%/0.962, `runner-dark` 98.37%/0.957; mutation vẽ khối đỏ lên capture → FAIL ✓; mask D39/D59/D64 (D63/D64) |
| UC20, UC47, UC48 | AC-30 | REQUIREMENTS, AR-126 | PASS | `responsive.js --check` PASS, `src_hash` hiện tại; 0 phát hiện ở 1024×700/1285×810/1600×1000 cho mọi màn |
| UC48 | AC-31 | REQUIREMENTS, AR-82, AR-125 | PASS | vitest settings (`trusted.test.ts` 8/8); mutation: lọc revoke `!==`→`===` → FAIL ✓ |
| UC20, UC47, UC48 | AC-32 | REQUIREMENTS, AR-01, AR-03, AR-60, AR-100, AR-112 | PASS | TZ verify `78aa8cf` xanh; sau converge chạy lại: fmt, clippy `-D warnings`, `cargo deny`, `sendrook-i18n`, `pnpm check/test`, `test:acceptance m5c` 61/61, compare/responsive PASS; `cargo test --workspace --all-features --exclude sendrook-i18n --no-fail-fast` 3780 passed, 0 failed |

## NEEDS-CONFIRM (đóng phase có điều kiện)

| AC | Chặn bởi gì | Ai xác nhận | Khi nào / ở đâu | Theo dõi tại |
|----|-------------|-------------|-----------------|--------------|
| — | — | — | — | — |

## Review findings (per dimension)

- **security:** P1 cookie jar lọt `reason.args`/`error` ở send (`send.rs` học secret trước khi jar thêm `Cookie`) và runner/`send_json` không gọi `mask_test` (→ T18, RESOLVED). Sạch: schema/OpenAPI trong gốc workspace, không tải `$ref` từ xa, regex giới hạn, capability `runner.json` tối thiểu, slot run, trust gate.
- **correctness:** P1 như trên (→ T18); P2 dòng CI lệch số iteration (→ D65, T19); P3 retarget rồi Run báo `run.busy` (→ T19); P3 Bruno không toán tử (→ T20). Tất cả RESOLVED. Còn P3: file dữ liệu 0 hàng thì CI ghi thừa `--iterations 1` (lệnh vẫn đúng); `switching` kẹt nếu sự kiện kết thúc không tới (đóng cửa sổ giải phóng slot).
- **convention:** P2 bản đồ kiến thức lệch (→ cập nhật 13 file `docs/knowledge/`). P3 còn mở: helper copy ở `engine/tests/assertions/support.rs`, vài file > 200 dòng (`RunResults.svelte`, `stores/run.ts`, `AssertionsTable.svelte`, test acceptance), CSS hàng KvTable lặp ở `AssertionsTable`.
- **tester gaps:** AC-21 UI không đo tập request (→ T21); AC-19 câu số ít chưa đo trong DOM (→ T21); AC-11 lọc test sai (→ D66). Flaky ngoài phase: `acceptance_m1 engine::ac15_g_fifty_changes_one_event` và `acceptance_m2 console::retention_*` hỏng 1 lần khi máy tải nặng, chạy lại riêng 3/3 PASS.

## Converge rounds

| Round | AC/finding FAIL vào | Task sinh ra | Kết quả |
|-------|---------------------|--------------|---------|
| 1 | AC-05 (P1 lộ cookie jar), AC-20 (D65), AC-21 (test không đo), P3 AC-18/AC-19/AC-09 | T18 `ff38bf6`, T19 `dd29bb3`, T20 `3f6d028`, T21 `ca67efd`; evidence `a61cf1d` | 32/32 PASS, re-review RESOLVED |

## Kết luận

Vòng 0: 29/32 AC PASS, 3 FAIL (AC-05, AC-20, AC-21) → converge round 1 → **32/32 AC PASS**, 0 NEEDS-CONFIRM. Phase done? **YES**

Quyết định tự chốt cần user review: D55-D66 (`M5C-CONTEXT.md` § Decisions).
M5C: PASS 32 · FAIL 0 · NEEDS-CONFIRM 0 → DONE (phase_gate --check verification)
