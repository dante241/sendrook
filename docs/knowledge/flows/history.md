# Flow: request history — record, list/search, open/save/compare, data folder

Every send from a tab is stored, masked, in `<data folder>/history.sqlite` (one database for every workspace, `sendrook-storage`); the UI reads it per workspace. Code map: [../modules/engine.md](../modules/engine.md#history-recording-masking-api-data-folder), [../modules/storage.md](../modules/storage.md), [../modules/ui.md](../modules/ui.md).

## Record
```mermaid
sequenceDiagram
  participant T as tab (responses.send)
  participant A as request_send (app)
  participant E as Engine::send_one
  participant C as ConsoleStore
  participant H as HistoryState (blocking pool)
  participant S as sendrook_storage::History
  T->>A: request_send {tabId, id}
  A->>E: send_for_tab(tab, id, ctx, cancel)
  E->>E: under the session lock: Sending {template (draft/unsaved incl.), environment, parent, entry_id = Id::monotonic(), limits}
  E->>C: begin → sendrook_http::send → read max(preview, max_body_bytes + longest secret) body bytes once
  E->>C: finish (Seen::of taken first)
  E->>H: Sending::record(Ended::Completed | Failed{error_code}) — spawned, not awaited
  E-->>T: response://<tab> Completed, ResponseView.history_id = entry_id
  H->>H: Recorded::entry: redact_exchange + mask_template + response_body + request_body + scrub_warnings
  H->>S: insert(entry, limits, now): row + search row + prune, one transaction
  S-->>H: ok → HistoryChanged {workspace_id, revision} → app → history://changed (every window)
  S-->>H: error → ConsoleStore::warn(history.write_failed) on the send's console entry
```
- Scripts: the record is taken after the post-response scripts, so the entry holds the send's `tests` and `script_logs` (masked by `scripts::redact` with the send's secrets before they reach `Sending::record`); `history_view` restores them into `ResponseView`, so the Tests tab and console lines of a stored send match the live one.
- Not recorded: chain dependencies, OAuth2 token requests, the CLI (no data folder), cancelled sends, failures before the wire. History off (`history.unavailable` / `history.too_new` at start-up, shown in Settings › Data from `app_info.history_error`) never blocks a send.
- **Live sessions (WebSocket/SSE/Socket.IO/GraphQL subscription):** one entry per session that opened, not per message. The first handshake captures `Sending` (via `prepare`) and builds a `session::history::Entry` (handshake `Head`, headers through `redact_exchange`: `authorization` and the other sensitive headers are `***` whole, as for every kind); `Entry::learn` then takes the send's secrets, the interpolated `init_payload` / `auth` values included, so even the first line (Socket.IO CONNECT, graphql-ws `connection_init`) is masked. Every logged message appends one JSONL line `{seq, dir, at, kind, size, text}`, plus `event` / `ack_id` / `op_id` when the message carries them (Socket.IO event name and ack id, graphql-ws message type and operation id) (`Entry::push`: JSON text masked by `mask_json`, binary as base64, each `text` cut at `max_body_bytes`, the body kept up to the send's keep limit, `len` counts every byte). When the session closes, `Run::drive` calls `Entry::record` → `Sending::record(Ended::Completed { status of the handshake, body = the JSONL, size = its full length })`, so the entry lists, searches and opens like a send, its stored response body being the JSONL log. A handshake that never opened records nothing; reconnects add to the same entry. Saved messages in `RealtimeSpec.messages` are masked like a raw body (`history_mask`).

## List and search
- Sidebar switcher → History (`toggle-history`, Mod+Y / Ctrl+H) → `HistoryList` subscribes `historyEntries` → `history_list { text, request_id: null, before: null, limit: 50 }` for the window's workspace; more pages with the `next` cursor at the end of the scroll; `history://changed` reloads the first page.
- Typing in `history-search` (`historyText`, 150 ms) re-lists: ≥ 3 characters → full-text (URL, name, masked headers, first 64 KiB of both bodies) and each row's `preview` becomes the first matching line; shorter → URL/name substring only.

## View, open, save, compare
- Pick a row → `historySelected`; toolbar = name + `historySubtitle`, `HistoryActions`; content `HistoryView` by `historyMode`:
  - **Request:** `history_get` → `HistoryRequest` (masked wire headers + body; note when `redacted`).
  - **Response:** `responses.openHistory(id)` → `history_view { viewId, id }` → stored response installed under a fresh view id (`ResponseSource::History`, `history-view-badge`, `history-truncated` when cut) → read with the normal `response_*` paging; closed when another entry is picked.
  - **Compare:** `HistoryCompare` lists the request's completed sends (`history_list { request_id, limit: per_request }`), A = picked, B = next older → `response_diff { current: {type:'history', id: A}, baseline: {type:'history', id: B}, part }` (Body or Headers) → `DiffCore` pages rows; Unified or Side by Side (`pairs`).
- **Open:** `history_open { viewId, id }` → engine adds an `Unsaved` request (new id) under the session's `Drafts` with the original's parent → `responses.adopt` + `tabs.openUnsaved` (tab id = view id, `Tab.draft`) → masked fields reported in the `history-opened` status. The tab sends, edits and detaches like any tab (`window_detach` carries `TabDraft`), but is never written to `local.yaml`.
- **Save:** from the History toolbar, `SaveToCollectionSheet` → `history_save { id, parent, name }` (new request file); from an unsaved tab (Save, Mod+S, or "Save" when closing it) → the same sheet → `request_save_as { id, parent, name }` → `tabs.markSaved`. `history.parent_missing` when the target is gone.
- **Viewer baselines:** a response's `DiffView` lists the request's latest `per_request` completed stored sends (`history_list { request_id }`, minus the send shown, which `ResponseView.history_id` names). Showing the compare control the first time picks the tab's previous response, else the newest stored send.
- **Delete / clear:** `history_delete`, `history_clear { scope }` (Settings › Data clears all), `workspaces_history_clear(path)` (Workspaces window), and trashing a workspace; each emits `history://changed`. The list lets go of a picked entry that `history_get` no longer finds.

## Limits
Settings › Data → `settings.update(history)` (`settings_set`, shared settings revision) → engine validates (`settings.invalid_history_limit`) → `HistoryState::set_limits` prunes in the background → `history://changed`. Every insert prunes too. `per_request` only sizes the compare lists.

## Move the data folder
```mermaid
sequenceDiagram
  participant U as Settings › Data
  participant A as app commands
  participant R as WorkspaceRegistry
  participant N as next start (EngineShared::new → data_dir::start)
  U->>U: Change… (folder picker) or Reset to Default → data-dir-alert
  U->>A: app_data_dir_set {path, expectedRevision}
  A->>R: set_data_dir: no unsaved edits in any engine (settings.data_dir_unsaved), target absolute, writable, empty, not the current folder (settings.invalid_data_dir) → UserSettings.pending_data_dir
  U->>A: app_restart → on_exit cleanup → restart
  N->>N: Mover: CopyDb (backup_to) → CopyCookies → Verify (entry count, cookie jar bytes) → SwitchSettings (data_dir) → RemoveOld
  N->>N: failure before the switch: remove the copy, keep the old folder, drop the pending move
  N-->>U: main window: app_data_dir_notice → "moved" / warnings status message
```
- `settings.json` stays in the default folder; only `history.sqlite` (+ WAL files) and `cookies/` move. A `data_dir` setting that is no longer usable falls back to the default folder with `settings.data_dir_unavailable`.

## Want to change X → touch
| Want | Change |
|---|---|
| Record something new | model + `Recorded::entry` + `history_mask` + store migration ([storage.md](../modules/storage.md)) → `HistoryRequest` / viewer |
| Another history action in the toolbar | `HistoryActions.svelte` → engine method in `history/api.rs` → `commands/history.rs` + registration ([app.md](../modules/app.md)) |
| Another compare source | `ResponseRef` variant → `resolve_source` → `DiffView` / `HistoryCompare` choices |
| Move more data with the folder | `Mover::copy` + a `MoveStep` + the verify and `Mover::remove_old` steps in `crates/storage/src/data_dir.rs` |

## Traps
- The send never waits for the history write: tests must call `Engine::history_idle` before reading the database.
- Masking happens before the store; never index or store a value that did not go through `Recorded::entry`.
- An unsaved tab exists only in the engine session: closing the workspace drops it, and nothing in `local.yaml` refers to it.
- Opening an entry from the History view switches to a request tab, and the active-tab effect leaves the History view.
- A session's entry is written only when it closes: a log the user is still watching is not in History yet, and an app killed mid-session leaves none.
- A data folder move needs a restart; the running engines keep the old folder until then.

## Verify
`cargo test -p sendrook-storage`, `cargo test -p sendrook-engine --test runner session_history::` (session entries), `cargo test -p sendrook-engine --test serial --test it -- history_record:: history_api:: history_limits:: data_dir:: trash_history::`, `cargo test -p sendrook-engine --features acceptance --test acceptance m4b::`, `cargo test -p sendrook-app --test it -- history_ipc:: detach_draft::`, `cargo test -p sendrook-app --features acceptance --test acceptance m4b::`, `pnpm -C app/ui test src/lib/components/history src/lib/stores/history.test.ts`, `pnpm -C app/ui test:acceptance tests/acceptance/m4b`. The real restart + move is checked on the real app (`pnpm -C app/ui tauri dev`).
