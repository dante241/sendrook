# M12-ai: discuss decisions (auto, 2026-12-16)

These decisions were made with `--all --auto`; every one is `auto` (R15) and goes to the user afterwards.
- **Inputs:** `research/{scout-ai,scout-mcp-server,scout-ui}.md`; ROADMAP (M12 line, contracts M5C → M12 and M7B → M12, M13); REQUIREMENTS UC57, UC61; ARCHITECTURE AR-02/03, AR-72, AR-80, AR-82/83/84, AR-101, AR-126, AR-131, AR-132; M4R-CONTEXT D62 and D67 (both `user`); the M7 split precedent (`../M7-protocols/research/discuss.md`).
- **Symbols checked:**
  - Streaming and secrets: `send_streaming(req, opts, cancel)`, whose timeout covers the head only (`crates/http/src/stream.rs:33`); `SecretScope` (`crates/model/src/auth.rs:329`); `default_store`, `secret_key`, `checked_key`, `secret_set` (`crates/engine/src/secrets.rs:343/363/418/453`).
  - Drafts and assertions: `Engine::import_curl` (`send.rs:1592`); `history_open` builds a session-only `Unsaved` draft (`history/api.rs:100`); `AssertTarget` is tagged `kind` and includes `schema`/`openapi` (`crates/model/src/assertions.rs:20-45`).
  - Settings: `UserSettings` (`crates/model/src/user.rs:14-71`); `SECTION_IDS` and the colour union (`SettingsScreen.svelte:4-10`).
  - Shell and shortcuts: the shell asserts (`shell.test.ts:52-63`, `149-157`); `DEFAULTS` (`lib/shortcuts.ts:27-50`); the toolbar rule in `ui.md` (`WindowToolbar.svelte` row); the 25 `"phase": "M12"` masks in `tools/fidelity/screens.json` (`x 1342, y 6`), which sit inside the `toolbar + tab bar` region that D62 exempts.

**D-a · Split M12 into M12A-ai-assistant, then M12B-mcp-server.**
- **Size:** UC57 is about 17 engine + about 12 UI AC (the UI scout's ACs 11–13 are MCP), so about 31 AC. UC61 is 24–30 AC. Together that is about 58, which is over the ~40 cap (R13). The cut follows the use cases, as M5 and M7 did.

| Phase | UC | Est. AC | Needs | Demo |
|---|---|---|---|---|
| **M12A-ai-assistant** | UC57 | ≈ 31 (28–34) | M5C (assertions), M5A (script), M3B (keychain, network), M4B (`Unsaved` draft) | Ollama or a personal key. "GET httpbin uuid with Accept json" → Review → Send → Open as Draft (nothing is sent) → the user presses Send → "Write assertions for this response" → 3 rows with a dry-run pass → Add to Request → Send → Tests 3/3. |
| **M12B-mcp-server** | UC61 | ≈ 27 (24–30) | M12A (panel, Settings section, `assistant` fixture), M7B (`sendrook-mcp`), M5B (`send_json`), M9B (loopback listener) | Turn the MCP server on. Claude Desktop (`sendrook mcp` in its config) lists the collections and reads a request. `send_request` → Sendrook shows an Allow/Deny alert with the masked request → Allow → Claude gets the masked `sendrook.send/1` result. |

- **Why AI first:**
  - The ROADMAP demo leads with "mô tả → request + assertion".
  - The only mockup is the Assistant panel, and the MCP card lives inside it. M12B therefore only adds a card to a shell that already exists.
  - UC61 does not block UC57.
- **Rejected:**
  - MCP first. It would have to build the panel shell and FloatPanel kit without the feature they were drawn for, and M12A would then rework them.
  - No split (≈ 58 AC).
  - Three phases. The AI engine and the AI UI share one preview contract, so splitting them gives an engine-only phase with no demo.
- **R13 edits, all in one pass:**
  1. **ROADMAP:**
     - Replace the `[~] **M12-ai**` line with:
       - `- [~] **M12A-ai-assistant** — Trợ lý AI dùng key của user (Anthropic Messages, OpenAI Chat Completions + endpoint tương thích, Ollama local) stream qua `sendrook_http::send_streaming`; tắt mặc định, xem trước đúng nội dung sẽ gửi (đã che secret), chỉ gửi khi bấm Send; sinh request (mở thành draft chưa lưu, không tự gửi), assertion (kiểm + chạy thử trên response), test script (kiểm cú pháp), giải thích lỗi; panel Assistant (artboard Assistant light/dark), mục Settings › Assistant, key ở keychain `sendrook/app/ai/<provider>`. *Demo: mô tả bằng lời → Open as Draft → tự gửi → "Write assertions" → Add to Request → Tests 3/3.* · cần: M5C, M5A, M3B, M4B · UC: UC57`
       - `- [ ] **M12B-mcp-server** — MCP server cục bộ: app chạy Streamable HTTP `127.0.0.1:7731` (token keychain + kiểm `Origin`), `sendrook mcp` stdio chuyển tiếp tới app; chỉ workspace đã trust, xin phép (Alert, request đã che) trước mỗi lần gửi; thẻ MCP trong panel Assistant, Activity…, mục Settings. *Demo: Claude Desktop liệt kê collection, đọc request, gửi request sau khi user Allow.* · cần: M12A, M7B, M5B, M9B · UC: UC61`
     - **Graph:** `M7B ─→ M12A ─→ M12B (M12A cần M5C)`. Paragraph: "M12 tách 2026-12-16 thành M12A (trợ lý AI) → M12B (MCP server): ≈58 AC > ~40".
     - **Contracts:**
       - `M7B → M12`: append "bị thay bởi M7B → M12B" and add that line.
       - `M5C export … → M12 (sinh assertion)`: change it to `M12A`.
       - Add an `M12A → M12B` contract (D-k).
  2. **COVERAGE.md:** does not exist in this feature, so there is nothing to reassign and no need to run `coverage.py`.
  3. **REQUIREMENTS:** set the Phase column to UC57 → M12A and UC61 → M12B. Add a "Đọc bắt buộc" line for **M12A/M12B**: `phases/M12-ai/research/{scout-ai,scout-mcp-server,scout-ui,discuss}.md`; artboards `Assistant.png`, `AssistantDark.png`.
  4. **STATE:** `total_phases: 27`, `completed_phases: 24`, `percent: 89`, `active_phase: "M12A"`, `next_phases: ["M12A","M12B","M13"]`.
  5. **PROJECT Key Decisions row:** `| 2026-12-16 | M12 | Tách M12-ai thành M12A-ai-assistant (UC57: provider Anthropic/OpenAI/Ollama qua send_streaming, preview đã che = byte gửi đi, panel Assistant, Settings › Assistant) → M12B-mcp-server (UC61: HTTP 127.0.0.1 + stdio bridge, trust, xin phép mỗi lần gửi); M12B cần M12A (panel/Settings), M7B | Scout ước UC57 ≈31 + UC61 ≈27 AC > trần ~40 AC/phase; AI trước vì thẻ MCP nằm trong panel Assistant (research/discuss.md) | auto |`
  6. **Regression ACs carried by M12A:** M3B AC-01–AC-04 (secret store; a new `SecretScope` arm); M5C AC-01/04/08 (assertion model, evaluate, masked reasons); M4R AC-13.b (no toolbar action cluster, D67). M12B carries M7B AC-13–AC-15 (MCP client both eras; `sendrook-mcp` gains a `server` module).

## M12A decisions (planned next)

**D-b · Provider code lives in an engine module (`crates/engine/src/ai/`), not a new crate.**
- **Modules:**
  - `ai/wire.rs`: pure, no tokio. Request-body builders and stream decoders. Input is `(event, data)` from `sse::Parser`, or NDJSON lines. Output is `AiChunk::{Delta(String), Done, ProviderError{..}}`.
  - `ai/context.rs`: builds the masked context and the preview.
  - `ai/output.rs`: pure. Splits fences and checks their shape.
  - `ai.rs`: IO through `send_streaming`, preview store, events.
- **Why:** about 500 lines with one consumer. A crate would need a Cargo/layering row and a `FORBIDDEN_IN_PURE` entry with no gain. AR-03 holds, since app and CLI only call `Engine::ai_*`. The pure files are unit-tested without IO. No SDK and no new dependency (`reqwest`/`async-openai` would add a second HTTP stack and possibly the banned `aws-lc-rs`).
- **Rejected:** a pure crate `sendrook-ai` (the scout's option). It stays possible later if a second consumer such as the CLI appears.

**D-c · Providers and wire formats.**
- **Provider enum:** `AiProvider::{Anthropic, OpenAi, Ollama}`.
  - **Anthropic:** `POST {base|https://api.anthropic.com}/v1/messages`, body `{model, max_tokens: 4096, system, messages:[{role:user, content}], stream:true}`. Headers `x-api-key`, `anthropic-version: 2023-06-01`. SSE events `content_block_delta` (`text_delta`) → Delta; `message_stop` → Done; `error` → ProviderError; `ping` is ignored.
  - **OpenAI:** `POST {base|https://api.openai.com}/v1/chat/completions`, body `{model, messages:[system, user], stream:true}`, `Authorization: Bearer`. SSE `choices[0].delta.content` → Delta; `data: [DONE]` → Done. A custom `base_url` covers OpenAI-compatible servers (Groq, OpenRouter, LM Studio, Ollama `/v1`).
  - **Ollama:** `POST {base|http://127.0.0.1:11434}/api/chat`, body `{model, messages, stream:true}`, no key. NDJSON is split on `\n` with a 1 MiB line cap; `message.content` → Delta; `done:true` → Done.
- **Request:** built like `plugins/net.rs::plugin_send`: a hand-made `ResolvedRequest` and `network::send_options(engine, &user)` (proxy, PAC, CA, client cert, AR-40).
  - Our own `Accept` header replaces the automatic SSE one: `text/event-stream`, or `application/x-ndjson` for Ollama.
  - No cookie jar, `follow_redirects=false`.
  - Loopback hosts always go `ProxyRoute::Direct`.
  - TLS is **always verified**, even when the user turned verification off globally, because a key travels.
  - A base URL that carries a key must be `https`, unless the host is loopback (`ai.endpoint_insecure`). Ollama may use plain `http` anywhere.
- **Not recorded:** AI calls never go to history or the console. `tracing` logs provider, status, byte counts, duration and error code only (AR-72).
- **Limits** (`SharedOptions.ai_limits`; tests shorten them): head 60 s, idle 60 s between chunks (`tokio::time::timeout` around `recv`), total 10 min, reply text 256 KiB (beyond that the stream stops with warning `ai.reply_truncated`, and the text so far is kept).
- **Non-2xx answers:** the body is read up to 64 KiB, the provider message is cut to 512 chars, and every key is scrubbed.
- **Rejected:** the OpenAI Responses API (compatible servers lack it); a Rust SDK.

**D-d · Keys: `SecretScope::Ai { provider }` → `sendrook/app/ai/<anthropic|openai>`.**
- **Code changes:** add a `secret_key` arm; a `checked_key` machine arm next to `ClientCert`/`Proxy`; exhaustive arms in `import.rs`/`leaks.rs`; specta and `bindings.ts`.
- **Writing:** the UI uses the existing `secret_set` (the `NetworkSettings.storeSecret` pattern). "Remove" writes `""`, and the engine treats an empty key as missing. The new `ai_key_state(provider) -> bool` never returns the value; `secret_reveal` is not used for AI.
- **Reading:** the engine reads the key on the blocking pool at **Send** time, not when the preview is built, and adds it to the masking `Secrets`.
- **Without a workspace:** `secret_set` needs a session, so with no workspace open the key field is disabled with the hint "Open a workspace to save the key" (same as the proxy password).
- **Storage location:** with the OS keychain the key is machine-wide (service `sendrook`). Without one it lands in that workspace's `.sendrook/secrets.age`.
- **Errors:** `SENDROOK_SECRET_STORE=none` or an empty key → `ai.key_missing {provider}`. A locked age store keeps its existing secret codes.
- **AR-80:** the text gains `sendrook/app/ai/<provider>` (auto, see NEEDS-CONFIRM 5).
- **Rejected:** a separate machine store outside `SharedOptions` (a second secret convention); keys in `settings.json` (AR-80).

**D-e · `UserSettings.ai: AiSettings`, OFF by default.**
- **Shape:** `#[serde(default, skip_serializing_if = is_default)]`, with fields:
  - `provider: Option<AiProvider>`. `None` means Off and is the default (AR-131).
  - `anthropic`, `openai`, `ollama`: each `AiEndpoint { model: String, base_url: Option<String>, extra }`.
  - `extra`.
- **Models:** default to `""`. Settings shows placeholders (examples, not defaults). An empty model → `ai.model_missing`. Reason: model names go stale, and a stale default would turn into a 404.
- **Saving:** through `set_user_settings_checked` (CAS). A change to provider, model or base URL marks open previews stale.
- **Include response body:** a per-ask panel checkbox, off by default, **not** persisted. The mockup draws it ticked; the fixture ticks it.
- **CLI:** nothing new. UC49 `--format json` stays the interface for agents.

**D-f · What is sent, and the preview (AR-131, AR-83).**
- **Context** (`ai/context.rs`, built only from engine-held state, never from UI text):
  1. The active request draft as a template, through `history_mask::mask_template` (typed credentials → `***`, `{{var}}` kept). Other kinds than HTTP or GraphQL send only kind, name and masked URL.
  2. If the tab has a response viewer: the sent exchange from that view, through `redact_exchange(Secrets::of(snapshot.secrets) + learned headers)`, then `status reason`, size, time and response headers.
  3. The body, only when "Include response body" is ticked: up to 32 KiB, `scrub_bytes` then `mask_json(.., keep_templates)`, marked `[truncated]` when cut.
  4. If the send failed: `ErrorInfo {code, detail}` and the translated message. Failed tests go through `mask_test`.
  5. A last pass over the whole text with `leaks::PATTERNS` (JWT, AWS key, …) → `***`.
- **Ask flow, two steps:**
  1. `ai_prepare(AiAsk {request_id?, view_id?, question, include_body}) -> AiPreview {preview_id, provider, model, endpoint, context_text, body_text (the exact JSON body), masked_count, bytes}`.
  2. `ai_send(preview_id, stream_id)` sends **`body_text` byte for byte** and adds only the key header.
- **Preview lifetime:** previews live in engine memory (at most 16, 10 min). Expired or stale → `ai.preview_expired`.
- **Preview display:** the panel shows `context_text` and the question in the disclosure. "Show request JSON" shows `body_text`, with the system prompt included. The key header is shown as `***`.
- **Rejected:** a UI-built payload (AR-131 says the preview *is* the payload); `ExecutionResult`/`ResponseView.sent` as a source (raw values); multi-turn memory (see D-i).

**D-g · Outputs arrive as fenced blocks and are checked before anything can be applied.**
- **Prompt:** the system prompt (English, fixed in `ai/prompt.rs`) asks the model to reply in the UI language and to put actionable output in fences:
  - ` ```sendrook-request `: one cURL command.
  - ` ```sendrook-assertions `: a JSON array of `Assertion`.
  - ` ```sendrook-test `: post-response JS.

  Other text and fences show as plain text and mono code. Nothing is rendered as HTML or markdown (CSP, XSS).
- **On Done:** `ai/output.rs` returns `AiResult { segments: Vec<Text | Artifact { kind, payload, problems }> }`, with at most 5 artifacts.
- **request:**
  - Parsed with `sendrook_import::curl::parse_request`; must be HTTP.
  - "Open as Draft" → new `Engine::open_unsaved(request, parent) -> RequestDraft` (the `history_open` `Unsaved` path, parent = the active request's parent). It opens in a new tab.
  - **Never sent** (AR-131). An acceptance test checks that no send command was called.
- **assertions:**
  - serde into `Vec<Assertion>`, at most 50 rows. Each row is checked: `JsonPath::parse`, regex under `REGEX_SIZE_LIMIT`, and `schema`/`openapi` targets rejected (file paths).
  - The rows are dry-run with `assertions::evaluate` against the context's snapshot and shown with pass/fail.
  - "Add to Request" sends the existing draft edit `RequestEdit::Assertions(existing ++ new)` (not saved). "Copy" copies YAML.
- **test:**
  - New `sendrook_script::check(code) -> Result<(), Diagnostic>`: `new Function(code)` in a fresh limited context, with the code passed as a value (it compiles but does not run). Limit 64 KiB.
  - "Add to Tests" appends to `Scripts.post_response` through `RequestEdit::Scripts`. An untrusted workspace keeps today's rule (script skipped at send).
- **explanation:** text only.
- **Invalid block:** the artifact carries `problems: [ai.invalid_output {kind, reason}]` and its raw text, with no apply button. The rest of the reply still shows.
- **Rejected:** JSON mode / tool calling (differs per provider, and Ollama support varies); YAML request output (there is no text API, and cURL has a parser already).

**D-h · IPC, events, cancel.**
- **Commands:** `ai_prepare`, `ai_send`, `ai_cancel(stream_id)`, `ai_key_state(provider)`, `ai_open_request(request, parent)`. Assertions and scripts go through the existing draft-edit command; settings and keys through the existing commands. All are in `bindings.ts` and the main-window capability.
- **Events:** `ai://<stream_id>` → `AiEvent::{Delta{text}, Done{result}, Failed{error: ErrorInfo}, Cancelled}`. The UI listens before calling `ai_send` (session/run pattern).
- **Concurrency:** one stream per window. Send is disabled while streaming; Stop shows instead.
- **Cancel:** closing the panel or the window cancels. Cancel keeps the partial text and parses no artifacts.

**D-i · Single-turn asks.**
- Each Send carries the fixed instructions + the current context + this question.
- Earlier bubbles stay in the panel (window memory only, dropped on close, AR-72 spirit) but are not re-sent. The preview therefore stays small and exact.
- **Rejected:** conversation memory (it re-sends model output and makes the preview grow).

**D-j · Error codes `ai.*`** (in `ERROR_CODES`/`WARNING_CODES` and `errors.ftl` en/vi).
- **Errors:**

| Code | When |
|---|---|
| `ai.disabled` | Provider is Off |
| `ai.key_missing {provider}` | No key stored, or an empty key |
| `ai.model_missing {provider}` | Model field is empty |
| `ai.endpoint_invalid {url}` | Base URL does not parse |
| `ai.endpoint_insecure {url}` | Plain `http` to a non-loopback host with a key |
| `ai.key_invalid` | 401 or 403 |
| `ai.model_not_found {model}` | 404 |
| `ai.rate_limited {retry_after?}` | 429 |
| `ai.provider_error {status, message}` | Other non-2xx answers, or an `error` event in the stream |
| `ai.unreachable {endpoint, cause}` | DNS, connect or TLS failure; wraps the `http.*` code in `cause` |
| `ai.timeout {phase: head\|idle\|total, secs}` | One of the D-c limits ran out |
| `ai.preview_expired` | Preview gone or stale |

- **Warnings:** `ai.invalid_output {kind, reason}`, `ai.reply_truncated`.

**D-k · Assistant panel UI. The user's D67 wins over the mockup's toolbar button.**
- **Entry points:**
  - D67 (`user` 2026-12-10) removed the toolbar's right-hand action cluster, and inspector moved to a shortcut.
  - So there is **no toolbar button**. The panel opens from:
    - View › Assistant (`menu://command`);
    - the palette `toggle-assistant`;
    - the shortcut **Mod+Shift+A** (free in `DEFAULTS`; Ctrl+Alt is avoided because of AltGr);
    - an **Explain** button in the response pane's failed-send state (it pre-fills "Explain this error").
  - In the main window the panel's open state is a store; the shortcut or menu closes it again.
- **`shell.test.ts`:**
  - Keep every "no window action buttons" assert (`.glass-grp`, buttons after `.sp`).
  - Rewrite "has no Assistant button" to "no Assistant control inside `toolbar`; `toggle-assistant` opens `assistant-panel`".
- **Fidelity masks:** relabel the 25 `"phase":"M12"` masks to `phase: "D67"`, reason "D67: no window action buttons; the Assistant opens from View menu, ⌘⇧A, palette".
- **Panel parts** (kit only; new kit `lib/ui/FloatPanel.svelte` owns `.float-panel`; new kit `Disclosure` for `details/summary`; bubble styles live in FloatPanel):
  - Header: "Assistant" + `PopUp`. The options are only the configured providers ("Claude · your key", "OpenAI · your key", "Local model (Ollama)") plus "Off". Choosing one saves `ai.provider`.
  - Conversation column.
  - Artifact cards: `Card`+`Table` with a pass/fail `StatusPill`; buttons "Add to Request" (default), "Copy", "Open as Draft", "Add to Tests".
  - Disclosure "What will be sent to {provider}" / after Send "What was sent to {provider}", with the masked caption and the count.
  - Composer: `TextField multiline rows=2` with a real label, the `Check` "Include response body", and the default button "Review and Send". That button calls `ai_prepare`; the preview opens with **Send** (default) and Cancel; Send streams and then shows Stop.
- **States without a mockup:**
  - Off or no key: `Empty` + "Set Up in Settings…" → Settings › Assistant.
  - Unreachable or other errors: `ErrorCard` with the code.
  - Streaming: Stop.
- **Settings › Assistant** (`id: 'assistant'`, icon `sparkles`, tile `purple`, which extends the colour union):
  - A privacy note: "No Sendrook server; data goes straight to the provider, only when you press Send".
  - A provider `PopUp` (Off default).
  - One `Card` per provider: API key (password field, "Saved" + Remove, disabled without a workspace), Model (mono, placeholder), Base URL (mono, placeholder = official URL).
  - Every row label key is in `rows` for search. M12B adds an MCP card to this same section.
- **i18n** (en + vi, parity test): new `assistant.ftl`; `settings.ftl` rows; `errors.ftl` `ai-*`; `palette.ftl`, `menu.ftl`, `shortcuts.ftl`.
- **Fixture and fidelity:**
  - Screen `assistant` (root `assistant-panel`): Anthropic configured, the Post JSON 200 sent, the panel open, question "Write assertions for this response", preview open, reply + 3 rows played through `emitEvent('ai://…')` after the call is seen. Screen `settings-assistant`. Default IPC handlers go into `fixtureIpc` and `harness.ts`.
  - Pairs `assistant-light`/`assistant-dark`: refs from `render-refs.sh Assistant AssistantDark`. Panel-only regions with an offset of mockup top 44 → app `--h-pane` (D62). The **MCP card region is masked with `phase: "M12B"`**. Native chrome masks.
  - Responsive: `assistant`, `assistant-vi`, `settings-assistant`, `settings-assistant-vi`. The 372 px panel with Vietnamese text is the clip risk (AR-126).
  - Recapture last.

**D-l · Testing without real keys.**
- **Engine:** a local fake-provider server under `crates/engine/tests/support/` (hyper, AR-101), mirroring the M7B MCP fixture.
  - Modes: `anthropic`, `openai`, `ollama`, each with scripted deltas.
  - Status modes 401, 404, 429 (with `retry-after`), 500, plus `error` mid-stream.
  - Timing modes: stall-before-head, stall-mid-stream, slow-drip.
  - It captures method, path, headers and body.
- **Wiring:** tests point `base_url` at the fake for every provider and inject an in-memory `SecretStore` and short `ai_limits`.
- **Key assertions:**
  - Captured body == `preview.body_text`.
  - Planted secrets never appear in the capture: env secret, `Authorization`, `?api_key=`, JSON `password`, a JWT in the body.
  - The key appears only in its header.
  - No request reaches the fake before `ai_send`.
- **Other layers:** `run_ipc ai_ipc::` for IPC and contract bindings. The UI acceptance tests `tests/acceptance/m12a` use mocked IPC. Pure tests cover `wire.rs`/`output.rs` with recorded stream samples.
- **Manual:** the demo AC against a real provider is `[manual]`.

## M12B outline (contracts fixed now; details at its own discuss)
- **Transport:** the app hosts Streamable HTTP on `127.0.0.1` only. Port 7731 is the default and configurable; `mcp_server.port_in_use`. It reuses `mock/serve.rs` `bind`/`run` without its CORS `*`.
  - Every call needs a bearer token (keychain `sendrook/app/mcp_server/token`, reset in Settings) and a missing-or-local `Origin`, otherwise 403.
  - There is no "open to network" switch in v1 (AR-132 allows one; YAGNI).
- **CLI:** `sendrook mcp [path]` (stdio). It bridges to the running app (engine function; port and token from settings and keychain). Without the app it serves only the read tools for a trusted `path`, and a send is refused with `mcp_server.permission_unavailable`.
- **Server code:** the JSON-RPC dispatcher and both-era handshake go in `sendrook_mcp::server` behind a `Tools` trait. The tools live in engine `mcp_server/` (AR-03).
- **Trust:** a new `Engine::trusted_gate` accepts `Trusted` only and is checked on every call. `--trust`/`UntrustedScripts::Run` does not bypass it.
- **Permission:** an app `Alert` (`TrustAlert` pattern) in the focused main window, with the masked request (`export_snippet`). Allow/Deny for **each** send (AR-132). After 60 s with no answer it is denied (`mcp_server.permission_timeout`); `notifications/cancelled` cancels it.
- **Sends:** results go through `send_json` + body scrub with the send's `Secrets` + a 1 MiB cap. Client elicitation is rejected because a host may auto-accept.
- **UI ownership (M12B):**
  - The MCP card at the bottom of the Assistant panel (switch, address, "Connected: <clientInfo.name>", Activity… sheet). It removes the `phase:"M12B"` masks in `assistant-light/-dark`.
  - The MCP card in Settings › Assistant.
  - `assistant-mcp-*` keys in `assistant.ftl`.
  - Codes `mcp_server.*`.
- **M12A → M12B contract:**
  - The `FloatPanel` kit and `AssistantPanel.svelte` with a footer area below the conversation.
  - `toggle-assistant` and the panel store.
  - The Settings section `assistant` (`SECTION_IDS`, `purple` tile).
  - Fixture screens `assistant`/`settings-assistant` and their pairs with the M12B mask.
  - `assistant.ftl`.
  - The context masking helpers in `ai/context.rs` (`leaks` final pass), reusable for MCP tool output.

## NEEDS-CONFIRM (each has a default; planning continues)
1. **No Assistant toolbar button** (D67 beats the mockup). The panel opens from View › Assistant, ⌘⇧A, the palette and Explain, with no close button, as in the mockup. Alternative: a `sparkles` button in the request section-tab row beside `</>`, which costs a mask in 25 pairs.
2. **Single-turn asks:** earlier turns are not re-sent.
3. **Empty model by default:** the user types the model name (placeholders only).
4. **Security over the global TLS setting:** AI always verifies TLS and requires `https` when a key is sent to a non-loopback host.
5. **AR-80 text:** add `sendrook/app/ai/<provider>`. A key set without an OS keychain lands in each workspace's `secrets.age`, and the key field needs an open workspace.
6. **"Include response body"** is off on each ask and not remembered (the mockup shows it ticked).
7. **M12B:** no network-exposure switch; a send with neither the app nor the bridge is refused (no client elicitation).
8. **The M12A demo with a real provider** (Anthropic key or local Ollama) is `[manual]`.
