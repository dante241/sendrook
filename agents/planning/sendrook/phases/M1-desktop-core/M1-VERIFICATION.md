# M1-VERIFICATION — Desktop core

> ship --auto 2026-11-16. Nguồn: REQUIREMENTS.md + ARCHITECTURE.md (không có đặc tả ngoài) + M1-CONTEXT §✅ AC / §Mệnh đề.
> Review: security · correctness · convention (cross-model: không có model khác — models.toml roles trống). Test: Rust crates · app Tauri · UI, có mutation (Rust 30 phá, app ~12, UI 18 — mọi phá trên code bị bắt, trừ ghi chú ở cột Bằng chứng).
> Lệnh nền vòng 0: `cargo test --workspace --exclude sendrook-app` 294 ✓ / 1 ✗ (perf_load chỉ đạt khi `--release`); engine acceptance `--release` 136 ✓; cli acceptance 8 ✓; `cargo test -p sendrook-app` 14 ✓ 1 ignore + acceptance 9 ✓ 1 ignore; UI `pnpm test` 130 ✓, `test:acceptance` 91 ✓, `pnpm check` 0 lỗi; fmt + clippy `-D warnings` sạch; `cargo deny` ok.

## UC/AC verdicts (sau converge vòng 3)

| UC | AC | Nguồn | Verdict | Bằng chứng |
|----|----|-------|---------|------------|
| UC6 | AC-01 | REQUIREMENTS, AR-20/21/10 | PASS | acceptance_m1 ac01_* ✓; mutation `ops.rs:461` → FAIL ✓ |
| UC6 | AC-02 | REQUIREMENTS, AR-10/53 | PASS | ac02_* ✓ (engine + UI toast Hoàn tác); mutation `undo.rs:11` → FAIL ✓ |
| UC6 | AC-03 | REQUIREMENTS, AR-125/04 | NEEDS-CONFIRM | 03.a–m ✓; kéo-thả index (T27) mutation `Sidebar.svelte:236` → FAIL ✓; item_file không khoá session (T22) mutation `ops.rs:522` → FAIL ✓; refresh trước thao tác item `ops.rs:287` → FAIL ✓. Còn 03.n [manual] |
| UC7 | AC-04 | REQUIREMENTS, AR-04/42 | PASS | ac04_* ✓ (ac04_e siết T33); giữ description/field lạ khi sửa URL (T23) mutation `edit.rs:35` → FAIL ✓; D44 escape giống `compose_url` |
| UC7 | AC-05 | REQUIREMENTS, AR-91/04 | PASS | ac05_* ✓, mutation `curl.rs:302` → FAIL ✓ |
| UC7 | AC-06 | REQUIREMENTS, AR-42 | PASS | ac06_* engine + UI ✓ |
| UC26 | AC-07 | REQUIREMENTS, AR-26/86 | NEEDS-CONFIRM | 07.f `a.bin · 1.2 KB` qua lệnh `workspace_file_size` (T28) — mutation `BodyEditor.svelte:302`, `ops.rs:556/560` → FAIL ✓; multipart giữ tên/Content-Type khi đọc qua symlink (T36) `body.rs:76/82` → FAIL ✓. Còn 07.i [manual] |
| UC27 | AC-08 | REQUIREMENTS | PASS | ac08_* ✓; nhãn nguồn hiển thị có test (T33) — phá nhãn → FAIL ✓ |
| UC8 | AC-09 | REQUIREMENTS | NEEDS-CONFIRM | 09.a–h ✓ (iframe `sandbox=""`, không `{@html}`); 09.i [manual] |
| UC8 | AC-10 | REQUIREMENTS, §13 | PASS | perf_response `--release` 147 ms; dòng UTF-8 lỗi dài vẫn phân trang ≤ 2 MB (T32) mutation `response.rs:234` → FAIL ✓ |
| UC8 | AC-11 | REQUIREMENTS | PASS | ac11_* ✓ |
| UC28 | AC-12 | REQUIREMENTS | PASS | ac12_* ✓ (hồi quy ac12_a do T24 đã sửa c22d2f1) |
| UC29 | AC-13 | REQUIREMENTS | NEEDS-CONFIRM | ac13_* ✓; lưu tab tạm dừng khi đổi workspace (T37) `workspace.ts:150/154` → FAIL ✓; 13.f [manual] |
| UC9 | AC-14 | REQUIREMENTS | NEEDS-CONFIRM | flush URL/body trước gửi/lưu (T25) mutation `App.svelte:80/84` → FAIL ✓; 14.a–h ✓; còn 14.i/j [manual] |
| UC31 | AC-15 | REQUIREMENTS, AR-25 | PASS | T22/T24/T25/T35/T37: watch 15/15, ops 18/18; mutation `drafts.rs:80/83/99/60`, `watch.rs:95`, `workspace.ts:67`, `RequestEditor.svelte:80/101` → FAIL ✓ |
| UC29 | AC-16 | REQUIREMENTS | NEEDS-CONFIRM | settings không đè `recent_workspaces` (T26 + T38 Rust giữ danh sách) mutation `settings.ts:44`, `settings.rs:55` → FAIL ✓; 16.f [manual] |
| UC38 | AC-17 | REQUIREMENTS, AR-120… | NEEDS-CONFIRM | 17.a–g ✓ (ac17_d siết + probe sửa T40, phá fallback en → FAIL ✓); 17.h tự động qua nhãn menu thuần + hook dựng lại (T30, D45) mutation `settings.rs:54`, `menu.rs:12/35` → FAIL ✓; gắn menu thật + đổi ngôn ngữ trực tiếp [manual] |
| UC38 | AC-18 | AR-122, §15 | PASS | ngôn ngữ Settings từ `available` + `Intl.DisplayNames` (T26) mutation `SettingsScreen.svelte:17` → FAIL ✓; parity/no-hardcoded ✓ |
| UC67 | AC-19 | AR-86/26 | NEEDS-CONFIRM | 19.a–h ✓ (`path_outside` 10/10 + symlink treo + đọc đúng path đã kiểm T31) mutation `send.rs:315/329` → FAIL ✓; 19.i chỉ chạy trên Windows — chờ CI `windows-latest` |
| UC32 | AC-20 | REQUIREMENTS, AR-124/62 | NEEDS-CONFIRM | 20.g toast `engine.settings_parse` khi khởi động + không ghi đè file hỏng (T29) + xoá lỗi sau save (T38) — mutation `startup.rs:27/37`, `App.svelte:42`, `settings.rs:59` → FAIL ✓; ac20_f chỉ PASS sau khi bấm Chi tiết (`Toasts.svelte:33` → FAIL ✓); 20.j [manual] |
| UC31 | AC-21 | §13 | PASS | `--release` perf_load 146–216 ms (< 500 ms); debug bỏ qua perf khi không đặt ngân sách (T34) |
| UC28 | AC-22 | ROADMAP, AR-33 | PASS | tls_info 6/6, mutation `tls.rs:56/164` → FAIL ✓ |
| UC6, UC7 | AC-23 | AR-01/02/03/91/112 | PASS | layering + ac23_a (i18n → model khôi phục T39) ✓, deny ok, curl 12/12, format 5/5 |
| UC31, UC32 | AC-24 | AR-60/61/62/84 | PASS | bindings 1, contract 7, ipc 11 ✓; 41 `allow-*` (thêm `workspace_file_size`), không quyền fs/shell |
| UC6, UC7 | AC-25 | REQUIREMENTS, AR-12/53 | PASS | ac25_* ✓ (ac25_d siết T33: chuỗi + vòng đổi tên có lỗi bơm); 25.e Linux Docker ✓ |
| UC31 | AC-26 | §13 | NEEDS-CONFIRM | `startup_ms=<n>` log từ lúc process start (T29) mutation `startup.rs:49`, `lib.rs:149` → FAIL ✓; đo (màn hình khoá): 255–304 ms ấm, 2023 ms lần đầu sau build; footprint 74–82 MB (< 150 MB). Cần đo nguội trên màn hình mở tới lúc gõ được URL bar |

## Review findings (per dimension) — vòng 0 (trạng thái cuối: mọi P1/P2 đã đóng, xem Converge rounds) (per dimension) — còn lại sau vòng 0

- **security**: không P1/P2. P3 TOCTOU AR-86 (→ T31). Ghi nhận (không lỗi): cURL copy mang credential proxy lớp User; `settings.json` quyền mặc định; `response_save` ghi mọi path qua dialog.
- **correctness**: P1 F1/F2 (AC-15 → T22/T24), F3 (AC-14 → T25), F4 (AC-16 → T26); P2 F5 (AC-03 → T27), F6 (đổi workspace lỗi → T24), F7 (AC-04 → T23), F8 (AC-20.g → T29), F9 (AC-03.e → T22), F10 (save trước reload → T22).
- **convention**: fmt/clippy sạch. P2 F1 (AC-18 → T26); F2/F11 mã kế hoạch trong tên test (`ac_NN_*` 334 hàm, `acceptance_m1`, `send_m1.rs`) — trái luật baseline nhưng D25 của plan yêu cầu → cần user quyết (Blockers); F3 acceptance không chạy/lint ở CI (→ T34); F4 CHANGELOG (→ T34). P3: `.serena/` lỡ commit (Blockers), `EngineError::Unimplemented` + `allow(dead_code)` (→ T34), dependency thừa i18n (→ T34), key menu `menu-view`/`menu-help` thừa, AGENTS.md Stack (→ T34), tên menu app `sendrook-app` (→ T30).
- **test**: test nghiệm thu yếu ac17_d, ac25_d, ac15_f, ac04_e, AC-08.b, ac20_f (→ T33); perf đỏ ở debug (→ T34).

## NEEDS-CONFIRM

| AC | Mệnh đề | Chặn bởi | Ai xác nhận | Khi nào / ở đâu | Đã có |
|---|---|---|---|---|---|
| AC-03 | 03.n | cần người thao tác cửa sổ app thật trên macOS (run unattended, màn hình khoá) | user | kiểm tay bản `pnpm -C app/ui tauri build --no-bundle` | mọi mệnh đề tự động của AC-03 PASS (xem bảng verdict) |
| AC-07 | 07.i | cần người thao tác cửa sổ app thật trên macOS (run unattended, màn hình khoá) | user | kiểm tay bản `pnpm -C app/ui tauri build --no-bundle` | mọi mệnh đề tự động của AC-07 PASS (xem bảng verdict) |
| AC-09 | 09.i | cần người thao tác cửa sổ app thật trên macOS (run unattended, màn hình khoá) | user | kiểm tay bản `pnpm -C app/ui tauri build --no-bundle` | mọi mệnh đề tự động của AC-09 PASS (xem bảng verdict) |
| AC-13 | 13.f | cần người thao tác cửa sổ app thật trên macOS (run unattended, màn hình khoá) | user | kiểm tay bản `pnpm -C app/ui tauri build --no-bundle` | mọi mệnh đề tự động của AC-13 PASS (xem bảng verdict) |
| AC-14 | 14.i/j | cần người thao tác cửa sổ app thật trên macOS (run unattended, màn hình khoá) | user | kiểm tay bản `pnpm -C app/ui tauri build --no-bundle` | mọi mệnh đề tự động của AC-14 PASS (xem bảng verdict) |
| AC-16 | 16.f | cần người thao tác cửa sổ app thật trên macOS (run unattended, màn hình khoá) | user | kiểm tay bản `pnpm -C app/ui tauri build --no-bundle` | mọi mệnh đề tự động của AC-16 PASS (xem bảng verdict) |
| AC-17 | 17.h menu thật + đổi ngôn ngữ trực tiếp | cần người thao tác cửa sổ app thật trên macOS (run unattended, màn hình khoá) | user | kiểm tay bản `pnpm -C app/ui tauri build --no-bundle` | mọi mệnh đề tự động của AC-17 PASS (xem bảng verdict) |
| AC-20 | 20.j | cần người thao tác cửa sổ app thật trên macOS (run unattended, màn hình khoá) | user | kiểm tay bản `pnpm -C app/ui tauri build --no-bundle` | mọi mệnh đề tự động của AC-20 PASS (xem bảng verdict) |
| AC-19 | 19.i | đường dẫn kiểu Windows `..\outside` chỉ chạy trên Windows | CI | CI `windows-latest` lần kế | mọi mệnh đề tự động của AC-19 PASS (xem bảng verdict) |
| AC-26 | gõ được URL bar < 1 s khi mở nguội | cần màn hình mở; flush cache cần sudo | user | mở bản release, đọc dòng `startup_ms=` trên stderr | mọi mệnh đề tự động của AC-26 PASS (xem bảng verdict) |

## Converge rounds

- Vòng 1: FAIL AC-03, 07, 14, 15, 16, 17, 18, 20, 26 + finding P2/P3 → T22–T34 (83d01ed..3826254). Nghiệm thu lại: AC-15 còn FAIL (P2-1/P2-2), hồi quy multipart (P2-3), AC-23 hồi quy (T34 bỏ dep i18n → model).
- Vòng 2: T35–T39 → AC-15 PASS, AC-23 PASS; hồi quy mới AC-17 (`ac17_d` probe thiếu dep sau T39).
- Vòng 3: T40 sửa probe → release acceptance xanh.
- Còn mở (P3, không chặn AC): `Translator::diagnostic` chưa có nơi gọi (đã có doc comment); test `ops.rs:287` phụ thuộc thời điểm watcher; guard `loaded &&` ở `RequestEditor.svelte:97` không có test; cửa sổ nhỏ giữa kiểm và ghi khi save (T22).

## Lịch sử vòng 0

14/26 PASS, 9 FAIL (AC-03/07/14/15/16/17/18/20/26), 3 NEEDS-CONFIRM.

## Kết luận

16/26 AC PASS · 0 FAIL · 10 NEEDS-CONFIRM (mệnh đề [manual] cần cửa sổ app thật trên macOS, 19.i Windows CI, số đo AC-26 nguội). Gate cuối tại 6cd0fdc: clippy `--all-features -D warnings` sạch; `cargo test --workspace` 329 ✓; `cargo test --release --workspace --all-features` 483 ✓ 0 ✗; UI 143 ✓ + acceptance 92 ✓, `pnpm check` 0 lỗi; `cargo deny` ok.
`phase_gate.py --check verification`: **M1: PASS 16 · FAIL 0 · NEEDS-CONFIRM 10 → CONDITIONAL**.
Phase done? YES-có-điều-kiện — `--auto` không tự đóng: phase giữ `[~]` tới khi user kiểm tay các mục NEEDS-CONFIRM (hoặc chấp nhận đóng có điều kiện).
