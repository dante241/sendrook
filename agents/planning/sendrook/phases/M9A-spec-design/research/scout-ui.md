# M9A-spec-design — scout UI (2026-12-15)

Scope: the UI half of UC54 (ApiDesign window, editor, lint UI, docs preview, sync sheet, fidelity/i18n/a11y).
Method: early scout `../../M9-api-design/research/scout.md` (claims re-checked below), codegraph + range reads,
artboard `docs/design/sendrook-ui/screens/ApiDesign.png` viewed as an image + its `source/ApiDesign.dc.html`,
npm registry, one pnpm spike under `/tmp/m9a-scout/pnpm`. Repo untouched except this file.
Early-scout claims verified: `window_open_runner` / `window_open_load_test` exist; `lib/cm/index.ts` imports
`linter, lintGutter`; `lib/cm/graphql.ts` uses `forceLinting`; no `@codemirror/lang-yaml`; `VARIANTS` has only
`SettingsData(Dark)` + `LoadTestDark` (so `ApiDesignDark` is a new entry); `refs/ApiDesign*.png` do **not** exist yet.

## 1. Artboard `ApiDesign` (1440×900 board, `canvas.json` page `platform`, prop `dark` only)

Regions, top → bottom (window under a macOS menu bar that lies outside the window frame, like LoadTest):
| Region | Content | M9A | M9B |
|---|---|---|---|
| Sidebar head | traffic lights strip (`side-top`) | build (native mask) | |
| Sidebar `Specs` | section label + rows: file icon + `users.openapi.yaml` (selected, accent) + dim count `3` (problems); `petstore.yaml` | **build** | |
| Sidebar `Mock servers` | rows with status dot (`--env-green`/`--env-gray`) + `:4010` / `stopped` | not rendered | build |
| Toolbar (`tbar`) | title `users.openapi.yaml` + subtitle `OpenAPI 3.1 · 4 paths · 2 warnings, 1 error`; Segmented `Editor | Docs Preview`; vsep; `Sync Collection…` button | **build** | |
| Mock bar (40 px, `--win2`) | Switch + `Mock server http://127.0.0.1:4010` + `from spec + 6 saved examples` + Latency `120` ms / Error rate `5` % | not rendered | build |
| Editor pane (`flex: 1 1 480px`) | YAML, line numbers; warn lines 8/17 tinted `--warn-soft` with `▲ n` in `--warn`; error line 14 tinted `--err-soft` with `● 14` in `--err` (marker sits **in the line-number gutter**) | **build** | |
| Problems pane (`flex: 1 1 340px`, wraps under 820 px) | bar `Problems` + Segmented `All 3 | Errors 1`; `Table` rows: severity glyph + message, mono second line `paths./users/{id}.delete · line 14` (dotted segments, not a JSON pointer); first row selected (accent) | **build** | |
| Mock traffic (under Problems) | bar `Mock traffic` · `last 5`; rows method/path/status/source | not rendered | build |

No artboard (NEEDS-CONFIRM candidates): Docs Preview state, Sync Collection sheet, new/rename/delete spec,
empty states (no specs / spec does not parse), external-change prompt, problem hover/tooltip, "Warnings" filter
(artboard has only All/Errors). Naming: artboard mixes `users.openapi.yaml` and `petstore.yaml` → the list must
accept any `specs/*.{yaml,yml,json}`, not only `*.openapi.yaml` [decision for engine scout].

Fidelity consequence: M9A builds no mock DOM at all; the M9B areas become `exempt` boxes (reason `M9B (UC51)`)
in a **regions** pair, not phase masks (see §5).

## 2. Window vs route

Precedent (checked): `commands/window.rs` `window_open_load_test(open: LoadTestOpen) -> label` →
`windows::open_load_test` (idle engine → `engine.no_workspace`; one window per engine, an open one gets
`loadtest://open` + focus; label `loadtest-<ULID>` via `LOADTEST_PREFIX`/`is_load_test`, binding key `l-<ULID>`,
`forward_workspace_events`, `WindowSpec::load_test` → `index.html?view=loadtest&section=…`, 1280×800, min
900×560, `WindowKind::LoadTest`, `TRAFFIC_LIGHT`). Also touched per kind: `companions_left_by` (closes
runner/loadtest windows with the last main window of the engine), `on_window_event` `Focused` arm
(`last_focused`), `lib.rs` `collect_commands!` + `.typ::<LoadTestOpen>()`, `build.rs` `COMMANDS`,
`capabilities/loadtest.json` (windows `loadtest-*`, pinned by `tests/contract.rs`
`ac07_d_loadtest_capability_…` and **`ac07_d_capability_files_are_default_settings_workspaces_runner_and_loadtest`**).
UI: `main.ts` `view` switch (`LoadTestWindow.svelte`) + `startRunnerMenuBridge()`; `Sidebar.svelte`
`registerCommands({'load-test': loadTestCommand('load'), monitors: …})`; `commands.ts` `CommandId` +
`COMMAND_IDS` (pinned list in `commands.test.ts`), label `palette-cmd-<id>`; `CheatSheet.svelte` list;
menu `menu.rs` `BAR` Request → `Command("load-test", "menu-request-load-test")` (pinned in `tests/menu.rs`
`MENU_COMMANDS`, `ac08_e_…`, `ac12_a_each_menu_has_its_items_in_order` which filters `load-test`). No default
shortcut (`effectiveBindings({}).get('load-test')` = `[]`).

Recommend (one option): **own window, like LoadTest** — the artboard draws its own window/sidebar and M9B's
mock list lives there. `window_open_api_design(open: ApiDesignOpen { spec: Option<String> /* ws-relative */ })`,
label `apidesign-<ULID>`, `WindowKind::ApiDesign`, page `index.html?view=apidesign[&spec=…]`, event
`apidesign://open`, size 1280×800 / min 900×560, capability `capabilities/apidesign.json` (windows
`apidesign-*`: core + drag/show, `dialog:allow-open|save`, `app_info`, `settings_get`, `workspace_tree`,
`workspace_relative_path`, `spec_*`, `import_*` used by sync, `window_open|run_command|close`); `default.json`
adds only `window_open_api_design`. Open from: palette command `api-design` ("API Design…") + menu item
`api-design` in the **Window** menu after `open-window` (a window opener, not a request action; Request menu
is per-request), no default shortcut (like load-test). Not from the main sidebar in M9A (no artboard slot).
UI file: `app/ui/src/ApiDesignWindow.svelte` (UI-HANDOFF says `routes/ApiDesign.svelte`, but the repo has no
`routes/`; follow `LoadTestWindow.svelte` + `lib/components/apidesign/*` + `lib/stores/apidesign.ts`).
Menu bridge: `startRunnerMenuBridge` ignores `save` and runs `undo` as `document.execCommand` — ApiDesign needs
its own small bridge (`save` → flush spec, `undo`/redo → `@codemirror/commands` `undo(view)`, `close-tab` →
`window_close`, `APP_COMMANDS` forwarded), else ⌘S from the menu accelerator does nothing [INFERENCE: menu
accelerators are consumed by the native menu on macOS, so the keydown never reaches the page].

## 3. Editor

- `lib/cm/index.ts` `createEditor(EditorOptions{parent, doc, lang: RawLang, extensions, highlight})` =
  `basicSetup` + body-tooltips + token theme + `syntaxHighlightStyle` + `languageFor(lang)`. `RawLang` is a
  generated model enum (`crates/model` `RawLang` = json|xml|text|html|javascript) — do **not** add `yaml` there
  (would touch model + bindings + body editors); pass `lang: 'text'` + `extensions: [yaml()|json(), specLint]`,
  or add a sibling `specExtensions(kind)` in new `lib/cm/spec.ts` (precedent `lib/cm/graphql.ts`, its own module).
- Lint pattern (graphql.ts): `linter(view => Diagnostic[])` + `forceLinting(view)` after async results. For the
  spec: `linter(async view => (await ipc.call('spec_lint', {text})).map(toDiagnostic), {delay: 300})` — the
  engine owns parsing (AR-04); UI only maps line/col → `doc.line(n).from + col - 1`.
- Artboard gutter ≠ stock `lintGutter` (separate column, icons). Match the artboard with `@codemirror/view`
  `lineNumberMarkers` (replace the number with `▲ 8` / `● 14`, coloured) + `gutterLineClass` + a line
  decoration for the `--warn-soft`/`--err-soft` tint (all three exist in the installed `@codemirror/view`).
  Theme rules go in the shared `theme` in `cm/index.ts` (`.cm-gutter-lint` sizing already there).
- Dependency: `@codemirror/lang-yaml` **6.1.4** (npm latest, MIT, deps `@lezer/yaml` 1.1.0 MIT + already-present
  `@lezer/*`/`@codemirror/*`). Spike: `pnpm add -E --offline` → `ERR_PNPM_NO_OFFLINE_META` (not in the local
  store/metadata cache) → **needs network**; online `--lockfile-only` resolves in 0.6 s, lock grows by exactly 2
  packages (+25 lines). Pin with `pnpm -C app/ui add -E @codemirror/lang-yaml@6.1.4`. KNOWLEDGE failure (Lucide
  T3): a red test reading `package.json`/`pnpm-lock.yaml` must use `process.getBuiltinModule('node:fs')`, never
  `import 'node:fs'`; keep the install in a non-red-first task or follow `foundation.test.ts`/guards `ac05_a`.
  Load `lang-yaml` via `import()` like graphql (startup bundle).
- Save model — recommend **autosave** (debounced ~800 ms + flush on ⌘S/blur/window close) through an engine
  `spec_save(path, text, expected_hash)` (atomic, AR-23): the artboard has no Save button and no dirty mark, and
  `companions_left_by` force-closes companion windows with the last main window (an explicit-save buffer would
  be lost) [D-candidate, NEEDS-CONFIRM vs explicit save].
- External change (AR-25): file-conflict precedent is per-request and field-wise
  (`tabs/ConflictDialog.svelte` + `request_conflict_versions`/`request_resolve_conflict`, `ConflictKind`
  `ChangedOnDisk|DeletedOnDisk`), not reusable for raw text. Recommend: clean buffer → reload in place keeping
  selection/scroll; pending edits → kit `Alert` bar over the editor "Changed on disk — Reload · Keep mine"
  (Keep mine = save with the new base hash); deleted → same bar "Deleted on disk — Save again · Close". No
  artboard → NEEDS-CONFIRM. Event: reuse `workspace://changed` only if it carries spec paths; else a new
  `spec://changed` (engine scout owns).

## 4. Problems, Docs preview, Sync sheet — kit map (`app/ui/src/lib/ui/*`, guard-enforced)

Kit present: `Segmented` (Editor|Docs Preview, All|Errors), `Table` (problems, `testid`, rows must be
`data-table`-marked per guards `ac04_f`), `Button`/`ToolbarButton`/`Toolbar` (`title`, `subtitle`), `Sheet`
(`title`, `width`, `footer`), `Check`, `PopUp`, `FormRow`, `Alert`, `Empty`, `Icon` (Lucide only, `ac05_d` bans
inline svg), `MethodBadge`, `StatusPill`, `Tag`, `Switch` (M9B), `SearchField`, `Menu`, `WarningsSheet`.
Sidebar rows use the design classes `.sec`/`.row` from `components.css` (as `LoadSidebar.svelte`); guard
`ac04_a` forbids restyling design classes outside the kit. Nothing new is needed in the kit for M9A.
- **Problems**: `SpecProblems.svelte` = bar + `Segmented` + `Table`; row click → select + move editor cursor to
  the line + `scrollIntoView`; gutter marker click → select row. Path line = `path.join('.')`, `line n` via
  Fluent. Severity glyph must not be colour-only (a11y: `aria-label` / sr text "error"/"warning"). Count
  subtitle + Segmented labels use Fluent plurals. Engine contract agreed with ScoutM9aEngine (detail in
  `scout-engine.md`): `spec_lint(text, path) -> SpecLint {version: Option<String>, paths, operations, problems
  (sorted by line), errors, warnings}`; `SpecProblem {rule, code: "spec.*", severity: Error|Warning|Hint,
  path: Vec<String> (UI joins with "."), line, column, end_line, end_column (1-based, key token, always set),
  args, message (en fallback)}`; syntax errors = one `spec.syntax` problem. `spec_list() -> Vec<SpecEntry {path,
  name, version, errors, warnings, revision}>` (counts from the saved file); the open spec's row and toolbar use
  the live `spec_lint` counts. UI debounces lint ~300 ms and drops stale replies (a request counter). Hints: no
  artboard glyph or filter → show under All with a dim glyph, not in the sidebar count (NEEDS-CONFIRM; engine
  emits Hint only for the info-description rule, so the demo stays 1 error / 2 warnings). Subtitle version:
  `version` is the raw `openapi` value; UI shows major.minor (first two dot parts) — formatting, AR-04 ok.
- **Docs preview**: reuse look of M2 docs (`components/docs`: `MarkdownView.svelte` → `lib/markdown.ts`
  `renderMarkdown` (marked + DOMPurify allowlist, dynamic import), `Table`, `MethodBadge`, `StatusPill`,
  `docs-view.ts` `endpointPath`). `CollectionDocs.svelte` is bound to the `docs` store/collection entries → do
  not reuse it; build `SpecDocs.svelte` from the pieces over an engine `SpecDoc`. No artboard → NEEDS-CONFIRM;
  responsive-scored only.
- **Sync sheet**: `SpecSyncSheet.svelte` in the Import sheet look (`import/ImportDialog.svelte`: `Sheet` +
  `Table` with `Check` rows, `PopUp` target, warnings list with `data-code`, `testid` naming `import-row*`):
  sections Added / Updated (field chips) / Kept edits (conflicts, default keep) / Orphaned (unchecked delete);
  target = linked collection or "New collection". First generate = same sheet, all Added. Undo via existing
  notify/undo path. No artboard → NEEDS-CONFIRM.
- New spec / rename / delete: `+` button at the `Specs` head (precedent D54: `+` at the head of `Load tests`) +
  native context menu (`native-menu.ts` `openContextMenu`); empty state `Empty` "No specs yet · New Spec ·
  Import file…". No artboard.

## 5. Fidelity, responsive, contrast, i18n, a11y

- Ref: add `'ApiDesignDark': ('ApiDesign', 'dark=true')` to `VARIANTS` in `tools/fidelity/render-refs.sh`;
  run it to create `refs/ApiDesign.png` + `refs/ApiDesignDark.png` (board 1440×900, desk + menu bar outside the
  window, found by `find_frame` like LoadTest).
- Pairs `apidesign-light`, `apidesign-dark` in `screens.json` (screen `apidesign`): native masks copied from
  `loadtest-light` (traffic lights, 4 corners, 4 borders); **regions** measured on fixture + mockup DOM:
  `sidebar specs`, `toolbar`, `editor`, `problems`; **exempt** (reason `M9B (UC51)`): ref boxes of the
  `Mock servers` section, the mock bar, the `Mock traffic` block; app box of the freed 40 px / empty area. No
  `"phase": "M9B"` masks → M9B swaps exempt → regions instead of deleting masks (KNOWLEDGE: removing a phase mask
  breaks earlier pin tests `dev/fixture-m5a.test.ts`; M8B precedent ended with no phase masks).
- Fixture: `dev/screens/apidesign.ts` (pattern `dev/screens/loadtest.ts`: mounts the window component, IPC
  handlers via `FixtureHandlers`) with the artboard text (17 lines, 3 problems, first selected, 2 specs);
  register `'apidesign'` (+ `apidesign-docs`, `apidesign-sync` for responsive) in `dev/fixture.ts` screen list
  and the pinned tables `dev/fixture.test.ts`, `tests/acceptance/design-fixture-screens.test.ts`,
  `tests/acceptance/m4r/fixture.test.ts`. `dev/fixture-data.ts` only if main-window data changes (it does not
  for M9A).
- Responsive (`tools/fidelity/responsive.js` screen array, like `loadtest`/`loadtest-vi`): `apidesign`,
  `apidesign-vi`, `apidesign-docs`, `apidesign-sync` (+`-vi`) × 1024×700 / 1285×810 / 1600×1000; long
  file name + long problem message must ellipsize with `title` (AR-126); Problems wraps under the editor below
  ~820 px (artboard `flex-wrap`).
- Contrast (`lib/styles/contrast.test.ts` + `tests/acceptance/design-contrast.test.ts`): new pairs
  `--warn` on `--warn-soft over --bg`, `--err` on `--err-soft over --bg` (gutter numbers on tinted lines; not
  covered today — `warn-soft` appears nowhere in contrast.test), both themes, ≥ 4.5; selected problem row uses
  `--sel-fg`/accent pairs already tested.
- i18n: new `locales/{en,vi}/apidesign.ftl` (UI glob + `crates/i18n/build.rs` pick up any `*.ftl`, no
  registration); keys `menu-window-api-design` in `menu.ftl`, `palette-cmd-api-design` in `palette.ftl`,
  `spec.*` codes in `errors.ftl` (both langs). Traps: Fluent select closing `}` must be indented (M5C/M8B),
  no em dash in any `.ftl` (`no-em-dash.test.ts`), `touch crates/i18n/build.rs` when the embedded ftl is stale.
- a11y guards `tests/acceptance/m4r/guards.test.ts`: kit-only design classes, no half-pixel borders,
  focus ring `0 0 0 3px var(--focus)`, tables marked, Lucide pinned, no inline svg. Plus: CM editor needs an
  `aria-label`; Problems list keyboard-navigable (arrow keys like other tables), Segmented is the kit radio.
- Evidence: always pass `--evidence <dir>` to `capture`/`compare.py`/`responsive.js` from worktrees (M8B D14);
  default dirs `evidence/fidelity`, `evidence/responsive`. Source hash covers `app/ui/src` + `locales` +
  tests + `bindings.ts` → capture is the **last** UI task (M8B D12; KNOWLEDGE "stale capture").
- Acceptance layout (M8B precedent `tests/acceptance/m8b/{helpers,i18n,kinds,realtime-mqtt,soap}.test.ts`):
  `tests/acceptance/m9a/{helpers.ts, window.test.ts, editor-lint.test.ts, docs.test.ts, sync.test.ts,
  i18n.test.ts}`; helpers mock IPC (`../harness` `World`), find by `data-testid`/role/Fluent text only; test
  names `acNN_x_…`.

## 6. AC estimate (UI part) + task hints

UI ≈ 13 AC of the phase's ~26: window/route/capability/menu/palette (2), spec list + new/rename/delete + empty
(1), editor + YAML/JSON + autosave (1), external change bar (1), Problems + gutter + navigation (2), docs preview
(1), sync sheet (2), i18n (1), fidelity pair (1), responsive + contrast + a11y (1).

Tasks (file ownership, no overlap):
1. **Shell**: `app/src-tauri/src/{windows.rs, commands/window.rs, menu.rs, lib.rs}`, `build.rs`,
   `capabilities/apidesign.json` + `default.json`, `tests/{contract.rs, menu.rs}` pins, `main.ts` view branch,
   `ApiDesignWindow.svelte` skeleton, `commands.ts` + `commands.test.ts` + `CheatSheet.svelte`, menu bridge,
   `menu.ftl`/`palette.ftl`. Depends on engine IPC stubs (bindings).
2. **Editor**: dep install (`package.json`, `pnpm-lock.yaml`), `lib/cm/spec.ts` (+ theme lines in
   `cm/index.ts`), `components/apidesign/{SpecSidebar, SpecEditor, ChangedOnDiskBar}.svelte`,
   `stores/apidesign.ts`.
3. **Problems**: `components/apidesign/SpecProblems.svelte` (+ gutter wiring via the store API of task 2;
   consumes `SpecLint`/`SpecProblem` as above).
4. **Docs**: `components/apidesign/SpecDocs.svelte`.
5. **Sync**: `components/apidesign/SpecSyncSheet.svelte`.
6. **Locales** `locales/{en,vi}/apidesign.ftl` + `errors.ftl` keys — either one owner after 2–5 or each task
   appends its own block (risk: same-file merges; prefer per-task blocks with a header comment).
7. **Fidelity (last)**: `render-refs.sh`, `refs/ApiDesign*.png`, `screens.json`, `responsive.js`,
   `dev/screens/apidesign*.ts`, `dev/fixture.ts` + 3 pinned screen tables, contrast pairs, capture + compare +
   responsive evidence. Nothing in `app/ui/src`, locales, bindings may change after it.

Top risks: (1) cross-phase pins (capability file list, menu order, `COMMAND_IDS`, fixture screen tables) — list
them in the task contract; (2) ⌘S/undo from the native menu in a secondary window (bridge); (3) gutter look vs
stock `lintGutter` (fidelity drift if not custom); (4) network-only dep install; (5) autosave vs AR-25 wording.

## Bổ sung bản đồ

- `docs/knowledge/modules/app.md`/`ui.md` have per-window sections (Runner, Load test) but no **"New window kind"
  recipe** in the "Want to change X" tables: `WindowKind` + prefix/`is_*` + `WindowSpec::<kind>` + `open_*` +
  `companions_left_by` + `Focused` arm + `collect_commands!`/`.typ` + `build.rs` + capability JSON + the
  `tests/contract.rs` capability-file pin + `main.ts` view + menu bridge choice.
- `lib/menu-bridge.ts` `startRunnerMenuBridge` semantics (ignores `save`, `undo` via `execCommand`,
  `APP_COMMANDS` forwarded) are only noted for the runner; secondary windows with editors need another bridge.
- `lib/cm`: no note that `RawLang` is a model enum (adding a language there touches model + bindings), nor of
  the `lineNumberMarkers`/`gutterLineClass` route for artboard-style gutters.
- Fidelity: README explains regions/exempt but the map lacks "future-phase area = exempt box, not phase mask"
  as the preferred pattern.
- No raw-text file conflict precedent (ConflictDialog is per-request, field-wise) — record whatever M9A decides.
