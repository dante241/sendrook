# M12A-VERIFICATION — ai-assistant

> Nghiệm thu bám AC. Nguồn chân lý: REQUIREMENTS.md (UC57) + M12A-CONTEXT.md (AC-01…AC-35, mệnh đề, Hợp đồng chung, Luật trích AR-xx, D1–D50, 8 NEEDS-CONFIRM dự kiến) + USER-REVIEW.md mục "M12 (plan)". Không có đặc tả ngoài.
> Môi trường: `CARGO_TARGET_DIR=$PWD/target CARGO_BUILD_BUILD_DIR=$PWD/target/build-dir`. Ký hiệu lệnh: `ML` = `cargo test -p sendrook-model --lib ai::`; `EL` = `cargo test -p sendrook-engine --features acceptance --lib ai::`; `RT` = `cargo test -p sendrook-engine --features acceptance --test runner ai_<mod>::`; `EA` = `cargo test -p sendrook-engine --features acceptance --test acceptance_m5a m12a::`; `IC` = `cargo test -p sendrook-engine --test i18n_codes m12a::`; `SC` = `cargo test -p sendrook-script --lib check::`; `AI` = `cargo test -p sendrook-app --features acceptance --test run_ipc ai_ipc`; `AA` = `cargo test -p sendrook-app --features acceptance --test acceptance_m5a m12a::`; `UA` = `pnpm -C app/ui exec vitest run --config vitest.acceptance.config.ts tests/acceptance/m12a/<file>`; `UU` = `pnpm -C app/ui exec vitest run <path>`.
> Lưu ý: runner `ai_*` và acceptance cần `--features acceptance` (hoặc `fixture`); thiếu feature thì filter khớp 0 test và vẫn in `ok`.
> Ma trận test + mutation chạy ở HEAD `3fc96452` (ShipTestEngine12A: 122 mutation, 106 KILLED, 16 sống; ShipTestUI12A: 26 mutation, 26 KILLED). Converge vòng 1 (T16 `3cd6d5ed`, T17 `99da4a20`, T18 `00fbc468`, T19 `cc4a041e`) thêm test giết các mutation sống; nghiệm thu lại ở HEAD `00fbc468` (2026-12-16): `RT ai_` 102, `EA` 92, `EL` 56, `SC` 9, `ML` 15, `AI` 6, `IC` 6 (đều 0 fail); `UA m12a` 86/86, `UU` assistant/settings/stores/styles/i18n/dev/layout 1006 pass (1 skip), fidelity + responsive như AC-29/AC-30.

## UC/AC verdicts

| UC | AC | Nguồn | Verdict | Bằng chứng (output/SQL/file:line) |
|----|----|-------|---------|-----------------------------------|
| UC57 | AC-01 | AR-12, AR-13, AR-60, AR-80 | PASS | `ML` 14/14 + `RT ai_keys`; mutation `model/src/ai.rs:11` idle 60→61 → KILLED (ac01_b); `ai.rs:22` rename `openai`→`open_ai` → KILLED (ac01_a); `model/src/user.rs:71` bỏ `skip_serializing_if` → KILLED (ac01_b); `ai.rs:83` `extra` flatten→skip → KILLED (ac01_e) |
| UC57 | AC-02 | AR-62, AR-120, AR-121, AR-122, AR-123 | PASS | `IC` 6/6 + `EA`; mutation `engine/src/error.rs:1244` mã `ai.model_not_found`→`model_notfound` → KILLED; `error.rs:1345` arg `model`→`name` → KILLED; `error.rs:1013` bỏ `ai.reply_truncated` khỏi bảng → KILLED (ac02_a) |
| UC57 | AC-03 | AR-131 | PASS | `RT ai_send` + `EL`; 8/8 mutation KILLED: `engine/src/ai.rs:153` provider mặc định → KILLED (ac03_a); `ai.rs:84` model rỗng → KILLED (ac03_b); `ai.rs:100/109/111/127` kiểm base/scheme/loopback → KILLED (ac03_c, ac33_e); `ai/wire.rs:148` header dành riêng → KILLED (ac03_e); T17 `ac03_e_custom_header_value_with_a_line_break_is_invalid` (CR/LF) |
| UC57 | AC-04 | AR-80, AR-72 | PASS | `RT ai_keys` + `RT ai_send`; mutation `engine/src/secrets.rs:373` khoá `sendrook/app/ai/`→`ai-` → KILLED (ac01_c); `secrets.rs:498` + `ai.rs:302` key rỗng → KILLED (ac04_d ×2); T17 `ac04_a_secret_reveal_refuses_the_ai_key`; UI `AssistantSettings.svelte` saveKey → `settings_set` → KILLED (ac27_d) |
| UC57 | AC-05 | AR-131, AR-40 | PASS | `EL wire::` + `RT ai_send`; 10/10 mutation KILLED (`wire.rs:115/122/126/131` vị trí key + header theo kind, `ai.rs:167` mask key preview, `ai.rs:228` body ≠ preview, `wire.rs:36/40/73/109`); T17 `ac05_e_preview_headers_are_every_header_sent_in_wire_order` (preview liệt kê cả header transport) |
| UC57 | AC-06 | AR-131 | PASS | `EL wire::`; 4/4 mutation KILLED: `wire.rs:52` path OpenAI, `wire.rs:37` base mặc định, `wire.rs:187` `[DONE]`, `wire.rs:82` system message (ac06_a/c/d) |
| UC57 | AC-07 | AR-131 | PASS | `EL wire::` + `RT ai_send`; 5/6 mutation KILLED ở `3fc96452` (`wire.rs:107/295/296/38/225`); mutation sống `ai.rs:488` bỏ `splitter.finish()` → T17 `ac07_a_ollama_last_line_without_newline_is_decoded_at_the_end` |
| UC57 | AC-08 | AR-131 | PASS | `RT ai_send`; 7/7 mutation KILLED: `ai.rs:278` one-shot (ac08_c), `ai.rs:281` TTL + target, `ai.rs:372/374` model/headers/scheme đổi (ac08_d ×2), `ai.rs:193` tối đa 16 (ac08_e), `ai.rs:181` bytes (ac08_a_b) |
| UC57 | AC-09 | AR-131, AR-83 | PASS | `RT ai_context` + `EL context::`; KILLED: `ai/context.rs:35` bỏ `mask_template` (ac09_a), `context.rs:63` đếm mask (ac09_c), `context.rs:74` (ac09_f). 5 lớp che sống ở `3fc96452` (`context.rs:62` mask_leaks, `:169` scrub_bytes, `:172` mask_json, `:42` header thô, `:105`) → T17 thêm `ac09_a_secrets_of_server_l_are_masked_in_head_and_body`, `ac09_a_plugin_auth_field_values_are_masked_and_references_kept`, `ac09_f_mask_leaks_masks_a_whole_pem_private_key`, `…_an_escaped_pem_in_json_and_a_cut_one`, `…_a_private_key_field_of_any_shape` (security P1-2, P2-1) |
| UC57 | AC-10 | AR-131 | PASS | `RT ai_context`; mutation `context.rs:162` binary → KILLED; `context.rs:175` cắt → KILLED; `context.rs:43` `include_body` → KILLED (ac10_a); `ai.rs:35` `AI_BODY_LIMIT` 32_768→32_769 sống ở `3fc96452` → T17 ghim literal `assert_eq!(AI_BODY_LIMIT, 32_768)` (`runner/ai_context.rs`); `context.rs:176` `truncate(×2)` tương đương (vòng while cắt lại) |
| UC57 | AC-11 | AR-131, AR-83 | PASS | `RT ai_context`; mutation `context.rs:52` + `:56` `include_error` → KILLED (ac11_c ×2); `context.rs:196` lọc test pass → KILLED; `context.rs:204` bỏ `mask_test` sống ở `3fc96452` → T17 `ac11_b_a_failed_test_holding_a_secret_is_masked`. Một mutation ở mục `Failed tests:` còn lại tương đương (lý do ghi ở T17) |
| UC57 | AC-12 | AR-131, AR-40, AR-34 | PASS | `RT ai_send::rules` + `RT ai_models`; mutation `ai.rs:391` follow_redirects → KILLED (ac34_e, ac33_e); `ai.rs:393` verify_tls → KILLED (ac12_b); `ai.rs:319` proxy Direct loopback → KILLED (ac12_a); `ai.rs:536` 2xx → KILLED (ac12_c); `ai.rs:317` `cookies = None` tương đương (send_options không gắn jar) |
| UC57 | AC-13 | AR-62, AR-120 | PASS | `EL wire::` + `RT ai_send`; 8/8 mutation KILLED: `wire.rs:242/243` mã theo status, `wire.rs:247` retry_after, `wire.rs:257` che key trong lỗi provider (ac13_b), `wire.rs:260` cắt 512 ký tự, `wire.rs:196` event `error`, `ai.rs:668` |
| UC57 | AC-14 | AR-34 | PASS | `RT ai_send::rules`; 10/10 mutation KILLED: head (`ai.rs:390`), idle (`ai.rs:641`, `:239`, `:659`), total (`ai.rs:640`), cancel (`ai.rs:639`, `:655`), cắt reply (`ai.rs:594`), khoảng 1–3600 (`settings.rs:302` ×2) |
| UC57 | AC-15 | AR-04 | PASS | `EL output::`; mutation `ai/output.rs:30` + `:31` tối đa 5 artifact → KILLED (ac15_c); `output.rs:122` tên fence → KILLED (ac15_b); `output.rs:50` text cuối → KILLED (ac15_a); `output.rs:111` (đoạn chỉ khoảng trắng) ngoài mệnh đề |
| UC57 | AC-16 | AR-131, AR-04 | PASS | `RT ai_artifacts` + `EL output::`; 5/5 mutation KILLED: `ai.rs:332` không HTTP (ac16_e), `ai.rs:338` id mới + `ai.rs:349` dirty (ac16_b_c), `output.rs:129/130` curl (ac16_a) |
| UC57 | AC-17 | AR-131 | PASS | `RT ai_artifacts` + `EL output::`; KILLED: `output.rs:136/154/155/161` (ac17_d), `artifacts.rs:30/47` dry run (ac17_a), `output.rs:135`; sống ở `3fc96452` → T17: `artifacts.rs:68` bỏ `mask_test` → `ac17_a_a_dry_run_result_holding_a_secret_is_masked`; hàng có problem → `ac17_d_rows_with_a_problem_are_not_dry_run`; hàng tắt/`response_time` → `ac17_a_disabled_and_response_time_rows_are_not_evaluated_in_place` + `ML ac17_a_results_keep_a_null_for_a_row_not_evaluated_and_read_old_results` (kết quả 1:1 `Option`). Một mutation `artifacts.rs:27` còn lại tương đương (lý do ghi ở T17) |
| UC57 | AC-18 | AR-82, AR-71 | PASS | `SC` + `EL output::`; mutation `script/src/check.rs:18` giới hạn → KILLED; `check.rs:39` lỗi → KILLED; `output.rs:167/170/171` → KILLED (ac18_c/d); T17 check chỉ biên dịch, không chạy: `ac18_b_code_escaping_the_function_body_is_not_run`, `ac18_b_endless_loop_escaping_the_function_body_is_not_run` (security P1-1); `check.rs:13` HEADER_LINES → `ac18_a_error_on_a_later_line_reports_that_line` |
| UC57 | AC-19 | AR-131 | PASS | `EL wire::` + `RT ai_context`; 5/5 mutation KILLED: `ai/prompt.rs:15/20/25` system prompt + locale + câu hỏi (ac19_b/c), `ai.rs:155` câu hỏi rỗng (ac19_d), `wire.rs:74` |
| UC57 | AC-20 | AR-72 | PASS | `RT ai_send::rules`; mutation `ai.rs:256` thêm `body`/`key` vào log → KILLED ×2 (ac20_b_the_log_has_no_secret_question_body_or_reply); log chỉ ở `ai.rs:253` (security review) |
| UC57 | AC-21 | AR-03, AR-60, AR-61, AR-62, AR-84 | PASS | `AI` + `AA` + `pnpm -C app/ui test` (bindings/contract); mutation `app/src-tauri/src/commands/ai.rs:30` slot busy → KILLED (ac21_d); `:105` emit mọi cửa sổ → KILLED (ac21_c); `:58` cancel → KILLED (ac21_d); `:93` bỏ `ai_streams.end` sống ở `3fc96452` → T16 `ac21_d_a_finished_send_frees_the_window_for_the_next`; T16 `ac35_b_settings_window_works_on_the_main_workspace` (correctness P0-1) |
| UC57 | AC-22 | AR-84, M4R D67 | PASS | `UA entry.test.ts` 13/13; mutation `viewer/ResponseViewer.svelte:68` `>= 400`→`>= 500` → KILLED (ac22_d_status_400); test fail → false → KILLED (ac22_d_failed_test); `AssistantPanel.svelte:125` `include_error` false → KILLED (ac22_d ×4); `App.svelte:1193` `{#if true}` (luôn mount) → KILLED (ac22_c_…_unmounts); `shortcuts.ts:50` bỏ shift → KILLED (ac22_c) |
| UC57 | AC-23 | AR-131 | PASS | `UA panel.test.ts` 9/9; mutation `AssistantPanel.svelte:66` `needsKey` luôn true → KILLED (ac23_c_ollama); `:89` `ready` bỏ keySaved → KILLED (ac23_c_anthropic); `window_open_settings` section `general` → KILLED (ac23_a_setup) |
| UC57 | AC-24 | AR-131, AR-83 | PASS | `UA review.test.ts` 8/8; mutation `AssistantPanel.svelte:286` Review bật khi câu hỏi rỗng → KILLED (ac24_e); `:124` `include_body: true` → KILLED (ac24_a); `stores/assistant.ts` cancelReview no-op → KILLED (ac24_d) |
| UC57 | AC-25 | AR-131 | PASS | `UA stream.test.ts` 8/8 + `UU src/lib/stores/assistant.test.ts` 5/5; mutation listener đăng ký sau `ai_send` → KILLED (ac25_a + 4); `AssistantPanel.svelte:148` teardown không `stop()` → KILLED (ac25_e); delta không nối → KILLED (ac25_b); T18 (correctness P1-1, P3-2): bỏ grace chờ event cuối → KILLED (2 test store), bỏ kiểm Stop trước `ai_send` → KILLED, bỏ nhánh `failed` khi không có event → KILLED |
| UC57 | AC-26 | AR-131, AR-04 | PASS | `UA artifacts.test.ts` 8/8 + `UU ArtifactCard.test.ts`; mutation `ArtifactCard.svelte:47` Add bỏ hàng cũ → KILLED (ac26_a); `:19` `usable` luôn true → KILLED (ac26_e ×2); `:54` post_response ghi đè → KILLED (ac26_d); T18 cột verdict vừa chữ vi "Không đạt" + hiện hàng "không đánh giá" (fixture `assistant-checks`) |
| UC57 | AC-27 | AR-80, AR-131 | PASS | `UA settings.test.ts` 19/19; mutation saveKey → `settings_set({api_key})` → KILLED (ac27_d_key_goes_to_secret_set_not_settings); bỏ RESERVED_HEADERS → KILLED (ac27_c_credential_header); T16 Settings window dùng engine của workspace main (`AI ac35_b`) |
| UC57 | AC-28 | AR-121, AR-122, AR-123, AR-126 | PASS | `UA i18n.test.ts` 11/11 + `UU src/lib/i18n` + `IC`; mutation `locales/vi/assistant.ftl` title = en → KILLED (ac28_a_vi_differs); thêm `—` vào `locales/en/assistant.ftl` → KILLED (ac28_a, ac28_b_no_em_dash); review convention: en/vi cùng khoá, không `—`, closer thụt lề |
| UC57 | AC-29 | AR-126, M4R D45, M4R D45a, M4R D45c, M4R D46, M4R D62, M4R D64, M4R D67 | PASS | `python3 tools/fidelity/compare.py --evidence …/evidence/fidelity --screens assistant,settings` ở `00fbc468`: assistant-light 99.17 %/0.959, assistant-dark 98.95 %/0.956 (1 WARN vùng preview 0.939/0.933: disclosure Request details, AC-24.f), settings-light 98.95/0.977, settings-dark 99.07/0.980; REPORT.md không đổi khi chạy lại, src hash khớp; hồi quy main, main-vi, main-dark, palette ×2, auth-types, extensions ×2, git ×2, loadtest ×2, apidesign ×2, welcome ×2 PASS; 0 mask `"phase": "M12"` (trước 25), 26 `D67` (25 đổi + 1 có sẵn); mask hàng `settings-section-assistant` "Assistant section has no mockup, D39" ở light + dark; `compare.py --self-test` xanh. Hồi quy do T18 (`tests/acceptance/m4r/fixture.test.ts` `ac28_a_screen_table` thiếu màn `assistant-checks`) đã sửa: thêm hàng `['assistant-checks', 'assistant-artifact']` vào `SCREENS` → file 209/209 xanh. 29.d [manual] ở checklist (không chặn) |
| UC57 | AC-30 | AR-126 | PASS | `node tools/fidelity/responsive.js --check --evidence …/evidence/responsive` → `PASS (committed report, current source)`; 18 hàng assistant/assistant-off/settings-assistant (+ `-vi`) × 3 kích thước, 0 finding; T18 thêm `assistant-checks` (+ `-vi`, chữ "Không đạt") |
| UC57 | AC-31 | REQUIREMENTS | NEEDS-CONFIRM | Phần code PASS: 31.a `EA m12a::demo` + `RT ai_artifacts::ac31_a` (mutation `output.rs:130`, `artifacts.rs:30` → KILLED gián tiếp). Còn 31.b [manual]: provider thật + key thật |
| UC57 | AC-32 | AR-05, AR-01 | PASS | GATE `no-new-crates`, `lock-unchanged`, `npm-unchanged`, `no-new-test-binaries`, `no-test-targets` xanh (ShipTestEngine12A); review convention: không crate/dep mới, `Cargo.lock`/`package.json`/`pnpm-lock.yaml` không đổi, `tracing` chuyển từ dev-dep sang dep workspace |
| UC57 | AC-33 | AR-131, AR-120 | PASS | `RT ai_models` + `EA`; KILLED gián tiếp: `wire.rs:126` (ac33_b), `ai.rs:391` + `ai.rs:256` (ac33_e), `ai.rs:111/127` http không loopback (ac33_e); UI `UA settings-models.test.ts` ac35_b/c |
| UC57 | AC-34 | AR-131 | PASS | `RT ai_models` (Test connection); KILLED gián tiếp: `wire.rs:73` (ac34_a_b), `ai.rs:391` follow_redirects (ac34_e); UI mutation test-ok model rỗng → KILLED (ac35_d) |
| UC57 | AC-35 | AR-131, AR-126 | PASS | `UA settings-models.test.ts` 10/10; mutation moveUp không đổi chỗ → KILLED (ac35_a); `$effect` tự gọi `ai_models` → KILLED (ac35_f, ac35_b); `settings-assistant-test-ok` mất model → KILLED (ac35_d); T16 `AI ac35_b_settings_window_works_on_the_main_workspace` |

## Review findings (per dimension) — đã fix / còn lại

| Dimension | Finding | Trạng thái |
|-----------|---------|------------|
| security | P1-1 `script/src/check.rs:27` `Function(code)` chạy code (reply treo worker) | đã fix T17: chỉ biên dịch, không chạy (`SC ac18_b ×2`) |
| security | P1-2 `ai/context.rs:62` `mask_leaks` che dòng BEGIN của PEM | đã fix T17: che cả khối PEM + trường `private_key` (`EL ac09_f ×3`) |
| security | P2-1 `context.rs:107` field plugin auth không che | đã fix T17 (`RT ac09_a_plugin_auth_field_values_are_masked_and_references_kept`) |
| security | P3-1 preview thiếu header transport | đã fix T17 (`RT ac05_e_preview_headers_are_every_header_sent_in_wire_order`) |
| security | P3-2 giá trị custom header có CR/LF | đã fix T17 (`EL ac03_e_custom_header_value_with_a_line_break_is_invalid`) |
| security | P3-3 `secret_reveal` trả key AI | đã fix T17 (`RT ac04_a_secret_reveal_refuses_the_ai_key`); còn lại P3 chấp nhận: lỗi trả về dùng mã `secret.not_secret` có sẵn, không thêm mã riêng |
| correctness | P0-1 cửa sổ Settings dùng engine không workspace | đã fix T16 (`windows.rs`, `commands/ai.rs`, `commands/secret.rs`; `AI ac35_b`) |
| correctness | P1-1 event `done` cuối có thể mất khi `ai_send` trả trước | đã fix T18 (`stores/assistant.ts` giữ listener + grace; `UU assistant.test.ts`) |
| correctness | P2-1 hàng `enabled:false` lệch pill dry run | đã fix T17 (kết quả 1:1 `Option`) |
| correctness | P2-2 dry run `response_time` trên 0 ms | đã fix T17 (hàng `response_time` không đánh giá) |
| correctness | P3-1 panel không hiện `ai.reply_truncated` | đã fix T18 |
| correctness | P3-2 Stop/đóng trước khi giữ slot | đã fix T18 |
| convention | P2-1 chữ vi "Không đạt" bị cắt ở cột verdict | đã fix T18 (+ fixture `assistant-checks` trong responsive) |
| convention | P2-2 model.md thiếu `SecretScope::Ai` + kiểu `ai.rs` | đã fix T19 |
| convention | P3-1 bản đồ fixture thiếu `fixture::ai`/`trace` | đã fix T19 (engine.md, tests.md) |
| convention | P3-2 i18n.md/INDEX.md chưa nhắc Assistant | đã fix T19 |
| convention | P3-3 `wire.rs` reason trích hợp đồng | đã fix T17 (`wire.rs:284` reason mô tả hành vi) |
| convention | P3-4 thiếu ghim contrast cặp mới | đã fix T18 (`contrast.test.ts`) |
| test engine | P1 AC-09/11/17/21 mutation sống; P2 AC-07/10/17/18 | đã fix T16/T17 (test liệt kê ở AC tương ứng); còn 2 mutation tương đương (`Failed tests:`, `artifacts.rs:27`), lý do ghi ở T17 |
| test engine | Keychain thật bị test chạm (`sendrook/app/ai/openai` ghi rồi xoá, USER-REVIEW M12A ship) | để lại: hoãn sang M12R (inject store ở composition root) |
| test UI | P2 suite acceptance đầy đủ timeout khi máy tải nặng (`m9a/i18n.test.ts:196`, `m2/a11y.test.ts`) | để lại: không phải code M12A, chạy riêng xanh |
| test UI | Hồi quy T18 `m4r/fixture.test.ts` `ac28_a_screen_table` | đã fix (hàng `assistant-checks` trong `SCREENS`, 209/209) |

## NEEDS-CONFIRM (đóng phase có điều kiện)

| AC | Chặn bởi gì | Ai xác nhận | Khi nào / ở đâu | Bằng chứng đã có |
|----|-------------|-------------|-----------------|------------------|
| AC-31 | 31.b [manual]: cần provider thật (gateway / Anthropic / OpenAI / Ollama) với key thật | user | app thật `pnpm -C app tauri dev` ở HEAD, theo checklist dưới | 31.a `EA m12a::demo` + `RT ai_artifacts::ac31_a` xanh với provider giả |

### Checklist kiểm tay (một lần cho cả danh sách)

| # | Mệnh đề | Thao tác | Kết quả mong đợi |
|---|---------|----------|------------------|
| 1 | AC-31.b (Anthropic) | Settings › Assistant: Anthropic, dán key, thêm model (vd `claude-sonnet-4-5`), Test connection; mở panel (⌘⇧A), hỏi "GET uuid with Accept json" → Review → Send | "Connected (…)"; preview "What will be sent to Claude" khớp; reply stream; thẻ request → Open as Draft mở tab mới, chưa gửi |
| 2 | AC-31.b (tiếp) | Gửi tay draft, hỏi "Write assertions for this response", tick Include response body → Review → Send → Add to Request → gửi lại | thẻ assertions có hàng Pass; tab Tests 3/3 (hoặc số hàng) xanh |
| 3 | AC-31.b (gateway) | Kind Gateway: Base URL gateway thật, key, scheme bearer/x-api-key, 1 custom header; Refresh models; Test connection; hỏi 1 câu | model dò được hiện làm gợi ý; preview hiện header định tuyến nguyên giá trị, key `***`; reply về |
| 4 | AC-31.b (OpenAI-compatible) | Kind OpenAI: base + key + model; Test connection; hỏi 1 câu | "Connected (model)"; reply stream bình thường |
| 5 | AC-31.b (Ollama) | Chạy `ollama serve` + 1 model; kind Ollama (không key); Refresh models; hỏi 1 câu | model local hiện; reply stream; không ô key |
| 6 | AC-31.b (lỗi) | Đổi key sai → Send; Stop giữa stream | câu dịch `ai.auth_failed`; Stop giữ phần text đã nhận |
| 7 | AC-29.d [manual] (không chặn, AC-29 PASS) | Mở panel Assistant trong app thật, Light + Dark | vibrancy `backdrop-filter` + bóng của panel nổi như mockup; chữ đọc rõ |

### 8 NEEDS-CONFIRM dự kiến của plan M12 (mặc định đã áp, chờ user đọc USER-REVIEW "M12 (plan)")

| # | Điều | Mặc định đã áp | Ai xác nhận |
|---|------|----------------|-------------|
| 1 | Không nút Assistant trên toolbar (D67); mở từ View › Assistant, ⌘⇧A, palette, Explain | Không nút toolbar | user |
| 2 | Hỏi một lượt, lượt trước không gửi lại | Một lượt (user đã chốt 2026-12-16, D45) | user |
| 3 | Danh sách model trống mặc định, mục đầu là mặc định | Như D34 | user |
| 4 | AI luôn kiểm TLS, bắt `https` khi gửi key tới host không loopback | Như D3 | user |
| 5 | AR-80 thêm `sendrook/app/ai/<provider>`; không keychain → `secrets.age` từng workspace | Như D4 | user |
| 6 | "Include response body" tắt mỗi lần hỏi, không nhớ | Như D5 | user |
| 7 | M12B: không công tắc mở ra mạng; gửi khi không có app/bridge bị từ chối | Như outline M12B | user |
| 8 | Demo M12A với provider thật là `[manual]` | `[manual]` (= checklist trên) | user |

## Converge rounds

| Round | AC/finding FAIL vào | Task sinh ra | Kết quả |
|-------|---------------------|--------------|---------|
| 0 (TZ) | GATE: permission pin, focus ring, guard lists, acceptance measures, evidence mới | `3fc96452` | GATE xanh |
| 1 | correctness P0-1 (AC-27/35/23/31) + mutation sống AC-21 `ai_streams.end` | T16 `3cd6d5ed` | fixed, `AI ac35_b`, `ac21_d_a_finished_send_frees_the_window_for_the_next` |
| 1 | security P1-1/P1-2/P2-1/P3-1/P3-2/P3-3 + correctness P2-1/P2-2 + convention P3-3 + mutation sống AC-07/09/10/11/17/18 | T17 `99da4a20` | fixed, 19 test mới (`EL`, `RT ai_context/ai_artifacts/ai_keys/ai_send`, `SC`, `ML`); 2 mutation tương đương ghi lý do |
| 1 | correctness P1-1/P3-1/P3-2 + convention P2-1/P3-4 | T18 `00fbc468` | fixed, `UU assistant.test.ts`, `ArtifactCard.test.ts`, `contrast.test.ts`; mutation T18 3/3 KILLED |
| 1 | convention P2-2/P3-1/P3-2 (bản đồ) | T19 `cc4a041e` | fixed |
| 1 | hồi quy T18 `m4r/fixture.test.ts` `ac28_a_screen_table` | sửa tại chỗ (ShipTestUI12A, chưa commit) | `m4r/fixture.test.ts` 209/209 |

## Kết luận

34/35 AC PASS, 1 NEEDS-CONFIRM (AC-31: 31.b cần provider + key thật), 0 FAIL. Mutation: 148 mutation ở `3fc96452` (122 engine/app + 26 UI); mọi mutation sống có test mới ở T16/T17 hoặc được giải thích (4 tương đương/ngoài mệnh đề); 3 mutation trên logic T18 KILLED. Checklist kiểm tay gồm AC-31.b và AC-29.d (không chặn). Phase done? **YES-có-điều-kiện** (NEEDS-CONFIRM AC-31, theo tiền lệ M7A–M11B, chế độ `--all --auto`).
