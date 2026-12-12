# M6 LoadTest UI research: the artboard, reusable app patterns, window choice, charts, size estimate and open decisions

## Summary
- **One artboard, light only.** `LoadTest` is a single light artboard (`docs/design/sendrook-ui/source/LoadTest.dc.html`, `screens/LoadTest.png`). Its window is shaped like the Runner window: a floating sidebar holds the traffic lights and three lists (Load tests, Monitors, Reports). Beside it sit a toolbar, a setup bar, a 5-cell stats strip, a hand-drawn SVG latency chart (p50/p95/p99) and a Monitors table.
- **Dark comes from a prop.** There is no `LoadTestDark` export. Dark is the `dark` prop of the same source (`data-props {"dark":…}`, which applies `.mac.dark`). UI-HANDOFF §7 confirms the screen turns dark through the class alone.
- **The UC63 failure notification is drawn on another artboard.** It is in `UpdateAbout.dc.html:22-25`: "Monitor failed: Health check", "Auth › Me on Production returned 500 three times in a row.", and the buttons **Show Run** (links to LoadTest) and **Mute 1 Hour**.
- **Nothing for load tests or monitors exists yet** in `crates/`, `app/src-tauri/src`, `app/ui/src` or `locales`. I grepped for percentile, p95, virtual_users, LoadTest, Monitor and schedule; the only p95 hit is a palette perf test.
- **No chart component exists and there is no chart dependency.** `app/ui/package.json` holds only CodeMirror, Fluent, lucide, the Tauri plugins, dompurify, lossless-json, marked and svelte.
- **No notification plugin either.** Only `tauri-plugin-dialog` and `tauri-plugin-opener` are present (`Cargo.toml:84-85`).
- **Best fit is a separate window.** I recommend `WindowKind::LoadTest`, built by copying the Runner pattern (`?view=…`, its own capability file, bound to the engine). Monitors appear in that window's sidebar and table, but the scheduler itself must live in Rust `AppState`.
- **Method gap.** I had no shell, so I could not run `codegraph` as instructed. I used the read, grep and glob tools instead.

## Files
- `docs/design/sendrook-ui/source/LoadTest.dc.html`: all markup.
  - Sidebar: around lines 21–31. Monitors rows are at 26-28.
  - Toolbar: around 35–40.
  - Setup bar: around 41–48.
  - Stats strip: around 50–56.
  - Chart: around 57–69.
  - Monitors table: 70–80, with the head at 74 and the rows at 76-77.
  - Sample values: `renderVals` holds `fv {k0:"50",k1:"200",k2:"2m",k3:"30s"}`. Preview size is 1440×900.
- `docs/design/sendrook-ui/source/UpdateAbout.dc.html:20-26`: the monitor-failed notification card.
- `docs/design/sendrook-ui/UI-HANDOFF.md`
  - §7 row "LoadTest | Load test & monitors — UC52, 62, 63 | routes/LoadTest.svelte".
  - §9 notes that Runner has no visible sidebar entry.
  - §5 sets the notification rules: an undoable action gives a status message, an error gives a card, a decision gives an alert or sheet.
- `app/src-tauri/src/windows.rs`
  - `:74-79` `enum WindowKind {Main, Settings, Workspaces, Runner}`.
  - `:144-163` `WindowSpec::runner` (1100×720, minimum 820×520, traffic light at (21,21), `index.html?view=runner&target=…`).
  - `:933-966` `open_runner`: one window per engine, focus plus `runner://target` when one is already open, label `runner-<ULID>`, `forward_workspace_events`, `binding`.
- `app/src-tauri/capabilities/runner.json`: per-window allowlist for `runner-*`, for example `allow-run-start`, `allow-run-export` and `dialog:allow-save`.
- `app/ui/src/main.ts:35-41`: picks the view from `?view=` (settings, workspaces or runner, otherwise App). Runner gets `startRunnerMenuBridge`.
- `app/ui/src/RunnerWindow.svelte`: the template to copy.
  - `boot()`: `app_info` → settings → platform → appearance → `revealWindow`.
  - Listens to `APPEARANCE_CHANGED`, `workspace://changed` and the target event.
  - Layout: `aside.side` (`.side-top data-tauri-drag-region`) next to `main.content`.
  - Mounts `TrustAlert`, `PromptVariablesDialog` and `ErrorCard`.
- `app/ui/src/lib/stores/run.ts`: the run-store pattern.
  - Listen on `run://<runId>` before calling `run_start`.
  - Fold `RunProgress.Event | Completed | Failed` into the store.
  - Generation counters (`gen`, `startGen`) drop late answers.
  - `wholeAtLeast()` validates numeric fields.
- `app/ui/src/lib/components/runner/`
  - `RunSetup.svelte`: uses kit `FormRow/PopUp/Switch/Check/Button`.
  - `RunResults.svelte`: `.bar` summary with `.st ok/.st err/.cap` at `:253-256`, `Empty`, and `table.tbl`.
  - `ci-hint.ts:32` hard-codes `--reporter junit,json`.
  - `runner-fixtures.ts`.
- `app/ui/src/lib/ui/*`: the kit. Reusable here:
  - Button, TextField, PopUp, Table, Card, StatusPill, Tag, Empty, Sheet, Alert, FormRow, Switch, Segmented, ErrorCard, StatusMessage, VirtualList, Icon/icons.ts, Toolbar, ToolbarButton.
  - `AppIcon.svelte` is the only component that draws its own `<svg>`.
- `app/ui/src/lib/styles/no-inline-svg.test.ts:6-9`: forbids `<svg` in `src/lib/components/**/*.svelte` and in the App/Settings/Workspaces window files. `lib/ui/` is not scanned.
- `app/ui/src/lib/stores/notify.ts`: `notify.status(key, args, {undo, icon, tone})` and `notify.error(err, {titleKey, action:{labelKey, run}})`, at most 3 cards. An in-app "Show Run" card is possible today.
- `app/ui/src/lib/styles/components.css`: already has `.cap` (41), `.bar` (236), `.st.err/.warn` (813/816) and `.dotc` (830). `--post`/`--sep2` are aliases in `mac.css:55,58`; I could not confirm they are copied into `tokens.css`.
- `app/ui/src/dev/fixture.ts:16-77,152`: fixture registry (`screens/<id>.ts` via `import.meta.glob`). Example: `dev/screens/runner.ts` mocks IPC, mounts RunnerWindow, emits `run://id {Completed}`.
- `tools/fidelity/`
  - `screens.json`: runner-light/dark pairs. The runner window follows the artboard, so its regions tile the window and there are no exempt areas.
  - `render-refs.sh:28` `VARIANTS` map, for example `'SettingsData': ('Settings','state.t=data')`.
  - `responsive.js:52-53` lists `runner` and `runner-vi`.
  - There is no `refs/LoadTest.png` yet.
- `agents/planning/sendrook/phases/M5C-runner-gui/M5C-CONTEXT.md`
  - D6: HTML left out of the CI hint (`,html` mask `phase:"M6"`).
  - AC-25: the Export menu has only JUnit/JSON.
  - AC-17: Runner entries are palette ⇧⌘R, sidebar context menu and Request menu.

## Architecture (how it would connect)
1. The main window issues a palette command or menu item. A Rust command such as `window_open_load_test` calls `open_load_test`, copied from `open_runner`, which builds a hidden window. The page `?view=loadtest` mounts `LoadTestWindow.svelte`, which reveals the window.
2. Start calls a command such as `load_start(runId, def)`, which uses the engine's single send path (AR-30/AR-134). Progress events arrive on `load://<runId>` and are folded by `stores/loadtest.ts` the same way `run.ts` does it. On completion the report is kept in Rust, as `Windows.runs[label].last` is for the Runner. "Export HTML Report" and "Export JSON" call the export command through a save dialog.
3. Monitors are owned by a Rust scheduler, not by the webview, so they run while any app window is open. The UI lists and edits them through commands such as `monitor_list`, `monitor_save` and `monitor_history`, which read from `sendrook-store`. A failed run sends a notification. **Show Run** opens or focuses the LoadTest window on that monitor.

## Report

### 1. Artboard inventory (labels exact)

| Region | Content | States shown | Implied data |
|---|---|---|---|
| Sidebar `aria-label="Automation"` | `.sec` **Load tests**: rows "Checkout spike" (`.row.on`, chart-line icon), "Login soak". **Monitors**: "Nightly smoke" with green dot and dim "02:00", "Health check" with red dot and dim "15 min". **Reports**: "run-2026-12-08.html" (file icon) | selected row | **Load tests are named and saved.** Monitor: name, colour of last result, short form of the schedule. Reports: list of exported HTML files, opened with `plugin-opener` |
| Toolbar `.tbar` | Title **Checkout spike** + subtitle `Folder “Orders” · Staging · finished 23:15`. Buttons `Export HTML Report` (`.btn`), `Start` (`.btn.def`, play icon) | finished | Target kind and name (request/folder/collection), environment name, finish time |
| Setup bar (`.bar` 44 px, wraps) | `Virtual users` [50] · `Target` [200] `req/s` · `Duration` [2m] · `Ramp-up` [30s]. All `.input.mono`, widths 54/64/54/54. Right side: `.st.warn` **Target is not localhost** | warning shown | VUs, target RPS, duration and ramp-up as text (`2m`, `30s`) that Rust parses. Caps and the localhost check come from the engine (AR-134, AR-04) |
| Stats `.box` (5 columns) | `.cap` + 17 px values: p50 **120 ms**, p95 **410 ms**, p99 **880 ms**, Throughput **196 /s**, Errors **0.4%** (in `--err`) | errors > 0 drawn red | Totals: percentiles, requests per second, error rate |
| Latency chart `.box` | Heading **Latency**. Legend: p50 `--accent`, p95 `--post`, p99 `--err` (14×2 swatches). SVG `viewBox 0 0 800 220`, `width=100% height=220`, default `preserveAspectRatio`, so it is centred at 800 px (visible in the PNG). Grid lines at y 20/70/120/170 in `--sep2`. Y labels `1 s`/`750`/`500`/`250`; x labels `0:00 0:30 1:00 1:30 2:00`, 10 px in `--fg3`. 10 points per series, stroke 2. `role="img"` with a written description as aria-label | finished | Time buckets with p50/p95/p99 each, a "nice" y-axis maximum (here 1 s), elapsed-time axis. The aria-label is a sentence describing the data, which needs i18n |
| Monitors | Heading **Monitors**, `.cap` "Run while Sendrook is open, or with cron + sendrook run", `New Monitor…` button. `table.tbl` columns: Monitor · Runs · Schedule · Last run · Next · Notify | Row 1: `Team API · Staging`, mono `0 2 * * *`, `.st.ok` **Passed**, Next `02:00`, Notification. Row 2: `Auth › Me · Production`, `Every 15 min`, `.st.err` **Failed 23:00**, `23:30`, Notification | Monitor = {name, target (path with ›) + environment, schedule written as cron **or** an interval, last result + time, next run time, notify channel} |
| Notification (`UpdateAbout`) | Title "Monitor failed: Health check", time "now", body "…returned 500 three times in a row.", buttons `Show Run`, `Mute 1 Hour` | — | Failure counter ("three times in a row"), mute until a time, a deep link to the run |

**Not drawn** (needs a decision or a spec):
- No running state: no Stop button, no elapsed/progress, no live chart.
- No idle or empty state before the first run.
- No JSON export, although UC52 asks for "export results JSON".
- No `New Monitor…` sheet.
- No monitor run-history view, although UC63 says "keep run history".
- No throughput or error charts; only latency is drawn.
- No cap-violation error, no environment picker, no target picker.
- No dark export.

### 2. Patterns to reuse
- **Window plumbing:** copy `WindowSpec::runner`, `open_runner` (`windows.rs:144,933`), `capabilities/runner.json`, the `main.ts` view switch and the `RunnerWindow.svelte` boot/listener block.
- **Run-store pattern** (`run.ts`): listen first, start second, handle `Event | Completed | Failed`, use generation guards, and send errors through `notify.error`.
- **Export via a Rust-picked name:** `run_report_name` / `run_export` (M5C AC-25, D52). Add a third report kind for HTML, plus the load-test results.
- **Kit components:**
  - `TextField` for the four inputs. Use the `.err` + `.help` state for cap or parse errors.
  - `Button` (`def` = Start, which becomes Stop while running).
  - `Table`, `StatusPill`/`.st`, `Empty`, `Sheet` (New Monitor), `PopUp` (target, environment, schedule kind), `Segmented` (cron vs interval).
  - `.dotc` for sidebar dots. `Icon` needs new entries in `icons.ts` (for example `chart-line`, `activity`; `file-text` already exists).
- **Notifications:** an in-app `notify.error(..., {titleKey, action:{labelKey:'…show-run', run}})` already works. An OS notification needs a new plugin (see decisions).
- **Fixtures and fidelity:**
  - New `dev/screens/loadtest.ts` that mounts LoadTestWindow with the artboard numbers exactly: the 10-point series, the stats, two monitors, one report.
  - `screens.json` pairs `loadtest-light` and `loadtest-dark`, with masks for native chrome only (traffic lights, corners, borders), same as runner.
  - `render-refs.sh` `VARIANTS['LoadTestDark'] = ('LoadTest','dark=true')`. `dc-runtime` reads `k=v` as a prop override.
  - `responsive.js`: add `loadtest` and `loadtest-vi`. The setup bar needs `flex-wrap` (the artboard already has it) and a horizontally scrolling table, or `data-hscroll` where needed.
- **Runner follow-ups that UC62 forces:**
  - `ci-hint.ts:32` adds `html`.
  - Delete the runner fidelity mask `,html phase:"M6"`.
  - The Runner Export ▾ menu gains an "HTML report" entry, which changes M5C AC-25 and the tests that pin it to two items.
- **i18n:** new `locales/{en,vi}/loadtest.ftl` (AR-121/122). The `no-hardcoded` and `no-hardcoded-style` tests apply.

### 3. Window and entry decision
- **Separate window `WindowKind::LoadTest`** (label `loadtest-<ULID>`, one per engine like Runner, around 1280×800, minimum about 900×560).
  - The artboard has its own floating sidebar with traffic lights, so it is a top-level window shaped like a workspace window. It is not a tab in Main and not a Runner mode: the Runner sidebar is a run-order list, and here the sidebar holds three saved-object lists.
  - The handoff's "routes/LoadTest.svelte" predates the app's model. There is no router; each view is a window via `?view=`.
- **Entries:** palette commands "Load Test…" and "Monitors…" (they open the same window; Monitors selects its sidebar section). A "Load Test…" item in the sidebar context menu on a request, folder or collection. Menu Request → "Load Test…".
- **Monitors:** shown in this window only (sidebar section plus table). No Settings section, because Settings holds preferences and monitors are workspace objects. The scheduler runs in Rust so closing the window does not stop monitors. A monitor fires only while its workspace engine is open, or for every recent workspace; that is an open decision.
- **Show Run** in the notification opens or focuses the LoadTest window on that monitor's last run.

### 4. Chart rendering
- **(a) Hand-rolled SVG Svelte component (recommended).**
  - Put it in `lib/ui/LineChart.svelte`. `lib/ui` is outside the `no-inline-svg` glob, as `AppIcon` already is. Add an explicit allowlist line to that test so the exception is stated rather than accidental.
  - Use the same `viewBox 800×220`, default `meet`, grid, 10 px labels, and colours only through `style="stroke: var(--…)"` (the no-hardcoded-style test).
  - Pure helpers live in `chart-scale.ts`: nice y-maximum and ticks, mm:ss x ticks, points-to-path. They are unit-testable.
  - About 120 lines with 0 KB of dependencies. The fixture uses the artboard's coordinates, so pixel fidelity is reachable (SVG antialiasing matches the Chrome-rendered ref).
- **(b) uPlot (about 45 KB, canvas).** Fast for live data, but it draws on canvas: CSS tokens must be read and re-applied on theme change, canvas text differs from the ref, and fidelity is likely below 98%/0.95.
- **(c) Chart.js or LayerCake.** Heavier or extra abstraction, and they go against the UI-HANDOFF rule of no library styles.
- **Cost of live updates:** about 120 buckets × 3 series re-rendered once per second is trivial in SVG.
- **The HTML report (UC62) needs the chart too, rendered in Rust,** because the report is self-contained and AR-04 keeps logic out of the UI. Put the tick math in one place. Option: Rust returns `ChartAxis {y_max, y_ticks, x_ticks}` along with the buckets, and both the UI and the HTML reporter draw from it, so the axes agree.

### 5. Size estimate (UI part only)
- **New files, about 20:**
  - `LoadTestWindow.svelte`
  - `components/loadtest/`: `LoadSidebar`, `LoadSetupBar`, `LoadStats`, `LatencyChart`, `MonitorsTable`, `NewMonitorSheet` (`.svelte`), plus `loadtest-fixtures.ts`
  - `lib/ui/LineChart.svelte` + `chart-scale.ts`
  - `stores/loadtest.ts`, `stores/monitors.ts`
  - `dev/screens/loadtest.ts` (+ optional `loadtest-running.ts` for the responsive gate)
  - `locales/{en,vi}/loadtest.ftl`
  - About 6 test files: chart-scale, loadtest store, setup validation and caps, monitors table and sheet, window wiring, i18n
- **Edited files, about 12:**
  - `main.ts`, `bindings.ts` (generated), `commands.ts` (palette), `native-menu.ts` / menu bridge, `Sidebar.svelte` (context entry), `icons.ts`
  - `ci-hint.ts` + its test, `RunResults.svelte` (HTML export) + its test
  - `no-inline-svg.test.ts`, `screens.json`, `render-refs.sh`, `responsive.js` (+ `refs/LoadTest.png`, `refs/LoadTestDark.png`)
- **Rust shell:** `windows.rs` (spec + open function), `capabilities/loadtest.json`, commands.
- **UI ACs: about 11.**
  1. Window and entry points.
  2. Setup fields with parsing, caps and errors.
  3. Non-localhost warning.
  4. Start/Stop and live progress.
  5. Stats strip.
  6. Latency chart (scale, legend, a11y label).
  7. Export HTML + JSON.
  8. Monitors list and table with status.
  9. New/Edit Monitor sheet (cron or interval).
  10. Failure notification + Show Run / Mute.
  11. Runner HTML follow-ups, plus fidelity (light/dark) and responsive (en/vi), i18n and a11y.

### 6. Open decisions

| Question | Options | Recommendation and reason |
|---|---|---|
| Where are load-test definitions ("Checkout spike") saved? | A) workspace file `.sendrook/loadtests/*.yaml` (shared in git); B) per-window local state; C) `sendrook-store` | **A.** The sidebar lists named tests, so they are reusable objects. Git sharing fits UC62/CI (`sendrook load …`?). Results go into the store |
| Where are monitors saved, and when do they fire? | A) workspace file + scheduler for open engines only; B) user settings across all workspaces; C) cron only | **A + C.** The cap text says "while Sendrook is open, or cron + sendrook run". Firing only for open workspaces avoids opening engines in the background |
| How is the failure notification shown? | A) add `tauri-plugin-notification` (OS notification; [INFERENCE] desktop action buttons likely unsupported, so Show Run/Mute would need clicking into the app); B) in-app `ErrorCard` with a Show Run action (exists today); C) both | **C.** OS notification when the app is in the background, ErrorCard in the focused window carrying the Show Run / Mute 1 Hour actions. This keeps the UpdateAbout copy |
| Running state, which the artboard does not draw | A) Start becomes Stop (`.btn.danger`?), subtitle "running 0:42 / 2:00", chart grows live; B) a modal progress | **A.** Same as the Runner's Run/Stop and live results. Mask nothing, because the fixture shows the finished state |
| JSON export (UC52), which the artboard lacks | A) one "Export ▾" with HTML report / JSON results, like Runner; B) a second button | **A.** Matches the Runner `Export ▾`. It is a small decided deviation from the mockup: note it as `D?` with a region mask in fidelity |
| Charts beyond latency (throughput, error rate) | A) latency only (as drawn) plus stats; B) add throughput/error series | **A in the UI, B in the HTML report.** The UC needs throughput and error rate as numbers, which the stats strip covers |
| Where does chart tick math live? | A) TS helper; B) Rust `ChartAxis` shared with the HTML reporter | **B.** One source for the UI and the report (AR-04 spirit), and testable in Rust |
| Default caps and the localhost rule | e.g. VU ≤ 100, RPS ≤ 500, duration ≤ 10 min; a host counts as "localhost" when it is 127.0.0.1, ::1 or `localhost` after resolving variables | Engine decides, UI shows `.st.warn` plus field `.err` messages. **Needs the user to confirm the cap values** (NEEDS-CONFIRM) |
| Monitor schedule input | A) cron text only; B) Segmented "Every N min" or "Daily at HH:MM" or cron | **B.** The table mixes `0 2 * * *` and `Every 15 min`. Rust computes "Next" (AR-04) |
| Monitor run history (UC63), not drawn | A) select a monitor → table of its runs in the content area; B) reuse the History window | **A.** Keep it in this window, backed by `sendrook-store` (M4B). Without an artboard, it is a decided addition |