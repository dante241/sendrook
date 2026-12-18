# M12B-VERIFICATION — mcp-server

> Nghiệm thu phase M12B bám AC. Nguồn chân lý: REQUIREMENTS.md (UC61) + M12B-CONTEXT.md (Goal, AC-01…AC-35, Mệnh đề, Decisions D1–D60). Phase kỹ thuật không có đặc tả ngoài (R12: không COVERAGE).
> Phạm vi code: `4b17324d..HEAD` — go 22 task (T0a…TZ + TC1–TC3), ship converge 2 vòng (CV1–CV7).

## UC/AC verdicts

| UC | AC | Nguồn | Verdict | Bằng chứng (output/SQL/file:line) |
|----|----|-------|---------|-----------------------------------|
| UC61 | AC-01 | AR-80, AR-60, AR-132 | PASS | 15 test `ac01_*` (`engine/acc/m12b/model.rs`, `engine/tests/runner/mcp_settings.rs`, `model/src/mcp_server/tests.rs`); cổng M12B-GATE xanh |
| UC61 | AC-02 | AR-62, AR-120, AR-121, AR-122, AR-123 | PASS | 8 test `ac02_*` (`engine/acc/m12b/codes.rs`, `engine/tests/i18n_codes/m12b.rs`); cổng M12B-GATE xanh |
| UC61 | AC-03 | REQUIREMENTS; MCP 2026-07-28 streamable-http + versioning | PASS | 19 test `ac03_*` (`src-tauri/acc/m12b/protocol.rs`, `mcp/src/server/tests.rs`); cổng M12B-GATE xanh |
| UC61 | AC-04 | REQUIREMENTS; MCP 2025-11-25 transports + lifecycle; AR-07 | PASS | 23 test `ac04_*` (`src-tauri/acc/m12b/protocol.rs`, `mcp-server/src/listen/tests.rs`, `mcp-server/src/token/tests.rs`); cổng M12B-GATE xanh |
| UC61 | AC-05 | REQUIREMENTS; MCP 2025-11-25 tools | PASS | 10 test `ac05_*` (`src-tauri/acc/m12b/protocol.rs`, `mcp/src/server/legacy/tests.rs`, `mcp/src/server/tests.rs`); cổng M12B-GATE xanh |
| UC61 | AC-06 | REQUIREMENTS; MCP 2026-07-28 stdio | PASS | 8 test `ac06_*` (`src-tauri/acc/m12b/protocol.rs`, `mcp-server/src/service/tests.rs`, `mcp/src/server/legacy/tests.rs`); cổng M12B-GATE xanh |
| UC61 | AC-07 | AR-132, AR-101 | PASS | 14 test `ac07_*` (`src-tauri/acc/m12b/server.rs`, `mcp-server/src/service/tests.rs`); cổng M12B-GATE xanh |
| UC61 | AC-08 | AR-132 | PASS | 12 test `ac08_*` (`src-tauri/acc/m12b/security.rs`, `mcp-server/src/listen/tests.rs`); cổng M12B-GATE xanh |
| UC61 | AC-09 | AR-132 | PASS | 13 test `ac09_*` (`src-tauri/acc/m12b/security.rs`, `mcp-server/src/listen/tests.rs`, `engine/tests/leaks.rs`); cổng M12B-GATE xanh |
| UC61 | AC-10 | AR-80, AR-06 | PASS | 11 test `ac10_*` (`src-tauri/acc/m12b/server.rs`, `mcp-server/src/listen/tests.rs`, `mcp-server/src/token/tests.rs`); cổng M12B-GATE xanh |
| UC61 | AC-11 | REQUIREMENTS; MCP 2025-11-25 tools | PASS | 10 test `ac11_*` (`src-tauri/acc/m12b/tools.rs`, `mcp-server/src/tools/read/tests.rs`); cổng M12B-GATE xanh |
| UC61 | AC-12 | AR-82, AR-132 | PASS | 6 test `ac12_*` (`src-tauri/acc/m12b/tools.rs`, `mcp-server/src/tools/read/tests.rs`); cổng M12B-GATE xanh |
| UC61 | AC-13 | AR-83 | PASS | 10 test `ac13_*` (`src-tauri/acc/m12b/tools.rs`, `mcp-server/src/tools/read/tests.rs`); cổng M12B-GATE xanh |
| UC61 | AC-14 | AR-83 | PASS | 11 test `ac14_*` (`engine/acc/m12b/masked.rs`, `src-tauri/acc/m12b/tools.rs`, `mcp-server/src/tools/read/tests.rs`); cổng M12B-GATE xanh |
| UC61 | AC-15 | AR-82, AR-132 | PASS | 6 test `ac15_*` (`engine/acc/m12b/masked.rs`, `src-tauri/acc/m12b/tools.rs`, `mcp-server/src/tools/read/tests.rs`); cổng M12B-GATE xanh |
| UC61 | AC-16 | AR-132, AR-83 | PASS | 18 test `ac16_*` (`src-tauri/acc/m12b/tools.rs`, `mcp-server/src/tools/send/tests.rs`); cổng M12B-GATE xanh |
| UC61 | AC-17 | AR-83, AR-72 | PASS | 16 test `ac17_*` (`engine/acc/m12b/masked.rs`, `src-tauri/acc/m12b/tools.rs`, `mcp-server/src/tools/send/tests.rs`); cổng M12B-GATE xanh |
| UC61 | AC-18 | AR-34 | PASS | 8 test `ac18_*` (`src-tauri/acc/m12b/tools.rs`, `mcp-server/src/listen/tests.rs`, `mcp-server/src/tools/send/tests.rs`); cổng M12B-GATE xanh |
| UC61 | AC-19 | AR-72 | PASS | 10 test `ac19_*` (`src-tauri/acc/m12b/server.rs`, `mcp-server/src/service/tests.rs`, `mcp-server/src/tools/send/tests.rs`); cổng M12B-GATE xanh |
| UC61 | AC-20 | REQUIREMENTS | PASS | 14 test `ac20_*` (`src-tauri/acc/m12b/server.rs`, `mcp-server/src/service/tests.rs`, `engine/tests/leaks.rs`); cổng M12B-GATE xanh |
| UC61 | AC-21 | REQUIREMENTS; MCP 2026-07-28 stdio | PASS | 19 test `ac21_*` (`cli/acc/m12b/bridge.rs`, `mcp-server/src/bridge/tests.rs`, `engine/tests/leaks.rs`); cổng M12B-GATE xanh |
| UC61 | AC-22 | AR-82, AR-122 | PASS | 7 test `ac22_*` (`cli/acc/m12b/cli.rs`, `cli/tests/run_cli/mcp.rs`); cổng M12B-GATE xanh |
| UC61 | AC-23 | AR-06, AR-132 | PASS | 6 test `ac23_*` (`src-tauri/acc/m12b/ipc.rs`); cổng M12B-GATE xanh |
| UC61 | AC-24 | AR-132, AR-04 | PASS | 14 test `ac24_*` (`src-tauri/acc/m12b/ipc.rs`); cổng M12B-GATE xanh |
| UC61 | AC-25 | AR-60, AR-61, AR-62 | PASS | 4 test `ac25_*` (`src-tauri/acc/m12b/ipc.rs`); cổng M12B-GATE xanh |
| UC61 | AC-26 | AR-04, AR-122, AR-126 | PASS | 12 test `ac26_*` (`ui/tests/acceptance/m12b/card.test.ts`); cổng M12B-GATE xanh |
| UC61 | AC-27 | AR-04 | PASS | 6 test `ac27_*` (`ui/tests/acceptance/m12b/activity.test.ts`); cổng M12B-GATE xanh |
| UC61 | AC-28 | AR-04, AR-132 | PASS | 8 test `ac28_*` (`ui/tests/acceptance/m12b/ask.test.ts`); cổng M12B-GATE xanh |
| UC61 | AC-29 | AR-04, AR-122 | PASS | 11 test `ac29_*` (`ui/tests/acceptance/m12b/settings.test.ts`); cổng M12B-GATE xanh |
| UC61 | AC-30 | AR-121, AR-122, AR-123 | PASS | 11 test `ac30_*` (`engine/tests/i18n_codes/m12b.rs`, `ui/tests/acceptance/m12b/i18n.test.ts`); cổng M12B-GATE xanh |
| UC61 | AC-31 | M4R D45, D46, M8B D12 | PASS | bước gate `fidelity` (4/4 cặp PASS: assistant-light 99,33%/0,966, assistant-dark 99,15%/0,963, settings 98,95–99,07%/0,977–0,980), `responsive` (255 dòng 0 lỗi, 12 dòng MCP mới), `assistant-pairs`, `no-m12b-masks`; vế native (31.e) [manual] |
| UC61 | AC-32 | AR-01, AR-83, AR-131 | PASS | bước gate `regress-*` (M7B engine/app/cli, `sendrook-mcp --features fixture`, M9B, M12A) xanh; `runner masked_read::` 12/12 |
| UC61 | AC-33 | AR-01, AR-03, AR-06, AR-07 | PASS | `cargo test -p sendrook-engine --test layering` 177/177 (gồm `layering m12b::`); bước gate `ttsr-scope`, `m2_model ac30_d`, `acceptance_m2 new_dependencies` |
| UC61 | AC-34 | AR-60, AR-101 | NEEDS-CONFIRM | `gate_run.py M12B-GATE.steps`: 69/70 bước xanh (fmt, clippy all-targets/all-features, `cargo test --workspace`, deny, msrv, UI check/test/acceptance/build, bindings, fidelity, responsive, regress-*). `test-release` đỏ ở 4 lần chạy, mỗi lần một test đo thời gian khác của phase trước (bảng bên dưới); 2 race trong test đã sửa (`47880323`, `6cf02a96`) |
| UC61 | AC-35 | REQUIREMENTS (demo ROADMAP) | NEEDS-CONFIRM | [manual] demo Claude Desktop thật — chưa chạy |

> AC-31 PASS về phần đo được (31.a–d); 31.e (chrome cửa sổ native) [manual] gộp vào lần user xem app (Step 2.6 cùng AC-35).

## NEEDS-CONFIRM (đóng phase có điều kiện)

| AC | Chặn bởi gì | Ai xác nhận | Khi nào / ở đâu | Theo dõi tại |
|----|-------------|-------------|-----------------|--------------|
| AC-35 (a–c) | Cần Claude Desktop thật + tài khoản + keychain OS thật (bridge thật đọc token máy); thư viện bridge/probe/fallback đã PASS tự động (`bridge/tests.rs`, `run_cli mcp::`, `m12b::bridge`) | user | Mở app, bật MCP server, trust W, cấu hình Claude Desktop `{"mcpServers":{"sendrook":{"command":"<đường dẫn sendrook>","args":["mcp"]}}}`, hỏi "list my Sendrook collections, show Post JSON, then send it" | STATE.md Blockers, USER-REVIEW.md M12B |
| AC-34 (bước `test-release`) | Test đo thời gian của phase trước đỏ khi máy tải nặng (load 4–6, nhiều session omp); M12B không đổi code chúng chạy qua | user (chọn đóng có điều kiện 2026-12-18) | Chạy lại `python3 ~/.omp/skills/feature/scripts/gate_run.py agents/planning/sendrook/phases/M12B-mcp-server/M12B-GATE.steps --failed` khi máy rảnh | STATE.md Blockers |
| AC-31.e | Chrome native (vibrancy, đèn giao thông) quanh panel không chụp được bằng script | user | Lúc xem app (`pnpm tauri dev`) | USER-REVIEW.md M12B |
| NC 1–8 (plan) | Mặc định đã áp (keychain bắt buộc, draft chưa lưu, không cửa sổ main → từ chối, 45 s, placeholder CLI, recent ∩ trusted, 32 KiB, không mở mạng) | user | USER-REVIEW.md mục M12B | USER-REVIEW.md |

## Review findings (per dimension)

- **security:** 1 P1 đã fix — `get_request` lộ field auth plugin (che chuyển vào `request_masked`, bỏ bản che riêng của AI; test `masked_read`). P2 đã fix: `sendrook mcp` gửi token tới cổng khi server tắt → chỉ probe khi `enabled`, probe có timeout. P3 đã fix: che trước khi cắt 32 KiB (`LEAK_REACH`), listener trả lời request bị từ chối không giữ body + timeout đọc body 30 s. Còn lại: CLI vẫn đọc token từ keychain khi server tắt (không gửi; bỏ đọc sẽ vỡ `ac22_a`) — chấp nhận.
- **correctness:** không P0/P1. Đã fix: notification version sai không được trả lời qua stdio; probe không treo trên cổng im lặng; bỏ `#![expect]` khung ở `bridge.rs`. Chấp nhận (D58): workspace chưa trust trên app trả `not_found` thay vì `trust_required`. Regression cửa sổ do lazy binding ở T11 đã fix ở go (TC2).
- **convention:** không P0/P1. Đã fix: fixture + responsive cho `McpActivitySheet`/`McpAskAlert`; gom `MCP_SERVER_PORT_MIN`; `VERSION_KEY` một chỗ; bỏ mã AC khỏi comment test. Ngoại lệ ghi Decision: 4 cạnh module engine mới (D56), runtime tokio trong `bridge` (D57). Bản đồ kiến thức + ARCHITECTURE + CHANGELOG + README cập nhật (`7ca7b416`).
- **mutation:** 31 mutation, 26 bị giết; 4 lỗ thật (độ dài Bearer, `mask_text` body send, DELETE session lạ, notification đời mới) đã có test ở CV1–CV3; 1 tương đương (D60).

## Converge rounds

| Round | AC/finding FAIL vào | Task sinh ra | Kết quả |
|---|---|---|---|
| go (cổng lần 1) | 7/70 bước đỏ: regression cửa sổ, test sai spec, pin cũ, mã AC | TC1, TC2, TC3 | cổng 70/70 |
| ship 1 | review 3 lens + mutation: P1 plugin auth, P2 cắt-trước-che, token khi server tắt, fixture UI; P3 | CV1–CV6 | commit `fix:`/`test:` CV1–CV6 |
| ship 2 | cổng: pin màn hình m4r, ảnh fidelity/responsive stale | CV7 | 4/4 fidelity PASS, responsive 255/255 |

## Lệch hợp đồng đã chấp nhận

Xem D56–D60 ở M12B-CONTEXT. Tóm tắt: `workspace_trust_set` trust được root không mở ở cửa sổ nào; `request_masked` trên folder → `export.not_a_request`; client M7B gửi `MCP-Protocol-Version` theo `_meta`; thêm key `assistant-mcp-activity-done`, `settings-assistant-mcp-cli-path`; sheet Activity mount ở `App.svelte`; fidelity vùng `assistant preview` (M12A) SSIM 0,93–0,94 chỉ WARN.

## Test chập chờn dưới tải (có từ trước, không do M12B)

- `acceptance_m1 engine::ac15_g_fifty_changes_one_event` (debounce watcher) — đỏ 2/4 lần chạy cổng ở go, chạy riêng 3/3.
- `acceptance_m1 perf::ac21_b_open_5000_requests_within_budget` (ngân sách 500 ms) — 1,2 s và 1,9 s khi máy tải nặng; chạy riêng 2/3. M12B không đổi đường mở workspace.
- `acceptance_m5a m8a::sio_heartbeat::ac10_a` — race (engine báo pong đã gửi trước khi server ghi frame); đã sửa `47880323`, release 6/6.
- `runner ai_models::ac34_b` — race (history ghi sau khi send trả về); đã sửa `6cf02a96`, release 6/6.
- `acceptance_m5a m7a::session_ws::ac10_f_one_console_entry_per_handshake` — đỏ 1 lần dưới tải; chạy riêng 3/3.
- `perf_load opening_5000_requests_is_within_the_load_budget` (500 ms) — 620 ms dưới tải; chạy riêng 2/3 (lần đỏ 1,56 s).

## Kết luận

33/35 AC PASS, 2 NEEDS-CONFIRM (AC-34 bước `test-release` đỏ do test đo thời gian dưới tải; AC-35 demo Claude Desktop thật), 0 FAIL. Cổng M12B-GATE: 69/70 bước xanh. Đóng phase **có điều kiện** theo lựa chọn của user (2026-12-18).

`phase_gate.py --check verification`: `M12B: PASS 33 · FAIL 0 · NEEDS-CONFIRM 2 → CONDITIONAL`
