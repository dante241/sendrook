# M11 scout: Extensions UI (artboard, window, theme system, templates, i18n, fidelity)

## Summary
- **The Extensions artboard is its own window, built like the Git and Runner windows** (`.win` with an `aside.side` and `main.content`, no status bar, no tabs). It covers three things in one place: a sidebar with sections Plugins, Themes and Templates, plus an "Install from File…" foot bar, and a detail pane. There is one board, `Extensions.dc.html`, with a `dark` data-prop and no `ExtensionsDark` export. The handoff (`UI-HANDOFF.md` §7) lists dark variants only for other screens; this one goes dark through `.mac.dark`.
- **Plugins, themes and templates belong to the user, not a workspace.** So the window should be a single app-wide window `extensions`, like `settings` and `workspaces` (`open_single`, idle engine). It should not be per engine like `git-<ULID>`.
- **Theming already runs through one place in every window:** `windowLook(root)` (`lib/styles/window-look.ts`) plus `applyAppearance` (`appearance.ts`), with the system accent arriving as `APPEARANCE_CHANGED`. A custom theme fits as a third input to `windowLook`: `look.theme(tokens)`, fed by `AppInfo.theme` at boot and a new app-wide event `theme://changed`. It writes allowlisted token overrides inline on `<html>` for the current light/dark mode.
- **Accent conflict:** `applyAppearance` writes `--accent` inline and its `null` path removes `INLINE` names. A theme that sets `--accent` must feed `applyAppearance` as the accent source; otherwise the system accent erases it.
- **CodeMirror follows the theme with no extra work:** `cm/index.ts` and `syntaxHighlightStyle` use `var(--c-*)` and `var(--editor-font)`, which falls back to `var(--mono)`.
- **Settings already has part of the appearance artboard.** The Appearance section has a `PopUp` `settings-theme` with System/Light/Dark (`THEMES`). The artboard adds a second card: **Theme** "Installed from a theme file or plugin", a pop-up with Sendrook Default / Solarized / GitHub / Monokai. No fidelity pair scores the Appearance section (`screens.json` has no "appearance" match), so the new row adds no fidelity risk.
- **Templates and snippets (UC64) have no artboard beyond the two sidebar rows** (`Paginated GET` `request`, `Tenant headers` `snippet`). Insertion plugs into existing places:
  - the sidebar `+` menu (`openNewMenu`, which builds `newRequestMenu`);
  - row context menus (`ctx-new-request`);
  - the palette (`searchPalette` kinds);
  - the `KvTable` row menu (`kv-*`);
  - the body editor (CodeMirror).
- **The only `phase: "M11"` mask** is in pair `auth-types-light`: x 588 y 512, 236×28, reason "Amazon Cognito · Plugin" auth type. It sits wholly inside the native open-menu mask (577,231 266×322). No dev test pins it (grep of `app/ui/src/dev`, `app/ui/tests`, `tools/fidelity` for `M11` finds only `screens.json`). `Main.dc.html` draws the item as `<div class="mi">Amazon Cognito<span class="kbd">Plugin</span></div>` after a separator in the Auth type menu.
- **Name collisions.** "Template" already means three things:
  - `{{…}}` interpolation: crate `sendrook-template`, area `locales/*/template.ftl` (prefix `template-`), error codes `template.*` such as `template.prompt_required`;
  - New Workspace templates (`NewWorkspace.dc.html` `tpl-grid`);
  - UC64 request templates.

  "Snippet" already means code-snippet export (`CodeSnippetDialog`, `request-code`, `ctx-copy-snippet`, `export-*` keys). "Theme" already means the light/dark mode (`UserSettings.theme: Theme {System, Light, Dark}`, `settings-theme*`, commands `theme-light|dark|system`). New names must not reuse these prefixes.

## Files
- `docs/design/sendrook-ui/source/Extensions.dc.html`: the artboard (full description below). `canvas.json` gives it 1440×900, title "Plugins, themes, templates — UC56, 60, 64", page `platform`.
- `docs/design/sendrook-ui/source/Settings.dc.html`, `isAppearance` block: Appearance swatches (Light/Dark/Auto, 66×44), Accent row, Editor font, Interface size, Reduce motion, then the **Theme** card (pop-up, min-width 160 px).
- `docs/design/sendrook-ui/source/Main.dc.html`, `authMenu`: the Auth type menu (250 px wide) ending in separator + "Amazon Cognito" with a `kbd` "Plugin".
- `docs/design/sendrook-ui/UI-HANDOFF.md` §7: `Extensions` = "Plugins, themes, templates — UC56, 60, 64", suggested `routes/Extensions.svelte`.
- `docs/design/sendrook-ui/tokens/mac.css`: base classes, then the Tahoe layer (`.mac{…}`), which sets the real sizes. `tools/fidelity/flush-sidebar.css` makes the floating sidebar flush in refs.
- `app/src-tauri/src/windows.rs`:
  - `WindowKind` (Main, Settings, Workspaces, Runner, LoadTest, ApiDesign, Git);
  - `WindowSpec::{main, settings, workspaces, runner, load_test, api_design, git}`;
  - `SETTINGS`/`WORKSPACES` label consts, `GIT_PREFIX` + `is_git`;
  - `open_settings` and `open_workspaces`: single window, focus + emit `settings://section` when open;
  - `open_single`: binds to `state.idle`, `build_window`, `set_theme(appearance::native_theme(&theme))`;
  - `open_git`: per engine;
  - `run_command`: sends `menu://command` to the last main window only.
- `app/src-tauri/src/commands/window.rs`: `window_open_settings`, `window_open_git`, `window_run_command`, `window_has_main`, `window_close`.
- `app/src-tauri/src/menu.rs`:
  - `BAR`: the App menu has `open-settings`; File has `new-request`, …, `import-open`; the Window menu ends `api-design`, `git-open`;
  - `on_menu_event` sends to the **focused** window only;
  - `MENU_COMMAND_EVENT`.
- `app/src-tauri/capabilities/{default,settings,workspaces,runner,loadtest,apidesign,git}.json`. `settings.json` is the closest precedent: `core:default`, `core:event:default`, `core:window:allow-start-dragging`, `core:window:allow-show`, `dialog:allow-open`, `allow-app-info`, `allow-settings-get/set`, `allow-window-run-command`, `allow-window-has-main`, …
- `app/src-tauri/src/appearance.rs` `native_theme(&Theme)`: the native window theme, light/dark only.
- `crates/model/src/user.rs`: `UserSettings` (`theme: Theme`, `editor_font`, `editor_font_size`, `ui_zoom_pct`, `#[serde(default)]`, `extra: Extra` flatten) and `enum Theme { System, Light, Dark }`.
- `app/ui/src/main.ts`: picks the entry by `?view=` (settings, workspaces, runner, loadtest, apidesign, git, else `App`) and starts `start*MenuBridge`. The dev `?fixture=` branch goes first.
- `app/ui/src/GitWindow.svelte`: the template for a secondary entry:
  - `windowLook(document.documentElement)`;
  - `boot()`: `app_info` → `settings.load` → `applyPlatform` → `look.appearance` → `revealWindow`;
  - `ipc.listen(APPEARANCE_CHANGED, look.appearance)`;
  - `$effect(() => look.settings($settings))`, `$lang`, `<ErrorCard />`;
  - `data-window-inactive` toggled from `onFocusChanged`.
- `app/ui/src/SettingsWindow.svelte`: the single-window precedent (`listenWindow('settings://section')`).
- `app/ui/src/lib/menu-bridge.ts`:
  - `APP_COMMANDS` (new-request, new-workspace, open-folder, open-workspaces, import-open, open-settings);
  - `runInGit` (close-tab → `window_close`, app commands → `window_run_command`, undo/redo → `execCommand`);
  - `startGitMenuBridge`.
- `app/ui/src/lib/styles/window-look.ts`: `windowLook(root).{appearance(next), settings(s)}`. It sets `--editor-font`, `--editor-font-size`, `--ui-zoom` inline and `data-theme` (System follows `matchMedia('(prefers-color-scheme: dark)')`), and runs `applyAppearance` again on every theme change.
- `app/ui/src/lib/styles/appearance.ts`:
  - `APPEARANCE_CHANGED = 'appearance://changed'`, `applyPlatform`;
  - `applyAppearance(root, appearance|null)` writes `INLINE = ['--accent','--focus','--fg-on-accent','--accent-tint','--sel-fg','--sel-meth-mix']` using `TINT_ALPHA`, `FOCUS_ALPHA`, `SEL_GROUNDS`, `METHOD_COLORS`, `textShare`, `selectedText`;
  - `revealWindow`.
- `app/ui/src/lib/styles/tokens.css`:
  - `:root` (light), `:root[data-theme='dark']`, `:root.platform-macos` (`--bg-app: transparent`, translucent `--bg-sidebar`, `--hairline: .5px`);
  - `@media (prefers-contrast: more)` (`--fg-2/3/ph`, `--sep`, opaque sidebar);
  - `@media (prefers-reduced-motion)`.
- `app/ui/src/lib/styles/no-hardcoded-style.test.ts`:
  - `RUNTIME_VARIABLES = ['--editor-font','--editor-font-size','--ui-zoom']`;
  - `RUNTIME_GEOMETRY` (file → properties allowed to take a runtime `{expr}` inline; `dev/DesignSystem.svelte` is the precedent for `background`);
  - `styleViolations` (a runtime inline value is a violation unless listed);
  - `sourceTrees` (one describe per `components/<dir>`, computed);
  - `describe('source tree components/git')`.
- `app/ui/src/lib/styles/{ui-consistency,contrast}.test.ts`, `no-inline-svg.test.ts`.
- `app/ui/src/lib/ui/icons.ts`: `ICON_NAMES` + `ICONS` (Lucide). There is **no** `puzzle`, `panels-top-left`, `palette` or `swatch-book` yet.
- `app/ui/src/lib/ui/{Button,Card,FormRow,Switch,Check,IconTile,Empty,Alert,Sheet,PopUp,MenuPopUp,Menu}.svelte`: the kit. `Card` has no "attention" or highlight prop.
- `app/ui/src/lib/components/settings/SettingsScreen.svelte`: `SECTION_IDS`, `SECTIONS` (`appearance: rows ['settings-theme','settings-font','settings-font-size','settings-zoom']`), the `{:else if id === 'appearance'}` branch with `PopUp testid="settings-theme"` over `THEMES`, and `change({...})` → `settings.update`.
- `app/ui/src/lib/stores/settings.ts`: `settings.update(change)` (CAS on revision, `settings.stale_revision` rebase up to `REBASES` 3), `adopt` on `settings://changed`.
- `app/ui/src/lib/commands.ts`: `CommandId`, `COMMAND_IDS`, `defineCommands`, `executeCommand`. `shortcuts.ts` `DEFAULTS` has `git-open` ⌃⇧G and `env-switch` ⌘E; `KeyX` is free.
- `app/ui/src/App.svelte`: `newRequest(kind)` (`workspace.parentFor` → `workspace.createItem(parent,'Request',newRequestName(kind),null,kind)` → `tabs.openPinned`), handlers `'new-request*'`, `setTheme`.
- `app/ui/src/lib/components/sidebar/Sidebar.svelte`: `newRequestMenu(id, create)` (submenu over `REQUEST_KINDS`), `createRequest(parent, kind)`, `openNewMenu(button)` (`new-menu-request`, `new-menu-folder`, `new-menu-collection`), row menu `ctx-new-request` via `newRequestMenu`.
- `app/ui/src/lib/components/kv/KvTable.svelte`: `rowMenu` (`kv-copy-key`, `kv-copy-value`, `kv-toggle`, `kv-move-up/down`, `kv-describe`, `kv-delete`).
- `app/ui/src/lib/components/body/BodyEditor.svelte`: CodeMirror via `createEditor`; no context menu of its own.
- `app/ui/src/lib/palette-search.ts`: `PaletteItem = request | command` and `searchPalette`.
- `app/ui/src/lib/components/auth/auth-fields.ts`: `AUTH_TYPES` (fixed union), `FIELDS`, `startAuth`, `authTypeLabel`. Used by `AuthEditor.svelte`.
- `app/ui/src/lib/template-complete.ts`: `DYNAMIC = ['$uuid','$timestamp','$randomInt']`, hard-coded.
- `app/ui/src/lib/components/import/ImportDialog.svelte`: `t(\`import-format-${row.source.format}\`)`.
- `app/ui/src/dev/fixture.ts`:
  - `FIXTURE_SCREENS` (ends `'git','git-diff','git-branch'`);
  - `FixtureScreenModule {root, setup(ctx)}`;
  - `installFixture` (resets `workspace`, `resetGit`, `mockWindows('main')`, `setMenuBackend`, `setDropBackend`);
  - `SCREEN_MODULES` glob `./screens/*.ts`.
- `app/ui/src/dev/screens/git.ts`: the precedent screen module (`ctx.mockIpc(gitWindowHandlers(true))`, `ctx.mount(GitWindow, {})`, `shown(...)`). `dev/fixture-data.ts` has `fixtureData`, `fixtureIpc`, `FixtureHandlers`.
- `tools/fidelity/{README.md, screens.json, render-refs.sh (VARIANTS), capture.js, compare.py, responsive.js}`.
- `locales/{en,vi}/*.ftl`: existing areas include `settings.ftl` (`settings-theme = Theme`, `settings-theme-system|light|dark`), `palette.ftl` (`palette-cmd-theme-*`), `menu.ftl`, `errors.ftl`, `template.ftl` (`{{…}}` area), `import.ftl`, `auth.ftl`.

## Extensions artboard, precisely
Board 1440×900. Desk `.desk` has padding 34/12/12 under a 24 px menu bar, so `.win` sits at **12,34, size 1416×854**, the same as Git and Runner (`find_frame`). The Tahoe layer applies: `--r-win` 18, the floating sidebar is made flush by `flush-sidebar.css`, and refs render with `?flush=1`. Light tokens are from `mac.css`; the app's `tokens.css` names match.

### Sidebar (`aside.side`, aria-label "Extensions")
- Flex-basis 240 px plus a .5 px right hairline, about **241 px** wide as rendered (same as the Git pair's measured 241). Background `--bg-sidebar` (light `rgba(242,242,245,.78)`), backdrop blur.
- `.side-top`: **40 px**, padding 0 8 0 14, traffic lights only. Mask them as native, 14,14 66×26, as in `git-light`.
- `nav`: flex 1, padding 0 10.
  - `.sec` headings: 11 px, weight 600, `--fg-2`, padding 14 10 5 12, about 32 px tall.
  - `.row`: **30 px**, radius `--r-row` 8, padding 0 10, gap 8, 13 px `--fg`.
  - The row trailer `.dim` (11 px `--fg-2`, `margin-left:auto`) carries the badges `new`, `off`, `request`, `snippet`.
  - **Selected row** (`.row.on`): background `--accent`, text `--sel-fg` (white), weight 500. It is the Tahoe accent-filled style. The app must use its one selected style (`--sel-bg`/`--sel-fg` + `--sel-mark`), which means a **D65 mask** on that row, like `git-light` (10,108 220×30 there).
- Icons:
  - unselected plugin and template rows use `svg.fold`: a **20×20 blue tile** (`--tile-blue` #2F7BF6, radius 5.5, padding 3.5, white glyph, stroke 2). This maps to kit `IconTile`;
  - the selected Cognito row draws a plain 15 px glyph (no `.fold`), which is an artboard inconsistency. Use `IconTile` on every row; the D65 mask covers it;
  - the plugin glyph is the custom path `M9 3h6v4h4v6h-4v8H9v-8H5V7h4z` (a plus-like block). Nearest Lucide is `puzzle`; a deliberate departure, small enough to stay unmasked at tile size [INFERENCE];
  - the template glyph is `M4 4h16v16H4zM4 9h16M9 9v11`, which is Lucide **`panels-top-left`**.
- Theme rows use `.dotc`, an **8 px circle**:
  - Sendrook Default: `linear-gradient(90deg,#fff 50%,#222 50%)` plus a `.5px --sep` ring;
  - Nord: `#2E3440`.
- Rows in order, with estimated y inside the window [INFERENCE from the CSS; measure on the mockup DOM]:

  | Section | Row | Trailer | Estimated y |
  |---|---|---|---|
  | Plugins (heading 40–72) | Cognito Auth | `new` (selected) | 72–102 |
  | Plugins | Faker Functions | none | 102–132 |
  | Plugins | Thunder Importer | `off` | 132–162 |
  | Themes (heading 162–194) | Sendrook Default | none | 194–224 |
  | Themes | Nord | none | 224–254 |
  | Templates (heading 254–286) | Paginated GET | `request` | 286–316 |
  | Templates | Tenant headers | `snippet` | 316–346 |

- Foot `.bar.bot`: **30 px**, padding 0 10, top hairline .5 px `--sep`, at about 824–854. It holds `button.btn` **"Install from File…"**: 20 px tall, 11 px font, capsule (`--r-pill`), padding 0 16.

### Content (`main.content`, background `--bg`), x from about 241
- `header.tbar`: **44 px**, transparent, no bottom border, padding 0 12 0 16, gap 4.
  - `.title`: **`Cognito Auth`** (14 px, 700, letter-spacing −.015em) with baseline-aligned subtitle **`Plugin · WASM · 1.2.0 · cognito-auth.wasm`** (11 px `--fg-2`), gap 8.
  - Spacer, then `button.btn` **Remove** (24 px capsule), then `input.switch` (32×18, radius 14, off = `--fill-3`, knob 16) with aria-label "Cognito Auth". It is **unchecked** because the plugin is not enabled yet.
- Body: flex column, gap 16, padding 20/24, **max-width 760 px**, `overflow:auto`.
  1. Paragraph (13 px, line-height 1.5): "Adds an auth type that signs in to Amazon Cognito user pools and refreshes the ID token before each request." This text comes from the plugin manifest.
  2. **Permission card**: `.box` with the attention style `border:1px solid var(--accent); box-shadow:0 0 0 3px var(--focus)`. `.box` in Tahoe = radius 12, background `--card` `rgba(0,0,0,.035)`, no shadow. `.frow` rows are min 44 px, padding 8 16, with inset .5 px separators between rows (`left/right 16`). `.frow .l` is a column with gap 1 and `small` 11 px `--fg-2`. Rows:
     - **This plugin asks for** (`b.h2`, 13 px, 600), small: "Plugins run in a sandbox with no file or process access. You can change this later.";
     - ☑ (aria "Allow network") **Send requests through Sendrook**, small mono `*.amazoncognito.com, cognito-idp.*.amazonaws.com`;
     - ☑ (aria "Allow variables") **Read and write variables**, small "Only variables it creates, prefixed" + mono `cognito.`;
     - ☐ (aria "Allow secrets") **Read secret variables**, small "Not needed for sign-in with client credentials" (the plugin's own reason, from its manifest);
     - right-aligned buttons: `btn` **Don’t Enable** (curly ’), then `btn.def` **Approve and Enable** (accent fill, `--fg-on-accent`).
  3. **Info card** (`.box`): `Provides` → `Auth type “Amazon Cognito”`; `Limits` → `.cap` `5 s per call · 64 MB memory`; `Source` → mono `~/Downloads/cognito-auth.wasm`. Labels sit in `.l` (flex 1, min-width 120), values right after.
  4. `b` **Themes** (12 px, bold).
  5. Swatch grid (flex wrap, gap 14). Each tile is a button with a column of a 120×74 swatch (radius 8, `overflow:hidden`) and a label underneath (gap 6, 11 px):
     - **Sendrook Default** (selected): ring `0 0 0 3px var(--accent)`, side 32 % `#E6E6EA`, main `#fff`, label 600;
     - **Nord**: ring `.5px --sep`, side `#3B4252`, main `#2E3440`;
     - **Import Theme…**: ring `.5px --sep`, centred "+" in `--fg2`. The artboard writes `--fg2`, a mockup typo; use `--fg-2`.

  Estimated y [INFERENCE]: paragraph 64–84, permission card about 100–330, info card about 346–478, "Themes" about 494–509, tiles about 525–618 (x from about 265).

### Fixture data the screen must show
- **Plugins:**
  - Cognito Auth: state pending/new, v1.2.0, `cognito-auth.wasm` from `~/Downloads/cognito-auth.wasm`, provides auth type "Amazon Cognito", limits 5 s / 64 MB. Requested permissions: network hosts (2 globs) ticked; variables with prefix `cognito.` ticked; secrets requested but unticked, with reason text.
  - Faker Functions: enabled, no badge, a template-function plugin [INFERENCE].
  - Thunder Importer: installed but disabled (`off`), an importer plugin.
- **Themes:** Sendrook Default (active), Nord (`#3B4252` side, `#2E3440` main).
- **Templates:** Paginated GET (kind `request`), Tenant headers (kind `snippet`).
- **Picked item:** Cognito Auth.

**Dark:** there is no `ExtensionsDark` export. The board supports `dark=true` (`renderVals` → `mac dark`), so a dark ref can be a **VARIANT** in `render-refs.sh`: `'ExtensionsDark': ('Extensions', 'dark=true')`, using `dc-runtime.js` `k=v` overrides. Like SettingsData, it would have no export to sanity-check against.

### Related artboards
- **Settings › Appearance** (`Settings.dc.html` `isAppearance`):
  - card 1: Appearance swatches Light/Dark/**Auto** (66×44, radius 7, Auto ringed 3 px accent), Accent "Follow System Settings" dot, Editor font pop-up (160 px) plus size field (44 px), Interface size Segmented S/M/L, Reduce motion "Off";
  - card 2: **Theme** row, small "Installed from a theme file or plugin", pop-up (min-width 160) with options Sendrook Default (selected), Solarized, GitHub, Monokai.

  Today's app has a `PopUp` Theme (System/Light/Dark) instead of the swatches, a deliberate earlier departure. No fidelity pair scores the Appearance section.
- **Main › Auth type menu** (`authMenu`): separator, then "Amazon Cognito" with `kbd` "Plugin". This is the `auth-types-light` M11 mask.
- **CommandPalette, NativeMenus, ShortcutSheet:** none mentions extensions, plugins, themes or templates, so the menu and shortcut placement below is my decision.
- **NewWorkspace `tpl-grid`:** these are workspace templates (empty/demo/import), unrelated to UC64. Keep the names apart.

## Architecture: where M11 UI plugs in

### Window "Extensions" (app-wide, single)
1. Rust `windows.rs`:
   - `pub(crate) const EXTENSIONS: &str = "extensions"`;
   - `WindowKind::Extensions`;
   - `WindowSpec::extensions(section: Option<&str>)` → `index.html?view=extensions[&item=<kind>:<id>]`, about (1100, 720) with min (820, 520) like Git, `traffic_light: Some(TRAFFIC_LIGHT)` because the sidebar layout has traffic lights in `side-top` like Workspaces;
   - `open_extensions(app, item)`: when the window is open, `set_focus` + `emit_to(EXTENSIONS, "extensions://select", …)`; otherwise `open_single(app, WindowSpec::extensions(..))`.
2. Command `window_open_extensions(item: Option<…>)` in `commands/window.rs` → `lib.rs` handler list → permission → `tests/contract.rs` pin → regenerate `bindings.ts`. Grant it in `default.json` (main), `settings.json` (a Theme "Manage…" link may need it) and the new `capabilities/extensions.json` (`windows: ["extensions"]`). Base that file on `settings.json`: `core:default`, `core:event:default`, `core:window:allow-start-dragging`, `core:window:allow-show`, `dialog:allow-open`, `allow-app-info`, `allow-settings-get/set`, `allow-window-run-command`, `allow-window-has-main`, `allow-window-close`, plus the backend's `plugin_*`, `theme_*`, `request_template_*`/`snippet_*` commands.
3. **Why app-wide:** plugins, themes and templates are per machine. `run_command` reaches only main windows, so the window must open through the direct IPC, not through `APP_COMMANDS`. That way it also works from Settings with no main window open.
4. UI:
   - `main.ts` gets `view === 'extensions' ? ExtensionsWindow` and `void startExtensionsMenuBridge()`;
   - `src/ExtensionsWindow.svelte` copies the GitWindow boot (`windowLook`, `app_info` → `settings.load` → `applyPlatform` → `look.appearance` → `revealWindow`, `APPEARANCE_CHANGED`, the new `THEME_CHANGED`, `onFocusChanged` → `data-window-inactive`, `<ErrorCard/>`, `$lang`) and listens to `extensions://select`;
   - `menu-bridge.ts` `runInExtensions`: `close-tab` → `window_close`; `APP_COMMANDS` → `window_run_command`; `undo`/`redo` → `execCommand`.
   - `on_menu_event` sends only to the focused window, so without a bridge, menu clicks do nothing there. The Settings window has the same gap today: it has no menu listener.
5. Entry points:
   - `CommandId` + `COMMAND_IDS` gets `'extensions-open'`; handler in `defineCommands` → `ipc.call('window_open_extensions', {item: null})`;
   - `palette-cmd-extensions-open` ("Plugins, Themes and Templates…");
   - `menu.rs` `BAR` Window menu: `Command("extensions-open","menu-window-extensions")` after `git-open`, consistent with the other secondary windows, plus `menu.ftl`;
   - no default shortcut: rare use, and it avoids a `validateBinding` clash (⇧⌘X is free if one is wanted);
   - Settings › Appearance Theme row gets a link "Manage…" calling `window_open_extensions({item:'themes'})`.
6. Components under `src/lib/components/extensions/` (this gives an automatic `sourceTrees` describe in the token guard):
   - `ExtSidebar.svelte`: sections, rows, badges, `.edge-scroll` list, arrow-key navigation like `GitSidebar`/`LoadSidebar`, the foot bar with `ext-install`;
   - `PluginDetail.svelte`: toolbar title/subtitle, Remove, Switch, description, `PermissionCard`, info `Card`+`FormRow`;
   - `PermissionCard.svelte`: kit `Check` per permission; needs a **new kit prop** `Card attention` → `.box.attention { border: var(--hairline-or-1px) solid var(--accent); box-shadow: 0 0 0 3px var(--focus) }` in `components.css`, because `ui-consistency.test.ts` forbids local rules on `.box` and `FOCUS_RING` is the only literal-width shadow allowed;
   - `ThemeGallery.svelte` + `ThemeSwatch.svelte`;
   - `TemplateDetail.svelte`;
   - store `src/lib/stores/extensions.ts`: `plugins`, `themes`, `templates` readables, `loadExtensions`, `installFrom(paths)`, `approve(id, grants)`, `setEnabled`, `remove`, `applyTheme(id)`, a generation counter for late answers, `resetExtensions()` for fixtures, `followExtensions()` on `extensions://changed`.
7. Behaviour decisions:
   - **Pending plugin (`new`):** the permission card shows, and the header Switch stays off. Turning the Switch on moves focus to **Approve and Enable** instead of approving silently: AR-130 requires explicit approval.
   - **Approve and Enable** sends only the ticked permissions. **Don’t Enable** keeps the plugin installed and off, with badge `off`.
   - **Remove** asks first with kit `Alert` (`ext-remove-alert`).
   - **Install from File…** opens a native menu Files… / Folder… (the ImportDialog "Add Files…" precedent, `openContextMenu`), then `dialog.open` with a `.wasm` filter (and theme `.json`), or a directory. The result is selected, and a new plugin shows its permission card. This is the phase demo.
   - **Content layout:** one scroll page with the detail of the picked item, then the **Themes** gallery (as the artboard shows under a plugin). A swatch click applies the theme (`settings.update` of the new field). **Import Theme…** opens a file dialog.
   - **Template rows:** a read-only preview (method + URL + headers + body for a `request`; rows or text for a `snippet`) with Rename… (kit `PromptDialog`) and Delete. They are created in the main window (see "Templates and snippets" below).
   - **Manifest text** (description, permission reasons, auth type name, field labels) is shown as written, not run through Fluent. Use `lang`-tagged fallback en if the manifest carries per-language strings.
8. Icons: add `puzzle` and `panels-top-left` (plus `palette` if a theme glyph is needed) to `ICON_NAMES`/`ICONS`. `no-inline-svg.test.ts` forbids drawing them inline.
9. **Theme swatch colours are runtime data.** `styleViolations` flags any `{expr}` inline value unless file+property is in `RUNTIME_GEOMETRY`. Set custom properties `--swatch-side`/`--swatch-main` inline in `ThemeSwatch.svelte` and add `'lib/components/extensions/ThemeSwatch.svelte': ['--swatch-side','--swatch-main']` with a comment (precedent: `dev/DesignSystem.svelte` `background`). Do the same for the sidebar theme dot.

### Theme system: runtime custom theme
- **Themeable tokens.** Overriding these is safe; this list should be shared with the backend validator:
  - surfaces `--bg`, `--bg-2`, `--bg-3`, `--bg-sheet`, `--bg-elev`, `--bg-sidebar`, `--bg-toolbar`, `--bg-menu`;
  - text `--fg`, `--fg-2`, `--fg-3`, `--fg-ph`;
  - lines and fills `--sep`, `--sep-strong`, `--sep-soft`, `--fill-1..3`;
  - controls `--ctl-bg`, `--ctl-border`, `--field-bg`, `--field-border`, `--check-bg`, `--check-border`, `--knob`;
  - accent `--accent`, `--link`;
  - status `--ok`, `--warn`, `--err` (+ `-soft`);
  - methods `--m-get`, `--m-post`, `--m-put`, `--m-patch`, `--m-del`, `--m-gql`, `--m-stream`, `--m-other`;
  - code `--c-key`, `--c-str`, `--c-num`, `--c-kw`, `--c-dim`, `--find`, `--find-current`, `--var-fg`;
  - fonts `--font`, `--mono` (family names of installed fonts only; AR-84's strict CSP blocks remote fonts).
- **Never themeable:**
  - sizes, radii, shadows, durations, `--z-*`;
  - row heights (`--row-tree` and the others live twice with JS constants such as `ROW_PX`, `HISTORY_ROW_PX`, `MESSAGE_ROW_HEIGHT`, or virtual scrolling drifts);
  - derived tokens `--sel-*`, `--focus`, `--accent-tint`, `--fg-on-accent` (recomputed by `applyAppearance`);
  - `--hairline`, avatar, env and tile colours.
- **Delivery (recommended):** follow the accent pattern.
  - Add `AppInfo.theme: Option<ThemeTokens>` (read at boot, before reveal, so the first frame has no flash) and an app-wide event `theme://changed` (`THEME_CHANGED`, listened with `ipc.listen`) that the backend emits when `UserSettings.color_theme` changes or the active theme is reinstalled or removed.
  - `ThemeTokens = { id, name, light: Record<token,string>, dark: Record<token,string> }`, already validated by the engine (allowlist + CSS colour or font-family parse). The UI never parses theme files (AR-04).
  - Rejected alternative: each window calls `theme_get` from `look.settings`. That races, needs a generation counter in 8 windows, and flashes on boot.
- **Applying it in `window-look.ts`:**
  - add `theme(next: ThemeTokens | null)`;
  - in `applyTheme(mode)`, remove the previous theme's inline names, then `root.style.setProperty(name, value)` for `next[mode]`, then call `applyAppearance`;
  - `setProperty` takes a single value, so CSS cannot be injected through a selector;
  - inline values beat `tokens.css`, including `:root.platform-macos` and `prefers-contrast: more`. Decision: a custom theme owns `--bg-sidebar` when it sets it; under Increase Contrast, skip `--fg-2`, `--fg-3`, `--fg-ph` and `--sep` from the theme (check `matchMedia('(prefers-contrast: more)')`).
- **Accent conflict:**
  - `applyAppearance(root, null)` removes `--accent` and `applyAppearance(root, appearance)` overwrites it;
  - decision: a theme that sets `--accent` wins over the system accent. `windowLook` then passes the theme accent (parsed with `parseColor`) as the `Appearance` accent, so `--sel-fg`, `--sel-meth-mix`, `--focus` and `--fg-on-accent` are recomputed for it (`textShare`/`SEL_GROUNDS` keep 4.5:1);
  - with no theme accent, the system accent applies as today.
- **CodeMirror:** nothing to do. `cm/index.ts` uses `var(--…)`, `syntaxHighlightStyle` uses `var(--c-*)`, and `--editor-font` defaults to `var(--mono)`.
- **Native chrome:** `appearance::native_theme` stays light/dark from `UserSettings.theme`. A dark custom theme with mode Light still gives a light title bar and vibrancy. Decision: a theme file declares a `base` (light, dark or both), and the Settings Theme pop-up shows only themes matching the effective mode, or the theme follows mode via its two maps. Recommend both maps (required light, optional dark; when dark is missing, the theme does not apply in dark mode).
- **Persistence:** new `UserSettings.color_theme: Option<String>` (`None` = Sendrook Default, `#[serde(default)]`), set through `settings.update` (revision CAS, rebases on `settings.stale_revision`). Other windows get `settings://changed`, and the backend emits `theme://changed` with the resolved tokens.
- **Contrast:** user themes are outside `contrast.test.ts`. The UI may show a non-blocking "low contrast" caption on the theme detail, computed with `contrastRatio`/`parseColor` from `lib/styles/color.ts` (display only; reuses existing code), or the engine returns warnings. The contrast test must keep passing for the built-in tokens.
- **Palette:** optionally list installed themes as commands, like `palette-cmd-theme-*` ("Color theme: Nord"). Optional; not needed for the ACs.

### Templates and snippets: insertion points (UC64)
- **Save:**
  - request row context menu `ctx-save-template` "Save as Template…" (after `ctx-duplicate`) → `PromptDialog` for the name → backend saves a sanitised copy (secret values and auth tokens dropped, per AR-83);
  - `KvTable` `rowMenu` `kv-save-snippet` "Save Headers as Snippet…" (all enabled rows of that table);
  - body: an editor menu or command `save-snippet` on the CodeMirror selection.
- **New from a template:**
  - `Sidebar.openNewMenu` gets a submenu `new-menu-template` "New from Template ▸", one entry per `request` template (native submenu `MenuEntry.items`), disabled with caption when there are none;
  - the same submenu goes on folder and collection rows next to `ctx-new-request`;
  - palette: a new `PaletteItem` kind `template` (`data-kind="template"`, its own group heading) searched locally like requests;
  - command `new-from-template` (`COMMAND_IDS`, `palette-cmd-new-from-template`) opens the palette filtered to templates;
  - creating calls a backend `request_template_instantiate(template_id, parent)` → id → `tabs.openPinned(id)`, the same as `createRequest`/`newRequest` (parent from `workspace.parentFor` or the row).
- **Insert a snippet:**
  - **Headers:** `KvTable` row menu and the empty-table area get `kv-insert-snippet` "Insert Snippet ▸" (header snippets). Rows are appended through the table's normal `onchange`, which goes to `request_edit`. This is the same as typing or pasting, so AR-04 holds.
  - **Body:** command `insert-snippet` (palette; works while the body editor has focus) opens a native menu of body snippets and inserts the text at the cursor through the CodeMirror transaction (the normal edit flow, then `request_edit`).
  - Snippet values that are `{{var}}` references stay as text. Secret rows travel with `value: ''`, as in the KV rule.
- The Extensions window only lists, previews, renames and deletes templates.

### Plugin-provided UI in the main window
- **Auth type** (`AuthEditor`, `auth-fields.ts`):
  - `AUTH_TYPES` is a fixed union; plugin types come from the engine (for example `plugin_auth_types` or part of `vars_context`) and are appended after a separator;
  - the label is the manifest name plus a "Plugin" caption (Fluent `auth-type-plugin-caption`);
  - a native `<select>` cannot draw a `kbd`, so use the label form "Amazon Cognito (Plugin)" or a kit `MenuPopUp` face (the `KindPicker` precedent);
  - fields render from manifest field defs into the existing `FieldDef` machinery (`secret` fields go through `secrets.set`);
  - this removes the `auth-types-light` M11 mask: add a fixture plugin auth type to the `auth-types` screen data.
- **Template functions:** `DYNAMIC` in `template-complete.ts` is hard-coded. Plugin functions must come from `VariableContext` (engine), be merged into `templateSuggestions`, and be classified by `tokenizeTemplate` (which must still match `sendrook_template::tokenize` fixtures) so that `{{$faker.name}}`-style tokens are not marked invalid.
- **Importer:** `ImportDialog` labels formats with `t('import-format-'+format)`. A plugin importer id has no Fluent key, so the engine must return a display name for plugin formats and the dialog must use it.

## Bổ sung bản đồ (knowledge-map additions)
- **Add an app-wide secondary window (Extensions):**
  1. `windows.rs`: `EXTENSIONS` const, `WindowKind::Extensions`, `WindowSpec::extensions`, `open_extensions` (`open_single` + focus + `extensions://select`);
  2. `commands/window.rs` `window_open_extensions`;
  3. `lib.rs` handler;
  4. permission + `capabilities/extensions.json` (+ `default.json`, `settings.json`);
  5. `tests/contract.rs` pin;
  6. `UPDATE_BINDINGS=1 cargo test -p sendrook-app --test bindings`;
  7. `main.ts` `?view=extensions`;
  8. `ExtensionsWindow.svelte` (boot like `GitWindow`);
  9. `menu-bridge.ts` `startExtensionsMenuBridge`;
  10. `commands.ts` `extensions-open` + `defineCommands` handler + `palette.ftl`;
  11. `menu.rs` `BAR` Window entry + `menu.ftl`.
- **Apply a custom theme everywhere:** backend `AppInfo.theme` + `theme://changed` → `window-look.ts` `theme(next)` (inline allowlisted tokens per `data-theme`, then `applyAppearance` with the theme accent when it has one) → each window entry (`App`, `SettingsWindow`, `WorkspacesWindow`, `RunnerWindow`, `LoadTestWindow`, `ApiDesignWindow`, `GitWindow`, `ExtensionsWindow`) calls `look.theme(info.theme)` in `boot()` and `ipc.listen(THEME_CHANGED, look.theme)`.
- **New theme-able token:** add it to `tokens.css` and to the shared allowlist (UI `THEMEABLE` and the engine validator). Never add a row-height or geometry token.
- **Settings Theme row:** `SettingsScreen.svelte` appearance branch gets a second `Card` with `FormRow` `settings-color-theme` (`PopUp`, options = Sendrook Default + installed themes, caption "Installed from a theme file or plugin", link Manage… → `window_open_extensions`). Also add `settings-color-theme` to `SECTIONS.appearance.rows` so search finds it.
  - Decision: relabel the existing `settings-theme` row "Appearance" (en/vi value change only), matching the artboard and freeing "Theme" for colour themes. Tests use test ids, but grep acceptance tests for the "Theme" text first.
- **Template insertion:**
  - Sidebar `openNewMenu` / row menu: `newTemplateMenu(id, parent)` next to `newRequestMenu`;
  - palette: a `PaletteItem` `template` kind in `palette-search.ts` plus a row in `CommandPalette.svelte`;
  - Headers: a `KvTable` `rowMenu` entry;
  - Body: command `insert-snippet` plus a CodeMirror transaction in `BodyEditor`.
- **Plugin auth type in the editor:** engine list → `auth-fields.ts` (dynamic part after `AUTH_TYPES`) → `AuthEditor` options + fields → `auth.ftl` caption key.
- **Traps:**
  - "template", "snippet" and "theme" are already taken (see Summary). Use area `extensions.ftl` (prefix `extensions-`), keys `ext-*` for test ids, and error namespaces `plugin.*`, `color_theme.*`, `request_template.*`. Never `template.*`, `template-*`, `snippet-*` or `theme-*`.
  - `applyAppearance(null)` deletes inline `--accent`, so theme tokens and the system accent must be applied in one function in a fixed order.
  - `run_command` reaches only main windows, so open Extensions with a direct IPC.
  - Native menu clicks go to the focused window only, so a window without a bridge ignores the menu.
  - Runtime colours in `.svelte` inline styles fail the token guard unless listed in `RUNTIME_GEOMETRY`.
  - A new `UserSettings` field must also go into `dev/fixture-data.ts` settings, or bindings type-checking fails (KNOWLEDGE, T45 failure).
  - Any `app/ui/src`, `locales` or `bindings.ts` change after a capture makes every fidelity pair "stale capture", so recapture last (KNOWLEDGE lines 86, 92, 126).
  - Removing a phase mask can break an earlier phase's pin test: grep `app/ui/src/dev/*.test.ts` for the phase first. There is no pin for M11 today.
  - Manifest text is untranslated; never build Fluent ids from plugin ids.

## Report

### Q1. Fidelity plan
- **Pair `extensions-light`:**
  - screen `extensions` (new `dev/screens/extensions.ts`: mock handlers for plugin/theme/template lists with the fixture data above, `ctx.mount(ExtensionsWindow, {})`, wait for `[data-testid="ext-permission-card"]`), root `extensions-window`;
  - ref `tools/fidelity/refs/Extensions.png` from `render-refs.sh Extensions` (`canvas.json` 1440×900; window found by `find_frame` at 12,34 1416×854);
  - regions measured on the mockup DOM, same app and ref boxes, tiling the window with no exempt area (the `git-light` pattern): `sidebar` (0,0,241,~824), `sidebar foot` (0,~824,241,30), `toolbar` (241,0,1175,44), `detail` (241,44,…), `themes gallery`;
  - masks: native traffic lights, corners and borders (copy `git-light`) and a **D65** mask on the selected Cognito row (about 10,72 220×30).
- **Optional `extensions-dark`:** a VARIANT ref `ExtensionsDark` = `Extensions?dark=true`, with no export sanity row; README note as for SettingsData.
- **Remove the `phase: "M11"` mask** from `auth-types-light` once the `auth-types` fixture lists the plugin auth type. A test such as `no-m11-phase-masks` (precedent: M9B/M10) can assert that no M11 mask is left.
- **Responsive:** add `extensions` and `extensions-vi` entries to `SCREENS` in `responsive.js`, then run at 1024×700, 1285×810 and 1600×1000 and commit `REPORT.md`. Long hosts and paths in mono captions need ellipsis plus `title`, or the gate reports `clip`.
- **README:** add a sanity-table row for Extensions and a paragraph like the git one.

### Q2. i18n
- New area `locales/{en,vi}/extensions.ftl` (prefix `extensions-`): window title, section names (Plugins, Themes, Templates), badges (`new`, `off`, `request`, `snippet`), the Install from File… / Files… / Folder… labels, subtitle parts (`Plugin · WASM · { $version } · { $file }` with the middle dot, never an em dash), the permission card texts, Don’t Enable, Approve and Enable, Remove plus the remove alert, info labels (Provides, Limits, Source), `extensions-limits = { $seconds } s per call · { $mb } MB memory`, `Auth type “{ $name }”`, Themes, Import Theme…, template preview labels, Rename…, Delete.
- Other files:
  - `menu.ftl` `menu-window-extensions`;
  - `palette.ftl` `palette-cmd-extensions-open`, `palette-cmd-new-from-template`, `palette-cmd-insert-snippet`;
  - `sidebar.ftl` `new-menu-template`, `ctx-save-template`;
  - `editor.ftl` `editor-kv-menu-insert-snippet`, `editor-kv-menu-save-snippet`;
  - `settings.ftl` `settings-color-theme`, `-caption`, `-default`, `-manage`;
  - `auth.ftl` plugin caption;
  - `errors.ftl` keys for the new codes (`plugin-<code>` with underscores, for example `plugin-invalid_manifest`, `plugin-permission_denied`, `plugin-timeout`, `color_theme-invalid`).
- "Only variables it creates, prefixed `cognito.`" puts a mono span inside the sentence. Translate with a `{ $prefix }` placeable and render by splitting the translated string at the placeable (pass a marker arg), so vi word order stays correct. No markup goes in the `.ftl`.
- Rules:
  - no `—` in any `.ftl` (`! rg -n '—' locales/en locales/vi`);
  - the closing `}` of a select must be indented: a closer at column 0 breaks the M1 parity parser (`crates/engine/tests/acceptance_m1/i18n.rs`);
  - en and vi must have the same ids;
  - after merges, `touch crates/i18n/build.rs`;
  - run `cargo test -p sendrook-i18n` with only `CARGO_TARGET_DIR` set (not `CARGO_BUILD_BUILD_DIR`);
  - Fluent integers from Rust arrive as strings (`fluentArgs`);
  - no literal UI text in templates or `title`/`aria-label`.

### Q3. Tests and guards for the UI slice
- Acceptance folder `app/ui/tests/acceptance/m11/` (`helpers.ts`, `window.test.ts`, `plugins.test.ts`, `themes.test.ts`, `templates.test.ts`, `auth-plugin.test.ts`, `i18n.test.ts`), using the M10 harness pattern: `mockCommands`, `emitEvent`, `setWindowLabel`, `setMenuBackend`, a run-time `import()` of the store and window so red-first tests still list, and a per-file clause table.
- **Theme test:** after `THEME_CHANGED`, `<html>` inline `--bg` is the theme's value in light, the dark map applies after `data-theme='dark'`, a theme `--accent` survives `look.appearance(...)` and recomputes `--sel-fg`, and `null` restores the defaults. Style checks read CSS from disk through `design-css` (Vitest blanks CSS imports).
- **Guards:**
  - `no-hardcoded-style` (`RUNTIME_GEOMETRY` swatch entry);
  - `ui-consistency` (Card attention via a kit prop, the Switch only from the kit, no hand-made toggle groups; the swatch grid is a radiogroup of buttons with `aria-checked`, not `aria-pressed` groups);
  - `no-inline-svg` (new icons in `ICONS`);
  - `contrast.test.ts` (unchanged tokens);
  - `npm-unchanged` (no new npm dependency: Lucide already provides the icons).

### Q4. Recommended decisions (one line each)
1. **App-wide single `extensions` window:** plugins, themes and templates are per machine, and it must open from Settings with no main window.
2. **Theme as `AppInfo.theme` + `theme://changed`, applied in `windowLook`:** this matches the accent pattern, gives a flash-free first frame and one code path for 8 windows.
3. **Allowlisted colour/font tokens only:** row heights and geometry are duplicated in JS constants, and derived tokens are recomputed.
4. **Theme accent overrides the system accent through `applyAppearance`:** this keeps the 4.5:1 selection maths for any accent.
5. **`UserSettings.color_theme: Option<String>`, separate from `theme` (mode):** mode and colour theme are independent in the artboard (Appearance and Theme rows).
6. **Pending plugin needs explicit Approve:** the header Switch focuses the card (AR-130 user approval).
7. **Install button opens a Files…/Folder… menu:** UC56 needs both, and it follows the ImportDialog precedent.
8. **Templates are created in the main window and only managed in Extensions:** the artboard has only list rows; insertion belongs where requests are made.
9. **Snippet insertion is a normal edit** (KV `onchange` / CodeMirror transaction → `request_edit`): no new engine op and no UI-side resolution.
10. **Naming:** `extensions-*` Fluent, `ext-*` test ids, error namespaces `plugin.*`, `color_theme.*`, `request_template.*`; this avoids the existing template, snippet and theme names.

### Q5. AC estimate (UI slice): about 11
1. Extensions window: menu, palette and Settings link open it; single instance; sidebar sections, badges, selection and keyboard.
2. Install from File or Folder: a new plugin is selected and its permission card shows (the demo).
3. Approve and Enable with chosen permissions, Don’t Enable, Switch enable/disable, Remove with confirm; error cards translated.
4. Plugin detail: Provides, Limits, Source, description (manifest text untranslated, labels Fluent).
5. Theme gallery plus Import Theme…; picking applies live in every open window, survives restart, and is revision-safe.
6. Settings › Appearance Theme row (pop-up of installed themes, Manage…, relabelled Appearance row).
7. Theme application rules: light/dark maps, theme accent with recomputed selection and focus, Increase Contrast not overridden, CodeMirror follows.
8. Plugin auth type in AuthEditor with manifest fields (+ plugin template functions in `{{$` completion; importer display names).
9. Save as Template / New from Template (+ menu, row menu, palette).
10. Save and Insert Snippet in Headers and Body.
11. Fidelity, i18n and guards: `extensions-light` (+ optional dark) ≥ 98 % pixels within 16/255 and block SSIM ≥ 0.95, M11 mask removed from `auth-types-light`, responsive entries, en/vi parity with no em dash, token and consistency guards pass.

---

## Summary (≤ 30 lines)
- **Report not written:** I have no write tool here. The full text is above, ready for `agents/planning/sendrook/phases/M11-extensibility/research/scout-ui.md`.
- **Artboard:** window 1416×854 at 12,34, about 241 px flush sidebar with 30 px rows and 20 px blue `IconTile`s. Sections Plugins (Cognito Auth `new`, selected; Faker Functions; Thunder Importer `off`), Themes (Default, Nord as 8 px dots), Templates (Paginated GET `request`, Tenant headers `snippet`), plus a 30 px "Install from File…" foot bar.
- **Detail pane:** 44 px toolbar (title, subtitle, Remove, Switch off), description, accent-ringed permission card (network globs ☑, `cognito.` variables ☑, secrets ☐, Don’t Enable / Approve and Enable), info card (Provides / Limits 5 s · 64 MB / Source), Themes grid of 120×74 swatches plus Import Theme….
- **Dark:** no export; possible as a VARIANT `dark=true`. Settings already shows a "Theme · Installed from a theme file or plugin" pop-up row; no fidelity pair scores Appearance.
- **Window precedent:** Git (`WindowSpec::git`, `GitWindow.svelte` boot, `startGitMenuBridge`). Extensions should be **app-wide single** like Settings (`open_single`, label `extensions`), opened by a direct IPC because `run_command` only reaches main windows.
- **Theme engine:** `windowLook` + `applyAppearance` in all 7 entries. Add `look.theme(tokens)` fed by `AppInfo.theme` and `theme://changed`; inline allowlisted colour and font tokens per light/dark; CodeMirror follows by itself.
- **Fidelity work:** new `extensions-light` pair (regions like `git-light`, D65 mask on the selected row), fixture `dev/screens/extensions.ts`, responsive entries, and removing the single `phase:"M11"` mask in `auth-types-light` (plugin auth type in the Auth menu; no pin test exists).

**Recommended decisions:**
- App-wide `extensions` window: the data is per machine and it must open from Settings with no main window.
- Theme via `AppInfo` + event: no flash, one code path.
- Colour and font tokens only: geometry is duplicated in JS constants.
- Theme accent goes through `applyAppearance`: keeps 4.5:1 for selected text.
- Separate `UserSettings.color_theme`: mode and colour theme are independent.
- Explicit Approve for pending plugins: AR-130.
- Install button opens a Files…/Folder… menu: UC56 file-or-folder, ImportDialog precedent.
- Templates created in the main window (`+` menu, row menu, palette kind, `new-from-template`); snippets inserted through the KV row menu and the body `insert-snippet` command as normal edits.
- Prefixes `extensions-`/`ext-` and error namespaces `plugin.*`, `color_theme.*`, `request_template.*`: "template", "snippet" and "theme" are already taken.

**Risks:**
- `applyAppearance(null)` erasing a theme accent.
- Inline overrides defeating Increase Contrast.
- Runtime swatch colours failing the token guard (needs a `RUNTIME_GEOMETRY` entry).
- Manifest text untranslated (i18n parity cannot cover it).
- Plugin functions marked invalid unless `VariableContext` reports them (`DYNAMIC` is hard-coded).
- Importer plugin formats have no `import-format-*` key.
- Native title bar follows mode only.
- Stale captures after any `ui`, `locales` or bindings edit: recapture last.
- The Settings window has no menu bridge (existing gap).

**AC estimate, UI slice: about 11** (window and sidebar; install; approve/toggle/remove; plugin detail; theme gallery and live apply; Settings Theme row; theme application rules; plugin auth type + functions + importer labels; templates; snippets; fidelity, i18n and guards).