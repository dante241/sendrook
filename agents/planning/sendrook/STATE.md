---
gsd_state_version: '1.0'
feature: sendrook
ticket: ""
branch: ""
status: planned
active_phase: "M3B"
next_action: execute-phase
next_phases: ["M3B"]
progress:
  total_phases: 15
  completed_phases: 5
  percent: 33
last_updated: "2026-11-18"
---

# State — Sendrook

> Bộ nhớ sống. Đọc ĐẦU TIÊN mỗi session. Giữ < 100 dòng — DIGEST không archive.
> Frontmatter ràng buộc parser: `---` ở ký tự đầu file · KHÔNG comment trong `progress:` · `next_phases` single-line `["M1"]`.
> `ticket`/`branch`: TUỲ CHỌN — điền ở `/feature new` nếu user muốn, để trống được. KHÔNG ép ticket/nhánh.

## Project Reference

See: agents/planning/sendrook/PROJECT.md · ROADMAP: agents/planning/sendrook/ROADMAP.md
**Core value:** API client local-first, mở < 1s, collection git-friendly, cùng engine Rust cho GUI và CLI/CI.
**Current focus:** M3B-auth-net (secret keychain, auth, cookie, mạng doanh nghiệp) — chưa plan. M3 shipped 18/18; M2 đóng có điều kiện, 7 NEEDS-CONFIRM M2 ở Blockers

## Current Position

Phase: M3B-auth-net — M0, M1, M1B, M2, M3 shipped (M1, M2 có điều kiện)
Plan: chưa có (`/feature plan` tạo `phases/M3B-auth-net/`)
Status: M3 SHIPPED 18/18 AC (phase_gate DONE), chờ plan M3B
Vì sao phase này: ROADMAP kế sau M3; M3B cần M3 (biến, header kế thừa) và mở khoá M4/M7/M11.
Last activity: 2026-11-18 — M3 ship: 3 vòng converge (T19–T31 + T23b/T29b), gate cuối TZ7 master `ba473d2` xanh (cargo 745, acceptance_m3 99, UI 998/494, deny)

## Accumulated Context

### Decisions (append, 3-5 cái gần nhất; full ở PROJECT.md — ghi CẢ lý do)
- M0: Cargo workspace, core tách UI — GUI/CLI dùng chung engine
- M0: lưu YAML 1 request/file — git diff được
- M1: Tauri 2 + Svelte 5 + CodeMirror 6 — editor code có sẵn, nhẹ hơn Electron
- M5: rquickjs — chạy script Postman JS cũ
- M0: HTTP hyper + tokio-rustls thay reqwest — đo timing từng chặng, giữ header chính xác
- ALL: luật kiến trúc ở ARCHITECTURE.md là ràng buộc cứng; chuẩn hành vi Postman

### Contract — phase sau CẦN BIẾT (append mỗi khi phase xong)
<!-- Những gì phase này để lại mà phase sau sẽ gọi/dùng. Symbol thật, không mô tả chung. -->
- M0: `sendrook_engine::Engine::{new, create_workspace, open_workspace, open_request_file, execute, execute_blocking}`, `ExecutionResult::{Completed{response,sent,warnings: Vec<Diagnostic>}, Cancelled}`, `EngineError::code()`; `sendrook_http::send(&ResolvedRequest,&SendOptions,CancellationToken)`; `sendrook_workspace::{create,open,save,read_request_file,Opened,FileIndex,MANIFEST}`; model types + `Diagnostic` (i18n)
- M2 (khi đóng): palette `palette-search.ts::searchPalette` + catalog lệnh `commands.ts`; phím tắt `shortcuts.ts::effectiveBindings` (settings có revision CAS); engine `response_filter`/`response_diff` (jq worker process), `example_save`, console `ConsoleStore` (redact khi ghi); app `window_open`/`window_detach`, `windows::navigation_allowed`, `LocalState.windows` (field lạ được giữ)
- M1B: token CSS `app/ui/src/lib/styles/{tokens,base}.css` (UI mới CHỈ dùng `var(--…)`; guard `no-hardcoded-style.test.ts` chặn màu/font literal), `styles/appearance.ts::{applyPlatform, applyAppearance, revealWindow, APPEARANCE_CHANGED}`, `lib/native-menu.ts::{openContextMenu, showContextMenu, disposeContextMenus, setMenuBackend}` (context menu native; component có menu phải `onDestroy(disposeContextMenus)`)
- M3: crate `sendrook_template` (`resolve` → `TemplateResolution`, `references`; ngân sách field 10 000 lần thay / 1 MiB, 1 giá trị lớn/field đi thẳng); model `VarScopes`, `EnvironmentSelection`, `SendContext` (`crates/model/src/vars.rs`); engine `variable_context`, `headers::{merge_headers, inherited_headers}`, `chain::ChainCache` (8 MiB/body, 64 MiB LRU), `Template::hide_values` (lỗi không mang giá trị biến — M3B secret dựa vào đây); Tauri `commands/env.rs` (`env_select`, `globals_set`, …); CLI `--env/--var/--env-file/--strict`

### Files touched (per phase, để resume verify bằng code-intel)
- M0: crates/{model,workspace,http,engine,cli}/**, Cargo.toml, deny.toml, .github/workflows/ci.yml, README.md — commit 6108073..ce5f984
- M2: crates/{model,workspace,engine}/**, app/src-tauri/{src,tests}, app/ui/src/** + tests/acceptance/m2, docs/knowledge/{modules/{engine,app}.md,flows/detach-tab.md} — commit 4737ed1..0476fae (+ docs close)
- M1B: app/ui/src/** (styles, components, cm theme), app/ui/tests/**, app/src-tauri/{src,tests,tauri.conf.json,capabilities}, docs/knowledge/modules/ui.md, scripts/shot-window.sh — commit 46baf2c..5c70b64
- M3: crates/{model,template,engine,http,cli}/**, app/src-tauri/{src,tests,capabilities}, app/ui/src/** + tests/acceptance, docs/knowledge/modules/{engine,template,model}.md, AGENTS.md — commit b87c30f..ba473d2

### Blockers/Concerns
- Follow-up P3 từ M0 (không chặn, gom vào plan M1): hoán đổi tên 2 request + save lỗi giữa chừng có thể mất file (`sendrook-workspace::save`); test chuỗi đổi tên chưa ép lỗi giữa chừng; test umask phụ thuộc máy; thiếu test gzip hỏng → `http.body`; symlink trỏ ra ngoài workspace dùng setting mặc định; bản trùng trên Linux với file tay viết hoa trong vòng đổi tên.
- Hoãn sang M1: chặn đường dẫn file ra ngoài root → UC67 / AR-86; engine API mở workspace đang đồng bộ — bọc/async trước khi gọi từ Tauri (việc kỹ thuật M1). Workspace trust cho script → UC48 (M5).
- NEEDS-CONFIRM (M1 plan, auto): UC32 "thư mục dữ liệu" — M1 chỉ hiện + mở, đổi vị trí dời M4 (M1-CONTEXT Chuyển phase). Follow-up P3 M0 ở trên đã gom vào M1 (T2/T7/T8/T9).
- M1 ship (auto): D43 AC-07.f + D42 AC-20.g + AC-26.a không phải "chặn ngoài tầm" mà là thiếu code → converge T28/T29; AC-17.h (D42 ghi "CI Linux chạy" là sai — runtime test `gtk_window` unimplemented) → T30. D44 so tay: escape giống `compose_url`, giữ.
- NEEDS-CONFIRM M1 AC-19 (19.i): đường dẫn kiểu Windows `..\outside` chỉ chạy trên Windows — CI xác nhận: CI `windows-latest` lần kế
- NEEDS-CONFIRM M1 AC-26 (gõ được URL bar < 1 s khi mở nguội): cần màn hình mở; flush cache cần sudo — user xác nhận: mở bản release, đọc dòng `startup_ms=` trên stderr
- Chụp ảnh native: shell omp KHÔNG có Screen Recording dù Ghostty đã được cấp → chạy `scripts/shot-window.sh` qua Terminal.app (`open -g -a Terminal x.command`); màn hình phải mở khóa
- NEEDS-CONFIRM M2 AC-16: trên bản release, chuột phải → "Open Link" ở link mô tả không điều hướng cửa sổ; preview HTML response vẫn hiện (guard cho `about:srcdoc`) — MockRuntime không chạy điều hướng thật
- NEEDS-CONFIRM M2 AC-23 (23.e/23.f): VoiceOver đọc palette/tab/cây/console/số kết quả; toàn app dùng bằng bàn phím, focus ring thấy, không bẫy focus
- NEEDS-CONFIRM M2 AC-24 (24.f): chữ trên sidebar trong suốt đọc được với wallpaper sáng và tối
- NEEDS-CONFIRM M2 AC-26 (26.h): cửa sổ phụ giống `main` (titlebar overlay, traffic lights, vibrancy, theme)
- NEEDS-CONFIRM M2 AC-27 (27.i): 2 cửa sổ thật — đóng 1 cái không ảnh hưởng cái kia; sửa file workspace A không làm mới cây B
- NEEDS-CONFIRM M2 AC-28 (28.g): kéo tab ra ngoài cửa sổ → cửa sổ mới giữ tab; Escape khi đang kéo native → tab ở yên (review C2-1)
- NEEDS-CONFIRM M2 AC-30 (30.g): bản release 2 cửa sổ mở nguội < 1 s, RAM rảnh < 150 MB

## Log

- 2026-11-15..16 M0 (digest): T1–T9 + converge T10–T19 (6108073..ce5f984 + converge); SHIPPED 14/14 AC, phase_gate DONE, bản đồ `docs/knowledge/` tạo mới; chi tiết ở M0-VERIFICATION.md
- 2026-11-16 Rà soát tính năng: thêm UC39–UC50 vào v1 (M3: UC39–44, M4: UC45–46, M5: UC47–49, M7: UC50) + 6 mục v2; M3 lớn — cân nhắc tách khi plan
- 2026-11-16 Gom v2 vào v1: UC51–UC66, thêm phase M6/M8/M9/M10/M11/M12 (14 phase), ARCHITECTURE §16 (plugin/AI/mock/MCP/git)
- 2026-11-16 M1 (digest): plan --auto 26 AC/23 task → go 6b89ebe..4dae625 → ship vòng 0 14/26 → converge 2 vòng → SHIPPED có điều kiện, user xác nhận [manual] trên bản release; chi tiết ở M1-VERIFICATION.md.
- 2026-11-16 M1B plan --auto: scout UiStyleAudit + TauriMacosNative → CONTEXT 19 AC (D1–D16) + PLAN 15 task; plan-review NEEDS-FIX 10 finding → sửa; spec engine thu hẹp mệnh đề theo file từng task (M1B-engine-specs.json)
- 2026-11-16 M1B go (digest): T0–T13 + TZ (46baf2c..c6d2fa7), fix P0 cửa sổ không hiện (1efdcd2: rAF không chạy khi window ẩn → setTimeout + Rust show sau 3 s), T12 ảnh native qua Terminal.app; converge theo phản hồi user (D17 tab con Postman, D18 cửa sổ hẹp, T14–T20) — engine 24/24
- 2026-11-16 M1B ship --auto: 3 reviewer + 2 tester (mutation từng AC) → vòng 0 12 PASS · 6 FAIL (AC-02/03/11/14/16/21); cross-model review: không có model khác. Converge 1 T21–T26 + TZ4 (7dbc27f..0e6ad20): race menu native, accent ngoài chữ (D21), CodeMirror dark, theme hệ thống khi settings lỗi, lỗ test, convention, CHANGELOG + `docs/knowledge/modules/ui.md`. Re-review 11/11 RESOLVED + 2 P3 → converge 2 T27/T28 (b2b96cd..5c70b64). Gate cuối: UI 377 + 282, cargo app 59, clippy/deny ✓. D19–D21 auto. phase_gate: PASS 17 · NEEDS-CONFIRM 4 → CONDITIONAL; --auto không tự đóng, ROADMAP giữ [~]
- 2026-11-16 M1B SHIPPED: user xác nhận 4 mục [manual] (AC-07/09/10/14) trên app thật → 21/21 PASS, phase_gate DONE; ROADMAP [x]; bản đồ `docs/knowledge/modules/ui.md` đã cập nhật trong T11/TZ4
- 2026-11-16 M2 plan --auto: scout Shell/Response/Console → writer CONTEXT 30 AC · 226 mệnh đề (7 [manual]) · PLAN 21 task (tầng 5·2·7·5·2), D1–D43; plan-review vòng 1 NEEDS-FIX 7 P1 (spec thiếu Phạm vi, chu trình T9/T12, lib.rs 1 chủ, settings path API, bỏ arbitrary_precision, emit_to vẫn tới listener Any → listenWindow, task cùng crate chạy worktree) → sửa; vòng 2 2 P2 → sửa; phase_gate plan exit 0, 0 WARN. Auto-duyệt (thay gate 2)
- 2026-11-16 M2 go (digest): T0–T21 + TZ VERIFIED (engine 21/21). Bài học: acceptance cũ phải theo hợp đồng phase mới (MigrateM1Acc); `}` cột 0 trong ftl vỡ parser; engine_verify chỉ 4 lượt → chạy chuỗi tay từng bước trước; flake jq/`ps` pipe; D57 mở lại root sống chia sẻ phiên chỉ khi cửa sổ khác đang gắn.
- 2026-11-16 M2 ship --auto bắt đầu: 3 reviewer (security/correctness/convention) + 3 tester (crates / app Tauri trong worktree `/tmp/sr-ship-{crates,app}` nhánh `ship/m2-*` / UI cây chính, mutation từng AC). Cross-model review: không có model khác (models.toml roles trống)
- 2026-11-17 M2 ship vòng 0: 15 PASS · 12 FAIL (AC-01/03/08/12/13/16/19/21/26/28/29/30) · 3 NEEDS-CONFIRM [manual] (AC-23/24/27) → M2-VERIFICATION.md. Test thêm 426c1b7..e7821b7 (flake ac07_e: `ps` qua pipe bị worker jq kế thừa — sửa ở test). Converge round 1 T22–T29 + TZ2 nạp engine (append), chạy `engine_ready {worktree:true}`
- 2026-11-17 M2 converge 1 ✓ T22–T30 (engine squash-merge từng task qua review gate; T30 tách từ T27). Re-review: 19/20 RESOLVED + N1–N5 mới. TZ2 FAIL 2 test M1 (perf_response 3.4 s, ac21_a ticks) → GatePerf bisect. Converge 2: T31 (guard about:srcdoc, initial tabs, detach race/pinned, Escape kéo), T32 (write_window extra, console_copy lệch 1). Ghi chú bản đồ engine đã áp vào `docs/knowledge/modules/engine.md` khi ship
- 2026-11-17 M2 converge 2 ✓ T31 (8d83f7c), T32 (4e2fb7d), T33 (5b73fa6: GatePerf bisect — cả 2 test cổng đã fail từ 9b5462c; ac21_a = bug thật watcher dựng trên thread async → chuyển vào blocking closure; perf_response = test đo budget release ở debug → chỉ release như perf_load). TZ2 VERIFIED @5b73fa6 (engine 34/34). Re-test mutation UI (f770348 perf acceptance median) + Rust (0476fae: 2 test AC-28 race), ReReviewC2: C2-2 → T34 (mở workspace không ghi local.yaml) ✓. phase_gate: PASS 23 · FAIL 0 · NEEDS-CONFIRM 7 → CONDITIONAL. Bản đồ: modules/engine.md, modules/app.md, flows/detach-tab.md
- 2026-11-17 M3 T4 ✓ token màu template/nguồn header + contrast (1a0ecd9)
- 2026-11-17 M3 T0 ✓ bộ nghiệm thu acceptance_m3 (engine/cli/app/UI); chú ý: M2 contract capability + m2 palette env-switch sẽ đổi ở T2/T16 (2e444e9)
- 2026-11-17 M3 T1 ✓ model vars + crate template (stub) + deps; CURRENT_FORMAT_VERSION=3; bindings.ts stale tới T2 (c839b21)
- 2026-11-17 M3 T6 ✓ http mang origin header (auto/user, redirect) (bee3d61)
- 2026-11-17 M3 T3 ✓ sendrook-template thuần (tokenize/analyze/references/resolve) (19e0b15)
- 2026-11-17 M3 T7 ✓ tokenizer TS template-tokens.ts (re-spec T7b: thêm module path vào hợp đồng) (5e7118d)
- 2026-11-17 M3 T5 ✓ lưu biến/header/env vào file workspace, format v3, .gitignore .env (re-spec T5b: AC-01.g/i phần engine sang T10) (c50832c)
- 2026-11-17 M3 T2 ✓ bề mặt engine SendContext + mã lỗi + 10 lệnh IPC + bindings; sửa console/fixture theo shape mới (645effc)
- 2026-11-17 M3 T15 ✓ dialog hỏi biến khi gửi + gửi lại (mount 1 dòng ở App.svelte) (57f670d)
- 2026-11-17 M3 T8 ✓ pipeline resolve biến (VarScopes, dynamic, .env/process.env, prompt, strict, console redact theo send); http auto_headers Content-Length (044337d)
- 2026-11-17 M3 T13 ✓ highlight/completion CodeMirror + TemplateOverlay cho input native + KvTable context/promptColumn; lưu ý: bulk-text KvTable mất cờ prompt (99610d3)
- 2026-11-17 M3 T18 ✓ header kế thừa merge_headers + inherited_headers (D25 index) (930f9fa)
- 2026-11-17 M3 T9 ✓ nối request chain.rs (ref/selector/policy/cache LRU 8/64MiB per env); sửa chuỗi chain_multiple giữ token (6329360)
- 2026-11-17 M3 T10 ✓ config ops env/globals/item_config + vars_revision + event; re-spec T10b (ipc.rs là red file) (391a2a0)
- 2026-11-17 M3 T14 ✓ InheritedHeaders + ItemConfigDialog + Sent origin + warnings viewer; sidebar menu configure (2b6bd1b)
- 2026-11-17 M3 T12 ✓ env store + EnvSelector/EnvSwitchDialog/ManageEnvironments; env-switch palette bật; harness workspace_tree no_workspace; confirm-dialog theo WorkspaceMenu (08b1212)
- 2026-11-17 M3 T11 ✓ CLI --env/--var/--env-file/--strict; EngineError::Strict mang warnings (84535cc)
- 2026-11-17 M3 T16 ✓ workspace-toolbar + EnvSelector + ManageEnvironments + env.load khi mở workspace (3694f3a)
- 2026-11-17 M3 T17 ✓ CHANGELOG + docs/knowledge maps (model/template/tests mới) (b5b9bc5)
- 2026-11-17 M3 TZ ✓ bộ nghiệm thu + hồi quy toàn bộ xanh; PromptField export, active_env null bỏ, sửa fixture acceptance cũ (e6cf32a)
- 2026-11-18 M3 ship bắt đầu: 3 reviewer (security/correctness/convention, cây chính, chỉ đọc) + 4 tester (UI cây chính; core/chain/app ở worktree `/tmp/sr-ship-m3-{core,chain,app}` nhánh `ship/m3-*`, mutation từng AC). Phạm vi diff b87c30f..106f9d1. Cross-model review: không có model khác (models.toml roles trống) — reviewer correctness kiêm soát "test có đo AC không"
- 2026-11-18 M3 ship vòng 0: 8 PASS · 10 FAIL (AC-03/04/05/08/09/11/14/15/16/17 — mọi test xanh + mutation ✓, FAIL do review: SEC-1 bùng nổ mở rộng, SEC-2 lộ giá trị qua `http.invalid_url`, highlight UI bỏ `ctx.issues`, prompt mất khi bulk edit, `local.yaml`/`.env` lỗi chặn mọi send…) → M3-VERIFICATION.md. Test ship merge master `a4ec360`, `0a3ac92`, `493075c`, `424cbc5`. User duyệt converge round 1 T19–T26 + TZ5 (bỏ dọn engine C13–C16); engine append, `engine_ready {worktree:true}` (target/node_modules clone APFS vào worktree)
- 2026-11-18 M3 converge round 1 xong (18e4574..560f2a6 + TZ5): T19–T26 + T23b (hồi quy T23 tách riêng theo review engine); gate xanh (cargo 734, acceptance_m3 99, UI 992/494). Re-review → 15 PASS · 3 FAIL: AC-05 (N1 ngân sách 1 MiB chặn giá trị đơn lớn), AC-14 (N2 nháy lạc nuốt entry `.env` sau), AC-17 (R1 `http.read_file`/`http.dns` lộ giá trị). User duyệt round 2 T27–T30 + TZ6 (bỏ layering per-package)
- 2026-11-18 M3 converge round 2 (T27–T30 + T29b hồi quy `path_outside`) → re-review 17/18 (N8: giá trị lớn chỉ qua khi đứng đầu field); round 3 T31 (ba473d2). TZ7 gate xanh trên master. M3 SHIPPED 18/18 AC, phase_gate DONE; knowledge maps engine.md (hide_values) + template.md (ngân sách) cập nhật; P3 còn mở ghi ở M3-VERIFICATION.md

## Session Continuity

Stopped at: M3 SHIPPED (18/18 AC, `M3-VERIFICATION.md`, commit cuối ba473d2 + docs close). P3 không gắn AC còn mở (dọn engine C13–C16, layering per-package, copy value trước khi kiểm cỡ, response tab đóng giữa lúc gửi) — ở M3-VERIFICATION.md "Còn mở".
Next: session mới → `/feature plan` cho M3B-auth-net. Lưu ý: secret phải đi qua `Template::hide_values`/console redact sẵn có (AC-17 M3); `http.connect`/`http.tls` hide chưa có test tự động; 7 NEEDS-CONFIRM M2 vẫn ở Blockers.

<!-- RESUME RULE: session mới đọc STATE xong PHẢI verify Contract bằng ground-truth
     trước khi code tiếp: `codegraph query "<symbol>"` / `xd://mcp__codebase_memory_mcp_search_graph`
     các symbol trong Contract (tồn tại thật?) + `xd://mcp__codebase_memory_mcp_detect_changes` (code đổi gì từ session
     trước). State ghi ý định, code ghi sự thật — lệch nhau thì tin code, sửa STATE. -->
<!-- DONE RULE: kết thúc phase = rewrite STATE (Position/Decisions/Contract/Files/Next)
     TRƯỚC khi báo done. Chưa rewrite = phase chưa xong. -->
- 2026-11-18 M3B T1 ✓ model auth/network/secret + crate sendrook-auth (stubs) + deps; spec literal `""` (serde-saphyr) — re-red (7073e49)
- 2026-11-18 M3B T3 ✓ bề mặt http: SendOptions mới, CookieJar/ProxyResolver stub, http.pac/proxy_auth, Debug che (9eb8018)
- 2026-11-18 M3B T6 ✓ workspace: hàng secret value "", vars.secret_in_file, AUTH_FORMAT_VERSION 4 lười; map workspace.md để T24 (ae24498)
- 2026-11-18 M3B T4 ✓ auth Basic/Digest/SigV4 (vector RFC 7617/7616, AWS suite; non-S3 mã hoá path 2 lần) (277c09b)
- 2026-11-18 M3B T5 ✓ auth JWT/OAuth1/OAuth2/PKCE; callback thiếu code → Unsupported (T13 cân nhắc variant riêng) (76f6d1c)
- 2026-11-18 M3B T9 ✓ TLS cert theo host (PEM/PKCS#12), nhiều CA, cache config theo mtime; host_matches ở proxy.rs (7a10215)
- 2026-11-18 M3B T8 ✓ proxy Env/System(proxy-watch)/PAC(QuickJS 2s, cache 10')/NO_PROXY/failover/Basic proxy auth; base64 riêng trong connect.rs (đổi sang sendrook_auth::basic khi dọn) (53a5192)
