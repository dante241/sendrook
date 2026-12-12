# M5C-runner-gui — discuss (autonomous)

Inputs: `research/scout-ui.md` (UI Q1–Q8), `research/scout-engine.md` (engine Q1–Q11), PROJECT Key Decisions (user rows: split M5 into A/B/C with a cap of about 40 AC per phase, Postman-like behaviour AR-31/AR-90, trust AR-82, i18n from day one), REQUIREMENTS UC20/UC47, ROADMAP M5C + "M5C export (dự kiến)", ARCHITECTURE AR-30/33/52/82/83/120–126, M5A D23/D26 + deferred rows 295–297, M5B D1/D7/D10/D13/D16/D19/D33 + D40.
Code fact checked: `drafts::current` (draft wins) is used by `send.rs:252,356` and `run.rs:490`. The shipped `run_collection` already sends drafts; the CLI has no session, so M5B's D1 "saved only" was never implemented. Only the wording says so.

## Decisions

### Runner window (UC20 GUI)
- **D1 Drafts in a GUI run** (UI Q1 / engine Q10; conflicts with M5B D1 "saved only")
  - Decision: the run sends what the tabs show (the session draft wins), with no engine flag. Before Run, the window shows "N requests have unsaved changes — the run uses them", taken from `dirty_requests` filtered to the target. Each edited row in the run-order list gets a dot, and the notice has a **Save All** action. The CLI does not change (no drafts there).
  - Reason: this is the one path ⌘↵, chaining and `run_collection` already take (AR-30). Saved-only would thread a flag through `current` at 4 or more call sites and through `RunOptions`/`SendContext` literals. After Save All the report can be reproduced. It rewords M5B D1, which was auto-decided and is pending user review, so it is listed under NEEDS-CONFIRM.
  - (auto-decided via discuss)
- **D2 Number of Runner windows** (UI Q2)
  - Decision: one Runner window per workspace engine, label `runner-<ULID>`. The label must never start with `workspace-`, or `is_main` would match it.
  - Opening on another target retargets the window when it is idle. While it is running, the window asks "Stop the current run and run X?".
  - Reason: state stays `runs[label]`, the same as the single-instance Settings/Workspaces windows, and the window binds to the caller's engine, not `idle`.
  - (auto-decided via discuss)
- **D3 `IterationDone`** (UI Q3 / engine Q9 / D40 leftover)
  - Decision: an iteration that halted with 0 items is not pushed. `IterationDone{iteration}` is emitted for every pushed iteration, halted ones included, before `Finished`.
  - Invariant: the set of `IterationDone` events equals `report.iterations`. Update the `runner` `events::`/`flow::` pins and the trap line in `flows/run-collection.md`.
  - Reason: one contract closes iteration groups the same way for GUI and CLI on bail, cancel and error.
  - (auto-decided via discuss)
- **D4 Report storage for Export / Run Again** (UI Q4)
  - Decision: the app keeps `last: Option<RunReport>` (already masked) per runner label in `Windows.runs`. `run_export(kind, path)` writes that report. `release(label)` cancels the run and drops the slot.
  - Reason: no large payload goes back over IPC, and a report coming from the webview is never trusted.
  - (auto-decided via discuss)
- **D5 Data file** (UI Q5)
  - Decision: `run_data_load(path)` (via `spawn_blocking`) returns the preview "name · N rows". `run_start` carries `data_path`, and Rust re-reads the file at start through `load_run_data`.
  - Reason: same `run.data_*` errors as the CLI, and Run Again picks up an edited file.
  - (auto-decided via discuss)
- **D6 HTML export / `--reporter html`** (UI Q6)
  - Decision: hide "HTML report" in `Export ▾` and leave `html` out of the CI line. The fidelity pairs mask the `,html` text with `phase: "M6"`.
  - Reason: HTML reports belong to M6. A disabled item that never turns on is noise.
  - (auto-decided via discuss)
- **D7 Open Request** (UI Q7)
  - Decision: send a new targeted event `request://open {id}` to `last_main` of the same engine (through `labels_of(engine)`) and focus that window. When no main window shows that engine, fall back to `window_open(Request)`.
  - Reason: `window_run_command` carries no id, and a new window every time would be wrong UX.
  - (auto-decided via discuss)
- **D8 Trust and prompt variables before a run** (UI Q8)
  - Decision: `run_start` returns `workspace.trust_required` / `template.prompt_required` before any event (M5B D32: one trust gate per run). The runner reuses `dialogs/Trust` and the PromptVars sheet, then reruns. The commands for both go into `capabilities/runner.json`.
  - Reason: same flow as Send (AR-82), with no second pre-check logic.
  - (auto-decided via discuss)
- **D9 IPC contract**
  - Commands, all in `commands/run.rs` except the first, which sits in `window.rs`:
    - `window_open_runner(target)`
    - `run_plan(target) -> Vec<RunPlanItem{id,name,method,path}>`, backed by a new public `Engine::run_plan` (logic stays in the engine, not a UI flattening of the tree)
    - `run_data_load`
    - `run_start(target, {environment, iterations, delay_ms, stop_on_failure, requests, data_path?}) -> run_id`, with `SendContext` built in Rust
    - `run_cancel`
    - `run_export`
  - Progress: the engine's mpsc (AR-52) is pumped to `emit_to(label, "run://<id>", RunProgress::{Event, Completed(RunReport), Failed(ErrorInfo)})`. Register it with `.typ::<RunProgress>()`. Runs never get a tab id, so they stay out of history (M5B D7).
  - Report writing: the CLI's private `write_reports` moves to `sendrook_engine::report::write_run_report`, shared by the CLI and `run_export`.
  - Reason: follows the knowledge recipe "New IPC command" and the rule that logic lives in the engine.
  - (auto-decided via discuss)
- **D10 Busy run**
  - Decision: one run per Runner window. While a run is going, the **Run Again** button turns into **Stop**, and a second `run_start` returns the new error `run.busy` (`errors.ftl` en/vi).
  - Reason: a simple, explicit rule with no hidden cancel.
  - (auto-decided via discuss)
- **D11 Ways into the Runner**
  - Decision: three entry points:
    - `CommandId 'run-collection'` "Run Collection…" ⇧⌘R in the palette, targeting the selected node (a request maps to its parent).
    - Sidebar `ctx-run` on collection and folder rows, labelled "Run Folder…" or "Run Collection…", disabled with "(no requests)" when the subtree is empty.
    - Request menu item "Run Folder…" ⇧⌘R (`MenuLabels` + `menu.ftl`).
  - Reason: these are exactly what the mockups show (Main menu, CommandPalette, DSComponents). There is no sidebar button (UI-HANDOFF §9).
  - (auto-decided via discuss)
- **D12 Native menus while the Runner is focused**
  - Decision: request-scoped commands (Send, Save, …) are ignored. App-level commands (New Request, Open Workspace, Settings…) are forwarded with `window_run_command` to the main window of that engine. ⌘W closes the Runner.
  - Reason: `menu://command` goes to the focused window, which must not act on a request it does not show.
  - (auto-decided via discuss)
- **D13 Run-order list state**
  - Decision: drag order and checkboxes live only for the life of the window (not persisted). On `workspace://changed` the user's order and choices are kept, new requests are appended checked, and deleted ones are dropped.
  - Reason: there is no artboard or UC for saved run presets. Persisting would add a workspace format field.
  - (auto-decided via discuss)
- **D14 CI hint**
  - Decision: generated from the current settings: `sendrook run <target path relative to the workspace root, "." for a workspace> [--env <name>] [--iterations N] [--delay-request ms] [--data <file>] [--bail] --reporter junit,json`.
  - When the checked or ordered subset differs from the full tree order, a caption says the CLI runs every request in tree order, because the CLI has no request-subset flag.
  - Reason: the line must be a command that really works (UC21).
  - (auto-decided via discuss)
- **D15 States the artboard does not draw**
  - Decision: the UI defines:
    - **empty:** the setup is shown and the results area shows "Run to see results".
    - **running:** progress from `Started.total`/`RequestStarted`; the row being sent has a spinner; Stop.
    - **cancelled / stopped:** a banner with the reason.
    - **not run:** requests left over from `request_ids` are shown dimmed as "not run" (M5B D16).
    - **item error:** the `Diagnostic` is shown in place of the status.
    - **Failed filter with nothing failed:** an empty state.
    - **data-file errors and `report.error`:** shown in the existing error card.
  - Every string goes in a new `locales/{en,vi}/runner.ftl` (AR-121/122).
  - (auto-decided via discuss)
- **D16 Show Sent Request**
  - Decision: a sheet that shows `RunItem.sent` (already masked, AR-33/83) through a small adapter, never a body. The run history row stays in M6 (M5B D7: the runner writes no history).
  - Reason: `RunItem` carries no body by design (M5B D35).
  - (auto-decided via discuss)
- **D17 Trusted workspaces in Settings › Security** (deferred from M5A D26 and M5B UC48 row)
  - Decision: in scope. Add the table (name, root, Revoke) on the existing `UserSettings.trusted_workspaces` / `set_workspace_trust`, following the Settings artboard.
  - Reason: two earlier phases pointed this debt at M5C. It is about 1 AC with no engine work.
  - (auto-decided via discuss)

### No-code assertions (UC47)
- **D18 Data model** (engine Q1)
  - Decision: `Request.assertions: Vec<Assertion>`, `#[serde(default, skip_serializing_if = "Vec::is_empty")]`, request level only.
    - `Assertion {target: AssertTarget, op: AssertOp, expected: String, enabled, extra}`
    - `AssertTarget`: `Status | Header{name} | ResponseTime | JsonPath{path} | Schema{path} | OpenApi{path}`
    - `AssertOp`: `eq|ne|gt|lt|contains|matches`
    - `RequestEdit::Assertions`
  - Count the `Request {..}` literals before the red tests (about 60).
  - Reason: parity with Postman and Bruno, and no `ItemConfig`/`vars_revision` work.
  - (auto-decided via discuss)
- **D19 Where assertions are evaluated** (engine §2)
  - Decision: in `send_one` (the only send path, AR-30), in the Completed arm after the post-response script and **outside** `if let Some(r) = scripted`. They also run on untrusted workspaces, because they are data, not code: linear regex, pure JSONPath, no network loader.
  - Not counted in `Blocks::of` or the trust census. Skipped for chain dependencies. The body is read once (`head`); over 8 MiB, JSONPath and schema rows fail with `assert.body_too_large`.
  - Reason: assertions reach the tab, history, `RunItem`, JUnit, JSON and the CLI with no reporter change.
  - (auto-decided via discuss)
- **D20 OpenAPI source** (engine Q2)
  - Decision: the row carries the path: `Schema{path}` or `OpenApi{path}`, relative to the workspace and read through the path guard (`send::checked`/`real_path`).
    - OpenAPI 3.0 and 3.1 only (3.0 goes through a `nullable` rewrite). Swagger 2.0 fails with `assert.spec_unsupported`.
    - Operations are picked by method + path template + status (`404` → `4XX` → `default`) + media type.
    - The crate is `boon` 0.6, with a `UrlLoader` that reads `file:` URLs inside the root only.
    - A compiled-schema cache sits on `Engine`, keyed by (canonical path, mtime, len).
  - Reason: no container changes. "OpenAPI của collection" is the collection's own spec file. M9 can add `Collection.api_spec` as a default later.
  - (auto-decided via discuss)
- **D21 JSON Schema crate**
  - Decision: `boon` (MIT OR Apache-2.0, drafts 4 to 2020-12, no network). `jsonschema` is out, because its default features pull aws-lc-rs, which `deny.toml` bans.
  - Check `cargo deny` and the engine `layering.rs` dependency pins in the plan.
  - (auto-decided via discuss)
- **D22 Assertion name and failure text** (engine Q3, resolved against AR-120)
  - Name: built from the row **as written**, as a stable canonical identifier with no secret values (`Status == 200`, `$.json.roles contains "admin"`, `Response time < 1000 ms`). It is the JUnit `testcase` name and must stay the same across locales.
  - Failure: add `TestResult.reason: Option<Diagnostic>` (`serde(default, skip_if_none)`). Codes:
    - `assert.mismatch{actual,op,expected}`
    - `assert.no_match{path}`
    - `assert.header_missing{name}`
    - `assert.not_a_number{value}`
    - `assert.invalid_regex{pattern}`
    - `assert.schema_invalid{errors}`
    - `assert.no_operation{method,path,status}`
    - `assert.spec_unsupported`
    - `assert.file{path}`
    - `assert.body_too_large`
  - `error` keeps the English fallback (`expected 200, got 404`) for the CLI, JUnit and JSON. The UI translates `reason` (`errors.ftl` en/vi plus `ERROR_CODES`).
  - Reason: AR-120 forbids UI text produced by the core. Script `pm.expect` messages stay user text.
  - (auto-decided via discuss)
- **D23 `{{var}}` in Expected** (engine Q4)
  - Decision: interpolated with the send's scopes, including the data row. The name keeps the template text. `reason` args and `error` are masked with `known` (secrets + `Set-Cookie`), and `run::send_item` scrubs them again.
  - Reason: Postman/Bruno habit. Data-driven runs need `{{expected_status}}`.
  - (auto-decided via discuss)
- **D24 Operators** (engine Q5)
  - Decision: exactly the six in UC47. The UI Check pop-up shows `== != > < contains matches`, and YAML stores the words. Schema and OpenAPI rows have a fixed check "is valid" and an empty Expected.
  - Semantics follow scout-engine §3:
    - JSONPath with 0 nodes fails; with more than one node it is treated as an array.
    - Expected is parsed as a JSON literal, falling back to a string.
    - `> <` work on numbers only.
    - Headers are case-insensitive, first match.
    - Response time is in ms.
  - (auto-decided via discuss)
- **D25 Format version** (engine Q6)
  - Decision: `ASSERTIONS_FORMAT_VERSION = 6`, raised only when a request has assertions (`uses_assertions` in workspace `save`), the same as the scripts rule.
  - Reason: an older CLI would otherwise skip assertions without a word and report CI green.
  - (auto-decided via discuss)
- **D26 Bruno `assert` mapping** (engine Q7)
  - Decision: map it now. `res.status`, `res.responseTime`, `res.headers.<n>` and `res.body.<path>` become targets, and `eq neq gt lt contains matches` become our ops. `~` marks a disabled row.
  - Other Bruno operators stay in `extra.bruno.assert` with the new warning `import.assertion_kept{location,operator}`. Update `ac01_i`.
  - Reason: cheap, removes a `block_kept` loss, and gives the demo real data.
  - (auto-decided via discuss)
- **D27 Export** (engine Q8)
  - Decision: Postman, HAR and OpenAPI exports drop assertions, with a warning `export.assertions_dropped{location}` for each request that had any (rule "every skipped item has a warning"). Generating `pm.test` code is out of scope.
  - (auto-decided via discuss)
- **D28 Assertion editor UI**
  - Decision: an "Assertions (no code)" section under the script editor in the **request** Scripts tab only (hidden in folder/collection settings).
  - It uses `KvTable` row style: toggle, Target pop-up plus a parameter field (header name / JSONPath / file with Choose…), Check pop-up, Expected field, add row, delete, drag.
  - Results appear in the existing Tests tab with Source = Assertion (M5A D23).
  - Reason: the mockup is static; this reuses the existing kit.
  - (auto-decided via discuss)
- **D29 `send` exit code with failed tests/assertions** (engine Q11 / M5B D10)
  - Decision: keep `send` at exit 0 when tests fail (M5A AC-15.h, verified).
  - CI gets failing assertions through `sendrook run` (exit 1) and through `send --format json` `tests[].passed` (UC47 "chạy được trong CLI").
  - Reason: this does not reverse a verified decision. Changing the exit code is a breaking CLI change and needs the user. **NEEDS-CONFIRM**.
  - (auto-decided via discuss)

### Fidelity and gates
- **D30 Runner fidelity**
  - Decision: new refs `refs/Runner.png` and `refs/RunnerDark.png` (added to `render-refs.sh`). Pairs `runner-light` and `runner-dark`, `frame: desk` (1440×900 board; window box from `compare.py --frame`), regions per D64:
    - setup sidebar
    - toolbar
    - summary bar
    - results table
    - detail card
  - Masks: native chrome (menu bar, traffic lights) and the `,html` CI text (`phase: "M6"`, D6).
  - Fixture data = the mockup's (Team API, 3 iterations, iteration 2 expanded, `GET Get order` 404 selected).
  - AC: each pair meets D45: **≥ 98 % of pixels within 16/255 AND block SSIM ≥ 0.95**. These are the same values `tools/fidelity/README.md` and M4R/M5A AC-25 use.
  - Capture with headless Chrome only (WebKit cannot reach the gate).
  - (auto-decided via discuss)
- **D31 ScriptsTests fidelity**
  - Decision: remove the `phase: "M5C"` mask (248, 287, 614×127, D26 M5A) from `scripts-tests-light`. That area is then scored inside the request-pane region with the artboard's three rows (Status == 200, Response time < 1000 ms, `$.json.roles` contains "admin"), and the pair still meets D45.
  - No new mask with `phase: "M5C"` may remain anywhere in `screens.json`.
  - There is no dark artboard for that screen.
  - (auto-decided via discuss)
- **D32 Responsive gate**
  - Decision: add `runner` (light, plus Vietnamese) and the assertion table to `responsive.js` at 1024×700, 1285×810 and 1600×1000, with 0 findings. Long names end in `…`, nothing overlaps, there is no horizontal scroll, and the Runner window's min size is 820×520.
  - (auto-decided via discuss)

## Phase split
**Verdict: keep one phase, M5C-runner-gui; do not split.**

Estimated AC (finer than the 25–30 guess):

| Part | Est. AC | Covers |
|---|---|---|
| Runner window | about 16 | opening, setup, live run, cancel/busy, results/filter, detail/open/sent, export, states, trust/prompt, drafts notice, menu bridge + capability contract, i18n, `IterationDone`, 2 fidelity, responsive |
| Assertions | about 14 | model/format, editor, 2 evaluation, untrusted + masking, `reason`/i18n, schema, OpenAPI, path guard/cache, Bruno, export warnings, CLI run/send output, ScriptsTests fidelity, responsive |
| Trusted-workspaces table | 1 | Settings › Security |
| **Total** | **about 31** | |

That is under the user-approved cap of about 40 AC per phase (PROJECT 2026-12-12, row "Tách M5").

Why not split:
- The ROADMAP demo ties both parts together ("Runner … assertion không code chạy cả trong CLI").
- M12 depends on M5C for assertions. A split would add a phase and change M12's dependency for no gain in scheduling, because both parts share `send_one`/`RunItem.tests` and the plan can run them as parallel slices: engine/assertions vs app/runner, touching separate files.

Contingency, used only if `/feature plan` counts more than 40 AC: move D20–D21 (JSON Schema/OpenAPI) out as

`- [ ] **M5D-schema-validation** — Validate response theo JSON Schema/OpenAPI (hàng assertion Schema/OpenApi, boon, cache, path guard). · cần: M5C · UC: UC47 (phần schema)`

M12 would keep `cần: M5C`, and the M5C UC column would read `UC20 (GUI), UC47 (trừ schema)`.

## NEEDS-CONFIRM
1. **D29**: `send` keeps exit 0 when tests or assertions fail (M5B D10 is still open with the user). Switching to 1/2 like `run` is a breaking CLI change.
2. **D1**: the GUI Runner sends the session drafts, with an unsaved notice and Save All. This rewords M5B D1 "chỉ gửi bản đã lưu", which was auto-decided and is pending user review, and which the shipped code never applied.
