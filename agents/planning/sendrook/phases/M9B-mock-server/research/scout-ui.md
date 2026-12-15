# M9B-mock-server — scout: UI, IPC surface, fidelity (2026-12-15)

Scope: the UI half of ROADMAP M9B ("… traffic log, bật/tắt trong cửa sổ ApiDesign + `sendrook mock`", UC51). Engine, CLI and IPC internals are in `scout-engine.md` (names below follow it: `MockSource`, `SavedMock`, `MockInfo`, `MockHit`, `MockEvent`, commands `mock_start/stop/list/traffic`, `mock_server_list/save/delete`). Base: M9A is shipped (window, store, fixtures, `apidesign-light/dark` pairs with three `exempt` mock areas).

## 1. What the artboard shows (`docs/design/sendrook-ui/source/ApiDesign.dc.html`, ref `tools/fidelity/refs/ApiDesign{,Dark}.png`, 1440×900, window 1416×854)

**Sidebar › Mock servers** (under the Specs list, same `nav`):
- heading `.sec` "Mock servers" (no + button, unlike Specs);
- row `button.row`: `.dotc` `var(--env-green)` + "Users mock" + `.dim` ":4010" (running);
- row `button.row`: `.dotc` `var(--env-gray)` + "Petstore mock" + `.dim` "stopped". No row is selected; the dot is `aria-hidden` (state is carried by the text).

**Mock bar** (`div.bar`, height 40 px, `background: var(--win2)` = `--bg-2` in `tokens/mac.css`, gap 12 px), between the toolbar and the panes, left to right:
- `input.switch` checked, `aria-label="users.openapi.yaml"`;
- "**Mock server**" (600) + mono "http://127.0.0.1:4010";
- `.cap` "from spec + 6 saved examples";
- spacer; `.cap` "Latency" + mono input width 60 value "120" + `.cap` "ms";
- `.cap` "Error rate" + mono input width 46 value "5" + `.cap` "%".
- Artboard bug: both inputs have `aria-label="Mock server"`; the app must label them Latency / Error rate.

**Mock traffic** (inside the Problems `aside`, after the problems table): `div.bar` with `border-top` hairline, `margin-top: 12px`: "**Mock traffic**" (12 px bold) + spacer + `.cap` "last 5". Then `table.tbl` without header, 4 rows (not 5):

| method (58 px, `.meth m-*`) | path (mono) | status (mono, 50 px) | source (`.dim`, 42 %) |
|---|---|---|---|
| GET | /users?page=1 | 200 | example “page 1” |
| POST | /users | 201 | example “201 Created” |
| POST | /users | 500 (`color: var(--err)`) | injected error |
| GET | /users/43 | 200 | generated from schema |

Order reads chronologically (oldest first) [INFERENCE]. 2xx is plain `--fg`, not `--ok`: do not reuse `statusTone` (`components/examples/status-tone.ts`, which paints 2xx green); colour only ≥ 400 with `--err`.

**States not drawn:** no mock for the open spec, stopped mock in the bar, start failure (`mock.port_in_use`), no traffic yet, mock create/rename/delete, network bind (AR-132), Docs Preview with the bar. Only the running Users mock is drawn.

**Pair-level `exempt` today** (`tools/fidelity/screens.json`, `apidesign-light` and `apidesign-dark`, identical; boxes `x,y,w,h`):

| name | app | ref |
|---|---|---|
| Mock servers | 0,134,240,720 | 0,134,240,720 |
| mock bar | 240,815,1176,39 | 240,44,1176,39 |
| Mock traffic | 898,229,518,625 | 898,268,518,586 |

Regions today: `sidebar specs` 0,0,240,134 (both); `toolbar` 240,0,1176,44 (both); `editor` app 240,44,658,771 / ref 240,83,658,771; `problems` app 898,44,518,185 / ref 898,83,518,185. The 39 px shift disappears once the bar exists.

## 2. Fitting the existing ApiDesign UI

**Window `ApiDesignWindow.svelte`.** Today: `aside.side` → `SpecSidebar`; `main.content` → `SpecToolbar`, then `.docs` or `.panes` (`.editor` + `.problems`). Changes:
- sidebar: mount `MockServerList` after `SpecSidebar` in the aside. Trap: `SpecSidebar`'s `nav.lists` is `flex: 1; overflow-y: auto`, so a sibling lands at the bottom. Either move the scroll to one wrapper in the window (`.side` gets the scroll container, `.lists` loses `flex: 1`) or render the mock section inside `SpecSidebar`. Recommend the wrapper: the two lists stay separate components (disjoint files) and scroll together as on the artboard.
- `MockBar` between `SpecToolbar` and the `{#if $view}` block, shown for both views (it belongs to the spec, not the editor) and only when a spec is open.
- `.problems`: `SpecProblems` then `MockTraffic`. `.spec-problems` is `flex: 1` with `.list` scrolling; change it to `flex: 0 1 auto` with the list scrolling under a max (e.g. `max-block-size: 50%`), and `MockTraffic` `flex: 1`. Problems region height 185 = bar + 3 rows; the traffic bar starts at y 268 with its 12 px top margin. Hide `MockTraffic` when the open spec has no mock (Problems then fills as today).
- `onMount`: add `followMocks()` to `stops` (same `keep` pattern as `startSpecEditor`), and load `mock_server_list` + `mock_list` in `start()`.

**Store** new `lib/stores/mock.ts` (not in `apidesign.ts`, keeps M9A's store untouched):
- `mocks` = saved mocks (`mock_server_list`) joined with runtime state (`mock_list`, keyed by id): `{ saved: SavedMock, info: MockInfo | null }`;
- `mockOf(specPath)` derived: the saved mock whose `source` is `Spec { path }` = `$current.path`;
- `traffic` = `Map<mockId, MockHit[]>`, last 5, seeded from `mock_traffic(id)` on start/window open, appended from `mock://traffic`, deduped by `seq` (seed and event can overlap);
- `toggle(spec)`: no saved mock → `mock_server_save` (engine names it, port 4010) then `mock_start`; running → `mock_stop`; errors via `notify.error(errorInfo(e))` and kept on the bar (port in use is the common one);
- `setKnobs(id, latency, errorRate)`: debounced `mock_server_save` (300 ms, the spec editor's style). NEEDS-CONFIRM with engine: the artboard edits knobs on a running mock, so a save must reach the running `Knobs` live (no restart).
- `followMocks()` = `listenWindow<MockHit>('mock://traffic')` + `listenWindow<MockInfo>('mock://changed')` → resolves to the stop function.

**Event pattern to copy.** Rust: `windows.rs` `forward_spec_events` (one task per engine, `engine.subscribe_specs()`, `emit_to` each `is_api_design` label of `labels_of(&engine)`) → `forward_mock_events` with `engine.subscribe_mocks()`, mapping `MockEvent::Traffic` → `mock://traffic`, `Changed` → `mock://changed`; call it from `forward_workspace_events` next to `forward_spec_events`. Always `windows::emit_to` (M7A-D68, KNOWLEDGE tauri#15759). Not the session pattern (`forward_session`, per-tab owner, mpsc) and not `load://<run_id>` (per run id): mocks are engine-scoped and outlive the window. UI side copies `monitors.ts` `followMonitorRuns` (listen, then refetch/merge) with `listenWindow` from `lib/ipc.ts`. `lib.rs` builder needs `.typ::<MockHit>()` and `.typ::<MockInfo>()` beside `SpecChanged`/`ApiDesignOpen` (payload types, comment "Payloads of `mock://traffic`, `mock://changed`").

**Kit to reuse** (`lib/ui/`): `Switch` (`role="switch"`, `label` required: use `apidesign-mock-toggle`), `TextField` (`mono`, `invalid`, `help` for a bad value, as `LoadSetupBar`), `Table` (`data-table`, stripes on `--bg-toolbar`), `MethodBadge` (renders `.meth m-*`), `Empty` (no traffic yet), `Button`/`Icon` if a row action is shown; `.dotc` + `env-green`/`env-gray` classes as `LoadSidebar` monitors rows (`m.last ? DOT[...] : 'env-gray'`); `openContextMenu` (`lib/native-menu`) for the row menu like `SpecSidebar.rowMenu`; `tCode` for error codes; `.bar`, `.cap`, `.sp`, `.mono`, `.dim` classes from `components.css`. The URL is a link-free mono span (copy via context menu is optional, NEEDS-CONFIRM).

**Rows and actions.** Mock row: dot + name + `:port` (running, from `MockInfo.port`) or `stopped`; click opens its spec (`openSpec(path)`) when the source is a spec; context menu Start/Stop, Delete (`mock_server_delete`, stops first). Collection-only mocks (`MockSource::Collection`) list too; click does nothing but select (no spec to open) — CLI is their main entry in M9B. No create/rename UI (no artboard): the bar's switch creates the spec's mock (engine scout: name = `info.title` + " mock"; note the artboard shows "Users mock" for title "Users API", so the fixture sets names explicitly).

**Fluent** — new file `locales/{en,vi}/apidesign-mock.ftl` (glob-loaded by `lib/i18n/index.ts`; `m4r/guards.test.ts` `ac27_a` checks en = vi keys, `ac27_b` no em dash):

| key | en | vi (proposed) |
|---|---|---|
| apidesign-mock-servers | Mock servers | Máy chủ mock |
| apidesign-mock-port | :{ $port } | :{ $port } |
| apidesign-mock-stopped | stopped | đã dừng |
| apidesign-mock-start / -stop / -delete | Start / Stop / Delete | Bật / Dừng / Xoá |
| apidesign-mock-server | Mock server | Máy chủ mock |
| apidesign-mock-toggle | Mock server for { $name } | Máy chủ mock cho { $name } |
| apidesign-mock-source | plural: from spec / from spec + { $examples } saved examples / from { $examples } saved examples | từ spec / từ spec + { $examples } ví dụ đã lưu / từ { $examples } ví dụ đã lưu |
| apidesign-mock-latency / -ms | Latency / ms | Độ trễ / ms |
| apidesign-mock-error-rate / -percent | Error rate / % | Tỉ lệ lỗi / % |
| apidesign-mock-traffic | Mock traffic | Lưu lượng mock |
| apidesign-mock-traffic-last | last { $count } | { $count } gần nhất |
| apidesign-mock-traffic-none | No calls yet. | Chưa có lượt gọi. |
| apidesign-mock-hit-example | example “{ $name }” | ví dụ “{ $name }” |
| apidesign-mock-hit-spec-example | spec example | ví dụ trong spec |
| apidesign-mock-hit-generated | generated from schema | sinh từ schema |
| apidesign-mock-hit-injected | injected error | lỗi giả lập |
| apidesign-mock-hit-no-route / -method | no matching route / method not allowed | không có route khớp / phương thức không được phép |

`$examples` 0 → the "from spec" branch (selector on a number, en `[0]`/`[one]`/`*[other]`). Error codes `mock-port_in_use`, `mock-bind_failed`, `mock-already_running`, `mock-network_disabled`, `mock-network_exposed`, `mock-not_found` go in `errors.ftl` en + vi (engine/model task owns `errors.ftl`). Add a `m9b/i18n.test.ts` list "vi differs from en" (pattern `m9a/i18n.test.ts`), excluding `-port`, `-ms`, `-percent`.

## 3. Fidelity after M9B

**`screens.json`**, both pairs: delete `exempt` (or leave `[]`); regions become, app = ref:

| region | box |
|---|---|
| sidebar specs | 0,0,240,134 (unchanged) |
| mock servers | 0,134,240,720 (heading, 2 rows, empty sidebar below) |
| toolbar | 240,0,1176,44 (unchanged) |
| mock bar | 240,44,1176,39 |
| editor | 240,83,658,771 (app moves down 39 px) |
| problems | 898,83,518,185 |
| mock traffic | 898,268,518,586 |

The union covers the 1416×854 window (`compare.py` `uncovered` check). The D65 Problems-segment mask at `1278,91` now lines up on both sides ([INFERENCE] in M9A it covered only the ref segment; the app one sat 39 px higher). Possible new mask: the `Switch` if its native look differs from the artboard's `input.switch` (check `loadtest` pairs; give it phase `D65`-style shared reason, never an `M9B` phase). Re-measure boxes on both DOMs before freezing (KNOWLEDGE: boxes come from DOM, not guesses).

**Pin tests to change in the same task** (KNOWLEDGE 2026-12-13 "a fidelity mask removed in a later phase breaks the earlier phase's config pin"): `app/ui/src/dev/fixture.test.ts` describe with `AC-32.c` — regions list `['sidebar specs','toolbar','editor','problems']` → the 7 names; the "exempts the three mock areas … M9B (UC51)" case becomes "no exempt entry"; the no-M9-phase-mask case stays (extend to `M9B`).

**Fixture screens** (`app/ui/src/dev/`):
- `fixture-data.ts` `fixtureIpc`: defaults `mock_server_list: () => []`, `mock_list: () => []`, `mock_traffic: () => []` so every other screen (and `apidesign-docs/-sync/-name/-delete`) keeps working with no bar row data;
- `screens/apidesign.ts` `apiDesignWindow()`: reset the mock store too (like `specs.set([])`); the `apidesign` screen passes Users mock (source `specs/users.openapi.yaml`, running, port 4010, latency 120, error rate 5, examples 6) + Petstore mock (`specs/petstore.yaml`, stopped) and the 4 hits of §1; wait for `[data-testid="mock-hit"]` too;
- new `screens/apidesign-mock.ts`: the open spec's mock stopped with a `mock.port_in_use` error on the bar, and a spec with no mock in the list (switch off, traffic hidden) — exercises the undrawn states for responsive only;
- register in `fixture.ts` `FIXTURE_SCREENS`, `fixture.test.ts` screen table + responsive id list, `tests/acceptance/design-fixture-screens.test.ts`, `tests/acceptance/m4r/fixture.test.ts`.

**Responsive** (`tools/fidelity/responsive.js` list): `apidesign`/`apidesign-vi` already exist and now include the bar (vi "Độ trễ", "Tỉ lệ lỗi", "từ spec + 6 ví dụ đã lưu" at 1024 px: content width 784 px, bar ≈ 700 px en [INFERENCE] → the source caption must ellipsize with a `title`, never clip); add `apidesign-mock`, `apidesign-mock-vi`; `apidesign-docs` now shows the bar too (no new entry). If the AR-132 toggle ships (D-candidate 4): `settings-network`, `settings-network-vi` with a new fixture screen.

**Contrast** (`lib/styles/contrast.test.ts`): text on the bar (`--fg`, `--fg-2` on `--bg-2`), methods `--m-*` and `--err` on `--bg`/`--bg-toolbar` stripes, `--fg-2` on `--bg-sidebar` are already in the D10 matrix (`SURFACES`). Add a named `describe('mock server', …)` pinning the pairs the panel relies on, as `spec lint marks` does: `--err` on `--bg-toolbar` and on `--bg` (500 status on a striped row), `--fg-2` on `--bg-2` (bar caps), `--fg` on `--field-bg` (knob values). Dots `--env-green`/`--env-gray` are decoration (status also as text), not held to 3:1.

## 4. IPC and capabilities

- Commands (engine scout T9, `app/src-tauri/src/commands/mock.rs`, each body ≤ 20 lines, `<domain>_<verb>` AR-61): `mock_start(id)`, `mock_stop(id)`, `mock_list()`, `mock_traffic(id)`, `mock_server_list()`, `mock_server_save(mock)`, `mock_server_delete(id)`. Register in `lib.rs` `invoke_handler` and `build.rs` `COMMANDS` (after `spec_sync_undo`); permissions TOML are autogenerated.
- `capabilities/apidesign.json`: add `allow-mock-start`, `allow-mock-stop`, `allow-mock-list`, `allow-mock-traffic`, `allow-mock-server-list`, `allow-mock-server-save`, `allow-mock-server-delete`. Nothing to `default.json` (the main window has no mock UI; its count pin `174` in `ac22_d_default_capability_does_not_match_apidesign_windows` stays). If the AR-132 toggle ships, `settings.json` already has `allow-settings-set` (no change).
- `bindings.ts`: regenerate; `tests/bindings.rs` gets a "Model types of mock servers" list (`MockSource`, `SavedMock`, `MockInfo`, `MockHit`, `MockHitSource`, `LocalServers` if kept) and the 7 commands with camelCase args; drift test catches stale bindings (KNOWLEDGE: doc-comment edits change bindings → recapture fidelity last).
- `tests/contract.rs`: `M9B_SIGNATURES` (`assert_ts_signatures` + `assert_wired_into_invoke_handler`), extend `APIDESIGN_COMMANDS` (pinned exact set in `ac22_c_apidesign_capability_is_only_apidesign_windows_with_exactly_the_pinned_permissions`, which also forbids `fs:`/`shell:`/`opener:`/`notification:`), `ac07_d_capability_files_…` unchanged (no new capability file). Event IPC test in `tests/run_ipc/mock_ipc.rs` + `mod` in `run_ipc/main.rs` (no new test binary, M8A-D17); assert traffic through `mock_traffic`, not a raced Rust `listen` (engine scout risk 3).
- **A11y guards:** `tests/acceptance/m4r/guards.test.ts` (kit-only design classes, no half-pixel borders, focus ring, tables `data-table`, no inline svg in screens, ftl key parity, no em dash), `lib/styles/ui-consistency.test.ts` (empty states via `Empty`, switches via kit), `no-hardcoded-style.test.ts`, `no-inline-svg.test.ts`. Labels: switch `aria-label` via `Switch.label`; knob fields labelled by their visible cap (`<label for>` or `aria-label` = `apidesign-mock-latency`); traffic table `aria-label` = `apidesign-mock-traffic`, status column gets a visually-hidden "error" only if colour carries meaning (it does not: the code is the text); mock list `aria-label` = `apidesign-mock-servers`; run state readable as text (":4010"/"stopped").

## 5. AC estimate and UI task split

UI ACs ≈ 8 (+1 if the AR-132 toggle ships): store + events (seed, append, dedupe, last 5, other mock ignored) 1 · sidebar list (rows, dot, port/stopped, open spec, Start/Stop/Delete) 1 · mock bar (switch start/stop + auto-create, URL, source caption plural, knobs save + validation, error state) 2 · traffic panel (columns, ≥400 red, six source labels, "last 5", empty, hidden without mock) 1 · i18n en/vi + vi-differs 1 · responsive + contrast + guards 1 · fidelity regions + capture 1 · (opt) Settings › Network toggle + warning 1. With engine's ≈ 24 → phase ≈ 32–33, no split.

Tasks (files disjoint; all after engine T1 model and T9 IPC/bindings; UI tests in `[file:]` + `[verify:]`, no red audit, M8B-D22):
- **U1 store** — `app/ui/src/lib/stores/mock.ts`, `app/ui/src/lib/stores/mock.test.ts`.
- **U2 components** — `lib/components/apidesign/{MockServerList,MockBar,MockTraffic}.svelte`, `lib/components/apidesign/mock-ui.test.ts`, `locales/{en,vi}/apidesign-mock.ftl`. Needs U1.
- **U3 window wiring** — `ApiDesignWindow.svelte`, `SpecSidebar.svelte` (drop `flex: 1` scroll), `SpecProblems.svelte` (content height), `tests/acceptance/m9b/{window,i18n}.test.ts` (+ `helpers.ts`). Needs U2.
- **U4 (optional) AR-132** — `lib/components/settings/NetworkSettings.svelte`, `locales/{en,vi}/settings.ftl`, `lib/components/settings/network.test.ts`. Independent of U1–U3.
- **U5 fixtures + regions** — `dev/fixture-data.ts`, `dev/fixture.ts`, `dev/fixture.test.ts`, `dev/screens/apidesign.ts`, `dev/screens/apidesign-mock.ts` (+ `settings-network.ts` if U4), `tests/acceptance/design-fixture-screens.test.ts`, `tests/acceptance/m4r/fixture.test.ts`, `tools/fidelity/responsive.js`, `tools/fidelity/screens.json`, `lib/styles/contrast.test.ts`. Needs U3 (and U4).
- **U6 capture (last)** — no source edits: `capture.js` + `compare.py --screens apidesign,…` + `responsive.js --check --evidence` on master after every merge (M8B-D12/D14; KNOWLEDGE: any later edit, even bindings, makes captures stale).

## Recommended decisions (UI)

1. Mock bar shown for any open spec in both views; switch auto-creates the spec's saved mock — artboard shows the bar per spec, and there is no create sheet to draw.
2. Traffic: last 5 in the UI (ring of 200 stays in the engine), oldest first, dedupe by `seq` — matches "last 5" and survives event/seed overlap.
3. Status colour only for ≥ 400 (`--err`), not `statusTone` — artboard draws 2xx plain.
4. AR-132 in M9B: GUI stays loopback-only, no host field and no Settings toggle; CLI `--host` is the explicit opt-in with the warning — no artboard, no GUI host control to make a toggle meaningful (saves U4, 1 AC). Conflicts with scout-engine §5 `LocalServers`; Main decides.
5. Running mocks survive closing the ApiDesign window and stop on workspace close / quit (engine scout) — NEEDS-CONFIRM: there is no indicator in the main window, so a hidden listener remains.
6. Knob edits apply live to a running mock — artboard edits them while it runs; needs an engine hook (scout-engine has none yet).

## Risks
- Sidebar scroll: `SpecSidebar` `.lists` `flex: 1` pushes the mock section to the bottom unless the scroll moves to the window.
- `SpecProblems` fills the column today; the traffic panel needs it content-sized, which changes M9A's responsive at < 820 px (Problems wraps under the editor) — re-run `apidesign` responsive and `m9a` acceptance `AC-33.b`.
- vi bar width at 1024 px; caption must ellipsize.
- Switch native rendering vs artboard `input.switch` may need a shared mask.
- Name rule "title + mock" ≠ artboard "Users mock"; fixture must hard-code names.
- AC-32.c pin in `fixture.test.ts` and `screens.json` must change in one task or verify breaks.

## Bổ sung bản đồ
- `ui.md`: ApiDesign window layout (aside → `SpecSidebar` with scrolling `.lists`; `main` → toolbar, `.panes` `.editor`/`.problems`), store split `stores/apidesign.ts` vs `stores/spec-editor.ts`, and where window-scoped event listeners register (`onMount` `keep`).
- `ui.md`: event-follow patterns by scope: per-tab (`session://<tab>`), per-run (`load://<run_id>`), app-wide (`monitor://ran` via `ipc.listen`), engine-scoped to one window kind (`spec://changed` via `forward_spec_events` + `listenWindow`).
- `ui.md`: `statusTone` paints 2xx green; designs that draw 2xx plain need their own rule.
- `ui.md`/fidelity: pair-level `exempt` entries are pinned by `dev/fixture.test.ts` (AC-32.c); removing them is a coordinated edit with `screens.json`.
- `ui.md`: `fixtureIpc` defaults in `dev/fixture-data.ts` are where new commands get empty answers so unrelated screens keep booting.
- Design tokens: artboard `--win2` = app `--bg-2` (`tokens/mac.css` alias line).
