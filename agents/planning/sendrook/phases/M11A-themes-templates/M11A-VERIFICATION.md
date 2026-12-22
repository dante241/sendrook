# M11A-VERIFICATION — themes-templates

> Nghiệm thu bám AC. Nguồn chân lý: REQUIREMENTS.md (UC60, UC64) + M11A-CONTEXT.md (AC-01…AC-31, D1–D37). Không có đặc tả ngoài (coverage.py: không có COVERAGE.md).
> Ký hiệu lệnh: `EA` = `cargo test -p sendrook-engine --features acceptance --test acceptance_m5a m11a::`; `RT` = `cargo test -p sendrook-engine --features fixture --test runner`; `UA` = `pnpm -C app/ui test:acceptance tests/acceptance/m11a/<file>`. GATE `M11A-GATE.steps` 37/37 xanh (2026-12-16, sau converge 1); converge 2 chỉ đổi test, chạy lại `templates_api::` 18/18 + `m11a/` 111/111.

## UC/AC verdicts

| UC | AC | Nguồn | Verdict | Bằng chứng (output/SQL/file:line) |
|----|----|-------|---------|-----------------------------------|
| UC60, UC64 | AC-01 | AR-13, AR-60, AR-62, AR-120, AR-122, AR-123 | PASS | model lib `color_theme::`/`templates::` + `EA` `model::ac01_*`, `codes::ac01_e_*`; mutation `color_theme.rs:55` tag → KILLED |
| UC60 | AC-02 | AR-04, AR-84 | PASS | engine lib `themes::parse::` (10) + `EA parse::ac02_*`; mutation `parse.rs:196` không viết thường hex → KILLED |
| UC60 | AC-03 | AR-62, AR-120 | PASS | `themes::parse::` + `EA parse::ac03_*`; mutation `parse.rs:28` `>`→`>=` → KILLED |
| UC60 | AC-04 | AR-84, AR-120 | PASS | `themes::parse::` + `EA parse::ac04_*` (gồm 04.d khoá có trong tokens.css); mutation `MIN_CONTRAST` 4.5→1.0 → KILLED |
| UC60 | AC-05 | AR-84 | PASS | RT `themes_store::ac05_*` (22) + `contrast.test.ts` "dark + Nord" (D35); mutation guard builtin_readonly → KILLED |
| UC60 | AC-06 | AR-22, AR-23, AR-84 | PASS | RT `themes_store::ac06_a–f` + `EA themes::ac06_*`; mutation đánh số "(2)"→3 → KILLED |
| UC60 | AC-07 | AR-23 | PASS | RT `themes_store::ac07_a–d`; mutation kiểm theme đang dùng `==`→`!=` → KILLED |
| UC60 | AC-08 | AR-124 | PASS | RT `themes_store::ac08_a–d`; mutation arg `file_skipped` → KILLED |
| UC60 | AC-09 | AR-84 | NEEDS-CONFIRM | Phần tự động PASS: model `effective_mode` + RT `ac09_b_*` + app `ipc::ac09_c_*` + GATE `native-theme-via-effective-mode`; mutation `color_theme.rs:126` → KILLED. Còn 09.d [manual] title bar native |
| UC60 | AC-10 | AR-04 | PASS | RT `themes_store::ac10_a–c`; mutation thứ tự plugin/file → KILLED |
| UC64 | AC-11 | AR-21, AR-22, AR-23, AR-86, AR-110 | PASS | workspace lib `templates::` (14) + `workspace_fs` (25) + `EA templates::ac11_*`; mutation `!replace` → KILLED; watcher không theo symlink ra ngoài (T15) |
| UC64 | AC-12 | AR-04, AR-127 | PASS | RT `templates_api::ac12_*` + test thứ tự tên≠path (T22); mutation sort theo path và phân biệt hoa thường → KILLED (vòng 2) |
| UC64 | AC-13 | AR-83, AR-120 | PASS | RT `templates_api::ac13_a–e`; mutation lọc credential query → KILLED |
| UC64 | AC-14 | AR-83 | PASS | RT `templates_api::ac14_a–c`; mutation bỏ `drop_headers` → KILLED |
| UC64 | AC-15 | AR-04, AR-20 | PASS | RT `templates_api::ac15_*` (format_version không đổi, amended); mutation bỏ tên → KILLED |
| UC64 | AC-16 | AR-04 | PASS | RT `templates_api::ac16_a–c`; mutation bỏ `row.enabled` → KILLED |
| UC64 | AC-17 | AR-25, AR-21 | PASS | RT `templates_watch::` (6, gồm symlink ra ngoài) + engine `--test watch` (25); mutation bỏ note self-write → KILLED |
| UC60, UC64 | AC-18 | AR-03, AR-60, AR-61, AR-62, AR-84 | PASS | `run_ipc extensions_ipc::` (16) + app `acceptance_m5a m11a::ipc::ac18_*` + `contract`/`bindings`; mutation điều kiện `themes://changed` → KILLED |
| UC60, UC64 | AC-19 | AR-84 | NEEDS-CONFIRM | Phần tự động PASS: `extensions_ipc::ac19_*` + app `m11a::window::ac19_*` + UI `m11a/window.test.ts`, store reload mọi select (T16); mutation không rebind → KILLED. Còn 19.f [manual] chrome native |
| UC60 | AC-20 | AR-04, AR-84 | PASS | vitest `window-look.test.ts` + UA `m11a/theme-apply`; mutation giữ khoá mềm khi more-contrast → KILLED |
| UC60 | AC-21 | AR-04 | PASS | UA `m11a/theme-apply` (8 cửa sổ áp trước reveal, theo `themes://changed`); mutation handler no-op → KILLED |
| UC60 | AC-22 | AR-04, AR-122 | PASS | vitest `settings/color-theme.test.ts` + UA `m11a/settings-theme`; mutation lưu Default thành id → KILLED |
| UC60, UC64 | AC-23 | AR-04, AR-122, AR-126 | PASS | vitest `ExtensionsWindow.test.ts` + UA `m11a/window`; mutation item lạ → theme đầu → KILLED |
| UC60 | AC-24 | AR-04, AR-84, AR-127 | PASS | vitest `components/extensions` + UA `m11a/themes`; mutation Remove cho built-in → KILLED; responsive `extensions-preview` (T18) 0 lỗi |
| UC64 | AC-25 | AR-04, AR-127 | PASS | UA `m11a/templates` (chặt lại theo D37, T23) + responsive `extensions-template`; mutation fallback về theme → KILLED (vòng 2) |
| UC64 | AC-26 | AR-04, AR-122 | PASS | vitest sidebar/palette + UA `m11a/main-templates`; mutation Manage Templates mở `themes` → KILLED |
| UC64 | AC-27 | AR-04 | PASS | vitest kv/body + UA `m11a/snippets`; mutation gửi cả hàng tắt → KILLED |
| UC60, UC64 | AC-28 | AR-121, AR-122, AR-123, AR-126 | PASS | UA `m11a/i18n` (10) + vitest `src/lib/i18n`; vi thống nhất thuật ngữ (T17); mutation vi = en → KILLED (bởi `accept-ui`) |
| UC60, UC64 | AC-29 | AR-126 | PASS | `evidence/fidelity/REPORT.md`: 18/18 cặp gate PASS, `extensions-light` 98.82 %/0.962, `extensions-dark` 98.85 %/0.968; responsive 0 lỗi (gồm preview/template, en+vi). `runner` loại theo D36 |
| UC60, UC64 | AC-30 | AR-03, AR-110 | PASS | GATE `format-version-10`, lock/crates, token-only guard; mutation `CURRENT_FORMAT_VERSION` 10→11 → KILLED |
| UC60, UC64 | AC-31 | REQUIREMENTS | NEEDS-CONFIRM | Phần tự động PASS: `EA demo::ac31_a_b_theme_and_template_demo_flow`. Còn 31.c [manual] app thật (demo ROADMAP) |

## NEEDS-CONFIRM (đóng phase có điều kiện)

Một checklist, kiểm một lần trên bản build `pnpm -C app tauri build` (hoặc `tauri dev`) của HEAD:

| AC | Chặn bởi gì | Ai xác nhận | Khi nào / ở đâu | Theo dõi tại |
|----|-------------|-------------|-----------------|--------------|
| AC-09 | 09.d: title bar, vibrancy và cửa sổ mở sau đó tối khi chọn Nord ở Appearance = Light, không chớp sáng (chrome native, script không chụp được) | user | app thật macOS: Settings › Appearance Light → Theme Nord | STATE Blockers, USER-REVIEW M11A |
| AC-19 | 19.f: cửa sổ Extensions thật: đèn giao thông, vibrancy sidebar, kéo cửa sổ (chrome native) | user | app thật: Window › Extensions | STATE Blockers, USER-REVIEW M11A |
| AC-31 | 31.c: demo ROADMAP trên app thật: Import Theme… → Use Theme → main + Settings + Extensions đổi màu cùng lúc; New from Template "Paginated GET" mở tab; Insert Snippet "Tenant headers" | user | app thật với workspace demo | STATE Blockers, USER-REVIEW M11A |

## Review findings (per dimension)

- **security:** 1 minor: watcher `templates/` theo symlink ra ngoài root + đọc không giới hạn (`crates/engine/src/watch.rs` `file_revision`). Đã sửa ở T15 (kiểm `starts_with(root)`, đọc ≤ `SPEC_FILE_LIMIT + 1`, test symlink). Còn lại: clean.
- **correctness:** 1 major: cửa sổ Extensions so workspace theo tên khi rebind (`app/ui/src/lib/stores/extensions.ts` `followWorkspace`). Đã sửa ở T16. Ghi nhận, không sửa: thứ tự `note_template_write` sau khi ghi (debounce 200 ms làm khe không với tới); 09.d chỉ kiểm bằng grep + manual. Cross-model review: không có model nhà cung cấp khác trên máy (`~/.config/ckit/models.toml` không gán vai nào), reviewer correctness kiêm câu hỏi "AC nào không thỏa".
- **convention:** 4 minor, đã sửa: thuật ngữ vi (T17), fixture + responsive cho sheet xem trước và chi tiết template (T18), helper chờ của test chép (T20), UI chép luật fallback + id mặc định (T19). Re-review vòng 1: 6/6 resolved, không finding mới.

## Converge rounds

| Round | AC/finding FAIL vào | Task sinh ra | Kết quả |
|-------|---------------------|--------------|---------|
| 1 | security watcher symlink; correctness rebind theo tên (AC-19/23/25); convention vi terms (AC-28), fixture sheet (AC-24/25), helper chép, luật fallback (AC-22) | T15–T20, T21 chụp lại | mọi finding fixed; GATE 37/37; fidelity 18/18 |
| 2 | mutation: AC-12 (sort theo tên không đo), AC-25.d (fallback nhận cả theme) | T22, T23 (D37) | cả hai KILLED; mutation 29/29 |

## Kết luận

PASS 28 · FAIL 0 · NEEDS-CONFIRM 3 (AC-09, AC-19, AC-31: phần tự động xanh, còn chrome native/app thật). Mutation 29/29 KILLED sau vòng 2. Phase done? **YES có điều kiện** (NEEDS-CONFIRM như M7A…M10, theo chế độ `--all --auto` của user).
phase_gate --check all (2026-12-16): `M11A: PASS 28 · FAIL 0 · NEEDS-CONFIRM 3 → CONDITIONAL` — đóng có điều kiện theo chế độ `--all --auto` của user (như M7A…M10).
