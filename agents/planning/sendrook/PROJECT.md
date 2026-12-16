# PROJECT — Sendrook

> Vision + ràng buộc + decisions. Gần như bất biến. "Tại sao + luật chơi" của feature.

## What This Is

Sendrook là API client desktop (tương tự Postman / Insomnia) viết bằng Rust: soạn và gửi request HTTP/GraphQL/WebSocket/gRPC, quản lý collection + environment, chạy script/test, import từ Postman/Insomnia/OpenAPI/cURL, và chạy collection trong CI bằng CLI. Dành cho dev backend/QA muốn một tool **local-first, nhẹ, nhanh, không bắt đăng nhập cloud**, dữ liệu lưu dạng file text để commit vào git.

Done toàn bộ khi: một dev bỏ được Postman cho công việc hàng ngày (gửi request, env, auth, test, import collection cũ) và chạy được cùng collection đó trong CI qua `sendrook run`.

## Core Value

API client local-first, mở trong < 1s, RAM thấp, collection là file text git-friendly — cùng một engine Rust cho cả GUI lẫn CLI/CI.

## Khác biệt so với Postman / Insomnia (lý do tồn tại)

| Điểm đau của Postman/Insomnia | Sendrook |
|---|---|
| Electron: khởi động chậm, RAM 500MB+ | Core Rust; shell nhẹ (Tauri dùng webview hệ thống hoặc native UI) |
| Bắt đăng nhập / ép cloud sync (Insomnia 8, Postman scratchpad bị cắt) | Local-first, không account, không telemetry mặc định |
| Collection là JSON khổng lồ 1 file, diff git khó đọc | 1 request = 1 file YAML, thư mục = folder → diff/review được |
| Newman là tool Node riêng | `sendrook` CLI dùng chung engine với GUI, 1 binary tĩnh |
| Secret lẫn trong export | Secret ở OS keychain, file chỉ giữ tham chiếu |

## Cắm vào codebase (brownfield)

> Repo `sendrook` hiện **greenfield** (chỉ có scaffold ckit `agents/`, `AGENTS.md`, `.codegraph/` rỗng, chưa git init). Không có module cũ để dùng lại.

- **Dùng lại module:** không có.
- **Tham khảo:** `AGENTS.md` (convention ckit), `agents/DECISIONS.md` (đang trống).
- **Module/thành phần mới (Cargo workspace, `crates/<tên>` → package `sendrook-<tên>`):** chi tiết + luật phân lớp ở `ARCHITECTURE.md` §1–2.
  - Domain thuần (không IO): `model` (type + serde), `template` (nội suy biến), `import` (parser Postman/Insomnia/OpenAPI/cURL, export cURL/snippet).
  - Infra: `workspace` (file YAML, watcher), `http` (hyper + rustls, timing), `auth` (OAuth2…), `script` (rquickjs sandbox), `store` (SQLite history/cookie + keychain).
  - Facade: `engine` — pipeline gửi request duy nhất, API async cho adapter.
  - Adapter: `cli` (binary `sendrook`: `send`, `run`), `app/src-tauri` (Tauri commands mỏng) + `app/ui` (Svelte 5 + CodeMirror 6).
- **KHÔNG đụng:** `agents/` ngoài memory files; `.codegraph/`.

## Ràng buộc / Architecture Decisions

**Nguồn chuẩn: `ARCHITECTURE.md`** (luật `AR-xx`: phân lớp, model, định dạng file, pipeline, transport, concurrency, IPC, lỗi/log, bảo mật, tương thích, test, ngân sách hiệu năng, phát hành). Mục này chỉ tóm tắt:

- **Ngôn ngữ:** Rust stable (máy dev: rustc 1.95), edition 2024, workspace 1 `Cargo.lock`.
- **Kiến trúc:** adapter (GUI/CLI) → `engine` → infra/domain → `model`; frontend không chứa nghiệp vụ.
- **Data:** workspace = thư mục YAML (1 request/file); history, cookie ở SQLite trong app-data, KHÔNG commit; secret ở OS keychain.
- **Verify-gate:** `cargo fmt --check` · `cargo clippy --workspace --all-targets -D warnings` · `cargo test --workspace`.

## Key Decisions (table — append khi chốt)

> Cột "Ai quyết": `user` (user chốt rõ trong hội thoại / `ask`) · `đề xuất` (AI đề xuất, user chưa chốt) · `auto` (auto-mode tự quyết). Chỉ dòng `user` mới là ràng buộc; dòng `đề xuất`/`auto` phải trình lại user khi chạm tới.

| Ngày | Phase | Quyết định | Lý do | Ai quyết |
|------|-------|-----------|-------|----------|
| 2026-11-15 | M0 | Ngôn ngữ Rust | Yêu cầu ban đầu | user |
| 2026-11-15 | M0 | Cargo workspace: core/http/template/import/script/store/cli + app | Core test độc lập UI; GUI và CLI dùng chung engine | user (gate 1: duyệt phase, uỷ quyền AI chọn stack) |
| 2026-11-15 | M1 | GUI: Tauri 2 + Svelte 5 + TypeScript + Vite + CodeMirror 6 | Editor code/JSON/GraphQL chất lượng có sẵn; bundle ~10MB, RAM thấp hơn Electron nhiều; Rust giữ toàn bộ logic | user (gate 1: duyệt phase, uỷ quyền AI chọn stack) |
| 2026-11-15 | M0 | Lưu workspace dạng YAML mỗi request 1 file | Git-friendly, diff đọc được (giống Bruno) | user (gate 1: duyệt phase, uỷ quyền AI chọn stack) |
| 2026-11-15 | M5 | Script engine: `rquickjs` (QuickJS) | Script Postman là JS → cần JS thật; QuickJS nhỏ, nhanh khởi động, sandbox dễ; Boa còn chậm, Rhai không tương thích Postman | user (gate 1: duyệt phase, uỷ quyền AI chọn stack) |
| 2026-11-15 | M0 | ~~HTTP: `reqwest` + `rustls` + `hickory-dns`~~ → thay bằng dòng dưới | — | user (gate 1: duyệt phase, uỷ quyền AI chọn stack) |
| 2026-11-15 | M0 | HTTP: `hyper` 1.x + `hyper-util` + `tokio-rustls` + `hickory-resolver` (AR-40) | reqwest không đo riêng DNS/connect/TLS và tự đổi casing/thứ tự header; API client cần kiểm soát chính xác request gửi đi | user |
| 2026-11-15 | M0 | Crate tách 10 gói + 14 nhóm luật trong `ARCHITECTURE.md` | Chốt system design trước khi plan M0 | user |
| 2026-11-15 | M3/M5 | Chuẩn hành vi theo Postman (ưu tiên biến, thứ tự script, `pm.*`) — AR-31, AR-90 | Người chuyển từ Postman chạy được ngay | user |
| 2026-11-15 | M5 | Workspace trust: hỏi trước khi chạy script của workspace lạ — AR-82 | Chặn script độc hại từ repo/import | user |
| 2026-11-15 | M3 | Biến chưa định nghĩa: giữ `{{x}}` + warning; CLI `--strict` — AR-32 | Tương thích Postman, CI vẫn chặt được | user |
| 2026-11-15 | M4 | History: request đủ + body ≤ 1 MB, 30 ngày / 5.000 bản ghi — AR-85 | Cân bằng hữu ích và dung lượng | user |
| 2026-11-15 | M0 | License MIT OR Apache-2.0 — AR-112 | Chuẩn hệ Rust | user |
| 2026-11-15 | ALL | Thiết kế đa ngôn ngữ từ đầu (vi + en), ARCHITECTURE §15 | User yêu cầu "lưu ý thiết kế đa ngôn ngữ" | user |
| 2026-11-15 | M1 | i18n bằng Project Fluent `.ftl` dùng chung Rust (`fluent-bundle`) + frontend (`@fluent/bundle`); i18n dời từ M2 lên M1 (UC38) | Một nguồn bản dịch; sửa sau tốn kém vì mọi chuỗi UI phải đi qua i18n ngay từ đầu | user |
| 2026-11-16 | M3–M7 | Bổ sung UC39–UC50 (header kế thừa, nối request, nguồn biến, mạng doanh nghiệp, auth mở rộng, cảnh báo secret, import/export mở rộng, lịch sử theo request + tìm toàn văn, assertion không code, workspace trust, CLI JSON, MCP client); 6 mục vào v2 | Rà soát khoảng trống so với Postman/Insomnia/Bruno/Yaak 2026 | user |
| 2026-11-16 | ALL | Gom toàn bộ v2 vào v1 (UC51–UC66), thêm phase M6, M8, M9, M10, M11, M12; M13 làm cuối; luật mở rộng ARCHITECTURE §16 | User: "gom v2 lên luôn, làm 1 lần" | user |
| 2026-11-16 | ALL | Đánh số lại phase theo thứ tự làm M0–M13 (M0, M1 giữ; bảng map trong ROADMAP); mã UC/AR không đổi | Bỏ hậu tố B và số nhảy cóc cho dễ theo dõi | user |
| 2026-11-16 | M1 | Tách việc chặn file ngoài workspace khỏi UC48 thành UC67 (M1) + AR-86, khớp việc hoãn từ M0 sang M1; UC48 chỉ còn trust cho script (M5) | Rà khớp UC ↔ phase ↔ việc hoãn | đề xuất |
| 2026-11-16 | M1 | Plan M1: giữ 1 phase (23 task T0–T21+TZ); `app/src-tauri` (`sendrook-app`) + `app/ui` Vite/Svelte 5/TS 6; crate mới `sendrook-import` (curl) + `sendrook-i18n`; watcher `notify`; settings người dùng ở `<app_data>/settings.json`; `deny.toml` cho CC0-1.0, bỏ plugin clipboard (BSL-1.0); đổi thư mục dữ liệu (UC32) dời M4 — NEEDS-CONFIRM | Discuss + plan-review tự động (M1-CONTEXT D1–D35) | auto |
| 2026-11-17 | M3 | Tách M3 thành M3-env-vars (UC10, UC11, UC39–UC41) + M3B-auth-net (UC12–UC14, UC42–UC44, cần M3); M4/M7 cần thêm M3B, M11 cần M3B thay M3 | 11 UC quá lớn cho 1 phase; ROADMAP đã gợi ý tách; auth/secret dùng hệ biến của M3 | auto |
| 2026-11-18 | M3B | Crate thuần mới `sendrook-auth` (không IO/async, AR-02): Basic, Bearer, API key, Digest (MD5/SHA-256, qop auth/auth-int), AWS SigV4, JWT (HS/RS/ES), OAuth1.0a (HMAC-SHA1 + PLAINTEXT), builder/parser OAuth2 + PKCE S256; thời gian/nonce tiêm vào; `sendrook-http` phụ thuộc `sendrook-auth` để tính Digest/SigV4 mỗi hop (`ResolvedRequest.auth: WireAuth`); cập nhật sơ đồ + AR-01 + test layering | Auth là logic thuần, test bằng vector; Digest/SigV4 phải tính lại theo từng hop trong transport (M3B-CONTEXT D1) | auto |
| 2026-11-18 | M3B | Crypto dùng `ring` (đã có) + `md-5`; JWT/SigV4/OAuth1/OAuth2 tự viết (bỏ `jsonwebtoken` vì kéo aws-lc-rs bị cấm, `aws-sigv4`/`oauth2` nặng/kéo reqwest); OAuth1 RSA-SHA1 không làm (chỉ có crate `rsa`, RUSTSEC-2023-0071) → Chuyển phase/NEEDS-CONFIRM | Giữ cây dependency nhỏ, tránh crate bị cấm/có advisory (M3B-CONTEXT D2) | auto |
| 2026-11-18 | M3B | Biến secret: `Variable.secret: bool`, file lưu hàng secret không có giá trị; `SecretStore` tiêm qua `SharedOptions` (test dùng store bộ nhớ); OS store = `keyring-core` + store từng OS; key `sendrook/<workspace_id>/<scope_id>/<var_key>` (mở rộng AR-80 từ env_id sang mọi scope); giá trị chỉ vào qua `secret_set`/`secret_reveal`/`secret_extract`; fallback `.sendrook/secrets.age` + passphrase (GUI dialog / CLI `SENDROOK_SECRETS_PASSPHRASE`); không có store → `vars.secret_unavailable` (CLI `--strict` → lỗi); preview/Copy cURL giữ `{{name}}`, snapshot/example che | Secret không bao giờ vào git (AR-80/AR-83), test không đụng keychain thật (M3B-CONTEXT D5) | auto |
| 2026-11-18 | M3B | `format_version` 4 chỉ khi workspace dùng auth (khác Inherit/None) hoặc biến secret (`uses_auth`/`uses_secrets`, như `uses_vars`); app cũ mở chỉ-đọc | Không nâng version file khi không cần, app cũ không ghi đè mất dữ liệu (M3B-CONTEXT D7) | auto |
| 2026-11-18 | M3B | Cookie jar `cookie_store` 0.22 tiêm vào `SendOptions`, áp mỗi hop redirect; cookie bền lưu `<data_dir>/cookies/<workspace_id>.json` (không trong workspace), cookie phiên chỉ bộ nhớ; header `Cookie` người dùng đặt → jar bỏ qua request đó; origin `CookieJar`; lệnh `cookie_list/set/delete/clear` + event `cookies://changed` + dialog Cookies; CLI jar bộ nhớ mỗi lần chạy + `--cookie-jar FILE` | Cookie là dữ liệu máy cục bộ, không commit; hành vi giống Postman (M3B-CONTEXT D9) | auto |
| 2026-12-08 | M4 | Tách M4 thành M4-import-export (UC16, UC17, UC66 + env/globals Postman của UC45) → M4B-history (UC15, UC46, UC32 đổi thư mục dữ liệu dời từ M1, crate mới `sendrook-store`) → M4C-interop (phần còn lại UC45: Bruno `.bru`, HAR import + export, Swagger 2.0, export OpenAPI 3, import hàng loạt kéo-thả thư mục); M4B/M4C độc lập nhau, cùng cần M4; M5 cần M4, M6 cần thêm M4B, M9 cần M4 + M4C + M2 | ~38 AC trong 1 phase quá lớn (M3B 22 AC đã cần 2 vòng converge); Demo, M5 và M9 phụ thuộc import chứ không phụ thuộc history; store SQLite là hạ tầng mới nên tách riêng (research/split.md) | auto |
| 2026-12-08 | M4 | M4-import-export (M4-CONTEXT D1–D9): `sendrook-import` thuần trả `Imported { collections, environments, globals, examples, secrets, warnings }` + `detect`, module `postman`/`insomnia`/`openapi`/`curl`, YAML qua `sendrook_model::from_yaml`, `$ref` OpenAPI 3.0/3.1 tự viết, không phụ thuộc `sendrook-template`; engine `import_preview{,_file,_text}`/`import_commit` (một `write_vars`, secret vào `SecretStore`, quét lộ secret; trùng tên env → `name (2)`; undo = `delete_items(created)`); auth không map được → `Auth::None` + warning (không `Inherit`), script Postman giữ trong `extra.scripts`; export `sendrook_import::export::{curl, snippet, postman}` (`curl::export` dời sang `export::curl`, `export_curl` → `export_snippet(id, lang)`, 12 ngôn ngữ); snippet render preview đã resolve (secret giữ `{{name}}`, auth `***`, header/query nhạy cảm gõ tay → `***` + `export.credential_masked` — đổi hành vi Copy cURL M3B), Postman export giữ `{{var}}` không kèm giá trị secret; sửa lỗi cURL export (HEAD → `-I`, key form mã hoá, Digest/SigV4/max_redirects, Content-Type tự thêm); UI dialog Import, `CodeSnippetDialog`, menu phẳng `ctx-export-postman`; fixture tự dựng (petstore Apache-2.0), collection thật của team chỉ Demo `[manual]`; OpenAPI export để M4C (M4C sửa AR-90) | Discuss tự động từ research/import.md + research/export.md | auto |
| 2026-12-12 | M5 | Tách M5 thành M5A-scripts (UC18, UC19, UC48: crate `sendrook-script`, `pm.*`, hook pre/post, trust, tab Scripts/Tests, log console) → M5B-runner-cli (UC20 phần engine, UC21, UC49: `Engine::run_collection`, `sendrook run`, `--trust`, `--format json`, JUnit/JSON, exit code) → M5C-runner-gui (UC20 GUI, UC47: cửa sổ Runner, assertion không code, JSON Schema/OpenAPI); M6 cần M5B, M11 cần M5A, M12 cần M5C | Scout ước ≈55–65 AC cho M5 cũ, quá trần ~40 AC/phase (research/scout-engine.md) | user |
| 2026-12-12 | M5A | Script lưu typed `scripts: {pre_request, post_response}` (YAML khối literal), migrate `extra.scripts` Postman khi load, export Postman ghi lại `event`; `pm.environment.set` ghi `.sendrook/local.yaml` `env_values` (GUI), collectionVariables/globals chỉ overlay phiên, `pm.variables` cục bộ mỗi lần gửi; trust trong `UserSettings` theo id + root canonical, workspace tạo tại máy tự tin, clone/import hỏi bằng Alert WorkspaceTrust ở lần gửi đầu có script; dependency chạy script riêng nhưng test không vào kết quả cha; `pm.expect` = tập con kiểu chai (prelude JS); pool std thread (N = số CPU), Runtime+Context mới mỗi lần, deadline 5 s + huỷ qua interrupt handler, giới hạn 64 MB; `pm.sendRequest` đi qua engine; test + log script trong `ExecutionResult`, console, tab Tests, history (M5A-CONTEXT D1–D9) | Chuẩn Postman (AR-90), trust không để repo tự khai (AR-82), một pipeline (AR-30), sandbox (AR-51, AR-81) | user |
| 2026-12-13 | M7 | Tách M7-protocols thành M7A-graphql-realtime (UC22, UC23: RequestKind + format 7, GraphQL, WebSocket/SSE + hạ tầng session/streaming trong sendrook-http) → M7B-grpc-mcp (UC24, UC50: crate mới sendrook-grpc, sendrook-mcp, format 8); M8 cần M7A, M12 cần M7B | Scout ước 28–45 AC (gộp ≈47) > trần ~40 AC/phase; cắt theo dependency như M5/M6 (research/discuss.md) | auto |
| 2026-12-13 | M7A | M7A-graphql-realtime (M7A-CONTEXT D1–D56): `Request.kind: RequestKind` (`http`/`graphql`/`websocket`/`sse`, không ghi khi `http`) + `Body::Graphql` + `Request.realtime`, `format_version` 7 chỉ khi dùng (D1–D2); đổi loại trong lõi `RequestEdit::Kind` không mất dữ liệu (D3, D33); GraphQL = POST JSON qua đường gửi chung, introspection chỉ khi bấm, cache bộ nhớ, trần 8 MiB (D5–D6); WS bằng codec h1 của mình qua `connect_upgrade` (proxy CONNECT, ALPN `http/1.1`), SSE `send_streaming` + parser WHATWG thuần (D9, D12); phiên sống dùng chung `prepare` với `send_one`, sự kiện `session://<tab_id>`, log engine 5.000 message / 32 MiB, một mục history JSONL đã che mỗi phiên (D10, D13–D14, D17); runner/load/monitor bỏ WS/SSE (`run.kind_skipped`), CLI từ chối (`send.kind_unsupported`) (D15); badge token DS `m-gql`/`m-stream` thay class artboard (D20); không crate mới, dep `tokio-tungstenite`, `graphql`, `cm6-graphql` (D8) | Chốt tự động khi user vắng; khớp AR-30/AR-40/AR-44/AR-52; lệch artboard ghi thành Decision (NEEDS-CONFIRM ở M7A-CONTEXT › Chuyển phase) | auto |
| 2026-12-14 | M8B | M8B-mqtt-soap (M8B-CONTEXT D1–D7): MQTT 3.1.1/5 bằng codec `rumqttc` 0.25.1 `default-features = false` (chỉ codec, chỉ `sendrook-engine`, `clippy.toml` cấm `EventLoop`/`MqttOptions`/`AsyncClient`/`Client`) trên kết nối của mình: `sendrook_http::stream_connect` + `Alpn::None` (proxy CONNECT/PAC/CA/client cert dùng lại) và WS subprotocol `mqtt`; phiên = dialect MQTT trên `Run` (CONNECT/CONNACK trong `connect`, tự lùi 5 → 3.1.1 một lần, subscription + publish chưa ack sống qua nối lại); lệnh `session_publish/subscribe/unsubscribe`; MQTT bỏ qua ở CLI/runner/export, không import | Crate mới trong lock chỉ `rumqttc`, `flume`, `fixedbitset`; client có sẵn của rumqttc tự mở socket, bỏ qua proxy/TLS/cert của Sendrook (AR-40, UC4/UC27/UC42); dialect dùng lại reconnect/history/log của M8A (research/scout-mqtt.md) | auto |
| 2026-12-14 | M8B | SOAP/WSDL (M8B-CONTEXT D8–D9): crate thuần mới `sendrook-soap` (`sendrook-model` + `quick-xml` 0.42 không default features; WSDL 1.1 nạp theo bước, engine lấy URL qua `run_scoped`, file trong root; envelope độ sâu 3; `fault::parse` 1.1/1.2); `RequestKind::Soap` lưu SOAPAction + endpoint khi chọn operation nên gửi/CLI/runner/export như HTTP POST không cần WSDL; header tự động 1.1/1.2 trong `resolve` sửa/tắt được; Fault → cảnh báo `soap.fault`; WSDL 2.0 ngoài phạm vi | `quick-xml` đã có trong lock (MIT); crate thuần test được không IO (AR-02); request SOAP là HTTP trên dây (research/scout-soap.md) | auto |
| 2026-12-15 | M11 | Tách M11 → M11A-themes-templates (UC60 file theme, UC64, khung cửa sổ Extensions) → M11B-wasm-plugins (UC56, theme qua plugin) | ≈64 AC > ~40 (tiền lệ M5–M9); plugin dùng khung Extensions + kho theme của M11A | auto |
| 2026-12-14 | M8B | Format + UI (M8B-CONTEXT D10–D12): `Mqtt`/`Soap` `min_format_version` 10 (`MQTT_SOAP_FORMAT_VERSION`); editor SOAP = `SoapEditor` + aside kiểu gRPC, composer/Subscriptions MQTT trong Realtime — cả hai là mở rộng artboard (dáng vẻ NEEDS-CONFIRM); gỡ 6 mask fidelity M8B, hàng sidebar `Sensors`/`Notifications`/`CurrencyConverter` theo artboard | Không artboard cho editor SOAP / composer MQTT (discuss §4 mục 1); hàng sidebar Protocols của artboard giờ vẽ được (research/scout-kinds-ui.md) | auto |
| 2026-12-16 | M12 | Tách M12-ai thành M12A-ai-assistant (UC57: provider Anthropic/OpenAI/Ollama qua send_streaming, preview đã che = byte gửi đi, panel Assistant, Settings › Assistant) → M12B-mcp-server (UC61: HTTP 127.0.0.1 + stdio bridge, trust, xin phép mỗi lần gửi); M12B cần M12A (panel/Settings), M7B | Scout ước UC57 ≈31 + UC61 ≈27 AC > trần ~40 AC/phase; AI trước vì thẻ MCP nằm trong panel Assistant (research/discuss.md) | auto |
| 2026-12-16 | M12A/M12D | Cấu hình provider AI theo mô hình third-party inference của Claude Desktop: M12A làm kind gateway (wire Anthropic Messages, base_url bắt buộc, key keychain, auth scheme bearer/x-api-key, custom header định tuyến hiện trong preview), anthropic, openai (OpenAI-compatible), ollama + dò model, Test connection, idle timeout; Bedrock/Vertex AI/Azure AI Foundry/credential helper sang phase mới M12D-ai-cloud-providers sau M12B; không OAuth gói Claude.ai/ChatGPT | Dùng gateway tự host giữ subscription; điều khoản Anthropic cấm app bên thứ ba dùng credential Free/Pro/Max; cloud cần auth riêng (SigV4, Google OAuth) → tách để M12A ≤ 40 AC | user |
| 2026-12-16 | M12C/M12D | Thêm phase M12C-assistant-agent ngay sau M12B: agent nhiều lượt có tool-use trong panel Assistant, dùng lại tool MCP server của M12B sau cùng cổng trust + Allow/Deny mỗi lần gửi thật, mỗi lượt payload được xem trước/cho phép (AR-131), lịch sử theo phiên panel; cần M12A + M12B. Phase cloud (Bedrock/Vertex/Foundry/credential helper) đổi tên M12C → M12D, chỉ cần M12A, làm sau M12C | M12A giữ một lượt để preview = byte gửi đơn giản; agent cần tool + quyền của M12B nên đi sau M12B; cloud độc lập, xếp cuối | user |
| 2026-12-16 | M12D | Hoãn M12D-ai-cloud-providers (Bedrock, Vertex AI, Azure AI Foundry, credential helper): bỏ khỏi danh sách phase, ghi backlog (deferred) ở ROADMAP + REQUIREMENTS v2, contract M12A → cloud giữ đánh dấu deferred | Chưa cần lúc này; kind `gateway` của M12A đã phủ đường đi qua gateway tự host | user |

## Requirements

### Validated (đã ship, xác nhận giá trị)
<!-- tick khi phase ship xong, map UC -->
- [x] UC1–UC5 (M0, 2026-11-16): workspace YAML, gửi HTTP đủ loại body, response + timing, timeout/redirect/proxy/TLS/huỷ, CLI `sendrook send`

### Active (đang làm — chi tiết ở REQUIREMENTS.md)
- [ ] UC1–UC67 theo REQUIREMENTS.md (v1)
