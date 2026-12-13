# M6A-VERIFICATION — automation-cli

> Nghiệm thu phase M6A bám AC. Nguồn chân lý: REQUIREMENTS.md (UC52, UC62) + M6A-CONTEXT.md (AC-01..AC-28, `### Mệnh đề`). Không có đặc tả ngoài.
> Vòng 0 (2026-12-13, HEAD `b23ffd6`): 3 reviewer (security, correctness, convention; chỉ đọc code) + 2 tester (worktree riêng, "Cách verify" + mutation mỗi AC). Converge 1: T10-T13 (`0f476bc`..`1e01596`), re-review security + correctness RESOLVED; gate đầy đủ chạy lại sau converge.

## UC/AC verdicts

| UC | AC | Nguồn | Verdict | Bằng chứng (output/SQL/file:line) |
|----|----|-------|---------|-----------------------------------|
| UC52, UC62 | AC-01 | REQUIREMENTS, AR-60, AR-120 | PASS | model_serde `load` 6, `bindings` 2, acc m6a 3; mutation `ReportKind::Html`→`"htm"` → FAIL ✓ |
| UC52 | AC-02 | REQUIREMENTS, AR-134, AR-62 | PASS | `runner load_plan` 16 + acc m6a 6; mutation `vus > MAX_VUS`→`>=` (load.rs) → FAIL ✓ |
| UC52 | AC-03 | REQUIREMENTS, AR-04 | PASS | `runner load_parse` 4 + acc 4; mutation bỏ kiểm thứ tự đơn vị (parse.rs) → FAIL ✓ |
| UC52 | AC-04 | REQUIREMENTS, AR-30, AR-134 | PASS | `runner load_scope` 13 + acc 3; mutation bỏ Authorization khi `!scope.console` (send.rs) → FAIL ✓ (mutant đầu tương đương, đã thay) |
| UC52 | AC-05 | REQUIREMENTS, AR-134, AR-30 | PASS | `load_scope` + acc 5 (acc fixture sửa `b13c466` cookie phiên không ghi file jar); mutation `fresh_jar`→jar user → FAIL ✓. Vòng 0 P2: token OAuth2 trong load ghi Console → converge T10 `fefd310` (`ac05_a_oauth2_token_request_has_no_console_entry`, revert → FAIL ✓) |
| UC52 | AC-06 | REQUIREMENTS, AR-134 | PASS | `load_scope` + acc 5; mutation `Skip`→`Gate` → FAIL ✓; T10: `load.scripts_skipped` xét cả script request phụ thuộc |
| UC52 | AC-07 | REQUIREMENTS, AR-62, AR-120 | PASS | `load_plan` + acc 5; mutation tắt guard `stops_run` → FAIL ✓ |
| UC52 | AC-08 | REQUIREMENTS, AR-134 | PASS | `load_drive` 16 + acc 5; mutation nửa chu kỳ permit (load.rs) → FAIL ✓ |
| UC52 | AC-09 | REQUIREMENTS, AR-34 | PASS | `load_drive` + acc 5; mutation ramp-up start = 0 → FAIL ✓ |
| UC52 | AC-10 | REQUIREMENTS, AR-52 | PASS | `load_drive` + acc 4; mutation tick cuối `<=`→`<` → FAIL ✓; T10: plan 0 request kết thúc ngay, không Tick (`ac10_e`) |
| UC52 | AC-11 | REQUIREMENTS, AR-134 | PASS | `load_plan` + acc 4; mutation bỏ miễn `*.localhost` → FAIL ✓; T10 host phụ thuộc + che host secret (`ac11_e/f`), T13 `1e01596` che host nằm trong URL secret |
| UC52 | AC-12 | REQUIREMENTS | PASS | `load_metrics` 11 + acc 7; mutation nearest_rank làm tròn xuống → FAIL ✓ |
| UC52, UC62 | AC-13 | REQUIREMENTS, AR-04 | PASS | `chart_axis` 6 + acc 4; mutation bước trục `<=`→`<` → FAIL ✓ |
| UC52 | AC-14 | REQUIREMENTS, AR-83, AR-33 | PASS | `load_report` 6 + acc 6; mutation URL plan không che → FAIL ✓ |
| UC52 | AC-15 | REQUIREMENTS | PASS | `load_metrics`, `run_cli load` + acc 3; mutation `actual <= limit`→`<` → FAIL ✓ |
| UC52 | AC-16 | REQUIREMENTS, AR-122, AR-52 | PASS | `run_cli load::ac16*` + cli acc; mutation đếm tick từ 0 → FAIL ✓ |
| UC52 | AC-17 | REQUIREMENTS, AR-134 | PASS | `run_cli load::ac17*` + cli acc (D47: AC-17.d qua mật khẩu sai); mutation đảo thứ tự cancel/ngưỡng → acc FAIL ✓; T11 `0f476bc`: `run_cli ac17_e` có ngưỡng fail thật (revert → FAIL ✓) |
| UC52, UC62 | AC-18 | REQUIREMENTS, AR-83 | PASS | `run_cli load::ac18*` + cli acc; mutation thêm `Junit` vào `Reporter` load → FAIL ✓ |
| UC62 | AC-19 | REQUIREMENTS | PASS | `report_write` 4, `run_cli html` 4, acc 2; mutation bỏ tuple Html (cli run.rs) / `"htm"` → FAIL ✓ |
| UC62 | AC-20 | REQUIREMENTS, AR-83, AR-84 | PASS | `report_html` 19 + acc 7; mutation CSP thiếu `default-src 'none'` → FAIL ✓ |
| UC62 | AC-21 | REQUIREMENTS, AR-84 | PASS | `report_html` + acc 4; mutation không thoát `'` → FAIL ✓ |
| UC52, UC62 | AC-22 | REQUIREMENTS, AR-84 | PASS | `report_html` + acc 6; mutation bỏ polyline p99 → FAIL ✓; T11: nhãn trục không nhiễu số thực (`ac22_c_sub_millisecond_axis_labels_*`) |
| UC62 | AC-23 | REQUIREMENTS, AR-120, AR-121, AR-123 | NEEDS-CONFIRM | `report_html`, i18n 18, `html::ac23_d`, `export::ac23_e` (vi/en tường minh) + acc; mutation `lang` cứng `en` → FAIL ✓. Còn lại: settings không có `language` → theo ngôn ngữ hệ thống (D46, [manual]) |
| UC62 | AC-24 | REQUIREMENTS, AR-61, AR-04 | PASS | vitest runner 63, UI acc m6a 4, `run_ipc export` 9; mutation filter `htm` / đảo mục / CI thiếu `,html` → FAIL ✓ |
| UC62 | AC-25 | REQUIREMENTS, AR-126 | PASS | không còn mask `"phase": "M6"`; `compare.py --screens runner`: light 98.26%/0.958, dark 98.30%/0.953 (chụp lại sau converge); `responsive.js --check` PASS |
| UC62 | AC-26 | REQUIREMENTS, AR-84 | PASS | `run_cli action::` 16 + cli acc; mutation bỏ `set +e` / `${{ inputs.path }}` trong `run:` → FAIL ✓ |
| UC62 | AC-27 | REQUIREMENTS, AR-101 | NEEDS-CONFIRM | AC-27.a-e PASS: `action::summary`/`selftest` + acc; chạy bước run cục bộ: exit-code 0, 3 file report, summary đúng; mutation `esc` no-op / selftest 201 → FAIL ✓; T11 `esc` thay CR/LF, thoát `|` `[` backtick (D48). Còn AC-27.f: job `action` chạy thật trên GitHub [manual] |
| UC52, UC62 | AC-28 | REQUIREMENTS, AR-62, AR-120, AR-121, AR-122, AR-123, AR-100, AR-112, AR-01, AR-03 | PASS | `load_codes` 2, `i18n_codes` 21, `no_hardcoded` 2 + acc 3; gate TZ (fmt, clippy -D warnings, workspace test --no-fail-fast, deny, UI check/test/acceptance) xanh sau converge; mutation bỏ `load.cap_exceeded` khỏi `ERROR_CODES` → FAIL ✓ |

## NEEDS-CONFIRM (đóng phase có điều kiện)

| AC | Chặn bởi gì | Ai xác nhận | Khi nào / ở đâu | Theo dõi tại |
|----|-------------|-------------|-----------------|--------------|
| AC-27 | AC-27.f: job `action` (`uses: ./`) chỉ chạy được trên runner GitHub; repo chưa push | user | lần push đầu lên GitHub, tab Actions: job `action` xanh, có step summary + artifact `report.html` | STATE.md Blockers |
| AC-23 | AC-23.e phần fallback: settings không có `language` → report HTML theo ngôn ngữ hệ thống; macOS sys-locale đọc CFLocale, không điều khiển được từ test (D46) | user | máy đặt ngôn ngữ hệ thống tiếng Việt, xoá `language` trong settings, Runner → Export ▾ HTML report → `<html lang="vi">` | STATE.md Blockers |

## Review findings (per dimension)

- **security:** vòng 0 sạch P1/P2; P3 host phụ thuộc không cảnh báo, host secret lộ trong `load.remote_target`, `summary.sh` chỉ thoát `|` (→ T10, T11 RESOLVED). Còn P3: request phụ thuộc gửi lại mỗi lần không tính vào pacer nên tốc độ thật có thể vượt trần 500 rps (đã có cảnh báo); `<` không thoát trong step summary theo D48.
- **correctness:** P2 token OAuth2 trong load ghi Console (→ T10 RESOLVED); P3 nhãn trục nhiễu số thực, plan 0 request báo đủ thời lượng, script phụ thuộc không cảnh báo, help ramp-up (→ T10/T11 RESOLVED); re-review P2 mới: URL secret chứa host không bị che (→ T13 RESOLVED). Còn P3: host IDN bị punycode nên không khớp secret Unicode.
- **convention:** P2 fixture chép lại (→ T12 `7e693dd` dùng chung qua `#[path]`, số test giữ nguyên; runner ghi đè 4 số của `spike`); P2 bản đồ kiến thức (→ cập nhật `docs/knowledge/`, thêm `flows/load-test.md`, `flows/github-action.md`). Còn P3: test dev mang mã AC (đã có từ trước), CHANGELOG chưa cập nhật từ M4C.
- **tester gaps:** `run_cli ac17_e` không có ngưỡng fail thật (→ T11 RESOLVED); fixture nghiệm thu chờ cookie phiên ghi ra file (→ sửa fixture). Không có mutation sống sót ngoài mutant tương đương AC-04 (đã thay).

## Converge rounds

| Round | AC/finding FAIL vào | Task sinh ra | Kết quả |
|-------|---------------------|--------------|---------|
| 1 | P2 AC-05 (Console khi lấy token OAuth2), P2 fixture chép, P3 AC-10/11/16/17/22/27 | T10 `fefd310`, T11 `0f476bc`, T12 `7e693dd`, T13 `1e01596` (P2 mới từ re-review) | 28/28 AC đạt phần tự động, re-review RESOLVED, gate xanh |

## Kết luận

Vòng 0: 28/28 AC PASS phần tự động, các finding P2/P3 → converge round 1 → **26 PASS, 2 NEEDS-CONFIRM ([manual]: AC-27.f chạy thật trên GitHub, AC-23.e fallback ngôn ngữ hệ thống)**. Phase done? **YES có điều kiện** (user đã chốt: phase chỉ còn NEEDS-CONFIRM [manual] thì đóng tạm và chạy tiếp).

Quyết định tự chốt cần user review: D1-D24 (discuss), D25-D44 (writer, plan-review), D45-D48 (go/converge) trong `M6A-CONTEXT.md` § Decisions; trần load 100 VU / 500 req/s / 10 phút + `--no-limits`.
M6A: PASS 26 · FAIL 0 · NEEDS-CONFIRM 2 → CONDITIONAL (phase_gate --check verification)
