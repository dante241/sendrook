I couldn't create `agents/planning/sendrook/phases/M12-ai/research/scout-ai.md`, because this session has read-only tools and no shell. The full report is below so you can save it to that path as-is. I also couldn't run the `codegraph query|node|callers|impact` commands R10 asks for. I used `mcp__codegraph_explore` plus targeted grep and read on the ranges it pointed to.

**Summary (≤ 20 lines)**
1. **Transport**: no SDK crate is needed. `sendrook_http::send_streaming` plus `sse::Parser` can already POST JSON and stream the answer. `sendrook-mcp` (`crates/mcp/src/http.rs`) does exactly this and is the pattern to copy. OpenAI and Anthropic stream SSE; Ollama `/api/chat` streams newline-delimited JSON, which needs a small line splitter.
2. **Limits of `send_streaming`**: HTTP/1.1 only; it adds `Accept: text/event-stream` and `Accept-Encoding: identity` unless our own header overrides them; its timeout only covers the wait for the response head, so the caller needs an idle timer between chunks.
3. **Network settings**: reuse `network::send_options(engine, &user)` (proxy, CA, PAC, client certificates) and the `settings()` helper in `plugins/net.rs` (`EffectiveSettings`, no redirects). The http crate never bypasses the proxy for loopback, so Ollama on localhost behind a manual proxy needs `NO_PROXY`.
4. **API keys**: add a machine-level `SecretScope::Ai { provider }` with key `sendrook/app/ai/<provider>`, written through `secret_set`, following the proxy-password pattern. The secret store is per workspace root and needs an open session; without an OS keychain the key ends up in that workspace's `.sendrook/secrets.age`.
5. **Settings**: add `UserSettings.ai: AiSettings`, off by default, and a new Settings section. `SENDROOK_DATA_DIR` is only the CLI's location for `settings.json`.
6. **Validating AI output**: everything has an existing landing place — `Request` plus `RequestEdit`, `curl::parse_request` (`Engine::import_curl`), `Vec<Assertion>` with `AssertTarget`/`AssertOp`, and `Scripts.post_response`. Assertions can be dry-run with `assertions::evaluate`. There is no JS syntax-check API yet.
7. **Masking before send**: `ResponseSnapshot.secrets`, `console_redact::{Secrets, redact_exchange, learn_headers}`, `history_mask::{mask_template, mask_json}`, `assertions::mask_test`. Console entries are already redacted; the live `ExecutionResult` and `ResponseView.sent` are not.
8. **CLI**: UC57 needs nothing there; UC49 `--format json` stays the interface for agents.
9. **UC57 ≈ 17 acceptance criteria** (range 15–19).

---

# scout-ai — M12-ai / UC57 (engine side)

## Summary
- No heavy SDK. `crates/http` already does streaming POST plus SSE parsing (`send_streaming` + `sse::Parser`), proven by `sendrook-mcp`'s Streamable HTTP transport. The three wire formats need about 3 small encoders and decoders (pure code).
- Network stack, keys, settings and masking all have existing patterns to copy: plugin host network (`plugins/net.rs`), proxy password in the secret store (`network.rs`), example save from a snapshot (`examples.rs`).
- Binding rules: **AR-131** (opt-in, user's own key, keychain per AR-80, off by default, send only on click, show exactly what will be sent, mask secrets per AR-83, never auto-send an AI-generated request); **AR-72** (no telemetry; logs never hold secrets or bodies); **AR-03** (app/cli depend on the engine only); **AR-02** (pure crates have no IO or tokio); **AR-84** (strict CSP, so all network stays in Rust); **AR-132** applies to UC61 only.
- A UI mockup already exists: `docs/design/sendrook-ui/source/Assistant.dc.html`. It shows a floating panel with a provider picker ("Claude · your key" / "Local model (Ollama)" / "Off"), a chat area, an assertion table with **Add to Request** / Copy, a "What was sent to Claude" disclosure ("Secrets and auth were masked. Nothing is sent until you press Send."), an "Include response body" checkbox, a **Review and Send** button, and an MCP server card. `UI-HANDOFF.md` names it `shell/AssistantPanel.svelte` with the icon `sparkles`.

## Files
| Path | What it holds |
|---|---|
| `crates/http/src/stream.rs:17-46` | `Streamed { sent, head, timing, chunks: mpsc::Receiver<Result<Bytes,HttpError>> }`, `send_streaming(req, opts, cancel)`. Runs `hops(.., &Flavor::Sse)`: redirects, cookies, Digest. `timeout_ms` bounds only the wait for the head. |
| `crates/http/src/lib.rs:64-90` | `ResponseHead`, `SendOptions` |
| `crates/http/src/lib.rs:836-880` | `auto_rows`: in SSE mode it adds `Accept: text/event-stream` and `Accept-Encoding: identity`; a user header with the same name overrides the automatic one |
| `crates/http/src/sse.rs:1-70` | `SseEvent::{Event{event,data,id}, Comment, Retry, TooLarge}`, `Parser::new().push(&[u8]) -> Vec<SseEvent>`; `MAX_EVENT_BYTES` = 16 MiB |
| `crates/mcp/src/http.rs:62-140, 222` | Template to copy: a base `ResolvedRequest` plus extra headers (origin `HeaderOrigin::auto()`, `Accept: application/json, text/event-stream`), `send_streaming`, status check, content-type branch, then a `chunks.recv()` loop that feeds the SSE parser |
| `crates/mcp/Cargo.toml` | Dependency set of an http-using sub-crate: model, http, bytes, futures-util, serde, serde_json, thiserror, tokio, tokio-util, url |
| `crates/engine/src/plugins/net.rs:96-230` | `plugin_send`: the engine builds a `ResolvedRequest` by hand, calls `network::send_options`, spawns the send on `engine.handle`, uses `console.unrecorded` when there is no owning request, then `discard`. `settings()` = `user.defaults.overlay(..).effective()`, `follow_redirects = false`, `check_cert`. |
| `crates/engine/src/network.rs:30-60, 95-110` | `send_options(engine, user)`; proxy password read from the store under `app_key(SecretScope::Proxy{host}, "password")`; `NetworkCache` is rebuilt when `vars_revision` changes |
| `crates/engine/src/secrets.rs:343-372, 420-498` | `default_store(root)` = one `FallbackStore` per workspace root (OS keychain, else `<root>/.sendrook/secrets.age`); `secret_key`; `checked_key` (machine scopes skip the row check); `Engine::{secret_store, secret_set, secret_reveal, secret_unlock}` (all need a session) |
| `crates/model/src/auth.rs:326-337` | `SecretScope` enum (adding a variant breaks exhaustive matches in `secrets.rs:370,430`, `import.rs:585`, `leaks.rs:469`, and the specta bindings) |
| `crates/model/src/user.rs:14-100` | `UserSettings` (`#[serde(default)]`, `extra`); fields `network`, `defaults`, `trusted_workspaces`, `plugins`, … |
| `crates/engine/src/lib.rs:111-160` | `SharedOptions` (`settings_path`, `secret_store`, `network` for the CLI, `proxy_resolver` for tests, `data_dir`) |
| `crates/cli/src/main.rs:536-548, 755-770` | `settings_path()` reads `SENDROOK_DATA_DIR`, else `default_data_dir(APP_IDENTIFIER)`; `SENDROOK_SECRET_STORE` / `SENDROOK_SECRETS_PASSPHRASE` |
| `crates/engine/src/console_redact.rs:19-310` | `Secrets::{of, add_value, scrub, scrub_in_place, scrub_bytes, longest}`, `redact_exchange`, `learn_headers`, `headers`, `url`, `is_secret_header`, `is_secret_param`, `MASK` |
| `crates/engine/src/sensitive.rs` | `HEADERS` (7 names, includes `x-api-key`, `api-key`) and `QUERY` (10 names) |
| `crates/engine/src/history_mask.rs:24, 214, 292` | `mask_template(&mut Request)` (typed credentials; `{{…}}` kept), `mask_json(bytes, keep_templates)`, `response_body(prefix, secrets, max)` |
| `crates/engine/src/examples.rs:128-200` | `example_save`: `resolve_source(&ResponseRef)`, then `Secrets::of(&snapshot.secrets)` and `scrub`/`scrub_bytes` on headers and body (memory or spilled file, read on the blocking pool). The closest precedent for "mask a response before it leaves". |
| `crates/engine/src/response.rs:126-145` | `ResponseSnapshot { status, reason, headers, version, mime, body, wire, secrets }` (no `sent`) |
| `crates/engine/src/send.rs:192-205` | `ExecutionResult::Completed { response, sent, warnings, tests, script_logs }` (**not redacted**) |
| `crates/engine/src/send.rs:1592-1610` | `Engine::import_curl(id, text)` → `curl::parse_request`, then replaces the draft (dirty) |
| `crates/engine/src/assertions.rs:103-130` | `mask_test`, `evaluate(rows, expected, &Response, head, owner, files)` |
| `crates/engine/src/export.rs:125` | `export_mask(&mut ResolvedRequest)` (masks typed sensitive header/query values) |
| `crates/model/src/console.rs:59-79` | `ConsoleEntry` (already redacted: url, sent, response preview ≤ 16 KiB, `error: ErrorInfo`, warnings, script_logs) |
| `crates/model/src/view.rs:17-43, 70` | `ResponseView` (its `sent` is the raw live value), `ErrorInfo { code, message, detail }` |
| `crates/model/src/edit.rs:13-36` | `RequestEdit::{Url, Method, Headers, Body, Auth, Scripts, Assertions, …}` |
| `crates/model/src/lib.rs:586` | `RawLang::{Json, Xml, Text, Html, Javascript}` |
| `crates/workspace/src/lib.rs:393` | `read_request_file` (YAML → `Request`, path based) |
| `crates/engine/tests/layering.rs:131-215, 232-262` | `allowed()` matrix, `FORBIDDEN_IN_PURE`; a crate missing from the matrix is a violation |
| `deny.toml` | Allowed licences; `aws-lc-rs` banned (ring only); unmaintained advisories ignored |
| `app/ui/src/lib/components/settings/SettingsScreen.svelte:4` | `SECTION_IDS = ['general','appearance','language','network','privacy','shortcuts','data']` |
| `app/ui/src/lib/components/layout/shell.test.ts:149-157` | **Pins that no Assistant button exists.** It must be changed when the panel ships. |

## Architecture: how UC57 maps onto what exists

### 1. Transport (no SDK)
- **New pure crate `sendrook-ai`**, allowed dependency {model} only, added to `FORBIDDEN_IN_PURE` with tokio. It would hold:
  - `Provider { OpenAi, Anthropic, Ollama }` plus an `OpenAiCompatible { base_url }` option, which covers Groq, OpenRouter, LM Studio and Ollama's `/v1`.
  - Request body builders (`serde_json`).
  - Stream decoders fed with `(event, data)` strings or NDJSON lines, emitting `Delta(String)`, `Done`, `Error`.
  - Extraction and validation of the structured output.
- The engine (`ai.rs`) does the IO and runs `sse::Parser`. This keeps the parsers unit-testable and means the AI crate does not depend on http.
- Alternative: mirror `sendrook-mcp` with deps {model, http}. That needs a layering-matrix row and the `ac22a`/`ac04_c` user assertions still hold, but it is less pure.

**Wire formats (from public provider documentation, not verified in this session):**

| Provider | Request | Auth / headers | Stream format |
|---|---|---|---|
| OpenAI | `POST {base}/v1/chat/completions` with `{model, messages, stream:true}` | `Authorization: Bearer <key>` | SSE `data: {"choices":[{"delta":{"content":…}}]}`, ends with `data: [DONE]` |
| Anthropic | `POST https://api.anthropic.com/v1/messages` with `{model, max_tokens, system, messages, stream:true}` | `x-api-key`, `anthropic-version: 2023-06-01` | SSE events `message_start`, `content_block_delta` (`delta.type=text_delta`, `delta.text`), `message_delta`, `message_stop`, `ping`, `error` |
| Ollama | `POST http://127.0.0.1:11434/api/chat` with `{model, messages, stream:true}` | none | NDJSON `{"message":{"content":…},"done":false}`, last line `done:true`. `send_streaming` hands out raw chunks, so split on `\n`. |

- **Building the request**: `ResolvedRequest { method:"POST", url, params:[], headers (origin `auto`), disabled_auto_headers:[], body: ResolvedBody::Raw{lang: Json, text}, settings, auth: WireAuth::None }`.
  - Add an explicit `Accept` header (`text/event-stream`, or `application/x-ndjson` for Ollama) so it replaces the SSE automatic one.
  - `Accept-Encoding: identity` is fine.
- **Non-2xx answers**: the error JSON arrives through `chunks`. Read it up to a cap (for example 64 KiB), then map to `ai.*` codes: 401/403 → `ai.key_invalid`, 404 → `ai.model_not_found`, 429 → `ai.rate_limited`, 5xx → `ai.provider_error`. Transport errors keep their `http.*` codes.
- **Timeouts**: `settings.timeout_ms` covers only the head, so the engine needs an idle timer between chunks (`tokio::time::timeout` around `recv`) and an overall cap. Cancellation uses a `CancellationToken`, as in `session.rs`.
- **Streaming to the UI**: an engine event (pattern: `session://<tab>` / `run://<id>`), e.g. `ai://<request_id>` carrying `AiEvent::{Delta, Done(AiResult), Failed(ErrorInfo)}`.

### 2. Network, proxy and TLS reuse
- `network::send_options(engine, &engine.user_settings())` gives proxy (system/env/manual/PAC), CA roots, client-certificate rules and the default certificate.
- Settings: follow `plugins/net.rs::settings` without the container overlay, i.e. `user.defaults.effective()` with `follow_redirects=false` and `client_cert=None`.
- No cookie jar: `send_options` already leaves `cookies: None`.
- Trap: `crates/http/src/proxy.rs` has no loopback bypass. Ollama on `localhost` with a manual or PAC proxy goes through the proxy unless `NO_PROXY` covers it. Whether the system resolver bypasses loopback depends on the OS settings [INFERENCE]. Option: the AI path forces `ProxyRoute::Direct` for loopback hosts.

### 3. Keys, settings, data directory
- **API key**:
  - New `SecretScope::Ai { provider: String }` → `secret_key` arm `sendrook/app/ai/<provider>`.
  - `checked_key` arm returns the key without a row check, like `ClientCert`/`Proxy`.
  - Add arms in `import.rs:585` and `leaks.rs:469` (machine scopes).
  - The UI writes it via `secret_set` (pattern: Settings › Network proxy password), reads it with `secret_reveal` only to show "key set".
  - The engine reads it on the blocking pool at send time and adds the value to the masking `Secrets`.
- **Traps for keys**:
  1. `default_store` is per workspace root. With the OS keychain the key is effectively machine-wide (service `sendrook`, same key name). With the age fallback it lands in each workspace's `.sendrook/secrets.age`.
  2. `secret_set` needs an open session, so the Settings window can only set it while a workspace is open (same as the proxy password today).
  3. `secret_set` bumps `vars_revision`, which invalidates `NetworkCache` (harmless).
  4. Under the CLI's `SENDROOK_SECRET_STORE=none` there is no key.
- **Settings**: `UserSettings.ai: AiSettings` with `#[serde(default, skip_serializing_if = default)]` + `extra`:
  - `enabled: false`, `provider: Option<AiProvider>`, `model: String`, `base_url: Option<String>` (OpenAI-compatible or Ollama host), `include_response_body` (default false), and a body byte cap (for example 32 KiB).
  - Saved through `set_user_settings_checked` (CAS on the settings revision).
  - No key in `settings.json`, ever (AR-80).
- **`SENDROOK_DATA_DIR`**: only the folder of `settings.json` for the CLI (`crates/cli/src/main.rs:536`). The app uses `default_data_dir`. No new data files are needed; if a transcript is kept it should live in memory only (AR-72 spirit).

### 4. Mapping AI output onto existing types (validate before applying)

| Output | Target | Validation already available | Apply via |
|---|---|---|---|
| Request from a description | `Request` (method, url, params, headers, body, auth) | Ask the model for a **cURL command** and run it through `sendrook_import::curl::parse_request` (returns `(Request, Vec<Diagnostic>)` or `import.not_curl`/`syntax`/`missing_url`). Or ask for workspace YAML and `serde_saphyr` it into `Request` (no text API, only `read_request_file(path)`). cURL is the stronger contract. | `Engine::import_curl(id, text)` on a new unsaved draft (no send). AR-131: never auto-send. |
| Assertions from a response | `Vec<Assertion { target: AssertTarget(status/header/response_time/json_path/schema/openapi), op: AssertOp(eq/ne/gt/lt/contains/matches), expected, enabled }>` | serde deserialize with tag `kind`; JSONPath via `serde_json_path::JsonPath::parse`; regex via `regex` with `REGEX_SIZE_LIMIT`; reject `schema`/`openapi` with paths outside the root. **Dry run**: `assertions::evaluate` against the snapshot the rows came from (build `Response` from `ResponseSnapshot`), so the panel shows pass/fail before "Add to Request". | `RequestEdit::Assertions(existing ++ new)` |
| Test script | `Scripts.post_response` (Postman `pm.test`/`pm.expect` subset, see script.md) | **Gap**: `sendrook-script` has no syntax-check API. Add a `check(code)` that compiles in a fresh QuickJS context without running. Trust: an untrusted workspace skips scripts (`script.skipped_untrusted`). | `RequestEdit::Scripts` (append to `post_response`) |
| Explanation of an error | Text only | Nothing to validate; render as plain text or markdown in the panel | — |

Each request kind other than HTTP should be refused by the generators at first (cURL import always yields HTTP).

### 5. "Explain error" inputs and masking before send
- **Preferred source: `ConsoleEntry` via `Engine::console_get(id)`.** It is already redacted: sensitive header and query names, the send's secrets, a 16 KiB body preview, `error: ErrorInfo { code, message, detail }`, warnings as `Diagnostic` codes, `script_logs`.
  - Add the failed `TestResult`s (`reason: Diagnostic`, already scrubbed by `mask_test`).
  - Add the translated message (`errors.ftl`) so the model sees the human text.
- **Avoid as a source**: `ExecutionResult` and `ResponseView.sent` are raw live values. `ResponseSnapshot` has a raw body but carries `secrets`.
- **Payload builder** (engine `ai::payload`, pure enough to unit-test):
  - Request template: `mask_template(&mut request.clone())`.
  - Sent exchange: `redact_exchange(&mut Secrets::of(&snapshot.secrets), &sent, &headers)`.
  - Response body: only when "Include response body" is ticked; cut to the cap; `Secrets::scrub_bytes`, then `mask_json(.., true)`.
  - Test names and errors: `mask_test`.
  - Learn the AI key itself plus every secret value into `Secrets`.
  - Run `leaks::PATTERNS` over the final text as a last net (JWT, AWS key, …) [suggestion].
- **Exact preview (AR-131)**: two-step contract.
  1. `ai_prepare(input) -> AiPreview { preview_id, provider, model, endpoint, payload_text (the exact JSON body as it will be sent, minus the key header shown as `***`), bytes, masked_count }`.
  2. `ai_send(preview_id, cancel)` sends **that stored body byte for byte**. If the preview is gone or stale it fails with `ai.preview_expired`.
  This makes "what you saw = what was sent" testable with a fixture server that captures the body.
- **Logging and console**: AI calls do not go to history. Either skip the console or use `console.unrecorded` like `plugin_send`. `tracing` logs only sizes, status and the error code (AR-72). The key travels in `x-api-key` / `Authorization`, both already in `sensitive::HEADERS`.

### 6. CLI
- UC57 is a GUI feature; nothing to add to the CLI in this phase.
- UC49 (`send/run --format json`, schema `sendrook.send/1`) stays the machine interface for external agents.
- The CLI's AR-03 boundary means any future `sendrook ai …` would just print engine output.
- UC61 (separate scout) may want a `sendrook mcp-serve` stdio entry for Claude Desktop-style clients, while the mockup shows an HTTP server at `127.0.0.1:7731`.

### 7. Dependencies (`deny.toml`, `Cargo.toml`)
- Everything needed is already in `[workspace.dependencies]`: serde_json (preserve_order), tokio, tokio-util, bytes, url, regex, serde_json_path, thiserror.
- No new crate, so no licence or ban impact. Do not pull `reqwest`, `async-openai` or similar: they bring a second HTTP stack and possibly `aws-lc-rs`, which is banned.
- Manifest ownership precedent (M1 D19 / M10): only one task edits `Cargo.toml` / `Cargo.lock` / `layering.rs`.

## UC57 acceptance-criteria estimate: about 17 (range 15–19)
1. Off by default: no provider and no network call until enabled; the panel shows Off.
2. AI settings section (provider, model, endpoint) persisted in `UserSettings.ai`, CAS-saved, with en/vi labels.
3. Key stored only in the secret store (`sendrook/app/ai/<provider>`), never in `settings.json`, logs or the preview; set, clear, and "key set" state.
4. OpenAI-compatible streaming against a fixture SSE server (deltas in order, `[DONE]`).
5. Anthropic Messages streaming against a fixture (event types, `x-api-key` + `anthropic-version`).
6. Ollama `/api/chat` NDJSON streaming on loopback, no key.
7. Proxy, CA and TLS reuse (`send_options`); loopback/`NO_PROXY` behaviour defined.
8. Preview → send contract: the body sent equals the previewed body byte for byte; nothing goes out before the click; stale preview gives an error.
9. Masking: planted secret, auth header, sensitive query, JSON password field and snapshot secret never reach the captured body; masked count shown.
10. Response body opt-in plus byte cap.
11. Generate request from a description → parsed through cURL → a new unsaved draft; never auto-sent (AR-131).
12. Generate assertions from a response → validated (JSONPath, regex, op) → dry-run against that response → "Add to Request" appends.
13. Generate a post-response test script → syntax-checked → appended; untrusted-workspace behaviour stated.
14. Explain an error from a console entry or a failed test, using redacted inputs only.
15. Provider errors mapped to `ai.*` codes (401, 404 model, 429, 5xx, network), with en/vi texts in `errors.ftl`.
16. Cancel, plus idle timeout during the stream.
17. Invalid or unparsable model output → `ai.invalid_output`, raw text shown, nothing applied.
18. (Optional) layering/deny/purity gate for the new crate, plus a no-key-in-logs check.
19. (Optional) UI fidelity against `Assistant.dc.html` (light and dark), including updating `shell.test.ts`.

## Bổ sung bản đồ (additions for the knowledge map)
- **Streaming POST template**: `sendrook_mcp::http::HttpTransport::request` + `Post::run` → `send_streaming` → `header(answer,"content-type")` → `read_answer` loop over `answer.chunks.recv()` feeding `sse::Parser::push`. Any new streaming client (AI) should copy this, not `sendrook_http::send`.
- **Engine-built request recipe** (`plugins/net.rs::plugin_send`): build `ResolvedRequest` by hand → `network::send_options(engine,&user)` → spawn on `engine.handle` → `console.begin` or `console.unrecorded` → `discard` the spilled body. Settings via `plugins::net::settings` (`user.defaults…effective()`, `follow_redirects=false`, `check_cert`).
- **Recipe: new machine-level secret** → `SecretScope` variant (model, specta) → `secret_key` arm `sendrook/app/<kind>/<id>` → `checked_key` machine arm → exhaustive arms in `import.rs` and `leaks.rs` → read with `store.get(&secret_key(..))` on the blocking pool → UI `secret_set`.
- **Recipe: mask a response before it leaves the app** → `resolve_source(&ResponseRef)` → `Secrets::of(&snapshot.secrets)` → `scrub` on headers, `scrub_bytes` on the body (file read on the blocking pool) → `mask_json` for sensitive JSON fields (`examples.rs::example_save`).
- **Trap: raw vs redacted sources.** `ConsoleEntry` and `HistoryEntry` are redacted. `ExecutionResult`, `ResponseView.sent` and `ResponseSnapshot.body` are raw. Never build an outbound payload from the raw ones without `redact_exchange` / `Secrets`.
- **Trap: `send_streaming`** is HTTP/1.1 only, defaults to `Accept: text/event-stream` (override with your own header), and its timeout covers only the head.
- **Trap: no proxy bypass for loopback** in `crates/http/src/proxy.rs`.
- **Trap: `default_store` is per workspace root** (keychain shared machine-wide, age file per workspace); `secret_set` and `secret_reveal` need a session.
- **Trap: `shell.test.ts`** has "has no Assistant button", which pins the absence of the M12 panel.
- **Gap: `sendrook-script` has no compile-only syntax check.** Add one before accepting AI-written scripts.
- **Recipe: new pure crate** → `[workspace.dependencies]` → `layering.rs::allowed()` row + engine's allowed set + `FORBIDDEN_IN_PURE` (tokio) → the crate-not-in-matrix check fails otherwise.