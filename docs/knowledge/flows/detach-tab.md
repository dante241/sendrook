# Flow: detach a tab into a new window

A tab moves between windows of the **same engine** (same workspace root): nothing is re-sent and the response snapshot never moves — only the owner of the tab id changes in `Windows.tabs` (`app/src-tauri/src/windows.rs`).

```mermaid
sequenceDiagram
  participant S as source window UI (TabBar drag-out / detach-tab command)
  participant A as windows.rs (AppState)
  participant T as target window UI
  participant E as Engine (shared)
  S->>S: detachTab(tabId): commitEdits() (engine has every typed edit)
  S->>A: window_detach {tabId}
  A->>A: check_tab; owner must be the caller (window.tab_not_owned); a running send → window.transfer_failed
  A->>E: window_local(source key) → the tab's WindowTab (else built from the last sent request)
  A->>A: spawn_window: bind workspace-<ULID> → same engine (+ transfer id), build_window (hidden), set native theme
  A->>A: transfers[id] = Transfer{source, target, tab, deadline = now + TRANSFER_TIMEOUT (10 s)}; spawn expire
  A-->>S: WindowReceipt {label, transfer_id}
  T->>A: window_bootstrap (window://* listeners attached first) → WindowBootstrap {transfer_id, settings, …}
  T->>A: window_ready {transferId} (bootstrapWindow, when transfer_id is set)
  A->>A: caller must be the target; deadline not passed (window.transfer_expired); tab still owned by source and idle
  A->>A: Tab.owner = target (atomic under the tabs lock)
  A-->>S: emit_to(source) window://detached {tab_id}
  S->>S: onDetached: responses.drop + tabs.drop (no response_close: the snapshot lives on for the target)
  A-->>T: TabTransfer {tab, response: last ResponseView} → target restores the tab and its response
```

- From the moment `window_ready` returns, `response://<tabId>`, response paging and the tab's sends are routed to/allowed for the target only (`check_owner`, `end_send` returns the current owner).
- Failure branches: target never ready → `expire` after 10 s `release`s and destroys the target; the tab stays in the source (it was only reserved). `window_ready` from a non-target window, a second time, or after the source started a send → `window.transfer_failed`.
- Live session: a tab with a slot in `Windows.sessions` (a WebSocket/SSE session open or its handshake running) cannot move: `windows::detach` returns `window.transfer_failed` before any window is built and the tab stays where it is. Once the session has ended the tab moves like any other. See [live-session.md](live-session.md).
- Spill files: the tab's `ResponseSnapshot` stays in the engine's `ResponseStore` keyed by tab id throughout; it is freed when the owning window closes the tab (`response_close`) or is released (`release` → `close_response` for every tab it owns).
- Closing a window: `CloseRequested` is held → `window://close-requested` → UI asks per dirty request (`tabs.ask`), cancel keeps the window → `window_close` → `release` (cancel owned sends, close owned responses, `remove_window_local` for secondary windows) → `destroy`.

## Want to change X → touch
| Want | Change |
|---|---|
| Hand more to the target at boot | `Binding` (set in `spawn_window`) → `WindowBootstrap` (model `desktop.rs`, regen bindings) → `bootstrapWindow` in `app/ui/src/lib/windows.ts` |
| Move more state with the tab | `Transfer` / `TabTransfer` (+ `Tab` in `windows.rs`) → restore in the target UI |
| Change the timeout | `TRANSFER_TIMEOUT` |

## Traps
- Never move the snapshot between engines: detach only works inside one engine; a different workspace means a new window via `window_open`, not a transfer.
- The source must not call `response_close` on `window://detached` — that would delete the body the target is about to page.
- A tab's ownership is checked by the label Tauri injects, never by a label in the payload.
- `TabBar.svelte` native drag: `ondragend` with `dropEffect 'none'` outside the window detaches; Escape during the drag clears `dragged` so it does not. Whether WebKit/WebView2 deliver that keydown during a native drag is only provable on the real app — the pointer path handles Escape itself.
- Tests: Rust routing (ownership, expiry, targeted events) runs on `MockRuntime`; UI tests mock `window_detach` / `window_bootstrap` and emit `window://detached` by hand. Hidden boot, focus and closing `main` while others stay need the real app.

## Verify
`cargo test -p sendrook-app --test it windows::`, `pnpm -C app/ui test src/lib/components/tabs/tab-detach.test.ts src/lib/windows.test.ts`, `cargo test -p sendrook-app --features acceptance --test acceptance m2::`.
