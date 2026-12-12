# M5B-VERIFICATION — runner-cli

> Nghiệm thu phase M5B bám AC. Nguồn chân lý: REQUIREMENTS.md (UC20, UC21, UC48, UC49) + M5B-CONTEXT.md (AC-01..AC-22, `### Mệnh đề`). Không có đặc tả ngoài.
> Vòng 0 (2026-12-13, HEAD `12379ae`): 3 reviewer (security, correctness, convention; chỉ đọc code) + 3 tester (worktree riêng, chạy "Cách verify" + mutation mỗi AC) + gate AC-22. Cross-model review: không có (tool `task` không nhận `model`, `models.toml` không có model khác nhà cung cấp).

## UC/AC verdicts

| UC | AC | Nguồn | Verdict | Bằng chứng (output/SQL/file:line) |
|----|----|-------|---------|-----------------------------------|
| UC20, UC49 | AC-01 | ROADMAP, AR-10, AR-60, AR-110 | PASS | `model_serde` ok 18 (19 với `--features specta`, có `ac01_g`); mutation: `crates/model/src/run.rs:159` `tag="kind"`→`"type"` → FAIL ✓ |
| UC20 | AC-02 | REQUIREMENTS, AR-10, AR-30 | PASS | `runner targets::` ok 9; mutation: `engine/src/run.rs:418` bỏ `ancestors.contains` → 5 FAIL ✓ |
| UC20 | AC-03 | REQUIREMENTS, AR-31 | PASS | `runner iterations::` ok 11; mutation: `run.rs:219` `min(n-1)`→`% n` → FAIL ✓ |
| UC20 | AC-04 | REQUIREMENTS, AR-71 | PASS | `runner run_data::` ok 18; mutation: `run_data.rs:63` header rỗng → FAIL ✓, `:96` line+1 → FAIL ✓ (strip BOM `:58` sống sót vì `csv-core` tự bỏ BOM — dòng thừa) |
| UC20 | AC-05 | REQUIREMENTS, AR-71 | PASS | `runner run_data::` ok 18; mutation: `run_data.rs:117` chuỗi → JSON quoted → 2 FAIL ✓ |
| UC20 | AC-06 | REQUIREMENTS, AR-31, AR-51 | PASS | `pm_api` ok 22, `data_scope::` ok 6; mutation: `template/src/lib.rs:233` đảo overrides/data → FAIL ✓ |
| UC20 | AC-07 | REQUIREMENTS, AR-31, AR-51 | PASS | `iterations::` ok 11, `run_cli` ok 27; mutation: `vars.rs:307` tắt overlay → FAIL ✓; `scripts.rs:335` đảo in-memory → `ac07_e` FAIL ✓ |
| UC20, UC21 | AC-08 | REQUIREMENTS, AR-30, AR-62, AR-120 | PASS | `runner errors::` ok 8, acc `m5b::errors::` ok 8; mutation: `run.rs:125` bỏ `PromptRequired` khỏi `stops_run` → FAIL ✓ |
| UC20 | AC-09 | REQUIREMENTS, AR-34 | PASS | `runner flow::` ok 9 (×3, không flaky); mutation: `run.rs:230` bỏ delay → FAIL ✓, `:233` sleep không huỷ được → FAIL ✓ |
| UC20, UC21 | AC-10 | REQUIREMENTS | PASS | `flow::` ok 9; mutation: `run.rs:280` bỏ bail → FAIL ✓ |
| UC20 | AC-11 | REQUIREMENTS, AR-34 | PASS | `flow::` ok 9; mutation: `run.rs:318` token không con → FAIL ✓ |
| UC20 | AC-12 | ROADMAP, AR-52 | PASS | `runner events::` ok 4, acc ok 5; mutation: `run.rs:291` bỏ `IterationDone` → FAIL ✓ |
| UC20 | AC-13 | REQUIREMENTS, AR-85 | PASS | `safety::` ok 10; mutation: `run.rs:318` tab `Some` → history ghi → FAIL ✓ |
| UC20, UC21 | AC-14 | REQUIREMENTS, AR-33, AR-83 | PASS | Converge 1 (T14 `f02f5b2`): `runner safety::` 15/15; mutation: header response thô (`run.rs` `response_headers`) → FAIL ✓, bỏ che arg trong `scrub_diagnostic` → FAIL ✓, item lỗi dùng `node.url` thô → FAIL ✓ (`ac14_secret_echoed_in_a_response_header_is_masked`, `ac14_item_without_response_hides_url_credentials`); vòng 0 `run.rs:359` → FAIL ✓ |
| UC48, UC21 | AC-15 | REQUIREMENTS, AR-82 | PASS | engine `safety::ac15_*`, cli `run::ac15_e/f`, `send_scripts ac_15_g_*`; mutation: `cli/src/run.rs` Skip→Run → FAIL ✓, `engine/src/run.rs:471` tắt gate Ask → FAIL ✓; e2e: `settings.json` không đổi |
| UC21 | AC-16 | REQUIREMENTS, AR-03, AR-30 | PASS | `run_cli` ok 27, acc cli ok 39; mutation: `print_item` bỏ dòng test → FAIL ✓ |
| UC21 | AC-17 | REQUIREMENTS, ROADMAP | PASS | `exit::ac17_a…f`, `ac_17_g`; mutation đảo thứ tự error/fail → FAIL ✓; e2e exit 0/1/2/130 |
| UC21 | AC-18 | REQUIREMENTS, AR-122 | PASS | `report_junit::` ok 7; mutation total bỏ error → FAIL ✓, bỏ `&apos;` → FAIL ✓; e2e `xmllint --noout` OK |
| UC21, UC49 | AC-19 | REQUIREMENTS, ROADMAP, AR-110, AR-120 | PASS | `report_json::` ok 4, `reports::` ok; mutation `write_reports`/`default_report_path` → FAIL ✓; e2e `schema = sendrook.run/1` |
| UC49 | AC-20 | REQUIREMENTS, AR-33, AR-62, AR-110, AR-120 | PASS | Converge 1 (T13 `d7611f7`, T12 `0c4aa4a`): `report_send::` 11/11, `send_scripts` 25/25; mutation: bỏ che lại log/test trong `send_json` → FAIL ✓ (`ac20_i_response_cookie_is_masked_in_logs_and_tests_of_the_script`), `send_failed` không in JSON → 3 FAIL ✓ (`send_json_unknown_env_is_one_error_document`, `…missing_request_file…`, `…unreadable_cookie_jar…`); D40 |
| UC20, UC21, UC48, UC49 | AC-21 | REQUIREMENTS, AR-120..AR-123 | PASS | `i18n_codes` ok 17, `sendrook-i18n` ok, `no_hardcoded` ok 7, `lang` ok 2; mutation bỏ key vi → parity FAIL ✓, bỏ mã khỏi `ERROR_CODES` → FAIL ✓ |
| UC20, UC21, UC48, UC49 | AC-22 | REQUIREMENTS, AR-01, AR-03, AR-70, AR-71, AR-112 | PASS | TZ verify chain xanh; fmt, clippy `-D warnings`, `cargo test --workspace --all-features` 3505 passed, `cargo deny check` ok, `$TMPDIR` 1→1, `bindings.ts` không đổi, `pnpm check` 0 lỗi; UI test 2078 + acceptance 1040 + build PASS |

## NEEDS-CONFIRM (đóng phase có điều kiện)

| AC | Chặn bởi gì | Ai xác nhận | Khi nào / ở đâu | Theo dõi tại |
|----|-------------|-------------|-----------------|--------------|
| — | — | — | — | — |

## Review findings (per dimension)

- **security:** P2 `send_json` lộ header nhạy cảm qua tests/log (→ T13); P3 URL item lỗi không che (→ T14), gate `Ask` bỏ sót script của dependency (→ T14), cột data trùng tên secret vẫn đọc store (→ T14), JUnit để lọt U+FFFE/U+FFFF (→ T13).
- **correctness:** P2 `send --format json` không in JSON khi lỗi setup (→ T12); P3 huỷ trong pha post-response của request cuối bị mất (→ T14), lỗi dữ liệu mất cột (→ T15), `println!` panic khi stdout đóng (→ T12); hoãn: `IterationDone` khi run dừng giữa iteration + runner gửi bản nháp (D1) → M5C. Test yếu AC-05.d, AC-02 trim (→ T15).
- **convention:** P2 binary `runner` chép lại fixture thay vì dùng `#[path]` (→ T16); P3 `cli-io` nói "response" khi ghi report lỗi (→ T12), `requests_under` `pub(crate)` thừa + doc `discard` cũ (→ T14), mã lỗi prose tiếng Anh trong arg `message` (chấp nhận theo hợp đồng), CLI tính lại số iteration (chấp nhận), hai chỗ che secret trùng (defence-in-depth, chấp nhận); bản đồ `docs/knowledge` cũ (→ ship Step 3). UI `49fe68e`: `aria-activedescendant` trên `<button>` `SectionTabs.svelte:202` (P3, đã có trong STATE Blockers từ M4R).
- **tester gaps:** AC-01.g chỉ chạy với `--features specta` (TZ có chạy); AC-14 row (→ T14); AC-08 row `secret.locked` (→ T14); AC-06 row data vs `--var` trong script (→ T14).

## Converge rounds

| Round | AC/finding FAIL vào | Task sinh ra | Kết quả |
|-------|---------------------|--------------|---------|
| 1 | AC-20 (code sai), AC-14 (test không đo), finding P2/P3 ở trên | T12 `0c4aa4a`, T13 `d7611f7`, T14 `f02f5b2`, T15 `f602f20`, T16 (refactor fixture); T17 gộp vào T12 | AC-14, AC-20 PASS; re-review security + correctness: mọi finding RESOLVED, không P1/P2 mới; nghiệm thu lại 22/22 AC + gate (fmt, clippy, 3527 test, i18n, deny, acceptance m5b engine 93 · cli 39 · script 1) + 6 mutation FAIL ✓ |

## Kết luận

Vòng 0: 20/22 AC PASS, 2 FAIL (AC-14, AC-20) → converge round 1 → **22/22 AC PASS**, 0 NEEDS-CONFIRM. Phase done? **YES**

Còn mở (P3, không chặn, ghi ở STATE): hoãn M5C — `IterationDone` khi run dừng giữa iteration + iteration rỗng khi huỷ trong delay, runner gửi bản nháp phiên (D1/D40); mutation đảo data/`--var` phía script sống sót vì `prelude.js` `resolve()` đọc hàng data trước (hành vi đã có test); `ac14_item_without_response_hides_url_credentials` là test duy nhất gánh cả che arg lỗi và URL item lỗi; `aria-activedescendant` trên `<button>` `SectionTabs.svelte`.
M5B: PASS 22 · FAIL 0 · NEEDS-CONFIRM 0 → DONE (phase_gate --check verification)
