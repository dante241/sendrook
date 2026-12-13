# Ship test: M7A-graphql-realtime (ShipTestM7A, 2026-12-14)

Tree: HEAD `7aa3cd31`. The only uncommitted files are `AGENTS.md` and `.omp/rules/rust-tests.md`, both outside the phase. No mutation was left in the tree: after every run `git checkout -- <file>` was done and `git diff --quiet -- <file>` came back clean, and the final `git status` is the same as at the start.

## 1. Acceptance suites, run once on a clean tree

Env: `CARGO_TARGET_DIR="$PWD/target" CARGO_BUILD_BUILD_DIR="$PWD/target/build-dir"`

| Suite | Command | Result |
|---|---|---|
| engine | `cargo test -p sendrook-engine --features acceptance --test acceptance_m5a m7a::` | 106 passed, 0 failed |
| cli | `cargo test -p sendrook-cli --features acceptance --test acceptance_m5a m7a::` | 2 passed, 0 failed |
| import | `cargo test -p sendrook-import --features acceptance --test acceptance_m5a m7a::` | 7 passed, 0 failed |
| app | `cargo test -p sendrook-app --features acceptance --test acceptance_m5a m7a::` | 16 passed, 0 failed |
| UI | `pnpm -C app/ui exec vitest run --config vitest.acceptance.config.ts tests/acceptance/m7a` | 5 files, 54 passed, 0 failed |

## 2. Mutation table

How each row was run: check the file is clean, change exactly one line (string replace that matches only once), run only the AC's scoped test, restore the file and confirm the diff is clean. Every FAIL below is an assertion failure (`test … FAILED`). None of them is a compile error.

Short forms used in the table:
- `E <filter>` = `cargo test -p sendrook-engine --features acceptance --test acceptance_m5a <filter>`
- `I`, `A` = the same command with `-p sendrook-import` and `-p sendrook-app`
- `V <name>` = `pnpm -C app/ui exec vitest run --config vitest.acceptance.config.ts tests/acceptance/m7a -t <name>`

| AC | Test command | Pass/fail (clean tree) | Mutation (file:line, what was broken) | Result |
|---|---|---|---|---|
| AC-01 | `E m7a::model::ac01_a` | pass | `crates/model/src/protocol.rs:21` `is_http` returns `matches!(self, Self::Sse)` | FAIL ✓ |
| AC-03 | `E m7a::workspace::ac03_b` | pass | `crates/model/src/edit.rs:88` dropped `self.method = "POST"` in the change to `graphql` | FAIL ✓ |
| AC-04 | `E m7a::graphql_send::ac04_a` | pass | `crates/engine/src/send.rs:1627` filter changed from `!n.is_empty()` to `n.is_empty()`, so `operationName` is dropped from the wire body | FAIL ✓ |
| AC-05 | `E m7a::graphql_send::ac05_d` | pass | `crates/engine/src/leaks.rs:251` label of `GraphqlVariables` changed to `"graphql.query"` | FAIL ✓ |
| AC-07 | `E m7a::ws_upgrade::ac07_b` | pass | `crates/http/src/lib.rs:913` `Sec-WebSocket-Version` changed from `13` to `12` | FAIL ✓ |
| AC-09 | `E m7a::sse_stream::ac09_d` | pass | `crates/http/src/sse.rs:93` dropped the NUL guard on `id` | FAIL ✓ |
| AC-10 | `E m7a::session_ws::ac10_c` | pass | `crates/engine/src/session.rs:778` inverted `has_post_scripts() \|\| assertions`, so `session.post_skipped` is not raised | FAIL ✓ |
| AC-12 | `E m7a::session_sse::ac12_c` | pass | `crates/engine/src/session.rs:769` `Last-Event-ID` is never added on reconnect (`.filter(\|_\| false)`) | FAIL ✓ |
| AC-13 | `E m7a::session_ws::ac13_a` | pass | `crates/engine/src/session.rs:42` `LOG_MAX_MESSAGES` changed from 5_000 to 5_001 | FAIL ✓ |
| AC-14 | `E m7a::session_history::ac14_c` | pass | `crates/engine/src/session/history.rs:54` `mask_json` is skipped for JSON text (`!binary` changed to `binary`) | **still PASS ✗** (also PASS on the whole `E m7a::`, on `E session`, and on `cargo test -p sendrook-engine --test runner session_history::`) |
| AC-16 | `I m7a::import::ac16_d` | pass | `crates/import/src/insomnia.rs:154` `"websocket_request"` arm renamed so it never matches | FAIL ✓ |
| AC-17 | `E m7a::export::ac17_d` | pass | `crates/import/src/export/har.rs:477` `kind_skipped` returns `None` for `Websocket` | FAIL ✓ |
| AC-18 | `A m7a::session::ac18_d` | pass | `app/src-tauri/src/windows.rs:1378` the open-session guard in `window_detach` is turned off (`if false && …`) | FAIL ✓ |
| AC-22 | `V ac22_e` | pass | `app/ui/src/lib/components/protocols/GraphqlDocs.svelte:101` the search query is no longer lowercased | FAIL ✓ |
| AC-24 | `V ac24_b` | pass | `app/ui/src/lib/components/protocols/MessageLog.svelte:55` the filter query is no longer lowercased | FAIL ✓ |

Result: 15 mutations, 14 killed, 1 survived (AC-14).

## 3. Findings

### P1-1: AC-14 `message JSON qua mask_json` is not measured by any test
- Location: `crates/engine/src/session/history.rs:54`. The test is `crates/engine/tests/acceptance_m5a/m7a/session_history.rs:109-126` (`ac14_c`).
- Rule: AC-14 THEN clause "message JSON qua `mask_json`" (AR-83, AR-85).
- Evidence: with `mask_json` turned off for the session JSONL, every m7a engine acceptance test still passes (106/106), and so do the runner `session_history::` tests (5/5). `ac14_c` only sends `{"token":"tok-7f3a"}`. In that message the value is a workspace secret, so the generic history secret-value masking writes `***` whether or not `mask_json` runs. Key-based masking of a JSON message whose sensitive field is not a secret is never checked, for example `{"password":"hunter2"}` with `password` taken from `sensitive::QUERY`. If that call were removed, plain-text passwords and tokens typed into WS messages would land in history and nothing would fail.
- Fix: in `ac14_c`, or in a new `ac14_c_sensitive_json_keys_masked`, also send `{"password":"hunter2","note":"ok"}` (not a secret variable). Assert that the JSONL line has `"password":"***"`, has `"note":"ok"`, and does not contain `hunter2`. Check that the new assertion fails with the mutation above.

No P2 or P3 came out of the tester scope.

## 4. `[manual]` clauses

None of these can be checked in a browser-rendered UI. Each needs a native menu, a real network or proxy, a machine sleep, or a release build. The fixture GUI and the existing captures (`evidence/fidelity/app/{graphql,realtime}-{light,dark}.png`, `evidence/responsive/{graphql,realtime}{,-vi}-*.png`) cover layout only, so they are not evidence for any of these clauses.

| Clause | Status |
|---|---|
| AC-14.f (no session data in logs, reviewer checks the diff) | **Checked here, passes.** No workspace `Cargo.toml` declares `tracing`, `log`, `env_logger` or `tracing-subscriber`. Nothing installs a logger (`tauri_plugin_log`, `set_logger`, `set_global_default`, `tracing_subscriber`: 0 hits). There is no `println!`, `eprintln!` or `dbg!` in `crates/engine/src/session*` or `crates/http/src`. The only `eprintln!` lines in the app are `appearance.rs` and `startup.rs`, and neither prints headers or messages. `store/session.ts` and `components/protocols/*.svelte` have no `console.*`. `log` and `tracing` do appear in the tree, but only through `hyper`, `h2` and `cookie_store`, and with no subscriber installed they write nothing. |

Checklist (clause · action · expected):
- [ ] AC-07.j · On the release build, behind a real corporate HTTP proxy or system PAC, open `wss://` and SSE requests to public endpoints (e.g. `wss://echo.websocket.org`, a public SSE feed), then repeat for `ws://` · Each one goes out through `CONNECT` at the proxy (check the proxy log), the handshake is 101 or 200, messages flow, and TLS ALPN is `http/1.1`.
- [ ] AC-11.j / AC-23 (sleep/wake, Wi-Fi) · Open a WS session with `Reconnect automatically` on and one with it off, plus an SSE session. Put the Mac to sleep for at least 1 minute, wake it, then switch Wi-Fi networks during a session · The session with reconnect off ends `Closed` (abnormal close, pill `Closed`, button Connect). The session with reconnect on shows `Connecting`, then a backoff of 1→2→4 s, then `Live` again. SSE reconnects with `Last-Event-ID`. No session hangs on a `Live` that is no longer live.
- [ ] AC-20.f · In the native macOS window, right-click the sidebar `+` / a folder, then right-click a request row · The submenu shows `New Request ▸ HTTP ⌘N · GraphQL · WebSocket · Server-Sent Events`, and `Request Kind ▸` lists 4 kinds with a check on the current one. Picking one creates or changes the request, in en and vi.
- [ ] AC-21.i · On the release build, introspect the GitHub GraphQL schema (several MB) and type a query with completion open · No perceptible lag per keystroke (under about 50 ms). Completion and lint follow the schema, and the UI does not freeze while the schema loads.

FINDINGS: P1=1 P2=0 P3=0
