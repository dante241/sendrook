# M13-VERIFICATION — distribution

> Nghiệm thu phase M13 bám AC. Nguồn chân lý: `REQUIREMENTS.md` UC25 + `M13-CONTEXT.md` (Goal, AC-01…AC-17, mệnh đề, Decisions D1–D30).
> Phạm vi code: `136e2fd1..dedfa148` (local, chưa push). Cổng `M13-GATE.steps` 50/50 xanh qua `engine_verify TZ`; engine 19/19 task, 17/17 AC có evidence `verify:TZ`.

## UC/AC verdicts

| UC | AC | Nguồn | Verdict | Bằng chứng |
|----|----|-------|---------|-----------|
| UC25 | AC-01 | D3 | PASS | `crates/model/tests/update_settings.rs` (`ac01_*`), cổng `model-update-settings` |
| UC25 | AC-02 | D3, D6 | PASS | `app/src-tauri/tests/acceptance_m5a/m13/launch.rs` (`ac02_*`), cổng `accept-m13` |
| UC25 | AC-03 | D3, AR-101 | PASS | `acceptance_m5a/m13/privacy.rs` (`ac03_*`); review bảo mật: chỉ 1 endpoint https, không body/query |
| UC25 | AC-04 | D6, D7 | PASS | `m13/check.rs`, `run_ipc/update_ipc.rs`, `contract.rs` (`ac04_*`) |
| UC25 | AC-05 | D6, D9 | PASS | `m13/install.rs` (`ac05_*`); chữ ký kiểm trước khi trả bytes (plugin `updater.rs:902`) |
| UC25 | AC-06 | D7 | PASS | `app/ui/src/lib/components/update/UpdateSheet.test.ts`, `stores/update.test.ts`; sửa ship: `checkNow` không chạy khi đang tải |
| UC25 | AC-07 | D7 | PASS | `menu.rs`, `commands.test.ts`, `m2/palette.test.ts`; phần focus `main` là mệnh đề [manual] (D23), đã thấy trên app thật ở go |
| UC25 | AC-08 | D3 | PASS | `settings/updates.test.ts` |
| UC25 | AC-09 | D7, D26, D27 | PASS | `update-light` 99,51 % pixel / SSIM 0,989 (`evidence/fidelity/REPORT.md`); responsive 6/6 hàng 0 lỗi |
| UC25 | AC-10 | D1, D4 | PASS | `distribution.rs` (`ac10_*`), `cargo deny` xanh |
| UC25 | AC-11 | D4, D15, D28 | NEEDS-CONFIRM | PASS phần trong tầm: `evidence/codesign.txt`, `evidence/plugin-jit.txt` (ký ad-hoc + 2 entitlement JIT, plugin chạy); app 99 MB, dmg 31 MB. Chặn ngoài: đối chứng thiếu entitlements cần Mac bật SIP; notarize cần chứng chỉ |
| UC25 | AC-12 | D10, D17, D30 | PASS | `tools/release/test_acceptance.py` 42/42, `actionlint` exit 0; sửa ship: `tauriScript` chạy từ `projectPath`, check-tag tag được push |
| UC25 | AC-13 | D5 | PASS | `test_release.py` (`test_ac13_*`), cổng `cli-package` |
| UC25 | AC-14 | D5, D22, D29 | PASS | cổng `formula-brew`: `brew style` + `brew audit --strict` trên tap scratch; cài từ tap thật là mệnh đề [manual] sau release |
| UC25 | AC-15 | D19 | PASS | cổng `workspace-metadata`, `cargo-install` |
| UC25 | AC-16 | D11 | PASS | `RELEASING.md` liệt kê 11 secret workflow đọc (review correctness) |
| UC25 | AC-17 | D2, D21 | PASS | `evidence/secret-audit.md`: gitleaks 55 match, tất cả fixture; không BLOCK |

## Review findings (per dimension) — đã fix / còn lại

| Dim | Sev | Finding | Trạng thái |
|-----|-----|---------|-----------|
| correctness | P0 | `tauriScript: pnpm -C app/ui tauri` chạy trong `projectPath: app` → `app/app/ui` không tồn tại, mọi job `app` hỏng | fixed `dedfa148` (D30) |
| correctness | P1 | `meta` chỉ check tag tự tính từ version, không bao giờ so với tag được push | fixed `dedfa148` (D30) |
| correctness | P2 | `checkNow` khi đang tải đặt lại phase, mở khoá Install lần 2 | fixed `dedfa148` |
| correctness | P2 | `update-check.json` ghi bằng `fs::write`, không atomic | còn lại — file hỏng chỉ gây thêm 1 lần kiểm |
| security | P2 | `WINDOWS_CERTIFICATE` ở env cấp job; checkout giữ `persist-credentials` | còn lại — hardening, AC-12.d đạt |
| convention | P2 | mã `(M13 T15)` trong `.gitignore` | fixed `dedfa148` |
| convention | P2 | `(D14)` trong comment `App.svelte`; `setAutoCheck` lặp; updater dep theo cfg target; `modules/ui.md` thiếu dòng update | còn lại — không ảnh hưởng hành vi |

Security: PASS. Convention: PASS. Correctness: PASS sau converge round 1.

## NEEDS-CONFIRM (đóng phase có điều kiện)

| Mục | Chặn bởi | Ai xác nhận | Khi nào / ở đâu |
|-----|---------|-------------|-----------------|
| Notarize dmg (Developer ID) + Gatekeeper; ký msi + SmartScreen (AC-11.e) | chưa có chứng chỉ Apple/Windows | user | lần release thật |
| AC-11.g nửa đối chứng: binary không entitlements → JIT bị chặn (W11/D28) | máy này tắt SIP | user / runner GitHub macOS | lần chạy workflow đầu |
| W12: formula đẩy lên tap khi Release còn nháp → 404 tới khi publish | quyết định quy trình | user | trước release đầu |
| Tap `dante241/homebrew-tap` + `HOMEBREW_TAP_TOKEN` thật (AC-14 [manual]) | repo tap chưa có | user | trước release đầu |
| Sao lưu `~/.tauri/sendrook.key` + mật khẩu (xoay mật khẩu nếu từng lộ trong log) | thao tác ngoài repo | user | trước release đầu |

## Converge rounds

| Round | AC/finding FAIL vào | Task sinh ra | Kết quả |
|-------|--------------------|-------------|---------|
| 1 | AC-12 (P0 tauriScript, P1 tag check), AC-06 (P2 download) | sửa trực tiếp trong ship (1 commit `dedfa148`) | `test_*.py` 42/42, actionlint ok, vitest update 33/33, `pnpm check` 0 lỗi |

## Kết luận

16/17 AC PASS, 1 AC NEEDS-CONFIRM (AC-11: đối chứng SIP + notarize), 0 FAIL; 5 mục chờ user ở bảng NEEDS-CONFIRM. Phase done? **YES, có điều kiện**.

`phase_gate.py --check all`: `M13: PASS 16 · FAIL 0 · NEEDS-CONFIRM 1 → CONDITIONAL` — đóng có điều kiện (ship.md Step 2.6).
