# M1B-VERIFICATION — macOS polish + design system

> Bản tự-soát sau `go --auto` (chưa phải kết quả `/feature ship`). Nguồn chân lý: REQUIREMENTS.md (UC68, UC69) + M1B-CONTEXT.md.
> Phase done ⇔ MỌI AC = PASS (NEEDS-CONFIRM → `ship.md` Step 2.6). `ship` sẽ review multi-lens + test lại từng AC và ghi đè bảng dưới.

## UC/AC verdicts (tự-soát)

| UC | AC | Nguồn | Verdict | Bằng chứng (output/SQL/file:line) |
|----|----|-------|---------|-----------------------------------|
| UC69 | AC-01 | REQUIREMENTS | PASS | TZ verify xanh: `pnpm -C app/ui test:acceptance` 221/221 (design-tokens) |
| UC69 | AC-02 | REQUIREMENTS | PASS | TZ: design-tokens hard-coded style + `no-hardcoded-style.test.ts` mọi `source tree` |
| UC69 | AC-03 | REQUIREMENTS | PASS | TZ: design-contrast + `contrast.test.ts` |
| UC68 | AC-04 | REQUIREMENTS, AR-126 | PASS | TZ: design-typography + foundation.test.ts |
| UC68 | AC-05 | REQUIREMENTS, AR-84 | PASS | `cargo test -p sendrook-app --test contract` + acceptance_m1b |
| UC68 | AC-06 | REQUIREMENTS, AR-84, AR-61 | PASS | contract + acceptance_m1b; test M1 cập nhật đúng 2 permission (commit TZ) |
| UC68 | AC-07 | REQUIREMENTS, AR-60, AR-61 | PASS | ipc.rs + bindings + acceptance_m1b xanh; app thật: `evidence/native/window-{light,dark}.png` (theme native theo hệ thống), `accent-changed.png` (accent cam áp ngay, không khởi động lại) |
| UC68 | AC-08 | REQUIREMENTS | PASS | design-appearance + appearance.test.ts; Modal focus ring sửa ở TZ |
| UC68 | AC-09 | REQUIREMENTS | NEEDS-CONFIRM | foundation.test.ts xanh; 09.e (kéo cửa sổ thật) [manual] |
| UC68 | AC-10 | REQUIREMENTS, AR-126, AR-103 | NEEDS-CONFIRM | design-shell xanh; vibrancy thật thấy desktop qua sidebar: `native/window-{light,dark}.png`; còn 10.e Windows/Linux 800×500 [manual] |
| UC68 | AC-11 | REQUIREMENTS, AR-122, AR-123 | PASS | native-menu.test.ts + design-menu |
| UC68 | AC-12 | REQUIREMENTS, AR-04, AR-122 | PASS | sidebar/tabbar-menu/kv/viewer tests + design-menu xanh; menu native thật đúng mục: `native/menu-{sidebar,tabs,kv,viewer}.png` (`kv-move-up` tắt ở dòng 0) |
| UC68 | AC-13 | REQUIREMENTS | PASS | design-native-feel + base.css guard |
| UC68 | AC-14 | REQUIREMENTS | NEEDS-CONFIRM | design-theme + appearance/foundation tests; lỗi P0 cửa sổ không hiện (rAF không chạy khi ẩn) đã sửa 1efdcd2, chứng minh trên app thật (CG window onscreen); 14.h không nháy [manual] |
| UC68 | AC-15 | REQUIREMENTS | PASS | design-motion |
| UC69 | AC-16 | REQUIREMENTS | PASS | highlight.test.ts + viewer.test.ts + design-syntax |
| UC69 | AC-17 | REQUIREMENTS | PASS | `src/dev/fixture.test.ts` 22/22 + build không chứa `SENDROOK_FIXTURE` |
| UC69 | AC-18 | REQUIREMENTS | PASS | 24 ảnh browser (md5 khác nhau) + 12 ảnh native (gồm `window-min-{light,vi}` 800×500, `window-min-vi-scrolled`); T17/T19 verify exit 0; `evidence/REVIEW.md` Converge round 1–3: hết chồng lấn/cắt (S1–S3, N1–N3, R1–R4, R6 đã sửa). Còn nhỏ: "Header" số ít ở vi, gợi ý tab tràn chỉ là nhãn bị cắt ở mép |
| UC68, UC69 | AC-19 | REQUIREMENTS, AR-103, AR-112 | PASS | TZ3 8/8 lệnh sau converge 2 (test:acceptance, acceptance_m1b, `pnpm test`, check, build, cargo test app, clippy, `cargo deny`); T20 thêm: `pnpm test` 348/348 |
| UC68 | AC-20 | REQUIREMENTS, D17 | PASS | `request-tabs.test.ts` + `design-request-tabs.test.ts` (T14 verify); ảnh `native/window-light.png` (Params 2 · Headers 2 · Body · Settings) |
| UC68, UC69 | AC-21 | REQUIREMENTS, D17, D18 | PASS | a–k: `design-polish`, `design-fixture-screens` (T15/T16); m–q: `design-narrow` (T18); r–s: `request-tabs-wheel.test.ts` (T20); l [manual]: `native/window-min-{light,vi}.png` sạch ở 800×500 en+vi |

## NEEDS-CONFIRM (đóng phase có điều kiện)

| AC | Chặn bởi gì | Ai xác nhận | Khi nào / ở đâu | Theo dõi tại |
|----|-------------|-------------|-----------------|--------------|
| AC-10 | 10.e cửa sổ Windows/Linux 800×500 tiếng Việt cần máy thật | user / CI | máy/CI Windows + Linux | STATE Blockers |
| AC-09 | 09.e kéo cửa sổ từ vùng title thật | user | chạy bản build macOS | STATE Blockers |
| AC-14 | 14.h mở app/đổi theme không nháy (quan sát bằng mắt) | user | chạy bản build macOS | STATE Blockers |

## Kết luận

Tự-soát (sau converge 1–3): 18 PASS, 3 NEEDS-CONFIRM (AC-09, AC-10, AC-14), 0 FAIL. Phase done? **chưa** — cần `/feature ship` (review multi-lens + phase_gate) và user xác nhận 3 mục manual.
