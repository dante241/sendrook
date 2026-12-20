# M12C-VERIFICATION — assistant-agent

> Nghiệm thu phase M12C bám AC. Nguồn chân lý: REQUIREMENTS.md (UC57 phần agent) + M12C-CONTEXT.md (Goal, 43 AC, Mệnh đề, Decisions D1–D65).
> Phạm vi code: `5647ddbf..HEAD` (go T0a–T15, TZ + ship converge CV1–CV3, docs, evidence). Phase một UC; không có đặc tả ngoài (R12: không COVERAGE).

## UC/AC verdicts

| UC | AC | Nguồn | Verdict | Bằng chứng |
|---|---|---|---|---|
| UC57 | AC-01 | AR-60, AR-62 | PASS | 419 test `ac01_*` — engine/tests/acceptance_m1/engine.rs, engine/tests/acceptance_m3/storage.rs, engine/tests/acceptance_m3b/main.rs, engine/tests/acceptance_m3b/secrets.rs |
| UC57 | AC-02 | AR-62, AR-120, AR-121, AR-122, AR-123 | PASS | 296 test `ac02_*` — cli/tests/acceptance_m4b/main.rs, engine/src/themes/parse/tests.rs, engine/tests/acceptance_m1/engine.rs, engine/tests/acceptance_m3/precedence.rs |
| UC57 | AC-03 | AR-01, AR-03, AR-06, AR-07 | PASS | 446 test `ac03_*` — ai/src/wire/tests.rs, cli/tests/acceptance_m3b/main.rs, cli/tests/auth_net_cli.rs, engine/src/themes/parse/tests.rs |
| UC57 | AC-04 | AR-131 | PASS | 340 test `ac04_*` — ai/src/agent/tests.rs, ai/src/wire/agent/tests.rs, cli/tests/acceptance_m5a/m7a/mod.rs, cli/tests/acceptance_m5a/m7a/send.rs |
| UC57 | AC-05 | REQUIREMENTS; Anthropic streaming tool_use | PASS | 402 test `ac05_*` — ai/src/wire/agent/tests.rs, ai/src/wire/tests.rs, cli/tests/send_scripts.rs, engine/tests/acceptance_m1/engine.rs |
| UC57 | AC-06 | REQUIREMENTS; OpenAI chat streaming tool_calls | PASS | 319 test `ac06_*` — ai/src/wire/agent/tests.rs, ai/src/wire/tests.rs, engine/tests/acceptance_m1/engine.rs, engine/tests/acceptance_m1/http.rs |
| UC57 | AC-07 | REQUIREMENTS; Ollama chat tool calling | PASS | 412 test `ac07_*` — ai/src/tests.rs, ai/src/wire/agent/tests.rs, ai/src/wire/tests.rs, cli/tests/acceptance_m5a/m5b/mod.rs |
| UC57 | AC-08 | AR-131 | PASS | 336 test `ac08_*` — ai/src/wire/agent/history_tests.rs, auth/tests/digest.rs, engine/tests/acceptance_m1/engine.rs, engine/tests/acceptance_m1/model.rs |
| UC57 | AC-09 | AR-131 | PASS | 320 test `ac09_*` — ai/src/prompt/tests.rs, auth/tests/oauth2.rs, engine/tests/acceptance_m1/engine.rs, engine/tests/acceptance_m1/model.rs |
| UC57 | AC-10 | AR-131, AR-04 | PASS | 352 test `ac10_*` — ai/src/agent/tests.rs, engine/tests/acceptance_extra.rs, engine/tests/acceptance_m1/engine.rs, engine/tests/acceptance_m1/perf.rs |
| UC57 | AC-11 | AR-131 | PASS | 328 test `ac11_*` — cli/tests/acceptance_extra.rs, cli/tests/acceptance_m3b/main.rs, cli/tests/acceptance_m5a/m5c/assertions.rs, cli/tests/auth_net_cli.rs |
| UC57 | AC-12 | AR-83, AR-131 | PASS | 398 test `ac12_*` — auth/tests/acceptance_m3b/basic_digest.rs, auth/tests/acceptance_m3b/jwt.rs, auth/tests/acceptance_m3b/main.rs, auth/tests/acceptance_m3b/oauth.rs |
| UC57 | AC-13 | AR-132, AR-62 | PASS | 337 test `ac13_*` — ai/src/wire/tests.rs, cli/tests/acceptance_m4/main.rs, cli/tests/acceptance_m4c/main.rs, engine/tests/acceptance_m3/chain.rs |
| UC57 | AC-14 | AR-132 | PASS | 420 test `ac14_*` — cli/tests/acceptance_m3/main.rs, cli/tests/vars_cli.rs, engine/tests/acceptance_m3/sources.rs, engine/tests/acceptance_m3/storage.rs |
| UC57 | AC-15 | AR-131, AR-62 | PASS | 391 test `ac15_*` — ai/src/agent/tests.rs, ai/src/output/tests.rs, cli/tests/acceptance_m3/main.rs, cli/tests/acceptance_m5a/m5b/trust.rs |
| UC57 | AC-16 | AR-131 | PASS | 371 test `ac16_*` — ai/src/output/tests.rs, cli/tests/acceptance_m3/main.rs, cli/tests/acceptance_m5a/m5b/run.rs, cli/tests/acceptance_m5a/m6a/load.rs |
| UC57 | AC-17 | AR-131 | PASS | 383 test `ac17_*` — ai/src/output/tests.rs, cli/tests/acceptance_m1/main.rs, cli/tests/acceptance_m3/main.rs, cli/tests/acceptance_m5a/m5b/exit.rs |
| UC57 | AC-18 | AR-131 | PASS | 323 test `ac18_*` — ai/src/agent/tests.rs, ai/src/output/tests.rs, cli/tests/acceptance_m1/main.rs, cli/tests/acceptance_m5a/m5b/mod.rs |
| UC57 | AC-19 | AR-34 | PASS | 310 test `ac19_*` — ai/src/wire/tests.rs, cli/tests/acceptance_m5a/m5b/reports.rs, cli/tests/acceptance_m5a/m6a/html.rs, cli/tests/run_cli/html.rs |
| UC57 | AC-20 | AR-131 | PASS | 296 test `ac20_*` — cli/tests/acceptance_m5a/m5b/send.rs, engine/tests/acceptance_m1/engine.rs, engine/tests/acceptance_m1/http.rs, engine/tests/acceptance_m1/model.rs |
| UC57 | AC-21 | AR-131 | PASS | 313 test `ac21_*` — ai/src/agent/tests.rs, cli/tests/acceptance_m1/main.rs, cli/tests/acceptance_m5a/m12b/bridge.rs, cli/tests/acceptance_m5a/m5b/help.rs |
| UC57 | AC-22 | AR-131 | PASS | 239 test `ac22_*` — cli/tests/acceptance_m5a/m12b/cli.rs, cli/tests/acceptance_m5a/m9b/mock.rs, engine/tests/acceptance_m1/http.rs, engine/tests/acceptance_m3b/layering.rs |
| UC57 | AC-23 | AR-62 | PASS | 216 test `ac23_*` — cli/tests/acceptance_m5a/m6a/html.rs, cli/tests/acceptance_m5a/m6a/mod.rs, cli/tests/acceptance_m5a/m9b/mock.rs, cli/tests/run_cli/html.rs |
| UC57 | AC-24 | AR-131, AR-132, AR-83 | PASS | 202 test `ac24_*` — cli/tests/acceptance_m5a/m11b/cli.rs, engine/tests/acceptance_m5a/codes.rs, engine/tests/i18n_codes.rs, src-tauri/tests/acceptance_m1/main.rs |
| UC57 | AC-25 | AR-132 | PASS | 156 test `ac25_*` — engine/tests/acceptance_m1/engine.rs, engine/tests/acceptance_m1/workspace.rs, engine/tests/acceptance_m5a/m11b/kinds.rs, engine/tests/acceptance_m5a/m5c/mod.rs |
| UC57 | AC-26 | AR-132 | PASS | 163 test `ac26_*` — cli/tests/acceptance_m5a/m6a/action.rs, cli/tests/run_cli/action.rs, engine/tests/acceptance_m5a/m11b/kinds.rs, engine/tests/runner/plugins_functions.rs |
| UC57 | AC-27 | AR-82, AR-132 | PASS | 135 test `ac27_*` — cli/tests/acceptance_m5a/m6a/action.rs, cli/tests/acceptance_m5a/m6a/mod.rs, cli/tests/run_cli/action/selftest.rs, cli/tests/run_cli/action/summary.rs |
| UC57 | AC-28 | AR-72, AR-132 | PASS | 141 test `ac28_*` — cli/tests/acceptance_m5a/m6a/mod.rs, engine/tests/acceptance_m5a/m11b/kinds.rs, engine/tests/acceptance_m5a/m5c/codes.rs, engine/tests/acceptance_m5a/m5c/mod.rs |
| UC57 | AC-29 | AR-60, AR-61, AR-62 | PASS | 107 test `ac29_*` — engine/tests/acceptance_m5a/m10/mod.rs, engine/tests/acceptance_m5a/m10/sync.rs, engine/tests/acceptance_m5a/m11b/kinds.rs, engine/tests/acceptance_m5a/vars.rs |
| UC57 | AC-30 | AR-34, AR-132 | PASS | 142 test `ac30_*` — engine/tests/acceptance_m4r/codes.rs, engine/tests/acceptance_m4r/model.rs, engine/tests/acceptance_m4r/workspaces.rs, engine/tests/codes_m4c/m9a.rs |
| UC57 | AC-31 | AR-04, AR-122, AR-126 | PASS | 70 test `ac31_*` — engine/tests/acceptance_m5a/m11a/demo.rs, engine/tests/acceptance_m5a/m11a/mod.rs, engine/tests/acceptance_m5a/m12a/demo.rs, engine/tests/acceptance_m5a/m12a/mod.rs |
| UC57 | AC-32 | AR-04, AR-122 | PASS | 48 test `ac32_*` — engine/tests/acceptance_m4r/model.rs, engine/tests/layering.rs, engine/tests/runner/masked_read.rs, ui/src/lib/stores/assistant.test.ts |
| UC57 | AC-33 | AR-131, AR-04 | PASS | 55 test `ac33_*` — ai/src/wire/tests.rs, engine/tests/acceptance_m5a/m12a/models.rs, engine/tests/layering/m12b.rs, engine/tests/runner/ai_models.rs |
| UC57 | AC-34 | AR-04, AR-34 | PASS | 45 test `ac34_*` — engine/tests/acceptance_m5a/m12a/models.rs, engine/tests/runner/ai_models.rs, ui/src/lib/stores/assistant.test.ts, ui/tests/acceptance/m11b/auth-editor.test.ts |
| UC57 | AC-35 | AR-122, AR-132 | PASS | 28 test `ac35_*` — src-tauri/tests/run_ipc/ai_ipc.rs, ui/tests/acceptance/m11b/i18n.test.ts, ui/tests/acceptance/m12a/settings-models.test.ts, ui/tests/acceptance/m12c/allow.test.ts |
| UC57 | AC-36 | AR-121, AR-122, AR-123 | PASS | 7 test `ac36_*` — engine/tests/i18n_codes/m12c.rs, ui/tests/acceptance/m12c/i18n.test.ts |
| UC57 | AC-37 | M4R D45, D46, M8B D12 | PASS | 11 test `ac37_*` — engine/tests/acceptance_m5a/m11b/demo.rs, engine/tests/runner/plugins_host.rs, plugin/src/examples_tests.rs, ui/src/dev/fixture.test.ts |
| UC57 | AC-38 | AR-126 | PASS | 4 test `ac38_*` — model/src/plugin/tests.rs, ui/src/dev/fixture.test.ts |
| UC57 | AC-39 | AR-131 | PASS | 5 test `ac39_*` — ai/src/agent/tests.rs, engine/tests/acceptance_m5a/m12c/binding.rs, engine/tests/runner/ai_agent/rounds/wires.rs, ui/src/lib/stores/assistant.test.ts |
| UC57 | AC-40 | AR-132 | PASS | 1 test `ac40_*` — src-tauri/tests/run_ipc/mcp_server_ipc/origin.rs |
| UC57 | AC-41 | AR-60, AR-101 | PASS | bước gate fmt/clippy/test-workspace/deny/msrv/test-release/ui-*/i18n + bindings-unchanged, no-phase-codes-in-comments, no-new-test-binaries … — `M12C-GATE.steps` (xem Kết luận) |
| UC57 | AC-42 | REQUIREMENTS (demo ROADMAP) | NEEDS-CONFIRM | [manual] demo app thật với provider có khoá thật (Anthropic/gateway) hoặc Ollama: liệt kê → đọc → Allow trong cửa sổ → gửi → tóm tắt; tự động tương đương: `m12c::rounds` AC-11/AC-32 (fake provider, 3 Continue + 1 Allow) |
| UC57 | AC-43 | AR-126 | NEEDS-CONFIRM | [manual] vibrancy header native + thông báo hệ thống khi app không focus; tự động tương đương: fidelity assistant-light/dark PASS, `ac28_d_*` (tên client trong thông báo) |

## Review findings (per dimension)

- **security:** 0 P0/P1. P2 tải lại cửa sổ không huỷ stream (ask Allow còn bật, `ai.busy`) — đã sửa CV2 (`767d9bc1`) + test tải lại giữa lượt tool.
- **correctness:** 0 P0/P1. P2 lịch sử Anthropic hỏng sau một trả lời rỗng — sửa CV1 (`bb1b747e`, D65); P2 tải lại (trùng security); P3 args JSON không phải object → `{}`, tra id Ollama kiểm tra huỷ — sửa CV1. Còn lại: thứ tự huỷ stream-trước-ask khi đóng không ghim được từ ngoài (hai bước liền nhau, cùng kết quả `cancelled`).
- **convention:** P1 CHANGELOG thiếu Agent mode + 2 câu cũ sai — sửa `15755b3c`; P2 tương phản chip Agent tắt 3.6–4.2:1 — sửa CV3 (≥ 4.5:1, cặp màu thêm vào `contrast.test.ts`); P2 docs/knowledge + ARCHITECTURE mô tả trợ lý một lượt — sửa `15755b3c`; P3 code chết, `#[allow]` thừa, comment mã AC, comment sự kiện kết thúc — sửa CV1–CV3.
- **mutation:** các đột biến sống sót (revision bump sau lượt tool, che-trước-cắt 32 KiB, `conversation_end` cửa sổ khác, mép 512 KiB, không sự kiện tool ở lượt 8 / args > 64 KiB, đóng cửa sổ xoá hội thoại, `waiting_allow` khi ask tới trước) — mỗi cái có test mới ở CV1–CV3. Báo cáo: `research/ship-mutation.md`.

## Converge rounds

| Round | AC/finding FAIL vào | Task sinh ra | Kết quả |
|---|---|---|---|
| 1 | review 3 hướng + mutation (0 P0, 1 P1 docs, P2/P3 nêu trên) | CV1 ai+engine, CV2 app, CV3 UI, docs | 3 task VERIFIED + commit, docs `15755b3c`, evidence chụp lại `ff07f017` |

## Lệch hợp đồng chấp nhận

- D60–D64 (go): hook `AppState::page_loading` cho test tải lại; header dùng nút icon New conversation + `.float-panel` lớp riêng trong responsive; AC-22.a/b, AC-39.c chuyển T7→T8; fixture app ghi ngôn ngữ trước build; lượt tool bị huỷ sau khi hội thoại mất → `Cancelled{text:""}`.
- D65 (ship): Anthropic/Gateway bỏ lượt assistant rỗng không có call và gộp hai lượt user liền nhau; args không phải object → `{}` (OpenAI giữ chuỗi gốc).
- Bước gate chạy với `TMPDIR` riêng: `response_store ac_10_f` quét TMPDIR chung và thấy file tạm của tiến trình khác.

## NEEDS-CONFIRM (đóng phase có điều kiện)

| AC | Chặn bởi gì | Ai xác nhận | Khi nào / ở đâu | Theo dõi tại |
|---|---|---|---|---|
| AC-42 | cần app thật + provider có khoá thật hoặc Ollama chạy local | user | trước khi phát hành, app dev | STATE Blockers, USER-REVIEW M12C |
| AC-43 | vibrancy native + thông báo hệ thống chỉ thấy trên app thật | user | cùng lúc AC-42 | STATE Blockers, USER-REVIEW M12C |

## Kết luận

`M12C-GATE.steps` 75/75 PASS: lần chạy đầy đủ sau go (TMPDIR riêng) xanh 75/75; sau converge chạy lại đầy đủ (bị SIGSTOP ~31 giờ do điều phối máy) rồi chạy lại riêng các bước đỏ tới khi xanh: regress-m12b-app (ac07_f/g AddrInUse dưới tải; riêng 3/3 xanh), fidelity + responsive (chụp lại sau đổi chip, `ff07f017`), test-release (CLI m6a bị tín hiệu ngoài giết, riêng 2/2 xanh; `history_record failed_insert_keeps_the_response_…` lật xanh/đỏ có sẵn trước M12C, riêng 5/6 xanh — M12C không đụng console/history). Bước test-release giờ chạy `--test-threads=4`.

`phase_gate.py --check verification`: `M12C: PASS 41 · FAIL 0 · NEEDS-CONFIRM 2 → CONDITIONAL` — đóng có điều kiện theo ship.md Step 2.6 (AC-42, AC-43 [manual]; STATE Blockers + USER-REVIEW).
