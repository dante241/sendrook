# M1B-VERIFICATION — macOS polish + design system

> `/feature ship --auto` 2026-11-16. Nguồn chân lý: REQUIREMENTS.md (UC68, UC69) + M1B-CONTEXT.md (AC-01…AC-21, D1–D21). Không có đặc tả ngoài.
> Review: 3 reviewer (security · correctness · convention), mỗi lens soát luôn AC thuộc lens. Test: 2 tester (UI `app/ui` · Rust `app/src-tauri`) chạy "Cách verify" + mutation từng AC must-test. Cross-model review: không có model khác (`~/.config/ckit/models.toml` roles trống) — reviewer correctness kiêm vai "AC nào code không thỏa / test không đo".

## UC/AC verdicts — sau converge round 2 (vòng 0: 12 PASS · 6 FAIL · 3 NEEDS-CONFIRM, xem `## Converge rounds`)

| UC | AC | Nguồn | Verdict | Bằng chứng (output/SQL/file:line) |
|----|----|-------|---------|-----------------------------------|
| UC69 | AC-01 | REQUIREMENTS | PASS | `design-tokens` 32/32, `test src/lib/styles` 83/83; mutation: `tokens.css:117` xoá dark `--color-text-muted` → test cũ vẫn PASS → sửa `darkTokens()` bỏ khối `@media` (c3a575b) → FAIL ✓; `main.ts:2` import đôi → FAIL ✓ |
| UC69 | AC-02 | REQUIREMENTS | PASS | guard + acceptance xanh (`test src/lib/styles` 87, design-tokens); T25 (7dbc27f): `font-family` có nháy bị bắt, ngoại lệ hình học theo file + thuộc tính D2; mutation `Toasts.svelte:137 "Menlo"` → FAIL ✓, `VirtualList style:height` → FAIL ✓, `App.svelte:310 #fff` → FAIL ✓ |
| UC69 | AC-03 | REQUIREMENTS | PASS | token: `design-contrast` 17/17, mutation `tokens.css:15` → FAIL ✓; runtime (D21, T22): chữ dùng `--color-link` (theme accent), focus ring hệ thống chỉ giữ khi ≥ 3:1 trên `--color-surface`, else opaque/token; test accent Vàng light+dark + `--color-link` ≥ 4.5 ở light/dark/tăng tương phản (`appearance.test.ts`, `design-appearance`); re-review: toán contrast + blend đúng |
| UC68 | AC-04 | REQUIREMENTS, AR-126 | PASS | `design-typography` 4/4; mutation `tokens.css:63` 14px, `App.svelte:145` zoom → FAIL ✓ |
| UC68 | AC-05 | REQUIREMENTS, AR-84 | PASS | contract 10/10 + acceptance_m1b; 9 mutation config (Overlay, visible, minWidth, effects, trafficLight, transparent, macOSPrivateApi, feature) → FAIL ✓; CSP = chuỗi M1 |
| UC68 | AC-06 | REQUIREMENTS, AR-84, AR-61 | PASS | `default.json` = M1 + `allow-start-dragging` + `allow-show`; mutation bỏ `allow-show` / thêm `allow-set-theme` / thêm lệnh `build.rs` → FAIL ✓ |
| UC68 | AC-07 | REQUIREMENTS, AR-60, AR-61 | NEEDS-CONFIRM | a–e, h PASS (ipc 18, bindings 1, m1b 20; 8 mutation → FAIL ✓); 07.g chỉ khoá đường nối (D19, test mới c3a575b, 5 mutation → FAIL ✓); 07.f accent thật + 07.g Dark trên OS Light cần app thật |
| UC68 | AC-08 | REQUIREMENTS | PASS | `design-appearance` 7/7; mutation `appearance.ts:53`, `App.svelte:128`, `base.css:47` → FAIL ✓ |
| UC68 | AC-09 | REQUIREMENTS | NEEDS-CONFIRM | `design-shell` 11/11, mutation titlebar → FAIL ✓; 09.e kéo cửa sổ thật [manual] |
| UC68 | AC-10 | REQUIREMENTS, AR-126, AR-103 | NEEDS-CONFIRM | `design-shell` 11/11, mutation sidebar đặc → FAIL ✓; 10.d/10.e Windows/Linux [manual] |
| UC68 | AC-11 | REQUIREMENTS, AR-122, AR-123 | PASS | T21: bộ đếm `generation` (`native-menu.ts:57-70,82`) — menu bị vượt bị đóng, không popup; `onDestroy(disposeContextMenus)` ở KvTable/BodyView; `ctx-delete` dùng selection chụp lúc mở (`Sidebar.svelte:182,203`); test "only the newest menu pops up", "dispose while a menu is being created", unmount, captured selection — re-review: mỗi test FAIL nếu bỏ fix |
| UC68 | AC-12 | REQUIREMENTS, AR-04, AR-122 | PASS | 65/65; test hex mới (c3a575b); mutation 4 dòng → FAIL ✓; 12.k [manual] đã có ảnh `native/menu-*.png` |
| UC68 | AC-13 | REQUIREMENTS | PASS | `design-native-feel` 6/6; 3 mutation → FAIL ✓ |
| UC68 | AC-14 | REQUIREMENTS | NEEDS-CONFIRM | a–g PASS: `design-theme` 11/11 (gồm 4 ca settings/app_info lỗi → `data-theme` theo `prefers-color-scheme`, T22; không phụ thuộc thứ tự sau T28, shuffle 3×); dự phòng Rust 3 s khoá đường nối (D19, 3 mutation → FAIL ✓); 14.h không nháy [manual] |
| UC68 | AC-15 | REQUIREMENTS | PASS | `design-motion` 4/4; 3 mutation → FAIL ✓ (P3: `ease-out` literal ở RequestEditor/RequestTabs → T22/T24) |
| UC69 | AC-16 | REQUIREMENTS | PASS | `design-syntax` 5/5, 4 mutation → FAIL ✓; T23: tooltip/lint, panel tìm kiếm, ô nhập, nút, ngoặc khớp theo token (`cm/index.ts:58-119`); `cm/theme.test.ts` kiểm luật thắng là `var(--…)` (không còn `#f5f5f5`); re-review: specificity thắng `&light` base |
| UC69 | AC-17 | REQUIREMENTS | PASS | `design-fixture` + `src/dev` xanh; `pnpm build` → `dist/` không có `SENDROOK_FIXTURE`/`src/dev`; mutation guard DEV → dist chứa marker ✓ |
| UC69 | AC-18 | REQUIREMENTS | PASS | 24 ảnh browser (0 md5 trùng) + 9/9 ảnh native bắt buộc (12 tổng); `shot-window.sh probe --pid 999999` → exit 2, không tạo file; 18.d/e đánh giá thị giác: `evidence/REVIEW.md` round 3 |
| UC68, UC69 | AC-19 | REQUIREMENTS, AR-103, AR-112 | PASS | gate cuối (5c70b64): `pnpm test` 377/377, `test:acceptance` 282/282, `check` 0 lỗi 0 cảnh báo, `build` ✓ (dist không `SENDROOK_FIXTURE`), cargo app 8 target ok (m1 10, m1b 20, bindings 1, contract 10, ipc 18), clippy `-D warnings` ✓, `deny` bans ok licenses ok; 19.d không assertion M1 bị làm yếu |
| UC68 | AC-20 | REQUIREMENTS, D17 | PASS | `design-request-tabs` 17/17, editor 31/31; 5 mutation → FAIL ✓ |
| UC68, UC69 | AC-21 | REQUIREMENTS, D17, D18, D20 | PASS | 20 mutation → FAIL ✓ (tester); 21.i focus trap Tab/Shift+Tab vòng thật (T25, mutation `Modal` → FAIL ✓); 21.d không tab → không dòng chọn (T21); 21.o `title` theo giá trị đang gõ + xoá khi blur (T21, T27, test FAIL khi bỏ fix); 21.j thay bởi 21.q (D20), test một cột (mutation 2 cột → FAIL ✓); 21.l [manual] đã có ảnh `native/window-min-{light,vi}.png` |

## Review findings (per dimension) — vòng 0

- **security:** 0 finding. Capability tối thiểu, CSP không đổi, FFI `appearance.rs` an toàn (main-thread marker, không panic trong block), id menu là hằng, không `{@html}`, `shot-window.sh` không injection, license mới hợp lệ.
- **correctness:** P2 race menu (T21) · P2 accent làm chữ < AA (T22) · P2 CodeMirror dark (T23) · P3 14.f (T22) · P3 21.i/21.d/21.o (T21, T25) · P3 lỗ guard AC-02 (T25) · P3 21.j/q (D20). Còn lại: vi "Header" không phải lỗi (tiếng Việt không số nhiều); không có dấu hiệu tab tràn ngoài nhãn bị cắt — không thuộc AC-21.m–s.
- **convention:** P2 CHANGELOG thiếu D17/D18/polish (T26) · P3 mã AC/phase trong tên describe + comment test (T24) · P3 `ease-out` literal (T22/T24) · P3 `editor-tab-count` không dùng ở production (T24) · P3 KvTable/BodyView thiếu `onDestroy` (T21) · P3 `workspace.reset` hook dev (T24) · P3 `shot-window.sh` thư mục ra cứng (T24) · P3 bản đồ `ui.md` lệch 4 chỗ (T26).
- **tester App:** P3 D-entry cho mock runtime (→ D19); `contains` ở m1b cho feature (contract đã bắt exact) — giữ.

## Converge rounds

- Vòng 0 (ship): 12 PASS · 6 FAIL (AC-02, 03, 11, 14, 16, 21) · 3 NEEDS-CONFIRM; test tester (c3a575b): đồng bộ theme native + hiện cửa sổ dự phòng 3 s (khoá đường nối, D19), dark token bỏ khối `@media`, copy body text khi hex.
- Round 1 (7dbc27f..0e6ad20): T25 lỗ test (7dbc27f) · T23 CodeMirror dark (b87b725) · T21 menu race/unmount/selection/21.d/21.o (d0f767b; + harness reset tabs store) · T22 accent ngoài chữ, focus ring ≥ 3:1, theme hệ thống khi settings lỗi (f34ec68) · T24 convention + `shot-window.sh --out` + chụp thử kiểm quyền (9f62272; sửa luôn kỳ vọng `foundation.test.ts` T22 làm đổi) · T26 CHANGELOG + `ui.md` (0e6ad20) · TZ4 gate 7/7 ✓. Re-review: 11/11 finding RESOLVED, 2 P3 mới.
- Round 2 (b2b96cd..5c70b64): T27 KV `title` xoá khi blur · T28 harness reset settings store (test theme không phụ thuộc thứ tự). Gate cuối 5c70b64 xanh (AC-19).

## NEEDS-CONFIRM

| AC | Chặn bởi gì | Ai xác nhận | Khi nào / ở đâu | Theo dõi tại |
|----|-------------|-------------|-----------------|--------------|
| AC-07 | 07.f accent hệ thống thật đổi ngay; 07.g setting Dark trên OS Light → cửa sổ native tối (mock runtime không quan sát được, D19) | user | bản build macOS | STATE Blockers |
| AC-09 | 09.e kéo cửa sổ từ vùng title | user | bản build macOS | STATE Blockers |
| AC-10 | 10.d/10.e Windows/Linux nền đặc, 800×500 tiếng Việt | user / CI | máy/CI Windows + Linux | STATE Blockers |
| AC-14 | 14.h mở app/đổi theme không nháy | user | bản build macOS | STATE Blockers |

## Kết luận

**17/21 AC PASS · 0 FAIL · 4 NEEDS-CONFIRM (AC-07, AC-09, AC-10, AC-14 — chỉ phần [manual]/máy thật).** Phase done? **YES-có-điều-kiện** — `--auto` không tự đóng: ROADMAP giữ `[~]`, chờ user xác nhận 4 mục manual.

`phase_gate.py --check verification`: `M1B: PASS 17 · FAIL 0 · NEEDS-CONFIRM 4 → CONDITIONAL` (exit 0).
