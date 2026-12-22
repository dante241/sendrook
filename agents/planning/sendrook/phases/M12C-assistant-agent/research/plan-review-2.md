# Plan review 2 (final): M12C-assistant-agent

**Verdict:** NEEDS-FIX (2 × P1, 2 × P2, 4 × P3; every round-1 P1/P2 is resolved or partial)

Scope: round-1 P1/P2 findings from `plan-review-1-{coverage,deps,contracts,verify}.md`, checked against M12C-CONTEXT.md, M12C-01-PLAN.md and M12C-GATE.steps (raw line numbers), with code claims checked at HEAD `6a46ba87`. Read-only. No cargo or pnpm was run. The only command run was `phase_gate.py --check plan`: exit 0, with only the 4 WARNs D38 expects (T12–T15 have no `[red:]`).

## Round-1 resolution (P1/P2)

| Lens · P | Round-1 problem | Status | Evidence |
|---|---|---|---|
| coverage P1 | Demo `Post JSON` cannot prove masking | RESOLVED | CONTEXT L42 (`Echo` request, `credentialed("/echo")`), AC-24.b–e L193–196, D56 L455; PLAN T0b L41, T11 L89–90. `EchoServer` `POST /echo` reflects (`test-support/src/ai.rs:481`). |
| coverage P1 | M12A ask pins outside T4 | RESOLVED | PLAN L58 `[file:]` has `m12a/review.test.ts` and `src/dev/fixture.test.ts`, L60. AC-39.a L259. |
| coverage P2 | AC-39.b on A0; no AC-39.c | RESOLVED | AC-39.b L261 (service **A**), AC-39.c L260; T7 L80. |
| coverage P2 | AC-04.d and AC-09.d without a task | RESOLVED | T7 L77/L80, `[AC:]` L76; routing L120. |
| coverage P2 | T11 does not own AC-26 and AC-28.a | RESOLVED | T11 `[AC:]` L87, clauses L90, test L89. |
| coverage P2 | AR-72 log and History not pinned | RESOLVED | AC-12.e L152, D59 L458, T8 L82–83. |
| coverage P2 | Request context untested on the agent path | RESOLVED | AC-10.e L141, T7 L80. |
| coverage P2 | AC-18.c vague | RESOLVED | L174. Arithmetic checked: 16 results of about 32.78 KB come to about 524.5 KB, above 524 288 (send 4 fails); 12 results are below the limit. |
| deps P1 | Permission count pins (197) not owned | RESOLVED | T4 `[file:]` L58 lists all 7 files, pins L60. The filter `capabilit` reaches all 6 pin tests (each test name contains "capabilit": `ac15_g`, `ac24_c`, `ac19_b_ac19_c`, `ac24_c_default…`, `ac22_d`, `ac18_b_default_and_settings_capabilities`). GATE L93–101. |
| deps P1 | `m12a/codes.rs` count | RESOLVED | T1 `[file:]` + verify L42, L46; D55. |
| deps P1 | T12 verify deadlock | RESOLVED | T12 verify L91; note L94. |
| deps P2 | `windows.rs` not in T10 | RESOLVED | T10 `[file:]` L64, `booted_main` L66, CONTEXT L328. |
| deps P2 | No random source | RESOLVED | PLAN L16/L49, CONTEXT L290, D50. Root `Cargo.toml:130` has `uuid = {…, features = ["v4"]}`. |
| deps P2 | T0a bundles UI and engine | RESOLVED | T0a L35, T0c L38, T12 `[depends: T4, T0c]` L91, D52. |
| contracts P1 | Conversation keyed by engine | RESOLVED | L286, L327, D46 L445; AC-21.b/d/e L183–186, AC-29.e L216, AC-30.d L220. Stale leftovers: new P3 #5. |
| contracts P1 | `ai_continue` undefined; check order missing | PARTIAL | State machine L288 and D47 L446; AC-15.d L164, AC-17.b L169 and AC-21.d/e follow it. AC-15.a L161 contradicts the new order: new P1 #2. |
| contracts P1 | UI args vs the real Toolbox shape | RESOLVED | › Bước L348 (`detail.args`, else scalars), D48; AC-13.b L154, AC-32.d L231 (en text matches `errors.ftl:576`). |
| contracts P1 | AC-25.c "8 pending → busy" | RESOLVED | L199 (9 pending, LONG), D49. `mcp_asks.rs:179` returns busy when `inside > 8`, the same rule as m12b `ac24_h`. |
| contracts P2 | `AiPreview_Serialize` | RESOLVED | L276, AC-29.b/c L213–214, T4 L60, D58. |
| contracts P2 | AC-36.a vs `Agent`/`Agent` | RESOLVED | AC-36.a L249, D51, L330. |
| contracts P2 | RNG | RESOLVED | Same evidence as the deps P2 row. |
| contracts P2 | AC-13.d byte-equality | RESOLVED | L156: compares after parsing the JSON. |
| contracts P2 | Synthetic step codes have no text | RESOLVED | L345–346, L348, AC-32.h L228, T13 L99. |
| verify P1 | T3 red cannot pass | PARTIAL | Now `src/tests.rs` (`lib.rs:29 mod tests;`, 0 `scripted_` at HEAD), PLAN L54/L56. The red is still a compile error, which D54 forbids: new P1 #1. |
| verify P1 | T12 verify red by construction | RESOLVED | PLAN L91. |
| verify P1 | 300 ms `ask_timeout` races | RESOLVED | CONTEXT L42, D49 L448, PLAN L15/L41/L89. |
| verify P2 | T2 skeleton fails clippy | PARTIAL | D53 L452, PLAN L51/L78. The `dead_code` removal is given to the wrong task: new P2 #3. |
| verify P2 | Red is vacuous for unwired lib test modules | RESOLVED | T2 `[file:]` L48 and wiring L52, D53. Note: wiring now makes these reds compile errors (P1 #1). |
| verify P2 | T3 premise "reqwest/hyper already there" | RESOLVED | PLAN L56 (raw `tokio::net::TcpStream`, no new dependency). |
| verify P2 | AC-20.b margin | RESOLVED | L180 (1000/600; `head_ms` default is 60 000). |

Round-1 P3s: all applied (D57 events, separator, release order; `FakeReply` derives; idle from `AiSettings`; `wire::agent::tools`; T7 `--skip wire::`; T10 `origin::`; T13 i18n), except where noted in the table below.

## Checked, no finding

- **No dependency cycle.** TZ depends on all 18 other nodes.
- **No path-prefix `[file:]` overlap within any parallel tier.** Tiers: {T2,T0c}, {T4,T0a,T0c}, {T10,T0b,T12}, {T5,T13}, {T6,T14}, {T7,T15}, and the long-running T0a/T0b.
- **New clauses all have an owning task:** AC-10.e, 12.e, 24.e, 29.e–f, 30.d, 32.h, 34.f, 39.c.
- **GATE routing table** matches the steps.

## New findings

| P | line | problem | concrete fix |
|---|---|---|---|
| P1 | PLAN L13; CONTEXT D54 L453 | **D54 ("red must be an assertion failure, not `error[E…]`") cannot be met by 5 red tasks, T1 among them, at the start of the critical path.** Their red tests must name symbols that only the task's own non-test edit creates, and `engine_red` refuses once non-test files have changed:<br>• T1: `AiToolOutcome`, `AI_CLIENT`, the 7 `EngineError` variants (L42).<br>• T3: `FakeReply`, `FakeScript.replies` (L54).<br>• T5: `wire::agent::{tools, decode_sse, decode_ndjson}` and `AiChunk::ToolStart`; T2 only declares the modules (L69).<br>• T6: `wire::agent::body`, `prompt::agent_system` (L72).<br>• T10: `PermissionAsk.origin` (L64).<br>• Likely also T7 `agent/tests.rs` (internal `Conversation`).<br>`engine_red` itself accepts any failure except exit 126/127, so D54 is a plan-only rule that stalls these tasks. | Reword D54 and PLAN L13: "red = the task's own `[red:]` test fails, either by assertion/`todo!` panic, or by compile errors that all sit in `[red:]` files and all name symbols of this task's `Hợp đồng`. An error in a file outside `[file:]` (another task's edit in progress) is not red: wait and re-run." |
| P1 | CONTEXT AC-15.a L161 vs › `sendrook-ai` L288 | **AC-15.a contradicts the `ai_continue` check order.** L288 orders the checks `… → ai.tools_unavailable → ai.conversation_missing`. A0 has no tools, so `A0.ai_continue(&E, Some("main"), "0123…")` returns `tools_unavailable`, but AC-15.a expects `conversation_missing`. T7 implements one rule and T0a `limits.rs` asserts the other, so `accept-engine-limits` (or T7's own red) is red whichever is followed. | AC-15.a: "… `A0.ai_continue(…)` → `Err ai.tools_unavailable`". This keeps the D41/D47 order. |
| P2 | CONTEXT D53 L452 ("T8 bỏ `dead_code`"); PLAN L82 vs L77 | **T7 already reads `AiService.tools`, so its own clippy fails.** T7 reads the field for the `tools_unavailable` check and for the tool defs of the `tools` key (AC-10.a). The `#[expect(dead_code)]` then becomes unfulfilled, and `unfulfilled_lint_expectations` under `-D warnings` fails T7's `cargo clippy -p sendrook-ai`. PLAN L18 forbids T7 from changing the contract. | D53 and PLAN L78: "T7 removes the three `unused_variables` **and** the `dead_code` expectation". Delete the last sentence of T8 L82. |
| P2 | CONTEXT AC-29.e L216 | **AC-29.e can fail against a correct T11.** Under D47, `ai_continue` returns `conversation_missing` unless the last turn is `ToolResults`. The clause does not say M1's conversation is waiting for Continue, so a prepare-only fixture makes "từ M1 → `Ok`" fail against a correct T11. | AC-29.e: "hội thoại của M1 đang chờ Continue (lượt 1 kết thúc `awaiting_continue`)", as AC-30.d L220 already says. |
| P3 | CONTEXT D5 L404, D6 L405 | **D5 and D6 were not updated for D46.** They still say `owner: WeakEngine` only and "4 mỗi engine", which contradicts D46 and L286: "(engine, origin)". | D5: `Conversation {id, owner: WeakEngine, origin: Option<String>, …}`. D6: "4 mỗi (engine, origin)". |
| P3 | CONTEXT L299–300, D57 L456 | **Event rule for args over 64 KiB is undefined.** "Every call emits `ToolCall`+`ToolResult` except round 8", but the args > 64 KiB case defines no `ToolResult` and stores nothing, so the events are undefined. | Add to the exception list in L300: "and a reply with args > `AI_TOOL_ARGS_LIMIT`: no `ToolCall`/`ToolResult`, only `Delta*` then `Failed`". |
| P3 | PLAN T0c L38–40 | **T0c's only check cannot fail on T0c's files.** The check is `pnpm -C app/ui check`, and `tsconfig.json` `include` is `src/**` plus the config files, so `tests/acceptance/m12c` is never type-checked. A syntax or import error first shows up in T13's verify, and T13 may not edit those files. | T0c: "`pnpm -C app/ui exec vitest list --config vitest.acceptance.config.ts tests/acceptance/m12c` exits 0 (collects every file, runs none)". Vitest is 5.1.0. |
| P3 | PLAN L3, L25 | **Count and ownership text drift.** "18 task" but 19 nodes are listed (T0a, T0b, T0c, T1–T15, TZ). The `wire.rs` ownership chain "T2 → T5 → T6" leaves out T9, whose `[file:]` has `crates/ai/src/wire.rs` (L84). | "19 task"; chain "T2 → T5 → T6 → T9". |
