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
| UC68 | AC-07 | REQUIREMENTS, AR-60, AR-61 | NEEDS-CONFIRM | ipc.rs + acceptance_m1b xanh; 07.f (màu accent thật) + 07.g (theme native thật) [manual] |
| UC68 | AC-08 | REQUIREMENTS | PASS | design-appearance + appearance.test.ts; Modal focus ring sửa ở TZ |
| UC68 | AC-09 | REQUIREMENTS | NEEDS-CONFIRM | foundation.test.ts xanh; 09.e (kéo cửa sổ thật) [manual] |
| UC68 | AC-10 | REQUIREMENTS, AR-126, AR-103 | NEEDS-CONFIRM | design-shell xanh; 10.d vibrancy thật, 10.e Windows/Linux 800×500 [manual] |
| UC68 | AC-11 | REQUIREMENTS, AR-122, AR-123 | PASS | native-menu.test.ts + design-menu |
| UC68 | AC-12 | REQUIREMENTS, AR-04, AR-122 | NEEDS-CONFIRM | sidebar/tabbar-menu/kv/viewer tests + design-menu xanh; 12.k menu native thật [manual] |
| UC68 | AC-13 | REQUIREMENTS | PASS | design-native-feel + base.css guard |
| UC68 | AC-14 | REQUIREMENTS | NEEDS-CONFIRM | design-theme + appearance/foundation tests; lỗi P0 cửa sổ không hiện (rAF không chạy khi ẩn) đã sửa 1efdcd2, chứng minh trên app thật (CG window onscreen); 14.h không nháy [manual] |
| UC68 | AC-15 | REQUIREMENTS | PASS | design-motion |
| UC69 | AC-16 | REQUIREMENTS | PASS | highlight.test.ts + viewer.test.ts + design-syntax |
| UC69 | AC-17 | REQUIREMENTS | PASS | `src/dev/fixture.test.ts` 22/22 + build không chứa `SENDROOK_FIXTURE` |
| UC69 | AC-18 | REQUIREMENTS | FAIL | 24/24 ảnh browser có; 0/9 ảnh native (terminal không có quyền Screen Recording); `evidence/REVIEW.md` ghi lỗi layout thấy bằng mắt (request-settings đè body editor, bảng header bị cắt, settings dialog chạm đáy, 5 màn fixture giống hệt nhau) |
| UC68, UC69 | AC-19 | REQUIREMENTS, AR-103, AR-112 | PASS | TZ 8/8 lệnh: test:acceptance, acceptance_m1b, `pnpm test`, check, build, `cargo test -p sendrook-app --features acceptance`, clippy, `cargo deny` |

## NEEDS-CONFIRM (đóng phase có điều kiện)

| AC | Chặn bởi gì | Ai xác nhận | Khi nào / ở đâu | Theo dõi tại |
|----|-------------|-------------|-----------------|--------------|
| AC-18 (native 7 ảnh) | Terminal chưa có quyền Screen Recording | user cấp quyền (System Settings › Privacy & Security › Screen Recording) rồi chạy `scripts/shot-window.sh` | trước `/feature ship` | STATE Blockers |
| AC-18 (accent-changed, increase-contrast) | cần đổi System Settings (accent, Increase Contrast) — agent không tự đổi | user | khi chụp native | STATE Blockers |
| AC-07 | 07.f màu accent thật, 07.g theme native thật: cần cửa sổ thật + mắt người | user | chạy bản build macOS | STATE Blockers |
| AC-09 | 09.e kéo cửa sổ từ vùng title thật | user | chạy bản build macOS | STATE Blockers |
| AC-10 | 10.d vibrancy thật; 10.e Windows/Linux 800×500 cần máy thật | user / CI | bản build macOS + CI kế | STATE Blockers |
| AC-12 | 12.k menu chuột phải native thật | user | chạy bản build macOS | STATE Blockers |
| AC-14 | 14.h mở app/đổi theme không nháy (quan sát bằng mắt) | user | chạy bản build macOS | STATE Blockers |

## Kết luận

Tự-soát: 13 PASS, 5 NEEDS-CONFIRM, 1 FAIL (AC-18: lỗi layout trên ảnh + thiếu ảnh native). Phase done? **NO** — cần `/feature ship` (review + converge lỗi layout trong REVIEW.md) và quyền Screen Recording cho ảnh native.
