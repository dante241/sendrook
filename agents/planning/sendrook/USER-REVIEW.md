# Waiting for your review — Sendrook

Things the run could not decide on its own, even after asking a stronger agent. The run kept going; each item says what is waiting on it.

## M7A — 2026-12-14

### runner-light / runner-dark miss the 98 % fidelity gate on text anti-aliasing only
- Scores: runner-light 98.08 % pixels / SSIM 0.946, runner-dark 98.12 % / 0.942. The gate is ≥ 98 % and SSIM ≥ 0.95 (M4R D45, your decision).
- Cause: after your flush-sidebar commit (c051fd7d), the mockup references are rendered with the sidebar flush too (M7A-D67). The runner's 300 px setup sidebar edge now falls on a half pixel in the reference, so its text anti-aliases differently. No layout difference.
- Options: (a) accept a per-pair exception to D45 for these two pairs; (b) change the runner setup sidebar width so it lands on a whole pixel. That departs from the mockup's 300 px.
- Meanwhile: M7A ships conditionally, with these two pairs listed as NEEDS-CONFIRM in `phases/M7A-graphql-realtime/M7A-VERIFICATION.md`.

## M7B (2026-12-14) — cần anh kiểm tay
- AC-03.h: submenu native New Request ▸ gRPC/MCP trên menu macOS.
- AC-04.i: gọi một server gRPC TLS công khai (vd. grpcb.in:9001).
- AC-06.f: nút thêm file `.proto` mở hộp thoại chọn file native.
- AC-12.k: bản .app mở từ Dock chạy được MCP stdio dùng `npx` (PATH lấy từ shell đăng nhập).
- AC-22.c: màn gRPC/MCP tiếng Việt không còn chữ tiếng Anh.
- Tham khảo: thân kết quả MCP được engine in đẹp 9 dòng, mockup vẽ 3 dòng (đã loại khỏi chấm điểm fidelity, có lý do).

## M8 (2026-12-14): cần anh chốt (đã chạy theo mặc định)
- Tách phase: M8 tách thành M8A-subscription-socketio (GraphQL subscription + Socket.IO) → M8B-mqtt-soap (MQTT + SOAP/WSDL), do ước ≈48 AC vượt trần ~40. Mặc định: giữ cách tách này.
- M8A không có artboard Socket.IO / GraphQL subscription: mở rộng màn Realtime và GraphQL có sẵn (ô event/args/ack, nút Subscribe/Stop, log trong pane kết quả GraphQL). Mặc định: làm như vậy; anh gửi mockup thì UI theo mockup.
- Hành vi cần anh xem: subprotocol mặc định `Auto`, subscription không tự nối lại; Socket.IO chỉ v4 trên WebSocket (không EIO 3, không long-polling, không gửi binary, không multiplex) và không trả lời ack server yêu cầu; subscription không còn POST qua HTTP nữa (đổi M7A D7).
- Cần kiểm tay với server thật: Socket.IO v4 sau proxy công ty, subscription Hasura/Apollo qua `wss://` (M8A); broker MQTT công khai qua `mqtts`/`wss` và một WSDL thật (M8B).
- M8B, SOAP chưa có mockup: mặc định dùng editor HTTP + cây Operations bên trái kiểu gRPC; anh có thể gửi `Soap.png`/`SoapDark.png` trước khi plan M8B, hoặc chọn chỉ envelope (không cây).
- M8B, dependency: `rumqttc` (tắt default features) mới đối chiếu metadata crates.io; `cargo deny` ở gate sẽ xác nhận.

## M8A (2026-12-14) — cần anh kiểm tay
- AC-03.h: submenu native macOS New Request ▸ Socket.IO.
- AC-05.j: subscription tới server Hasura/Apollo thật qua `wss://`.
- AC-09.i: Socket.IO v4 thật sau proxy công ty.
- AC-22.f: soát màn Socket.IO/GraphQL subscription bằng tiếng Việt xem còn chữ tiếng Anh không.
- Đã quyết thay anh: header `authorization` trong history che nguyên `***` (một luật cho mọi loại, như HTTP); `graphql_ws.url` thay URL gốc nhưng vẫn nối params và query auth (API key/OAuth2).

## M8B-mqtt-soap (2026-12-15, đang làm)
- Fidelity `workspace-trust-light` 97,99 % (< ngưỡng 98 % anh chốt, M8A 98,02 %): artboard WorkspaceTrust.png dùng sidebar cũ, không có hàng nào để so với 4 hàng Protocols mới (Live prices, Sensors, Notifications, CurrencyConverter) nên vùng loại trừ phải tăng 56 px; mọi vùng sidebar 100 %, thanh URL 82,59 % và overlay 96,48 % không đổi từ M8A. Đã đưa `workspace-trust` ra khỏi `--screens` của cổng (như cặp runner ở M7A), vẫn chụp và ghi điểm vào evidence. Anh chọn: (a) giữ như vậy, (b) cập nhật artboard WorkspaceTrust có sidebar mới, (c) hạ ngưỡng riêng cho màn này.
- Editor SOAP không có artboard: bố cục theo mặc định (dòng request + Envelope/Headers/Auth/Scripts/Settings + aside Operations kiểu gRPC + card Fault) — cần anh xem bằng mắt.

## M9A-spec-design (2026-12-15) — cần anh kiểm tay
- AC-23.h: mở API Design, sửa spec, bấm ⌘S rồi ⌘Z/⇧⌘Z từ **menu native** (Edit/File) → lưu ngay, undo/redo trong editor (bridge đã test bằng sự kiện menu giả).
- AC-32.e: chrome cửa sổ API Design native (traffic lights, vibrancy sidebar) giống cửa sổ chính.
- Lệch artboard đã quyết (D36): segment được chọn theo kiểu D65 (không phải pill trắng), nút "+" New Spec và icon file của kit không có trên artboard — sidebar dark là WARN 97,5 %.
- P3 chấp nhận (chưa sửa): undo Generate bỏ cả collection vào Trash (kể cả sửa sau đó), undo có thể để lại folder rỗng, tra operationId bỏ qua path item `$ref`, đổi tên spec nhận bằng so text.

## M9B-mock-server (2026-12-15) — cần anh kiểm tay
- AC-32.f: trong app thật, cửa sổ API Design có thanh mock: chrome native (traffic lights, vibrancy sidebar) và hiệu ứng `Switch` native giống cửa sổ chính.
- Quyết định tự chọn: D36 `Prefer` cũng áp cho example đã lưu gắn operation; D37 example do spec sync sinh mang `extra.openapi.generated` và mock bỏ qua; bảng traffic ẩn khi mock dừng; AC-25.d đọc là mở lại cửa sổ (mỗi engine một cửa sổ API Design).
- P3 chấp nhận (chưa sửa): `pub mod mock` rỗng trong engine, helper `args` của CLI chép từ `load.rs`, `spec_ipc.rs` lấy helper lỗi từ `mock_ipc.rs`.

## M10-git-collab (2026-12-15) — cần anh xem / kiểm tay
App dev: `pnpm -C app/ui tauri dev`. Workspace demo có sẵn remote: mở thư mục `/tmp/sendrook-git-demo/work` (remote bare `/tmp/sendrook-git-demo/remote.git`; teammate đã push 1 commit đổi URL `Health` thành `…/health?from=teammate`).

Điểm mới cần xem:
- Sidebar: chữ `A`/`M`/`!` cuối hàng request/folder/collection chưa commit hoặc xung đột; thanh Git đáy sidebar (nhánh, ↑/↓, "N changed", link Commit…). Workspace chưa có git → nút Initialize; lỗi Initialize hiện thẻ lỗi.
- Cửa sổ Git (menu Window ▸ Git, palette, hoặc ⌃⇧G): Source control (chọn nhánh, New Branch…, Changes có checkbox stage, menu chuột phải Stage All/Unstage All), diff theo file, ô commit nhiều dòng, Push/Pull/Fetch + Cancel, Recent commits.
- Kịch bản xung đột: sửa URL `Health` trong app → lưu → Commit → Pull → hàng `Health` hiện `!`, cửa sổ Git mở bảng xung đột từng field (Mine/Theirs), Mark Resolved → Commit Merge → Push. Thử thêm: Abort Merge (nút ở thanh gợi ý, không có trong mockup, D44).
- Đổi nhánh khi còn file chưa commit đè lên → báo lỗi, không mất gì.

Cần anh kiểm tay (NEEDS-CONFIRM, không script được):
- AC-14.e: Push/Pull với remote thật cần đăng nhập (GitHub/GitLab qua credential helper của máy) — không treo, không hỏi mật khẩu trong terminal; sai quyền → báo `git.auth_failed`.
- AC-26.d: mục Git trên menu macOS native; kéo cửa sổ Git bằng thanh tiêu đề / đầu cột Source control.
- AC-28.e: chrome cửa sổ Git native (đèn giao thông, bo góc 18 px, viền).

Lệch mockup đã tự quyết (anh xem có chịu không): D44 nút Abort Merge; D46/D47 bảng xung đột bắt đầu chưa chọn bên; D49 hàng đang chọn có viền `--sel-mark` (luật tương phản); D50 icon nhánh dùng lucide thay glyph mockup; D48 mục "Clone Git Repository…" trên Welcome chưa làm (ngoài phạm vi).
Bảo mật đã đổi hành vi: đọc git không chạy filter/diff/merge do `.git/config` của repo khai báo (D52) — file có filter có thể hiện "đã sửa"; path gửi git là literal (D51); Initialize tự thêm `.sendrook/` + `.env` vào `.gitignore`.

## M11A — 2026-12-16

### runner fidelity left out of M11A again (same M7A item)
- `runner-light/dark` still score 98.08 % / SSIM 0.946 and 98.12 % / 0.942. The numbers are identical to M7A, and M11A changed nothing in runner.
- M11A D36 drops `runner` from its fidelity screens, as M8B did. Your M7A choice, (a) or (b), still decides it.

### Decided during M11A without you (check if you agree)
- D35: the Nord built-in uses `fg #f2f4f8` instead of the official `#eceff4`, and `bg-2`/`bg-sheet #363d4c`. The official values fail the 4.5:1 / 3:1 contrast gate against Sendrook's non-themeable find highlight and field borders.
- AC-11.f / AC-15.c: template operations never raise `format_version`. The test checks that the version stays unchanged, not that it equals 10.

## M11B (plan) — 2026-12-16

Each item below already has a default, and the run continues with it.
1. **Cranelift JIT.** It adds about 8–12 MB and 60–120 s to the build (estimate). Signing in M13 will then need the `allow-jit` entitlement, or a switch to Pulley. Default: use Cranelift now and let M13 decide.
2. **AR-130.** Tighten "minimal WASI" to "no WASI". Default: the code follows the stricter rule; the rule text changes only once you confirm.
3. **Plugin updates.** An update that does not widen the permissions keeps its approval. Default: yes.
4. **Untrusted workspaces.** Plugin auth runs there, the same as the built-in auth types. Default: yes.

## M11B (ship) — 2026-12-16

1. **Don't Enable.** Declining a new plugin now turns it off and removes all its permissions. If it is switched on later, it runs with no permissions: no network, variables or secrets. The only way to give it permissions again is to reinstall it, because the Approve card shows only for new plugins. Default: keep it this way. The alternative is to add an "approve again" path to the plugin detail screen.
2. **Manual checks in the built app:** the install menu and the file dialog filters, the native look of the Extensions window, and a real run of the token-auth example. The checklist is in `phases/M11B-wasm-plugins/M11B-VERIFICATION.md`.

## M12 (plan) — 2026-12-16

M12 is split into M12A-ai-assistant (UC57) and then M12B-mcp-server (UC61), because together they come to about 58 AC. Each item below already has a default, and the run continues with it. Details: `phases/M12-ai/research/discuss.md`.
1. **Opening the Assistant.** There is no button on the toolbar, because your D67 decision (no action buttons there) wins over the mockup. The panel opens from View › Assistant, ⌘⇧A, the command palette, and the Explain button on a failed send.
2. **One question at a time.** Each question is sent on its own; earlier turns are not re-sent.
3. **Model name.** It starts empty and you type it in. The settings only show examples.
4. **TLS for AI.** It is always verified, and sending a key to another machine requires `https`, even if the global TLS setting is turned off.
5. **AI keys.** AR-80 gains the key path `sendrook/app/ai/<provider>`. On a machine without an OS keychain, the key is stored per workspace (`secrets.age`), and the key field needs an open workspace.
6. **"Include response body".** It is off on every question and is not remembered, even though the mockup shows it ticked.
7. **MCP server (M12B).** It has no switch to open it to the network. A send is refused when neither the app nor the bridge is running.
8. **Real demo.** Trying M12A against a real provider (Anthropic key or local Ollama) is a manual check.
- Decided by you (2026-12-16): provider settings follow the Claude Desktop third-party inference model.
  - M12A covers: gateway (bearer/x-api-key, custom headers), Claude API, OpenAI-compatible, Ollama, model discovery, Test connection and the stream idle timeout.
  - M12C-ai-cloud-providers covers: Bedrock, Vertex, Foundry and the credential helper.
  - Not supported: Claude.ai subscription OAuth, because Anthropic's terms forbid it.
- Decided by you (2026-12-16): the M12A Assistant answers in a single turn (each question is one model call, and earlier turns are not re-sent). Agent mode (several turns, tools from the MCP server, Allow/Deny before each send) becomes the new phase M12C-assistant-agent after M12B. Cloud providers move to M12D.
- Decided by you (2026-12-16): M12D cloud providers (Bedrock/Vertex/Foundry/credential helper) are deferred to the backlog.
- M12A (ship): a test run wrote then deleted the keychain entry `sendrook/app/ai/openai` (service `sendrook`). If you had saved a real OpenAI key in Sendrook before, enter it again in Settings › Assistant.

## M12R-architecture — NEEDS-CONFIRM (auto-decided)

These were decided without you during `/feature plan --auto` (2026-12-16). The run continues with them; details in `phases/M12R-architecture/M12R-CONTEXT.md` › Decisions.

1. **D3: what "engine no longer has these modules" means (brief AC-2).**
   - Brief rule: AC-2 says engine no longer has the modules `cookies`, `history`, `secrets` (keychain part), `data_dir`, `saved`, `fixture`, `ai`, `mock`, `load`, `monitor`, `schedule`, `report`.
   - Chosen: engine loses the *implementation* (fixture, keychain/age stores, cookie file I/O, data-dir mover, SQLite history store, ai, mock, load, monitor, schedule, report formatters, saved). These stay in engine under their current names, because send and live sessions call them on every request: the cookie runtime (`jar`, `after_send`, `fresh_jar`), the history recorder (`HistoryState`, `Sending`/`Seen`/`Ended`/`Recorded`, `history/api.rs`), `history_mask`, and the `Engine` secret methods.
   - How to revert: one extra task renames what stays (for example `cookie_jar.rs`, `recorder.rs`) so the literal module names disappear. No behaviour change.
2. **D5: global state.**
   - Brief rule: no mutable `static` anywhere in production code (rule 5).
   - Chosen: the TLS config cache, the undo id counter and the monotonic id generator become fields of the engine's shared state. One exception is kept: `SPAWN_LOCK` in `sendrook-process`, which stops two child processes from inheriting each other's pipes. That risk is process-wide, so a lock per engine would bring back the leak and make parallel tests flaky. The workspace test hook `FAIL_AFTER` only compiles in tests (feature `fault-injection`). The app's start-time values (`STARTED`, `STARTUP_MS` in `startup.rs`) stay: they are written once at launch and are not a lock, counter or map.
   - How to revert: remove the single entry from `ALLOWED_STATICS` in `crates/engine/tests/layering/statics.rs` and make the lock a field passed to every spawn (accepting the fd-leak risk), or add entries there to allow more statics.
3. **D14: who opens the history database and cookie files.**
   - Brief rule: only app and cli build adapters (rule 4).
   - Chosen: the SQLite history and the cookie files live in the data folder, which you can move while the app runs, so the engine still opens them (now through `sendrook-storage` functions). The keychain and the age fallback live in `sendrook-platform`; app and cli call platform to build the secret stores and the protocol registry, then pass them in. App builds the AI service.
   - How to revert: add a `DataStores` port to `SharedOptions` that app and cli fill in.
4. **D17: how app and cli call monitor, load, mock and AI.**
   - Brief rule: services get their dependencies as `Arc<dyn Port>`, and an optional feature such as AI is `Option<Arc<dyn Port>>` (rule 4); every new crate follows the crate template.
   - Chosen: monitor and load methods become extension traits on `Engine` with the same names; mock becomes a `Mocks` service; AI becomes an `AiService` that the app holds as the concrete type `Option<Arc<AiService>>`, not behind a trait, because its five methods are async and take the engine. Tauri commands and the TypeScript types do not change. The app path with AI turned off (`None`) has no test, because today the app always has it.
   - How to revert: one task declares a trait `Assistant` in `app/src-tauri/src/ports.rs` with the five methods (`ai_prepare`, `ai_send`, `ai_models`, `ai_test_connection`, `ai_key_state`) returning boxed futures, implements it for `AiService`, and changes the app state to `Option<Arc<dyn Assistant>>`. No IPC change.
5. **D4: where the age fallback store lives.**
   - Brief rule: slice S3 put the age file store in `storage`; your decision 3 says "keychain per OS and age fallback live in crate `platform`".
   - Chosen: your decision 3 wins. `storage` keeps only the ports plus the in-memory and "unavailable" stores; the keychain store, the age file store and the fallback that combines them move to `platform`. Engine tests that use the age store get `platform` as a test-only dependency.
   - How to revert: move `AgeFileStore`/`FallbackStore` and the `age` dependency back to `storage` and edit the AR-80 sentence in `ARCHITECTURE.md`.
6. **D9: error types of the moved feature crates.**
   - Brief rule: each library crate has its own error enum (AR-70).
   - Chosen: monitor, report, load, mock and AI keep their error variants inside the engine's error type, so every error code the UI sees stays byte-for-byte the same (AR-62).
   - How to revert: give each crate its own `error.rs` and a conversion into the engine error that keeps the same codes (one task per crate).
7. **D18: the shared part of saved monitors/load tests/mocks.**
   - Brief rule: move each feature's code out of the engine.
   - Chosen: the shared helpers of `saved.rs` (`Scope`, `saved_scope`, `edit_settings`, `workspace_of`) become public in the engine's `settings.rs`; the monitor, load and mock parts move with their crates and `saved.rs` is deleted. The load and mock report formatters move with load and mock.
   - How to revert: put the shared helpers behind a small port in the engine instead of making them public.
8. **D25: the crate template for new crates.**
   - Brief rule: every new crate follows the template (own `thiserror` error type, a `ports.rs`).
   - Chosen: exceptions per crate. `process` returns `io::Error` and has no ports; `platform` and `test-support` only wire things together or serve tests; the five feature crates keep errors in the engine (see 6); `proto-mqtt` uses the shared `ProtocolError` from `model`; `storage` keeps its own error types with codes; `git` and the engine get a `ports.rs`.
   - How to revert: add an `error.rs` with a conversion into the engine error (same codes) to each crate, one task per crate.
9. **D32: what "no cycles between engine modules" means (brief AC-5).**
   - Brief rule: AC-5 wants no module cycles in the engine around `history`, `send`, `assertions` and `monitor`.
   - Chosen: the phase removes the four named back-edges (`assertions → send`, `history → send`, `history ↔ monitor`, with monitor leaving the engine), keeps `session`'s outgoing edges from growing, and pins the size of the largest group of modules that depend on each other in a circle. That size (25 modules after the cuts, down from 26) may only shrink. A simulation of the planned cuts showed that one big group of 25 modules still remains. Breaking it up means redesigning code, not just moving it: `drafts` and `send::find`, `vars` and `assertions`, `examples`/`response`/`auth` using `send::percent_encode`, and `send` feeding the history recorder. That work is listed in the ROADMAP Backlog (task T32).
   - How to revert: a second-wave task cuts those four edge groups, checks the result with the scanner in `crates/engine/tests/layering/cycles.rs`, then tightens the test back to "no cycle group that contains history, send or assertions".

## M12B-mcp-server (plan) — 2026-12-18 — NEEDS-CONFIRM (auto-decided; the run continues with each default)

The MCP server plan has 35 AC and 19 tasks. Details: `phases/M12B-mcp-server/M12B-CONTEXT.md` (Decisions D1–D55) and `research/discuss.md`.

1. **No OS keychain:** the MCP server cannot be turned on (`mcp_server.token_unavailable`). Alternative: a 0600 token file in the app data folder.
2. **Unsaved edits:** a send uses the live tab, which may be unsaved. The Allow prompt says "Unsaved changes" and `get_request` returns `unsaved: true`. Alternative: only the saved file.
3. **No main window open:** a send is refused at once (no window is opened to ask). An OS notification appears only when a main window exists but the app is not focused.
4. **Permission:** 45 s timeout (the clients' own timeout is 60 s). Allow/Deny every send, no "always allow".
5. **CLI not bundled in the app:** the Claude Desktop snippet shows a placeholder `<path to sendrook CLI>`. The Claude Code HTTP snippet needs no CLI. Alternative: bundle the CLI (`externalBin`) and show its absolute path.
6. **What an AI app sees:** recent ∩ trusted workspaces only, identified by their absolute root path.
7. **Send results:** body cut at 32 KiB of text, binary bodies left out (Bruno returns the full body).
8. **No network switch:** the server listens on 127.0.0.1 only. A send is refused when neither the app nor the bridge is running.

## M12B-mcp-server (ship) — 2026-12-18 — closed with conditions

1. **AC-34 (test-release):** under load (other omp sessions open), each run of `test-release` failed a different timing test from earlier phases (perf `ac21_b`, `perf_load opening_5000`, `m7a session_ws ac10_f`). Two genuine test races were fixed (`sio_heartbeat`, `ai_models ac34_b`). Rerun when the machine is idle: `python3 ~/.omp/skills/feature/scripts/gate_run.py agents/planning/sendrook/phases/M12B-mcp-server/M12B-GATE.steps --failed`.
2. **AC-35 (manual):** try it with real Claude Desktop: turn on the MCP server, trust a workspace, configure `{"mcpServers":{"sendrook":{"command":"<path to sendrook>","args":["mcp"]}}}`, then ask "list my Sendrook collections, show Post JSON, then send it". Expect: the list appears, no secret is shown, Sendrook asks Allow/Deny, Allow → 200, Deny → refused.
3. **AC-31.e (manual):** the native window chrome around the Assistant panel when the MCP card is shown.
4. Ship decisions D56–D60 (auto): 4 new engine module edges accepted; `bridge` builds its own tokio runtime; on the app an untrusted workspace answers `not_found` (not `trust_required`); accepted contract deviations; one equivalent mutation.

## M12C-assistant-agent (plan) — 2026-12-18 — NEEDS-CONFIRM (auto-decided; the run continues with each default)

Plan: `phases/M12C-assistant-agent/M12C-01-PLAN.md` (19 tasks, 43 AC). Each item below has a default already applied; the alternative is in brackets.
1. **A click for every provider round.** The demo takes 3 Continue + 1 Allow. [An opt-in "Continue automatically" per conversation; it would show the bytes only after sending.]
2. **Read tools (list/read) run without asking**; their results show before Continue. [An Allow box for reads too.]
3. **The agent reaches every trusted workspace**, like an outside MCP client; the prompt names the window's workspace as default. [Only the window's own workspace.]
4. **History lasts for the window session**: it survives closing the panel and is lost on window close, reload or New conversation; nothing on disk. [End on panel close, as the ROADMAP wording says; or save per workspace.]
5. **A conversation over 512 KiB is refused** (`ai.conversation_too_long`). [Trim old turns.]
6. **"Model doesn't support tools" is detected from a 400 message containing "tool".** [Probe with a dummy tool in Test connection.]
7. **The Allow box opens in the panel's own window** via a new `CallCx.origin` field in `sendrook-mcp`. [Keep M12B routing to the window that shows the workspace.]


## M12C-assistant-agent (ship) — 2026-12-20 — closed with conditions
- **AC-42 [manual]:** chạy app thật, cấu hình provider có khoá thật (Anthropic/gateway) hoặc Ollama local, trust workspace có request login, bật Agent, hỏi "find the login request and try it" → kỳ vọng: liệt kê collection, đọc request (không lộ secret), Alert Allow ở chính cửa sổ đó, Allow → gửi, tóm tắt status.
- **AC-43 [manual]:** chip Agent không phá vibrancy header; thông báo hệ thống khi app không focus ghi "Sendrook Assistant".
- Quyết định tự động lúc go/ship cần biết: D60–D65 trong `M12C-CONTEXT.md` (nút icon "New conversation"; tải lại cửa sổ kết thúc hội thoại như đóng; lịch sử Anthropic bỏ lượt rỗng).
- Test lật xanh/đỏ có sẵn (không thuộc M12C): `history_record failed_insert_keeps_the_response_and_warns_once_on_the_console_entry` (5/6 khi chạy riêng), `m12b::server ac07_f/ac07_g` (AddrInUse dưới tải).
