# M4R-VERIFICATION: ui-redesign

> Nghiệm thu phase M4R bám AC. Nguồn chân lý: REQUIREMENTS.md + M4R-CONTEXT.md (AC-01..AC-33, D45–D55).
> Phase done ⇔ MỌI AC = PASS (NEEDS-CONFIRM → `ship.md` Step 2.6). Còn ≥1 FAIL → phase CHƯA done.
> Vòng 0 (2026-12-10): 3 reviewer read-only (security/correctness/convention) trên `cb4093a..8dae5bf` + 4 tester ở worktree riêng (`.cache/ckit/ship/wt-m4r-{a,b,c,d}`, HEAD `8dae5bf`, mutation từng AC). Test bổ sung của tester đã commit `dbf8fea`. Vòng 1: T46 `c54be10`, T47 `6e93b7a`, T48 `3aaeb5f`, T49 `7ecd99b`, TZ3 `77086f6`; re-review `1ac52d3..7ecd99b`. Vòng 2: T50/TZ4 đang chạy.

## UC/AC verdicts

| UC | AC | Nguồn | Verdict | Bằng chứng |
|----|----|-------|---------|------------|
| UC69 | AC-01 | REQUIREMENTS, PRODUCT | PASS | `pnpm test src/lib/styles` xanh; acceptance tokens `ac01_a..g` PASS; `.g` thêm `cm/highlight.test.ts:139`. Mutation `Sidebar.svelte:661` thêm `var(--color-text)` → unit + `ac01_b/c` FAIL ✓ |
| UC69 | AC-02 | REQUIREMENTS, PRODUCT | PASS | `src/lib/styles/contrast` xanh (ma trận 4.5:1/3:1, prefers-contrast more, `NON_TEXT_EXEMPT` đóng, focus D53); `ac02_a..g` PASS. Mutation `tokens.css:257` tối `--fg-3` → `#98989f` → `ac02_a (dark)`, `ac02_d` FAIL ✓ |
| UC68, UC69, UC9 | AC-03 | REQUIREMENTS, PRODUCT | PASS | appearance.test (inline accent, D55 trắng/đen, focus .38/.5, `--link` độc lập), reduced-motion 0ms, `--s2`×1.25 = 10px; `ac03_a..g` PASS. Mutation `appearance.ts:56` đảo trắng/đen → unit FAIL ✓; acceptance kiểm `--fg-on-accent` bổ sung ở T48 `3aaeb5f` |
| UC69 | AC-04 | REQUIREMENTS, PRODUCT | PASS | ui-consistency + no-hardcoded-style xanh; `ac04_a..f` PASS. Mutation `.empty{}` trong `Sidebar.svelte` → `ac04_a` FAIL ✓ |
| UC69, UC68 | AC-05 | REQUIREMENTS, AR-112 | PASS | `@lucide/svelte` 1.89.0 ghim chính xác; stroke 1.75/2.3; 3 mutation (`Icon.svelte:16` ngưỡng, `<svg>` tay ở TabBar, `name: string`) → FAIL ✓ (unit, `ac05_b/d`, `pnpm check`). Icon DS đi qua kit ở T48; N3 (FolderGlyph) sửa ở T50 |
| UC69 | AC-06 | REQUIREMENTS, AR-122 | PASS | `src/lib/ui src/dev` xanh; ui-kit `ac06_a..h` PASS. Mutation `Button.svelte:21` `type='submit'` → `ac06_a` FAIL ✓ |
| UC32, UC6, UC16 | AC-07 | REQUIREMENTS, AR-62, AR-120, UI-HANDOFF §5 | PASS | `ui/notify.test.ts`, `stores/notify.test.ts`, acceptance `ac07_a..g` xanh. Mutation `commands.ts` bỏ `!textFocused()` → 6 test FAIL ✓ |
| UC6, UC10, UC35 | AC-08 | REQUIREMENTS, AR-12, AR-62, AR-112, UI-HANDOFF §5 | NEEDS-CONFIRM | .a–.h, .j–.l PASS: `tests/trash.rs` 17/17, `trash::ac08_*` 13 ok, `layering::ac08_g`; mutation `workspace/src/lib.rs:561`, `:552` → FAIL ✓. Vòng 0 .g FAIL (`cargo deny` advisories, có sẵn trước phase) → T49 `7ecd99b`: `cargo deny check` advisories/bans/licenses/sources ok. Còn .i [manual] Trash thật của macOS |
| UC6, UC10, UC35, UC14 | AC-09 | REQUIREMENTS, UI-HANDOFF §5 | PASS | acceptance `ac09_a..e` (không Alert, "moved to Trash", restore 1 lần, Clear All hỏi Alert). Mutation `Sidebar.svelte:331` undo rỗng → 2 FAIL ✓ |
| UC10, UC30 | AC-10 | REQUIREMENTS, AR-12, AR-13, AR-60, UI-HANDOFF §5 | PASS | `m4r_model` ac10_a/b, `model::ac10_*` 4 ok, `shell.test.ts ac10_c..e`. Mutation `StatusBar.svelte:73` và bỏ `rename_all` ở `vars.rs` → FAIL ✓ |
| UC9, UC33 | AC-11 | REQUIREMENTS, AR-12, AR-60 | PASS | `ac11_a..f` xanh; 3 mutation (`keysHeld`, `user.rs:129`) → FAIL ✓. Lỗ hổng ghi ⌃E trên macOS (mutation sống) đóng bằng 2 test mới (`dbf8fea`) |
| UC68, UC9 | AC-12 | REQUIREMENTS, AR-61, AR-121, AR-122 | NEEDS-CONFIRM | .a, .c, .d, .e + nửa UI của .b PASS: `tests/menu.rs` 8/8, `menu-bridge` `ac12_b..e`; mutation `menu-bridge.ts:42`, `menu.rs:218` → FAIL ✓. Còn .b (emit Rust) + .f [manual] menu native |
| UC68, UC30 | AC-13 | REQUIREMENTS, UI-HANDOFF §5 | NEEDS-CONFIRM | .a–.f, .h PASS: acceptance `ac13_*`, `chrome.rs` 3, `contract.rs`; mutation `WindowToolbar.svelte:42`, `windows.rs:95`, conf traffic light → FAIL ✓. .g phần browser PASS (bo 12px, lề 7px, backdrop blur). Còn .g [manual] traffic lights/vibrancy/kéo cửa sổ native |
| UC30, UC42 | AC-14 | REQUIREMENTS, UI-HANDOFF §5 | PASS | `ac14_a..e` + `status-bar.test.ts`; mutation `StatusBar.svelte:40`, `:53` → FAIL ✓ |
| UC6, UC38 | AC-15 | REQUIREMENTS, AR-125, UI-HANDOFF §5 | PASS | `ac15_a..j` + `sidebar-m4r.test.ts`; mutation `filter.ts` method, `Sidebar.svelte:615` → FAIL ✓ |
| UC31 | AC-16 | REQUIREMENTS, UI-HANDOFF §5 | PASS | `ac16_a..f` (D52 Location = thư mục cha); mutation `NewWorkspaceSheet.svelte:61` → `ac16_d` FAIL ✓ |
| UC29, UC31 | AC-17 | REQUIREMENTS, AR-25 | PASS | `ac17_a..e` (+ nhãn nút, class preview, `dbf8fea`); mutation `TabBar.svelte:215` → FAIL ✓ |
| UC7, UC29, UC11 | AC-18 | REQUIREMENTS, AR-04, UI-HANDOFF §5 | PASS | `ac18_a..g` + `url-row.test.ts`; mutation `RequestEditor.svelte:440` → `ac18_d` FAIL ✓ |
| UC7, UC26, UC27, UC39, UC13, UC43, UC44 | AC-19 | REQUIREMENTS, AR-04, UI-HANDOFF §5 | PASS | `ac19_a..h` + unit headers/body/auth; mutation `BodyEditor.svelte:262` → `ac19_d` FAIL ✓ |
| UC8, UC28, UC34 | AC-20 | REQUIREMENTS, UI-HANDOFF §5 | PASS | `ac20_a..h` (+ D54 placeholder, `dbf8fea`), D49/D50 unit; mutation `FilterBar.svelte:114`, `BodyView.svelte:406`, `ResponseViewer.svelte:97`, `stores/workspace.ts:125` → FAIL ✓ |
| UC37 | AC-21 | REQUIREMENTS, UI-HANDOFF §5 | PASS | `ac21_a..d` + `console-m4r.test.ts`; mutation `ConsolePanel.svelte:53,101` → `ac21_c` FAIL ✓ |
| UC41, UC12, UC35, UC39, UC13, UC16, UC17, UC66, UC14 | AC-22 | REQUIREMENTS, AR-04, AR-121, AR-122, UI-HANDOFF §5 | PASS | `ac22_a..g` + sheets-m4r, auth-m4r; test Esc của Import thêm ở `dbf8fea`; D48 cookies import/export `app_prefs.rs`. Mutation `CookiesDialog.svelte:46` → `ac22_f` FAIL ✓ |
| UC33, UC9, UC10 | AC-23 | REQUIREMENTS, AR-125 | PASS | `ac23_a..f` + cheatsheet hai cột (`dbf8fea`); mutation `palette-search.ts:15` → `ac23_b/d` FAIL ✓ |
| UC32, UC9, UC38, UC42, UC67 | AC-24 | REQUIREMENTS, AR-61, AR-124, UI-HANDOFF §5 | NEEDS-CONFIRM | .a–.e + D48 PASS: `windows.rs` 41, `ac24_b..e`, settings-window (Decompress, file-change, `dbf8fea`); mutation `windows.rs:742`, `SettingsWindow.svelte:28`, `SettingsScreen.svelte` decompress → FAIL ✓. Còn .f [manual] cửa sổ Settings native |
| UC10, UC11, UC12, UC41 | AC-25 | REQUIREMENTS, AR-04, UI-HANDOFF §5 | PASS | `ac25_a..e` + environments-m4r + `env_extras.rs` 7; Other sources che giá trị dạng credential (T48); local value theo đổi tên (T46). Mutation `ManageEnvironments.svelte:448` → `ac25_c` FAIL ✓; `config.rs:358` sống (tương đương, xem Mutation) |
| UC35, UC36, UC17 | AC-26 | REQUIREMENTS, UI-HANDOFF §5 | PASS | `ac26_a..c` + docs-m4r; mutation `docs-view.ts:96` → `ac26_b_cancelled_save_does_not_export` FAIL ✓ (hộp thoại save native: checklist) |
| UC38 | AC-27 | REQUIREMENTS, AR-121, AR-122, AR-123, AR-126 | PASS | `src/lib/i18n` + `m4/locales.test.ts` + `ac27_a..d` xanh; .e: tester xem `main-vi.png`, không nhãn tràn, main-vi đạt fidelity (98.81/0.963). 3 mutation (em dash, mất key vi, `.tab` width cố định) → FAIL ✓ |
| UC69, UC68 | AC-28 | REQUIREMENTS, PRODUCT | NEEDS-CONFIRM | .a–.e PASS: fixture `ac28_a..d`, evidence `ac28_e`; mutation `fixture.ts:121` → FAIL ✓. .f được AC-33 gác (37/37). Còn .g [manual] cửa sổ native + trạng thái inactive |
| UC6, UC7, UC8, UC9, UC10, UC13, UC16, UC17, UC31, UC33, UC69 | AC-29 | REQUIREMENTS, AR-04, AR-60 | PASS | Vòng 0: `pnpm check` 0 lỗi, unit 1702, acceptance 865, build xanh; fmt, clippy `-D warnings`, `cargo test --workspace --all-features` 2313 passed; import cũ = 0; `ac29_d` ⌘↵/⌘S/paste cURL 1 lần. Cổng toàn bộ chạy lại ở TZ3 `77086f6` xanh |
| UC31, UC27, UC10 | AC-30 | REQUIREMENTS, AR-12, AR-13, AR-60, AR-61, AR-62, AR-120, UI-HANDOFF §5 | NEEDS-CONFIRM | .a–.l PASS: engine `workspaces` 24, `ac30_b..k` 21, app `tests/workspaces.rs` 15; .f theo D48. T46/T47: chỉ path trong danh sách gần đây, xoá secret trước Trash (lỗi ⇒ không đổi), không xoá secret của bản checkout cùng id, reveal bằng `reveal_item_in_dir`. Mutation `workspaces.rs:39`, `:200-204` → FAIL ✓. Còn .m [manual] Finder › Put Back |
| UC31, UC27, UC10 | AC-31 | REQUIREMENTS, AR-04, AR-61, AR-122, UI-HANDOFF §5 | NEEDS-CONFIRM | .a–.i PASS: `workspaces-window` 12/12, unit 12/12 (.i theo D48); capability riêng cho cửa sổ (T47). 3 mutation (`WorkspaceDetail.svelte:45`, `wss-forget`, `App.svelte:523`) → FAIL ✓; fixture `workspace-settings` khớp artboard. Còn .j [manual] cửa sổ Workspaces native |
| UC9, UC31 | AC-32 | REQUIREMENTS, AR-122, AR-124, UI-HANDOFF §5 | PASS | `ac32_a..f` + onboarding 7/7; .g browser: dialog giữa, dim `rgba(0,0,0,.18)`, `alertIn` 1 lần. Mutation `user.rs:32` → FAIL ✓; cổng `shownTab !== null` (mutation sống) đóng bằng test mới `dbf8fea` |
| UC69, UC68 | AC-33 | user 2026-12-10, D45–D47 | PASS | Vòng 0 FAIL: evidence cũ, `compare.py` 0/37 `stale capture` (hash `8dae5bf` khác lúc chụp). TZ3 `77086f6` chụp lại: `compare.py` 37/37 PASS, thấp nhất editor-details-light 98.04%/0.956, auth-types-light SSIM 0.953. Mutation `tokens.css:10` `--bg` → 27/37 FAIL ✓; `--self-test` PASS |
| UC69, UC68 | AC-34 | user 2026-12-10, D59 | PASS | `node tools/fidelity/responsive.js` (T52 `9adab16`, `--check` + src_hash ở TZ4 `a9fbf09`): lần đầu 94 lỗi, sau T51 `74c1bb8` 0 lỗi; TZ7 `41faa6b` chạy lại ở 1024×700, 1285×810, 1600×1000 gồm màn `workspace-switch` → 0 lỗi, `--check` PASS; `--self-test` bắt cả 5 lỗi cố ý |

## Review findings (per dimension)

Cross-model review: không có model khác.

**security** (RevSecurity-2, 0 P1)
- S1 P2 git init trên thư mục có sẵn commit mọi file (D52) → RESOLVED T46 `c54be10`: chỉ init khi thư mục mới/rỗng và không nằm trong work tree, chỉ `git add` file Sendrook ghi + `.gitignore`; cảnh báo `git_not_empty`/`git_inside_repo`.
- S2 P2 `workspaces_reveal` mở/chạy path bất kỳ → RESOLVED T47 `6e93b7a`: kiểm danh sách gần đây + `reveal_item_in_dir`.
- S3 P2 trash xoá secret/cookie của bản checkout khác cùng id → RESOLVED T46.
- S4 P2 `workspaces_trash/move/set_*` nhận path ngoài danh sách gần đây → RESOLVED T47 (test `tests/workspaces.rs:409-455`).
- S5 P3 race `live()` với trash → RESOLVED T46 (khoá slot + kiểm lại).
- S6 P3 cửa sổ settings/workspaces có full quyền → RESOLVED T47 (capability riêng, contract test).
- S7 P3 Other sources lộ giá trị credential → RESOLVED T48 `3aaeb5f` (che `••••` + nút hiện).

**correctness** (RevCorrectness-2, verdict incorrect)
- C1 P1 `reload_on_change=false` ghi đè request không sửa bằng bản cũ → RESOLVED T46 (giữ bản đĩa của request đổi, test đổi A trên đĩa rồi lưu B).
- C2 P2 trash báo lỗi sau khi đã vào Thùng rác → RESOLVED T46 (xoá secret trước, lỗi bin thì trả lại; `ac30` 540-557).
- C3 P2 git init trong repo có sẵn → RESOLVED T46 (như S1).
- C4 P3 `set_local_env_value` không tăng `vars_revision` → RESOLVED T46.
- C5 P3 đổi tên biến mất local value → RESOLVED T46 (`env_extras.rs:230`).

**convention** (RevConvention-2, 0 P1)
- V1 P2 `menu.rs:258,269` `lock().unwrap()` → RESOLVED T47.
- V2 P3 `windows.rs:112` `expect` → RESOLVED T47.
- V3 P3 `status-bar.test.ts:29` assert không thể đỏ → RESOLVED T48.
- V4 P3 key ftl không dùng → RESOLVED T48 (xoá en + vi).
- V5 P3 icon vẽ tay trong `dev/DesignSystem.svelte` → RESOLVED T48, trừ FolderGlyph (N3 → T50).
- V6 P3 chú thích "toast" cũ → RESOLVED T48.
- V7 P3 mã plan trong code/test → RESOLVED T48 (`cookies.ts`, `tabbar-session.test.ts`, `import-report-r2.test.ts`, `compare.py`/`capture.js` nhận `--evidence`). Không sửa: tên file `*-m4r.test.ts`, vì plan không liệt kê và 44 file unit cũ cùng quy ước.
- V8 P3 `BodyView.svelte:609-614` glyph `‹ ›` → không sửa, hợp lý theo D45 (mockup `Main.dc.html:341` vẽ đúng glyph này).

**Re-review vòng 1** (ReReview1, `1ac52d3..7ecd99b`): 19/19 finding RESOLVED hoặc không sửa có lý do, 0 P1/P2 mới, age 0.12 → 0.13 tương thích định dạng. 4 P3 mới, tất cả → T50:
- N1 `workspace.not_recent` dựng tay ngoài `ERROR_CODES` → `EngineError::WorkspaceNotRecent`.
- N2 trash coi `Locked` là "không có gì để xoá" cả khi keychain tạm lỗi → chỉ khi store là file age.
- N3 `DesignSystem.svelte:87,527` FolderGlyph không qua `<Icon>`.
- N4 không test giải mã file age 0.12 → fixture nhỏ + test.

## Mutation

| Nhóm | AC | Mutation bị bắt | Sống | Ghi chú |
|------|----|-----------------|------|---------|
| A | AC-01..06, 27, 28, 33 | 13 | 0 | AC-33: `--bg` sáng đổi → 27/37 |
| B | AC-07..12, 30..32 | 17 | 2 → 0 | ⌃E macOS (`shortcuts.ts:103`) và cổng onboarding `shownTab` sống, đóng bằng test mới `dbf8fea` |
| C | AC-13..21, D49 | 16 | 0 | 3 mutation chỉ unit bắt (proxy không scheme, method chính xác, focus dòng 101 có handler unmount bù) |
| D | AC-22..26, 29, D48 | 7 | 1 | `config.rs:358` |

Tổng 53 mutation bị bắt. Mutation sống `crates/engine/src/config.rs:358` (bỏ xoá giá trị secret khi duplicate env) là mutant tương đương: loader `crates/workspace/src/lib.rs:784 scrub_secrets` luôn làm rỗng giá trị secret khi đọc, và bản trong keychain được assert không tồn tại (`env_extras.rs:108`), nên hành vi người dùng thấy không đổi.

## NEEDS-CONFIRM

Checklist cho user (máy macOS, bản `cargo tauri dev` hoặc app đã đóng gói). User đã review app thật nhiều vòng (2026-12-10/11) và cho đóng phase ("ok chạy đi") nhưng chưa trả từng mục dưới đây → các AC này giữ NEEDS-CONFIRM, phase đóng có điều kiện (ghi ở STATE Blockers). Mục không thuộc AC NEEDS-CONFIRM (AC-16, 22, 26, 27) chỉ xác nhận phần native của AC đã PASS.

| AC | # | Ai xác nhận | Thao tác | Kết quả mong đợi |
|----|---|-------------|----------|------------------|
| AC-08 | 1 | user (macOS) | Mở workspace mẫu, xoá request `Login` trong sidebar, mở Finder › Thùng rác; rồi bấm Undo trên status bar | `login.req.yaml` nằm trong Thùng rác, không có hộp hỏi quyền Automation, không tiếng Finder; Undo đưa request về cây |
| AC-12 | 2 | user (macOS) | Focus một cửa sổ chính, chọn menu Request › Duplicate; rồi nhấn ⌘D; mở cửa sổ thứ hai và lặp lại; đổi ngôn ngữ sang vi | Mỗi thao tác nhân bản đúng 1 lần, chỉ cửa sổ đang focus phản ứng; sau khi đổi vi, menu File hiện "Tệp" |
| AC-13 | 3 | user (macOS) | Mở cửa sổ chính, xem góc trên trái; kéo cửa sổ bằng vùng trống của hàng toolbar (D62); chuyển sang app khác rồi quay lại | Đèn giao thông trong đầu sidebar nổi; sidebar vibrancy; kéo vùng trống hàng toolbar di chuyển được cửa sổ |
| AC-24 | 4 | user (macOS) | Nhấn ⌘, ; nhấn ⌘, lần nữa; đổi Appearance Light/Dark trong Settings | Settings là cửa sổ macOS riêng có title bar native; lần hai chỉ focus lại; chrome đổi sáng/tối theo |
| AC-28 | 5 | user (macOS) | Mở cửa sổ chính, click sang app khác rồi click lại | Mất focus: đèn giao thông xám, sidebar/toolbar inactive; quay lại trở về bình thường |
| AC-28 | 6 | user | Mở `evidence/REVIEW.md`, xem từng ảnh cạnh `docs/design/sendrook-ui/screens/<Artboard>.png` | Mỗi màn khớp artboard (cổng AC-33 37/37; các khác biệt có chủ ý D56–D75 có vùng che ghi lý do) |
| AC-30 | 7 | user (macOS) | Workspace Settings, chọn workspace đang đóng › Move Workspace to Trash… › xác nhận; Finder › Thùng rác › Put Back | Thư mục về chỗ cũ; secret và cookie jar đã xoá; workspace không còn trong Recent |
| AC-31 | 8 | user (macOS) | Chọn Manage Workspaces… (popover workspace, D75) hoặc File › Workspace Settings…; lặp lại | Cửa sổ macOS riêng, sidebar vibrancy, đèn giao thông trong sidebar; lần hai focus lại cửa sổ cũ |
| AC-26 | 9 | user (macOS) | Docs của collection › Export…; lần một Cancel, lần hai chọn nơi lưu | Panel Save native; Cancel không ghi file; lần hai tạo file Postman JSON |
| AC-22 | 10 | user (macOS) | Cookies › Export…, lưu; Import JSON… chọn chính file đó; thử Cancel | Panel Open/Save native; Export ghi toàn bộ jar; Import thêm cookie theo key; Cancel không đổi gì |
| AC-16 | 11 | user (macOS) | New Workspace… tên mới trong thư mục cha trống, bật "Create a Git repository" và ".gitignore"; `git -C <thư mục> log --stat`, `cat .gitignore` | Đúng 1 commit đầu chỉ chứa file Sendrook tạo + `.gitignore`; `.gitignore` có `.sendrook/` và `.env` |
| AC-27 | 12 | user | Đổi ngôn ngữ sang Tiếng Việt, xem status bar, tab mục, sidebar, Settings | Không nhãn tiếng Việt nào tràn hàng hoặc bị cắt mất chữ không có "…" (cổng AC-34 đã kiểm `main-vi` ở 3 cỡ) |

## Converge rounds

| Round | AC/finding FAIL vào | Task sinh ra | Kết quả |
|-------|---------------------|--------------|---------|
| 0 | AC-08 (.g `cargo deny` advisories), AC-33 (evidence cũ 0/37); review: C1 P1, S1–S4/C2–C3/V1 P2, P3 còn lại | T46–T49, TZ3 | 25 AC PASS, 2 FAIL (AC-08, AC-33), 6 NEEDS-CONFIRM |
| 1 | T46 `c54be10`, T47 `6e93b7a`, T48 `3aaeb5f`, T49 `7ecd99b`, TZ3 `77086f6`; test tester `dbf8fea` | re-review: N1–N4 (P3) | AC-08.g PASS (`cargo deny check` 4/4 ok), AC-33 PASS (37/37); 19/19 finding xử lý; 0 FAIL |
| 2 | N1–N4 | T50 `ab6598c` | N1–N4 xử lý (secret giữ khi keychain lỗi, fixture age 0.12, `WorkspaceNotRecent`, icon DS); gác bởi TZ4 |
| 3 | user xem app thật: trạng thái chọn mờ (1.05–1.89:1), tiêu đề toolbar trùng tab, ô đổi tên trắng trên trắng, tab cắt chữ; logo mới | T51 `74c1bb8`, T52 `9adab16`, T53 `01696da`, T54 `7238936`, TZ4 `a9fbf09` | D56–D61, AC-02.h, AC-13.b/h, AC-34 mới; 37/37, responsive 0, cổng đầy đủ xanh |
| 4 | user: dải toolbar trống, status bar đơn điệu | T55 `e456c9a`, T56 `af89e47`, TZ5 `b78bcc4` | D62–D64 (toolbar một hàng, status bar màu, so mockup theo vùng + WARN); 37/37, responsive 0 |
| 5 | user: 4 kiểu chọn khác nhau, xám tối, cụm nút góc phải, sidebar nhiều khoảng trống; phiên ckit báo rò `sendrook-*` 13,2 GB | T57 `4b7620b`, T58 `55b59e2`, TZ6 `1ac875c` | D65–D70; file tạm 12 → 0 sau `cargo test`; 37/37, responsive 0, cổng đầy đủ xanh |
| 6 | user: cửa sổ bị cuộn, giật khi đổi request, thụt lề, màu method, quản lý workspace kiểu Postman | T59 `27666aa`, T60 `9a557b6`, TZ7 `41faa6b` | D71–D75; 37/37 (thấp nhất auth-types-light 98.03/0.953), responsive 0, fmt/clippy/test/deny/check/unit 1764/acceptance 887/build xanh, `sendrook-*` 0 → 0 |

## Kết luận

27/34 PASS · 7 NEEDS-CONFIRM (AC-08, 12, 13, 24, 28, 30, 31: chrome/Trash native macOS, chờ user kiểm tay) · 0 FAIL. Vòng converge 4–6 vượt giới hạn 3, user cho phép (D64). Phase đóng có điều kiện.

phase_gate: CONDITIONAL — PASS 27 · FAIL 0 · NEEDS-CONFIRM 7 (`phase_gate.py --phase M4R --check verification`, 2026-12-11)
