---
gsd_state_version: '1.0'
feature: sendrook
ticket: ""
branch: ""
status: executing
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
**Current focus:** M3B-auth-net (secret keychain, auth, cookie, mạng doanh nghiệp) — đang go (7/26). M3 shipped 18/18; M2 đóng có điều kiện, 7 NEEDS-CONFIRM M2 ở Blockers

## Current Position

Phase: M3B-auth-net — M0, M1, M1B, M2, M3 shipped (M1, M2 có điều kiện)
Plan: `phases/M3B-auth-net/M3B-CONTEXT.md` (22 AC, D1–D29) + `M3B-01-PLAN.md` (26 task) + `M3B-engine-plan.json`
Status: executing — engine 7/26 DONE
Vì sao phase này: ROADMAP kế sau M3; M3B cần M3 (biến, header kế thừa) và mở khoá M4/M7/M11.
Last activity: 2026-11-18 — M3B go: T1,T3–T6,T8,T9 merged qua review gate engine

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
- 2026-11-16..17 M2 (digest): plan --auto 30 AC/21 task → go T0–T21+TZ → ship vòng 0 15/30 → converge 2 vòng (T22–T34) → CONDITIONAL (7 NEEDS-CONFIRM [manual] ở Blockers); chi tiết M2-VERIFICATION.md
- 2026-11-17..18 M3 (digest): go T0–T18+TZ (1a0ecd9..e6cf32a) → ship vòng 0 8/18 → converge 3 vòng (T19–T31, 18e4574..ba473d2) → SHIPPED 18/18, phase_gate DONE; P3 mở ở M3-VERIFICATION.md "Còn mở"
- 2026-11-18 M3B plan --auto: 3 research (secrets/auth/net) → writer CONTEXT 22 AC + PLAN 26 task (tầng 2·4·4·8·5·1·2), D1–D29 auto; plan-review vòng 1 NEEDS-FIX 6 P1 → sửa; vòng 2 3 sửa nhỏ → READY; phase_gate plan exit 0. Auto-duyệt (thay gate 2) (e5193df)
- 2026-11-18 M3B T1 ✓ model auth/network/secret + crate sendrook-auth (stubs) + deps; spec literal `""` (serde-saphyr) — re-red (7073e49)
- 2026-11-18 M3B T2 ✓ bề mặt engine (secrets/auth/oauth2/cookies/leaks/network/sensitive stub, MemoryStore thật), hook D21, 14 lệnh IPC + bindings, mã lỗi (+auth.unsupported); event qua Engine::subscribe_events riêng; CÒN NỢ: UI ItemConfigDialog + app acceptance_m3 gọi item_config_set thiếu auth (T23/TZ) (2e9cebc)
- 2026-11-18 M3B T3 ✓ bề mặt http: SendOptions mới, CookieJar/ProxyResolver stub, http.pac/proxy_auth, Debug che (9eb8018)
- 2026-11-18 M3B T6 ✓ workspace: hàng secret value "", vars.secret_in_file, AUTH_FORMAT_VERSION 4 lười; map workspace.md để T24 (ae24498)
- 2026-11-18 M3B T4 ✓ auth Basic/Digest/SigV4 (vector RFC 7617/7616, AWS suite; non-S3 mã hoá path 2 lần) (277c09b)
- 2026-11-18 M3B T5 ✓ auth JWT/OAuth1/OAuth2/PKCE; callback thiếu code → Unsupported (T13 cân nhắc variant riêng) (76f6d1c)
- 2026-11-18 M3B T9 ✓ TLS cert theo host (PEM/PKCS#12), nhiều CA, cache config theo mtime; host_matches ở proxy.rs (7a10215)
- 2026-11-18 M3B T7 ✓ http per-hop Digest (401 retry, stale)/SigV4 (ký mỗi hop, URL query), bỏ auth khác origin, CookieJar cookie_store mọi hop; rebase xử lý xung đột exchange với T8 (48d3aa7)
- 2026-11-18 M3B T8 ✓ proxy Env/System(proxy-watch)/PAC(QuickJS 2s, cache 10')/NO_PROXY/failover/Basic proxy auth; base64 riêng trong connect.rs (đổi sang sendrook_auth::basic khi dọn) (53a5192)

## Session Continuity

Stopped at: M3B go — 9/26 xong (T1–T9). Đang chạy: T2 (bề mặt engine/IPC, worktree task-T2-*), T7 (http per-hop auth + cookie jar), T0 (3 tester: core/adapters/UI trong worktree task-T0-*). Engine state `.cache/ckit/engine/state.json` (spec đã sửa tay: T1 AC-06.f/22.b, T2 AC-20.e/22.d, T5 AC-12.e).
Next: resume `/feature go --auto` → `engine_status` → `engine_ready {limit:4, worktree:true}`; red-first: fixture dir là non-test → stash RIÊNG theo tên (stash dùng chung giữa worktree). Sau go → `/feature ship`.

<!-- RESUME RULE: session mới đọc STATE xong PHẢI verify Contract bằng ground-truth
     trước khi code tiếp: `codegraph query "<symbol>"` / `xd://mcp__codebase_memory_mcp_search_graph`
     các symbol trong Contract (tồn tại thật?) + `xd://mcp__codebase_memory_mcp_detect_changes` (code đổi gì từ session
     trước). State ghi ý định, code ghi sự thật — lệch nhau thì tin code, sửa STATE. -->
<!-- DONE RULE: kết thúc phase = rewrite STATE (Position/Decisions/Contract/Files/Next)
     TRƯỚC khi báo done. Chưa rewrite = phase chưa xong. -->- 2026-11-18 M3B T24 v CHANGELOG [Unreleased], docs/knowledge (auth.md moi + INDEX + 8 module + flow send-request), ARCHITECTURE §1/AR-02/AR-80, ROADMAP M3B export (ee3b02e); TZ: chuoi verify xanh trong worktree (1765 cargo + UI 1152/563), review chan: ac06_a mat coverage vi tri tuy y, OAuth2 Direct khong huy duoc, cookie Domain IP khong khop chua bi tu choi -> dang sua; M1 ac24_b doi theo hop dong M3B (cho phep chu so)
- 2026-11-18 M3B T23 v rap App: CookiesDialog mount + lenh cookies-open (tat khi khong workspace) + nut truoc send-button; ItemConfigDialog muc Auth (collection khong Inherit) luu auth qua item_config_set; SecretUnlock/DeviceCode tu mount (khong lap trong App); sua test cu config.test segments + app-env sections 2->3 (fa4fccb)
- 2026-11-18 M3B T22 v UI lo secret: leakDecorations .cm-template-leak + LeakFix (tooltip CM / duoi overlay; ten goi y D24; secret_extract roi reload tab + env + vars.reload moi trong stores/vars.ts), hover secret hien nhan dich khong gia tri; token --template-leak-fg (light/dark) + underline alias; template.ftl 5 key. Red T22: 3 lan UNFAIR -> rescue agent viet lai test (hover chap nhan nhieu co che) (d0e480d)
- 2026-11-18 M3B T19 v UI auth: AuthEditor (+ prop context tuy chon ngoai hop dong), InheritedAuth -> ItemConfigDialog, OAuth2Panel + DeviceCodeDialog, stores/oauth2.ts, tab auth sau params (sua test cu ghim 6 tab: request-tabs-wheel, a11y, acceptance design-request-tabs/design-narrow), origin auth/cookie_jar; auth.ftl en/vi. m3b auth.test.ts 73/75 - 2 cho T23 (muc auth trong ItemConfigDialog) (0798be1)
- 2026-11-18 M3B T17 v CLI: --cookie-jar (import truoc/export sau khi gui xong, loi -> cli.cookie_jar exit 1), --cacert lap, network Env, SENDROOK_SECRET_STORE none/file/os (+SENDROOK_SECRETS_PASSPHRASE, gia tri la -> os), engine secret_unlock_blocking; mode file tu tim root (sendrook.yaml gan nhat) - trung lap lookup cua engine; test sua response('Login','missing') -> re-red qua block/unblock (11510c6)
- 2026-11-18 M3B T21 v Settings > Network: proxy off/system/manual/pac, NO_PROXY, PAC URL, danh sach CA, rule client cert; mat khau proxy/passphrase qua secret_set (host thuong, bo port, khop T16), tu luu qua settings.update; muc cu 'Network' doi ten 'Request defaults'. svelte-check: network.test.ts:52 + languages.test.ts cast UserSettings_Serialize can 'as unknown as' -> TZ (d1c63af)
- 2026-11-18 M3B T20 v UI cookie: stores/cookies.ts (snapshot+revision, cookies://changed reload, stale -> toast + reload không retry), CookiesDialog (bang theo domain sap xep, data-table, xoá/clear có confirm, form thêm), cookies.ftl en/vi 26 key; chua có nút mo (T23, AC-16.a) (203d120)
- 2026-11-18 M3B T18 v UI secret: KvTable secretColumn/secretScope (kv-secret, ô che •••, set qua secret_set, reveal giu tam đen khi đóng), ManageEnvironments/ItemConfigDialog scope theo node cây, stores/secrets.ts không giu giá tri, unlockSecrets() tu mount dialog, responses.send unlock/prompt toi đa 1 lan; secrets.ftl en/vi 14 key (37bc5c8)
- TZ-plan (triage 10 loi acceptance tren master, 2026-11-18): C AC-13.d oauth_version mau thuan AC-12.f -> auto-decided: oauth_version tuy chon, xoa assert auth.rs:989, AC-13.d da sua. B code: (1) http cookies.rs CookieJar::store bo Domain khi host la IP (AC-14.f); (2) engine oauth2_authorize ho tro client_credentials/password (dang tra auth.unsupported, sai D8/AC-10.e). A test: ac02_h + cli ac11_c response('Login','missing'); ac06_a chen future_key sau token; ac06_g + ac01_f luu bang file_index cua open (khong FileIndex moi); app ac22_c dem dong than lenh (AR-61 '~20'); app ac02_c doc e['detail'] thay args.
- TZ-todo: crates/cli/tests/acceptance_m3b ac11_c_without_flag_jar_lives_for_one_run_only dùng `response("Login")` không policy -> sua `response("Login","missing")` (T17 phát hien).
- TZ-todo: svelte-check: env.test.ts:552 spread `e.variables` có the undefined -> `?? []`; kv.test.ts:563, config.test.ts:23, editor.test.ts:32,376 loi type fixture san có -> sua khi chay TZ (`pnpm -C app/ui check`).
- 2026-11-18 M3B T13 v OAuth2: OAuth2State trên Engine (cache bo nho + store, single-flight, flow song), 4 grant + wait/cancel/info/clear + OAuth2Progress, loopback 127.0.0.1 /callback 5 phút; token request qua sendrook_http có entry console riêng; has_cached_token chi xem bo nho (preview không Bearer *** cho token chi o store); token_clear xoá moi env cua owner; post_form cho ≤1ms đe entry token khác ms voi entry chính (console chua có seq); bo not_implemented() (faa25a4)
- 2026-11-18 M3B T11 v gui voi secret: chi đoc tu store các secret request dùng (qua Engine::blocking), cache theo session, xoá khi vars_revision đoi; secret.locked chan truoc mang, loi store khác -> giu {{name}} + vars.secret_unavailable (strict -> template.strict); preview không đoc store; example luu tu snapshot thay giá tri an bang ***. UI worktree: node_modules symlink (gitignored) đe engine_verify chay vitest - red T18 ghi nhan khi vitest thieu (dev đã tu xác nhan 39 test đo) (c19a6db)
- 2026-11-18 M3B T16 v network::send_options async (SharedOptions.network > UserSettings; mat khau proxy + passphrase PKCS#12 tu store qua Engine::blocking), luôn tra ProxyResolver (mac đinh System), NetworkCache trên EngineShared rebuild theo network settings + vars_revision (secret_set có hieu luc ngay, đoi lai mat cache PAC khi sua bien); http: SendOptions.default_client_cert, chon cert moi hop cây>rule host>defaults. NEEDS-CONFIRM: PKCS#12 o defaults không có key passphrase trong store (spec không nêu) (bbd8d64)
- 2026-11-18 M3B T14 v CookieJar moi workspace, nap luoi + luu 0600 atomic qua Engine::blocking (review chan lan 1 vì I/O blocking trên async), revision + CookiesChanged, app truyen data_dir; http jar: Secure chi gui qua https (ca loopback - đúng spec, khác trình duyet); test helper deadlock -> re-red qua block/unblock (f673502)
- TZ-todo: app/ui/tests/acceptance/m3b/helpers.ts `storeDump` glob nap ca `stores/*.test.ts` -> đang ký lai suite cua file khác (T18/T20 phát hien) -> loai `*.test.ts` khoi glob khi chay TZ.
- TZ-todo: acceptance_m3b/secrets.rs ac02_h dùng `response("Login")` không policy -> engine không gui Login -> sua thành `response("Login","missing")` khi chay TZ (T11 phát hien).
- 2026-11-18 M3B T15 v leaks::scan (URL/param/header/body 1MiB/form/multipart/auth, bo {{…}} và <8 ký tu) + secret_extract mot khoá session (revision->span->tên truoc khi ghi; trùng tên secret thì ghi đè, YAML loi thì xoá store best-effort); write_vars pub(crate) (15a5bd6)
- 2026-11-18 M3B T12 v effective_auth/inherited_auth, apply_auth moi kieu (header user thang + auth.header_overridden, secret list gom dang percent-encode OAuth1), JWT key_path checked, template duyet field auth; vars::send_inputs dat auth truoc references; base64 dep engine (+1 dòng lock). GAP: OAuth1 `include_body_hash` có trong model (AC-06.a) nhung bi bo qua - sendrook_auth::oauth1 chua ho tro, không AC nào test -> NEEDS-CONFIRM o ship (bf2d4eb)
- 2026-11-18 M3B T0 v bo nghiem thu M3B (auth 35 pass; engine/cli/app/ui viet theo spec, chay o TZ); gia đinh mo: mat khau proxy key `sendrook/app/proxy/<host>` không port, PAC vô han ≤5.5s, secret_extract dùng revision environments; app không tiêm đuoc SecretStore/opener -> phan IPC secret/OAuth thành công chi test o engine; tokio test-util dev-dep engine (fdf550b)
- 2026-11-18 M3B T10 v secret store: KeyringStore (store OS truc tiep, service sendrook), AgeFileStore (scrypt mac đinh ~1s/lan luu - theo dõi UX GUI), FallbackStore + unlock trait mac đinh; store mac đinh = map static theo workspace root trong secrets.rs; write_vars luu hàng secret value rong, xoá entry store truoc khi ghi YAML (e45efb3)

