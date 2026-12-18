# M12C ship — lens: convention

Range `5647ddbf..HEAD` (base `6a46ba87`), HEAD `5638e3f4`. Read-only review; no build run (every claim below is from the diff and the files at HEAD; contrast ratios computed from `tokens.css` values with the WCAG formula).

## Verdict

**Not ready to ship as is: 1 P1 (CHANGELOG), 2 P2 (contrast of the disabled Agent chip; stale knowledge docs + ARCHITECTURE port table), 4 P3.** Layering, test layout, i18n and the composition-root rules hold.

## Findings

| Sev | file:line | what | why (clause/rule) | fix |
|---|---|---|---|---|
| P1 | `CHANGELOG.md:19`, `:21` (Unreleased › Added) | No entry for Agent mode. The assistant bullet still says "Mỗi lần hỏi là một lượt riêng, không gửi lại lượt trước." and the MCP bullet "**Mỗi lần gửi đều hỏi** trong cửa sổ chính" | CHANGELOG header rule "mỗi PR cập nhật mục `Unreleased`"; a user-visible feature (UC57 agent part) ships without a line | See §Docs › CHANGELOG |
| P2 | `app/ui/src/lib/ui/ToggleChip.svelte:51-53` | `.chip:disabled { color: var(--fg-3) }` keeps the tint/ring. Agent chip is disabled during every agent stream and while Continue waits (D18, AC-31.d), i.e. mostly in the pressed state. Computed: light, header on `--bg-2` (#f5f5f7): `--fg-3` on `--sel-bg` **3.94:1**, on `--badge-bg` **4.23:1**; dark on `--bg-elev`: 3.82 / 3.63. No pair added to `contrast.test.ts` | rule `ui-contrast-layout` › Contrast: "Text MUST reach ≥ 4.5:1 … through tokens" and "add the new pair there when you introduce a new text/background … combination". (Segmented's disabled `--fg-3` drops the fill, so it sits on the surface and passes; this one doesn't) | Drop the colour override (disabled already blocks clicks and is announced), or pick a token that passes on `--sel-bg over --bg-2`/`--badge-bg` and add those pairs to `textPairs` in `app/ui/src/lib/styles/contrast.test.ts` |
| P2 | `docs/knowledge/modules/{ai,app,ui,mcp-server,mcp,model,i18n,tests,test-support,engine}.md`, `docs/knowledge/INDEX.md`, `ARCHITECTURE.md:70,74` | No doc in the phase range touched; every assistant/MCP module page describes the one-shot M12A assistant and the M12B-only `Tools` consumer | knowledge map (R16) + precedent `7ca7b416` (M12B ship doc commit); `rust-feature-crates`/AR-06 port table must name every consumer of a port | See §Docs (exact sentences) |
| P3 | `crates/ai/src/wire.rs:44-49`, `:205-224` | `AiChunk::is_tool` and the `Option` forms `wire::decode_sse` / `wire::decode_ndjson` are no longer called by production code (`lib.rs:628,638,653` call `wire::agent::decode_*`); only `wire/tests.rs:157,166…` keep them alive | dead code (delete-what-the-change-obsoletes) | Delete the two wrappers and `is_tool`; point the old `wire/tests.rs` cases at `wire::agent::decode_*` (already covered in `wire/agent/tests.rs`) |
| P3 | `crates/model/src/ai/tests.rs:491` | `#[allow(clippy::needless_borrows_for_generic_args)]` on `ac01_d_tool_outcomes_are_snake_case`, copied from `mcp_server/tests.rs:78`. Here the call is `round_trip(&outcome, …)` with `value: &T`, so the lint has nothing to fire on | leftover suppression | Remove the attribute |
| P3 | `app/src-tauri/src/commands/ai.rs:110-111`; `crates/ai/src/lib.rs:310-313` | Comments still list the ending events as `done`/`failed`/`cancelled` (`Done`, `Failed`, `Cancelled`); `AwaitingContinue` also ends a send now (model doc `ai.rs` and `AI_ENDING_EVENTS` were updated) | comments describe current behaviour (CONTEXT › Quy ước code) | Add `awaiting_continue` / `AwaitingContinue` to both lists |
| P3 | `app/src-tauri/tests/acceptance_m5a/m12c/allow.rs:28,111,175,300,334` (`// ---- AC-24` … `AC-28`), `…/m12c/support.rs:9` ("window rule of M12B"); `app/ui/tests/acceptance/m12c/{allow:7-10, i18n:6-7, lifetime:8-13, review:8-11, stream:9-16, toggle:8-12}.test.ts` (clause tables), `helpers.ts:3,129,165`, `toggle.test.ts:2` ("M12A preview", "M12B sample", "the M12A way") | Phase/clause codes in comments | CONTEXT › "comment trong code (kể cả test) không ghi mã task/phase/AC". Gate `no-phase-codes-in-comments` scans only `crates` + `app/src-tauri/src`, so these slipped; the engine module got the same table removed in `ce5fe34e` | Replace section banners with topic names (`// ---- in-app ask routing`), drop the clause tables (test names `acNN_*` already carry the clause), say "the one-shot preview" / "the MCP server's sample" instead of M12A/M12B. `describe('AC-xx …')` strings follow the m12a/m12b UI precedent and can stay |

## Checked, no finding

- **Layering.** One new edge `sendrook-ai → sendrook-mcp` (L5 → L3). `crates/ai/Cargo.toml`, `allowed()` (`crates/engine/tests/layering.rs:239`), `acceptance_m1/layering.rs:184` matrix, `ARCHITECTURE.md:117` row and AR-01 wording (`:82`, "`mcp-server` và `ai` (M12C) được phụ thuộc thêm `mcp` ở L3") all land in the same commit `f8a912ac`; `layering/m12c.rs` pins the four together plus "ai never reaches mcp-server". `LAYERS` needs no change (ai stays L5). AR-01's "(M12C)" is gate-pinned (`ar01-wording`) and matches the AR-02 "(M3B)" style. `uuid` is an existing workspace key (D50).
- **rust-feature-crates.** New failures are `EngineError` variants with stable codes (`engine/src/error.rs`); no crate-local error type; network still through `ai_transport`; tools through the injected `Arc<dyn Tools>` (`with_tools`), no adapter built in the library; conversations are struct fields (`Mutex<Vec<Conversation>>`), no mutable static (AR-07).
- **rust-composition-root.** `ai_continue`, `ai_conversation_end` are ≤ 20 lines, `<domain>_<verb>`, `#[specta::specta]`, registered in `specta_builder`, `build.rs` COMMANDS, `capabilities/default.json`, autogenerated permission TOMLs; bindings regenerated. `AiService::new(..).with_tools(Arc::clone(&mcp_tools))` built in `app_state`. `page_loading` made `pub` for the test reload hook per D60. (Nit only: redundant parens `(ai.ai_send_from(..)).await` at `commands/ai.rs:131`.)
- **rust-tests.** No new top-level `tests/*.rs` or `tests/*/main.rs`, no `[[test]]`: suites are modules `acceptance_m5a::m12c` (engine, app), `runner::ai_agent`, `run_ipc::{ai_ipc::agent, mcp_server_ipc::origin}`, `layering::m12c`, `i18n_codes::m12c`. Helpers live in one `support.rs` per module; the per-milestone re-declaration of `must`/`fail`/`args`/`drain` in `acceptance_m5a/m12c/support.rs` follows the existing m11a/m11b/m12a/m12b pattern of that binary. `#![allow(dead_code)]` on the app support module matches every other app acceptance support file.
- **Leftovers.** No `todo!`/`unimplemented!`/`dbg!`/`println!`/`console.log`/`TODO`/`@ts-ignore` added; the `#![expect]` placeholders of T2 (D53) are gone; the only `#[expect]` in `crates/ai` (`wire.rs:276`) predates the phase.
- **i18n.** 17 `assistant-agent-*` keys and 7 `ai-*` error keys, identical key sets in `locales/en` and `locales/vi`, no em dash, no new `mcp-` key, codes match `EngineError::code()` and args (`model`, `max`, `limit`).
- **ui-contrast-layout (rest).** New components use tokens only (no raw colour, no text opacity, no fixed width); `.summary`/`.title` use `overflow-wrap`; new screens `assistant-agent`, `assistant-agent-review` have dev fixtures, responsive entries (en + vi, 3 widths, 0 findings) and the one `M12C` mask on the assistant pairs is recorded (D18, D61).
- **README.** Agent mode is GUI-only; README covers the CLI and `sendrook mcp`, whose behaviour did not change. No edit needed.

## Docs — stale vs HEAD (exact sentence → change)

### CHANGELOG.md (Unreleased)
- `:19` "Mỗi lần hỏi là một lượt riêng, không gửi lại lượt trước." → "Khi **Agent** tắt, mỗi lần hỏi là một lượt riêng, không gửi lại lượt trước."
- `:21` "**Mỗi lần gửi đều hỏi** trong cửa sổ chính (Cho phép / Từ chối, …)" → add: "; lần gửi do trợ lý trong app yêu cầu được hỏi ở chính cửa sổ đang chạy trợ lý, bảng Hoạt động ghi client là \"Trợ lý Sendrook\"".
- New **Added** bullet: Agent toggle in the panel header (off by default, kept for the panel session, not in Settings); multi-turn conversation per window using the MCP server's four tools (works with the MCP server off); every provider request previewed and sent only on click (Review and Send, then Continue with the tool results shown); reads run without asking, each real send asks Allow/Deny in that window; secrets masked in tool results before they go to the provider; limits 8 rounds per question, 4 tool calls per round, 64 KiB tool input, 32 KiB tool result, 512 KiB conversation; Stop; New conversation; conversations end when the window closes or reloads; model without tool support → `ai.tools_unsupported`.

### ARCHITECTURE.md
- `:70` "MCP server cục bộ (`mcp-server`, L5) nối với composition root qua các port sau (AR-06):" → "MCP server cục bộ (`mcp-server`, L5) và agent của `ai` (L5, chỉ dùng `Tools`) nối với composition root qua các port sau (AR-06):"
- `:74` row `Tools`, column Nơi dựng "app (`AppState.mcp_tools`, phục vụ qua `McpServer`), cli (`serve_stdio_blocking`)" → "app (`AppState.mcp_tools`, phục vụ qua `McpServer` và truyền cùng `Arc` vào `AiService::with_tools`), cli (`serve_stdio_blocking`)".

### docs/knowledge/modules/ai.md
- `:3` "Depends on … `sendrook-script` (`check` of a test artifact), `sendrook-storage` (`SecretStore` of the key)." → add "`sendrook-mcp` (`server::{Tools, ToolDef, CallCx}` of the agent)"; `sendrook-storage` is not a dependency of `sendrook-ai` (ARCHITECTURE row) — drop it while there. Same line: "`AiService::new(AiLimits::default())` in `app_state`" → "`AiService::new(AiLimits::default()).with_tools(Arc::clone(&mcp_tools))` in `app_state`".
- Shape `lib.rs` row "`AiService { limits, previews }` (`new`, `ai_prepare`, `ai_send`, `ai_key_state`)" → "`AiService { limits, previews, tools, conversations }` (`new`, `with_tools`, `ai_prepare`/`ai_prepare_from(origin)`, `ai_send`/`ai_send_from(origin)`, `ai_key_state`)"; add rows `agent.rs` (conversations keyed by (engine, window label), `ai_continue`, `conversation_end`, `forget_origin`, tool rounds; `AI_CONVERSATIONS_MAX` 4, `AI_AGENT_ROUNDS_MAX` 8, `AI_TOOL_CALLS_MAX` 4, `AI_TOOL_ARGS_LIMIT` 64 KiB, `AI_TOOL_RESULT_LIMIT` 32 KiB, `AI_CONVERSATION_BYTES` 512 KiB) and `wire/agent.rs` (`tools`, `body` with history, `decode_sse`/`decode_ndjson` → `Vec<AiChunk>` incl. `ToolStart`/`ToolArgs`); `prompt.rs` row "`system(locale)`, `user(context, question)`" → add `agent_system(locale, workspace)`.
- `:15` engine API list: add `Engine::session_workspace` (agent system prompt).
- `:18` "One question, one answer; earlier turns are not resent." → "Agent off: one question, one answer; earlier turns are not resent. Agent on: …" plus an **Agent** bullet (check order in `ai_prepare_from` → `ai.tools_unavailable` → `ai.conversation_missing` → `ai.conversation_too_long`; one provider request per click, `AwaitingContinue { next }` ends a round with tool calls; tool results masked (`leaks::mask_text`) and cut at 32 KiB with `"\n[truncated]"`; calls carry `CallCx.origin = window label`, client `AI_CLIENT`; codes `ai.tools_unsupported`, `ai.agent_round_limit`, `ai.tool_args_too_long`, `ai.tool_calls_limit`).
- Traps: add "conversations live in memory per (engine, window label); `forget_origin` on window release and page reload (app) or they leak until `AI_CONVERSATIONS_MAX` evicts".
- Verify: add `cargo test -p sendrook-engine --test runner ai_agent::`, `--features acceptance --test acceptance_m5a m12c::`, `--test layering m12c::`.

### docs/knowledge/modules/app.md
- `:17` "app_state also builds AppState.ai (AiService::new(AiLimits::default()))" → "(AiService::new(AiLimits::default()).with_tools(Arc::clone(&mcp_tools)))".
- `:59` "`window_close` → `release` (cancel owned sends, …)" and `:130` "closing the window cancels its stream (`release` in `windows.rs` calls `AiStreams::release`)" → release order is now: cancel the assistant stream, deny the pending ask, `forget_origin` (drop the window's conversations), then runs/loads/…; `page_loading` also drops the window's conversations.
- `:129` command list → add "`ai_continue(conversation_id) -> AiPreview` (no network IO), `ai_conversation_end(conversation_id) -> bool`; `ai_prepare`/`ai_send`/`ai_continue` pass the calling window's label as origin".
- `:130` "resolves after the ending event (`done`, `failed`, `cancelled`) went out" → add `awaiting_continue`.
- `:131` "Permissions: all seven in `capabilities/default.json`" → "all nine".
- `:136` "to `windows::ask_target`: of the booted main windows, …" → "to the asking window when the call comes from the in-app assistant (`origin`, if it is a booted open main window: `windows::booted_main`), else `windows::ask_target` …; `McpAsk.in_app` set for in-app calls, and the OS notification names the client `assistant-agent-client`".
- `:212` Verify: add `--test run_ipc ai_ipc::agent::`, `--test run_ipc mcp_server_ipc::origin::`, acceptance `--test acceptance_m5a m12c::`.

### docs/knowledge/modules/ui.md
- `:142` "Header: provider pop-up `assistant-provider` (…)" → "Header: Agent `ToggleChip` `assistant-agent` (off by default, kept per panel session, disabled while a reply streams or Continue waits), with Agent on a New conversation icon button `assistant-agent-new`, then the provider pop-up …"; add the agent view: turns with `AgentStep` rows (`assistant-agent-step`, `data-tool/state/code`, Details), the sent preview per round, `AgentReview` card (`assistant-agent-review`, Stop / Continue).
- `:143` store: add `agentMode`, `conversation` (`phase` incl. `awaiting_continue`, `turns`, `pending`), `continueAgent()`, `newConversation()` (`ai_conversation_end`), `stopStream()`, `stepLine()`; "closing the panel stops the stream and keeps the text so far" → "… keeps the text so far and a round waiting for Continue".
- `:146` MCP: add `mcpInAppAsks`; `McpAskAlert` / `McpActivitySheet` name an `in_app` ask/row "Sendrook Assistant" (`assistant-agent-client`).
- `:276` Verify: add `src/lib/components/assistant/agent.test.ts`, acceptance `tests/acceptance/m12c`.

### docs/knowledge/modules/mcp-server.md
- `:3` "Nothing below depends on it; the app and the CLI build it." → add "the app also hands the same `Toolbox` (as `Arc<dyn Tools>`) to `sendrook-ai`'s agent".
- `:9` ports: `PermissionAsk` gains `origin: Option<String>` (window of an in-app call); one `McpActivity` per call with `in_app`.
- `:26` "asks `PermissionAsker` (nothing goes out before `Allow`)" → "… passing `cx.origin` so the app asks in the calling window".
- `:27` "Every call lands in `Activity` (client, tool, …, elapsed)" → add "`in_app`".

### docs/knowledge/modules/mcp.md
- `:3` "the transport-free server dispatcher used by `sendrook-mcp-server`" → "… and whose `server::Tools` port `sendrook-ai`'s agent also calls".
- `:14` "`call(name, args, CallCx { client, cancel })`" → "`CallCx { client, cancel, origin }` (`origin` = main window label of an in-app call; the dispatcher always sets `None`)".

### docs/knowledge/modules/model.md
- `:110` "`AiAsk { request_id, snapshot_id, include_body, include_error, question, locale }`, `AiPreview { …, masked_count, bytes }`" → add `conversation_id`, `agent` to `AiAsk` and `conversation_id`, `round`, `appended_text` to `AiPreview` (all `serde(default)`); add `AI_CLIENT` = "Sendrook Assistant", `AiToolOutcome` (ok | error | denied | timeout | cancelled).
- `:111` "`AiEvent` (tag `type`: `delta { text } | done { result: AiResult } | failed { error: ErrorInfo } | cancelled { text }`)" → add "`| tool_call { call_id, tool, args } | tool_result { call_id, tool, outcome, code?, status?, detail } | awaiting_continue { next: AiPreview }`".
- `:118` `McpActivity { …, elapsed_ms }` → add `in_app`; `:119` `McpAsk { …, unsaved }` → add `in_app`.

### docs/knowledge/modules/i18n.md
- `:16` error list "…|preview_expired|busy`" → add "`|tools_unavailable|tools_unsupported {model}|agent_round_limit {max}|conversation_too_long {limit}|conversation_missing|tool_args_too_long {limit}|tool_calls_limit {max}`"; panel keys: add `assistant-agent-*` (toggle, new, continue, review title, `assistant-agent-step-<tool>` / `-<code>`, client name).

### docs/knowledge/modules/tests.md
- `:22` Assistant line: add scripted `FakeReply` replies, engine `runner` module `ai_agent` (`store`, `rounds`, `limits`), acceptance `mod m12c;` in `acceptance_m5a` of `crates/engine` (`codes`, `wire`, `rounds`, `limits`, `cancel`, `binding`) and `app/src-tauri` (`allow`, `ipc`, `lifetime`), `run_ipc` `ai_ipc::agent` + `mcp_server_ipc::origin`, UI `tests/acceptance/m12c`.
- `:66` trace users "(engine `runner`: `plugins_host`, `ai_models`, `ai_send`; `acceptance_m5a`: `m12a::{engine, models}`)" → add `ai_agent` and `m12c::rounds`.

### docs/knowledge/modules/test-support.md
- `:13` `ai` row → add "scripted replies (`FakeScript.replies: VecDeque<FakeReply>`, `FakeReply::{Text, Tools}`) and a tool-history check that answers 400 `invalid tool history` on a malformed history".

### docs/knowledge/modules/engine.md
- `:264` "What `sendrook-mcp-server` … and the assistant (read only) hand to an outside reader" → the assistant's agent also sends through this path (via the `Toolbox`, after Allow).
- `:287` API list → add `session_workspace`, `user_settings_snapshot`.

### docs/knowledge/INDEX.md
- `:28` Assistant row → add "agent mode (`with_tools`, conversations per window, `ai_continue`, tool rounds and limits)".
- `:51` Assistant flow row → add "agent: Review and Send → tool round → Continue … ; `ai_continue`, `ai_conversation_end`".
