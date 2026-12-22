**D-a · Extensions window: one app-wide window `extensions`, created the way Settings is (`open_single`).**
- **Why:** themes, and the plugins coming in M11B, are per machine, and the window must open from Settings when no main window is open. Templates only need the window to know which workspace it is showing. Windows find their engine by label (`AppState.windows.bound`), so re-pointing the single window's binding is enough. Template commands then reach the right engine through the existing `engine(window)`, and `forward_workspace_events` delivers the `templates/` watcher events.
- **Workspace binding:**
  - `window_open_extensions(item)` points the window at the engine of the main window that called it.
  - Called from a non-main window (Settings), it uses `windows.last_main`; with no main window open, it uses the idle engine.
  - If the window is already open, it is focused, re-pointed and sent `extensions://select {item, workspace}`, and the Templates section reloads.
  - When the last main window of that engine closes, the close path re-points the window to the idle engine; the window does not close.
- **What the user sees:** with no workspace, the Templates section shows an empty state ("Open a workspace to manage its templates"). The template detail subtitle names the workspace.
- **Opened from:** the Window menu "Extensions" after Git, the palette command `extensions-open`, Settings › Appearance Theme row "Manage…" (Themes selected), and "New from Template ▸ › Manage Templates…" (Templates selected). No shortcut and no button in the main sidebar.

**D-b · Accent and Increase Contrast:**
- **Precedence:** a theme `accent` beats the system accent, which beats the `tokens.css` default.
- One function in `window-look.ts` runs in a fixed order: clear the previous theme's inline values, write the theme tokens for the current mode, then call `applyAppearance` with the effective accent. That recomputes `--focus`, `--sel-fg`, `--fg-on-accent` and `--accent-tint` with the existing 4.5:1 maths.
- **Why the fixed order:** `applyAppearance(null)` deletes the inline `--accent`.
- **Under `prefers-contrast: more`:** the theme's `--fg-2`, `--fg-3`, `--fg-ph`, `--sep` and `--bg-sidebar` are not applied, so the contrast block in `tokens.css` (lines 424–441) wins. A `matchMedia` change listener re-runs the function. All other theme colours and the accent stay.

**D-c · Single-variant theme (Nord is dark-only): choosing it forces dark mode.**
- **Why:** if it applied only in dark mode, clicking Nord while in Light would do nothing visible, which reads as broken.
- **How:** one `effective_mode(settings, theme)` decides it. The UI sets `data-theme` to the theme's only variant, and `native_theme` takes the effective mode from both `apply_shell` (`lib.rs:105`) and all `open_*` builders, so title bars and vibrancy turn dark too.
- **What the user sees:** the whole app goes dark at once. The Appearance pop-up keeps its stored value, is disabled, and shows the caption "Nord has only a dark version". Choosing Sendrook Default brings back the stored mode.

**D-d · Templates and snippets:**
- **Extensions detail pane (read-only, no editing):**
  - **Request template:** toolbar with name and subtitle "Request template · `templates/<slug>.req.yaml` · <workspace>", Rename… (`PromptDialog`) and Delete (`Alert`). Below it, a preview card: method, URL in mono, headers, and the body in a read-only code view.
  - **Snippet:** the same toolbar, its description, a Headers card and a Body card.
- **To change a template:** create a request from it, edit it, then Save as Template… under the same name, which asks "Replace?".
- **New from a template:**
  - The sidebar `+` menu and folder/collection row menus get "New from Template ▸", one entry per request template, then a separator and "Manage Templates…". With no templates it shows a disabled "No Templates".
  - The palette lists templates as their own item kind.
  - The engine creates the request with new ids (`insert_node`) and the app opens it as a pinned tab.
- **Save as Template…:**
  - Entry points: the request row context menu and the palette command for the active request.
  - The engine saves the current draft with secret values and auth tokens removed (AR-83).
- **Snippets:**
  - **Save:** the Headers table row menu gets "Save Headers as Snippet…" (all enabled rows). The palette gets "Save Body as Snippet…" (the editor selection, or the whole body if nothing is selected).
  - **Insert headers:** the Headers table row menu and empty-table area get "Insert Snippet ▸", listing snippets that have headers. The engine merges them through `edit_request`: a row with the same name (case-insensitive) is replaced, the rest are appended.
  - **Insert body:** the palette command "Insert Snippet…" while the body editor has focus inserts the snippet's body text at the cursor, through the normal editor edit.

**D-e · Plugins section and fidelity in M11A:**
- **Plugins section:** hidden in M11A. An empty state now would need temporary strings that M11B deletes.
- **"Install from File…":** opens a file dialog that accepts only `*.sendrook-theme.json`. The Files…/Folder… split and `.wasm` support arrive in M11B, so no `plugin.unsupported` error is needed.
- **Theme detail:** toolbar with name, subtitle "Theme · Light and Dark | Dark only · Built-in | file name", Use Theme / In Use, Export…, and Remove (installed themes only). Below it, the Themes gallery.
- **Fidelity pairs:** `extensions-light`, plus `extensions-dark`. The dark pair is feasible:
  - Ref: `render-refs.sh` already supports `VARIANTS`. Add `'ExtensionsDark': ('Extensions', 'dark=true')`; the artboard has the `dark` prop at line 70, and `ApiDesignDark` is the precedent.
  - README note: there is no export to sanity-check it against, the same as SettingsData.
- **Fixture state:** Themes › Sendrook Default selected and in use; templates Paginated GET and Tenant headers.
- **Regions (D64, because removing the Plugins section moves content):**

  | Region | Ref box (estimated, measure on the mockup DOM) | App box |
  |---|---|---|
  | Sidebar Themes + Templates | 0,162 241×184 | 0,40 |
  | Sidebar foot bar | same box on both sides | same |
  | Themes gallery heading + tiles | about 241,494 | below the theme toolbar |

- **Exempt (phase M11B):** on the ref side, the plugin rows and the Cognito detail (toolbar, permission card, info card). On the app side, the theme toolbar, which is not on the artboard.
- **Masks:** native traffic lights, and D65 on the selected Sendrook Default row.
- **Threshold:** unchanged (M4R D45: ≥ 98 % pixels within 16/255 and block SSIM ≥ 0.95).
- **M11B:** builds the full pair on the artboard's Cognito state and removes the exempt areas.

**D-f · Sharing and CLI:**
- **Decision:** add "Export…" on every theme, built-ins included. It opens a save dialog (`dialog:allow-save`) and the engine writes the validated JSON. Install from File… (or Import Theme…) on another machine completes the share.
- **Why:** UC60 asks for install and share, and Export… covers the share side.
- **Sharing templates:** they are workspace files, so git shares them; no export is needed.
- **CLI:** none. The CLI is not themed, and install already reports the engine's diagnostics.

**Risks:**
1. If the window is not re-pointed to the idle engine when the last main window of its workspace closes, its binding keeps that engine alive. Its session lock and watcher then outlive the workspace; this needs a test.
2. If any `open_*` builder keeps calling `native_theme(&settings.theme)` directly, new windows flash a light title bar under Nord. Every builder must go through `effective_mode`.
3. User themes are not covered by `contrast.test.ts`. Nord is built in, so add its tokens to that test.
4. If the active theme file is missing or invalid at boot, the app should fall back to Default and show a diagnostic in Extensions, not an error card in every window.
5. Rename, Save as Template and delete write into `templates/`. Until the watcher partitions those events, each one triggers a full `reload`.
6. The large exempt areas leave fewer pixels to score, so expect region WARNs. Recapture last, because any UI, locale or bindings change marks every capture stale.
7. M11B must rewrite the M11A regions when the Plugins section appears; the plan should say so up front.