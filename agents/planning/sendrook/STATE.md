---
gsd_state_version: '1.0'
feature: sendrook
ticket: ""
branch: ""
status: executed
active_phase: "M12C"
next_action: ship-phase
next_phases: ["M13"]
progress:
  total_phases: 29
  completed_phases: 27
  percent: 93
last_updated: "2026-12-18"
---

# State — Sendrook
> Bộ nhớ sống. Đọc ĐẦU TIÊN mỗi session. Giữ < 100 dòng — DIGEST không archive.
> Frontmatter ràng buộc parser: `---` ở ký tự đầu file · KHÔNG comment trong `progress:` · `next_phases` single-line `["M1"]`.

## Project Reference

See: agents/planning/sendrook/PROJECT.md · ROADMAP: agents/planning/sendrook/ROADMAP.md
**Core value:** API client local-first, mở < 1s, collection git-friendly, cùng engine Rust cho GUI và CLI/CI.
**Current focus:** M12B-mcp-server (UC61) → M12C-assistant-agent; M12R shipped DONE 2026-12-17. Chế độ `--all --auto` (user); quyết không tự được → NEEDS-CONFIRM ở USER-REVIEW.md

## Current Position

Phase: M12C-assistant-agent — M0…M12B shipped (M12B có điều kiện: 33/35 AC PASS, NEEDS-CONFIRM AC-34 test-release dưới tải + AC-35 demo Claude Desktop)
Plan: `phases/M12C-assistant-agent/M12C-01-PLAN.md` (19 task T0a,T0b,T0c,T1–T15,TZ; 43 AC (41 auto + 2 manual); D1–D59; plan-review 4 lens NEEDS-FIX → fix → vòng 2 NEEDS-FIX → sửa trực tiếp, khoá; `phase_gate --check plan` exit 0, 4 WARN no-red UI T12–T15 (D38)); width 1·2·1·2·3·2·2·2·1·1·1·1; đường găng Rust T1→T2→T3→T4→T10→T5→T6→T7→T8→T9→T11→TZ; base `6a46ba87`
Status: M12C go XONG 2026-12-19 — 19/19 engine task, cổng M12C-GATE.steps xanh 75/75 (TMPDIR riêng), 43/43 AC có bằng chứng; D60–D64 thêm lúc go. Tiếp: ship. M12T: chờ user ra lệnh plan.
Last activity: 2026-12-19 — go M12C xong (gate 75/75 sau 3 lần chạy: lần đỏ do mã AC trong comment đã sửa ce5fe34e, các lần đỏ khác do máy chung tải cao / SIGTERM / TMPDIR chung)

## Accumulated Context

### Decisions (append, 3-5 cái gần nhất; full ở PROJECT.md — ghi CẢ lý do)
- M11B: Don't Enable → `disabled` không grant (bật lại chạy không quyền; cấp lại = cài lại, NEEDS-CONFIRM); `wasm()` hash lại mỗi lần gọi, lệch → fail closed; log plugin che rồi mới cắt
- M7B: crate `sendrook-grpc`/`sendrook-mcp` trên h2/http của mình (D27); che secret history một luật cho mọi loại request; MCP stdio sau trust gate, env sạch, dừng cả process group — bảo mật xuyên phase
- ALL: luật kiến trúc ở ARCHITECTURE.md là ràng buộc cứng; chuẩn hành vi Postman

### Contract — phase sau CẦN BIẾT (append mỗi khi phase xong)
- M12B: crate L5 `sendrook-mcp-server` (`McpServer`, `Toolbox`, ports `Workspaces`/`PermissionAsker`, `bridge_blocking`/`probe_blocking`/`serve_stdio_blocking`, `PORT_MIN`); L3 `sendrook_mcp::server::{Dispatcher, answer_http, serve_lines, Tools, CallCx, CallError, VERSION_KEY}`; engine `request_masked`/`MaskedRequest`, `send_json_masked`/`MaskedSend`, `trusted_gate`, `leaks::mask_text`; model `McpServerSettings`, `McpActivity`, `McpAsk`, `MCP_SERVER_{DEFAULT_PORT,PORT_MIN}`, `SecretScope::McpServer`; app `AppState.{mcp_tools: Arc<dyn Tools>, mcp_server, mcp_asks}`, IPC `mcp_server_*`, events `mcp-server://{status,activity,ask,ask-closed}`; UI `stores/mcp-server.ts`, `modalOpen()`.
- M12R: crate `sendrook-{process,platform,storage,test-support,monitor,report,load,mock,ai,proto-mqtt}` (bảng lớp ARCHITECTURE.md = `layering.rs::allowed()`); engine dựng bằng `SharedOptions::new(Arc<dyn SecretStores>)` + `protocols: sendrook_platform::protocols::registry()`; app `AppOptions::secret_stores`; `model::protocol_api::{Protocol, LiveProtocol, ProtocolRegistry, RequestKind::capabilities}`; spawn chỉ qua `sendrook-process` (clippy cấm `Command::new`); `Engine::{downgrade, ai_api_key, session_target_label}`, `WeakEngine::is`; M12B MCP server = crate mới ở lớp của nó + đăng ký ở composition root
- M11B: crate `sendrook-plugin` (`parse_manifest`, `embedded_manifest`, module check, `Runtime` wasmtime 51 Cranelift, `host_allowed`), model `Auth::Plugin`/`PluginManifest`/`InstalledPlugin`/`PluginCatalog`, `CURRENT_FORMAT_VERSION` 11, engine `plugins::{call, auth, functions, import, store, lifecycle}`, 7 IPC `plugin_*` + `plugins://changed`; M13 ký cần `allow-unsigned-executable-memory` + `allow-jit` (hoặc Pulley)
- M11A: `sendrook_model::{ColorTheme*, ThemeDef, ActiveTheme, ThemeCatalog, TemplateKind, SnippetDef, TemplateInfo, TemplateList}`, `UserSettings.color_theme`, `effective_mode()`; engine `themes()/theme_install/preview/remove/export/active_theme`, `register_external_theme(id, ThemeSource::Plugin{plugin_id}, bytes)`/`unregister_external_theme`, `templates()/template_*`, `snippet_save`, `create_request_from_template`, `insert_snippet`, `subscribe_templates()`; app window `extensions` (singleton, `extensions://select`), events `themes://changed`/`templates://changed`; UI `windowLook(root).theme(active)`, `DEFAULT_COLOR_THEME`
<!-- Những gì phase này để lại mà phase sau sẽ gọi/dùng. Symbol thật, không mô tả chung. -->
- M0: `sendrook_engine::Engine::{new, create_workspace, open_workspace, open_request_file, execute, execute_blocking}`, `ExecutionResult::{Completed{response,sent,warnings: Vec<Diagnostic>}, Cancelled}`, `EngineError::code()`; `sendrook_http::send(&ResolvedRequest,&SendOptions,CancellationToken)`; `sendrook_workspace::{create,open,save,read_request_file,Opened,FileIndex,MANIFEST}`; model types + `Diagnostic` (i18n)
- M2 (khi đóng): palette `palette-search.ts::searchPalette` + catalog lệnh `commands.ts`; phím tắt `shortcuts.ts::effectiveBindings` (settings có revision CAS); engine `response_filter`/`response_diff` (jq worker process), `example_save`, console `ConsoleStore` (redact khi ghi); app `window_open`/`window_detach`, `windows::navigation_allowed`, `LocalState.windows` (field lạ được giữ)
- M1B: token CSS `app/ui/src/lib/styles/{tokens,base}.css` (UI mới CHỈ dùng `var(--…)`; guard `no-hardcoded-style.test.ts` chặn màu/font literal), `styles/appearance.ts::{applyPlatform, applyAppearance, revealWindow, APPEARANCE_CHANGED}`, `lib/native-menu.ts::{openContextMenu, showContextMenu, disposeContextMenus, setMenuBackend}` (context menu native; component có menu phải `onDestroy(disposeContextMenus)`)
- M3: crate `sendrook_template` (`resolve` → `TemplateResolution`, `references`; ngân sách field 10 000 lần thay / 1 MiB, 1 giá trị lớn/field đi thẳng); model `VarScopes`, `EnvironmentSelection`, `SendContext` (`crates/model/src/vars.rs`); engine `variable_context`, `headers::{merge_headers, inherited_headers}`, `chain::ChainCache` (8 MiB/body, 64 MiB LRU), `Template::hide_values` (lỗi không mang giá trị biến — M3B secret dựa vào đây); Tauri `commands/env.rs` (`env_select`, `globals_set`, …); CLI `--env/--var/--env-file/--strict`
- M3B: crate thuần `sendrook_auth::{basic, digest, sigv4, jwt, oauth1, oauth2, pkce}` + `AuthError::args()`; model `Auth`, `WireAuth`, `InheritedAuth`, `NetworkSettings`, `Variable.secret`, `ItemConfig.auth`; engine `secrets` (`SecretStore`, `KeyringStore`/`AgeFileStore`/`FallbackStore`, `secret_set/reveal/unlock`), `auth::{effective_auth, apply_auth}`, `oauth2::{access_token, oauth2_authorize, entropy, warm_preview}`, `cookies` (jar/workspace, CAS revision, `cookies://changed`), `network` (`send_options`, `user_only_host`), `leaks::scan` + `secret_extract`, `console_redact` che cả giá trị đã percent-decode; `send_one` kiểm `check_files`/`check_cert` trước `apply_auth`; http `CookieJar`, `ProxyResolver`, client cert theo host; Tauri `open_link` (http/https); CLI `--cookie-jar`, `--cacert`, `SENDROOK_SECRET_STORE`; format workspace v4. Chi tiết: ROADMAP "M3B export" + `docs/knowledge/modules/{auth,engine,http}.md`
- M4C: `sendrook_import::{parse_file, bruno::{parse, parse_collection}, har::parse, swagger2::parse, export::{har, openapi}::export}`; model `ImportFormat::{Bruno, Har, Swagger2}`, `ExportFormat::{Har, Openapi3}`, `ImportBatch`/`ImportSource`/`ImportItem`; engine `import_preview_paths` → `ImportBatch` (walk 200 file/200 MiB, không theo symlink), `import_commit(include)`, export folder HAR/OpenAPI 3.0.3 (gộp kế thừa, che secret); Tauri `import_preview_paths`; CLI `import PATH...`, `export --as har|openapi3`; UI `DropOverlay`, `lib/import/drop.ts::setDropBackend`, `export-collection.ts::EXPORT_FILES` — M9 dùng export OpenAPI 3

- M5B: `Engine::{run_collection, run_collection_blocking, open_run_path, send_json, send_error_json_blocking}`, `report::{run_junit, run_json, send_error_json, set_send_error, diagnostic}`, `load_run_data`, model `Run*`/`RunEvent` (specta) + `SendContext.{data, iteration}`, `pm.iterationData`; CLI `sendrook run`, `send --format json`, `--trust`. M5C cần: `RunOptions.requests`, `RunEvent` qua mpsc; tự quyết `IterationDone` khi dừng giữa iteration + bản nháp trong runner (D40)

### Files touched (per phase, để resume verify bằng code-intel)
- M12B: crates/{mcp-server,mcp/src/server*,engine/src/{history_mask,send,leaks,trust,settings,error}.rs,model/src/mcp_server*,cli/src/mcp.rs}, app/src-tauri/src/{mcp_asks.rs,commands/{mcp_server,trust,settings}.rs,windows.rs,lib.rs}, app/ui/src/lib/{stores/mcp-server.ts,components/{assistant/Mcp*,settings/McpServerSettings}.svelte}, locales/*/{assistant,settings}.ftl, tools/fidelity
- M11B: crates/plugin/**, crates/{model,workspace,template,engine,import,cli}/** (plugins, auth, send, export), app/src-tauri/{src/commands/plugins.rs,tests,capabilities}, app/ui/src/lib/components/{extensions,auth,import}, examples/plugins/token-auth, docs/knowledge/modules/plugin.md
- M11A: crates/{model,workspace,engine}/** (themes, templates, watch), app/src-tauri/{src,tests,capabilities}, app/ui/src/** (window-look, extensions, settings, sidebar/kv/body) + tests/acceptance/m11a, locales/**, tools/fidelity, docs/knowledge/modules/{themes,engine,app,ui,workspace}.md — 924a8fb3..HEAD
- M7A/M7B: crates/{model,http,engine,grpc,mcp,import,cli,store}/**, app/src-tauri/{src,tests}, app/ui/src/lib/{components/protocols,stores}, locales/*/{protocols,grpc,mcp,errors}.ftl, docs/knowledge/{modules/grpc,mcp}.md

### Blockers/Concerns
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

## Log
- 2026-12-18 M12B ship: review security(1 P1)/correctness/convention + mutation 31→26 killed; converge CV1–CV7; cổng 69/70 (test-release flaky dưới tải) → đóng có điều kiện theo user
- 2026-12-19 M12B go: 22 task (red-first; 3 lần chạy lại red do test đổi sau red: cargo fmt, clippy borrow, test hủy), cổng 70/70 sau converge TC1–TC3
- 2026-12-18 M12B plan auto-approved: 3 scout (server-core, app-ui, mcp-spec) → discuss D-1…D-12 → writer → plan-review 4 lens (NEEDS-FIX) → sửa → vòng 2 (NEEDS-FIX: gate chưa sửa, N1–N11) → sửa; phase_gate plan exit 0
- 2026-12-17 M12R ship ✓ cổng 28/28 (bước 20–28 chạy lại riêng), phase_gate DONE 7/7; ROADMAP [x]; active_phase → M12B
- 2026-12-17 M12R ship: review 3 lens + mutation 25/25; converge T34 (13a3aa51) T35 (be80e58d) T36 (6f1e0518) T37 (17bb8e1e) T38 (0bb38fb5) T39 (913d1d1e); cổng chạy lại dừng tay (test-workspace 1 fail mqtt nghi flaky)
- 2026-12-16 M12R T31 ✓ cập nhật bản đồ kiến thức cho module đã chuyển: `docs/knowledge/INDEX.md`, `modules/{engin (03dd46f8)
- 2026-12-16 M12R T0 ✓ viết bộ test nghiệm thu theo mệnh đề — tester, black-box từ CONTEXT (mệnh đề + Luật trích  (8370185c)
- 2026-12-16 M12R T32 ✓ đo và ghi `agents/planning/sendrook/RUN-REPORT.md` mục M12R: LOC engine (`crates/engine/sr (904ded5f)
- 2026-12-16 M12R T33 ✓ đồng bộ thân 5 rule tầng với kiến trúc mới (D29): `rust-feature-crates` (crate L5 dùng `En (09ebad56)
- 2026-12-16 M12R T30 ✓ crate `sendrook-proto-mqtt` (`crates/proto-mqtt`, L3, deps model + rumqttc `default-featur (f3efbe41)
- 2026-12-16 M12R T29 ✓ seam engine: `Dialect::Ext(Box<dyn LiveProtocol>)`/`Kind::Ext`, `mqtt_open` → `stream_open (e6ed21a0)
- 2026-12-16 M12R T28 ✓ quét capability trong `send.rs` (413–418, 1661) và `session.rs` (919, 1141, arm `_` của 15 (04ec5487)
- 2026-12-16 M12R T27 ✓ `crates/model/src/protocol_api.rs`: `ProtocolCapabilities` + `RequestKind::capabilities()` (b24724a6)
- 2026-12-16 M12R T26 ✓ crate `sendrook-ai`: `ai.rs` + `ai/*` + `secrets.rs::ai_key_state`; `Engine.ai` + `SharedO (f0cffb1a)
- 2026-12-16 M12R T25 ✓ facade AI trong engine: `Engine::response_snapshot(id)` thay field riêng `engine.responses (7f649a0a)
- 2026-12-16 M12R T24 ✓ crate `sendrook-mock`: `mock.rs` + `mock/*` + phần mock của `saved.rs` (xoá `saved.rs`) +  (29d5241f)
- 2026-12-16 M12R T23 ✓ port `OwnWrites` (`crates/engine/src/ports.rs`) + `Engine::set_own_writes`; `ops.rs`/`spec (21544e1c)
- 2026-12-16 M12R T22 ✓ crate `sendrook-load`: `load.rs` + `load/*` + phần load của `saved.rs` + `write_load_repor (6ed21625)
- 2026-12-16 M12R T21 ✓ facade load trong engine: `Engine::load_prepare`, `Engine::send_isolated`, công khai `disc (3a3d6166)
- 2026-12-16 M12R T20 ✓ crate `sendrook-report`: formatter thuần của `report.rs` + `report/html.rs` (json, junit,  (b87a2521)
- 2026-12-16 M12R T19 ✓ crate `sendrook-monitor`: `monitor.rs`, `schedule.rs`, phần monitor của `saved.rs`, `Monit (86e1ac42)
- 2026-12-16 M12R T18 ✓ `report::diagnostic` → `EngineError::diagnostic(&self) -> Diagnostic` trong `error.rs`; ca (b66478f3)
- 2026-12-16 M12R T17 ✓ chuyển helper thuần: `canonical_root`/`checked`/`real_path` send.rs → `paths.rs` (caller ` (e0b91551)
- 2026-12-16 M12R T16 ✓ data-dir mover → `crates/storage/src/data_dir.rs` (`DataDirFs`, `MoveStep`, `start`, `chec (f7beb099)
- 2026-12-16 M12R T15 ✓ I/O file jar cookie theo workspace (đọc khi mở = `load`, ghi sau send = `save`, xoá khi xo (ee394cb0)
- 2026-12-16 M12R T14 ✓ `HistoryStore` + `impl HistoryStore for History` từ `engine/src/history.rs` sang `crates/s (8a0893be)
- 2026-12-16 M12R T13 ✓ `FAIL_AFTER` (`thread_local!` của workspace) + `fail_after_writes` + 4 `count_write` dưới  (4e5e5677)
- 2026-12-16 M12R T12 ✓ `NEXT_ID` (undo) → `EngineShared.undo_ids: AtomicU32`, `UndoStack::push(&mut self, ids: &A (4df84ef6)
- 2026-12-16 M12R T11 ✓ `CONFIGS` của `http/tls.rs` → `pub struct TlsConfigs` (`Default`), `SendOptions.tls: Arc<T (558bd89d)
- 2026-12-16 M12R T11 ✓ `CONFIGS` của `http/tls.rs` → `pub struct TlsConfigs` (`Default`), `SendOptions.tls: Arc<T (5628e487)
- 2026-12-16 M12R T10 ✓ `sendrook-platform` nhận `KeyringStore`, `os_store`, `keyring_error`, `AgeFileStore`, `Fal (5628e487)
- 2026-12-16 M12R T9 ✓ chuyển port `SecretStore`, `SecretError`, `MemoryStore`, `UnavailableStore`, `secret_key`  (b5de035a)
- 2026-12-16 M12R T8 ✓ đổi tên `sendrook-store` → `sendrook-storage` (`git mv crates/store crates/storage`), cập  (7fd3d6ff)
- 2026-12-16 M12R T7 ✓ bật `disallowed-methods` trong `clippy.toml` (D8); `#![cfg_attr(test, allow(clippy::disall (b454a016)
- 2026-12-16 M12R T6 ✓ crate `sendrook-platform` (`crates/platform`, L6a) với `shell::ShellPath` thay `app/src-ta (29f7ddf2)
- 2026-12-16 M12R T6 ✓ crate `sendrook-platform` (`crates/platform`, L6a) với `shell::ShellPath` thay `app/src-ta (b366a633)
- 2026-12-16 M12R T5 ✓ port `GitSpawner` trong `crates/git/src/ports.rs`; `Cli::new` nhận `Arc<dyn GitSpawner>`;  (dbf2e4e1)
- 2026-12-16 M12R T4 ✓ chuyển 4 chỗ spawn của engine (P1 `git.rs` `available`, P2 `run_git`, P3 `transform.rs` `j (98962974)
- 2026-12-16 M12R T3 ✓ crate `sendrook-process` (`crates/process`, L2, deps `libc` [unix] + `tokio` feature `proc (8d2c74bb)
- 2026-12-16 M12R T2 ✓ crate `sendrook-test-support` (`crates/test-support`): `git mv crates/engine/src/fixture{, (49debeff)
- 2026-12-16 M12R T1 ✓ chuyển `ARCHITECTURE.md` từ thư mục planning lên root (`git mv`), viết lại AR-01/03/80, thêm AR-06/07/08 + bảng crate (34be38c8)
- 2026-12-16 M12R plan auto-approved: 3 scout → writer → plan-review 4 lens (NEEDS-FIX) → sửa → vòng 2 (NEEDS-FIX: storage filter, AC-05 SCC → D32) → sửa; phase_gate plan exit 0; engine_plan nạp
- 2026-12-16 M12A ship: review 3 lens + mutation 122 (16 sống → test mới), converge T16–T19; gate xanh; đóng có điều kiện
- 2026-12-16 M12A go xong 18/18 (red audit nhiều vòng: spec làm rõ AC-09.c ≥4, size line, mid-stream error shapes; D46–D50 fidelity); TZ xanh `3fc96452`
- 2026-12-16 user: M12D cloud providers chưa cần → backlog (deferred)
- 2026-12-16 user: M12A giữ 1 lượt; agent (tool-use nhiều vòng dùng tool MCP M12B + Allow/Deny) → phase mới M12C-assistant-agent sau M12B; cloud providers đổi tên M12D
- 2026-12-16 M12A plan auto-approved: writer → plan-review 4 lens (NEEDS-FIX) → vòng 2 (NEEDS-FIX) → sửa; 19 task/35 AC; phase_gate plan exit 0

## Session Continuity
Chế độ (user): `--all --auto`, không dừng hỏi; user ngủ → go M12R tự động tới hết.
Stopped at: M12C go xong, chưa ship.
Resume: `/feature ship` M12C (review 3 hướng + mutation + converge → M12C-VERIFICATION.md → phase_gate --check verification). Cổng: chạy với `export TMPDIR=$(mktemp -d /tmp/sendrook-gate.XXXX)` (response_store ac_10_f quét TMPDIR chung).
Bài học go M12R: (1) test đơn vị trong file impl (`src/x/tests.rs` + `mod tests;`) đụng red-first guard → đặt test ở binary test có sẵn (`tests/<bin>/<mod>.rs` + 1 dòng `#[path]` mod); file cha test lớn để ngoài `files` lúc red, thêm lại trước advance. (2) Auditor từ chối test ghim tên tham số/kiểu/bố cục/câu chữ; chỉ gọi API spec ghi chữ ký.
NEEDS-CONFIRM mới: T10: cli `file` mode age file now at engine workspace root `<root>/.sendrook/secrets.age` (before: root found by walking up from the request file) — expected same; guard moved_secret_ports_cli_adds_no_storage_dep relaxed to normal deps only (cli/app take storage as dev-dep); T10 spec re-split as T10b after 6 audit refusals (K1–K7, keychain() fallback [manual]). | T15: engine builds `DirCookieFiles` from the data dir itself (D14) — conflicts with rule rust-engine 'only roots build adapters'; confirm or move construction to roots later. | T16: storage→sendrook-workspace edge is UNUSED in code (cargo warns unused dependency) — mandated by contract (d) I added; converge at ship: drop edge, allowed(), ARCH row, and test (d). | T19: settings.rs helpers (Scoped, in_scope, upsert, remove, require_name, not_found…) made pub beyond D18 (orphan rule); new pub Engine::session_target_label (async) to keep wait-for-session semantics. | T22: write_load_report stays in sendrook-report (needs report's HTML helpers; load→report edge would be a same-layer L5 edge) — contract amended (auto). | T22: engine `pub use sendrook_http::CookieJar` added so sendrook-load can hold per-user jars without an http edge. | T23: new Engine::downgrade()/WeakEngine::upgrade() + async session_workspace so mock reload keeps weak refs (no leak). | T24: sendrook-mock deps widened to {engine, model, spec, workspace} (needs spec types + read_spec) instead of engine re-exporting crates. | T26: sendrook-ai deps = {engine, model} + http/script/import/storage it really uses (auto re-spec). | T26: AiService is one per app (was per engine); older layering tests ac01b/ac04a accept sendrook-ai as storage/script user. | Slice gate T26: 2 old pins (acceptance_m4b ac01_b, script ac04_a) updated for sendrook-ai in a separate commit 6f6da482 outside the engine loop. | T27: sendrook-model gains `base64` dep (moved `shown` encodes binary previews). | T30: SetupCx gains `spec: &Request`; HandshakeAnswer::Accepted gains `row: Option<Row>` (CONNACK logged before Open as today). | T33: rust-protocol-crates rule lets grpc/mcp keep own thiserror enums until they go through Protocol (softer than brief). | Gate TZ: AgeFileStore::open dùng trần scrypt cố định 24 (trước: age mặc định = đo tải lúc mở + 4, từ chối file của chính user khi máy bận) — đổi hành vi ngoài refactor, commit riêng d8b69bd5.

<!-- RESUME RULE: session mới đọc STATE xong PHẢI verify Contract bằng ground-truth
     trước khi code tiếp: `codegraph query "<symbol>"` / `xd://mcp__codebase_memory_mcp_search_graph`
     các symbol trong Contract (tồn tại thật?) + `xd://mcp__codebase_memory_mcp_detect_changes` (code đổi gì từ session
     trước). State ghi ý định, code ghi sự thật — lệch nhau thì tin code, sửa STATE. -->
<!-- DONE RULE: kết thúc phase = rewrite STATE (Position/Decisions/Contract/Files/Next)
     TRƯỚC khi báo done. Chưa rewrite = phase chưa xong. -->
