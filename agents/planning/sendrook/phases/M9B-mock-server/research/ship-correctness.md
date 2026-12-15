# M9B ship review: correctness

Lens: correctness of each AC clause, checked against the code in `61b63245..HEAD`, plus targeted probes. The probes were throwaway tests: a temporary `runner/zz_probe.rs` module, an appended `mock_examples.rs` test, and a vitest store file. All of them have been removed, and the tree is back to HEAD apart from this report.

Counts: **P1 1 · P2 4 · P3 2**

Checked and found correct:
- Route precedence (examples over operations, then literal segments and constraint count, ties to the earlier one), required query/header params, 405 + sorted `Allow` that includes example templates, 404 detail with the missing names (AC-03..05).
- The response selection table and the `Prefer` table, including D36 (a `Prefer` on a linked route example goes to the operation) and AC-07.h `code=400, example="201 Created"` → 404 (AC-06/07).
- Error injection after `Prefer`, never on 404/405/no_response/preflight, with exactly one `draw()` per non-preflight request taken in `serve::answer` before `respond` (AC-08, AC-13.c).
- Latency applied after `respond`; the sleep is cancelled by dropping the connection on stop (AC-13.d).
- Ring of 200, `seq` from 1, query masking (AC-15).
- Reload batching (queued spec, workspace and signal events join one batch). A failed build keeps the old `Arc<MockTable>` and sets `error` (AC-16.c/d). The `spec_save` and `Engine::write` hooks fire after the session is published.
- D37 skip of `extra.openapi.generated` examples.
- Saved-mock port allocation (lowest free from 4010 in the workspace scope, idempotent inside `edit_settings`) (AC-18).
- Last ApiDesign window close → `mock_stop_all`. `Drop for MockState` stops everything. The reload task holds only `Weak` references.
- CLI exit 2 / exit 0 paths, and the JSON line shapes (AC-21..23).
- The UI hides traffic while `info` is null (AC-30.e).

## P1

### P1-1 Mock serves example body files from outside the workspace root (AR-86), readable from any web origin
- **Evidence:** `crates/engine/src/mock/examples.rs:94-102` `fn body` does `root.join(path)` then `fs::metadata` / `fs::read`. It has no canonicalize step and no under-root check, so it follows `..` and symlinks. The existing guard `crate::examples::body_file` (`crates/engine/src/examples.rs:39-51`) is bypassed. The contract quotes AR-86 and says "AR-86 áp cho spec path và body file example".
- **Probe:** Scenario E. Replace the body file of `201 Created` with a symlink to a file outside the workspace.
  - `example_open` → `workspace.path_outside`, which is correct.
  - `mock_start` → `POST /v1/users` → `201 "TOP-SECRET"`, with `warnings=[]`.
  - Because of D7, the reply carries `Access-Control-Allow-Origin: *`, so any page in the user's browser can read the file from `127.0.0.1:4010`.
- **AC:** AC-19 (example source) and the AR-86 rule in the contract's quoted-rules section.
- **Fix:** in `examples::body`, resolve the path through `crate::examples::body_file(root, e)` (make it reachable from `mock`). Map `PathOutside` / `ExampleAssetMissing` to the `unreadable` reason, then take `metadata` / `read` of the returned path. Add a runner test with a symlinked body → `mock.example_skipped {reason: "unreadable"}`.

## P2

### P2-1 `Changed {running: true}` can follow a stop; the UI then shows a stopped mock as running
- **Evidence:**
  - `crates/engine/src/mock/live.rs:102-136` `Engine::mock_update` clones the `Arc<Running>` out of the list. It then calls `save_mock_knobs`, which writes the settings file, and only after that calls `running.info()`. `Running::info()` (`mock.rs:99-122`) hard-codes `running: true`.
  - If `mock_stop` removes the mock, cancels it and sends `Changed{running:false}` during that window, `mock_update` still returns and broadcasts `running: true`.
  - The same check-then-send gap exists in `mock_start`: `mock.rs:172-174` sends `changed` after pushing and releasing the lock. In `reload.rs:181-183`, `is_cancelled()` is checked and then `changed` is called.
- **Probe:** 4 worker threads, saved mock, `mock_update` ‖ `mock_stop` with staggered starts, 300 rounds per run. Over three runs, two cases ended with `mock_list() == []` while the last `Changed` for the id was `running: true` and `mock_update` had returned `running: true`.
- **Impact:** This happens when the knob debounce (300 ms) fires while the user flips the switch off. `stores/mock.ts` `setInfo` applies both the IPC return value and the event, so the bar shows the switch on, the URL and the traffic panel for a mock that is stopped. The next toggle calls `mock_stop` → `false`.
- **AC:** AC-14 (`mock_update` returns the mock's state), AC-15.e / AC-25.b (`Changed` reflects start/stop), AC-28.b (`aria-checked` true only while the mock runs).
- **Fix:** send `Changed{running:true}` only while holding `mocks.running`, and only if `Arc::ptr_eq` still finds the instance in the list. Otherwise return or emit the stopped/saved info.
  - Apply this in `mock_update` (re-check after `save_mock_knobs`), in `mock_start` (send before dropping the lock) and in `reload` (replace the `is_cancelled()` check).
  - `mock_stop` / `stop_all` remove the instance under the same lock before sending `running:false`, so ordering is guaranteed.

### P2-2 Traffic events arrive after `Changed {running:false}`; after a restart the UI shows stale hits as the newest
- **Evidence:**
  - `crates/engine/src/mock.rs:186-203` `mock_stop` awaits only the accept loop. It then sends `Changed(false)`.
  - Connection tasks (`serve.rs` `run`, spawned per connection) can still be inside the poll that ends in `live.record(...)` (`serve.rs:172`), which sends `Traffic`.
  - `app/ui/src/lib/stores/mock.ts:36-44` `addHits` adds hits for a stopped row.
  - `setInfo` (`:56-65`) clears hits only on `running:false`, never on the next `running:true`. `seq` restarts at 1, and `slice(-5)` keeps the highest `seq` values.
- **Probes:**
  - Engine: 6 keep-alive clients hammering, then `mock_stop`, 40 rounds → 2 `Traffic` events after `Changed(false)`.
  - Store: hits 37–39 → `changed(false)` → late hit 40 → `changed(true)` → hits 1, 2 → `traffic` = `[1, 2, 40]`. The stale hit shows as the newest, and stays until the new run passes seq 40.
- **CLI:** the comment at `crates/cli/src/mock.rs:66-70` ("The stop is the last event of the mock: every hit is out") is false. A request answered right at Ctrl-C can get no `hit` line.
- **AC:** AC-26.e (traffic restarts at 1 after a restart), AC-30.b (rows are this run's hits), AC-21 ("mỗi request một dòng").
- **Fix (engine, one place):** add a `closed` flag inside `Live`'s traffic mutex.
  - `record` returns early when the flag is set. It already sends under that lock.
  - `mock_stop` / `stop_all` set the flag under the lock before sending `Changed(false)`.
- **Fix (store, defence in depth):** have `setInfo` drop the mock's hits when a row goes from `info: null` to running.

### P2-3 Query constraints of saved examples never match a request sent by Sendrook when the value has reserved characters
- **Evidence:**
  - `crates/engine/src/mock/serve.rs:123-134` splits the raw query and does not percent-decode, so `+` and `%XX` stay as they are.
  - `examples::mock_example` (`examples.rs:104-123`) stores the decoded model values from `req.params`.
  - `MockTable::route` (`spec/src/mock/table.rs`, the `req.query.contains(c)` check) compares them byte for byte.
  - `sendrook_http::request_url` percent-encodes everything except `A-Za-z0-9-._~` (`crates/http/src/lib.rs:809-816`). A param `name = Ada Lovelace` is therefore sent as `name=Ada%20Lovelace`.
- **Probe:** `MockTable::build(None, [example with query ("name","Ada Lovelace")])` routing a request with `("name","Ada%20Lovelace")` → `NoRoute`.
- **Impact:** an example saved from a request whose literal param holds a space, `,`, `:`, `/`, `@` or similar can never be replayed when the same request is sent from the collection, which breaks D22. It falls through to the spec operation or a 404.
- **AC:** AC-05 / D22 (constraint = literal query value of the parent request, "giá trị bằng nhau"), AC-19.
- **Fix:** decode the query before building `MockRequest`, for example with `url::form_urlencoded::parse(query.as_bytes())`. `url` is already a normal engine dependency. Keep `target` raw for the hit `path`. The spec-operation path matching does not change.

### P2-4 Double-clicking the mock switch on a spec without a mock duplicates the sidebar row and shows a false error
- **Evidence:**
  - `app/ui/src/lib/stores/mock.ts:119-131` `toggleMock` has no in-flight guard.
  - Two calls both see no row and both `await mock_server_create`, which is idempotent in the engine and returns the same `SavedMock`.
  - Both then append the row: `rows.update(all => [...all, added])`.
  - Both call `mock_start`, and the second one fails with `mock.already_running`.
- **Probe:** vitest with IPC stubs, two concurrent `toggleMock('specs/users.yaml')` → `mocks` ids `['users','users']` and `barErrors` = `mock.already_running`. The mock is actually running, but the bar shows the error in place of the source caption, and a toast is raised.
- **Impact:** `MockServerList.svelte` keys `{#each $mocks as row (row.saved.id)}`, so the duplicate keys render a duplicated row (Svelte reports `each_key_duplicate` in dev).
- **AC:** AC-27.b (rows follow `mock_server_list`, one per saved mock), AC-28.c (toggle → create then start once), AC-28.f (`mock-bar-error` only for a failed start).
- **Fix:** keep a per-path `pending` set in the store and ignore `toggleMock` while that path's call is in flight. Also make the append idempotent: `all.some(r => r.saved.id === saved.id) ? all : [...all, added]`.

## P3

### P3-1 A start that is still in flight when the last API Design window closes leaves a mock running unseen
- **Evidence:** `app/src-tauri/src/windows.rs` `release` → `engine.mock_stop_all()` takes the list as it is at that moment. `Engine::mock_start` (`mock.rs:134-176`) is still building the table on the blocking pool or binding the port, and pushes its `Running` afterwards. That mock then keeps serving with no API Design window, which is against D4 ("không server chạy khuất").
- **AC:** AC-25.c.
- **Fix:** add a closed generation or flag to `MockState`. `stop_all` sets it; `mock_start` checks it under the `running` lock before pushing and fails, or stops right away.

### P3-2 `sendrook mock` hangs on Ctrl-C if `mock_stop` fails
- **Evidence:** `crates/cli/src/mock.rs:59-82`. The scoped event thread returns only on this mock's `Changed{running:false}`. `Engine::mock_stop` sends that only after `task.await` succeeds (`mock.rs:197-201`). On a `JoinError` it returns `Err` without the event, so `thread::scope` never joins and the `stopped` / exit-2 path is never reached.
- **AC:** AC-21.c (SIGINT → `stopped`, exit).
- **Fix:** send `Changed(false)` in `mock_stop` whatever the join result. Alternatively, have the CLI signal its thread (for example a `CancellationToken` checked with `recv` plus a timeout) after `mock_stop` returns.
