# M12T-VERIFICATION — test-binaries

> Nghiệm thu phase M12T bám AC (M12T-CONTEXT.md, Goal + AC-01…AC-08). Không UC (kỹ thuật), không đặc tả ngoài (nguồn: `M12T-BRIEF.md` + rule `rust-tests`).
> Phạm vi code: `fd00da1f..29accf5b` (go T0–T12 + converge T13). Ship `--auto` 2026-12-20 (unattended `ckit feature run`).
> Cổng: `gate_run.py M12T-GATE.steps` → 37/42 bước xanh, 5 đỏ chỉ do môi trường. Log: `.cache/ckit/gate/M12T-GATE/`.

## Môi trường của các lần chạy (gốc của mọi bước đỏ)

Process `omp` của `ckit feature run` không ở trong phiên launchd (`launchctl managername` → "Could not get manager name"): FSEvents, trustd (`OSStatus -26276`), thông báo OS không tới được. Ship chạy lại `--test acceptance m1::engine::ac15` → 6/8 fail đúng các test watcher (2 test không watcher pass) — cùng kết quả go.

- 207 test fail ở cổng (`evidence/env-fail-gate.txt`). Mọi tên đều thuộc tập đã chứng minh fail ở binary CŨ (engine 84 + 66, `evidence/env-fail-engine*.txt`, 0/150 qua ở binary cũ; app/http/cli/workspace tương tự). Không test nào ngoài tập đó fail.
- Cổng M12B/M12C (2026-12-19) xanh với chính các test này trên máy này ở phiên thường.

## UC/AC verdicts

| UC | AC | Nguồn | Verdict | Bằng chứng |
|----|----|-------|---------|------------|
| — | AC-01 | brief §Mục tiêu, §Acceptance 1; rule rust-tests | PASS | gate `binaries` (engine 5, tổng 24), `guard` (7/7 `test_binaries::`), `acceptance-needs-feature`, `guard-arch`; reviewer correctness: resolver `#[path]`/`mod` khớp file `.d` của rustc cho cả 24 binary, 0 file mồ côi, 0 file nạp 2 lần trong 1 binary. mutation: `crates/workspace/tests/it/main.rs:25-26` bỏ `mod watch;` → `ac01_e_workspace_layout_holds` FAIL nêu `crates/workspace/tests/watch.rs (sendrook-workspace)` ✓; `layering/test_binaries.rs:207` bỏ kiểm `autotests_off` → `ac01_c_missing_autotests_fails` FAIL ✓ |
| — | AC-02 | brief §Ràng buộc 1, §Acceptance 3 | PASS | gate `list-default`, `list-all` (compare 5182=5182, 8215=8215 sau khi bỏ đúng 7 dòng guard mới), `compare-edge`, `ignore-count` (3 = 3). mutation: `m12t.py:163` `if not hits:` → `if False:` → selftest `dropped row` FAIL ✓ |
| — | AC-03 | brief §Ràng buộc 2 | NEEDS-CONFIRM | Xanh: `serial-repeat-engine` (gate 3× + ship 2× 81/81), `serial-repeat-http` (gate 3× + ship 2× 2/2), `isolation-sites` (override 1 chỗ, set_var 2 file, `generate_context!` 3, `unaudited: none`), `cli-port-lock`, `self-exec-one`, `self-exec-runner-git-init`, `self-exec-app-ipc`, `app-acceptance-link`, `no-threads-1`; security review: khoá đủ mọi test serial, không self-deadlock. mutation: `app/src-tauri/tests/ipc.rs:253` filter con sai → cha FAIL (`running 0 tests`) ✓; `runner/git_init.rs:213` bỏ tiền tố `git_init::` → cha FAIL ✓. Chặn: `self-exec-app-rpc-live`, `self-exec-app-m7b-ipc` — test con cần launchd (code đọc: truyền đúng đường đầy đủ `rpc_live::…`/`m7b::ipc::…`, khẳng định `running 1 test` + `1 passed`) |
| — | AC-04 | brief §Ràng buộc 3, 4 | NEEDS-CONFIRM | Xanh: `sample-filters-engine-m12c`, `-app-bindings`, `-auth-purity`, `-i18n-parity`, `-engine-transform-worker`, `nested-cargo-*` (4). Chặn: `sample-filters-engine-m1` (`m1::engine::ac15_*` watcher, `m1::engine::ac20_d` trustd) |
| — | AC-05 | brief §Acceptance 3 | NEEDS-CONFIRM | Xanh: `fmt`, `clippy-all`, `test-i18n`, `deny`. Chặn: `test-workspace`, `test-release-all-features` — chỉ 207 test trong `evidence/env-fail-gate.txt` |
| — | AC-06 | brief §Ràng buộc 3, §Acceptance 4; rule rust-tests | PASS | gate `refs` (1233 file, 351 lệnh), `refs-edge`, `rule-text`, `guard-arch`; bảng 24 hàng `tests.md` khớp `cargo metadata`. Review tìm 2 chỗ sót ngoài tầm `refs` (doc `--test contract`/`--test bindings` trong `run_ipc/mock_ipc.rs`, bullet support-module + hàng "auto-discovered" trong `tests.md`) → converge T13 (`29accf5b`), sau đó `m12t.py refs` exit 0 + rg không còn mẫu cũ. mutation: `.omp/rules/rust-tests.md:37` `--test it` → `--test bindings` → refs exit 1 nêu file:dòng ✓ |
| — | AC-07 | brief §Vấn đề, §Acceptance 2 | PASS | `measure-compare`: real 51.61 → 26.05 s (−49.5 %), đỉnh RSS 5344 → 3770 MB (−29.5 %); `evidence/MEASURE.md` |
| — | AC-08 | brief §Ràng buộc 5 | PASS | `git diff --quiet fd00da1f..29accf5b -- 'crates/*/src' app/src-tauri/src app/src-tauri/build.rs app/ui Cargo.lock Cargo.toml` exit 0; manifest diff chỉ `autotests`/`[[test]]`/`name`/`path`/`required-features`; `--diff-filter=DR` trên thư mục test = 0 |

## Review findings (per dimension)

Cross-model review: không có model khác nhà cung cấp trong `~/.config/ckit/models.toml` (mọi vai dùng cùng model) — chỉ review cùng model.

- **security**: 0 finding. Temp override 1 chỗ, khoá phủ đủ, set_var 2 file giá trị giả, không đụng keychain/data dir thật, `m12t.py` không `shell=True`.
- **correctness**: 0 P1/P2. P3 doc comment `--test contract`/`--test bindings` (`run_ipc/mock_ipc.rs:22`) → **đã fix T13**; P3 `tests.md` hàng "New acceptance suite … auto-discovered" → **đã fix T13**.
- **convention**: P2 F1 (= trên) **đã fix**; P2 F2 `tests.md` bullet support-module còn `#[path = "../acceptance_m3b/common.rs"] mod common;` → **đã fix T13**; P3 F3 self-check của rule báo sai với file lồng → **đã fix T13** (`awk -F/ 'NF==4'`); P3 F5 tên binary cũ trong văn xuôi (`m12c/support.rs:1`, `layering/moved/proto_mqtt.rs:4`, `tests.md` trap tracing) → **đã fix T13**. Còn lại, chấp nhận: F4 `#[expect(clippy::await_holding_lock)]` đặt ở dòng `mod` của gốc serial thay vì từng test (lệch chữ D7, giữ file test không đổi — đúng tinh thần AC-08); F6 vị trí khối `[[test]]` trong manifest không đồng nhất giữa crate (không ảnh hưởng hành vi).
- Ghi chú: engine `serial` chạy ~410 s/lần ở debug (81 test, tuần tự theo khoá) — AC không đặt trần thời gian.

## Converge rounds

- Round 1: T13 (`29accf5b`) — tham chiếu/tài liệu còn trỏ bố cục cũ (AC-06). Verify: `m12t.py refs` exit 0, 4 lệnh `rg` không còn mẫu cũ, `cargo fmt --all --check` xanh. Hồi quy: không đổi code Rust ngoài comment.

## NEEDS-CONFIRM

| AC | Chặn bởi | Ai | Khi/ở đâu | Bằng chứng đã có |
|----|----------|----|-----------|------------------|
| M12T AC-03 | `self-exec-app-rpc-live`, `self-exec-app-m7b-ipc`: test con cần launchd | user | Terminal thường (phiên đăng nhập), máy rảnh | 9/11 bước AC-03 xanh + 2 mutation self-exec FAIL ✓ |
| M12T AC-04 | `sample-filters-engine-m1`: watcher FSEvents/trustd | user | như trên | 5 filter mẫu + 4 nested-cargo xanh |
| M12T AC-05 | `test-workspace`, `test-release-all-features`: 207 test launchd | user | như trên | fmt/clippy/i18n/deny xanh; mọi test đỏ nằm trong `evidence/env-fail-gate.txt` |

Checklist (1 lệnh cho cả 3): từ Terminal.app thường, không job cargo khác:
`python3 ~/.omp/skills/feature/scripts/gate_run.py agents/planning/sendrook/phases/M12T-test-binaries/M12T-GATE.steps --failed` → kỳ vọng 5 bước đỏ thành xanh (42/42). Xanh → `engine_verify TZ` + `engine_advance TZ`, đổi 3 verdict sang PASS, đóng phase.

## Kết luận

5/8 AC PASS, 3 NEEDS-CONFIRM (chỉ môi trường launchd), 0 FAIL. Phase done? YES-có-điều-kiện — `--auto` không tự đóng: ROADMAP giữ `[~]` chờ user chạy lại cổng hoặc chấp nhận đóng có điều kiện.

`phase_gate.py --check verification`: `M12T: PASS 5 · FAIL 0 · NEEDS-CONFIRM 3 → CONDITIONAL`
