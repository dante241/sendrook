# M3-VERIFICATION — env-vars

> Nghiệm thu phase M3 bám AC. Nguồn chân lý: REQUIREMENTS.md (UC10, UC11, UC39, UC40, UC41) + M3-CONTEXT.md (không có đặc tả ngoài).
> Phase done ⇔ MỌI AC = PASS (NEEDS-CONFIRM → `ship.md` Step 2.6). Còn ≥1 FAIL → phase CHƯA done.
> Vòng 0 (2026-11-18): 3 reviewer (security/correctness/convention, chỉ đọc) + 4 tester (UI cây chính; core/chain/app ở worktree riêng, mutation từng AC) trên `b87c30f..106f9d1`; test bổ sung `a4ec360`, `0a3ac92`, `493075c`, `424cbc5`. Cross-model review: không có model khác (models.toml roles trống) — reviewer correctness kiêm soát "test có đo AC không". Báo cáo đầy đủ: `local://M3-review-{security,correctness,convention}.md`, `local://M3-test-{TestUIM3,TestCoreM3,TestChainCliM3,TestAppM3}.md`.

## UC/AC verdicts

| UC | AC | Nguồn | Verdict | Bằng chứng |
|----|----|-------|---------|------------|
| UC10 | AC-01 | REQUIREMENTS, AR-12, AR-20..24 | PASS | `sendrook-workspace` vars 14 + roundtrip_prop 1 passed; acceptance_m3 storage ok. mutation: `workspace/src/lib.rs:343` `max(VARS_FORMAT_VERSION)`→`max(2)` → FAIL ✓; `lib.rs:1122` bỏ ghi atomic → FAIL ✓ |
| UC10 | AC-02 | REQUIREMENTS, AR-31 | PASS | `sendrook-template` 27 passed; `vars_send` ac02_b/f; `ship_core::ac02_d_empty_value…`. mutation: `template/src/lib.rs:225` đảo prompt/overrides → FAIL ✓; `:222` `v.enabled`→`true` → FAIL ✓ |
| UC10 | AC-03 | REQUIREMENTS, AR-10, AR-23, AR-25 | FAIL | Test xanh (env_config 23, ipc 22; 7 mutation `config.rs` → FAIL ✓) nhưng review correctness C5: `local.yaml` không parse được → MỌI send/preview/`vars_context` lỗi (`engine/src/vars.rs:74-86`) trong khi `Session::new` chịu được cùng lỗi — trái AC-03.f |
| UC10 | AC-04 | REQUIREMENTS, AR-04, AR-122, AR-126, AR-127 | FAIL | Test xanh (env 43 passed, mutation `stores/env.ts:39`/`:56`, `env/sorted.ts:6` → FAIL ✓) nhưng review correctness C9: xoá env lỗi (stale/not found) vẫn nhảy sang Globals (`ManageEnvironments.svelte:93-99`) — trái AC-04.d/e |
| UC11 | AC-05 | REQUIREMENTS, AR-30, AR-86 | FAIL | Test xanh (`ship_core::ac05_g_depth_eleven…`, `ac05_e` symlink; mutation `MAX_DEPTH`, root check → FAIL ✓) nhưng review security SEC-1: không giới hạn bề rộng mở rộng — k tham chiếu × 10 tầng = k^10 lần, giữ khoá session (`template/src/lib.rs:352-358`) → treo, trái AC-05.g |
| UC11 | AC-06 | REQUIREMENTS, AR-32, AR-120, AR-127 | PASS | `interpolate::ac06_a..d`, `ship_core::ac06_b_variable_context_ipc_json_carries_utf16_spans`; UI viewer 47 passed. mutation: `engine/src/vars.rs:388` bỏ đổi UTF-16 → FAIL ✓; `ResponseViewer.svelte:88` → FAIL ✓ |
| UC11 | AC-07 | REQUIREMENTS | PASS | `interpolate::ac07_a..c`, `ship_core::ac07_d_previews_stay_literal…` (bộ đếm 0→2→4→4). mutation: `send.rs:302` preview nhận nguồn động → FAIL ✓; `vars.rs:352` khoảng randomInt → FAIL ✓ |
| UC11 | AC-08 | AR-01..04, AR-30 | FAIL | `layering` 4 passed, `ship_core::ac08_c_both_paths_honour_the_same_explicit_context` (mutation `response.rs:466` → FAIL ✓) nhưng review correctness: lệnh GUI tự dựng `send_context` (`app/src-tauri/src/commands/request.rs`) — không test nào chạy đường đó với env/override tường minh so với `execute`; test không đo AC-08.c ở tầng app |
| UC11 | AC-09 | REQUIREMENTS, AR-04, AR-60, AR-127 | FAIL | Test xanh (highlight 90, acceptance m3 67; mutation `cm/variables.ts:23`, `template-tokens.ts:40` → FAIL ✓) nhưng: review convention C2 — UI tự quyết "đã định nghĩa", bỏ qua `VariableContext.issues`/`.requests` (`cm/variables.ts:14-25,102-110`) → `{{$nope}}`/`{{process.env.NOPE}}`/vòng `a↔b` tô "ổn", gợi ý `response("` không có tên request; correctness C4 — tokenizer TS lệch Rust (`template-tokens.ts:11-22`) với input fixture chưa có; correctness C2 — overlay field form/multipart hiện giá trị đã lưu, không theo chữ đang gõ (`BodyEditor.svelte:265,322`) |
| UC39 | AC-10 | REQUIREMENTS, AR-33 | PASS | `header_origin` 4, `headers` 11, `ship_core::ac10_c_tombstone…case…`. mutation: `headers.rs:41` `eq_ignore_ascii_case`→`==` → FAIL ✓; `Hop::follow` origin → auto → FAIL ✓ |
| UC39 | AC-11 | REQUIREMENTS, AR-04, AR-122, AR-127 | FAIL | Test xanh (config/editor/sent 58; mutation `InheritedHeaders.svelte:38`, `sent/origin.ts:8` → FAIL ✓) nhưng review C1(corr)/C3(conv): bulk edit KvTable trong `item-config-dialog` xoá `prompt: true` của biến collection/folder (`ItemConfigDialog.svelte:26-28,74`) — trái AC-11.a |
| UC40 | AC-12 | REQUIREMENTS | PASS | `chain` 27 passed (ac12_a..g + `ac12_b_error_status_responses_are_chained_too`). mutation: `chain.rs:377`, `:243`, `:359` → FAIL ✓ |
| UC40 | AC-13 | REQUIREMENTS | PASS | `chain` ac13_a..k + 3 test mới (cancel, strict sau phụ thuộc, LRU); acceptance engine 91. mutation: `chain.rs:220/207/172/222/17/48`, `send.rs:92` → FAIL ✓ |
| UC41 | AC-14 | REQUIREMENTS | FAIL | Test xanh (vars_send 28, vars_cli 26, workspace vars 14; mutation `vars.rs:235` → FAIL ✓) nhưng review correctness C5: `.env` không UTF-8/không đọc được → mọi send lỗi kể cả request không dùng `process.env`; C6: `.env` parse từng dòng — `B=${A}` và giá trị nhiều dòng sai (`vars.rs:49-59`) — trái AC-14.e |
| UC41 | AC-15 | REQUIREMENTS | FAIL | Test xanh (engine/CLI/IPC/UI; mutation `template/src/lib.rs:348`, `commands/request.rs:156`, `stores/responses.ts:77-78` → FAIL ✓) nhưng review correctness C7: Send lúc tab đang gửi rồi huỷ prompt → gỡ listener của lần gửi đang chạy, kết quả mất (`stores/responses.ts:51,70-79`) — trái AC-15.e; C8: câu trả lời prompt < 3 ký tự không bị che trong console — trái AC-15.f |
| UC41 | AC-16 | REQUIREMENTS | FAIL | Test xanh (vars_cli 26, acceptance cli 20; mutation `main.rs:231/203`, `config.rs:301`, `vars.rs:253` → FAIL ✓) nhưng review correctness C3: `response(...)` sai cú pháp gửi nguyên văn không warning (`template/src/lib.rs:137-141,341`) → `--strict` cho qua — trái AC-16.f, D4 |
| UC41 | AC-17 | REQUIREMENTS | FAIL | Test xanh (ac17_a/b/c + chain ac17_c; mutation `vars.rs:258`, `template/src/lib.rs:353` → FAIL ✓) nhưng review security SEC-2: URL đã nội suy không parse được → `http.invalid_url` mang nguyên URL kèm giá trị bí mật ra `EngineError`/stderr CLI/toast (`send.rs:121-131,178`, `http/src/lib.rs:307`); `workspace.path_outside` tương tự; correctness C8: giá trị `.env`/prompt < 3 ký tự không che (`console_redact.rs:40`) |
| ALL | AC-18 | AR-60, AR-61, AR-100, AR-102, AR-123 | PASS | `cargo fmt --check` ✓, clippy `-D warnings` ✓, `cargo test --workspace` exit 0 (711 passed); contract 19, bindings 1, i18n_codes 5; UI check 0 lỗi, test 969, acceptance 494. mutation: xoá `template-strict` vi → FAIL ✓; xoá `allow-env-select` → FAIL ✓ |

## Review findings (per dimension) — đã fix / còn lại

**security** — SEC-1 (P2, AC-05) bùng nổ mở rộng template; SEC-2 (P2, AC-17) lộ giá trị qua `http.invalid_url`/`workspace.path_outside`. Đã thoả: AR-86 sau nội suy, chống chèn template từ response, chu trình chain, giới hạn cache, `.env` không đụng env process, header CR/LF, capabilities, ghi YAML atomic.

**correctness** — C1 (P2, AC-11) prompt mất khi bulk edit; C2 (P2, AC-09) overlay không theo chữ gõ; C3 (P2, AC-16) `response(...)` sai không warning; C4 (P2, AC-09) tokenizer TS ≠ Rust; C5 (P2, AC-03/14) lỗi `local.yaml`/`.env` chặn mọi send; C6 (P3, AC-14) parse `.env`; C7 (P3, AC-15) huỷ prompt khi đang gửi; C8 (P3, AC-15/17) giá trị ngắn không che; C9 (P3, AC-04) xoá lỗi vẫn đổi lựa chọn; C10 (P3, AC-09.j) guard cho `inline-size` thừa. Hai câu hỏi từ go: `RUNTIME_EXCEPTIONS`+`TemplateOverlay` đúng AC-09.j (trừ C10); confirm xoá env theo mẫu `WorkspaceMenu` đúng và an toàn.

**convention** — C1 (P2, AR-60) UI tự khai `PromptField` thay type sinh; C2 (P2) = correctness C2/C4 phía UI; C3 (P2) = correctness C1; P3: C4 mã plan/phase trong comment production (17 chỗ), C5 `template-strict` thiếu số nhiều + vi gọi "lỗi", C6 vi lẫn "environment"/"môi trường", C7 nhãn field chưa dịch, C8 nối message bằng `'. '`, C9 `vars.env_file_invalid` bỏ `$line`, C10 comment cũ `layering.rs`, C11 `AGENTS.md` thiếu `crates/template`, C12 `model.md` sai về `gen`, C13 đọc `local.yaml` chặn trong async giữ khoá, C14 hai nguồn `active_env`, C15 `vars_context` gọi trùng, C16 `globals_set`/`vars_context` sai file `commands/env.rs`.

## NEEDS-CONFIRM

Không có.

## Converge rounds

- Vòng 0 (2026-11-18): 8 PASS · 10 FAIL (AC-03, 04, 05, 08, 09, 11, 14, 15, 16, 17). Mọi FAIL thuộc loại "code sai" hoặc "test không đo" (không AC sai/mơ hồ, không bị chặn) → task converge round 1 trong `M3-01-PLAN.md`.

## Kết luận

8/18 AC PASS. Phase done? NO — chờ converge round 1.
