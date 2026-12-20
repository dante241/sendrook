# Manage workspaces (popover → Workspaces window → registry)

Recent workspaces are listed in `UserSettings.recent_workspaces` (paths, most recent first). A main window switches between them from the sidebar popover; every other change (rename, move, defaults, forget, relocate, trash) happens in the single Workspaces window and goes through `WorkspaceRegistry` by path.

```mermaid
sequenceDiagram
  participant P as WorkspaceSwitcher (main window)
  participant W as WorkspacesWindow (?view=workspaces)
  participant S as stores/workspaces.ts
  participant C as commands/workspaces.rs
  participant R as WorkspaceRegistry (engine workspaces.rs)
  P->>P: ws-button → ws-menu: workspaces_list, ws-search filter, ws-recent-item → switchWorkspace
  P->>C: ws-manage → open-workspaces → window_open_workspaces(root)
  C->>W: windows::open_workspaces: open (label workspaces) or focus + workspaces://select
  W->>S: workspaces_list + workspaces_info(path) for the selected row
  S->>C: workspaces_<verb>(path, …)
  C->>C: recent(path) — not listed → workspace.not_recent
  C->>R: rename / move_to / set_* / forget / relocate / trash
  R->>R: live(root)? use that engine (save path, watcher, drafts) : engine_at → short session, dropped after
  R-->>S: WorkspaceInfo / WorkspaceEntry / ()
  S->>S: reload list + info (failure: error card, state kept)
```

## Steps
- **Popover** (`WorkspaceSwitcher.svelte`, in the sidebar's `side-top`): lists `workspaces_list()` (`WorkspaceEntry { path, name, missing, open }`), the open one `aria-current`, missing folders disabled; picking a row runs `switchWorkspace` (asks `SwitchConfirm` when the window has unsaved drafts). Actions: `ws-new` (`new-workspace`), `ws-open` (`open-folder`), `ws-reveal` (`workspace_reveal`: opens the window's root folder), `ws-manage` (`open-workspaces`).
- **Window**: `WindowSpec::workspaces(path)` (`WindowKind::Workspaces`, label `workspaces`, one instance); a second open focuses it and emits `workspaces://select` (`WORKSPACES_SELECT` in the store). `WorkspacesWindow.svelte` mounts without `App` (no workspace, no tabs): `wss-filter` + `wss-row` list on the side, `WorkspaceDetail.svelte` (`wss-*` fields) on the right; it reloads the list on focus.
- **Guard**: every command that changes, moves, trashes or reveals a folder takes only a path listed in `recent_workspaces` (`recent` in `commands/workspaces.rs`, else `workspace.not_recent`), so a webview cannot reach any other folder. `workspaces_list`, `workspaces_info`, `workspaces_forget`, `workspaces_open` need no listed path.
- **Capabilities** are per window: `capabilities/workspaces.json` (window `workspaces`: only `workspaces_*`, `app_info`, `settings_get`, `dialog:allow-open`), `settings.json` (window `settings`), `default.json` (`main`, `workspace-*`). `tests/contract.rs` pins each exact set.
- **Open**: `workspaces_open(path)` → `windows::show_workspace`: focuses a window already showing that root, else adds it to recent and spawns a new main window on it.
- **Move** (`move_to`): an open root is moved by its own engine (`Engine::move_root`: watcher stopped, `rename`, reopen + new watcher at the destination, session kept with drafts and undo, windows get the new tree in a workspace event; any failure renames back and restarts the old watcher); a closed one is a plain same-volume rename. The recent entry is replaced in place (`replace_recent`). Destination exists → `workspace.move_target_exists`.
- **Trash** (`trash`, UI asks first with `wss-trash-alert` because secrets and cookies cannot be undone): refused for a live root (`workspace.in_use`, UI shows `wss-in-use-help`); no bin → `workspace.trash_unavailable`, nothing changed. Under the root's registry `slot` lock (an open of that root waits): take the keychain secrets (`secrets::workspace_secret_keys`) and the cookie jar (`cookies::take_saved`) unless another recent/open workspace has the same manifest `id`, then `bin.trash([root])`; a failing bin puts both back. After the bin succeeded, the workspace's request history is deleted too (same shared-id rule; a failed delete only leaves entries no workspace shows). Then the path leaves `recent_workspaces`.
- **History row** ("Data on this Mac" card in `WorkspaceDetail.svelte`): `workspaces_info` carries `WorkspaceInfo.history` (`HistoryStats`, `None` when history is off); `workspaces_history_clear(path)` (`recent` guard, `ws-history-alert` first) → `WorkspaceRegistry::history_clear` → `history://changed`. Flow: [history.md](history.md).
- **Forget** drops the entry only; **relocate** replaces it with a folder that holds a `sendrook.yaml` (else `workspace.not_found`).
- **Defaults**: `set_default_env` writes `Workspace.default_env` in `sendrook.yaml`; on open, `apply_default_env` copies it into `local.yaml` `active_env` only when that has none and the environment still exists. `set_file_change` / `set_reload` write this checkout's `local.yaml`; `set_defaults` = workspace-level `RequestSettings`.
- **Startup**: `startup_workspace()` → `None` while `UserSettings.show_welcome` (Welcome screen), else the most recent path whose `sendrook.yaml` exists.

## Want to change X → touch
| Want | Change |
|---|---|
| New management action | registry method in `crates/engine/src/workspaces.rs` → command in `app/src-tauri/src/commands/workspaces.rs` (through `recent` when it touches files) → register + `allow-workspaces-*` in `capabilities/workspaces.json` and the set in `tests/contract.rs` → `stores/workspaces.ts` method → `WorkspaceDetail.svelte` control (`wss-*`) + `workspaces-*` Fluent keys |
| New popover row | `actions` in `WorkspaceSwitcher.svelte` |
| New error | `EngineError::Workspace…` + code in `ERROR_CODES` → `locales/{en,vi}/errors.ftl` |

## Traps
- Never trash or delete a root any window shows: its watcher and drafts would point at nothing. `move_to` is the one operation allowed on a live root, and only through `move_root`.
- Secrets and the cookie jar are keyed by the workspace `id`, which a copied folder shares: deleting them for one copy would empty the other. A locked or unreachable keychain is not "nothing to delete" (only an age-file-only store is, `in_workspace_only`).
- Paths in `recent_workspaces` are stored as given; compare through `recent_matching` (as given or by canonical root), never by string alone.

## Verify
`cargo test -p sendrook-engine --test it -- workspaces:: app_prefs::`, `cargo test -p sendrook-app --test it -- workspaces:: contract:: windows::`, `pnpm -C app/ui test src/lib/components/workspace src/lib/components/workspaces`, `pnpm -C app/ui test:acceptance tests/acceptance/m4r/workspace.test.ts tests/acceptance/m4r/workspaces-window.test.ts`. Moving a folder to the real OS Trash and the Finder reveal are checked by hand.
