# M3-VERIFICATION — env-vars

> Nghiệm thu phase M3 bám AC. Nguồn chân lý: REQUIREMENTS.md (UC10, UC11, UC39, UC40, UC41) + M3-CONTEXT.md (không có đặc tả ngoài).
> Phase done ⇔ MỌI AC = PASS (NEEDS-CONFIRM → `ship.md` Step 2.6). Còn ≥1 FAIL → phase CHƯA done.
> Vòng 0 (2026-11-18): 3 reviewer (security/correctness/convention, chỉ đọc) + 4 tester (UI cây chính; core/chain/app ở worktree riêng, mutation từng AC) trên `b87c30f..106f9d1`; test bổ sung `a4ec360`, `0a3ac92`, `493075c`, `424cbc5`. Cross-model review: không có model khác (models.toml roles trống) — reviewer correctness kiêm soát "test có đo AC không". Báo cáo đầy đủ: `local://M3-review-{security,correctness,convention}.md`, `local://M3-test-{TestUIM3,TestCoreM3,TestChainCliM3,TestAppM3}.md`.

## UC/AC verdicts

| UC | AC | Nguồn | Verdict | Bằng chứng |
|----|----|-------|---------|------------|
| UC10 | AC-01 | REQUIREMENTS, AR-12, AR-20..24 | PASS | `sendrook-workspace` vars 14 + roundtrip_prop 1 passed; acceptance_m3 storage ok. mutation: `workspace/src/lib.rs:343` `max(VARS_FORMAT_VERSION)`→`max(2)` → FAIL ✓; `lib.rs:1122` bỏ ghi atomic → FAIL ✓ |
| UC10 | AC-02 | REQUIREMENTS, AR-31 | PASS | `sendrook-template` 27 passed; `vars_send` ac02_b/f; `ship_core::ac02_d_empty_value…`. mutation: `template/src/lib.rs:225` đảo prompt/overrides → FAIL ✓; `:222` `v.enabled`→`true` → FAIL ✓ |
| UC10 | AC-03 | REQUIREMENTS, AR-10, AR-23, AR-25 | PASS | Vòng 1 (T21 a367cc2): `env_config::unparsable_local_yaml_reads_as_no_active_env_for_send_preview_and_context` (FAIL trước sửa: `Workspace(Parse …local.yaml…)`); env_config 24, ipc 23 passed; mutation vòng 0 `config.rs` ×7 → FAIL ✓ |
| UC10 | AC-04 | REQUIREMENTS, AR-04, AR-122, AR-126, AR-127 | PASS | Vòng 1 (T23 9d7ec9f): env.test `AC-04.d a failed env_delete (vars.stale_revision \| vars.not_found) keeps the environment selected` (FAIL trước sửa: `aria-current 'false'`); env 43+; mutation vòng 0 `stores/env.ts:39/:56`, `env/sorted.ts:6` → FAIL ✓ |
| UC11 | AC-05 | REQUIREMENTS, AR-30, AR-86 | PASS | Vòng 1 T19 (11e8039): ngân sách mở rộng, fan-out 10^10 trả về (`expansion_budget_*`). Vòng 2 T27 (`single_value_over_the_byte_budget_is_inserted_verbatim`, `references_and_resolve_stop_at_the_same_point_near_the_byte_budget` — FAIL trước sửa). Vòng 3 T31 (ba473d2): `one_value_over_the_byte_budget_goes_in_whatever_its_position` ({{$uuid}} trước/sau body 2 MiB; FAIL trước sửa: `template.recursion` sai), `only_one_value_per_field_skips_the_byte_budget`; depth 10/11 + vòng giữ nguyên; mutation vòng 0 `MAX_DEPTH`, root check → FAIL ✓ |
| UC11 | AC-06 | REQUIREMENTS, AR-32, AR-120, AR-127 | PASS | `interpolate::ac06_a..d`, `ship_core::ac06_b_variable_context_ipc_json_carries_utf16_spans`; UI viewer 47 passed. mutation: `engine/src/vars.rs:388` bỏ đổi UTF-16 → FAIL ✓; `ResponseViewer.svelte:88` → FAIL ✓ |
| UC11 | AC-07 | REQUIREMENTS | PASS | `interpolate::ac07_a..c`, `ship_core::ac07_d_previews_stay_literal…` (bộ đếm 0→2→4→4). mutation: `send.rs:302` preview nhận nguồn động → FAIL ✓; `vars.rs:352` khoảng randomInt → FAIL ✓ |
| UC11 | AC-08 | AR-01..04, AR-30 | PASS | Vòng 1 (T24 18e4574): `ipc::ac_08_c_request_send_matches_execute_with_selected_env_and_prompt_answer` so nguyên `SentRequest` GUI vs `execute`; mutation `commands/request.rs:157` bỏ env chọn → FAIL ✓ (`assert_eq!(gui, cli)` ipc.rs:999); `layering` 4, `ship_core::ac08_c` |
| UC11 | AC-09 | REQUIREMENTS, AR-04, AR-60, AR-127 | PASS | Vòng 1 (T22 6aca231): tô theo `ctx.issues`, gợi ý `response("` từ `ctx.requests`, tokenizer TS = Rust 39/39 fixture (8 case FAIL trước sửa), overlay form/multipart theo chữ gõ, allowlist chỉ `translate`; 7 test mới FAIL trên code cũ; UI 992, acceptance 494. Vòng 2 T30: issue khớp token theo tên + vị trí (2 test mới FAIL trước sửa) |
| UC39 | AC-10 | REQUIREMENTS, AR-33 | PASS | `header_origin` 4, `headers` 11, `ship_core::ac10_c_tombstone…case…`. mutation: `headers.rs:41` `eq_ignore_ascii_case`→`==` → FAIL ✓; `Hop::follow` origin → auto → FAIL ✓ |
| UC39 | AC-11 | REQUIREMENTS, AR-04, AR-122, AR-127 | PASS | Vòng 1 (T23 9d7ec9f): `KvTable.svelte` `keepPrompt`; config.test `AC-11.a editing the variables as bulk text keeps each row prompt flag in item_config_set` (FAIL trước sửa); mutation vòng 0 `InheritedHeaders.svelte:38`, `sent/origin.ts:8` → FAIL ✓ |
| UC40 | AC-12 | REQUIREMENTS | PASS | `chain` 27 passed (ac12_a..g + `ac12_b_error_status_responses_are_chained_too`). mutation: `chain.rs:377`, `:243`, `:359` → FAIL ✓ |
| UC40 | AC-13 | REQUIREMENTS | PASS | `chain` ac13_a..k + 3 test mới (cancel, strict sau phụ thuộc, LRU); acceptance engine 91. mutation: `chain.rs:220/207/172/222/17/48`, `send.rs:92` → FAIL ✓ |
| UC41 | AC-14 | REQUIREMENTS | PASS | Vòng 1 T21 (a367cc2) + vòng 2 T28: `ac14_e_dotenv_stray_quote_skips_only_its_own_entry` (FAIL trước sửa: entry sau bị nuốt), `ac14_e_dotenv_parsed_as_one_file_substitution_multiline_and_skip`, `ac14_dotenv_not_utf8_warns_only_where_process_env_is_used`; `.env` đọc lại mỗi lần gửi, `.env` thắng env OS cho `{{process.env.K}}`; mutation vòng 0 `vars.rs:235` → FAIL ✓ |
| UC41 | AC-15 | REQUIREMENTS | PASS | Vòng 1 (T23 9d7ec9f + T23b 6e96057, T20 8049b7f): `ac15_e_cancelling_a_second_send_leaves_the_running_send_alone`, `each accepted send listens afresh…`, `ac17_c_console_masks_short_dotenv_and_prompt_values` (FAIL trước sửa); mutation vòng 0 → FAIL ✓. Vòng 2 T30: tab đóng/drop/reset khi đang gửi không sống lại (4 test mới FAIL trước sửa) |
| UC41 | AC-16 | REQUIREMENTS | PASS | Vòng 1 (T19 11e8039, T25 d4cee6c): `ac16_f_strict_malformed_response_fails_before_network` (FAIL trước sửa: exit 0, server nhận `/main`); `template_strict_reads_singular_for_one_warning`, `env_file_invalid_names_the_line_when_given`; vars_cli 27, acceptance cli 20 |
| UC41 | AC-17 | REQUIREMENTS | PASS | Vòng 1 T20 (8049b7f) + vòng 2 T29/T29b: lỗi `http.invalid_url`, `workspace.path_outside`, `http.read_file`, `http.dns`, `http.invalid_request` (tên header) mang request như đã viết (`Template::hide_values`); `ac17_a_*` ×5 (FAIL trước sửa), `ac17_c_console_masks_short_dotenv_and_prompt_values`; `http.connect`/`http.tls` sửa cùng cơ chế nhưng không có test tự động (IP literal / TLS cert sai tên); path literal giữ đường dẫn đã resolve (`path_outside::checked_files_are_read_by_their_resolved_path`) |
| ALL | AC-18 | AR-60, AR-61, AR-100, AR-102, AR-123 | PASS | `cargo fmt --check` ✓, clippy `-D warnings` ✓, `cargo test --workspace` 745 passed (gate cuối TZ7, `ba473d2`); contract 19, bindings 1, i18n_codes 5; UI check 0 lỗi, test 998, acceptance 494, deny ok. mutation: xoá `template-strict` vi → FAIL ✓; xoá `allow-env-select` → FAIL ✓ |

## Review findings (per dimension) — đã fix / còn lại

**security** — SEC-1 (P2, AC-05) bùng nổ mở rộng template; SEC-2 (P2, AC-17) lộ giá trị qua `http.invalid_url`/`workspace.path_outside`. Đã thoả: AR-86 sau nội suy, chống chèn template từ response, chu trình chain, giới hạn cache, `.env` không đụng env process, header CR/LF, capabilities, ghi YAML atomic.

**correctness** — C1 (P2, AC-11) prompt mất khi bulk edit; C2 (P2, AC-09) overlay không theo chữ gõ; C3 (P2, AC-16) `response(...)` sai không warning; C4 (P2, AC-09) tokenizer TS ≠ Rust; C5 (P2, AC-03/14) lỗi `local.yaml`/`.env` chặn mọi send; C6 (P3, AC-14) parse `.env`; C7 (P3, AC-15) huỷ prompt khi đang gửi; C8 (P3, AC-15/17) giá trị ngắn không che; C9 (P3, AC-04) xoá lỗi vẫn đổi lựa chọn; C10 (P3, AC-09.j) guard cho `inline-size` thừa. Hai câu hỏi từ go: `RUNTIME_EXCEPTIONS`+`TemplateOverlay` đúng AC-09.j (trừ C10); confirm xoá env theo mẫu `WorkspaceMenu` đúng và an toàn.

**convention** — C1 (P2, AR-60) UI tự khai `PromptField` thay type sinh; C2 (P2) = correctness C2/C4 phía UI; C3 (P2) = correctness C1; P3: C4 mã plan/phase trong comment production (17 chỗ), C5 `template-strict` thiếu số nhiều + vi gọi "lỗi", C6 vi lẫn "environment"/"môi trường", C7 nhãn field chưa dịch, C8 nối message bằng `'. '`, C9 `vars.env_file_invalid` bỏ `$line`, C10 comment cũ `layering.rs`, C11 `AGENTS.md` thiếu `crates/template`, C12 `model.md` sai về `gen`, C13 đọc `local.yaml` chặn trong async giữ khoá, C14 hai nguồn `active_env`, C15 `vars_context` gọi trùng, C16 `globals_set`/`vars_context` sai file `commands/env.rs`.

## NEEDS-CONFIRM

Không có.

## Converge rounds

- Vòng 0 (2026-11-18): 8 PASS · 10 FAIL (AC-03, 04, 05, 08, 09, 11, 14, 15, 16, 17). Mọi FAIL thuộc loại "code sai" hoặc "test không đo" (không AC sai/mơ hồ, không bị chặn) → task converge round 1 trong `M3-01-PLAN.md`.
- Vòng 1 (2026-11-18): T19–T26 + T23b (hồi quy từ T23: listener cũ bị tái dùng → `diff.test` ac09_f mất event; tách khỏi T25 theo review engine), commit `18e4574..560f2a6`; TZ5 xanh (cargo test 734, acceptance_m3 99, UI 992 + acceptance 494, clippy/fmt/deny). Re-review (`local://M3-review-round1.md`): mọi finding vòng 0 RESOLVED trừ C6/conv-C10 PARTIAL; mới N1 (P2, AC-05.i), N2 (P2, AC-14.e), N3–N7 (P3); R1 có từ trước (AC-17). Kết quả: 15 PASS · 3 FAIL (AC-05, 14, 17) → user duyệt converge round 2 T27–T30 + TZ6 (bỏ T31 layering).
- Vòng 2 (2026-11-18): T27–T30 + T29b (hồi quy từ T29: `read_file` che cả path literal → test `path_outside` FAIL ở gate; sửa chỉ che path có template). Re-review (`local://M3-review-round2.md`): N2–N7, R1 RESOLVED; N1 PARTIAL → N8 (P2, AC-05.i: giá trị lớn chỉ qua khi đứng đầu field), N9 (P3). Kết quả 17 PASS · 1 FAIL (AC-05) → user duyệt round 3.
- Vòng 3 (2026-11-18): T31 (N8 + N9). Gate cuối TZ7 trên master `ba473d2`: fmt ✓, clippy `-D warnings` ✓, `cargo test --workspace` 745 passed 0 failed, acceptance_m3 99, UI check 0 lỗi, UI test 998, UI acceptance 494, `cargo deny` licenses/bans ok. Commit converge `18e4574..ba473d2`.
- Còn mở (P3, không gắn AC, ghi để theo dõi): engine dọn C13–C16 (user bỏ ở vòng 1); layering per-package conv-C10 (user bỏ ở vòng 2); che giá trị ngắn có thể che nhầm header trùng giá trị trong console (fail-safe, chấp nhận); `${A}` trong `.env` env OS thắng (hành vi dotenvy, đã ghi `engine.md`); 2 giá trị > 1 MiB trong 1 field → giá trị thứ hai giữ literal + 1 warning (chặn lặp giá trị lớn); value copy trước khi kiểm cỡ (chi phí thời gian với nhiều body lớn); đóng tab giữa lúc gửi không giải phóng response trong engine.

## Kết luận

18/18 AC PASS. Phase done? YES.
