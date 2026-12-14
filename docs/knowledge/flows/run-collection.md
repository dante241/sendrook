# Flow: run a collection

`Engine::run_collection(target, RunOptions, progress, cancel) -> Result<RunReport, EngineError>` (`crates/engine/src/run.rs`) sends every request of the saved tree under a target, in tree order, once per iteration, each through the same `Engine::run` as a single send ([send-request.md](send-request.md)); there is no second send path. Callers: CLI `sendrook run` (`crates/cli/src/run.rs`, through `Engine::run_collection_blocking`) and the app's Runner window (`run_start` in `app/src-tauri/src/commands/run.rs`, async `run_collection` on the Tauri runtime; [GUI](#gui-runner-window)). Types: [modules/model.md](../modules/model.md#collection-runs-runrs). Reporters: `sendrook_engine::report` ([modules/engine.md](../modules/engine.md#collection-runner--reports)). CLI shape: [modules/cli.md](../modules/cli.md).

```mermaid
sequenceDiagram
  participant CLI as sendrook run (cli/src/run.rs)
  participant T as std thread (scope)
  participant E as Engine (engine runtime)
  participant S as Engine::run (send.rs)
  CLI->>CLI: cancel_on_ctrlc() first (before engine, open, unlock)
  CLI->>E: prepare: cli_engine(path/sendrook.yaml) → open_run_path(path) → secret_unlock_blocking? → find_environment_blocking(--env) → load_run_data(--data) → RunOptions
  CLI->>T: spawn run_collection_blocking(target, options, progress, cancel)
  T->>E: handle.block_on(run_collection)
  E->>E: iterations == Some(0) → Err run.iterations_invalid
  E->>E: plan: tree order → in target → --folder filter → requests pick → environment check → trust gate (Ask only, once)
  E-->>CLI: RunEvent::Started{total = iterations × requests}
  loop each iteration (data row i, last row repeated)
    loop each request of the plan
      E->>E: delay (not before the first send): select! sleep(delay_ms) | cancel.cancelled()
      E-->>CLI: RequestStarted{iteration, index, request_id, name}
      E->>S: run(id, SendContext{data: row, iteration: Some(IterationInfo{index, count}), ..options.context}, cancel.child_token(), tab: None, &mut Ran)
      S-->>E: ExecutionResult / EngineError
      E->>E: send_item: redact_exchange + re-scrub tests/logs/warnings, discard(response), outcome
      E-->>CLI: RequestDone{iteration, index, item}
      E->>E: stop error → report.error, halt · stop_on_failure && outcome != passed → stopped, halt
    end
    E-->>CLI: IterationDone{iteration} (every iteration kept in the report, halted ones too)
  end
  E-->>CLI: Finished{totals, cancelled}; Ok(RunReport)
  CLI->>CLI: print (human) or report::run_json (json) → write_reports → exit code
```

## Steps
1. **Target** (`Engine::open_run_path`): a directory holding `MANIFEST` (`sendrook.yaml`) opens that workspace and returns `RunTarget::Workspace`; anything else goes to `open_item_path` (`.req.yaml`, a directory with `_collection.yaml` / `_folder.yaml`) → `RunTarget::Item(id)`; `export.not_an_item` from there becomes `run.not_a_target {path}`.
2. **Plan** (`Engine::plan`, every check that must fail before the first send → `Err`):
   - `tree(ws)`: every collection (in `ws.collections` order), then its folders and requests depth-first in model order (`order:` of the YAML files, see [modules/workspace.md](../modules/workspace.md)); each `Node` carries `ancestors` and `path` = `"<collection> / <folder…> / <request>"`. Unknown target id → `engine.not_found`.
   - `RunOptions.folders`: each name is trimmed and compared case-insensitively with every folder at any depth inside the target; no match → `run.folder_not_found {name}`; requests under any matched folder are kept, tree order unchanged.
   - `RunOptions.requests`: picked from what the folder filter left, in the caller's order, duplicates dropped; an id outside → `run.request_not_in_target {id}`.
   - Environment: `EnvironmentSelection::Active` → `active_env`, `Id` must exist (`env.not_found`), so a deleted environment fails before any send. `RunReport.environment` = its name.
   - Trust: only with `UntrustedScripts::Ask` — `Blocks::of` over every request and its `chain::plan` dependencies, summed, one `gate(.., Ask)` → `workspace.trust_required`. `Skip` / `Run` are decided per send inside `Engine::run` (each item then carries `script.skipped_untrusted` under `Skip`).
3. **Iterations** (Newman-like): `iterations` or the number of data rows or 1; iteration `i` takes row `min(i, rows - 1)`; no data file → empty row. The row goes to `SendContext.data` (template layer `data`: wins over `overrides`/`--var`, loses to script locals) and to `pm.iterationData`; `SendContext.iteration` feeds `pm.info.iteration` / `iterationCount` ([modules/script.md](../modules/script.md)).
4. **Each send** (`send_item`): `Engine::run(.., tab: None, ..)` resolves the request like any send (`current`: a session draft wins; the CLI has none) → no history entry, no response snapshot; the console still records it. Script writes to collection/globals (and environment with `script_writes_in_memory`) live in the session `ScriptOverlay`, so later requests and iterations see them; `pm.variables` locals reset per send. The chain cache is shared too (a later request reads an earlier one's response). Dependencies are sent inside `run` and are not items; their tests are not counted.
5. **Item** (`RunItem`): completed → method/url/headers from `redact_exchange` (`Ran.secrets` + sensitive names), `status`, `reason`, `elapsed_us = timing.total`, `timing`, `sent`; `tests` = script tests then assertion-row results (`source: assertion`, [send-request.md](send-request.md)); tests (via `assertions::mask_test`), logs and warnings scrubbed again with the secrets the exchange taught (`Set-Cookie` values); then `discard(response)` deletes spill files — no body in any report. `Err` → `error` = scrubbed `Diagnostic`, URL masked by `console_redact::url`. `outcome`: `error` (send failed, or a `script.error|timeout|memory` warning with `phase = test`) > `failed` (any failed test) > `passed`.
6. **Stop rules**: `EngineError::Strict`, `PromptRequired`, `Secret(Locked)` (`stops_run`) end the run with `report.error` and `Ok`; any other request error is recorded and the run goes on. `stop_on_failure` (`--bail`) stops after the first item that is not `passed` (`report.stopped`). Cancel (during a delay, a send, or the last post-response phase) → `report.cancelled`; a cancelled send makes no item.
   WebSocket, SSE, gRPC, MCP and Socket.IO requests and GraphQL subscriptions (`send::skipped_kind`; `kind` arg `graphql_subscription`) are planned but never sent: each becomes a `RunItem` with nothing sent and one `run.kind_skipped {kind}` warning (`skipped_item`), not counted in `requests`; the Runner shows it as "Skipped" (`runner-item-skipped`) and JUnit as `<skipped>`. They are left out of the trust gate (`sendable`).
7. **Totals**: `requests/passed/failed/errors` per item, `tests/tests_passed/tests_failed` per test result, `skipped = planned − requests` (bail, stop, cancel). Empty target → `Ok` with 0 items.
8. **Output** (CLI): human mode prints `cli-run-iteration` (only when count > 1), `cli-run-item` / `cli-run-item-error` + test lines on stdout, warnings/errors on stderr (`error[<code>]`), then `cli-run-summary`; `--format json` prints only `report::run_json(&report)` (or `run_error_json` for an `Err`) on stdout.
9. **Reports** (`write_reports` → `report::write_run_report(report, kind, path, t)`): JUnit when `--reporter junit` or `--reporter-junit-export`, JSON and HTML likewise (`--reporter junit,json,html`, `--reporter-{json,html}-export`); HTML is labelled in the `--lang` language; default path `report::default_report_path("sendrook-reports", target name, started_unix_ms, kind)` = `<slug>-<YYYYMMDD-HHMMSS UTC>.{xml,json,html}`; parent folders created; written after bail/cancel too, never after an `Err` before the run. Write failure → `error[cli.io]`, exit 2. In CI the GitHub Action runs exactly this with all three reports ([github-action.md](github-action.md)).
10. **Exit** (`EXIT_*` in `cli/src/run.rs`): 130 cancelled (wins) · 2 setup `Err`, `report.error`, any item error or a report write failure · 1 only failed tests · 0 otherwise. Clap usage errors are also 2 (`--iterations 0` is refused by clap).

## GUI (Runner window)
Same engine run, different front: shell [modules/app.md](../modules/app.md#runner-window), UI [modules/ui.md](../modules/ui.md#runner-window).

```mermaid
sequenceDiagram
  participant UI as RunnerWindow (stores/run.ts)
  participant A as commands/run.rs
  participant E as Engine
  UI->>A: window_open_runner(target) from main (palette ⇧⌘R, sidebar ctx-run, Request menu) → runner-<ULID> (?view=runner&target=…) or runner://target to the open one
  UI->>A: run_plan(target) → RunPlan{target_path, items}; workspace_dirty; env_list
  UI->>A: run_data_load(path)? → RunDataPreview
  UI->>UI: listenWindow(run://<run_id>) first
  UI->>A: run_start(run_id, target, RunStartOptions{environment, iterations, delay_ms, stop_on_failure, requests (ticked, user order), data_path, prompt_answers, remember})
  A->>A: reserve_run (run.busy) → load data → prompt_answers → RunOptions{untrusted_scripts: Ask, requests: Some, iterations: Some}
  A->>E: run_preflight(target, options) → Err template.prompt_required / workspace.trust_required / env.not_found / … (no event, slot freed)
  A-->>UI: Err → TrustAlert or PromptVariablesDialog → run_start again with a new run_id
  A->>E: spawn run_collection(target, options, tx, cancel)
  E-->>A: RunEvent over mpsc → emit_to(caller) run://<run_id> RunProgress::Event(Started / RequestStarted / RequestDone / IterationDone / Finished)
  E-->>A: Ok(RunReport) / Err
  A-->>UI: end_run (report kept as last) → RunProgress::Completed(report) / Failed(ErrorInfo)
  UI->>A: run_cancel (Stop / retarget) · Export ▾ (JUnit / JSON / HTML) → run_report_name + save dialog + run_export(kind, path) → write_run_report(.., Translator::new(Engine::user_lang))
```
- The GUI always sends an explicit `requests` list (ticked rows in the user's order) and `iterations`; `folders` is empty. The CLI line in the setup (`ciCommand`) reproduces the run only when the whole target runs in tree order (`runner-ci-subset-note` otherwise).
- Drafts: a GUI run sends session drafts (`current`), which the CLI never sees; the setup lists drafted requests and offers Save All.
- Trust: `run_preflight` raises `workspace.trust_required` for the requests and their chain dependencies before anything is sent; after Trust the second `run_start` passes the gate inside `run_collection` too.
- Export with no path writes `<workspace root>/sendrook-reports/<name>`, the CLI's default folder; the save dialog suggests `run_report_name`. An HTML export is labelled in the settings `language` (else the system locale) via `Engine::user_lang`.

## Want to change X → touch
| Want | Change |
|---|---|
| New run option | `RunOptions` (model, specta) → `Engine::plan` (if it must fail before sending) or the loop in `run_collection` → `RunReport` field if it shows → `RunArgs` + `prepare` + `cli-run-*` help in `cli.ftl` en + vi |
| New field per item | `RunItem` (model) → `send_item` (scrub it with `secrets`) → `run_junit` if JUnit shows it → `model_serde` pins |
| New progress event | `RunEvent` variant (model) → `emit` in `run_collection` → CLI event loop in `run` (`cli/src/run.rs`) → `onProgress` in `app/ui/src/lib/stores/run.ts` |
| New pre-run question in the GUI | check in `Engine::run_preflight` (returns before any send) → coded error → handled in `start` (`stores/run.ts`) |
| New error that stops the run | `stops_run` in `run.rs` (only for errors no later send can escape) |
| New report format | `ReportKind` + renderer in `report.rs` (text built in the engine) → `Reporter` + `write_reports` in the CLI |
| New data file format | `load_run_data` (choose by extension) → `run.data_*` codes |
| Change exit mapping | the `if` chain at the end of `run` in `cli/src/run.rs` + `cli-run-about` text |

## Traps
- `Engine::run_collection` must be driven on the engine runtime: the CLI's own `block_on` (`cli/src/main.rs`) polls futures outside any reactor, so `tokio::time::sleep` of the delay would panic "no reactor running". The CLI calls `run_collection_blocking` (`self.handle.block_on`) on a scoped std thread and reads events with `Receiver::blocking_recv` on the CLI thread; both blocking wrappers refuse to run inside a runtime (`engine.blocking_in_async`).
- The runner passes `tab: None`, which is what keeps runs out of history; giving runs a tab id would record every iteration.
- `redact_exchange` learns secret values from the response (`Set-Cookie`); anything the post-response script produced (tests, logs, warnings) must be scrubbed after it, not before.
- `progress` is best effort (`emit` ignores a dropped receiver); never make the run depend on a listener.
- Handler order: `cancel_on_ctrlc()` must stay the first call of `run`, before the engine and the workspace open, or an early Ctrl-C kills the process instead of exiting 130.
- An iteration that halts (bail, cancel, run-stopping error) before its first item is not pushed to `report.iterations` (a cancel in the delay before an iteration's first request drops that iteration); every pushed iteration, halted ones included, gets its `IterationDone` before `Finished`, so the `IterationDone` indexes always equal `report.iterations[].index`. A target with 0 requests still gives one empty, non-halted iteration.
- `Engine::run_plan(target)` lists what a run would send (same `select` as the run: tree order, draft method) plus `target_path`, the target on disk relative to the root (`.`, the collection/folder directory, the `.req.yaml`), which `sendrook run <target_path>` opens. `Engine::run_preflight(&target, &options)` (GUI only) sends nothing: target/env → `template.prompt_required` with the prompts of every selected request and its dependencies (data of the first row covers same-named prompts) → the `Ask` trust gate. `run_collection` never calls it: a prompt mid-run stays an item error.
- `report::write_run_report` writes JUnit / JSON (`run_json` + newline) / HTML (`run_html`: one self-contained file, strict CSP, no script), creating parent folders; a failure is `run.report_write {path, message}`, which the CLI prints as `error[cli.io]` (exit 2).

## Verify
- Engine: `cargo test -p sendrook-engine --test runner` (modules `targets`, `flow`, `iterations`, `events`, `errors`, `safety`, `data_scope`, `run_data`, `plan`, `preflight`, `report_json`, `report_junit`, `report_send`, `report_write`, `report_html`; one topic: `--test runner flow::`, several: `--test runner -- flow:: events::`).
- CLI: `cargo test -p sendrook-cli --test run_cli` (`run`, `exit`, `reports`, `assertions` (assertion rows in human/JSON/JUnit output and exit 1), `report_io` (unwritable report → `cli.io`, exit 2), `html` (`--reporter html`, `--reporter-html-export`, `--lang vi`); reuses the `shop-api` workspace + recording server of `acceptance_m5a/m5b`).
- Acceptance: `cargo test -p sendrook-engine --features acceptance --test acceptance_m5a m5b::`, same for `sendrook-cli` and `sendrook-script`; GUI runner + assertions in runs: `m5c::` in `sendrook-engine`, `sendrook-cli`, `sendrook-app`; HTML reports + export: `m6a::` in the same three.
- GUI: `cargo test -p sendrook-app --test run_ipc`; `pnpm -C app/ui test src/lib/components/runner`; `pnpm -C app/ui test:acceptance tests/acceptance/m5c tests/acceptance/m6a`.
