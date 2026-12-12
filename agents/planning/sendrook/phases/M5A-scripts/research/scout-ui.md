I mapped all four M5 artboards to the code. The main finding: **yes, there is a workspace trust dialog**, in its own artboard `WorkspaceTrust.png`, which the brief did not list. Fidelity refs are missing for Runner, RunnerDark and WorkspaceTrust. The app has no Scripts or Tests tab yet, no runner window, no trust UI, and no `runner` anywhere in `app/ui/src/lib`, `app/src-tauri/src` or `locales/en`. I viewed `Runner.png`, `ScriptsTests.png` and `WorkspaceTrust.png`. I did not view `RunnerDark.png`; it is the same `Runner.dc.html` with `dark=true`.

## Elements per artboard

**ScriptsTests** (UC18/19/37/47). `ScriptsTests.dc.html:14` reuses `Main` with `req-tab="scripts" res-tab="tests" console=true`. The markup is in `Main.dc.html`:
- **Request tab order** (`:653`): Params · Auth · Headers · Body · **Scripts** · Settings. Scripts sits between Body and Settings.
- **Scripts panel** (`:269-288`):
  - Sub-bar with a pop-up "Script" offering Pre-request / Post-response (default Post-response), plus the caption "JavaScript · pm.*".
  - A code editor with line numbers. Sample: `pm.response.json()`, `pm.test`, `pm.expect(...).to.eql`, `pm.environment.set`.
  - A section titled "Assertions (no code)" with a 3-column table: **Target | Check | Expected**. Sample rows: Status `==` 200; Response time `<` 1000 ms; `$.json.roles` `contains` "admin".
  - Not drawn: row add/delete, other operators, JSON Schema/OpenAPI targets, and the request/folder/collection level picker.
- **Response tab order** (`:654`): Body · Headers 5 · Cookies 2 · Sent · Timeline · **Tests 3/3**. The count is passed/total.
- **Tests panel** (`:446-454`): table with columns check | **Test | Source | Time**. Source is "Assertion" or "Script"; Time is in ms. All rows pass in the sample, so the failure style is not drawn here; Runner shows it as an error dot plus "expected 200, got 404".
- **Console** (`:459-475`):
  - 210 px strip. Bar: "Console" · segmented control **All / Requests / Scripts / Errors 1** · Filter field · Clear.
  - Script log line format: `HH:MM [script] lastUser = "Sendrook"`, using the `.c` comment colour. A sample `[oauth2]` line also appears.

**Runner / RunnerDark** (UC20/21/49), `Runner.dc.html`. This is a **separate window** (own traffic lights, Window menu highlighted, no workspace sidebar).
- **Left panel, 300 px:**
  - "Run order · drag to reorder" table: one checkbox per request with method and name. Unchecked rows are dimmed.
  - Settings box:
    - Environment: pop-up with env dot (Development / Staging / Production / No environment).
    - Iterations: mono input, 50 px wide.
    - Delay: input plus "ms".
    - Data file: caption "customers.csv · 3 rows" and a **Choose…** button.
    - **Stop on first failure**: switch.
  - "Same run in CI": read-only code block showing `sendrook run . --env Staging --iterations 3 --data customers.csv --reporter junit,json,html`.
- **Toolbar:**
  - Title `Run "Team API"` with subtitle "Finished 23:12 · 4.8 s · 3 iterations".
  - Segmented **All / Failed 2**.
  - **Export** pop-up: JUnit XML / HTML report / JSON results.
  - **Run Again** (default button with a play icon).
- **Summary bar (40 px):** "31 passed" (ok), "2 failed" (error), "avg 198 ms", and a 260×6 pass/fail bar with `role=img` and the aria label "94 percent passed".
- **Results table:** columns chevron/check | **Request | Status | Time | Tests**.
  - Iteration rows: "Iteration N" plus the data row (`customer = acme`), collapsible, with total time and an n/m count coloured ok or error.
  - Child request rows: ✓ or ✕, method, name, status, ms, n/m. The selected row uses the accent fill.
- **Detail card for the selected result:**
  - "Get order · iteration 2" with the resolved URL and "→ 404 Not Found".
  - Buttons **Open Request** and **Show Sent Request**.
  - One row per failed check: name in error colour plus mono reason ("expected 200, got 404", "path not found").
  - A console excerpt: `console: [pre-request] orderId = undefined (...)`.
- **Not drawn:**
  - A running or progress state, and a Stop/Cancel button.
  - An empty state before the first run.
  - A JSON results option in the Data file picker (only CSV is shown).
  - Any entry point in the sidebar: `UI-HANDOFF.md:265` says the runner opens from the menu or ⌘K.
- `UI-HANDOFF.md:234` suggests the component `windows/Runner.svelte`.

**WorkspaceTrust** (UC48), `WorkspaceTrust.dc.html:23-34`. It is drawn over Main with the Scripts tab open and the window dimmed.
- Element: `section.alert role=alertdialog`, 300 px wide, centred.
- Icon: app icon with a warning badge.
- Title: `Do you trust the scripts in "payments-api"?`
- Body: "This workspace came from Git and has 14 scripts (collection, 1 folder, 11 requests). They run in a sandbox but can read your variables and send requests."
- Secondary text: "Without trust you can still send every request; scripts and their tests are skipped."
- Three stacked full-width large buttons: **Trust Workspace** (default), **Don't Run Scripts**, **Review Scripts…**.
- Suggested component: `dialogs/Trust.svelte` (`UI-HANDOFF.md:232`).

**Trust shown on other artboards** (masked M5 today):
- `WorkspaceSwitch`/`Main.dc.html:605`: the path line reads "~/Work/payments-api · not trusted".
- `Welcome.dc.html:42`: same "· not trusted" caption.
- `WorkspaceSettings.dc.html:90-152`:
  - **Untrusted** badge in the list.
  - **Trust** group: tile plus "Trusted"/"Not trusted" plus explanatory text, and a button linking to the trust dialog.
- `Settings.dc.html:106-108` (Security section): table "Trusted workspaces (scripts may run) | Trusted" (date) and a **Revoke Trust** button.

## Mapping to code
- **Request tabs:**
  - `app/ui/src/lib/components/editor/request-tabs.ts:7-10`: `RequestTab` union and `REQUEST_TABS` (params, auth, headers, body, settings, docs, examples). Add `'scripts'` after `'body'`.
  - `RequestTabs.svelte:31-39`: `LABELS` map; count and dot come through `counts`/`filled`. The panel switch lives in `RequestEditor.svelte`, keyed by tab.
- **Response tabs:**
  - `viewer/ResponseViewer.svelte:37`: `type Section`.
  - `:47-49`: `sectionsOf()` shows sent/timeline only when `view.sent`.
  - `:51-53`: `count()`.
  - `:105-137`: `SectionTabs`.
  - Add `'tests'` with a count shaped "3/3". `SectionTabs` today takes a numeric `count`, so a string count needs a check [INFERENCE].
- **CodeMirror JS:** `@codemirror/lang-javascript` 6.2.5 is already a dependency (`app/ui/package.json:19`). `lib/cm/index.ts:37-50` `languageFor('javascript')` returns `javascript()`. That factory is body-editor oriented (JSON template lint, `RawLang`). A script editor needs `javascript()` plus a `pm.*` completion source via `@codemirror/autocomplete` 6.20.4, which is already installed.
- **Console:**
  - `components/console/ConsolePanel.svelte:19-26`: `Kind = 'all'|'requests'|'errors'`, with the comment "Every console entry is a request today".
  - `stores/console.ts:13-30,33`: filter `{query,outcome,level}` built on `ConsoleSummary_Serialize`, which is request-shaped (method/url/status).
  - Needs a `scripts` kind, a script entry type in the engine console with bindings, and a `[script]` row renderer.
  - It is mounted in `App.svelte:955`.
- **Main-view hosting model (History):**
  - `stores/view.ts:4` `View` union.
  - `App.svelte:753-775`: titles and subtitles per view.
  - `:883`: toolbar actions per view.
  - `:885-889`: content per view.
- **Runner hosting:** the artboard shows its own window, so the better model is the Settings/Workspaces window, not a main view:
  - `app/src-tauri/src/windows.rs:66-140`: `WindowKind` and `WindowSpec::{settings,workspaces}` (URL `index.html?view=…`, traffic lights).
  - `app/src-tauri/capabilities/workspaces.json`: per-window capability.
  - `app/ui/src/main.ts:35-36`: mounts by `?view=`.
  - `WorkspacesWindow.svelte`: the pattern to copy.
- **Trust prompt:** use `app/ui/src/lib/ui/Alert.svelte:9-40`, not `Sheet`. Alert already provides stacked full-width `actions` (`default`/`normal`, `cancel`), an `icon` snippet, `role=alertdialog`, and modal handling via `holdModal`. "Don't Run Scripts" should be the `cancel` answer.
- **Fixtures:**
  - `app/ui/src/dev/fixture.ts:17-49` `FIXTURE_SCREENS`; modules loaded via `import.meta.glob('./screens/*.ts')` (`:72`).
  - `dev/screens/history.ts` is the template (mount App, click the view, wait for testids, blur).
  - The Runner fixture needs to mount the new window component the way the settings/workspace-settings screens do [INFERENCE].
- **`tools/fidelity/screens.json`:**
  - The "Scripts tab of the request pane" mask `{496,132,56,24}` and the "Tests tab of the response pane" mask `{1186,132,68,24}` (phase M5) appear in about 20 main-window entries: for example `:121-136` (main-light), `:540-555`, `:959-974`, `:1369-1384`, `:1804-1819`, `:2178-2193`, `:2537-2552`, `:2865-2880`, `:4508-4523`, `:9172-9173`, and more. Remove them once the tabs exist.
  - "· not trusted" label: `:2888`, `:3252`, `:3366`. "Untrusted" badge: `:3886`. "Trust section": `:3870`.
  - console-light (`:10275`, artboard `ScriptsTests.png` cropped to `{250,616,1166,210}`) has M5 masks "Scripts filter of the console" (`:10366`) and "script log line" (`:10374`).
  - No entry exists yet for Runner, RunnerDark, WorkspaceTrust, or the full uncropped ScriptsTests. Only `Main`, `MainVi`, `MainDark` and `ScriptsTests` are among the refs I checked, so `render-refs.sh` must render Runner, RunnerDark and WorkspaceTrust into `tools/fidelity/refs/`.
- **`tools/fidelity/responsive.js:31-49`:** `SCREENS` has `console` but no scripts-tests, runner, runner-dark or trust entries.
- **Locales:** `locales/{en,vi}/*.ftl` (for example `editor.ftl:31` `editor-tab-params`, `console.ftl:3-7` `console-kind-*`). No `runner.ftl` exists yet. Needed: `editor-tab-scripts`, `viewer-section-tests`, `console-kind-scripts`, script, assertion, runner and trust keys, in both en and vi. The `no-hardcoded` and `no-em-dash` guards in `lib/i18n/` apply.

## Bổ sung bản đồ (files/symbols the plan must touch)
- `app/ui/src/lib/components/editor/{request-tabs.ts (RequestTab, REQUEST_TABS), RequestTabs.svelte (LABELS), RequestEditor.svelte}`
- New `editor/ScriptsPanel.svelte`: pre/post picker, CodeMirror JS with `pm.*` completion, assertion table.
- `app/ui/src/lib/cm/index.ts` (`languageFor` or a new script extension).
- `viewer/ResponseViewer.svelte` (`Section`, `sectionsOf`, `count`) and new `viewer/TestsPanel.svelte`.
- `ui/SectionTabs.svelte` + `section-tabs.ts`, if the count must allow "3/3".
- `console/ConsolePanel.svelte` (`KINDS`), `stores/console.ts`, `lib/bindings.ts` (console entry kinds).
- New `RunnerWindow.svelte` plus `components/runner/*`; `main.ts` (`?view=runner`); `src-tauri/src/windows.rs` (`WindowKind::Runner`, `WindowSpec::runner`); `capabilities/runner.json`; `lib/commands.ts` + `native-menu.ts` (Window menu / ⌘K entry).
- New `components/trust/TrustAlert.svelte` built on `ui/Alert.svelte`.
- Trust status in `workspace/WorkspaceSwitcher.svelte`, `workspace/Welcome.svelte`, `workspaces/WorkspaceDetail.svelte`, and the Security section of `settings/SettingsScreen.svelte`.
- `dev/fixture.ts` (`FIXTURE_SCREENS`) plus new `dev/screens/{scripts-tests,runner,workspace-trust}.ts`.
- `tools/fidelity/{screens.json, responsive.js SCREENS, refs/ via render-refs.sh}`.
- New `locales/{en,vi}/runner.ftl` and `trust.ftl`; additions to `editor.ftl`, `viewer.ftl`, `console.ftl`.

## Open decisions
1. **Runner hosting: separate window or a main view?** Recommend a **separate Tauri window** (`WindowKind::Runner`), as the artboard shows. Its fidelity entry then compares the whole window, like Settings.
2. **Trust prompt: Alert or Sheet?** Recommend **Alert**, because it matches the `alertdialog` with stacked full-width buttons. When to show it: on the first send or run that would execute scripts in an untrusted workspace, not on open (the artboard shows Main already open).
3. **Where the script level (request/folder/collection) is edited.** Not drawn. Recommend the same `ScriptsPanel` reused in the folder/collection settings, with Pre/Post kept in the pop-up.
4. **Assertion operators and targets beyond the drawn three.** Recommend the Check column as a PopUp offering `== != < <= > >= contains !contains matches exists`, and the Target column as a PopUp: Status, Header…, Response time, JSONPath…, Body schema, OpenAPI.
5. **Runner states not drawn (running, cancel, empty).** Recommend Run Again becoming **Stop** during a run, plus the summary bar's progress, and documenting them as accepted deviations in `screens.json`.
6. **The Tests count "3/3" in SectionTabs.** Recommend a string `count` (or a `badge`) prop, rather than a Tests-only special case.