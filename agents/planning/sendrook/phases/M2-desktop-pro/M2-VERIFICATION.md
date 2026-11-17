# M2-VERIFICATION — desktop-pro

> Nghiệm thu phase M2 bám AC. Nguồn chân lý: REQUIREMENTS.md + M2-CONTEXT.md.
> Phase done ⇔ MỌI AC = PASS (NEEDS-CONFIRM → `ship.md` Step 2.6). Còn ≥1 FAIL → phase CHƯA done.
> Kết quả cuối sau converge 3 vòng (2026-11-17). Vòng 0: 3 reviewer (security/correctness/convention) + 3 tester (crates / app Tauri / UI, mutation từng AC) trên `4c3133b..88cb76e`; test bổ sung commit `426c1b7..e7821b7`. Cross-model review: không có model khác (models.toml roles trống).

## UC/AC verdicts

| UC | AC | Nguồn | Verdict | Bằng chứng (output/SQL/file:line) |
|----|----|-------|---------|-----------------------------------|
| UC33 | AC-01 | REQUIREMENTS, AR-125, AR-127 | PASS | Converge T28 (dd4baf7): khớp đúng nhiều từ xếp theo tier của cụm liên tiếp; `ac01_b_multi_word_exact_name…` ✓; mutation fix → FAIL ✓ (re-test UI) |
| UC33 | AC-02 | REQUIREMENTS, AR-04 | PASS | `pnpm -C app/ui test src/lib/commands src/lib/components/palette` + acceptance m2 palette ✓; mutation executeCommand → FAIL ✓ |
| UC33 | AC-03 | REQUIREMENTS, AR-122 | PASS | T28: gợi ý `app-tabs-empty` từ `effectiveBindings`, ẩn khi không binding; ShortcutEditor keydown modifier không báo lỗi, keyup báo `shortcut_invalid`; acceptance `keyboard ac03_ac04_f…` + unit `ac03_e_a_modifier_keydown…` ✓; mutation → FAIL ✓ |
| UC33 | AC-04 | REQUIREMENTS, AR-12, AR-62 | PASS | `cargo test -p sendrook-engine --test settings_revision` + `pnpm test src/lib/stores` ✓; CAS dưới 1 lock (security review); mutation revision → FAIL ✓ |
| UC33 | AC-05 | REQUIREMENTS | PASS | unit + acceptance perf: warm-up + median 5 mỗi query trước p95 (T28, f770348), ngưỡng 50 ms giữ; 5/5 ở load 15–16; mutation chậm 60 ms/lần → FAIL ✓ |
| UC34 | AC-06 | REQUIREMENTS, AR-44, AR-04 | PASS | `cargo test -p sendrook-engine --test transform` ✓; mutation → FAIL ✓ |
| UC34 | AC-07 | REQUIREMENTS, AR-34 | PASS | `--test transform` ✓; flake ac07_e gốc ở helper test (`ps` qua pipe kế thừa bởi worker, macOS) → sửa 8b93ee4: 0/90 lỗi dưới tải; mutation → FAIL ✓ |
| UC34 | AC-08 | REQUIREMENTS, AR-44, AR-34 | PASS | T24 (6350b34): diff trên dòng logic (`logical_lines`), chỉ cắt khi dựng trang; `ac08_c_long_line_changed_by_one_byte…` ✓; mutation `transform.rs:678` → FAIL ✓. P3 còn lại: dòng > 1 trang không có cờ truncated |
| UC34 | AC-09 | REQUIREMENTS, AR-04, AR-122 | PASS | `pnpm test src/lib/components/viewer` + acceptance m2 response-tools ✓; mutation FilterBar → FAIL ✓ |
| UC34 | AC-10 | REQUIREMENTS, AR-122, AR-126 | PASS | `pnpm test src/lib/components/layout src/lib/components/editor` + acceptance split ✓; mutation → FAIL ✓ |
| UC34 | AC-11 | REQUIREMENTS, AR-44 | PASS | `cargo test --release -p sendrook-engine --test perf_transform` 4/4 ✓ + viewer tests ✓ |
| UC35 | AC-12 | REQUIREMENTS, AR-20…AR-26, AR-83, AR-110 | PASS | T22 (8d94aeb): slug mồ côi bị bỏ qua; `ac12_e_saving_example_never_overwrites_orphan_files` ✓; mutation `workspace/src/lib.rs:497` → FAIL ✓ |
| UC35 | AC-13 | REQUIREMENTS, AR-10, AR-12, AR-21, AR-25, AR-86 | PASS | T22: undo xoá folder ghi cây trước rồi trả body, giữ entry tới khi xong (retry được); duplicate copy body trước YAML; `ac_13_c_folder_delete…`, `ac_13_c_failed_body_restore_keeps_undo…`, `ac_13_d_…`, `ac13_f_renaming…` ✓; mutation `ops.rs` restore order / `:637-640` / `lib.rs:912` → FAIL ✓ |
| UC35 | AC-14 | REQUIREMENTS | PASS | `pnpm test src/lib/components/examples` + acceptance examples ✓; mutation → FAIL ✓ |
| UC36 | AC-15 | REQUIREMENTS | PASS | `cargo test -p sendrook-model -p sendrook-workspace -p sendrook-engine` (descriptions) ✓; mutation → FAIL ✓ |
| UC36 | AC-16 | REQUIREMENTS, AR-84 | NEEDS-CONFIRM | Phần tự động PASS: `renderMarkdown` sanitize ✓; contextmenu/auxclick trên link bị chặn (`docs.test.ts ac16_e…`), guard `windows::navigation_allowed` (app origin, blob cùng origin, `about:srcdoc`/`about:blank`; từ chối ngoài) `ac16_f_webviews_navigate…` ✓, mutation → FAIL ✓ (T27 a53ea01, T31 8d83f7c). Chặn ngoài tầm: MockRuntime bỏ handler điều hướng → việc đăng ký plugin `navigation-guard` + preview HTML `srcdoc` còn hiện chỉ kiểm được trên app thật |
| UC36 | AC-17 | REQUIREMENTS | PASS | `cargo test -p sendrook-engine --test docs` + docs UI ✓; test mới AC-17.g (e7821b7) |
| UC37 | AC-18 | REQUIREMENTS | PASS | `--test console` ✓; AC-18.k perf mới (ignored, release): median 88 µs < 500 µs |
| UC37 | AC-19 | REQUIREMENTS, AR-72, AR-83, AR-44 | PASS | T23 (183d2de): `finish` scrub bí mật đã biết khỏi `entry.url` + `sent.url`; `ac19_c_…entry_and_sent_urls` ✓; mutation `console.rs:171`/`:216` → FAIL ✓ |
| UC37 | AC-20 | REQUIREMENTS | PASS | `--test console` + acceptance_m2 ✓; test lag mới `a_lagged_forwarder_still_delivers_the_current_revision` (dcecf57) fail 6/6 khi phá `Lagged => break` |
| UC37 | AC-21 | REQUIREMENTS | PASS | T28: `loadDetail` tải lại chi tiết entry đang chọn khi summary đổi; `ac21_d_the_selected_detail_follows…` ✓; mutation → FAIL ✓ |
| UC37 | AC-22 | REQUIREMENTS, AR-126 | PASS | tabs/sidebar/common + acceptance keyboard ✓ (acceptance AC-22.e yếu hơn unit — P3) |
| UC37 | AC-23 | REQUIREMENTS, AR-122, AR-123 | NEEDS-CONFIRM | axe 0 violation ✓ (`src/lib/a11y` + acceptance a11y); AC-23.e (VoiceOver/NVDA), AC-23.f (bàn phím toàn app) [manual] |
| UC37 | AC-24 | REQUIREMENTS, AR-126 | NEEDS-CONFIRM | `pnpm test src/lib/styles` contrast ✓; AC-24.f (sidebar trong suốt trên wallpaper sáng/tối) [manual] |
| UC58 | AC-25 | REQUIREMENTS, AR-50, AR-53, AR-10 | PASS | `cargo test -p sendrook-engine --test sessions` ✓ + D57 shared/refresh đúng (correctness review) |
| UC58 | AC-26 | REQUIREMENTS, AR-84, AR-60, AR-61 | NEEDS-CONFIRM | Phần tự động PASS: cửa sổ mới hiện tab ban đầu (T26 0094b26; `ac26_b`, `ac26_g`, `ac29_c`, mock không còn che), detach đăng ký transfer trước khi dựng cửa sổ (T31; `ac28_b_a_target_booting_during_its_build…` 0476fae); mutation `windows.rs:605` → FAIL ✓. Còn AC-26.h [manual] titlebar overlay/vibrancy cửa sổ phụ |
| UC58 | AC-27 | REQUIREMENTS, AR-10, AR-61, AR-62 | NEEDS-CONFIRM | `--test windows` + acceptance_m2 ✓ (tab_not_owned, event đúng cửa sổ); AC-27.i [manual] |
| UC58 | AC-28 | REQUIREMENTS, AR-10 | NEEDS-CONFIRM | Phần tự động PASS: detach end-to-end Rust (`ac28_b_detach_end_to_end…`), handover lỗi/trễ đóng + release đích (`ac28_d_a_target_that_cannot…`, `ac28_d_a_late_ready_that_beats_the_expiry_timer…` 0476fae), pinned theo tab (T31), acceptance AC-28.e/f đo thật flush + thả trong cửa sổ; Escape khi kéo (unit jsdom); mutation → FAIL ✓. Còn AC-28.g [manual] kéo tab ra cửa sổ mới + Escape khi kéo native (WebKit có giao keydown không — review C2-1) |
| UC58 | AC-29 | REQUIREMENTS, AR-12, AR-22, AR-23 | PASS | T25/T32: field lạ cửa sổ/tab giữ qua round-trip và qua ghi của UI, pane lạ → mặc định (`m2_model ac29_…`, `ac29_b_a_write_keeps…`); T26/T31/T34: hỏi khi đóng chỉ draft không cửa sổ nào khác hiện, tab mở đầu thôi tính khi đã lưu, mở workspace thường không ghi local.yaml (`ac29_e_*` Rust + UI) ✓; mutation `settings.rs:306`, `windows.rs:358/382/430`, `desktop.rs` → FAIL ✓ |
| ALL | AC-30 | REQUIREMENTS, AR-05, AR-60, AR-100, AR-112 | NEEDS-CONFIRM | TZ2 VERIFIED @5b73fa6: fmt, clippy -D warnings, `cargo test --workspace`, app acceptance (m1 10, m1b 20, m2 116), engine acceptance_m1 136, release perf_transform/perf_response (229.9 ms)/console perf, UI check/test 713/acceptance 420/build, `cargo deny` ✓. T33 (5b73fa6): `ac21_a` — watcher dựng ngoài thread async (bug thật, có từ trước M2), mutation → FAIL 3/3 ✓; `perf_response` đo budget ở release (AC-10.b M1). Còn AC-30.g [manual] mở nguội < 1 s + RAM < 150 MB với 2 cửa sổ |
| UC68, UC69 | AC-31 | REQUIREMENTS (UC69), user 2026-11-17 (D58) | PASS | T35–T41 (`d27e560..a9bfda0`). a: `editor.test.ts::send_button_commits_url_then_sends_and_cancels` (lưu URL → 1 `request_send`, Cancel → 1 `request_cancel`, title có phím tắt). b: `design-polish.test.ts` (`.pane-header` = `--size-pane-header`, cả `url-bar` lẫn dòng status), đo fixture `viewer` 44 px cả hai, cùng y. c: `Segmented` (`primitives.test.ts`: roving tabindex + phím mũi tên/Home/End) cho Pretty/Raw/Hex, Edit/Preview, Table/Bulk. d/e/f: guard `ui-consistency.test.ts` (cấm `.note`/`.empty` ngoài `EmptyState`, nhóm toggle tự làm ngoài `Segmented`, `<table>` thiếu `data-table`, `button.link`; fixture phải-fail + 8 mutant đỏ); console bỏ cỡ chữ riêng; cột Sent cùng x (968 px), dòng header tự động thẳng cột (333/449 px). g: 1 hàng công cụ body, filter ở đáy có số dòng (`filter.test.ts` ac09_b), pill status không đậm. h: chấm Body/Docs (`request-tabs.test.ts`). i: ảnh 12 màn light+dark + tiếng Việt `evidence/ui-consistency/{sheet-light,sheet-dark,vi-main-light,vi-main-dark}.png`. Cổng: UI check 0 lỗi, test 790, acceptance 426, build ✓ @a9bfda0; TZ3 (UI + Rust đầy đủ) ✓ @8428b2e. Review 3 chiều: security không có phát hiện; 2 P1 + 7 P2 đã sửa ở T41 |

## NEEDS-CONFIRM (đóng phase có điều kiện)

| AC | Chặn bởi gì | Ai xác nhận | Khi nào / ở đâu | Theo dõi tại |
|----|-------------|-------------|-----------------|--------------|
| AC-16 | MockRuntime không chạy điều hướng webview thật: plugin `navigation-guard` có chặn điều hướng không; preview HTML (`<iframe srcdoc>`) còn hiện; chuột phải → "Open Link" trên link mô tả không mở trong app | user | bản release macOS | STATE.md Blockers |
| AC-23 | AC-23.e screen reader (VoiceOver/NVDA), AC-23.f bàn phím toàn app | user | bản release macOS | STATE.md Blockers |
| AC-24 | AC-24.f chữ trên sidebar trong suốt, wallpaper sáng/tối | user | bản release macOS | STATE.md Blockers |
| AC-26 | AC-26.h cửa sổ phụ: titlebar overlay, traffic lights, vibrancy, cùng theme `main` | user | bản release macOS | STATE.md Blockers |
| AC-27 | AC-27.i 2 cửa sổ thật: đóng 1 cái không chạy luồng đóng ở cái kia; sửa file workspace A không làm mới cây workspace B | user | bản release macOS | STATE.md Blockers |
| AC-28 | AC-28.g kéo tab ra ngoài tạo cửa sổ mới giữ tab; Escape khi đang kéo native → tab ở yên | user | bản release macOS | STATE.md Blockers |
| AC-30 | AC-30.g bản release 2 cửa sổ: mở nguội < 1 s, RAM rảnh < 150 MB | user | bản release macOS | STATE.md Blockers |

## Review findings (per dimension)

- **security** (`local://M2-review-security.md`): P2 F1 console scrub (AC-19) · P2 F2 điều hướng webview qua link Markdown (AC-16) · P3 F3 lệnh filter/diff/document/job không kiểm chủ cửa sổ (id ngẫu nhiên, chỉ gửi tới cửa sổ chủ — không khai thác được; lệch câu chữ D8) · P3 F4 field lạ local.yaml theo cửa sổ (AC-29) · P3 F5 race `window_ready` trễ (AC-28).
- **correctness** (`local://M2-review-correctness.md`): P1 cửa sổ mới không tab (AC-26/28.h/29.c) · P1 đóng cửa sổ xoá draft cửa sổ khác (AC-29.e) · P1 undo xoá folder có example (AC-13.c) · P2 diff cắt 4 KiB (AC-08) · P2 handover lỗi để cửa sổ rỗng (AC-28.d) · P2 console detail cũ (AC-21.d) · P2 xếp hạng palette (AC-01) · P2 đè example mồ côi (AC-12.e/13.f) · P2 thứ tự duplicate (AC-13.d, D16) · P2 cửa sổ UI lỗi không đóng được · P3 ShortcutEditor alert khi giữ modifier.
- **convention** (`local://M2-review-convention.md`): P2 gợi ý phím tắt cũ (AC-03) · P2 bản đồ D57 lệch HEAD (`flows/open-workspace.md`, `modules/engine.md`, `modules/app.md`) · P3 13 mã plan/phase trong comment production · P3 `#[allow(dead_code)]` thừa `response.rs` · P3 alias chết `shortcutFor`/`ShortcutId` · P3 `unreachable!` trong `transform.rs` · P3 `build_window` chép config main · P3 nháy kép 4 file UI.
- **Còn lại có chủ đích (P3, không chặn AC):** F3 lệnh filter/diff/document/job không kiểm chủ cửa sổ (id ngẫu nhiên, chỉ gửi tới cửa sổ chủ); `build_window` chép config `main`; N4 dòng diff > 1 trang chỉ hiện đầu dòng, không cờ truncated (cần field model); N5 test lỗi-đường (AC-12.f/13.c/13.d) trả sớm khi chạy root, chỉ `cfg(unix)`; `ResponseSnapshot.request_id` chưa dùng (`#[expect(dead_code)]`); fallback `window_detach` `pinned: false` chỉ cho tab chưa từng lưu; `ac21_a` biên 1–2 tick nhạy tải máy.
- **test** (tester crates/app/UI): lỗ test đã vá bằng test mới (AC-08.c/g/h, AC-12.e, AC-18.k, AC-20.d, AC-28.d/b, AC-03.e, AC-17.g); P2 rủi ro production jq: pipe kế thừa giữa 2 worker đồng thời (`transform.rs:499-505,554`) → serialize spawn + chặn chờ cuối theo deadline; P3 acceptance AC-28.e/f, AC-22.e yếu hơn unit.

## Converge rounds

| Round | AC/finding FAIL vào | Task sinh ra | Kết quả |
|-------|---------------------|--------------|---------|
| 1 | AC-01, 03, 08, 12, 13, 16, 19, 21, 26, 28, 29, 30 + finding P2/P3 | T22–T30 (dd4baf7 … 3b1f32b; engine review gate trả T22 1 lần — undo lỗi mất dữ liệu; T27 tách test M1B sang T30) | re-review (`local://M2-rereview-c1.md`): 19/20 finding RESOLVED, F4 PARTIAL; mới N1 P1 guard chặn `about:srcdoc` (preview HTML), N2 P2 `Binding.initial` không xoá, N3 P3 `write_window` mất `extra`, N4 P3 dòng diff bị cắt không có cờ truncated, N5 P3 test lỗi-đường trả sớm khi root. TZ2: fmt/clippy/deny/UI/app acceptance ✓; FAIL `perf_response` 3.37–3.45 s > 3 s (debug, 3/3) + `acceptance_m1 ac21_a` tick 50–56 < ngưỡng (3/3) |
| 2 | N1, N2, N3, P3 detach (transfer trước build, `pinned`), Escape khi kéo (AC-28.f), `console_copy` lệch 1 (AC-20), 2 test cổng TZ2 | T31 (8d83f7c), T32 (4e2fb7d), T33 (5b73fa6, GatePerf bisect: cả 2 test cổng đã fail từ 9b5462c) | TZ2 VERIFIED @5b73fa6. Re-review (`local://M2-rereview-c2.md`): N1–N3 + 4 P3 RESOLVED, Escape khi kéo PARTIAL (jsdom); mới C2-1 P3 (Escape native — kiểm tay), C2-2 P3 mở workspace ghi local.yaml. Re-test mutation Rust + UI: mọi fix có test bắt; 3 lỗ test vá (AC-05 acceptance perf f770348; AC-28.d ready trễ + AC-28.b boot trong lúc dựng 0476fae) |
| 3 | C2-2 | T34 (mở workspace thường không ghi local.yaml) | PASS, review gate PASS; UI test/acceptance/check ✓ |
| 4 (AC-31, D58) | Review `a56721a..8428b2e`: P1 thiếu test nút Send, P1 guard sót nhóm toggle ở gốc/component con; P2 cỡ chữ bảng console, pill status đậm, `:is/:where`, class dạng biểu thức, nút console chưa subtle, `Segmented` thiếu phím mũi tên, cột thao tác không nhãn, miễn trừ chiều cao quá rộng, doc lệch | T41 (a9bfda0) | UI check/test/acceptance/build ✓; ảnh chụp lại không còn lệch |

## Kết luận

Sau converge 3 vòng + vòng nhất quán giao diện (AC-31): 24/31 PASS, 0 FAIL, 7 NEEDS-CONFIRM (AC-16, 23, 24, 26, 27, 28, 30 — phần tự động PASS, phần còn lại chỉ kiểm được trên app release thật). Phase done? **có điều kiện** — chờ user xác nhận các mục NEEDS-CONFIRM (`--auto` không tự đóng; ROADMAP giữ `[~]`).
