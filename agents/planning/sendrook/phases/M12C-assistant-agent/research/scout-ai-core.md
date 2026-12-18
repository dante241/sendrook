# M12C scout — ai core (crates/ai) + agent loop

Scope: `crates/ai` at HEAD, the `Tools` port (M12B), the provider tool-use wire formats. No build/test run; code read only.

## 1 Findings

**AiService** (`crates/ai/src/lib.rs`)
- `AiService { limits: AiLimits, previews: Mutex<VecDeque<StoredPreview>> }`, built once by the root: `AiService::new(AiLimits::default())` (`app/src-tauri/src/lib.rs:626`, `AppState.ai: Option<Arc<AiService>>`). 9 call sites of `AiService::new` (app, `crates/ai/src/tests.rs`, `engine/tests/{runner/ai_*,acceptance_m5a/m12a/support.rs,layering/moved/ai.rs}`). The last one pins the signature at compile time.
- `AiLimits { head_ms 60 s, total_ms 10 min, reply_bytes 256 KiB, preview_ttl_ms 10 min }`; the idle timeout comes from `AiSettings.stream_idle_timeout_sec`. Constants: `AI_BODY_LIMIT` 32 KiB, `AI_PREVIEWS_MAX` 16 per engine, `AI_MAX_TOKENS` 4096, `AI_NDJSON_LINE_LIMIT` 1 MiB, `ANTHROPIC_VERSION` "2023-06-01".
- `StoredPreview { preview: AiPreview, owner: WeakEngine, snapshot_id, settings: AiSettings, at }`. `take_preview` removes the preview (one use only) and returns `ai.preview_expired` in four cases: another engine (`owner.is(engine)`), past the TTL, `target(settings)` changed, or evicted. `target()` = (provider, models[0] trimmed, base_url, gateway auth_scheme, custom_headers). This is how M12A ties a preview to its engine/window (the M12R fix).
- `ai_prepare(engine, AiAsk)` does no network IO. Checks run in this order: `ai.disabled` → `ai.model_missing` → `ai.question_empty` → `check_endpoint` (`ai.endpoint_missing|invalid|insecure`, `ai.header_invalid`). Then `context::build` (masked, `leaks::mask_text` last) → `wire::body(p, model, prompt::system(locale), prompt::user(ctx, q), AI_MAX_TOKENS)` → `sent_headers(ai_request(..))` with the key shown as `MASK` → `AiPreview { preview_id, provider, model, endpoint, headers, context_text, body_text, masked_count, bytes }`.
- `ai_send(engine, preview_id, events: mpsc::Sender<AiEvent>, cancel)`: takes the preview, reads the real key (`ai_api_key`, workspace store; `ai.key_missing`, `engine.no_workspace`), sets headers, builds `ai_request` (no redirects, TLS always verified, no decompression) and the transport `ai_transport` (user network settings, no cookie jar, loopback goes `Direct`), then runs `Reply::read`. Errors before anything is on the wire are `Err` with no event. After that, exactly one ending `AiEvent::{Done{result}, Failed{error}, Cancelled{text}}` follows the `Delta`s. On `Done`, `artifacts::finish` dry-runs assertions against `snapshot_id`. `tracing::info!("assistant send")` logs provider/status/bytes/ms/code only.
- `Reply::read`: `send_streaming` under a total deadline. A non-2xx status reads the body up to `AI_ERROR_BODY_LIMIT`, then `wire::status_error`. 2xx goes into `Decoder` (`Sse(provider, SseParser)` | `Ndjson(NdjsonSplitter)`), then `take(AiChunk)`: deltas are capped at `reply_bytes` (`ai.reply_truncated` warning), `Done`, `ProviderError`. `next()` selects over cancel / total / idle / chunk. `stop()` maps to `Cancelled{text}`, `ai.timeout{phase: head|idle|total}` or `ai.unreachable{endpoint, cause}`.

**wire** (`crates/ai/src/wire.rs`, pure)
- `AiChunk { Delta(String), Done, ProviderError{message} }`. There are no tool chunks yet.
- `body()` builds compact ordered JSON. `is_messages(p)` = Gateway|Anthropic: `{model, max_tokens, system?, messages:[user], stream:true}`. OpenAI/Ollama: `{model, messages:[system?, user], stream:true, max_tokens|options.num_predict only if ≠4096}`. User `content` is a plain string.
- `headers()` emits, in wire order: content-type, accept (`text/event-stream` or `application/x-ndjson`), anthropic-version (Messages kinds), the key (gateway bearer|x-api-key, openai Bearer, anthropic x-api-key, ollama none), then the gateway `custom_headers`.
- `decode_sse(p, event, data)`: Messages → `message_stop` gives Done and `content_block_delta /delta/text` gives Delta. Every other event (content_block_start, `input_json_delta`, message_delta…) is **silently dropped**. OpenAI → `[DONE]` gives Done, otherwise `/choices/0/delta/content`. `delta.tool_calls` and `finish_reason` are ignored. `decode_ndjson` → `done:true` gives Done, otherwise `/message/content`. `message.tool_calls` is ignored. `error` anywhere becomes ProviderError.
- `status_error`: 401/403 → `ai.key_invalid`, 404 → `ai.model_not_found{model}`, 429 → `ai.rate_limited{retry_after}`, anything else → `ai.provider_error{status, message ≤512 chars, key masked}`.

**prompt / context**
- `prompt::SYSTEM` is fixed English: the 3 fences, ≤5 blocks, ending with **"Never ask the user to send a request; they decide what to run."** That line contradicts agent mode. `prompt::user(ctx, q)` = `"{ctx}\n\nQuestion: {q}"`.
- `context::build(engine, &AiAsk)` builds the `Request:` section (`request_masked`) and `Response:`/`Body:` (≤32 KiB, masked), plus failed tests and `Error:` when `include_error`. Finally `mask_text`, and `masked_count` = number of `***`. The question itself is not masked: the user typed it and the preview shows it.

**Error codes `ai.*`** (`EngineError` variants, `ERROR_CODES` + `locales/*/errors.ftl`): disabled, key_missing, model_missing, question_empty, endpoint_missing/invalid/insecure, header_invalid, timeout_invalid, key_invalid, model_not_found, rate_limited, provider_error, unreachable, timeout, preview_expired, busy (app `AiStreams`); warnings invalid_output, reply_truncated, models_unavailable.

**Tests layout**: pure tests in `crates/ai/src/wire/tests.rs` (named `acNN_x_*`, body key order, headers, SSE/NDJSON decode), `crates/ai/src/output/tests.rs`, and `crates/ai/src/tests.rs` (decoder + preview owner). Integration tests go through `crates/engine/tests/runner/ai_{send,context,keys,models,artifacts,support}.rs` and acceptance `crates/engine/tests/acceptance_m5a/m12a/*`. The fake provider is `sendrook_test_support::ai::{FakeProvider, FakeScript{format, deltas, status, error_mid_stream, stall, …}, Captured}`. **Every request gets the same `deltas`**: there is no per-request script and no tool-call emission.

**MCP port** (`crates/mcp/src/server.rs`)
- `trait Tools { fn list(&self) -> Vec<ToolDef>; fn call(&self, name, args: Value, cx: CallCx) -> BoxFuture<Result<ToolResult, CallError>> }`.
  - `ToolDef { name, title, description, input_schema, output_schema, annotations }`, `ToolResult { structured: Value, is_error }`, `CallError { UnknownTool, InvalidParams }`, `CallCx { client: String, cancel: CancellationToken }`.
  - The token is the same type as `sendrook_engine::CancellationToken` (`engine/src/lib.rs:90` re-exports tokio_util).
- `Toolbox` (`crates/mcp-server/src/tools.rs`):
  - Input schemas are closed objects with string properties (`additionalProperties:false`, no `$ref`; only the output schemas use `$defs`). Tool names are snake_case, so they fit Anthropic's `^[a-zA-Z0-9_-]{1,64}$`.
  - `check_args` turns a non-object or a non-string value into an **`is_error` result** `mcp_server.invalid_arguments`, not a `CallError`.
  - A cancelled call → `Err(CallError::InvalidParams("cancelled"))`.
  - Every call is recorded in the `Activity` ring (`McpActivity { client: cx.client, tool, workspace, request, outcome, code, status, elapsed_ms }`, 100 entries, shared `Arc` with `McpServer`). In-app calls therefore show in the MCP card's Activity sheet. `McpServerStatus.client` is not touched: only the listener sets it.
  - `send_request` → `PermissionAsk { client: cx.client, … snippet masked }` → `AppAsker` (`app/src-tauri/src/mcp_asks.rs`). The asker asks **one question at a time** (`Decision::Busy` → `mcp_server.busy`), targets the focused main window that shows workspace W (`windows::ask_target`, not necessarily the panel's window), and times out after 45 s. Cancelling `cx.cancel` drops the ask.
  - Results: `send_json_masked(.., BODY_CAP 32 KiB)`. `engine_of` checks that the root is in `trusted()` and then runs `trusted_gate` (AR-82/132).
- M12B D35 / AC-24.l: `AppState.mcp_tools` can be called in-process while the server is **off**.

**Layering**
- `allowed()["sendrook-ai"]` = {engine, model, http, import, script} (`crates/engine/tests/layering.rs` ~l.229). The ARCHITECTURE.md crate table row is `| sendrook-ai | L5 | sendrook-engine, sendrook-model, sendrook-http, sendrook-import, sendrook-script |`.
- `.omp/rules/rust-feature-crates.md` already says "`mcp-server` (and `ai` from M12C) may also depend on the L3 `mcp` crate".
- AR-01 says "mcp-server (MCP server cục bộ; được phụ thuộc thêm `mcp` ở L3)", so it needs "và `ai` (M12C)".
- `m12b.rs::ac33_b` asserts that ai ↛ mcp-server (directly and in the closure). That still holds.
- ai already reaches `sendrook-mcp` transitively through engine, so the edge costs no extra compile time.

## 2 Proposed shape + options

**Layering**: add `sendrook-mcp.workspace = true` to `crates/ai/Cargo.toml`, add `"sendrook-mcp"` to `allowed()["sendrook-ai"]`, update the ARCHITECTURE table row and the AR-01 wording in the same commit, and add a new `layering/m12c.rs` (ai→mcp present; ai ↛ mcp-server; the `mcp` row is unchanged).

**Wiring**:
- `AiService::with_tools(self, Arc<dyn Tools>) -> Self`. The builder keeps the 8 other `new()` callers unchanged. Field: `tools: Option<Arc<dyn Tools>>`.
- The app builds `AiService::new(..).with_tools(Arc::clone(&mcp_tools))`. Only the root wires adapters (AR-06), and the port is in L3, where ai needs it.
- Without tools: agent mode refuses with `ai.tools_unavailable`.

**Module layout** (crate `ai`):
- `agent.rs`: conversation store + loop.
- `wire.rs`: extended. `wire/agent.rs` is a possible split if wire.rs grows past ~450 lines.
- `prompt.rs`: adds `AGENT_SYSTEM`.

**Conversation state**:
- Option C1 (recommended): stored in `AiService`, in memory, never on disk.
  - `conversations: Mutex<Vec<Conversation>>`, `Conversation { id, owner: WeakEngine, provider_at_start, turns: Vec<Turn>, revision: u64, rounds_in_question: u8, last_used: Instant }`.
  - Caps: `AI_CONVERSATIONS_MAX` 4 per engine (the oldest is evicted). Idle TTL equals `preview_ttl_ms` or 1 h. `ai_conversation_end(id)` runs on New chat / panel close.
  - The window close path (`AiStreams::release`) should also drop that engine's conversations.
  - The panel session is the conversation id held by `assistant.ts`.
- Option C2: the UI sends the history each turn (stateless backend). Rejected: the UI could forge `tool_result` content or inject unmasked text, and the backend could no longer guarantee that what goes out equals masked real tool output (AR-131).
- `Turn` is provider-neutral, so wire rendering is a pure function:
  - `User { text }`, where text = `prompt::user(ctx, q)` (masked context as in M12A).
  - `Assistant { text, calls: Vec<Call { id, name, args: Value }> }`.
  - `ToolResults(Vec<{ call_id, name, content: String, is_error }>)`.
  - Ollama has no ids: synthesize `call_<n>` internally and render `tool_name`.
  - A provider change mid-conversation: `target` changes → the preview expires. Keep the neutral store so re-rendering for the new kind works. Option: refuse the switch with `ai.preview_expired` until New chat (simpler).
- **Masking happens on insertion**, so a re-send never re-masks and the preview equals the bytes sent:
  - User turn: context through `context::build` (already masked). The question is verbatim.
  - Tool results: `serde_json::to_string(&structured)` → `leaks::mask_text` (Toolbox output is already masked; this matches M12A's "mask_text last" rule) → cut at `AI_TOOL_RESULT_LIMIT` 32 KiB + `[truncated]`.
  - Assistant text/args come from the provider and are echoed verbatim.
- Size cap: refuse instead of trimming. Prepare checks the built `body_text.len() ≤ AI_CONVERSATION_BYTES` (512 KiB) and returns `ai.conversation_too_long{limit}`; the UI offers New chat. Trimming would break tool_use/tool_result pairs.

**Tool schema mapping** (`wire::tools(p, &[ToolDef]) -> Value`, in `Tools::list()` order for stable bytes; title/output_schema/annotations dropped):
- Anthropic/gateway:
  - Definition: `"tools":[{"name","description","input_schema"}]`.
  - Assistant echo: `{"role":"assistant","content":[{"type":"text","text"}?,{"type":"tool_use","id","name","input":{…}}]}`.
  - Results: `{"role":"user","content":[{"type":"tool_result","tool_use_id","content":"…","is_error":true?}, then {"type":"text"} for a new question]}`.
  - Stream: `content_block_start{content_block:{type:"tool_use",id,name}}`, then `content_block_delta{delta:{type:"input_json_delta",partial_json}}`, parse at `content_block_stop`; `message_delta.delta.stop_reason:"tool_use"`. Source: https://platform.claude.com/docs/en/build-with-claude/streaming (§ input JSON delta, full tool-use stream example); body fields: https://platform.claude.com/docs/en/api/http/messages/create.
- OpenAI-compatible:
  - Definition: `"tools":[{"type":"function","function":{"name","description","parameters"}}]` (Chat Completions is non-strict by default).
  - Assistant echo: `{"role":"assistant","content":<text|null>,"tool_calls":[{"id","type":"function","function":{"name","arguments":"<json string>"}}]}`.
  - Results: `{"role":"tool","tool_call_id","content":"…"}` (no is_error flag; the JSON already carries `code`).
  - Stream: `choices[0].delta.tool_calls[{index, id?, type?, function{name?, arguments}}]`. The `arguments` string arrives in parts keyed by `index`, ending with `finish_reason:"tool_calls"` then `[DONE]`. Sources: https://developers.openai.com/api/reference/resources/chat/subresources/completions/streaming-events, https://developers.openai.com/api/docs/guides/function-calling.
  - Support on "compatible" servers varies (vLLM needs auto-tool-choice; some proxies drop `tools`). Ollama returns 400 for a model without tool support. No capability probe: the failure surfaces as `ai.provider_error{status,message}`. Option: a Test connection variant with a dummy tool (defer).
- Ollama `/api/chat`:
  - Definition: `"tools":[{"type":"function","function":{"name","description","parameters"}}]`.
  - Assistant echo: `{"role":"assistant","content","tool_calls":[{"type":"function","function":{"index","name","arguments":{…object}}}]}`.
  - Results: `{"role":"tool","tool_name","content"}`.
  - Stream: complete `message.tool_calls` objects (the arguments are an **object**, not a string) may arrive across NDJSON chunks; gather them until `done:true`. Sources: https://docs.ollama.com/capabilities/tool-calling (§ single tool result, § Tool calling with streaming), https://docs.ollama.com/api/chat, ToolCall in https://docs.ollama.com/openapi.yaml.
- `gateway` uses the Anthropic wire, so tools work if the gateway forwards `tools` (ai-gateway/9router does; [INFERENCE] for arbitrary gateways).

**Stream decode**:
- Add chunks `AiChunk::ToolStart{index, id, name}` and `ToolArgs{index, part}`. Ollama emits Start + Args(full JSON) together.
- `Reply` keeps `calls: BTreeMap<index, (id, name, String)>` with a per-call args cap (`AI_TOOL_ARGS_LIMIT` 64 KiB → `ai.provider_error`).
- Args JSON that fails to parse is passed to Toolbox as `Value::String(raw)` → an `is_error` `mcp_server.invalid_arguments` result. No new code, and Activity records it.
- `Done` stays the ending. The kind of end is derived from whether `calls` is non-empty, so no stop_reason parsing is needed.

**Loop** (per user question):
1. `ai_prepare(AiAsk{ +conversation_id: Option<String>, +agent: bool })` → preview of round 1. `None` starts a new conversation, which with `agent:false` is the M12A behaviour, i.e. single-turn = a conversation of one.
2. `ai_send` streams. If the reply has no calls: append the Assistant turn, revision++, `Done{result}`. If it has calls: append the Assistant turn, then execute the calls **in order** inside the same stream (holding the `AiStreams` slot) through `tools.call(name, args, CallCx{client: AI_CLIENT ("Sendrook Assistant"), cancel: cancel.child_token()})`. Emit `AiEvent::ToolCall{call_id,name,args}` / `ToolResult{call_id, is_error, code?, status?}`, append ToolResults, auto-prepare the continuation preview, and end with `Done{result, next: Some(AiPreview)}`.
3. The user presses Continue → `ai_send(next.preview_id)`. A retry after a failure uses `ai_continue(conversation_id)` → a fresh preview of the same state.

Limits:
- Rounds: `AI_AGENT_ROUNDS_MAX` 8 per question → `ai.agent_round_limit{max}`.
- Calls per round: `AI_TOOL_CALLS_MAX` 4. Extra calls still get an `is_error` result "too many tool calls", because Anthropic requires a `tool_result` for every `tool_use`.

**Per-round preview/Allow (AR-131)**: "exactly what is sent" = the stored `body_text` (the full history re-sent), as in M12A. `AiPreview` adds `conversation_id`, `round`, `appended_text` (the new part: the question+context, or the tool results).
- Option P1 (recommended): every provider call needs a click. Round 1 = Review and Send; continuations = a compact "Continue" card showing `appended_text` with the full JSON under a Disclosure (M12A D48 pattern). The demo needs 3 Continue clicks + 1 Allow. Strict AR-131.
- Option P2: P1 plus a per-conversation "Continue automatically" opt-in (off by default, reset on New chat). Bytes are still recorded in the transcript but shown after sending. This breaks "hiện trước", so it needs explicit user sign-off as an AR-131 interpretation.
- Option P3: merge the Allow for a `send_request` with the continuation. Impossible: the result bytes are unknown until the send runs.

Recommendation: P1 now, P2 as NEEDS-CONFIRM.

Read-only tools (list_workspaces/list_collections/get_request) run without a prompt: there is no egress, external MCP clients run them the same way, and their output still passes the next round's preview. `send_request` always goes through the Toolbox Allow (AR-132).

**Cancellation**: the stream token cancels the provider read (`Cancelled{text}`), a pending Allow (Toolbox → cancelled) and an in-flight send.
- Cancel mid-reply: drop the partial Assistant turn and leave the conversation unchanged.
- Cancel during the tool phase: append the remaining results as `is_error` "cancelled by the user" so the history stays valid for the next question.

**Prompt**: `prompt::agent_system(locale, workspace_root?)` keeps the fences, drops "Never ask the user to send a request", and states:
- tools exist;
- `send_request` only when the user asks to try/run;
- every send is approved in Sendrook;
- the current workspace root (`engine.session_workspace()`) is the default `workspace` arg.

**Model/IPC**:
- `AiAsk += conversation_id, agent`; `AiPreview += conversation_id, round, appended_text`; `AiResult += next: Option<AiPreview>`; `AiEvent += ToolCall, ToolResult` (non-ending).
- New commands `ai_continue(conversation_id)` and `ai_conversation_end(conversation_id)`. `bindings.ts` and the permissions toml are regenerated.

## 3 Risks/traps
- The fixed SYSTEM line "Never ask the user to send a request" contradicts agent mode: use a separate agent prompt, not an edit of the M12A text (`ac19_b` pins it).
- Current decoders **drop** `tool_use`/`input_json_delta`, `delta.tool_calls` and `message.tool_calls` silently: without the new chunks a tool reply looks like an empty `Done`.
- Anthropic:
  - every `tool_use` id needs a `tool_result` in the very next user message, with the tool_result blocks first;
  - empty text blocks are rejected, so omit `{"type":"text","text":""}`;
  - a no-arg tool streams `partial_json:""`, which must become `{}`.
- OpenAI: `arguments` is a JSON **string** and must be echoed as a string; tool messages must directly follow the assistant `tool_calls`; `content:null` vs `""` with tool_calls varies across compatible servers ([INFERENCE]: send `null` per spec and test against the fake).
- Ollama: arguments are an **object**, there are no call ids (match by `tool_name`), and models without tool support give HTTP 400 → `ai.provider_error`.
- `AppAsker` asks one question at a time: an external MCP client's open ask makes the assistant's send return `mcp_server.busy` (`is_error` result, so the model sees it). The ask may appear in a different main window than the panel's (multi-window, `ask_target`).
- The Toolbox tool phase is not under `Reply` timeouts: the Allow wait is 45 s (asker) and the send uses request settings. Don't wrap it in idle/total timers, or a slow human would be counted as a provider timeout.
- `CallError::InvalidParams("cancelled")` is the only cancel signal: map it to `Cancelled`, not an error.
- `list_workspaces` exposes **all** trusted workspaces, not only the window's (same as external MCP). Scope it by prompt hint only, or filter in the agent (deviates from Toolbox).
- A preview bound to a conversation must also check `revision` (a stale continuation after another round = `ai.preview_expired`); otherwise a send could carry history the user didn't see.
- The history grows each round: `body_text` re-sends everything. Count `bytes` per round; `reply_bytes` caps only the text, so args need their own cap.
- Calls to `AiService::new` in 8 test files plus the `layering/moved/ai.rs` compile pin: prefer `with_tools`, not a new `new` parameter.
- `FakeProvider` answers identical deltas to every request: M12C tests need a per-request script queue that can emit tool calls in each of the 3 wire formats.
- Activity rows from the assistant show client "Sendrook Assistant" in the MCP Activity sheet even with the server off. That is intended, but the UI copy of the MCP card ("No client connected") stays true because `status().client` is unaffected.

## 4 Rough AC list
- AC-a layering: `allowed()["sendrook-ai"]` ⊇ {sendrook-mcp}, ∌ sendrook-mcp-server; the ARCHITECTURE table row equals `allowed()`; `cargo metadata` normal deps of sendrook-ai contain sendrook-mcp.
- AC-b schema map: given `Toolbox` defs, `wire::tools(Anthropic)` = 4 × `{name, description, input_schema}` in list order; OpenAI/Ollama = 4 × `{type:"function", function:{name, description, parameters}}`; no `title`/`output_schema`/`annotations` keys.
- AC-c Anthropic decode: SSE `content_block_start{tool_use, id:"toolu_1", name:"get_request"}` + deltas `{"work`, `space":"/w"}` + `message_stop` → one call `{id:"toolu_1", name:"get_request", args:{"workspace":"/w"}}`; `partial_json:""` only → args `{}`.
- AC-d OpenAI decode: chunks with `tool_calls[{index:0,id:"c1",function:{name:"list_collections",arguments:""}}]`, then `arguments:"{\"workspace\""`, `":\"/w\"}"`, `finish_reason:"tool_calls"`, `[DONE]` → call `{c1, list_collections, {"workspace":"/w"}}`; two indexes → two calls in index order.
- AC-e Ollama decode: line `{"message":{"tool_calls":[{"function":{"name":"list_workspaces","arguments":{}}}]},"done":false}` then `{"done":true}` → one call, synthesized id; history renders `{"role":"tool","tool_name":"list_workspaces",…}`.
- AC-f round body: conversation [User q, Assistant{calls:[c1]}, ToolResults[c1]] renders per kind exactly as in §2 (Anthropic `tool_result` first in a user message; OpenAI `role:"tool", tool_call_id:"c1"`; Ollama `tool_name`); key order is pinned.
- AC-g exact bytes: in the demo against FakeProvider (scripted 4 replies: list_collections → get_request → send_request → text), each `Captured.body` == the `body_text` of the preview whose Send/Continue the test pressed; there are 0 provider requests before each click, so the request count equals the number of clicks.
- AC-h masking: a request header `X-Api-Key: s3cret`, a `{{token}}` secret value `tok-9` and a response body containing `Bearer abc.def.ghi` never appear in any `Captured.body` or preview `body_text`; `***` does.
- AC-i Allow: `send_request` → exactly 1 `PermissionAsk{client:"Sendrook Assistant", request_name:"Login"}`; `EchoServer.hits()==0` until Allow; Deny → the next preview's `appended_text` contains `mcp_server.permission_denied` and hits stays 0.
- AC-j trust: a tool call for an untrusted root → an `is_error` result (Toolbox code), the server is not hit, and the agent continues to a preview.
- AC-k Activity: after the demo, Activity has 3 rows with `client "Sendrook Assistant"`, tools in order, and the send row `outcome ok, status Some(200)`; `mcp_server_status.client` is unchanged, including with the server off.
- AC-l limits: a provider that always returns a tool call → after 8 rounds `ai.agent_round_limit{max:"8"}`; 5 calls in one reply → 4 executed + 1 `is_error` result; a body over 512 KiB → `ai.conversation_too_long`, nothing sent.
- AC-m cancel: cancel during a pending Allow → `Cancelled`, the ask closes, server hits 0, the conversation gets an `is_error` "cancelled" result; the next question's body is valid (the Anthropic fake validates pairing).
- AC-n binding: a continuation preview from window A sent from window B → `ai.preview_expired`; a preview prepared at revision r and sent after another round → `ai.preview_expired`; `ai_conversation_end` then `ai_continue(id)` → the conversation code (`ai.preview_expired` or a new `ai.conversation_missing`).
- AC-o single-turn regression: `AiAsk{conversation_id:None, agent:false}` → body identical to M12A (all `wire/tests.rs` ac05–ac07 unchanged), no `tools` key.
- AC-p no tools wired: `AiService::new(..)` without `with_tools` + `agent:true` → `ai.tools_unavailable`, nothing stored.

## Bổ sung bản đồ
- **Entry points**:
  - `AiService::{ai_prepare, ai_send, take_preview}` (`crates/ai/src/lib.rs`), `Reply::{read,take,next,stop}`, `Decoder::{new,push,finish}`;
  - `wire::{body, headers, decode_sse, decode_ndjson, status_error}`; `prompt::{system,user}`; `context::build`;
  - app `commands/ai.rs::{ai_prepare, ai_send, ai_cancel, AiStreams}`;
  - `Tools`/`CallCx`/`ToolDef` (`crates/mcp/src/server.rs`), `Toolbox::call` (`crates/mcp-server/src/tools.rs`), `AppAsker` (`app/src-tauri/src/mcp_asks.rs`);
  - fake provider `crates/test-support/src/ai.rs`.
- **Add a tool-use wire for a kind**: `wire::tools` + the Turn → messages renderer → a new `AiChunk` arm in `decode_*` → call accumulation in `Reply::take` → tests in `wire/tests.rs` → a FakeScript format emitter.
- **Change what a round sends**: `agent.rs` Turn insertion (mask here) → the renderer → `AiPreview.appended_text` (shown to the user) → `target`/revision check in `take_preview`.
- **Expose a new MCP tool to the assistant**: nothing in ai; `Toolbox::defs()` → it appears via `Tools::list()` (closed string schemas keep all three wires valid).
- **New `ai.*` code**: `EngineError` variant + `code()`/`args()` → `ERROR_CODES` → `errors.ftl` en+vi (rust-feature-crates: no crate-local error enum).
- **Traps**:
  - decoders drop unknown events silently;
  - previews are single-use and engine-bound, so conversations must be too (WeakEngine);
  - `ai_send` must transmit the stored bytes, never a rebuild;
  - the asker asks one question at a time and targets a window by workspace;
  - FakeProvider has no per-request script yet.
