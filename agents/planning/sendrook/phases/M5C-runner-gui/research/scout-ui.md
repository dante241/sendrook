I couldn't write `agents/planning/sendrook/phases/M5C-runner-gui/research/scout-ui.md` because this session is read-only and has no file-write tool. The full report is below so it can be pasted into that file as-is. No code was changed.

**Top findings**
- **Runner artboard:** `Runner` / `RunnerDark` (`source/Runner.dc.html`) is a full 1440×900 board that shows the macOS menu bar with Window highlighted. The window has a 300 px setup sidebar and a results pane. The assertion table has no artboard of its own: it is the "Assertions (no code)" block of the Scripts tab in `Main.dc.html` (`ScriptsTests` board). Fidelity already masks it with phase `M5C` on `scripts-tests-light`.
- **Assertions do not exist in the model yet:** only `TestSource::Assertion` and the Source column of `TestsPanel` exist.
- **Ways in:** the mockups show "Run Folder… ⇧⌘R" in the Request menu, "Run Collection…" in the palette, and a disabled "Run Folder… (no requests)" row in the design-system menu. No `CommandId`, menu item or sidebar `ctx-*` entry exists yet, and ⇧⌘R is free.
- **Window pattern:** add a new `WindowKind::Runner`, label `runner-<ULID>`, bound to the caller's **workspace engine**, not the idle one. It needs its own `capabilities/runner.json`, a `?view=runner` route in `main.ts`, and its own entry in `tools/fidelity/render-refs.sh`.
- **Draft trap:** `Engine::run` lets a session draft win. Because the GUI shares the session, a GUI run would send drafts unless something changes, which contradicts M5B D1 ("saved only").
- **Event trap:** `RunEvent::Finished` carries no `RunReport`, so the GUI contract needs a wrapper event, like `ResponseEvent` does for sends.

**Open decisions:** Q1 send drafts or saved versions only · Q2 one Runner window per workspace or per target · Q3 how `IterationDone` behaves on a halted run or a cancel during delay · Q4 does the app keep the report for export, or does the UI send it back · Q5 how the data file reaches the run · Q6 whether HTML export and `--reporter html` are hidden or disabled · Q7 how "Open Request" reaches the main window · Q8 how trust and prompt variables are handled before a run.

---

# M5C research — Runner window UI + Tauri bridge (scout-ui)

Sources: `docs/design/sendrook-ui/UI-HANDOFF.md` §7/§9, `screens/Runner.png`, `RunnerDark.png`, `ScriptsTests.png`, `source/Runner.dc.html`, `Main.dc.html`, `CommandPalette.dc.html`, `DSComponents.dc.html`, `canvas.json`; knowledge pages `modules/app.md`, `modules/ui.md`, `flows/run-collection.md`; code in `app/src-tauri/src/{windows.rs,lib.rs,commands/*}`, `app/ui/src/{main.ts,lib/*}`, `crates/model/src/run.rs`, `crates/engine/src/{run.rs,run_data.rs,report.rs}`; `tools/fidelity/README.md`, `screens.json`; the `ui-fidelity` skill. The codegraph CLI was not available in this session (no shell), so code was located with grep and ranged reads.

## 1. Artboard `Runner` / `RunnerDark`
- **Size:** `canvas.json` gives 1440×900 at board position (3040, 0). The board is a desktop with a 24 px macOS menu bar (Sendrook · File · Edit · View · Request · **Window** highlighted · Help). The window covers roughly x 12–1428, y 34–888 (about 1416×854). Use `frame: desk` in the fidelity pair and get the exact box from `compare.py --frame`.
- **Dark board:** `RunnerDark.dc.html` = `<dc-import name="Runner" dark=true>`. Same layout, `.mac.dark`.
- **Window chrome:** traffic lights in the head of the sidebar (`side-top`), sidebar vibrancy, no title text. This is the same look as `WindowSpec::workspaces` (`traffic_light: Some(TRAFFIC_LIGHT)`).

### Left: `<aside class="side" aria-label="Run setup">`, 300 px wide
1. **Run order list.** Heading `Run order · drag to reorder`, then a `table.tbl` in a rounded box. Each row is a checkbox (aria-label = request name) plus a method badge and the name:
   - checked: `POST Login`, `GET List orders`, `POST Create order`, `GET Get order`
   - unchecked and dimmed: `DEL Cancel order`
   - Drag reorders rows. There is no drag handle in the mockup; the whole row drags.
2. **Settings box** (`.box` > `.frow`):
   - `Environment`: pop-up with a colour dot, options Development / **Staging** / Production / No environment.
   - `Iterations`: mono input, 50 px, value `3`.
   - `Delay`: mono input, 60 px, value `200`, caption `ms`.
   - `Data file`: label plus a small mono line `customers.csv · 3 rows`, button `Choose…`.
   - `Stop on first failure`: switch, off.
3. **CI hint.** Heading `Same run in CI`, then a mono code block (`--bg-3`, 11 px):
   `sendrook run . --env Staging --iterations 3 \` / `  --data customers.csv --reporter junit,json,html`

### Right: `<main class="content">`
- **Toolbar** (`header.tbar`):
  - Title `Run “Team API”` (bold) with subtitle `Finished 23:12 · 4.8 s · 3 iterations`.
  - Segmented control `All` (on) | `Failed 2`; the count is a small `.n` badge.
  - Vertical separator, then a plain pop-up `Export ▾` with items `JUnit XML`, `HTML report`, `JSON results`.
  - Default button with a play icon: `Run Again`.
- **Summary bar** (40 px): `● 31 passed` (ok), `● 2 failed` (err), caption `avg 198 ms`, then on the right a 260×6 bar split ok 94 % / err 6 % (`role=img`, aria `94 percent passed`). The counts are **tests** (11 per iteration × 3 = 33), so they map to `RunTotals.tests_passed` / `tests_failed`.
- **Results table** (`table.tbl`), columns: (mark) | `Request` | `Status` 70 | `Time` 80 | `Tests` 70.
  - Iteration row: ▸/▾ toggle, `Iteration N` (bold 600) plus dimmed data `customer = initech`, an empty status cell, the iteration time `1.5 s`, and tests `11/11` (green) or `9/11` (red).
  - Request row (indented 24 px): ✓ (ok colour) or ✕, method plus name, status `200`, time `182 ms`, tests `3/3`.
  - The selected row (`tr.on`, accent fill) is the failing `GET Get order 404 96 ms 0/2`.
  - Iterations 1 and 3 are collapsed; iteration 2 is expanded.
- **Detail card** under the table (`.box`, margin 14):
  - Head: `Get order · iteration 2` (h2) plus mono line `GET https://staging.cv.local/orders/{{orderId}} → 404 Not Found`, buttons `Open Request` and `Show Sent Request`.
  - One row per failed test: red dot plus the name (`Status == 200`, `$.order.id matches {{orderId}}`) and the reason in mono (`expected 200, got 404`, `path not found`).
  - Console line: `console: [pre-request] orderId = undefined (Create order returned no id for “acme”)`, which comes from `RunItem.script_logs`.

### States the artboard does not draw (the UI must define them)
Before the first run (empty results), while running (progress from `Started.total` and `RequestStarted`, Run Again becomes Stop), cancelled, stopped (bail), `report.error`, requests that never ran (D16: work them out from `request_ids`, since they have no item), item `error` (a `Diagnostic` instead of a status), Failed filter with nothing failed, and data-file load errors (`run.data_*`).

### Data mapping
| Shown | Source |
|---|---|
| Title | `RunReport.target.name` |
| "Finished HH:MM" | `finished_unix_ms` |
| "4.8 s" | `duration_us` |
| "3 iterations" | `iteration_count` |
| Iteration row | `RunIteration.{index, data, duration_us}` |
| Request row | `RunItem.{method, name, status, reason, elapsed_us, tests, outcome, url, sent, script_logs, error}` |
| "avg" | mean of `elapsed_us` |
| "Failed N" | items with `outcome != passed` |

### No-code assertion table: no artboard of its own
- It lives in `Main.dc.html` under `isScripts`, inside the request pane after the script editor. In `ScriptsTests.png` it sits at about y 330–450.
- Markup: heading `.sec` `Assertions (no code)`, then a `table.tbl` with columns `Target | Check | Expected`. Rows:
  - `Status` · `==` · `200`
  - `Response time` · `<` · `1000 ms`
  - `$.json.roles` (mono) · `contains` · `"admin"`
- It is a static mockup: no add row, no toggle, no delete. The editing UI has to be designed. Reusing the `KvTable` row style (it already has drag, toggle and add) is the natural fit.
- The response Tests tab (`TestsPanel.svelte`) already shows a Source column with Script or Assertion (`tests-source-assertion`), tested in `tests-panel.test.ts` (ac21_c).
- `screens.json` `scripts-tests-light` has a mask with `phase: "M5C"` at (248, 287, 614×127), reason "D26: no-code assertions ship in M5C". M5C must **remove** this mask and score that area. `workspace-trust-light` already scores it, with a WARN cause on its request pane.
- The "JSON Schema / OpenAPI validation" part has **no artboard at all**. Its result is probably one more Assertion-source row in Tests.

## 2. Existing app patterns
- **Secondary windows** (`windows.rs`):
  - `WindowKind {Main, Settings, Workspaces}`. `WindowSpec::settings` / `workspaces` give the URL `index.html?view=<kind>&…`, a size, a min size and the traffic-light position.
  - `open_settings` / `open_workspaces` focus the window if it is already open and send it an event; otherwise `open_single` binds the label to **`state.idle`** and calls `build_window`, which creates it hidden with the native theme.
  - `spawn_window` (workspace windows) binds `workspace-<ULID>` to a given engine and calls `forward_workspace_events`.
  - Commands live in `commands/window.rs` (`window_open_settings`, `window_open_workspaces`, `window_run_command`, `window_has_main`).
- **Routing:** `app/ui/src/main.ts` mounts `SettingsWindow` / `WorkspacesWindow` / `App` according to `?view=`. A secondary window boots the way `WorkspacesWindow.svelte` `boot()` does: `app_info` → `settings.load` → `applyPlatform` → `windowLook.appearance` → `revealWindow()`, plus `ipc.listen(APPEARANCE_CHANGED)`.
- **Events:**
  - Process-wide events go through `forward(app, broadcast::Receiver, name)` in `lib.rs` (`console://changed`, `history://changed`) to every window.
  - Per-window events go through `windows::emit_to(app, label, event, payload)` and are received in the UI with `listenWindow` (`lib/ipc.ts`). Event names may only use `[A-Za-z0-9-/:_]`.
  - The send pattern: `request_send` checks, starts, emits `ResponseEvent::Started`, then spawns `finish_send`, which emits `Completed | Cancelled | Failed` to whoever owns the tab **when the send ends**.
- **Cancellation:** `Windows.tabs[tab].sending = Some((number, CancellationToken))`. `request_cancel` calls `cancel_send`. `release(label)` (window close or `Destroyed`) cancels every send the window owns. A run needs the same: a token owned by the runner label, cancelled in `release`.
- **Command conventions** (knowledge "New IPC command" row):
  - Engine method, then a `#[tauri::command] #[specta::specta]` wrapper of at most 20 lines taking `WebviewWindow<R>`; the engine comes from `engine(&window)`, never from a label in the payload.
  - Register it in `collect_commands!` in `specta_builder` (generic commands with `::<tauri::Wry>`), in `COMMANDS` in `build.rs`, and as `allow-<cmd>` in the capability.
  - Add it to `COMMANDS` in `tests/contract.rs`, then run `UPDATE_BINDINGS=1 cargo test -p sendrook-app --test bindings`. Event-only types need `.typ::<T>()`.
  - JS arguments are camelCase. Never hand-edit `bindings.ts`.
- **Capabilities:**
  - `default.json` covers `main` and `workspace-*` and includes `dialog:allow-open` and `dialog:allow-save`.
  - `settings.json` / `workspaces.json` are per-window allowlists with `core:default`, `core:event:default`, `core:window:allow-start-dragging`, `core:window:allow-show`, `dialog:allow-open`, plus `allow-*` per command.
  - The exact permission set is pinned in `tests/contract.rs`.
- **Save dialog:** `lib/export-collection.ts` `exportCollection` calls `save({defaultPath: fileStem(name)+suffix, filters})`, then `ipc.call('collection_export', {id, format, path})`, then `notify.status('export-done', …)`. Errors go to `notify.error(errorInfo(e))`.
- **Native menus:** `lib/native-menu.ts` `openContextMenu` / `showContextMenu(items, at)` with `MenuEntry {id, label, enabled?, checked?, action}` or submenus. The docs toolbar `openExportMenu` shows the pop-up export menu at a point, which is the pattern for the `Export ▾` button. `core:default` already grants the menu permissions.
- **i18n:** `locales/{en,vi}/*.ftl` with one file per area (`export.ftl`, `viewer.ftl`, …). Add `runner.ftl` in en and vi. Menu labels go in `menu.ftl` (`MenuLabels`).
- **Style guard:** `src/lib/styles/no-hardcoded-style.test.ts` checks `<style>` and `style=` in every `.svelte`. No literal colours, lengths, radii, durations or `cursor: pointer`; only `var(--…)` tokens that exist; hairlines via `var(--hairline)`; focus only as the 3 px `--focus` ring. It has one `describe` per components directory plus `app`, so a new `components/runner/` directory and `RunnerWindow.svelte` get scanned (check the dir list). Horizontal scrollers need `data-hscroll` for the responsive gate.
- **UI kit available:** `Segmented`, `Switch`, `Check`, `PopUp`, `Table`, `VirtualList`, `Button`, `ToolbarButton`, `TextField`, `FormRow`, `MethodBadge`, `StatusPill`, `Empty`, `ErrorCard`, `Sheet`. Layout pieces: `WindowToolbar.svelte` (title/subtitle drag region), `KvTable.svelte` (HTML5 drag reorder, `kv-drag-handle`), `SentPanel.svelte`. Note that `SentPanel` takes a `ResponseView` and reads `view.sent`; the runner has `RunItem.sent: SentRequest`, so it needs a small adapter or a prop change.
- **Acceptance tests:**
  - Under `app/ui/tests/acceptance/m*/` (m2, m3, m3b, m4, m4b, m4c, m4r, m5a). Each has a `helpers.ts` built on `../harness.ts` (`mockCommands`, `emitEvent`, `setWindowLabel`, Fluent lookups, `mockWindows`).
  - m5a has `scripts.test.ts`, `tests.test.ts`, `trust.test.ts`, `console.test.ts`.
  - M5C should add `m5c/` with `runner.test.ts` (drive `emitEvent('run://…')`) and `assertions.test.ts`.
- **Fixture mode and fidelity:**
  - Dev only: `/?fixture=<screen>&theme=&lang=` boots `src/dev/fixture` with `screens/<screen>.ts` (`FixtureScreenModule {root, setup(ctx)}`: `ctx.mockIpc`, `ctx.mount`, sets `data-fixture-ready`).
  - The secondary-window example is `screens/workspace-settings.ts`, which mounts `WorkspacesWindow` with mocked `workspaces_*`.
  - Capture: `tools/fidelity/capture.js` (omp eval, Chrome DSF 1, dev server on 5191). Score: `python3 tools/fidelity/compare.py --screens …` (98 % pixels / SSIM 0.95, stale-capture check). Responsive gate: `tools/fidelity/responsive.js`.
  - Refs are re-rendered by `render-refs.sh` from `source/*.dc.html`. **`Runner` and `RunnerDark` must be rendered into `refs/`.** Pairs follow the `workspace-settings-light` style: native masks for the traffic lights, 16 px rounded corners and 1 px window borders. Mask the menu bar and desk only if `frame: desk` does not already exclude them.
  - Fixture data for the runner: emit a `RunReport` that matches "Team API" (3 iterations, customer = initech/acme/globex, Get order 404).

## 3. Ways into the Runner (mockups vs code)
| Place | Mockup | Code today |
|---|---|---|
| Request menu (native) | `Run Folder… ⇧⌘R` after "Compare with Previous" (`Main.dc.html`, `showMenus`) | none (`menu.rs` Request submenu) |
| Command palette | `Run Collection… ⇧⌘R` (`CommandPalette.dc.html`) | no `CommandId` in `lib/commands.ts`; ⇧⌘R is free in `shortcuts.ts` |
| Sidebar context menu | design-system menu shows `Run Folder… (no requests)` disabled (`DSComponents.dc.html`) | `Sidebar.svelte` has `ctx-*` entries (`ctx-export` submenu on collection/folder rows); no `ctx-run` |
| Sidebar button | none (§9: "Runner has no visible way in from the sidebar (menu, ⌘K)") | — |

Proposal:
- `CommandId` `'run-collection'` (label `Run Collection…`, ⇧⌘R) runs on the selected sidebar node. The target is the collection or folder; for a request, its parent container.
- Sidebar `ctx-run` on collection and folder rows, labelled "Run Collection…" or "Run Folder…", disabled with "(no requests)" when the subtree is empty.
- Request menu item through `MenuLabels` and `menu.ftl`.

## 4. Proposed contract (Rust ⇄ UI)
**Holding the engine:**
- `AppState { registry, idle, windows }`. The runner window must be bound to the **caller's** engine, which is the live workspace engine. `open_single` binds to `idle`, so it cannot be reused as is.
- Add `windows::open_runner(window, target)`: `engine(window)?` → label `runner-<ULID>`, key `r-<ULID>` → `forward_workspace_events(app, &engine)` → insert the `Binding` → `build_window(WindowSpec::runner(label, target))` with URL `index.html?view=runner&target=<kind>:<id>`, size about 1100×720, min 820×520, `traffic_light: Some(TRAFFIC_LIGHT)`.
- Single instance: focus an open runner window for the same engine and target, and send it `runner://target`.

**Commands** (`commands/run.rs`, domain `run_`):

| Command | Does |
|---|---|
| `window_open_runner(target: RunTarget)` | opens or focuses the runner window (in `window.rs`, from the main window) |
| `run_plan(target) -> Vec<RunPlanItem {id, name, method, path}>` | tree-order list for the checkbox table. Needs a public engine method over the private `Engine::plan` / `tree`; the alternative is for the UI to re-read `workspace_tree` and flatten it |
| `run_data_load(path) -> RunData` | `spawn_blocking(load_run_data)`; the UI shows `name · N rows`; errors are `run.data_*` |
| `run_start(options: RunOptions-like, target) -> Id` | returns `run_id` at once. Spawns `run_collection(target, options, tx, cancel)` and pumps `mpsc::Receiver<RunEvent>` into `emit_to(app, label, "run://<run_id>", RunProgress::Event(ev))`, then ends with `RunProgress::Completed(RunReport)` or `Failed(ErrorInfo)` (`Err` before the first send: trust, env, folder) |
| `run_cancel() -> bool` | cancels the run the calling window owns |
| `run_export(kind: ReportKind, path)` | writes the window's last report via `report::run_junit` / `run_json`. Default name from `report::default_report_path` (filename part only), shown in the `save()` dialog |

Notes on the contract:
- **`RunProgress`** is a new event type (model or app) registered with `.typ::<RunProgress>()`, mirroring `ResponseEvent`.
- **`run_start` inputs:** do not let the webview send a raw `SendContext`. Accept `{ environment: EnvironmentSelection, iterations, delay_ms, stop_on_failure, requests: Vec<Id>, data_path?: String }` and build `SendContext { untrusted_scripts: Ask, prompt_answers via engine.prompt_answers, .. }` in Rust, as `send_context` does for sends.
- **Run state in `Windows`:** add `runs: Mutex<HashMap<label, RunSlot { id, cancel, last: Option<RunReport> }>>`. `release(label)` must cancel the run and drop the slot. A new `run_start` while one is running either cancels the old run or returns `run.busy` (decide).
- **Capability:** new `capabilities/runner.json` (`windows: ["runner-*"]`) with `core:default`, `core:event:default`, `core:window:allow-start-dragging`, `core:window:allow-show`, `dialog:allow-open`, `dialog:allow-save`, `allow-app-info`, `allow-settings-get`, `allow-env-list`, `allow-run-*`, `allow-window-run-command`. Pin the set in `tests/contract.rs`.
- **Where the report writer lives:** the knowledge rule says logic goes in the engine. Move the CLI's private `write_reports` file writing into `sendrook_engine::report` (for example `write_run_report(report, kind, path)`, which creates parent folders) and have both the CLI and `run_export` call it.

## Bổ sung bản đồ
- **Entry points:**
  - Rust: `windows::open_runner` (new), `WindowKind::Runner`, `commands/run.rs`, `RunProgress`.
  - UI: `main.ts` `?view=runner` → `RunnerWindow.svelte` → `components/runner/{RunSetup,RunResults,RunDetail}.svelte`, `stores/run.ts` (folds `RunEvent`s into iterations and items), `dev/screens/runner.ts`.
- **Want to open the Runner** → `CommandId 'run-collection'` in `commands.ts` + `ctx-run` in `Sidebar.svelte` + Request-menu `MenuLabels` / `menu.ftl` → `ipc.call('window_open_runner')` → `windows::open_runner` → `WindowSpec::runner` → `capabilities/runner.json`.
- **Want live progress** → `run_start` → engine `run_collection(tx)` → pump task → `emit_to(label, "run://<id>")` → `listenWindow` in the runner → `stores/run.ts`.
- **Want export** → `Export ▾` `showContextMenu` → `save()` (needs `dialog:allow-save` in `runner.json`) → `run_export` → `report::run_junit` / `run_json`.
- **Want to jump to a request** ("Open Request") → `window_run_command` only carries a `CommandId` string (no id). Needs a new targeted event to the main window of the same engine, for example `request://open {id}` via `labels_of(engine)` + `last_main`.
- **Want the assertion table** → model `Assertion` row type (none exists; `TestSource::Assertion` only) → stored with `Scripts` / `ItemConfig.scripts` → editor under `ScriptsPanel.svelte` → results already render in `TestsPanel` → remove the `phase: "M5C"` mask in `screens.json` `scripts-tests-light`.

**Traps:**
- `is_main()` matches `main` / `workspace-*`. A runner label must **not** start with `workspace-`, or it counts for `has_main` / `last_main` / `run_command`, and `default.json` would grant it every main-window command.
- `AppState::binding` errors for an unknown non-main label, so bind before `build_window`. `release` calls `remove_window_local(key)` for non-main windows; a runner key with no entry must stay harmless.
- Native menu clicks go to the **focused** window as `menu://command`. When the Runner is focused, Send, Save and similar arrive there. The runner needs a menu bridge that ignores them or forwards them with `window_run_command`.
- `run_collection` must run on the engine (Tauri async) runtime, never through `*_blocking`, which refuses inside a runtime (`engine.blocking_in_async`). `progress` is best effort: never block the pump on the UI.
- `tab: None` keeps runs out of history. Do not give the runner a tab id.
- `workspace://changed` reaches the runner through `forward_workspace_events` (labels of the engine). Use it to refresh the request list, but keep the user's order and checkbox choices.
- `SentPanel` expects a `ResponseView`. `RunItem` has no body by design (D16/D19), so the detail card must not offer a body.
- `IterationDone` is not sent for a halted iteration, and a cancel during the delay leaves an empty `RunIteration`. The UI must not depend on `IterationDone` to close a group (see Q3).
- Fidelity: `Runner` / `RunnerDark` have no `refs/*.png` yet. Add them to `render-refs.sh`, then `screens.json` pairs `runner-light` / `runner-dark` with native masks. Capture with Chrome only (WebKit cannot reach the gate).

## Quyết định mở
1. **Drafts in a GUI run.**
   - Options: (a) send the session draft, which is what `Engine::run` already does; (b) saved versions only (D1), which needs a new `RunOptions` flag through `Engine::run`.
   - **Recommendation (a):** it keeps a single send path (AR-30) and matches ⌘↵. Mark edited requests in the run-order list (dot + "N unsaved" note). The CLI has no session, so it is unaffected.
2. **How many Runner windows.**
   - Options: one per workspace engine; one per target; unlimited.
   - **Recommendation:** one per engine. Opening on another target retargets it when idle and asks when running. This is simpler state (`runs[label]`) and matches the single-instance Settings/Workspaces pattern.
3. **`IterationDone` on halt or cancel.**
   - Options: (a) always emit it for a started iteration and skip pushing an empty iteration; (b) leave the engine alone and let the UI infer from `RequestDone` / `Finished`.
   - **Recommendation (a):** a cleaner contract for both GUI and CLI. Update the `runner` events tests.
4. **Where the report is kept for export / Run Again.**
   - Options: the app holds `last: RunReport` per runner label; or the UI sends the report back to `run_export`.
   - **Recommendation:** the app holds it. No large payload goes back over IPC, and the masked report is never trusted from the webview.
5. **Data file.**
   - Options: `run_data_load(path)` preview plus `data_path` in `run_start` (re-read at start); or send `RunData` rows from the UI.
   - **Recommendation:** pass the path and re-read in Rust at start. It goes through the same `load_run_data` errors, and "Run Again" sees an edited file.
6. **HTML report and `--reporter html`** (M6).
   - Options: hide; show disabled.
   - **Recommendation:** hide "HTML report" in `Export ▾` and leave `html` out of the CI line. Mask the difference in fidelity with `phase: "M6"`.
7. **"Open Request" from the Runner.**
   - Options: a new targeted event to the last main window of the same engine (`request://open`); `window_open(Request)` (opens a new window).
   - **Recommendation:** the targeted event plus focus, falling back to `window_open(Request)` when no main window shows that engine.
8. **Trust and prompt variables before a run.**
   - Options: the run fails with `workspace.trust_required` / `template.prompt_required` and the runner shows the existing Trust alert / PromptVars sheet, then reruns; or the runner pre-checks.
   - **Recommendation:** reuse the send flow. `run_start` returns these errors before any event, and the runner window reuses `dialogs/Trust` + PromptVars, which needs their commands in `runner.json`.