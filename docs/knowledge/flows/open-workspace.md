# Flow: open / switch / reload a workspace (desktop app)

Each window is bound to one engine; each workspace root has at most one engine (`WorkspaceRegistry`), shared by every window that opened it.

```mermaid
sequenceDiagram
  participant UI as stores/workspace.ts
  participant C as workspace_open (commands/workspace.rs → windows::open_workspace)
  participant R as WorkspaceRegistry
  participant E as Engine (of that root)
  participant W as sendrook-workspace
  participant T as watcher thread
  UI->>UI: switchTo: stop persistTabs (snapshot of local state kept)
  UI->>C: ipc.call('workspace_open', {path})
  C->>R: open(path): canonical root → live engine? (Arc, None) : new Engine::with_shared + open_workspace (Arc, Some(snapshot))
  R->>E: new root: open_workspace → W::open on blocking pool (examples loaded last, orphans warned) → install (tree_of, watch::start, set_session, publish)
  C->>E: Some(snapshot) → use it. None + another window bound to that engine (shown_elsewhere) → share engine and session (drafts, undo, watcher kept); snapshot of the live tree, no warnings. None + no other window shows it (also the caller reopening its own root) → engine.open_workspace re-reads from disk (new Session: drafts and undo dropped)
  C->>C: idle.add_recent(path) → settings.json; bind(caller label → engine); forward_workspace_events(engine) once
  C-->>UI: WorkspaceSnapshot {tree, warnings}
  UI->>UI: leave(old tabs) → load: listenWindow workspace://changed, workspace_local_get (this window's WindowLocalState) → restoreTabs, workspace_dirty, persistTabs
  T->>E: batch of paths → reload → merge
  E-->>UI: workspace://changed to every window bound to this engine
  UI->>UI: onChanged → close removed tabs, store conflicts, tabs.reload(changed)
```

- **Window start:** `workspace.bootstrap` → `window_bootstrap` gives `workspace` (root the window is bound to, `null` for a fresh `main`) and its saved tabs — or, when it saved none yet, the tabs it was opened with (`window_open` on a request); `takeBootTabs` hands them once to the first `load`. App opens `bootstrap.workspace`, or for `main` `recent_workspaces[0]`. A new window opened on a workspace (`window_open`) goes through the same registry and binds to the live engine as is, so it shares drafts, undo history and watcher with any window already on that root.
- Only the calling window is rebound; other windows on the old root keep it (the old engine lives while any window holds it, then its session and watcher drop).
- Failure (bad path, newer format): toast via `run`, the previous workspace stays fully live and tab persistence restarts with the pre-switch snapshot.
- **Local state per window:** `.sendrook/local.yaml` (`read_local` / `write_local`) holds `windows.<key>` (`main`, or `w-<ULID>` for secondary windows) with `tabs` (`tab_id`, `request_id`, `pinned`), `active_tab`, `secondary_tab`, `focused_pane` — so the two-request split comes back too. `set_window_local` replaces only the caller's entry; legacy `open_tabs` migrate to `windows.main`; the first write of a new registry session drops every window but `main`; a closed secondary window removes its entry. Writes there never raise watcher events.
- **Per-session variable state:** a new session (each `Engine::open_workspace` / registry load) starts with `vars_revision` 0, an empty chain cache and `active_env` read from `local.yaml` (workspace-wide, not per window; `set_window_local` keeps it). Joining a live session keeps all three. The UI reloads `env_list` when the workspace root changes (`App`).
- Missing defaults: an unknown key → empty `WindowLocalState` (`focused_pane: primary`); tabs whose request is gone are skipped by `restoreTabs`.
- Saves by the app reload nothing: `merge` sees an equal model and stays silent. A save that races an outside change first `refresh`es and returns a conflict instead of overwriting.

## Want to change X → touch
| Want | Change |
|---|---|
| Something restored per window | field on `WindowLocalState` (model, `serde(default)`) → `localOf` / `restoreTabs` in `stores/workspace.ts` (+ `window_bootstrap` if needed before the first frame) |
| Something restored per checkout, all windows | field on `LocalState` (keep `extra`) |
| Work done on every open | `Engine::install` (engine side), `windows::open_workspace` (shell) or `load` (UI side) |
| New template for create | `WorkspaceTemplate` + `apply_template` in `ops.rs` + `ws-template-*` option in `NewWorkspaceSheet.svelte` |

## Traps
- Don't keep listeners or persistence from the old workspace: `leave` must run before `load`, else tab saves land in the new workspace's `local.yaml` under the wrong state.
- Opening the same folder through a symlink or `/var` vs `/private/var` must hit the same engine — always compare canonical roots.
- Re-opening a root that another window shows must not replace its `Session`: drafts and undo history belong to every window on that root. Only a root no other window shows is re-read (its drafts and undo go).

## Verify
`cargo test -p sendrook-engine --test it -- async_open:: watch:: sessions:: window_local::`, `cargo test -p sendrook-workspace --test it local_state::`, `cargo test -p sendrook-app --test it -- ipc:: windows::`, `pnpm -C app/ui test src/lib/stores src/lib/components/workspace`.
