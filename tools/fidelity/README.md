# Mockup fidelity gate

Dev-only check that each fixture screen matches its design artboard.
Needs Python 3 with Pillow and numpy; not an app dependency.

- `screens.json`: pairs `{id, screen, theme, lang, artboard, crop?, regions?, exempt?, masks}`. `crop` and
  `masks` are in artboard-window coordinates; every mask names its reason and phase (`native` chrome, a
  later phase, a decision such as `D56`/`D62`/`D63`, or `NEEDS-CONFIRM`).
- Regions (D64): when a decided layout change moves content (D62 put the request tabs in the 40 px
  toolbar row, so the main window's URL bar and panes sit 38 px higher and the workspace views 4 px),
  a pair lists `regions` instead of a `crop`: `{name, app: [x, y, w, h], ref: [x, y, w, h], reason,
  cause?}`, the app box scored against a ref box of the same size. Boxes come from the DOM of the
  fixture and the mockup (`getBoundingClientRect` relative to the window), not from the eye: sidebar,
  URL bar, request pane (top-aligned) and its footer (bottom-aligned), response pane, status bar, and
  each sheet, palette or toast as its own `overlay <testid>` region at its unmoved window position.
  Every app or ref pixel outside all regions must sit in an `exempt` entry `{name, app?: [boxes],
  ref?: [boxes], reason}` (the D62 toolbar + tab bar strip, the pane height D62 freed), otherwise the
  pair fails. Masks stay in ref coordinates and follow each region's ref box; a mask with
  `regions: [names]` applies to those regions only (an overlay's box plus its shadow, masked in the
  moved panes under it, phase D62). The status bar items D63 recoloured are masked (phase D63).
- Gate with regions: the pair passes when the union of its regions (all their unmasked pixels, all
  their SSIM blocks) meets the thresholds below. A region under them on its own is a WARN, not a
  failure: the report lists it in `## WARN regions` with its scores and its `cause`, and the per-pair
  `## Regions (D64)` table shows every region's boxes and scores and the exempt areas.
- Capture (omp eval JS under Bun, headless Chrome at device scale factor 1), dev server on 5191:
  ```js
  // pnpm -C app/ui dev --port 5191 --strictPort
  const { capture } = await import('<repo>/tools/fidelity/capture.js');
  await capture({ screens: ['main'] }); // omit screens for all pairs; `port` for another dev server,
  // `evidence` for another evidence dir (then `compare.py --evidence <dir>`)
  ```
  It starts its own Chrome (`CHROME_PATH`, default the macOS install) over the DevTools protocol and,
  per pair, waits for `html[data-fixture-ready]`, fonts, every finite animation (a window fading in)
  and two frames before the screenshot.
- Why Chrome: the artboard PNGs are Chrome renders, and text rasterisation differs between engines.
  `Main.dc.html` itself (same markup and `mac.css`), scored as `main-light`: headless WebKit
  96.73 % / SSIM 0.902 (even with the best ±2 px shift per block only 97.60 % / 0.958, the rest is
  glyph antialiasing), headless Chrome 98.16 % / 0.960. A WebKit capture cannot reach the gate.
- Score: `python3 tools/fidelity/compare.py [--screens main,palette]` writes
  `evidence/fidelity/diff/<id>.png` and `evidence/fidelity/REPORT.md`, exit 1 when a selected pair is
  under 98 % pixels within 16/255 or block SSIM 0.95, has no capture, or its capture is older than
  `app/ui/src` + `locales` (`src_hash`). `--report-only` never fails; `--self-test` checks the tool;
  `--evidence <dir>` scores the captures of another evidence directory and writes its diffs and report there.

## Responsive gate (`responsive.js`)

Checks that the main screens hold up at window sizes 1024×700, 1285×810 and 1600×1000: main (light, dark,
Vietnamese), editor-details, auth-types, environments, settings, docs, console, the Import and Cookies
sheets, the workspace popover, history, settings-data (Settings on its Data section), the Save to Collection sheet (English and Vietnamese), drag-drop (the drop-to-import overlay with a sidebar row mid-drag), scripts-tests (the Scripts tab, the Tests response tab and the console), scripts-tests-fail (the same with a failing test and its long reason), workspace-trust (the trust alert over the dimmed window), runner (the
Runner window, English and Vietnamese), settings-privacy (Settings on its Privacy section with the trusted workspaces), loadtest (the
LoadTest window with a finished run, English and Vietnamese), monitor-sheet (the New Monitor sheet over it), git (the Git
window on its merge conflict, English and Vietnamese), git-diff (the Git window on a file's diff), git-branch (the New
Branch sheet over the Git window, English and Vietnamese), extensions (the Extensions window on the Cognito Auth plugin,
English and Vietnamese), extensions-preview (the theme preview sheet of a file that replaces an installed theme,
with two warnings, English and Vietnamese), extensions-template (the Extensions window on a request template,
English and Vietnamese), extensions-no-plugins (the Extensions window with no plugin installed, English and
Vietnamese) and auth-plugin-missing (the auth editor on a plugin auth type that is not installed, English and
Vietnamese). Plain Node (22 or
later), no dependency; headless Chrome as in `capture.js`.

```sh
pnpm -C app/ui dev --port 5191 --strictPort
node tools/fidelity/responsive.js            # --port N | --url <base>, --evidence <dir>,
                                             # --screens main-light,docs, --sizes 1024x700,1600x1000
node tools/fidelity/responsive.js --check    # no browser: verdict of the committed REPORT.md
node tools/fidelity/responsive.js --self-test
```

Per screen and size it loads `/?fixture=<screen>&theme=<theme>[&lang=vi]`, waits as `capture.js` does, runs
DOM checks in the page and writes `<id>-<w>x<h>.png` plus `REPORT.md` to `evidence/responsive/` (or
`--evidence`); exit 1 on any finding, printed as `screen · size · kind · selector · detail`. `REPORT.md`
records the source hash of `compare.py --hash` (`app/ui/src` + `locales`), as the fidelity sidecars do.
`--check` (where no dev server runs, e.g. the engine's verify on the merged tree) reads the committed
`REPORT.md` and exits 1 when it has findings or its `src_hash` differs from the current tree: rerun the live
gate after any change under those paths.

- `clip`: visible text whose glyphs reach past an ancestor that clips horizontally (`overflow-x` not
  `visible`, containing blocks of absolute and fixed boxes honoured), or past the window. An ellipsis is fine,
  but only where the browser draws one: a block container with `text-overflow: ellipsis` (a flex or grid
  button draws none, its text sits in an anonymous item). Exempt because the overflow is reachable: text in an
  intentional horizontal scroller (`.cm-scroller`, `pre`, `.data-table-scroll`, or anything marked
  `data-hscroll`) and a field value mirrored over its `input` (template overlay). Any other scroller counts as
  a clip: a tab label cut at a scrolling row's edge is still cut mid-word. Visually hidden text is skipped.
- `overlap`: two visible controls (buttons, links, fields, `tabindex` ≥ 0, control roles), neither inside
  the other, intersecting by more than 2 px both ways, in the same layer (popups, `position: fixed`), one of
  them on top where they meet. With an `aria-modal` dialog open only its controls count.
- `hscroll`: the document scrolls sideways, or an `overflow-x: auto|scroll` element outside the intentional
  scrollers above is wider inside than its box.

A new intentional horizontal scroller gets `data-hscroll`; anything else that overflows is a finding.
`--self-test` runs the checks on a synthetic page with deliberate faults (a cut label, a flex button whose
ellipsis never draws, two overlapping buttons, a scrolling pane, a document wider than the window) and clean
controls (ellipsis, wrapping, code, visually hidden text, field mirror, touching and nested controls, a menu
over a control, a modal over the page), and fails unless exactly the faults are reported. It also checks the
`--check` verdicts on sample reports: a clean current one passes; findings, a stale or a missing `src_hash`
and a missing report fail.

## Re-rendered references (`refs/`)

Every pair compares against `refs/<Artboard>.png`, not the exported PNG in `docs/design/sendrook-ui/screens/`
(kept untouched). Some exports were made where SF was missing, so their text fell back to Inter / JetBrains
Mono although every source declares the app's font stack (measured on DSControls: original vs the source
forced to Inter 98.64 % · 0.984, vs SF 97.43 % · 0.941). `render-refs.sh` re-renders each artboard from
`docs/design/sendrook-ui/source/<Artboard>.dc.html` with `dc-runtime.js` (data-props defaults, `dc-import`
props such as `dark`, `req-tab`, `toast`), headless Chrome at device scale factor 1 on macOS, at the
`canvas.json` board size; WorkspaceSettings keeps the page scrollbar its export shows. Every ref yields the
same window frame as its original, so frames, crops and masks are unchanged. The `ds-*` `crop` drops the
white export strip below the page (white in dark too).

Variant refs have no artboard of their own: `SettingsData` and `SettingsDataDark` are `Settings.dc.html` and
`SettingsDark.dc.html` opened on their Data section (`VARIANTS` in `render-refs.sh`). `dc-runtime.js` reads
the page query: `k=v` overrides a prop of the page's component, `state.k=v` sets state `k` of every component
(page and `dc-import`s) after its constructor, so `Settings.dc.html?state.t=data` selects the Data tab the
mockup otherwise opens on a click. With no export to check them against, the sanity table has no row for them.

The `history-*` and `settings-data-*` pairs (and the `history`, `settings-data` responsive screens) are declared
before their fixture screens exist: until those are captured `compare.py` lists them as `missing capture`, so
gate the other pairs with `--screens`. The History regions follow the mockup DOM on the ref side; their app
boxes assume the sidebar (241 px) and 40 px toolbar of the other workspace views and are re-measured on the
fixture DOM when it lands.

The `drag-drop-light` pair (ref `DragDrop`, `Main.dc.html` with a file dropped on the window, a sidebar row
mid-drag and the Headers response tab) and the `drag-drop` responsive screen are declared before the
`drag-drop` fixture exists, so they are `missing capture` until it is captured. The pair copies the native,
later-phase and decision masks, the D62 regions and the exempt areas of `main-light` (the D65 response-tab
mask moved to Headers). The drop overlay sits on the window, not on the moved panes: its icon, title and
caption and its dashed left and right edges are `overlay drop-import*` regions, masked in the moved regions
(phase D62). The caption is also masked inside its own region: nothing is parsed while files hover, so the
app names only the file where the artboard adds the format and request count.

The `scripts-tests-light` pair (ref `ScriptsTests`, the artboard `console-light` crops) and the
`workspace-trust-light` pair (ref `WorkspaceTrust`, `Main.dc.html` on its Scripts tab, dimmed, under the trust
alert), with the `scripts-tests` and `workspace-trust` responsive screens, copy the native, later-phase and
decision masks, the D62 regions and the exempt areas of `main-light`, without its `phase: "M5"` masks: the
Scripts tab, the Tests tab and the console are scored here. The D65 masks follow the selected Scripts tab and
the selected response tab (Tests, Body under the alert), plus the console's segmented control. The
"Assertions (no code)" heading and table of the Scripts tab are scored in the request pane region of both pairs
(the fixture shows the artboard's three rows), not masked; under the dimmed backdrop of `workspace-trust-light`
they carry a WARN cause on its request pane. `scripts-tests-light` adds a `console` region
(docked above the status bar, not moved); its panes end at the console, so the 38 px D62 frees sit above it.
In `workspace-trust-light` the alert is split into `overlay trust-alert icon` and `overlay trust-alert`
regions at its window position, masked with its shadow in the moved panes (phase D62). The pane boxes are
measured on the fixture DOM. The responsive-only `scripts-tests-fail` screen adds a failing test with a long
reason to `scripts-tests`, so the gate sees that reason end in an ellipsis; it has no artboard and no pair.

The `runner-light` and `runner-dark` pairs (refs `Runner`, `RunnerDark`, from `Runner.dc.html` and
`RunnerDark.dc.html` at 1440×900) score the `runner` fixture screen. `find_frame` finds the window box on the
desk (1416×854 at 12, 34), so the menu bar and the desk lie outside it; there is no `frame` key. The runner
window follows the artboard, so its regions (D64: setup sidebar, toolbar, summary bar, results table, detail
card, measured on the mockup DOM) have the same app and ref boxes and tile the window with no exempt area.
Masks: the native traffic lights, 18 px rounded corners and 1 px window borders; the `,html` of the CI hint
(`phase: "M6"`, D6: no HTML reporter yet); and the rest of the CI hint after `--iterations 3`, which differs
because the app adds `--delay-request 200` so the command reproduces the run (`phase: "D14"`, D14/D36, a
decided mockup deviation like the `D70`/`D73` masks). The target `.` (the whole workspace) matches the
artboard and is scored. Until the `runner` fixture is captured both pairs are `missing capture`. The
responsive gate also has `runner-vi` (the same screen in Vietnamese) and `settings-privacy`.

The `git-light` and `git-dark` pairs (refs `Git`, `GitDark`, from `Git.dc.html` and `GitDark.dc.html` at 1440×900,
`render-refs.sh Git GitDark`) score the `git` fixture screen: the artboard's merge conflict with the fields kept
Mine, Mine, (none), Theirs, the four changes and the commit message. The window sits on the desk like the runner's
(1416×854 at 12, 34). Its seven regions (sidebar branch, sidebar changes, commit box, toolbar, hint bar, conflict
table, recent commits) are measured on the mockup DOM and have the same app and ref boxes, tiling the window with
no exempt area. Masks: the native chrome and the D65 selected conflict row and Keep segments. With the Git bar and
the sidebar status letters drawn, the main window pairs carry no `phase: "M10"` mask; the main screens whose
artboard draws the bar get the `Main.dc.html` status (`main` ↑1, `Post JSON` modified, `Create user` new; the
protocol windows without the letters). "Clone Git Repository…" and the Workspace settings Repository row are not
built (clone is out of scope), masked `phase: "D48"`. The shortcut sheet's Open Git row (D41), with the rows it
pushes down, is masked `phase: "D41"`, and the sheet's footer region moves down with it.

The `extensions-light` and `extensions-dark` pairs (refs `Extensions`, `ExtensionsDark`, `render-refs.sh Extensions
ExtensionsDark`) score the `extensions` fixture screen in the artboard's Cognito state: the plugins Cognito Auth
(new, selected), Faker Functions and Thunder Importer (off), the themes Sendrook Default (in use) and Nord, the
`Shop` templates Paginated GET and Tenant headers, and on the right the Cognito Auth detail above the Themes
gallery. `ExtensionsDark` is a variant (`Extensions.dc.html` with `dark=true`) with no export, so the sanity
table has no row for it. The window follows the artboard (M11B), so its four regions (sidebar plugins + themes +
templates, plugin detail, themes gallery, sidebar foot), measured on the mockup DOM, have the same app and ref
boxes and tile the window with no exempt area. Masks: the native chrome and the D65 selected Cognito Auth row.
The `auth-types-light` pair has no plugin mask left: the `auth-types` fixture enables Cognito Auth, so the Type
menu offers Amazon Cognito (Plugin). The responsive-only screens `extensions-no-plugins` (an empty plugin
catalog) and `auth-plugin-missing` (a request whose auth plugin is not installed, with its banner) have no
artboard and no pair.

The `assistant-light` and `assistant-dark` pairs (refs `Assistant`, `AssistantDark`, `render-refs.sh Assistant
AssistantDark`) score only the Assistant panel of the `assistant` fixture (the main window under it is scored by
the main pairs): five regions measured on the mockup and fixture DOM, `assistant header` (panel top at the app's
`--h-pane`, 44 px, as in the mockup), `assistant conversation` and `assistant preview` (not moved; the app
preview box is 22 px taller for its closed Request details disclosure, which holds Show request JSON, D48),
`assistant composer` (`[1037,618,372,112]`) and `assistant mcp card` (`[1037,730,372,117]`), the MCP server
card at the panel bottom, both not moved. The fixture's card is enabled and running on 7731 with Claude Desktop
connected. The 120 px body between preview and composer is exempt on both sides. Masks: the native chrome, the
panel's backdrop vibrancy over the D62 Send button (`native`, D47, manual AC-29.d),
the Review and Send button, disabled under the empty question (D46, AC-24.e), the Agent toggle left of the
provider PopUp (`[1195,55,45,17]`, measured on the fixture DOM in headless Chrome; off, as the fixture keeps
it; `phase "M12C"`, "agent toggle has no artboard") and, light only, the four 1 px strips of the question
field's border (`--field-border` 3:1 vs the artboard's .20, D49). The responsive-only screens `assistant-off`,
`assistant-checks` (the reply with a passing, a failing and a not evaluated check under the cut-reply warning),
`assistant-agent` (Agent on, the demo done: three passed tool steps and the reply), `assistant-agent-review`
(the demo's second round waiting for Continue) and `settings-assistant` (+ `-vi`) have no pair.

The `update-light` pair (ref `UpdateAbout`, `render-refs.sh UpdateAbout`) scores the `update` fixture screen against
the artboard's floating Update window (600×357, found by `find_frame`; the desk, the menu bar and the UC63 monitor
notification lie outside it). The fixture shows the Update sheet with the artboard's data (Sendrook [NEW VERSION]
over [VERSION], the Import and export / Fixes notes, the automatic check on) and places it as that window: at the
top of the page, 600 px wide (the app sheet is the kit `md` width). Masks: the native chrome, and two `phase "M13"`
masks for the D7 copy changes: the dropped "The command-line tool updates too" sentence (its box over the end of
the first body line and the wrapped second line) and the box label "Check for updates automatically" instead of
"Install updates automatically". The responsive gate renders `update` in English and Vietnamese.

Sanity, original export vs ref over the whole artboard (text rendering differs, layout does not):

| artboard | pixel · SSIM |
|---|---|
| Main | 98.02 % · 0.957 |
| MainVi | 98.00 % · 0.957 |
| MainDark | 97.45 % · 0.946 |
| AuthTypes | 97.08 % · 0.936 |
| EditorDetails | 97.62 % · 0.950 |
| SidebarOps | 97.95 % · 0.952 |
| SidebarFilter | 98.33 % · 0.961 |
| WorkspaceSwitch | 97.80 % · 0.952 |
| Welcome | 99.12 % · 0.985 |
| WelcomeDark | 99.13 % · 0.984 |
| NewWorkspace | 97.55 % · 0.948 |
| WorkspaceSettings | 96.77 % · 0.935 |
| Onboarding | 98.00 % · 0.956 |
| ErrorToast | 97.44 % · 0.946 |
| EmptyState | 98.28 % · 0.964 |
| ShortcutSheet | 97.88 % · 0.953 |
| CommandPalette | 98.14 % · 0.960 |
| CommandPaletteDark | 98.26 % · 0.959 |
| Environments | 98.06 % · 0.961 |
| EnvironmentsDark | 98.03 % · 0.961 |
| Settings | 99.04 % · 0.977 |
| SettingsDark | 99.04 % · 0.977 |
| Cookies | 98.13 % · 0.959 |
| CookiesDark | 98.22 % · 0.960 |
| FileConflict | 97.80 % · 0.953 |
| Import | 97.22 % · 0.940 |
| ImportDark | 97.32 % · 0.941 |
| CodeSnippet | 97.55 % · 0.948 |
| Docs | 98.44 % · 0.966 |
| PromptVars | 97.89 % · 0.951 |
| ScriptsTests | 97.70 % · 0.957 |
| DSControls | 97.43 % · 0.941 |
| DSControlsDark | 97.47 % · 0.943 |
| DSComponents | 97.99 % · 0.962 |
| DSComponentsDark | 98.03 % · 0.963 |
| DSFoundations | 97.68 % · 0.953 |
| DSFoundationsDark | 97.73 % · 0.953 |
| History | 98.61 % · 0.974 |
| HistoryDark | 98.59 % · 0.974 |
| DragDrop | 98.09 % · 0.959 |
| WorkspaceTrust | 97.44 % · 0.945 |
| Runner | 98.33 % · 0.970 |
| RunnerDark | 98.35 % · 0.970 |
| LoadTest | 98.60 % · 0.975 |
| Git | 98.30 % · 0.966 |
| GitDark | 98.30 % · 0.966 |
| Extensions | 98.08 % · 0.958 |
| UpdateAbout | 98.48 % · 0.966 |
