# M14-VERIFICATION — website

> Nghiệm thu phase M14 bám AC. Nguồn chân lý: `REQUIREMENTS.md` UC70 + `M14-CONTEXT.md` (Goal, AC-01…AC-15, mệnh đề, Decisions D1–D13).
> Phạm vi code: `8e450807..80781d55` (local, chưa push). Cổng `M14-GATE.steps` 16/16 xanh qua `engine_verify TZ`, chạy lại đủ cổng sau converge vẫn 16/16 xanh.
> Tester độc lập: `pnpm check` 0 lỗi; build 13 trang (12 + `404.html`); unit 112/112; acceptance node 67/67 + python 7/7; `test_workflows.py` 10/10; `check-dist` 0 finding; layout 72 tổ hợp (12 trang × 6) 0 finding (`evidence/layout/REPORT.md`). Mutation 3/3 KILLED: script ngoài (bắt bởi `check-dist` + `ac09_a`), link gãy (`ac10_a`), bỏ dấu tiếng Việt (`ac02_e` + parity).

## UC/AC verdicts

| UC | AC | Nguồn | Verdict | Bằng chứng |
|----|----|-------|---------|-----------|
| UC70 | AC-01 | REQUIREMENTS, D1, D2, D12 | PASS | `site/tests/unit/scaffold.test.mjs`, `site/tests/acceptance/ac01_project.test.mjs` (`ac01_*`); cổng `site-install`, `site-check`, `site-build`, `separation`, `no-root-js-workspace` |
| UC70 | AC-02 | D3, AR-123 | PASS | `ac02_i18n.test.mjs` (`ac02_*`), `check-dist --only parity,locale-links`; mutation bỏ dấu bị `ac02_e` + parity bắt; sửa gate: link tiêu đề site ở vi trỏ `/vi/`, tiêu đề trang CLI vi, 404 không có alternate tới `/404/` |
| UC70 | AC-03 | REQUIREMENTS, D4, AR-112 | PASS | `home.test.mjs`, `download.test.mjs`, `ac03_home.test.mjs` (`ac03_*`); AC-03.h (vẻ ngoài) là mệnh đề [manual], user đã xem site chạy local |
| UC70 | AC-04 | D4 | PASS | `screens.test.mjs`, `home.test.mjs`, `ac04_screens.test.mjs` (`ac04_*`): ảnh trùng sha256 với ảnh chụp app thật, không trùng mockup |
| UC70 | AC-05 | REQUIREMENTS, D6 | PASS | `download.test.mjs`, `ac05_download.test.mjs` (`ac05_*`); AC-05.h (link `releases/latest`, `brew install` tải được) là mệnh đề [manual] sau release đầu |
| UC70 | AC-06 | REQUIREMENTS, D8 | PASS | `docs.test.mjs`, `ac06_quick_start.test.mjs` (`ac06_*`) |
| UC70 | AC-07 | D8, AR-20, AR-21, AR-24 | PASS | `docs.test.mjs`, `ac07_collection_format.test.mjs` (`ac07_*`) |
| UC70 | AC-08 | D7, D17 | PASS | `cli-docs.test.mjs`, `ac08_cli_docs.test.mjs` (`ac08_*`); sửa review: exit code 2 gồm lỗi request trong `run` |
| UC70 | AC-09 | D5, AR-72 | PASS | `check-dist --only external`, `layout.mjs` (mọi request về origin cục bộ), `ac09_external.test.mjs` (`ac09_*`); mutation script ngoài bị bắt |
| UC70 | AC-10 | D10 | PASS | `check-dist --only links`, `ac10_links.test.mjs` (`ac10_*`); mutation link gãy bị `ac10_a` bắt |
| UC70 | AC-11 | D4, AR-126 | PASS | cổng `layout`, `layout-self-test`, `layout.test.mjs`, `ac11_layout.test.mjs`; 72 tổ hợp 0 finding (`evidence/layout/REPORT.md`); layout bỏ qua nội dung không vẽ trong `<details>` đóng, chỉ kiểm trang `index.html` (404 không kiểm layout) |
| UC70 | AC-12 | D3, AR-126 | PASS | `check-dist --only emdash,logical-css --src site/src`, `ac12_text_and_css.test.mjs` (`ac12_*`); `overflow-x` trong `site.css` được AC-12.c cho phép |
| UC70 | AC-13 | D10 | PASS | `check-dist --only weight,fonts`, `home.test.mjs`, `ac13_weight.test.mjs` (`ac13_*`) |
| UC70 | AC-14 | D9 | PASS | `test_workflows.py` 10/10, `test_ci.py`; cổng `workflows-unit`, `accept-ci`, `actionlint`, `ci-action-pin`, `ci-action-pin-acceptance`, `release-tools` |
| UC70 | AC-15 | D11 | NEEDS-CONFIRM | toàn bộ [manual]: mua domain, DNS, bật Pages, push đầu, `curl -sI https://sendrook.dev/` (xem bảng NEEDS-CONFIRM) |

## Review findings (per dimension) — đã fix / còn lại

| Dim | Sev | Finding | Trạng thái |
|-----|-----|---------|-----------|
| security | P2 | REPORT layout ghi đường dẫn tuyệt đối của máy | fixed |
| correctness | P2 | câu riêng tư chưa nhắc git và trợ lý (assistant) | fixed |
| correctness | P2 | bảng exit code: 2 chưa gồm lỗi request trong `run` | fixed |
| correctness | P2 | `check-dist` mặc định không theo `SITE_DIST` | fixed |
| convention | P1 | mã task/phase/AC trong comment test | fixed `80781d55` |
| convention | P1 | bóng của ghost card ở hero lệch token | fixed `80781d55` |
| convention | P1 | thuật ngữ vi lệch quy ước | fixed `80781d55` |
| convention | P2 | màu thô thay vì token; aria label vi; `routeData.ts` thiếu trong bảng sở hữu | fixed `80781d55` |
| convention | P2 | `overflow-x` trong `site.css` | không đổi — AC-12.c cho phép |

Security: PASS. Correctness: PASS. Convention: FAIL ban đầu (3 P1), PASS sau converge round 1.

## NEEDS-CONFIRM (đóng phase có điều kiện)

| Mục | Chặn bởi | Ai xác nhận | Khi nào / ở đâu |
|-----|---------|-------------|-----------------|
| AC-15: mua `sendrook.dev`; DNS apex A/AAAA tới GitHub Pages + CNAME `www`; Pages source = GitHub Actions, custom domain + Enforce HTTPS; push đầu → `site.yml` xanh, `https://sendrook.dev/` và `/vi/` trả 200 | tài khoản registrar, DNS, GitHub thật | user | trước khi công bố site |
| AC-05.h: link `releases/latest` và `brew install` tải được | chưa có release đầu | user | sau release đầu |
| AC-03.h: vẻ ngoài "Quiet, precise, native" | mệnh đề [manual] | user | đã xem site chạy local |

## Converge rounds

| Round | AC/finding FAIL vào | Task sinh ra | Kết quả |
|-------|--------------------|-------------|---------|
| 0 (gate) | AC-02, AC-11 (cổng đỏ lần đầu) | sửa trực tiếp, commit `299a0b10` | layout bỏ qua `<details>` đóng + chỉ kiểm `index.html`; 404 không alternate; link tiêu đề vi `/vi/`; tiêu đề CLI vi |
| 1 | convention 3 P1 + P2 các dim | sửa trực tiếp trong ship (1 commit `80781d55`) | cổng `M14-GATE.steps` 16/16 xanh khi chạy lại |

## Kết luận

14/15 AC PASS, 1 AC NEEDS-CONFIRM (AC-15: domain + DNS + Pages + push đầu), 0 FAIL; mục chờ user ở bảng NEEDS-CONFIRM. Phase done? **YES, có điều kiện**.

`phase_gate.py --check all`: M14: PASS 14 · FAIL 0 · NEEDS-CONFIRM 1 → CONDITIONAL
