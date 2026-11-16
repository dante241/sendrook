# app/ui (Svelte 5 frontend)

Vite SPA, Svelte 5 runes, TypeScript, pnpm. Shows state and calls commands; never computes what is sent or written (rule: `agents/planning/sendrook/ARCHITECTURE.md`, IPC contract). Commands and payload types come from the generated `src/lib/bindings.ts` (see [app.md](app.md)).

## Layout
| Path | Role |
|---|---|
| `src/App.svelte` | startup (`app_info` → `settings.load` → reopen `recent_workspaces[0]`), global shortcuts (`bindShortcuts`), panes |
| `src/lib/ipc.ts` | `ipc.call(cmd, args)` typed by `CommandName`/`CommandResult`; failures → `IpcError { code, detail }`; `ipc.listen`; `errorInfo(e)` |
| `src/lib/stores/workspace.ts` | tree, load warnings, `conflicts`, tab persistence, workspace switch, tree ops |
| `src/lib/stores/tabs.ts` | open tabs (`preview`, `pinned`, `dirty`, `revision`), close-with-confirm (`requestClose` / `resolveClose`) |
| `src/lib/stores/settings.ts` | `UserSettings` copy; `load`, serialized `update` |
| `src/lib/stores/responses.ts` | per-tab `TabResponse` driven by `response://<tab>` events |
| `src/lib/stores/{toasts,layout}.ts` | error toasts (`toasts.error(ErrorInfo)`), split ratio/orientation |
| `src/lib/components/editor/` | `RequestEditor.svelte`, `pending.ts` (`holdEdits` / `commitEdits`) |
| `src/lib/components/body/BodyEditor.svelte` | body editor on CodeMirror (`createEditor` in `src/lib/cm/`) |
| `src/lib/components/viewer/` | `ResponseViewer.svelte`, `BodyView.svelte`, `VirtualLines.svelte`, `pages.svelte.ts` (`Pages`), `json-tree.ts` |
| `src/lib/components/tabs/` | `TabBar.svelte`, `ConflictDialog.svelte` |
| `src/lib/i18n/` | Fluent runtime (`t`, `tCode`, `setLang`, `negotiate`, `available`), see [i18n.md](i18n.md) |

## Flows
- **Edit → engine:** editors hold typed edits (URL commits on blur, body after a pause) and register a flush via `holdEdits`. Send/save shortcuts first `await commitEdits()` so the engine has what is on screen, then `responses.send(id, id)` / `workspace.saveRequest(id)`. Each edit goes through `request_edit` (a `RequestEdit` op) and the returned `RequestDraft` is shown; `tabs.markDirty` follows `draft.dirty`.
- **Disk change:** `workspace://changed` → `onChanged`: tree replaced, `removed` tabs closed, `conflicts` stored (→ `ConflictDialog` → `workspace.resolveConflict(id, 'KeepMine'|'TakeDisk')`), other `changed` ids → `tabs.reload` bumps `revision` of non-dirty tabs → `RequestEditor` reloads via `request_get`.
- **Workspace switch** (`workspace.open` / `create` → `switchTo`): stop tab persistence (a tab save landing mid-switch could hit either workspace) → await the command → failure: restart persistence with the saved snapshot, current workspace stays live → success: `leave(old)` (unlisten, `responses.reset`, drop old tabs but keep ones opened meanwhile) → `load` (listen `workspace://changed`, `workspace_local_get` → `restoreTabs`, `workspace_dirty` → mark dirty, `persistTabs` → `workspace_local_set` on change).
- **Response viewer:** body ≤ `display_limit_bytes` → loaded whole (JSON tree via `lossless-json`, CodeMirror); larger → `VirtualLines` paged through `response_text` (`Pages`), search via `response_search`; hex via `response_bytes`. The body never crosses IPC in one piece.
- **Settings:** `settings.update(change)` shows the change at once, then (chained, one at a time) re-reads `settings_get`, applies `change`, `settings_set`; language applied via `setLang(negotiate(...))`.

## data-testid conventions
Tests (unit and `tests/acceptance/`) query only `data-testid`: kebab-case, area-prefixed (`tree-row`, `tab`, `url-input`, `kv-row`, `resp-headers-row`, `conflict-keep-mine`, `ws-open`, `toast`, `view-{m}` per viewer mode). Rows repeat the same id; dialogs get theirs through `Modal`'s `testid` prop. Keep ids stable — the acceptance harness depends on them.

## Want to change X → touch
| Want | Change |
|---|---|
| Call a new command | add it in Rust first ([app.md](app.md)), regen bindings, then `ipc.call('<cmd>', { … })` from a store (arg keys camelCase, e.g. `tabId`) |
| New visible text | key in `locales/{en,vi}/<area>.ftl` + `t('<area>-…')`; no literal letters in templates or `title/placeholder/aria-label/alt/label` |
| React to a new watcher field | `onChanged` in `stores/workspace.ts` |
| New viewer mode | `TextMode` in engine → `modes` + branch in `BodyView.svelte` + `viewer-mode-<m>` key |
| New shortcut | `SHORTCUTS` in `src/lib/shortcuts.ts` + handler in `App.svelte` + `shortcuts.ftl` |

## Traps
- `JSON.parse` loses integers > 2^53 → `lossless-json` in `json-tree.ts`.
- jsdom lacks `matchMedia`, pointer capture, `scrollIntoView`, `Range.getClientRects/getBoundingClientRect` (CodeMirror) → polyfilled in `src/test/setup.ts`. `@testing-library/svelte` needs `svelteTesting()` and `resolve: { conditions: ['browser'] }` (`vite.config.ts`).
- The URL bar composes `?query` from draft params for display only; the wire URL is built in Rust — keep escaping in sync with `sendrook_model::url::compose_url`.
- Pin TypeScript 6.x (svelte-check rejects 7).
- `pnpm -C app/ui check` excludes `tests/acceptance` (own `tsconfig.json`).

## Tests + IPC mock
`src/test/ipc-mock.ts`: `mockCommands({ cmd: (args) => result })` (unmocked command → `engine.internal` error; thrown value = command error), `calls(cmd)` call log, `emitEvent(name, payload)` for `workspace://changed` / `response://<tab>`. Acceptance harness: `tests/acceptance/harness.ts` (fixtures, Fluent lookups from `locales/`).

## Verify
`pnpm -C app/ui test` (filter: `pnpm -C app/ui test src/lib/stores`, no `--`), `pnpm -C app/ui check`, `pnpm -C app/ui test:acceptance`. Hard-coded text guard: `src/lib/i18n/no-hardcoded.test.ts`.
