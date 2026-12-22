# Plan-review 1: lens `contracts` (Hợp đồng · Mệnh đề + luật)

Verdict: **NEEDS-FIX**. 5 P1, 11 P2 and 8 P3 below. Every point was checked against code at `31b03e9d`. The codegraph index is stale (it still lists `crates/engine/src/ai/`), so the checks used `rg` and reads of the located ranges. Line refs: CONTEXT = `M12B-CONTEXT.md`, PLAN = `M12B-01-PLAN.md` (raw line numbers).

Checked and OK:
- **Luật trích:** all 21 AR rows are byte-identical to `ARCHITECTURE.md` (diffed). Every code in the Nguồn column is quoted.
- **`[manual]`:** only AC-31.e (native chrome) and AC-35 (real Claude Desktop), both legitimate. Visual clauses are measured by `compare.py`/`responsive.js`, not CSS reads.
- **Fixtures:** the EchoServer routes, sizes, content types and `hits()` match the Fixture.
- **Fidelity:** `screens.json` masks and regions match the › Fidelity deltas, and the AC-29.a pin values (`['D46','D49','native']` / `['D46','native']`) are right.
- **UI symbols:** the kit (`src/lib/ui/{Card,Switch,Sheet width="table",Table,Empty,Alert}`), `emitEvent` (`src/test/ipc-mock.ts:82`), `assistant-footer`, `holdModal` and `SECTIONS.assistant.rows` all exist.
- **Layering pins and gate:** the pin names (`only_the_mock_has_a_normal_hyper_dependency_with_server`, `arch.rs:229`, `ac02_c_only_mock_and_test_support_run_a_hyper_server`, `M12R_RUST_DEPS`, `LATER_RUST_DEPS`, `ac23_a_layering_matrix`) and every gate step that an AC names exist.
- **Model and engine symbols:** `SecretScope` has 7 variants. The `UserSettings`/`AiSettings::is_default` pattern exists, and so do `send_json`, `history_mask::{mask_template, response_body}`, `console_redact::{url, redact_exchange}`, `export_mask`, `trusted_roots` and `command_gate`.

## P1: a contract or clause that cannot hold or contradicts the code

1. **`request_masked` and `trusted_gate` are declared sync but need the async session.**
   - Where: CONTEXT:287-288, AC-14.a CONTEXT:150, AC-15.a CONTEXT:154, PLAN:18.
   - Why they cannot be sync:
     - `Engine::request` is `pub async fn` (`drafts.rs:59`).
     - The trust state comes from `state_of(&Session)` (`trust.rs:175`). The `Session` is only reachable through `async fn session()` (`lib.rs:736`).
     - `trusted_roots` is sync, but it cannot see the per-session `Denied` state.
   - Effect: red tests written from the contract call `engine.trusted_gate()` without `.await`, so they do not compile against any correct implementation.
   - Fix: `pub async fn request_masked(&self, id: Id) -> Result<MaskedRequest, EngineError>` and `pub async fn trusted_gate(&self) -> Result<(), EngineError>`.
2. **The query of `Post JSON` lives in `params`, not in `url`.**
   - Where: Fixture W CONTEXT:35; AC-13.b :146; AC-14.a :150; AC-14.c :152; Toolbox contract :305.
   - What the code does:
     - `RequestEdit::Url` splits the query into `params` (`model/edit.rs:50-56`); the M12A fixture builds Post JSON exactly this way.
     - `ResolvedRequest.url` is "Without params".
     - `TreeNode.url = r.url` (`engine/lib.rs:962`).
   - Effect on the clauses:
     - AC-14.a "`request.url` chứa `api_key=***`" is false for any correct implementation.
     - AC-13.b and AC-14.c need the Toolbox to compose the URL first. The contract only says "url qua `console_redact::url`".
   - Fix:
     - Fixture: url `{{base}}/post` + params row `api_key=k-query-1`.
     - AC-14.a: assert that the `request.params` row `api_key` is `***`.
     - Contract: `list_collections`/`get_request` `url` = `console_redact::url(&compose_url(&url, &params))`; `get_request.params` is masked.
3. **The `list_collections` node shape contradicts itself.**
   - Where: the contract at CONTEXT:305 vs AC-13 row :61, AC-13.a :145 and D7 :378.
   - The contract gives `kind: "collection"|"folder"|"request"` plus `request_kind`, mirroring `TreeNode`.
   - AC-13.a and D7 give a request as `{request_id, name, kind, method, url}`, with `Chat` `kind "websocket"`.
   - Effect: a T7 red test and the implementation cannot both follow the spec.
   - Fix: pick one shape and rewrite the other text to match.
4. **`SecretScope::McpServer` misses an exhaustive arm.**
   - What is missing: `crates/engine/src/secrets.rs:68` (`checked_key`) matches every scope. It is in neither the contract arm list (CONTEXT:265) nor T1 `[file:]` (PLAN:15), so T1 does not compile.
   - Security impact: this arm decides whether IPC `secret_set`/`secret_reveal {type:"mcp_server"}` can read or overwrite the token through the workspace store, bypassing `McpAppOptions.secrets`.
   - Fix:
     - Add `crates/engine/src/secrets.rs` to T1.
     - Contract: `McpServer` is refused by `secret_set`/`secret_reveal` with `secret.not_secret` (as `Ai` is for reveal, `secrets.rs:113`).
     - Add a clause AC-01.f.
5. **The `SecretStore` trait is unreachable from app and CLI source.**
   - Where: CONTEXT:308-309.
   - The contract says "`SecretStore` re-export ở `sendrook_platform`". That is false: `platform/src/lib.rs:9` re-exports only `SecretStores`.
   - app and cli have `sendrook-storage` only as a dev-dependency, and AR-03 forbids a direct storage dependency.
   - Effect: neither of these can be written as specified:
     - the app's `McpAppOptions { secrets: Arc<dyn SecretStore> }`;
     - the CLI's token read (it needs `UnavailableStore`, the trait in scope, and `secret_key`).
   - Fix:
     - `pub use sendrook_storage::{SecretStore, UnavailableStore}` in `crates/platform/src/lib.rs`, added to T3 or T10 `[file:]`.
     - A mcp-server function for the CLI, e.g. `pub fn read_token(store: &dyn SecretStore) -> Result<String, EngineError>` (absent → `token_unavailable`).

## P2: a red test needs a name or rule that is missing or wrong

6. **`ac09_f_*` has 5 tests, not 4.**
   - Where: PLAN:10, :17; CONTEXT:286; AC-32.c :244.
   - The 5th is `ac09_f_mask_leaks_masks_a_private_key_field_of_any_shape` (`ai/src/context/tests.rs:42`).
   - If it is left behind, it breaks the build once `mask_leaks` is deleted.
   - The module doc `` `mask_leaks` `` also turns T2's `! rg -q '\bmask_leaks\b' crates` red.
   - Fix: move all 5 tests, and add the "JSON `*private_key` field" sample to AC-32.c.
7. **AC-15.a "engine U mở với `UntrustedScripts::Run`" cannot be written** (CONTEXT:154). `UntrustedScripts` is per send (`SendContext.untrusted_scripts`, `model/vars.rs:119`); there is no such engine open option, and `trusted_gate()` takes no context.
   - Fix: "`trusted_gate` on U is `Err` both Unknown and after `set_workspace_trust(Deny)`; `send_request` on U never reaches K, whatever `UntrustedScripts` would allow".
8. **D26 (seconds = the app's `ask_timeout`) cannot pass through the contract.**
   - Where: D26 CONTEXT:397; `Decision` and `Toolbox::new` at :303-305; AC-16.f :162.
   - `Decision::Timeout` is a unit variant and `Toolbox::new` takes no timeout, so the Toolbox can only report `PERMISSION_TIMEOUT` (45).
   - Fix: either `Decision::Timeout { seconds: u64 }`, or drop D26 and pin `seconds = "45"` everywhere.
9. **AC-04.b (`^[0-9a-f]{32}$`, random) is not an L3 property.**
   - `Dispatcher` takes `new_session_id` and the T5 test injects a counter, so a T5 red test for it is tautological.
   - No contract names the ring generator in mcp-server.
   - Fix: add a contract item (e.g. `pub fn session_id() -> String`, 16 bytes from `SystemRandom`, lowercase hex) and move AC-04.b to T6. T5 keeps "the id returned by the closure is echoed".
10. **T6 lists AC-06.b, but "server A" uses Toolbox X** (CONTEXT:38, :118; PLAN:26). At T6, `Toolbox::list` is still `todo!()`, so the test cannot go green after T6.
    - Fix: name a fixture A′ = `McpServer` over a fake `Tools` that lists the 4 names (for T6), or move AC-06.b to T7.
11. **Legacy over `serve_lines` is undefined.**
    - AC-22.b (CLI fallback) sends `initialize 2025-06-18` then `tools/list` with no session id. Over HTTP that returns 400 (AC-04.c).
    - No clause or contract says that a line stream is one implicit session (version taken from `initialize`, the `structuredContent` rule, batch).
    - AC-06.a is modern only, and T5 has no `serve_lines` clause.
    - Fix: add AC-06.c (legacy over lines) to T5.
12. **`bridge_blocking(input: impl BufRead, output: impl Write)` lacks `Send`** (CONTEXT:307). AC-21.f needs `notifications/cancelled` to be read while a POST is in flight, which needs a reader thread.
    - Fix: `impl BufRead + Send`, `impl Write + Send`, as in `serve_stdio_blocking`.
13. **The AC-24 row and AC-24.h disagree** (CONTEXT:72 vs :206). The row says "9 ask chờ → ask thứ 9 Busy"; the clause says "ask thứ 10 (pending thứ 9)". With `MAX_PENDING_ASKS = 8`, the clause is right. Fix the row.
14. **The Notifier seam is unnamed** (AC-24.i CONTEXT:207; › App :309). The only injection point is `AppState.monitors.set_notifier` (`monitors.rs:70`, used by `run_ipc/monitors/fixture.rs:136`).
    - Fix: state in the contract that `AppAsker` notifies through the monitors' notifier and decides "app not focused" with `windows::any_focused`.
15. **The rule `rust-feature-crates.md:9` says L5 "May depend on `engine` and L0–L2".** That contradicts the new edge `mcp-server → mcp` (L3). The › Pin contract (CONTEXT:314) only updates the description and scope.
    - Fix: amend that line (allow `mcp` for `mcp-server`) in T3, and add it to AC-33.d.
16. **AC-13.d "trang đầu 200 nút" is undefined for a nested tree** (CONTEXT:148). Collection `Many` is one top-level node with 450 children.
    - Fix: define the count, e.g. pre-order nodes including containers, with ancestors repeated on each page, or flat nodes with a `parent` id.

## P3: lower priority

17. **D1 and D8 differ from the contract.**
    - D1 (CONTEXT:372) has `Tools::call -> BoxFuture<ToolResult>`, without `Result<…, CallError>`.
    - D8 (:379) `PermissionAsk` has no `method` and `ask` takes no `cancel`.
    - Align them, since red specs may carry the Decisions.
18. **The tested Fluent keys have no en text:**
    - `assistant-mcp-col-*` (AC-27.a headers), `assistant-mcp-ask-workspace`/`-environment`;
    - `settings-assistant-mcp-enabled/-port/-token/-reset-confirm`;
    - `cli-mcp-about/-path/-env`.

    Also say that `assistant-mcp-address` gets `port` as a string (precedent `MockServerList.svelte:44`); otherwise Fluent renders `7,731`.
19. **AC-26.e says "đúng `revision`"** (CONTEXT:216), but the IPC argument is `expectedRevision` (`bindings.ts:83`).
20. **Undefined behaviour:**
    - `kind_unsupported` args for a folder id (AC-14.d) — there is no `RequestKind` to name.
    - An unknown `environment` name in `get_request`/`send_request`.
    - What `sendrook mcp --env` does (no clause covers it).
    - The CLI machine store when `SENDROOK_SECRET_STORE=file`.
21. **AC-22.f's cwd `<W>/Shop` does not exist.** Collections live in `<W>/collections/<slug>` (`workspace/lib.rs:41`). Say the test creates the subfolder, or use `<W>/collections`.
22. **Fixture and clock details:**
    - AC-20.d's paused clock only works if the implementation reads `tokio::time::Instant`; say so.
    - Fixture X and A (CONTEXT:38) must share one `Arc<Activity>`, or AC-19 rows never reach `McpServer::activity()`.
23. **Clause ownership and size:**
    - AC-18.d (TCP close cancels) has no task-level owner, although T6's contract describes the behaviour.
    - T6 carries about 27 clauses, T7 17 and T11 16, all over the ~15 red cap. Split them now (e.g. T6 by `listen`/`token`/`service`).
24. **Output shapes:** `MaskedSend.headers: Vec<(String,String)>` serializes as pairs, while `get_request` uses `[{name, value}]`. Unify them, and list the `MaskedRequest` derives (AC-14.a serializes it).
