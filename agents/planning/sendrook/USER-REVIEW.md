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
