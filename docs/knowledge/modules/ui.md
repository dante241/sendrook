# app/ui (Svelte 5 frontend)

Vite SPA, Svelte 5 runes, TypeScript, pnpm. Shows state and calls commands; never computes what is sent or written (rule: `agents/planning/sendrook/ARCHITECTURE.md`, IPC contract). Commands and payload types come from the generated `src/lib/bindings.ts` (see [app.md](app.md)).

## Layout
| Path | Role |
|---|---|
| `src/App.svelte` | startup (`app_info` → `settings.load` → reopen `recent_workspaces[0]`), global shortcuts (`bindShortcuts`), panes; theme / platform / accent applied on `<html>` before the window is shown |
| `src/main.ts` | imports `lib/styles/tokens.css` then `lib/styles/base.css`, then mounts `App` |
| `src/lib/styles/tokens.css` | the only place design values are written: colours (OKLCH), fonts, type scale, spacing, radii, shadows, durations, z-index, fixed geometry. Light on `:root`, dark on `:root[data-theme='dark']`, `:root.platform-macos` (transparent app background + sidebar for vibrancy), `prefers-contrast: more`, `prefers-reduced-motion` (durations 0ms). Full description: `DESIGN.md` at repo root |
| `src/lib/styles/base.css` | app-wide rules: `body` chrome font/size, `user-select: none` + `cursor: default` on chrome, selectable text on `input, textarea, [contenteditable], .cm-content, [data-selectable]`, `:focus-visible` ring from `--color-focus-ring`, theme colour transition only under `[data-theme-ready]`, global reduced-motion reset |
| `src/lib/styles/no-hardcoded-style.test.ts` | token guard: scans `<style>` blocks, `style=` / `style:` attributes of every `.svelte` and `src/lib/cm/*.ts`; any literal colour, px/rem/em/ch size (except `0` and 1px hairlines on border/outline), font, radius, shadow, duration, `cursor: pointer` or undefined `var(--x)` fails with `<file>:<line>`. One `describe("source tree <dir>")` per components directory plus `cm` and `app`. Runtime-measured geometry is allowed only per file + property in `RUNTIME_GEOMETRY`; runtime variables `--editor-font`, `--editor-font-size`, `--ui-zoom` in `RUNTIME_VARIABLES` |
| `src/lib/styles/contrast.test.ts` | WCAG contrast computed from tokens.css (OKLCH → sRGB, alpha composited): text pairs ≥ 4.5:1, control borders / focus ring / large text ≥ 3:1, in light, dark and increased contrast; solid sidebar pairs ≥ 4.5:1 |
| `src/lib/styles/appearance.ts` | `applyPlatform(root, platform)` (class `platform-<os>`), `applyAppearance(root, appearance)` (inline `--color-accent`, `--color-accent-text` picked by contrast, `--color-selection`, and `--color-focus-ring` only while it keeps ≥ 3:1 on `--color-surface` — drawn opaque or dropped back to the theme ring otherwise; re-run when `data-theme` changes), `revealWindow()` (one frame, or one task when `document.hidden` → `getCurrentWindow().show()` → `data-theme-ready`, errors swallowed). Text never takes the system accent: accent-coloured text uses `--color-link` (theme accent `--color-theme-accent`) |
| `src/lib/native-menu.ts` | native context menus: `openContextMenu(event, items)` (prevents the webview menu, shows `items` at the pointer), `showContextMenu`, `disposeContextMenus`, `setMenuBackend`; `MenuEntry` = `{ id, label, enabled?, checked?, action }` (`checked` → `CheckMenuItem`) or `{ separator: true }`. Tauri backend: `Menu.new({ items })` + `popup(LogicalPosition)`; a `generation` counter bumped by every show and dispose drops a menu whose async creation was overtaken. Components that open menus call `onDestroy(disposeContextMenus)` |
| `src/lib/ipc.ts` | `ipc.call(cmd, args)` typed by `CommandName`/`CommandResult`; failures → `IpcError { code, detail }`; `ipc.listen`; `errorInfo(e)` |
| `src/lib/stores/workspace.ts` | tree, load warnings, `conflicts`, tab persistence, workspace switch, tree ops; `reset()` is the dev-fixture hook that starts each screen from an empty store |
| `src/lib/stores/tabs.ts` | open tabs (`preview`, `pinned`, `dirty`, `revision`), close-with-confirm (`requestClose` / `resolveClose`) |
| `src/lib/stores/settings.ts` | `UserSettings` copy; `load`, serialized `update` |
| `src/lib/stores/responses.ts` | per-tab `TabResponse` driven by `response://<tab>` events |
| `src/lib/stores/{toasts,layout}.ts` | error toasts (`toasts.error(ErrorInfo)`), split ratio/orientation |
| `src/lib/components/editor/` | `RequestEditor.svelte` (URL bar + one sub-tab panel at a time, the panel scrolls on its own), `RequestTabs.svelte` + `request-tabs.ts` (Postman-style tablist Params · Headers (n) · Body · Settings, testids `req-tab-*` / `req-panel`, enabled-row counts, selected sub-tab remembered per request tab; default Params, Body when the request has one; automatic headers collapsed behind "N automatic"), `pending.ts` (`holdEdits` / `commitEdits`) |
| `src/lib/components/body/BodyEditor.svelte` | body editor on CodeMirror (`createEditor` in `src/lib/cm/`); the only CodeMirror user. `src/lib/cm/index.ts` themes it from tokens (also tooltips/lint messages, search panel, text fields, buttons, bracket matches, so dark mode never shows CodeMirror's light defaults) and exports `syntaxHighlightStyle` (colours `var(--color-syntax-*)`) |
| `src/lib/components/sidebar/Sidebar.svelte` | collection tree; the selected row follows the active request tab (no tab → no `data-selected` row); `ctx-delete` acts on the selection captured when the menu opened |
| `src/lib/components/common/CountBadge.svelte` | shared count badge (request sub-tabs, response) rendered through `t('editor-tab-count', { count })`; nothing at 0 |
| `src/lib/components/viewer/` | `ResponseViewer.svelte`, `BodyView.svelte`, `VirtualLines.svelte`, `pages.svelte.ts` (`Pages`), `json-tree.ts`. No CodeMirror: `BodyView` renders `VirtualLines`, the JSON tree (spans carry `data-syntax` = `key|string|number|boolean|null`, coloured by `--color-syntax-*`), previews and hex |
| `src/lib/components/tabs/` | `TabBar.svelte`, `ConflictDialog.svelte` |
| `src/lib/i18n/` | Fluent runtime (`t`, `tCode`, `setLang`, `negotiate`, `available`), see [i18n.md](i18n.md) |
| `src/dev/` | dev-only fixture mode: `/?fixture=<screen>&theme=light|dark` boots the real App on `ipc-mock` with sample data for one of `FIXTURE_SCREENS` and sets `<html data-fixture-ready>`; loaded only under `import.meta.env.DEV`, absent from `dist/` (marker `SENDROOK_FIXTURE`) |

## Flows
- **Edit → engine:** editors hold typed edits (URL commits on blur, body after a pause) and register a flush via `holdEdits`. Send/save shortcuts first `await commitEdits()` so the engine has what is on screen, then `responses.send(id, id)` / `workspace.saveRequest(id)`. Each edit goes through `request_edit` (a `RequestEdit` op) and the returned `RequestDraft` is shown; `tabs.markDirty` follows `draft.dirty`.
- **Disk change:** `workspace://changed` → `onChanged`: tree replaced, `removed` tabs closed, `conflicts` stored (→ `ConflictDialog` → `workspace.resolveConflict(id, 'KeepMine'|'TakeDisk')`), other `changed` ids → `tabs.reload` bumps `revision` of non-dirty tabs → `RequestEditor` reloads via `request_get`.
- **Workspace switch** (`workspace.open` / `create` → `switchTo`): stop tab persistence (a tab save landing mid-switch could hit either workspace) → await the command → failure: restart persistence with the saved snapshot, current workspace stays live → success: `leave(old)` (unlisten, `responses.reset`, drop old tabs but keep ones opened meanwhile) → `load` (listen `workspace://changed`, `workspace_local_get` → `restoreTabs`, `workspace_dirty` → mark dirty, `persistTabs` → `workspace_local_set` on change).
- **Response viewer:** body ≤ `display_limit_bytes` → loaded whole (JSON tree via `lossless-json`, rendered by `BodyView`, not CodeMirror); larger → `VirtualLines` paged through `response_text` (`Pages`), search via `response_search`; hex via `response_bytes`. The body never crosses IPC in one piece.
- **Settings:** `settings.update(change)` shows the change at once, then (chained, one at a time) re-reads `settings_get`, applies `change`, `settings_set`; language applied via `setLang(negotiate(...))`.
- **First paint without flash:** the window starts hidden (`visible: false`). `App` sets `<html data-theme>`, the `platform-<os>` class and the system accent from `AppInfo.platform` / `AppInfo.appearance`, waits one animation frame (one `setTimeout(0)` while `document.hidden`: WKWebView never fires `requestAnimationFrame` in a hidden window), calls `getCurrentWindow().show()` once and then sets `data-theme-ready` (which enables the theme colour transition). `appearance://changed` updates the accent inline without reload. A missing `platform` means no macOS class.
- **Context menu:** `contextmenu` handler → `openContextMenu(e, items)` with Fluent labels. Ids, in order: sidebar request row `ctx-copy-curl, ctx-copy-path, ctx-reveal, ctx-new-request, ctx-rename, ctx-duplicate, ctx-delete` (folder/collection without `ctx-copy-curl`); tab `tab-pin, tab-close-others, tab-close-right, tab-close-all`; KV row `kv-copy-key, kv-copy-value, kv-toggle, kv-move-up, kv-move-down, kv-delete`; response body `viewer-copy, viewer-save, viewer-find, viewer-wrap`. Actions call the same store functions as the toolbar/keyboard paths; no DOM `role="menu"` remains.

## data-testid conventions
Tests (unit and `tests/acceptance/`) query only `data-testid`: kebab-case, area-prefixed (`tree-row`, `tab`, `url-input`, `kv-row`, `resp-headers-row`, `conflict-keep-mine`, `ws-open`, `toast`, `view-{m}` per viewer mode). Rows repeat the same id; dialogs get theirs through `Modal`'s `testid` prop. Keep ids stable — the acceptance harness depends on them. Screen roots: `app-chrome`, `titlebar` (macOS only, carries `data-tauri-drag-region`; no interactive element inside), `workspace-menu`, `sidebar-tree`, `status-bar`, `tabbar`, `request-editor`, `url-bar`, `kv-table`, `body-editor`, `request-settings`, `response-viewer`, `response-body`, `sent-panel`, `toast-stack`, `settings-screen`, `confirm-dialog`, `conflict-dialog`. Context menu item ids reuse M1 testids (`ctx-*`, `tab-*`).

**`data-selectable`:** chrome is unselectable with the arrow cursor (base.css). Data a user may copy carries the boolean attribute `data-selectable` to get text selection and the text cursor: response body, response headers/cookies tables, Sent/Timeline values, expanded toast details. Inputs, textareas and CodeMirror are selectable without it.

## Want to change X → touch
| Want | Change |
|---|---|
| Call a new command | add it in Rust first ([app.md](app.md)), regen bindings, then `ipc.call('<cmd>', { … })` from a store (arg keys camelCase, e.g. `tabId`) |
| New visible text | key in `locales/{en,vi}/<area>.ftl` + `t('<area>-…')`; no literal letters in templates or `title/placeholder/aria-label/alt/label` |
| React to a new watcher field | `onChanged` in `stores/workspace.ts` |
| New viewer mode | `TextMode` in engine → `modes` + branch in `BodyView.svelte` + `viewer-mode-<m>` key |
| New shortcut | `SHORTCUTS` in `src/lib/shortcuts.ts` + handler in `App.svelte` + `shortcuts.ftl` |
| New colour / size / duration | add the token to `tokens.css` (light in `:root`, every `--color-*` again in `[data-theme='dark']`, OKLCH only), use `var(--…)` in the component, run the guard and `contrast.test.ts` |
| New context menu | build `MenuEntry[]` with `t()` labels and call `openContextMenu(e, items)`; tests swap the backend with `setMenuBackend` |
| Make data copyable | add `data-selectable` to its container |
| Measured inline geometry | add file + property to `RUNTIME_GEOMETRY` in the guard; design constants still go to tokens.css |
| New request section (Auth, Scripts…) | add the tab to `request-tabs.ts` order + a panel branch in `RequestEditor.svelte` + `editor-tab-*` key; tests open it with harness `requestTab(key)` |

## Traps
- `JSON.parse` loses integers > 2^53 → `lossless-json` in `json-tree.ts`.
- jsdom lacks `matchMedia`, pointer capture, `scrollIntoView`, `Range.getClientRects/getBoundingClientRect` (CodeMirror) → polyfilled in `src/test/setup.ts`. `@testing-library/svelte` needs `svelteTesting()` and `resolve: { conditions: ['browser'] }` (`vite.config.ts`).
- The URL bar composes `?query` from draft params for display only; the wire URL is built in Rust — keep escaping in sync with `sendrook_model::url::compose_url`.
- Pin TypeScript 6.x (svelte-check rejects 7).
- `pnpm -C app/ui check` excludes `tests/acceptance` (own `tsconfig.json`).
- Row heights live twice: `--size-row-tree` ↔ `Sidebar` `ROW_PX` and `--size-row-line` ↔ `VirtualLines` `ROW` (also the `rowHeight` passed to `VirtualList`); change token and constant together or virtual scrolling drifts.
- Vitest blanks CSS imports (even `?raw`): style tests read `tokens.css` / `base.css` from disk.
- `Menu.popup()` resolves when the menu is shown, not when it closes: the adapter keeps the menu until an item runs, another menu opens or `disposeContextMenus()`.
- CSS `AccentColor` in WebKit is a fixed blue: the system accent comes from Rust (`AppInfo.appearance`), never from CSS.
- Under `mockIPC`, `getCurrentWindow()` needs `mockWindows('main')` and a `plugin:window|show` handler; App swallows `show()` errors so tests without them still pass.

## Tests + IPC mock
`src/test/ipc-mock.ts`: `mockCommands({ cmd: (args) => result })` (unmocked command → `engine.internal` error; thrown value = command error), `calls(cmd)` call log, `emitEvent(name, payload)` for `workspace://changed` / `response://<tab>`. Acceptance harness: `tests/acceptance/harness.ts` (fixtures, Fluent lookups from `locales/`; `appInfo()` includes `platform: 'linux'`, `appearance: null`; `mockWindows('main')` + `plugin:window|show`; `contextMenu(el, id)` opens the menu through a recording `setMenuBackend` and runs item `id`). Design acceptance suites: `tests/acceptance/design-*.test.ts`.

## Verify
`pnpm -C app/ui test` (filter: `pnpm -C app/ui test src/lib/stores`, no `--`), `pnpm -C app/ui check`, `pnpm -C app/ui test:acceptance`. Hard-coded text guard: `src/lib/i18n/no-hardcoded.test.ts`. Token guard + contrast: `pnpm -C app/ui test src/lib/styles` (one area: `-t "source tree <dir>"`).
