# Ship review M7A: correctness lens

Scope: `git diff 7c25299..HEAD`. Every clause AC-01.a..AC-28.d was traced to code plus a test in
`crates/*/tests/acceptance_m5a/m7a/`, `app/src-tauri/tests/acceptance_m5a/m7a/`, `app/ui/tests/acceptance/m7a/`
or the unit suites (`sse/tests.rs`, `protocols/*.test.ts`). I also read the runtime paths the brief named:
the session lifecycle (`crates/engine/src/session.rs`, `app/src-tauri/src/windows.rs`), the SSE parser, the
format_version bump, import/export and the schema cache. I did not run anything. The suite is reported green.

Clauses I traced and found satisfied and measured (not repeated below): AC-01.a-h, AC-02.a-e (`save_with`
takes `max(ws.format_version, …, 7)`, so it never downgrades), AC-03.a-h, AC-04.a-i, AC-05.a-d,
AC-06.a-h, AC-07.a-i, AC-08.a-f, AC-09.a-f (but see F7), AC-10.a-h, AC-11.a-i, AC-12.a-i, AC-13.a-g,
AC-14.a-e, AC-15.a-e, AC-16.a-e, AC-17.b-d, AC-18.a-h (but see F12), AC-19.*, AC-20.*, AC-21.*,
AC-22.*, AC-23.*, AC-24.* (AC-24.d is in `message-log.test.ts` and `realtime-editor.test.ts`), and
AC-25..AC-28 as far as code review can reach. AC-28.c: `graphql`/`cm6-graphql` are only `import type` or
dynamic `import()` in `lib/cm/graphql.ts`. AC-14.f: no `tracing`/`log` in the new code.

## P1

### F1 [P1] AC-17.a: the Postman round trip loses `operation_name`, and the test skips that field
- `crates/import/src/export/postman.rs:264-273`: the export drops `operation_name` and only adds a
  `export.field_dropped` warning. `crates/import/src/postman.rs:357-362`: the import always sets
  `operation_name: None`.
- AC-17.a says that exporting `Countries` to Postman and importing it again gives the same `Body::Graphql`.
  The fixture `Countries` has `operation_name: Some("Countries")`, so the re-imported body differs.
  No Decision allows this field to be dropped.
- Why the test misses it: `crates/engine/tests/acceptance_m5a/m7a/export.rs:53-62` destructures with `..`
  and only compares `query` and `variables`.
- Fix: write `"operationName"` inside `body.graphql` on export. Postman ignores unknown keys. Read it back in
  `postman.rs` (filter out empty strings) and drop the `field_dropped` warning. Then add
  `assert_eq!(r.body, <original Countries body>)` to the test. If the field really must be lost, record that in a
  Decision and amend AC-17.a.

## P2

### F2 [P2] The tree's `request_kind` is the saved kind, but the UI treats it as the draft's kind
- `crates/engine/src/lib.rs:684-692` (`item_nodes`) reads `Some(r.kind)` from the saved model, not from the
  draft. `app/ui/src/lib/stores/workspace.ts:259-266` (`setRequestKind`) changes only the window's tree copy
  after `request_edit(Kind)`, which is an unsaved draft edit. `App.svelte:480` (`kindOf`) then uses that tree
  to pick the editor and to route ⌘↵/⌘. (`sendByKind`). `RealtimeEditor` picks WS/SSE the same way.
- Two triggers:
  - Any later `setTree` from the engine (`item_create`, `item_rename`, `item_move`, `item_duplicate`,
    `item_delete`, `item_restore`) brings back the saved kind while the draft keeps the new one.
  - Closing the tab with "Don't save" (`request_discard`, `tabs.ts:236`) drops the draft but keeps the
    retagged tree.
- Effect: the pane shows the wrong editor and badge for the draft. ⌘↵ goes to the wrong path. Example: an
  unsaved WS draft of a saved HTTP request goes to `request_send`, and the engine answers
  `send.kind_unsupported`. The reverse case calls `session_open` on a draft that is now HTTP.
- Related clauses: AC-19.b/c/d and AC-20.c assume the tree kind is the kind being edited.
- Fix (either one):
  - Let `tree_of` overlay the draft kind (`s.drafts`) when it builds the request nodes.
  - Or let the UI pick the editor from the draft (`request_get`/`request_edit` answer) and re-tag the tree after
    a discard.

### F3 [P2] `graphql_schema` fails when the variables do not parse as JSON, even though introspection never uses them
- `crates/engine/src/graphql.rs:155` builds the cache key with `preview_url`. That function runs the full
  `resolve`, which encodes the request's own `Body::Graphql` (`send.rs:1529`,
  `graphql_text(..)?` → `graphql.variables_invalid`).
- Triggers:
  - Variables that are briefly invalid while being typed (`{"continent": }`).
  - Variables with an unquoted dynamic or prompt token (`{"first": {{$randomInt}}}`). Such a token stays
    literal in preview mode, because `dynamic` is `None`.
- In both cases Load Schema/Refetch (AC-22.b) fails with `graphql.variables_invalid`, although the
  introspection body replaces the variables.
- The same `?` breaks two more paths: `export_snippet_unresolved` (literal resolve, AC-17.b) and
  `request_auto_headers` for a `kind: http` + `Body::Graphql` request.
- Fix (either one):
  - In `resolve`, when it is previewing (`dynamic.is_none()` or `literal`), fall back to the exporter rule
    (`har::graphql_json`: keep the text as a string when it is not JSON).
  - Or derive the key in `graphql_schema` from a resolve that already has `SendScope.body`'s introspection
    body in place.

### F4 [P2] A WS/SSE handshake in progress cannot be cancelled from the window
- `app/src-tauri/src/windows.rs:464-493` (`AppState::open_session`) creates `cancel` and awaits
  `engine.open_session(..)` for the whole handshake. Only after that does it insert the `SessionSlot` (`:493`).
- While the handshake runs, the UI shows `Connecting` with a `Disconnect` button. Both `session_close` (the
  button) and ⌘. (`disconnectSession`) go through `AppState::session` and get `session.not_open`.
- The default `timeout_ms` is 0, which means no limit (`settings.rs:91`). So a host that accepts TCP but never
  answers the 101 or the SSE head, or that blackholes the SYN, leaves the tab stuck. A second Connect gets
  `session.busy`, because the engine still holds the claim. Only closing the tab (`forget_session`) frees it.
- HTTP sends do not have this problem: their token sits in `Tab.sending` before the await, so
  `request_cancel` can reach it.
- Fix: register the token (for example a pending `SessionSlot` keyed by `(label, tab)` holding only `cancel`)
  before awaiting. Have `session_close`, while the handshake is still pending, cancel that token instead of
  answering `not_open`.

### F5 [P2] The UI session log grows without a bound and is copied on every message
- `app/ui/src/lib/stores/session.ts:52`: `rows: [...s.rows, m]` on every `message` event. Nothing trims it.
- The engine ring keeps 5,000 messages / 32 MiB (D13). The view keeps every row for the life of the tab, and each
  event copies the whole array (O(n²) over a session).
- A ticker SSE stream or a chatty WS (for example 50 msg/s for an hour, 180k rows) grows the webview's memory
  without limit, and each event copies 180k rows. Rows the engine has already dropped answer
  `session.message_not_found` when selected.
- AC-24.c only measures the DOM row count (≤ 60), not the store.
- Fix: cap `rows` at `LOG_MAX_MESSAGES` (drop from the front, like the engine ring) and append without copying
  the whole array. For example, keep a mutable array plus a version counter.

### F6 [P2] Logs of closed sessions are not dropped on window close or workspace switch (D39, plan-review)
- `windows.rs:448-460` (`forget_sessions`) only goes through `windows.sessions`, which holds live slots.
  `forward_session` removes a slot as soon as its `Closed` is forwarded.
- `release` (`:809-825`) and `bind` therefore never call `engine.forget_session(tab)` for tabs whose session
  already closed. Their logs (up to 32 MiB per tab) stay in the engine's `Registry`.
- This matters when the engine is shared with another window on the same workspace. `labels_of` /
  `Arc::ptr_eq` show that engines are shared. The logs then outlive the window that owned them.
- D39 and the plan-review line say `forget_session(tab)` runs on tab close, window close **and** workspace
  switch. Only `close_tab` does it for closed sessions.
- Fix: in `release`, call `binding.engine.forget_session(tab)` for every owned tab, next to
  `close_response(tab)` at `:825`. In `bind`, do the same for the tabs the window owned on the old engine.

## P3

### F7 [P3] SSE: an empty `data:` field is not dispatched, which differs from WHATWG
- `crates/http/src/sse.rs:106-110` (`dispatch`) pops the trailing LF before the emptiness check.
- In WHATWG §9.2.6, step 2 ("data buffer is the empty string") comes before step 3 (remove the trailing LF).
  So `data:\n\n` should dispatch a `message` event with data `""`. This parser drops it.
- `sse/tests.rs:93` and AC-09.e pin the current behaviour ("data rỗng"), while AC-09 also says "đúng WHATWG".
  The clause contradicts itself.
- Fix: check `self.data.is_empty()` before `pop()`, and reword AC-09.e as "no `data` field → no event".
  Otherwise record the deviation as a Decision.

### F8 [P3] SSE: an empty `id:` does not clear the `Last-Event-ID` sent on reconnect
- `session.rs:631` copies `parser.last_event_id()` into `Run.last_event_id` only when it is `Some`.
- `id:` with an empty value sets the parser to `None`, as WHATWG requires. The session then keeps the old id, so
  `connect` (`:769-775`) still sends it on reconnect. WHATWG says to omit the header when the last event ID
  string is empty.
- Fix: assign `parser.last_event_id().map(str::to_owned)` whenever the chunk produced an `id` field. One way is
  to expose whether the id was reset.

### F9 [P3] `SessionHandle::close` accepts close codes that D39 rejects
- `session.rs:231-240` refuses only 1005/1006/1015.
- D39 defines `session.close_code_invalid` for any code other than 1000 and 3000-4999. Codes such as 999,
  2000 or 5000 reach `CloseCode::from(code)` and go out on the wire.
- No user path is affected: IPC `session_close` always passes `None`.
- Fix: `if let Some(code) = code.filter(|c| *c != 1000 && !(3000..=4999).contains(c))`.

### F10 [P3] Skipped WS/SSE run items are reported as `outcome: Passed`
- `crates/engine/src/run.rs:583-600` (`skipped_item`) marks a request that was never sent as `Passed`.
- `RunResults.svelte:328-330` then draws a green check for it. The JUnit report (`report.rs:162-169`) writes it
  as a `<testsuite skipped="0">`.
- `RunTotals.skipped` is right (AC-15.a), but each row says the opposite.
- Fix: either leave skipped items out of `iteration.items` and keep only the warning, or have the UI and JUnit
  read the `run.kind_skipped` warning and show the row as skipped.

### F11 [P3] Connect right after Disconnect can fail with `session.busy`
- `session.rs:543-557`: after a client close, `pump` waits up to 1 s for the server's close reply. The tab is
  released (`drive` → `release`) only after that.
- `stores/session.ts:93-96` flips the view to `closed` as soon as `session_close` returns. A Connect clicked in
  that window hits `Registry::claim` (`:156`) and gets `session.busy`.
- Fix: in the UI, wait for the `closed` event before enabling Connect. Or in the engine, let `claim` take over
  a tab whose session has a pending client close.

### F12 [P3] AC-18.e "đóng cửa sổ" has no test
- `app/src-tauri/tests/acceptance_m5a/m7a/session.rs:113-144` covers `response_close` and the workspace
  switch, but nothing closes the window (`release`).
- Add a case that closes the window and asserts `closed {by: cancelled}` and `fx.wss.wait_ended(1)`.

### F13 [P3] Messages logged after a tab's registry entry is gone carry `seq: 0`
- `session.rs:432-435`: `drive` calls `release` and then `note(MessageKind::Close)`.
- If the tab never logged anything (an SSE refusal such as `/sse/html`), or if `forget_session` already removed
  it, `Registry::log` returns `(0, now)`. The emitted `Message {dir: info, kind: close, seq: 0}` then breaks the
  rule that `seq` rises (AC-11.a) and answers `session.message_not_found`/`not_open` when selected.
- Fix: log the close row before `release`, or skip the info row when `log` reports no tab.

FINDINGS: P1=1 P2=5 P3=7
