# M12C scout — app (`app/src-tauri`) + UI (`app/ui`) side

Scope: what agent mode in the Assistant panel touches at HEAD in the app's IPC, the MCP asker, the panel and its store, the MCP alert, the mockup and fidelity, and the tests. Engine/`sendrook-ai` internals are ScoutAiCore's.

## 1 Findings

### App IPC (`app/src-tauri/src/commands/ai.rs`)
- Seven commands: `ai_prepare(ask: AiAsk) -> AiPreview` (no IO), `ai_send(preview_id, stream_id)`, `ai_cancel(stream_id) -> bool`, `ai_key_state`, `ai_open_request`, `ai_models`, `ai_test_connection`. All seven are in `capabilities/default.json`; `settings.json` has three. `tests/contract.rs` pins the command list and the signatures (`("ai_send", "null", "{ previewId, streamId }")`).
- `AiStreams(Mutex<HashMap<label, (stream_id, CancellationToken)>>)` keeps one stream per window: `reserve` (`ai.busy`), `end`, `cancel`, `release`. `windows.rs` `release(label)` calls `mcp_asks.release(label)` and then `ai_streams.release(label)` when a window closes.
- `ai_send`: `check_tab(stream_id)` → reserve → `mpsc::channel(AI_EVENTS=64)` → `forward` emits each `AiEvent` as `ai://<stream_id>` **only to the calling window** (`emit_to`) → `AiService::ai_send(&engine, preview_id, events, cancel)` → waits for the forwarder → `end`. An `Err` happens only before anything is on the wire (D16).
- `assistant(window)` returns `AppState.ai: Option<Arc<AiService>>`. `None` gives `ai.disabled`; tests build the app without it.

### AppState wiring (`lib.rs` `app_state`)
- Build order: `AppWorkspaces{registry, idle}` → `AppAsker::new(options.mcp.ask_timeout)` → `mcp_tools: Arc<dyn Tools> = Toolbox::new(workspaces, asks, activity)` → `McpServer::new(Arc::clone(&mcp_tools), …)` → `ai: Some(Arc::new(AiService::new(AiLimits::default())))`. Because `mcp_tools` exists before `ai` is built, `AiService::new(limits, Arc::clone(&mcp_tools))` (or `.with_tools(..)`) is a one-line change. `start_mcp_server` (setup) calls `mcp_asks.attach(app)`.
- The `Toolbox` can be called in process **even while the listener is off** (`mcp_server.enabled=false`). Agent mode therefore does not depend on the MCP server switch.

### Ports (`sendrook_mcp::server` + `crates/mcp-server/src/tools.rs`)
- `Tools::call(name, args: Value, cx: CallCx{client: String, cancel})`. `Toolbox` copies `cx.client` into `PermissionAsk.client` and into every `McpActivity.client`.
- `PermissionAsk{client, workspace: PathBuf, request_name, method, kind, environment, snippet (masked curl), unsaved}`. It carries **no window / origin field**.
- `Decision::{Allow, Deny, Timeout{seconds}, Unavailable, Busy}` map to tool `isError` results with codes `mcp_server.permission_denied|permission_timeout|permission_unavailable|busy`. A caller cancel returns outcome `cancelled`.

### Asker (`app/src-tauri/src/mcp_asks.rs`)
- `AppAsker{ask_timeout (45 s = PERMISSION_TIMEOUT), surface: OnceLock<Box<dyn Surface>>, turn: Semaphore(1), inside ≤ MAX_PENDING_ASKS (8) → Busy, open: Option<Open{id,label,answer}>}`.
- `decide`: target window via `Surface::target(root)` → `windows::ask_target(app, engine_of(root))`. Among booted, open main windows it ranks by **(not showing that workspace's engine, focus recency, label)**. No such window → `Unavailable`. Then it waits for the semaphore (cancel → `Deny`), emits `mcp-server://ask` (`McpAsk`) to that window only, and sends an OS notification (`assistant-mcp-notify-title/-body`, `{client}`, `{request}`) when no app window has focus. It then waits for one of: answer, `ask_timeout` → `Timeout`, or cancel → `Deny`. However it ends, it emits `mcp-server://ask-closed`.
- `answer(label, id, allow)` comes from `mcp_server_answer` and only works from the asked window, else `mcp_server.not_found`. `release(label)` denies.
- **Consequence for M12C:** the Allow box opens in the window that *shows the workspace being sent to*, not necessarily the window whose panel runs the agent (see §3 T1).

### UI store (`app/ui/src/lib/stores/assistant.ts`)
- Module state that survives panel unmount within one window: `assistantOpen`, `explainTarget`, one `exchange: Exchange{ask, preview, phase, streamId, reply, result, error}`. Phases are `preparing → review → streaming → done|failed|cancelled`.
- `review(ask)` calls `ai_prepare`. `send()` registers `listenWindow('ai://<id>')` **before** `ai_send`. `LAST_EVENT_GRACE_MS` 2000 covers a reply that arrives before the last event. `inFlight{invoked, stopped, settled}` and `stop()` retry `ai_cancel` every 50 ms until the engine registers the stream. `cancelReview()` and `resetAssistant()` run at window boot (`App.svelte`).
- **Single exchange only.** A new `review()` overwrites it (D9: old bubbles are not resent).

### Panel (`components/assistant/AssistantPanel.svelte`, 377 lines)
- `FloatPanel` snippets: `header` (title + `assistant-provider` PopUp), body, `footer` (composer: `assistant-question`, `assistant-include-body`, Review / Cancel+Send / Stop), `extra` (`assistant-footer` → `McpServerCard`). The panel is mounted only while `$assistantOpen` (`App.svelte:1198`). Its unmount effect calls `stop()`.
- Body renders: `assistant-bubble-user`, `assistant-bubble-reply` (segments: text `<p>`, code `<pre>`, `ArtifactCard`), warnings, `assistant-error` (`tCode`), and preview `Disclosure` `assistant-preview`. The preview contains `assistant-preview-context` and `assistant-preview-caption` (`data-count`), then the nested `assistant-preview-details` (endpoint / model / headers + `assistant-preview-json-toggle` → `assistant-preview-json` = `body_text`). The summary switches between `assistant-preview-before` and `-after` depending on whether the exchange was sent. Text is rendered only as text nodes (D32, no `{@html}`).

### MCP UI (`stores/mcp-server.ts`, `McpAskAlert.svelte`)
- `mcpAsk` shows one question at a time. `waiting` is a FIFO. `pump()` holds a question while `modalOpen()` is true (polls every 100 ms). `closed()` drops a question unanswered. `answerMcpAsk(allow)` silences `mcp_server.not_found`.
- `McpAskAlert` is mounted by `App.svelte:1250` (`{#key $mcpAsk.id}`), not by the panel, because the panel's backdrop-filter would trap a fixed sheet. It is an `Alert` with title `assistant-mcp-ask-title {client}`, `MethodBadge`, name, `Tag` "Unsaved changes", workspace path, environment, and `mcp-ask-snippet`. Deny is focused and answers Esc. Testids: `mcp-ask-alert|allow|deny|snippet|unsaved`.
- `McpServerCard` sits in the panel footer whatever the provider. Its "Connected: X" line comes from `McpServerStatus.client`, which only the listener sets, so in-process agent calls do not change it. They do appear in `McpActivitySheet` (activity `client`).

### Mockup and fidelity
- `docs/design/sendrook-ui/source/Assistant.dc.html` (and the Dark variant) shows **exactly one single-turn exchange** and nothing multi-turn, tool, step or agent-related:
  - header: "Assistant" plus a PopUp whose options are "Claude · your key", "Local model (Ollama)" and "Off";
  - a user bubble, the reply with an assertions table and Add to Request / Copy;
  - `<details open>` "What was sent to Claude" with the masked context and caption;
  - the composer (textarea, "Include response body", Review and Send);
  - the MCP card ("MCP server 127.0.0.1:7731 · trusted workspaces only" with a switch; "Connected: Claude Desktop — Asks you before it sends any request" with Activity…).

  `DSFoundations` and `Main` have no agent components either. **M12C has no artboard**, so its UI derives from the kit and the existing panel.
- `tools/fidelity/screens.json` `assistant-light/-dark` (fixture `assistant`, root `assistant-artifact`) scores five regions:
  - `assistant header [1037,44,372,40]`
  - `assistant conversation [1037,84,372,220]`
  - `assistant preview [1037,304,372,194]`
  - `assistant composer [1037,618,372,112]`
  - `assistant mcp card [1037,730,372,117]`

  Exemptions are the window behind the panel and "panel body below the preview" (120 px). Masks: native chrome, `[1300,44,109,29]` (D47 vibrancy, top-right of the header), D46 `[1261,700,136,25]` (Review button), and D49 field borders (light only). `app/ui/src/dev/fixture.test.ts` pins AC-29.a: five regions with phases `['D46','D49','native']` / `['D46','native']`, the fixture list (`assistant`, `assistant-checks`, `assistant-off`, `settings-assistant`), AC-30.a responsive screens, and the text of the "assistant shows the artboard exchange" fixture. **Any pixel change in the header, conversation, preview or composer of the `assistant` fixture fails the pair.**

### i18n
- `locales/{en,vi}/assistant.ftl` (92 / 89 lines) hold the prefixes `assistant-*`, `assistant-preview-*`, `assistant-mcp-*` and `assistant-mcp-ask-*`, plus `assistant-mcp-notify-*` used from Rust (`Translator`). Error codes go to `errors.ftl` (`ai.*`, `mcp_server.*`).

### Test conventions
- **App IPC:** `app/src-tauri/tests/run_ipc/{main.rs, support.rs, ai_ipc.rs, mcp_server_ipc.rs}`. `ai_ipc.rs` uses `fx(Stall)`, `FakeProvider` from `sendrook_engine::fixture::ai` (D21), `on_window(w, event) -> Events`, `send_in_background`, and clause-named tests (`ac21_c_stream_reaches_only_the_calling_window`, `ac21_f_closing_the_calling_window_cancels_and_frees_its_slot`).
- **App acceptance:** `tests/acceptance_m5a/{m12a,m12b}/` (feature `acceptance`). `m12b/ipc.rs` has `build(port, wait: Duration, settings)` with a short `ask_timeout`, `main_on(app, label, root, boot)`, `tools()`, `spawn_call(app, tool, args)`, `trust_w`, and answers via `mcp_server_answer`; `m12b/support.rs` has `assert_no_secret`, `until`, `shop`.
- **UI unit:** `components/assistant/{AssistantPanel,ArtifactCard,mcp-server}.test.ts`.
- **UI acceptance:** `app/ui/tests/acceptance/m12a/{helpers,panel,review,stream,artifacts,entry,i18n,settings*}.test.ts`. A clause table sits in the header comment. `helpers.ts` mocks `ai_prepare` and keeps `ai_send` pending until the test emits the ending `ai://<streamId>`; an ordered `ipcLog` proves the listener is registered before the send. Default IPC handlers live in `harness.ts`, `src/test/app-backend.ts` and `src/dev/fixture-data.ts` (D29).

## 2 Proposed shape + options

### 2.1 How the user enters agent mode (fidelity constraint)
- **A (recommended): a header toggle "Agent"** (kit icon toggle, `aria-pressed`, testid `assistant-agent`) in the header spacer, left of the provider PopUp. It is off by default and kept for the panel session (store, not settings). Off = M12A unchanged, byte for byte, so its acceptance stays green. The `assistant` fixture keeps the toggle off; the pair gains one small mask over the toggle box (phase `M12C`, reason "agent toggle has no artboard"), and AC-29.a pins become `['D46','D49','M12C','native']`. Decide its x so it does not overlap the D47 mask `[1300,44,109,29]`. Precedent: D46 / D49 / D39.
- B: a composer check "Use workspace tools". This changes the composer region and risks wrapping next to "Include response body" in vi.
- C: always agentic (tools on every question). It breaks M12A clauses that pin the payload (no `tools` in `body_text`), forces tool support on every model (Ollama models without tools), and weakens AR-131 opt-in.
- **New fixture screens with no artboard:** `assistant-agent` (agent conversation after the demo: list → read → Allow → send → summary) and `assistant-agent-review` (a continuation turn waiting for Send). Both go only into the responsive gate (en + vi, per `.omp/rules/ui-contrast-layout.md` § New screens, like D27), never into the fidelity pairs.

### 2.2 Conversation turns and the per-turn payload gate (AR-131 "only sends when the user clicks")
Every provider request is one **turn** with its own `AiPreview` and its own Send click. The loop:
1. The question goes through `ai_prepare`-like prep. The preview shows context + question + tool *definitions* (in the JSON, under Request details).
2. Send → stream.
3. The model returns `tool_use` blocks. The engine runs the read tools (`list_workspaces`, `list_collections`, `get_request`) **locally inside the same stream**: no network, masked by `Toolbox`.
4. `send_request` goes through `Toolbox` → `AppAsker` → Allow/Deny.
5. The engine stores the tool results in the conversation and ends the stream with a **pending next-turn preview**. The UI shows it (the reused `Disclosure` with summary "What will be sent to Claude", and a context `pre` listing the *new* tool results since the last turn), plus **Send** and **Stop** buttons.
6. Nothing goes to the provider until the user clicks Send. The end is a turn with no tool_use (`Done`), or Stop.

IPC options:
- **I1 (recommended): reuse `ai_send` and `AiStreams` and add stream events.** Add `AiEvent::ToolCall{call_id, tool, summary}`, `ToolResult{call_id, ok, code?, summary}`, and an ending `AwaitingSend{preview: AiPreview}`. Add `AiAsk.conversation_id: Option<String>` (+ `agent: bool`), or a sibling command `ai_agent_prepare(conversation_id, question)`. Add `ai_conversation_clear(conversation_id)`. The continuation is sent with plain `ai_send(next.preview_id, new stream_id)`.
  - One slot per window; Stop cancels the stream token, which is also `CallCx.cancel`. A running tool or an open Allow ends `Deny` + `ask-closed`.
  - Cost: `AiEvent` changes (bindings + `contract.rs` pins) and the M12A UI `onEvent` must ignore new types.
- I2: separate `ai_agent_*` commands and a separate `ai-agent://` event namespace. Cleaner isolation, but it duplicates the AiStreams / grace / stop plumbing.
- **Conversation state lives in `AiService`** (keyed `conversation_id`, owned by window label), not in the UI. The engine builds each turn's body from its own stored, already-masked history. The UI never sends history back, so it can neither forge nor unmask tool results. `release(label)` (window close) must also drop that window's conversations, next to `ai_streams.release`.

### 2.3 Rendering tool steps (UI)
- Store: replace the single `exchange` with `conversation: { id, turns: Turn[], pending: AiPreview | null, phase }`, where `Turn = { question?, reply, result, steps: Step[], preview (as sent) }` and `Step = { call_id, tool, summary, state: running|ok|failed|denied|waiting_allow, code? }`. Keep `exchange`-style phases for the current turn; the off-mode path stays the M12A `exchange`.
- Each step renders as a compact row inside the reply bubble (testid `assistant-agent-step`, `data-tool`, `data-state`):
  - icon per tool, then a one-line, i18n-generated summary from engine fields: "Listed 12 requests in shop", "Read POST Login", "Sent POST Login → 200 OK · 1.2 KB", "Denied by you", "No answer within 45 s";
  - a `Disclosure` "Details" with the masked tool result text the engine returns (the same text the next turn would send).

  Never render raw args unmasked. The engine supplies `summary` / `detail` already masked.
- The final reply uses the existing segment rendering (text / code / `ArtifactCard`).

### 2.4 Allow/Deny for an agent send
- **Recommended: reuse `AppAsker` + `McpAskAlert` unchanged in shape**, as the roadmap wants "the same Allow/Deny box". Changes:
  - (a) A reserved client id for in-process calls (e.g. `sendrook_model::ASSISTANT_CLIENT = "sendrook-assistant"`). `McpAskAlert`, the OS notification and `McpActivitySheet` map it to localized `assistant-agent-client` ("Sendrook Assistant" / "Trợ lý Sendrook"), so the title is not raw English in vi.
  - (b) **Route the ask to the agent's window** (T1). Add `origin: Option<String>` (window label) to `CallCx` (L3 `sendrook-mcp`) and to `PermissionAsk`. `AppAsker::decide` uses `origin` when it is a booted open main window, else falls back to `ask_target`.
    - Alternative without touching L3: a scoped asker per call through a new `Toolbox::call_as(name, args, cx, asker)`. That breaks the "same `Arc<dyn Tools>`" contract, so it is not preferred.
    - Minimal alternative: restrict agent sends to the calling window's workspace (then `ask_target` picks the window showing it, which is usually the focused agent window). This still misroutes when two windows show the same workspace.
- While the alert is open, the step row shows `waiting_allow` ("Waiting for your answer…"). The alert's `modalOpen` queueing still applies.
- Inline Allow/Deny inside the transcript was rejected. It would duplicate the alert (the store would still pop it), and the Alert gives Deny-focus/Esc semantics for free.

### 2.5 Stop, history, i18n
- Stop works during streaming, a running tool, or Allow. It goes through `ai_cancel` (existing retry loop); the engine cancels the tool call (`cancelled`), and the Alert closes through `ask-closed`. Stop while a next-turn preview waits = drop that preview (`cancelReview` equivalent); the conversation stays.
- History scope = **panel session = window lifetime**. It survives panel close/reopen (module store; closing still stops a running stream, like M12A). It is lost on window close and reload (`resetAssistant` + engine drop by label) and on **New Conversation** (header or composer button, `assistant-agent-new`). It is not persisted to disk and not in History.
- Leaving agent mode keeps the conversation until New / window close. Each new question in agent mode is appended as a new turn; the next preview includes the prior turns (masked) and shows them under Request details.
- i18n:
  - `assistant.ftl` en + vi, new prefix `assistant-agent-*`: toggle label / tooltip, `-client`, step summaries per tool and state, `-waiting-allow`, `-new`, `-review-next` ("Send tool results to { $provider }"), limit messages.
  - New `ai.*` codes in `errors.ftl`: e.g. `ai.tools_unsupported`, `ai.agent_step_limit {max}`, `ai.conversation_expired`.
  - The Rust-side notification uses the `assistant-agent-client` name through `Translator`.

## 3 Risks / traps
- **T1 Ask routing:** `ask_target` prefers the window showing the target workspace's engine over the focused one. An agent in window W that sends into workspace B, shown by window V, puts the Allow box in V while W's panel waits, and it times out after 45 s. Needs `origin` (§2.4b) or a scope restriction.
- **T2 Shared queue:** `AppAsker` has one `Semaphore(1)` and `MAX_PENDING_ASKS` 8 shared with external MCP clients. An agent send can queue behind a Claude Desktop ask (and its 45 s timeout), and vice versa. The step must show "Waiting…", and `Busy` must render as a step failure, not a panel error.
- **T3 Fidelity:** any visible agent affordance in the default `assistant` fixture breaks `assistant-light/-dark` and the AC-29.a pins. Add a deliberate mask (phase `M12C`) + update `fixture.test.ts` + `tools/fidelity/README.md` in the same task.
- **T4 Contract pins:** new commands or `AiEvent` variants require updating `tests/contract.rs` (list + signatures), `capabilities/default.json`, `permissions/autogenerated/*.toml`, `bindings.ts` regen, and the default handlers in `harness.ts`, `src/test/app-backend.ts` and `src/dev/fixture-data.ts` (D29 pattern).
- **T5 Event ordering:** `ai_send` resolves after its last event, but the UI may hear the reply first (`LAST_EVENT_GRACE_MS`). A new ending event (`AwaitingSend`) must be treated as terminal in `send()`'s `release` check (`event.type !== 'delta'`). Today any non-delta releases the listener, so mid-stream `tool_call` / `tool_result` events would **unlisten early**. The terminal set must be explicit.
- **T6 Preview expiry:** an `AwaitingSend` preview obeys `preview_ttl_ms` (10 min) and the provider/model snapshot (`target`). Switching the provider PopUp mid-conversation must expire it (`ai.preview_expired`); the UI then offers re-prepare.
- **T7 Window reload:** `page_loading` clears `booted` and the UI runs `resetAssistant()`, but the engine-side conversation for the label survives unless it is dropped on reload as well as on `release`. Otherwise it leaks until window close.
- **T8 Panel unmount:** unmount calls `stop()`. With an Allow open, closing the panel denies the send through cancel; document that as intended.
- **T9 Leak surface:** tool results contain workspace absolute paths (`list_workspaces`, `McpAsk.workspace`) and masked URLs. They are visible in the next-turn preview but leave the machine after Send. `BODY_CAP` 32 KiB per send result keeps turns bounded; also cap the step count per turn (runaway loops).
- **T10 Activity:** every agent tool call lands in `Activity` with client `sendrook-assistant`. `McpActivitySheet` must localize it, and the "Connected:" line must stay unaffected (it is not).

## 4 Rough AC list (testable)
1. Panel ready, Agent off → Review and Send → `ai_prepare` body has no `tools` key; M12A acceptance `m12a/*` unchanged and green.
2. Toggle `assistant-agent` on → Review → preview `assistant-preview-json` contains the 4 tool names `list_workspaces`, `list_collections`, `get_request`, `send_request`; nothing is sent before `assistant-send` (`ipcLog` has no `ai_send`).
3. Fake provider replies `tool_use list_collections{workspace:W}` → stream emits `tool_call` then `tool_result{ok}` → step row `assistant-agent-step[data-tool=list_collections][data-state=ok]` → stream ends `awaiting_send` with a preview whose context includes "Login" → the provider got exactly 1 request (FakeProvider log length 1) until the user clicks Send.
4. Click Send → provider request #2 body contains the tool_result text shown in the preview byte for byte (`body_text` equality).
5. `tool_use send_request{Login}` → `mcp-server://ask` reaches the **calling** window even when a second main window shows W and was focused later (with origin routing); the alert title is "Sendrook Assistant wants to send a request" (vi: localized); Allow → step `ok` with "→ 200"; the next preview shows the masked response (`assert_no_secret`: no token value from the env).
6. Deny → step `denied`, tool result `isError mcp_server.permission_denied` in the next preview; the HTTP fixture server received 0 requests.
7. No answer within `ask_timeout` (test 200 ms) → step `failed`, `data-code=mcp_server.permission_timeout`, alert closed.
8. Stop while the Allow alert is open → `ai_cancel` true → `mcp-server://ask-closed` emitted, alert gone, step `cancelled`, HTTP server 0 requests, slot free (next `ai_send` not `ai.busy`).
9. Untrusted workspace W → `list_collections{W}` result `mcp_server.not_found` / `workspace.trust_required`; no read of W's files.
10. Close panel, reopen → previous turns and steps still shown; window close → `ai_send` with the old conversation's preview → `ai.preview_expired`; engine holds 0 conversations for the label.
11. New Conversation → transcript empty; next preview context has no earlier turn text.
12. Provider switch while `awaiting_send` → Send → `ai.preview_expired` shown in `assistant-error`; nothing sent.
13. Step limit: provider returning tool_use forever → after N steps the stream ends `failed ai.agent_step_limit {max:N}`.
14. Fidelity: `assistant-light/-dark` pass with mask phase `M12C` over the toggle box only; responsive gate renders `assistant-agent` and `assistant-agent-review` en + vi without overflow.
15. i18n: every `assistant-agent-*` key exists in en and vi (`m12a/i18n.test.ts` pattern); new `ai.*` codes are in `ERROR_CODES` + `errors.ftl` en/vi.

## Bổ sung bản đồ
- **Entry points:**
  - `app/src-tauri/src/commands/ai.rs` (`ai_send`, `AiStreams`, `forward`)
  - `app/src-tauri/src/lib.rs` `app_state` (build order: `mcp_tools` before `ai`)
  - `app/src-tauri/src/mcp_asks.rs` (`AppAsker::decide`, `AppSurface::{target,show,close}`)
  - `app/src-tauri/src/windows.rs` (`ask_target`, `release` at line ~1151)
  - `app/ui/src/lib/stores/assistant.ts` (`review`, `send`, `onEvent`, `stop`)
  - `components/assistant/AssistantPanel.svelte`
  - `stores/mcp-server.ts` (`asked`, `pump`, `closed`)
  - `McpAskAlert.svelte`
  - `App.svelte` (mounts the panel at :1198, the alert at :1250, `resetAssistant` at :102)
  - `src/dev/screens/assistant.ts` (`assistantAnswered`)
  - `tools/fidelity/screens.json` + `src/dev/fixture.test.ts` (AC-29.a pins)
- **To give the assistant the MCP tools:** `lib.rs` `app_state` passes `Arc::clone(&mcp_tools)` into `AiService::new` → `sendrook-ai` `Cargo.toml` adds `sendrook-mcp` → update `allowed()` in `crates/engine/tests/layering.rs` + the `ARCHITECTURE.md` crate table + `.omp/rules/rust-feature-crates.md` exception, all in the same commit.
- **To add a stream event:** `AiEvent` variant (model) → `bindings.ts` regen → `assistant.ts` `onEvent` + an explicit terminal-event set in `send()` → app `forward` unchanged → `ai_ipc.rs` test.
- **To route an Allow to the asking window:** `CallCx.origin` (`sendrook-mcp` server) → `PermissionAsk.origin` (`tools/send.rs`) → `AppAsker::decide` / `Surface::target(root, origin)` → `m12b/ipc.rs` routing test.
- **To add a panel affordance without breaking fidelity:** add it → measure its box on the fixture DOM → mask phase `M12C` in both `assistant-*` pairs → update the AC-29.a phase pins + `tools/fidelity/README.md` §assistant.
- **Traps:**
  - a non-delta event releases the `ai://` listener today;
  - `ask_target` ranks "shows the workspace" above focus;
  - `McpAskAlert` must be mounted by `App` (backdrop-filter);
  - an in-process `Toolbox` works with the server off;
  - `McpServerStatus.client` is listener-only;
  - fixture `assistant` = the artboard, so do not put agent state into it.
