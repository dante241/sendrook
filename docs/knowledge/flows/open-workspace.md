# Flow: open / switch / reload a workspace (desktop app)

```mermaid
sequenceDiagram
  participant UI as stores/workspace.ts
  participant C as workspace_open (commands/workspace.rs)
  participant E as Engine
  participant W as sendrook-workspace
  participant T as watcher thread
  UI->>UI: switchTo: stop persistTabs (snapshot saved local state)
  UI->>C: ipc.call('workspace_open', {path})
  C->>E: open_workspace(path)
  E->>W: open(dir) on blocking pool (missing manifest → workspace.not_found{path})
  E->>E: install: tree_of + warnings, watch::start, set_session (old Session + watcher dropped), publish
  C->>C: startup::record_recent → settings.json
  C-->>UI: WorkspaceSnapshot {tree, warnings}
  UI->>UI: leave(old tabs) → load: listen workspace://changed, workspace_local_get → restoreTabs, workspace_dirty, persistTabs
  T->>E: batch of paths → reload → merge
  E-->>UI: workspace://changed WorkspaceEvent {tree, changed, removed, conflicts}
  UI->>UI: onChanged → close removed tabs, store conflicts, tabs.reload(changed)
```

- App start reopens `recent_workspaces[0]` the same way (`App.svelte`).
- Failure (bad path, newer format): toast via `run`, the previous workspace stays fully live and tab persistence restarts with the pre-switch snapshot.
- Tab state lives in `.sendrook/local.yaml` (`read_local` / `write_local`); writes there never raise watcher events.
- Saves by the app reload nothing: `merge` sees an equal model and stays silent. A save that races an outside change first `refresh`es and returns a conflict instead of overwriting.

## Want to change X → touch
| Want | Change |
|---|---|
| Something restored per workspace | field on `LocalState` (keep `extra`) → `localOf` / `restoreTabs` in `stores/workspace.ts` |
| Work done on every open | `Engine::install` (engine side) or `load` (UI side) |
| New template for create | `WorkspaceTemplate` + `apply_template` in `ops.rs` + `ws-template-*` option in `WorkspaceMenu.svelte` |

## Traps
- Don't keep listeners or persistence from the old workspace: `leave` must run before `load`, else tab saves land in the new workspace's `local.yaml` with old ids.

## Verify
`cargo test -p sendrook-engine --test async_open --test watch`, `cargo test -p sendrook-app --test ipc`, `pnpm -C app/ui test src/lib/stores src/lib/components/workspace`.
