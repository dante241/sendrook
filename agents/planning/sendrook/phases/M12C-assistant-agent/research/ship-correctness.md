# M12C ship — lens: correctness

HEAD reviewed: `5638e3f4` (phase `5647ddbf..HEAD`). Read: `crates/ai/src/{agent.rs, lib.rs, wire.rs, wire/agent.rs, prompt.rs}`, `crates/mcp/src/server.rs`, `crates/mcp-server/src/tools{,/send}.rs`, `crates/model/src/{ai,mcp_server}.rs`, `app/src-tauri/src/{commands/ai.rs, mcp_asks.rs, windows.rs, lib.rs}`, `app/ui/src/lib/stores/{assistant,mcp-server}.ts`, `components/assistant/{AssistantPanel,AgentStep,AgentReview,McpAskAlert,McpActivitySheet}.svelte`, `ui/ToggleChip.svelte`, `tools/fidelity/{responsive.js,screens.json}`, and the M12C test modules (engine acceptance `m12c/*`, runner `ai_agent/*`, app `m12c/*`, `run_ipc/{ai_ipc/agent,mcp_server_ipc/origin}.rs`, UI `tests/acceptance/m12c/*`).
No cargo/pnpm run: the gate is reported green at `5638e3f4`, and every finding below comes from reading the code (no claim depends on a run).

## Verdict

**SHIP, with one P2 to fix or accept.** No P0/P1. The state machine, check orders, revisions, limits, cancel paths, origin routing, release order and the one-shot path match the clauses. One defect a real provider will hit: an empty Anthropic reply that the store keeps. The rest are test gaps (behaviour that is right but not pinned) and small edge cases.

## Findings

| Sev | file:line | what | why (clause/rule) | fix |
|---|---|---|---|---|
| P2 | `crates/ai/src/wire/agent.rs:89-91` (+ `crates/ai/src/agent.rs:204` `keep_reply`) | A `Done` reply with empty text and no call is kept as `Turn::Assistant{text:""}` and rendered for Anthropic/Gateway as `{"role":"assistant","content":""}`. Anthropic rejects every later request of that conversation with 400 `all messages must have non-empty content except for the optional final assistant message` (a known API rule; Claude does return empty `end_turn` replies after tool results). The message has no "tool", so it maps to `ai.provider_error`, and every "Ask again" fails until New conversation. | Goal: the history stays valid after any round (D29/D34 "Lịch sử luôn hợp lệ"); AC-08.d only pins the non-empty case | In `messages_history`, skip an `Assistant` turn whose text is empty (or whitespace-only) and that has no call. Anthropic merges two user turns in a row. Or keep a one-space placeholder. Add a `history_tests` case for it. |
| P3 | `crates/engine/tests/acceptance_m5a/m12c/limits.rs:136-156,206-222`; `runner/ai_agent/limits.rs:273`, `limits/sizes.rs:60` | The § Lượt exception ("round 8 with calls and args > 64 KiB emit **no** `ToolCall`/`ToolResult`, only `Delta*` then `Failed`") is not asserted: `failed()` checks only the single last event. The code is correct (`agent.rs:240-243` and `agent.rs:279-289` both return before the call loop). | AC-16.a, AC-17.b + § Lượt "Sự kiện của lời gọi" | Assert `!events.iter().any(ToolCall|ToolResult)` in `ac16_a` and `ac17_b`. |
| P3 | `app/src-tauri/tests/acceptance_m5a/m12c/lifetime.rs:56-73` (and `run_ipc/ai_ipc/agent.rs:279`) | The release order (stream → ask → forget, `windows.rs:1161-1163`) is not pinned. With the old order the end event would still be `cancelled` (the cancel lands before the loop ends), so `ac30_c` passes either way. Nothing checks the `send_request` `ToolResult` outcome (`cancelled`, not `denied`). | D57, § IPC "release(label) huỷ stream trước mcp_asks.release" | Also assert that the c3 `tool_result` has `outcome == "cancelled"`. |
| P3 | `crates/ai/src/agent.rs:246-250` | D64 is guarded only after `keep_tools` (`:320-328`). The lookup that numbers Ollama ids returns `Failed ai.conversation_missing` without checking `cancel`. If a window closes between the end of the reply and `run_tools`, the round ends `Failed`, not `Cancelled`. The window is tiny and nobody listens, so the impact is nil. No test drives `forget_origin` during the tool phase on the engine. | D64 | Return `Cancelled{text:""}` when `round.cancel.is_cancelled()` there too, or count ids without failing. |
| P3 | `app/src-tauri/src/windows.rs:1218-1223` | A reload (`page_loading`) only forgets the conversations. It does not cancel the stream or close the ask, although the D64 text says "đóng/tải lại cửa sổ: huỷ stream → đóng ask → forget_origin". So a reload during a `send_request` keeps the window's `AiStreams` slot (`ai.busy` after the reload) until the Allow times out (45 s). The ask stays invisible in the reloaded page, and the round ends `Failed ai.conversation_missing`. This matches § IPC (reload = `forget_origin` only), and M12A never released the stream on reload either, so it is a mismatch between D64 and the code, not a clause failure. | D9/D64 wording vs § IPC | Decide: either fix D64's wording, or have `page_loading` also call `ai_streams.release` + `mcp_asks.release`. |
| P3 | `app/ui/tests/acceptance/m12c/stream.test.ts:107-115` | AC-32.c only puts `get_request` and `send_request` in the **same** round. In the demo they sit in rounds 2 and 3, which needs `allSteps` (`AssistantPanel.svelte`, `conv.turns.flatMap`). Passing `turn.steps` would still pass the test. | AC-32.c ("tên + method lấy từ bước get_request cùng request_id") | Emit c2 in round 1 → `awaiting_continue` → Continue → c3 in round 2, and assert "Sent POST Login → 200". |
| P3 | `crates/ai/src/wire/agent.rs:177-182` | Args that parse to JSON that is not an object (array, number, or a JSON string `"\"x\""`, which becomes `Value::String("x")`) go to Anthropic `tool_use.input` as is, or are treated as "raw". Anthropic needs `input` to be an object, so the next round gets a 400. That 400 may contain "tool" and be shown as `ai.tools_unsupported`. Edge case. | § Lượt "Args không parse được" (only covers unparsable) | `args_object`: anything that is not an object → `{}`. Keep the raw text in `Call` (e.g. keep `Value::String(raw)` whenever the value is not an object). |
| P3 | `app/src-tauri/src/commands/ai.rs:111` | Stale comment: the ending events now include `awaiting_continue`. | AR doc hygiene | Add `awaiting_continue`. |

## Clause → code → test map (focus items)

| Clause(s) | Code at HEAD | Tests | Status |
|---|---|---|---|
| AC-01.a–f | `model/src/ai.rs` (serde default, `AiToolOutcome`, `AI_CLIENT`), `mcp_server.rs` `in_app` | `model ai::tests ac01_*`, `mcp_server::tests ac01_f_*`, engine `m12c::codes ac01_*` | OK |
| AC-02.a–c | `engine/src/error.rs`, `locales/*/errors.ftl` | `i18n_codes m12c::`, `m12c::codes ac02_*` | OK |
| AC-03.* | `crates/ai/Cargo.toml` (+mcp, +uuid), layering | `layering m12c::`, acceptance_m1 | OK (no change to engine/layering read beyond the diff) |
| AC-04.a–e | `wire/agent.rs tools/body` (`tools` inserted after `messages`, `preserve_order` on) | `wire::agent::tests ac04_*`, `agent::tests ac04_d`, `m12c::wire ac04_d` | OK |
| AC-05/06/07 decode | `wire/agent.rs decode_sse/decode_ndjson`; `lib.rs Reply::take` (dedupe by index, Ollama always new, args → last) | lib `ac05_a..c`, `ac06_a..c`, `ac07_a..b`; e2e `m12c::wire ac05_d/e, ac06_d, ac07_c/d` | OK. Ollama `call_<n>` counts every kept call of the conversation (`agent.rs:246-266`): `ac07_c` pins call_1..3 |
| AC-08.a–g | `wire/agent.rs messages_history/chat_history` | `history_tests`, `m12c::wire ac08_g`, fake history checks | OK for the pinned shapes; **P2** for the empty-text Anthropic case |
| AC-09.* | `prompt.rs` (`SYSTEM` byte-identical via `concat!`) | `prompt::tests`, `ac19_b`, `m12c::wire ac09_d` | OK |
| AC-10.a–e, AC-41 order | `lib.rs ai_prepare_from` (disabled → model → question → endpoint → agent) → `agent.rs agent_prepare` (tools_unavailable → conversation_missing → context → body → too_long → `open`) | `agent::tests ac10_*`, runner `store::ac10_*`, `m12c::rounds ac10_*` | OK. `open()` runs after every check, so an error creates nothing |
| AC-11, AC-12, AC-13, AC-14, AC-23 | `ai_send_from` → `Reply::read` → `run_tools` (sequential, ToolCall then ToolResult, `CallCx{AI_CLIENT, origin, child_token}`) → `keep_tools` → `ai_continue` | runner `rounds::*`, `m12c::rounds ac11_*..ac14_*, ac23_*` | OK |
| ai_continue state machine (D47) | `agent.rs:371-430`: settings → tools → (engine, origin) → last turn `ToolResults` → `rounds >= 8` → render → too_long; nothing kept | `ac15_a` (A0 → tools_unavailable), `ac15_d`/`ac17_b` (missing), `ac16_b` (round_limit), `ac18_c` (too_long) | OK |
| Revisions (D10) | `Bound.revision`, `check_bound` (`agent.rs:184-201`), `keep_*` match id+revision, revision++ per kept round | `ac10_d`, `ac21_a` (engine + runner + lib) | OK |
| Round 8 (AC-16, D34) | `agent.rs:279-289` (`bound.round >= 8`: synthetic results kept, no events, `Failed`) | `ac16_a/b/c` (acceptance + runner) | OK; the absence of events is not asserted (P3) |
| Calls past 4 (AC-17.a) | `agent.rs:311-312` (`i >= 4` → synthetic, events still emitted) | `ac17_a` (both suites) | OK |
| Args > 64 KiB (AC-17.b/c) | `agent.rs:240-243` (checked on the raw text before anything, nothing kept) | `ac17_b`, `ac17_c` | OK; the absence of events is not asserted (P3) |
| Result cut (AC-17.d) | `agent.rs cut` (char boundary + `"\n[truncated]"`) | `ac17_d` | OK |
| Size (AC-18) | `agent_body` > 524 288 | `ac18_a/b/c` | OK |
| Cancel (AC-19, D13) | reply phase → `Reply` `Cancelled`, nothing kept; tool phase → current call via `cx.cancel` (Toolbox returns `InvalidParams("cancelled")` → `{"code":"cancelled"}`), later calls synthetic, keep, `Cancelled{""}` | `m12c::cancel ac19_a..d`, runner `limits::cancel` | OK |
| D64 | `agent.rs:320-328` | none deterministic (only app `ac30_c`, which does not distinguish the path) | OK in code, small race at `:248` (P3) |
| Timeouts (AC-20, D12) | deadline is local to `Reply::read` per send; the tool phase is outside it | `ac20_a/b/c` | OK |
| AC-21.b–e binding | `Conversation::is` (WeakEngine + origin), `open` evicts the oldest per key, `forget_origin` | `m12c::binding ac21_*`, lib `ac21_d/e`, runner `store::ac21_*` | OK |
| AC-22 provider switch | `take_preview` target mismatch → expired; `ai_continue` renders turns for current settings | `m12c::binding ac22_a/b`, runner `wires::ac22_*` | OK |
| AC-39 one-shot | `Prepared::preview` builds the same header/body; `wire::body` unchanged; `wire::decode_*` now wrap the agent decoders but return the same first non-tool chunk; the 400→tools_unsupported mapping applies only with `agent` | `m12c::binding ac39_b/c`, lib `ac39_b`, `wire/tests.rs` ac05–07/ac19_b | OK |
| `Decoder::finish` → Vec | `lib.rs` `finish` + loop over chunks | `crates/ai/src/tests.rs ac07_a` (assertion reshaped `Some(x)` → `[x]`) | OK |
| AC-24..28 app | `mcp_asks.rs` `target(root, origin)` + `booted_main`; `in_app`; notify name; Toolbox `in_app` | app `m12c::allow`, `run_ipc ai_ipc::agent`, `mcp_server_ipc::origin`, mcp-server lib | OK |
| AC-29 IPC | `commands/ai.rs` (bodies ≤ 20 lines), `lib.rs` specta, `build.rs`, capability, permissions | `contract.rs`, `m12c::ipc` | OK |
| AC-30 lifetime | `windows.rs release` (streams → asks → forget), `page_loading` forget | app `m12c::lifetime ac30_a..d` | OK; order not pinned (P3); reload mismatch with D64 (P3) |
| AC-31 toggle | `AssistantPanel.svelte` ToggleChip `disabled={agentLocked}` (streaming / awaiting_continue / M12A streaming); `agentMode` store; reset → false | `toggle.test.ts ac31_*` | OK |
| AC-32 steps | `assistant.ts onAgentEvent`, `mcpInAppAsks` toggles running ↔ waiting_allow, `stepLine` | `stream.test.ts ac32_*` | OK; the cross-round label is not pinned (P3) |
| AC-33 Continue card | `AgentReview.svelte`, `continueAgent`, `rebuild` (one `ai_continue` on `ai.preview_expired`, Continue rounds only) | `review.test.ts ac33_*` | OK |
| AC-34 lifetime UI | `stop()` (drops pending, keeps id), `newConversation` (icon button, D61), panel unmount → `stopStream` | `lifetime.test.ts ac34_*` | OK |
| AC-35/36 | `McpAskAlert`, `McpActivitySheet`, ftl | `allow.test.ts`, `i18n.test.ts` | OK |
| AC-37/38 | `screens.json` M12C mask (1195,55,45,17), `responsive.js` SCREENS | `src/dev/fixture.test.ts ac37_*/ac38_*`, evidence | not re-run (evidence/gate lens) |

## Behaviour changes outside the phase scope

1. `wire::decode_sse` / `wire::decode_ndjson` (M12A public API) now delegate to `wire::agent::*` and keep only the first non-tool chunk. Read case by case, the results are identical (Anthropic `partial_json` → previously `None`, now a dropped `ToolArgs` → `None`; OpenAI content before tool_calls; Ollama `done` still wins over content).
2. `Decoder::finish` returns `Vec`; the M12A lib test `ac07_a` assertion was reshaped (same meaning).
3. `AppState::release` order changed (AI stream cancelled before asks denied, then conversations forgotten). External-client asks see no difference.
4. `AppState::page_loading` became `pub` (test hook, D60) and now drops the window's conversations.
5. UI store: `review()` now refuses while any send is in flight (`inFlight`), not only while the M12A exchange is `streaming`; `stop()` goes through `stopStream`. Behaviour is the same in M12A flows.
6. `ToggleChip` kit component gained `disabled` (+ `:disabled` colour). This affects only callers that pass it.
7. `tools/fidelity/responsive.js` `LAYER` now treats `.float-panel` as its own layer (D61). This relaxes the overlap check for **every** screen that shows a floating panel, not only the agent screens.
8. The M12A app suite pin `acceptance_m5a/m12a/ipc.rs` `COMMANDS` went from 7 to 9, and `m12a/helpers.ts` `anthropicPreview` gained 3 fields. AC-39.a lists as "the only change" the two ask pins plus `m12a/codes.rs`. These two extra edits are mechanical (AC-29 / D43) but sit outside that list.
9. In-app asks: the OS notification and Alert/Activity show the localized `assistant-agent-client` (D3). External clients are unchanged.
