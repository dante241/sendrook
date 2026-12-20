# Flow: API Design (spec editing, lint, docs, sync, mock server)

A spec is a raw OpenAPI 3.0 / 3.1 file under `<root>/specs/` (`*.yaml|yml|json`), edited as text in the API Design window. The engine stores it (`sendrook_workspace::specs`), lints it and builds the docs preview through `sendrook-spec` ([../modules/spec.md](../modules/spec.md)), and generates / syncs a collection from it on request only. A spec can also be served by a local mock server ([Mock server](#mock-server), [../modules/mock.md](../modules/mock.md)). Store: [../modules/workspace.md](../modules/workspace.md#spec-files-specs). Engine: [../modules/engine.md](../modules/engine.md#spec-design-api-design-window). UI: [../modules/ui.md](../modules/ui.md#api-design-window). Types: [../modules/model.md](../modules/model.md#spec-design-specrs).

```mermaid
sequenceDiagram
  participant UI as ApiDesignWindow (app/ui)
  participant C as commands/spec.rs (Tauri)
  participant E as Engine (spec.rs / spec_sync.rs)
  participant W as sendrook_workspace::specs
  participant S as sendrook-spec
  participant WT as watcher (watch.rs)
  UI->>C: spec_list → spec_read(path)
  C->>E: spec_list: list_specs + lint counts + links (stale = hash ≠ spec_hash)
  loop typing
    UI->>C: spec_lint(text) 300 ms after the last edit (older answers dropped)
    C->>E: blocking pool → S: lint(text) → SpecLint (gutter + Problems)
    UI->>C: spec_save(path, text, expected_revision) 800 ms after the last edit, on blur / ⌘S / switch / close
    E->>E: spec_seen[path] = revision of text (before the write)
    E->>W: write_spec: revision still expected? → write_atomic → new revision
  end
  WT->>WT: batch under specs/ → SpecChanged{path, revision} unless revision == spec_seen[path]; no reload
  WT-->>UI: spec://changed (API Design windows of the engine)
  UI->>C: spec_doc(text) (Docs Preview) → S: doc → SpecDoc
  UI->>C: spec_sync_preview(path, collection?)
  E->>S: parse → plan(root, SpecSource{path, hash}, collection) → SyncPlan (pending slot)
  UI->>C: spec_sync_commit(id, include, theirs, expected_vars_revision)
  E->>E: spec unchanged? vars revision? → apply → write_vars (collection) → write_examples → delete_in (orphans) → Entry::Sync → one WorkspaceEvent
  UI->>C: spec_sync_undo(undo) (status message Undo)
```

## Steps
1. **Open**: palette `api-design` ("API Design…") or Window › API Design… → `window_open_api_design(ApiDesignOpen { spec })` → `windows::open_api_design`: one `apidesign-<ULID>` window per engine (an open one gets `apidesign://open` + focus), page `index.html?view=apidesign[&spec=…]`, capability `capabilities/apidesign.json`. No workspace → `engine.no_workspace`.
2. **List**: `Engine::spec_list` → `list_specs` (recursive under `specs/`, sorted by path, hidden files and dirs skipped, symlinks leaving the root skipped) → per file `SpecEntry { path, name, version, errors, warnings, revision, collections }`: lint counts from the bytes (over `SPEC_FILE_LIMIT` 50 MiB: not linted; not UTF-8: one error), `collections` = collections whose `extra.openapi.spec` is this path, `stale` when their `spec_hash` differs from the file's `fnv1a64`. The window opens `?spec=` or the first spec; the open spec's counts come from its live lint.
3. **Edit**: `spec_read` → `SpecText { path, text, revision }`. The buffer (`stores/spec-editor.ts`) writes `SAVE_DELAY_MS` (800 ms) after the last edit and at once on flush (⌘S through the menu bridge, blur, spec switch, window close) with the revision it last read or wrote. Lint (`spec_lint`, text only, no path) runs `LINT_DELAY_MS` (300 ms) after the last edit; problems mark the line-number gutter and fill the Problems panel (All / Errors); a click or Enter reveals the key's line and column.
4. **Changed on disk**: the watcher reports each spec file change as `SpecChanged { path, revision }` (`revision: None` = removed) on `Engine::subscribe_specs`, skipping a revision the engine wrote itself (`spec_seen`) and repeats of the same bytes; it does **not** reload the workspace. The app forwards it as `spec://changed` to the engine's API Design windows. A clean buffer reloads in place; a buffer with edits not yet written shows the changed bar (Reload / Keep Mine) or the deleted bar (Save Again / Close). A save refused with `spec.changed_on_disk` shows the changed bar too. Another spec's change only refreshes the list.
5. **Create / rename / delete**: `spec_create(name)` writes `specs/<slug>.yaml` (`-2`, … when taken) with a starter text that lints clean; `spec_rename(path, name)` keeps the extension, refuses a taken name (`spec.exists`) and rewrites `extra.openapi.spec` of every collection linked to the old path; `spec_delete(path)` moves the file to the workspace's trash bin (`trash_spec`; deleted when there is no bin). After every write in the app the window calls `refreshSpecs()` (one `spec_list`).
6. **Docs Preview**: the Editor / Docs Preview switch; the preview calls `spec_doc(text)` when it opens and 300 ms after the text last changed; an unreadable spec shows the unavailable state; "Show in Editor" reveals `DocOperation.line`.
7. **Sync preview**: Sync Collection… → sheet with a collection pop-up (the spec's first linked collection, else "New collection") → `spec_sync_preview(path, collection)`: refresh the session, read the spec, `parse`, `sync::plan` → `SyncPlan { id, spec, spec_revision, collection, collection_name, added, updated, conflicts, moved, orphaned, unchanged, relink, warnings }`, kept as the session's one pending preview (a newer one replaces it). Sections: Added, Updated, Kept edits (Keep Mine / Use Spec per group), Moved, No longer in the spec; added / updated / moved start checked, orphans unchecked.
8. **Commit**: `spec_sync_commit(id, include, theirs, expected_vars_revision)`: not the pending id, or the spec's revision changed since the preview → `spec.sync_expired`; old vars revision → `vars.stale_revision`; unknown key → `spec.sync_unknown_item`; nothing to do → `spec.nothing_selected` (a relink-only plan is accepted with empty keys). Then one `write_vars` writes the collection (a new one at the root, file name by slug), `write_examples` writes the examples of new requests (a failure removes the new requests, or the whole new collection), `delete_in` moves the checked orphans to the trash (its own undo id, `SyncReport.delete_undo`). Open drafts of rewritten requests are marked changed on disk (`mark_conflicts`). One `Entry::Sync` goes on the undo stack and exactly one `WorkspaceEvent` is sent (main windows refresh through `workspace://changed`). Returns `SyncReport { collection, created, updated, deleted, undo, delete_undo, tree, warnings }`.
9. **Undo**: the sheet closes and the window's status message offers Undo → `spec_sync_undo(undo)`: each request still as the commit left it gets its earlier version back (one edited since is kept, `spec.sync_undo_stale`), created requests go to the trash (the whole collection when the commit created it), the collection's own fields return, the deleted requests are restored; one `WorkspaceEvent`.
10. **Close**: closing the window (or quitting with it open) goes through `window://close-requested`; the UI flushes the buffer and calls `window_close`; the shell destroys it after `FLUSH_TIMEOUT` (2 s) at the latest.

## Mock server
1. **Load**: on mount `ApiDesignWindow.svelte` runs `followMocks` (`listenWindow` on `mock://traffic` and `mock://changed`) and `loadMocks`: `mock_server_list` (saved mocks of the workspace) + `mock_list` (running ones) + `mock_traffic(id)` per running mock. A failure is only logged (`console.warn`) and the window works as without mocks.
2. **Switch**: the mock bar of the open spec (`MockBar`, editor and Docs Preview) → `toggleMock(path)`: no saved mock for the spec → `mock_server_create(path)` (`Mocks::mock_server_create`, `sendrook-mock`: name from `info.title`, lowest free port from 4010); then `mock_start(id)` → `Mocks::mock_start_saved` → `Mocks::mock_start` (build the table on the blocking pool, bind `127.0.0.1:<port>`, spawn the server, `reload::ensure`) → `MockInfo`. A running mock → `mock_stop(id)`. The switch shows the engine's state, never the click; a refused action (`mock.port_in_use {port}` …) replaces the address on the bar and shows an error card.
3. **Knobs**: Latency / Error rate fields → `setKnobs` shows them at once and calls `mock_update(id, knobs)` 300 ms after the last valid edit (`Mocks::mock_update`: live without restart, written to the saved mock; an invalid value stays marked in the field and is not sent).
4. **Requests**: a client calls `http://127.0.0.1:<port>`; `serve::answer` → `MockTable::respond` → reply → `Live::record` → `MockEvent::Traffic` → `forward_mock_events` → `mock://traffic` to the engine's API Design windows → `addHits` (one per `seq`, last 5) → `MockTraffic` under Problems (shown while the open spec's mock runs).
5. **Reload**: spec saved in the window (`spec_save` → `mock_spec_saved`), spec changed outside (`SpecChanged`), collections or examples changed (`WorkspaceEvent`, or `Engine::write` → `mock_workspace_written`) → `reload::run` rebuilds the affected mocks → `MockEvent::Changed` → `mock://changed` → `setInfo` (examples count on the bar).
6. **Sidebar**: `MockServerList` (hidden while empty) lists saved mocks: running dot, name, `:port` or "stopped"; a click opens the spec, the context menu Start / Stop and Delete (`mock_server_delete`, stops it first).
7. **End**: closing the last API Design window of the engine calls `mock_stop_all`; closing the workspace drops the engine and its mocks. Ports are free again.

## Want to change X → touch
| Want | Change |
|---|---|
| New spec command | `Engine::spec_*` → `commands/spec.rs` + `lib.rs` handler list → permission under `app/src-tauri/permissions/autogenerated/` + `capabilities/apidesign.json` (+ capability pin in `tests/contract.rs`) → regen `bindings.ts` |
| New sync section or field | `SyncPlan` (model) → `sync::plan` → `SpecSyncSheet.svelte` + `apidesign-sync.ftl` (en + vi) |
| Different autosave / lint delay | `SAVE_DELAY_MS` in `stores/spec-editor.ts`, `LINT_DELAY_MS` in `lib/cm/spec.ts` |
| Mock routing, replies, knobs, reload | [../modules/mock.md](../modules/mock.md#want-to-change-x--touch) |
| Mock bar / traffic / sidebar list | `MockBar.svelte` / `MockTraffic.svelte` / `MockServerList.svelte` + state in `stores/mock.ts` + `apidesign-mock.ftl` / `apidesign-mock-traffic.ftl` (en + vi) |

## Traps
- `spec_seen` is set **before** the write lands so the watcher never reports the app's own save; recorded after the write, a fast watcher batch would report the app's own save as an outside change.
- The watcher partitions each batch: spec paths never trigger a workspace reload (the load budget of `ARCHITECTURE.md` §13), any other path still does. A spec change must never go through `WorkspaceEvent`.
- Commit re-reads the spec and compares its revision with the preview's; a spec edited between preview and Apply must be previewed again, never applied with a stale plan.
- The pending preview is per session (one slot): a second window previewing replaces the first one's plan, whose Apply then gets `spec.sync_expired`.
- Duplicating a linked request / folder / collection strips `extra.openapi` (`sendrook_spec::link::strip` in `ops.rs`): a copy is not synced.
- The watcher's `spec_seen` skip hides the window's own save from `SpecChanged`, so the mock reload hears about it only through `mock_spec_saved`; an engine write of collections or examples that sends no `WorkspaceEvent` reaches it only through `mock_workspace_written`.
- Mock commands and events exist only for `apidesign-*` windows (`capabilities/apidesign.json`, `forward_mock_events`): the main window cannot start a mock.
- Examples a sync commits from the spec are marked `extra.openapi.generated` and are not served as saved examples: the bar's "N saved examples" counts only examples the user saved.

## Verify
- Store: `cargo test -p sendrook-workspace --lib specs::`.
- Engine: `cargo test -p sendrook-engine --test runner -- spec_store:: spec_sync::`; watcher `cargo test -p sendrook-engine --test it watch::spec::`; codes `--test it codes_m4c::m9a::`.
- Acceptance: `cargo test -p sendrook-engine --features acceptance --test acceptance m9a::`, same for `sendrook-import` and `sendrook-app`; IPC `cargo test -p sendrook-app --test run_ipc spec_ipc::`; window `--test it windows::apidesign::`.
- UI: `pnpm -C app/ui test src/lib/components/apidesign src/lib/cm/spec.test.ts` and `pnpm -C app/ui test:acceptance tests/acceptance/m9a`.
- Mock server: [../modules/mock.md](../modules/mock.md#verify); UI `pnpm -C app/ui test src/lib/stores/mock.test.ts` and `pnpm -C app/ui test:acceptance tests/acceptance/m9b`.
