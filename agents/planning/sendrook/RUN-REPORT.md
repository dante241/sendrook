# Run report — sendrook

- Run: 2026-12-20 15:08 → 2026-12-20 21:36
- Branch: `master` (not pushed)
- Stopped: **M12T: gate not DONE — M12T: PASS 5 · FAIL 0 · NEEDS-CONFIRM 3 → CONDITIONAL**
- Phases DONE: none

## Steps

| Phase | Step | Exit | Minutes | Log |
|---|---|---|---|---|
| M12T | plan | 0 | 57 | `.cache/ckit/feature-run/20261220-1508/M12T-plan.log` |
| M12T | go | 0 | 310 | `.cache/ckit/feature-run/20261220-1508/M12T-go.log` |
| M12T | ship | 0 | 19 | `.cache/ckit/feature-run/20261220-1508/M12T-ship.log` |

## Phase gate

- M12T: exit 0 · M12T: PASS 5 · FAIL 0 · NEEDS-CONFIRM 3 → CONDITIONAL

## Commits

```
fe5e690c docs: M12T ship verification, conditional on launchd gate rerun
29accf5b docs: M12T - T13 point remaining test references and layout docs at the merged binaries
48eb6269 docs: M12T go self-check, gate 37/42 with launchd-only failures
254dc0e0 docs: M12T - T12 after lists and build measure (-49.5% time, -29.5% peak RSS)
3cb8ab9e docs: M12T - T10 point test references, rule and test map at the merged binaries
5ea59184 feat: M12T - T11 guard test binary layout in layering::test_binaries
c4888036 refactor: M12T - T3 merge engine acceptance suites into one acceptance binary
f20a5c3a refactor: M12T - T2 merge engine integration tests into it and serial
5f4ceb8f refactor: M12T - T9 merge small-crate integration tests into it and acceptance
303b78ae refactor: M12T - T5 merge app acceptance suites into one acceptance binary
1ee4606d refactor: M12T - T8 merge http integration tests into it and serial
c129116b refactor: M12T - T7 merge import integration tests into it and acceptance
200e3ef7 refactor: M12T - T4 merge app integration tests into it and run_ipc
3176eede refactor: M12T - T6 merge cli integration tests into it, run_cli and acceptance
c6a97d63 docs: M12T - T1 baseline test lists and build measure
11111496 feat: M12T - T0 test-binary contract tool m12t.py
b4b8f78d docs: M12T plan test binaries
```

## Blockers / NEEDS-CONFIRM (STATE.md)

- M12T ship có điều kiện (chưa đóng): NEEDS-CONFIRM - M12T AC-03, AC-04, AC-05 (cổng 37/42; 5 bước đỏ chỉ do 207 test cần launchd — `evidence/env-fail-gate.txt`; phiên `ckit feature run` không ở phiên launchd). Ai: user — từ Terminal.app thường chạy `gate_run.py agents/planning/sendrook/phases/M12T-test-binaries/M12T-GATE.steps --failed`; xanh → `engine_verify`/`engine_advance` TZ, verdict PASS, đóng phase. Checklist `phases/M12T-test-binaries/M12T-VERIFICATION.md`.
- M12C closed with conditions: NEEDS-CONFIRM [manual] - M12C AC-42 (demo app thật: provider có khoá thật hoặc Ollama, "find the login request and try it" → liệt kê → đọc → Allow trong cửa sổ → gửi → tóm tắt, 3 Continue + 1 Allow), M12C AC-43 (vibrancy header với chip Agent, thông báo hệ thống ghi "Sendrook Assistant"). Checklist trong `phases/M12C-assistant-agent/M12C-VERIFICATION.md`.
- M12B closed with conditions: NEEDS-CONFIRM - M12B AC-34 (bước `test-release` đỏ do test đo thời gian của phase trước khi máy tải nặng: perf ac21_b, perf_load opening_5000, m7a session_ws ac10_f; chạy lại `gate_run.py phases/M12B-mcp-server/M12B-GATE.steps --failed` khi máy rảnh), M12B AC-35 [manual] (demo Claude Desktop thật qua `sendrook mcp`: liệt kê, đọc không thấy secret, Allow/Deny), AC-31.e [manual] chrome native. Chi tiết `phases/M12B-mcp-server/M12B-VERIFICATION.md`.
- M12A closed with conditions: NEEDS-CONFIRM [manual] - M12A AC-31 (31.b: real provider with a real key: gateway / Anthropic / OpenAI-compatible / Ollama, ask → Open as Draft → send → Write assertions → Add to Request → Tests pass). Also manual, not blocking: AC-29.d native panel vibrancy/shadow. Checklist in `phases/M12A-ai-assistant/M12A-VERIFICATION.md`; confirm: user.
- M11B closed with conditions: NEEDS-CONFIRM - M11B AC-03 (NC1 Cranelift JIT size + M13 entitlement allow-unsigned-executable-memory/allow-jit or Pulley; NC2 AR-130 wording), M11B AC-08 (NC3 non-widening update keeps approval), M11B AC-22 (NC4 plugin auth runs in untrusted workspaces), M11B AC-32 (declined plugin re-granted only by reinstall), M11B AC-33 (native install menu/open dialog filters), M11B AC-36 (36.f native Extensions chrome, Switch/checkbox look), M11B AC-37 (37.c real app run of token-auth). Checklist in `phases/M11B-wasm-plugins/M11B-VERIFICATION.md`; confirm: user.
- M11A closed with conditions: NEEDS-CONFIRM [manual] - M11A AC-09 (09.d: native title bar/vibrancy go dark with Nord in Light mode, no flash), M11A AC-19 (19.f: native Extensions window chrome), M11A AC-31 (31.c: ROADMAP demo in the real app). Checklist in `phases/M11A-themes-templates/M11A-VERIFICATION.md`; confirm: user.
- M10 closed with conditions: NEEDS-CONFIRM [manual] - M10 AC-14 (14.e: push/pull against a real remote that needs credentials), M10 AC-26 (26.d: native menu entry and dragging the Git window), M10 AC-28 (28.e: native Git window chrome). Who: user, on a release build. Checklist in `phases/M10-git-collab/M10-VERIFICATION.md` § NEEDS-CONFIRM.
- M9B closed with conditions: NEEDS-CONFIRM [manual] - M9B AC-32 (32.f: native API Design window chrome and native Switch effect with the mock bar). Checklist in `phases/M9B-mock-server/M9B-VERIFICATION.md` and USER-REVIEW.md.
- M9A closed with conditions: NEEDS-CONFIRM [manual]. M9A AC-23 (23.h: ⌘S/⌘Z from the native macOS menu reach the spec editor) and M9A AC-32 (32.e: native ApiDesign window chrome, i.e. traffic lights and vibrancy). Checklist in `phases/M9A-spec-design/M9A-VERIFICATION.md` and USER-REVIEW.md.
- M8B đóng có điều kiện: NEEDS-CONFIRM — M8B AC-03 (03.h submenu native New Request ▸ MQTT/SOAP), M8B AC-09 (09.j broker MQTT thật qua `mqtts://`/`wss://` sau proxy công ty), M8B AC-12 (12.e correctness F11: Topic Alias Maximum 0 theo hợp đồng — giữ hay báo max thật), M8B AC-20 (20.j WSDL công cộng thật), M8B AC-23 (23.j dáng editor SOAP chưa có artboard), M8B AC-26 (26.a `workspace-trust-light` 97.99 % < 98 %: a/b/c) — user, lần review app kế; checklist ở `phases/M8B-mqtt-soap/M8B-VERIFICATION.md`, USER-REVIEW.md. Còn: 7 file test app (`cookies_ipc`, `detach_draft`, `history_ipc`, `ipc`, `windows`, `workspaces`) vẫn `listen` thô — có thể chập chờn khi chạy cả workspace.
- M8A đóng có điều kiện: NEEDS-CONFIRM [manual] — M8A AC-03 (03.h submenu native New Request ▸ Socket.IO), M8A AC-05 (05.j Hasura/Apollo thật qua `wss://`), M8A AC-09 (09.i Socket.IO v4 thật sau proxy công ty), M8A AC-22 (22.f soát vi bằng mắt). Chi tiết USER-REVIEW.md.
- M7B đóng có điều kiện: NEEDS-CONFIRM [manual] — M7B AC-03 (03.h submenu native), M7B AC-04 (04.i server gRPC TLS công khai), M7B AC-06 (06.f hộp thoại chọn file native), M7B AC-12 (12.k `npx` qua PATH đăng nhập trên bản .app), M7B AC-22 (22.c soát mắt không còn chữ tiếng Anh ở màn vi).
- M7A đóng có điều kiện: NEEDS-CONFIRM [manual] — M7A AC-07 (07.j: proxy/PAC thật + `wss://` công khai), M7A AC-11 (11.j: ngủ/thức máy với phiên WS mở), M7A AC-20 (20.f: submenu native New Request ▸ kind), M7A AC-21 (21.i: gõ trong editor GraphQL với schema nhiều MB trên bản release), M7A AC-23 (đổi mạng / ngủ-thức khi đang Live), M7A AC-26 (26.e: cặp runner-light/-dark 98.08/98.12 % chỉ do khử răng cưa chữ, chờ user quyết ở `USER-REVIEW.md`) — user, lần review app kế; checklist ở `phases/M7A-graphql-realtime/M7A-VERIFICATION.md`. Câu hỏi thêm cho user: AC-09.e (data rỗng không phát event) lệch WHATWG SSE.
- M6B đóng có điều kiện: NEEDS-CONFIRM [manual] — M6B AC-14 (14.f: ngủ/thức máy thật, monitor không chạy bù, `next` đúng sau khi thức) · M6B AC-15 (15.b: cửa sổ focus cuối nhận thẻ lỗi, D60; 15.f: thông báo OS thật trên bản `.app` release macOS). User xác nhận khi review app. D62 (ổ đĩa tháo ra coi như mất root) để user xem lại.
- M6A đóng có điều kiện: NEEDS-CONFIRM [manual] — M6A AC-27 (27.f: job `action` `uses: ./` xanh trên GitHub Actions, có step summary + artifact `report.html`; cần push repo lên GitHub), M6A AC-23 (23.e: settings không có `language` + ngôn ngữ hệ thống tiếng Việt → Export HTML report có `<html lang="vi">`). Còn: trần load 100 VU/500 req/s/10 phút + `--no-limits` chờ user duyệt.
- M5A đóng có điều kiện: NEEDS-CONFIRM [manual] chờ user kiểm tay trên macOS (`pnpm tauri dev`) — M5A AC-19 (19.e gợi ý `pm.`, 19.f Cmd+S lưu script), M5A AC-21 (21.b tab Tests đỏ khi lỗi), M5A AC-22 (22.d/e Return/Esc hộp thoại trust, 22.f Review Scripts…), M5A AC-23 (23.a-e nhãn not trusted + Trust…/Revoke ở cửa sổ Workspaces), M5A AC-27 (27.d demo workspace clone thật) — checklist ở `phases/M5A-scripts/M5A-VERIFICATION.md`; phần tự động đều PASS. Còn lại P3: N1 import lỗi sau untrust không phát settings://changed, N2 cap 10.000 pm.test/ghi → script.memory (cần docs), N3 get bỏ qua biến folder sau unset env; test layout trùng (rust-tests.md), send.rs lớn, docs người dùng scripts/trust.
- M4C đóng có điều kiện: NEEDS-CONFIRM [manual] chờ user kiểm tay trên macOS (`pnpm tauri dev`) — M4C AC-14 (Choose Files…/Choose Folder… mở NSOpenPanel), M4C AC-15 (kéo-thả thật từ Finder: overlay, thả mở sheet Import, thả vào sheet đang mở, guard), M4C AC-16 (submenu native `Export as` + hộp lưu HAR/OpenAPI/Postman, Cancel, Docs Export); checklist ở `phases/M4C-interop/M4C-VERIFICATION.md` § Manual checklist. P3 chấp nhận (D43): tên env `Local (2)` khi bỏ tick env trùng; `import_preview_paths` nhận thư mục bất kỳ từ WebView. Filter `demo` của AC-20 yếu — dùng `ac20`.
- M4B đóng có điều kiện: NEEDS-CONFIRM [manual] chờ user kiểm tay trên macOS — M4B AC-13 (13.g: Change… thư mục dữ liệu → app tự khởi động lại, dữ liệu sang thư mục mới), M4B AC-19 (19.j: hộp chọn thư mục native, Show in Finder). Phần tự động PASS. Còn (không chặn): viền trắng 7 px của sidebar che mép trái vùng nội dung.
- M4R đóng có điều kiện: NEEDS-CONFIRM [manual] chờ user kiểm tay trên macOS — M4R AC-08 (Trash/Undo), M4R AC-12 (menu native), M4R AC-13 (đèn giao thông/vibrancy/kéo toolbar), M4R AC-24 (cửa sổ Settings), M4R AC-28 (inactive + so ảnh), M4R AC-30 (Put Back), M4R AC-31 (cửa sổ Workspace Settings); checklist ở `phases/M4R-ui-redesign/M4R-VERIFICATION.md` § NEEDS-CONFIRM.
- M4R còn: cảnh báo a11y `aria-activedescendant` trên `<button>` (SectionTabs, LeakFix); test `acceptance_m3b/auth.rs:940` để lại `outside.pem` trong TMPDIR; lỗi cuộn cửa sổ D71 chưa tái hiện được nguyên nhân gốc (đã khoá cuộn ở gốc). · M5B P3 còn: mutation đảo data/`--var` phía script sống sót (prelude đọc hàng data trước), 1 test gánh cả che arg lỗi + URL item lỗi.
- NEEDS-CONFIRM M1 AC-19 (19.i): đường dẫn kiểu Windows `..\outside` chỉ chạy trên Windows — CI xác nhận: CI `windows-latest` lần kế · NEEDS-CONFIRM M1 AC-26 (gõ được URL bar < 1 s khi mở nguội): cần màn hình mở; flush cache cần sudo — user xác nhận: mở bản release, đọc dòng `startup_ms=` trên stderr
- Chụp ảnh native: shell omp KHÔNG có Screen Recording dù Ghostty đã được cấp → chạy `scripts/shot-window.sh` qua Terminal.app (`open -g -a Terminal x.command`); màn hình phải mở khóa
- NEEDS-CONFIRM M2 AC-16: trên bản release, chuột phải → "Open Link" ở link mô tả không điều hướng cửa sổ; preview HTML response vẫn hiện (guard cho `about:srcdoc`) — MockRuntime không chạy điều hướng thật · NEEDS-CONFIRM M2 AC-23 (23.e/23.f): VoiceOver đọc palette/tab/cây/console/số kết quả; toàn app dùng bằng bàn phím, focus ring thấy, không bẫy focus · NEEDS-CONFIRM M2 AC-24 (24.f): chữ trên sidebar trong suốt đọc được với wallpaper sáng và tối · NEEDS-CONFIRM M2 AC-26 (26.h): cửa sổ phụ giống `main` (titlebar overlay, traffic lights, vibrancy, theme) · NEEDS-CONFIRM M2 AC-27 (27.i): 2 cửa sổ thật — đóng 1 cái không ảnh hưởng cái kia; sửa file workspace A không làm mới cây B · NEEDS-CONFIRM M2 AC-28 (28.g): kéo tab ra ngoài cửa sổ → cửa sổ mới giữ tab; Escape khi đang kéo native → tab ở yên (review C2-1) · NEEDS-CONFIRM M2 AC-30 (30.g): bản release 2 cửa sổ mở nguội < 1 s, RAM rảnh < 150 MB
- NEEDS-CONFIRM M3B AC-02 (02.i) keychain OS thật · AC-09 (09.n) đăng nhập OAuth trình duyệt thật · AC-17 (17.i) proxy hệ thống thật — user, bản release · NEEDS-CONFIRM M3B phần nhìn light/dark: AC-05 (05.g) dialog secret/unlock · AC-10 (10.g) tab Auth + panel OAuth2 · AC-16 (16.d) dialog Cookies · AC-19 (19.c) Settings → Network · AC-21 (21.f) highlight leak — user, bản release
- NEEDS-CONFIRM M4 AC-07 (07.j) import collection + env Postman thật của team · AC-09 (09.f) chạy snippet Python với server thật · AC-14 (14.g) phần nhìn dialog Import/Snippet light/dark — user, bản release (user chấp nhận đóng có điều kiện 2026-12-09)

Logs: `.cache/ckit/feature-run/20261220-1508`
