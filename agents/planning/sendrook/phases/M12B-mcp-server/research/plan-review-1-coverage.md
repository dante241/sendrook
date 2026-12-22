# Plan review 1 — lens `coverage` (M12B-mcp-server)

Lens: source match (UC61, ROADMAP line 41 + demo, contracts M7B/M12A → M12B and M12B → M12C, discuss D-1…D-12 +
NEEDS-CONFIRM 1–8, MUST items in `scout-mcp-spec.md` §5), UC/AC coverage, and missing tasks (contracts, mask removal,
regression ACs, docs). Evidence was checked against the tree at `31b03e9d` plus the working tree (commands quoted inline).

**Verdict: NEEDS-FIX.** F1 and F2 block. F3–F13 should be fixed before `go`. F14–F18 are minor.

## Blocking

### F1 (P1) — CONTEXT l.65 + AC-17.a/b (l.164–165) · the "no secret in the send result" clauses pass even if the response is never scrubbed
- Server S `/post` returns a fixed constant: `ECHO_POST` at `crates/test-support/src/ai.rs:167` (`{"json":{…},"token":"eyJ…"}`). No S route echoes the request.
- So `s3cret`, `k-header-1` and `k-query-1` can never appear in the response body or headers. "text kết quả không chứa `s3cret`" holds even when `send_json_masked` skips the `Secrets::of(&ran.secrets)` pass.
- The only response masking the suite proves is the JWT, which `mask_text` catches through `PATTERNS`.
- D-7 ("scrubbed with the send's `Secrets` + `mask_text`") and the scout risk ("mask the response with the send's secrets *and* cap the body") are therefore unverified. This is the main thing that stops secret leaks to the AI app.
- Fix:
  - Add a reflecting route to EchoServer (for example `POST /echo` → 200 JSON `{headers, body}` built from the request) and put `crates/test-support/src/ai.rs` in T2 `[file:]` plus Fixture S.
  - Add request `Echo` to W: `POST {{base}}/echo?api_key=k-query-1`, header `X-Api-Key: k-header-1`, auth Bearer `{{token}}`, body `{"t":"{{token}}"}`.
  - New clause AC-17.e: `send_json_masked(Echo)` and `send_request Echo` (Allow) → the serialized result contains none of `s3cret`, `k-header-1`, `k-query-1`, and contains `***`.
  - Owners: T2 (engine) and T8 (tool).

### F2 (P1) — CONTEXT l.59 / AC-11.b (l.139) · spec MUST "outputSchema ⇒ conforming structuredContent" has no clause
- Scout §5 #10 says that if a tool declares `outputSchema`, the server MUST return `structuredContent` that conforms to it.
- AC-11.b only checks `outputSchema.type == "object"`. Nothing checks the real results against their schema, for example:
  - Png: `body` is absent (AC-17.d);
  - the last `list_collections` page has no `nextCursor`;
  - `content_type` may be `None`;
  - `get_request` has `auth`/`params` shapes.
- SDK clients validate `structuredContent` against `outputSchema` and fail the call on a mismatch. A schema that is wrong but well-formed would pass every AC and still break Claude Code and the demo (AC-35).
- Fix: add clause AC-11.e: every non-`isError` `structuredContent` produced in AC-12…AC-17 validates against that tool's `outputSchema` (draft 2020-12).
  - Use `boon`, which is already a workspace dep (`Cargo.toml:45`, used by engine/spec), as a dev-dep of `sendrook-mcp-server`. It is not a new external crate, so D13 holds.
  - Owners: T7/T8. T0 covers it in `app …/m12b/tools.rs`.

## Should fix

### F3 (P2) — AC-21.a (l.181) · modern `tools/call` through the bridge is never exercised
- AC-21.a sends only a modern `tools/list`, and AC-22.b uses legacy `initialize` in fallback mode.
- `Mcp-Name` is required for `tools/call` (D4, AC-03.c). A bridge that sets only `MCP-Protocol-Version`/`Mcp-Method` gets 400/`-32020` on every modern tool call, and every AC still passes. Claude Code speaks 2026-07-28 by default (scout §1.1).
- Fix: AC-21.a adds the line `M(tools/call list_workspaces)` → success, and the server sees `Mcp-Name: list_workspaces`. Owner: T9.

### F4 (P2) — AC-22 (l.70, 187–192) / CONTEXT › CLI (l.308) · bridge-mode wiring of the `sendrook mcp` binary has no automated clause
- AC-22 always runs with `SENDROOK_SECRET_STORE=none`, so the token read fails before any probe.
- These paths therefore never run in the binary:
  - the port read from `user_settings().mcp_server.port`;
  - the key `sendrook/app/mcp_server/token`;
  - `probe_blocking` → `bridge_blocking`;
  - stderr for `app_unreachable {port}` / `token_rejected`.
- The library pieces are covered (AC-21), but the glue the demo depends on is checked only by AC-35 `[manual]`.
- Fix, either:
  - give the CLI's machine store a test seam the binary honours (for example a store chosen by `stores_for_mode`, `crates/cli/src/main.rs:759`) and add AC-22.g: server A on port p with `settings.json` `mcp_server.port = p` → `sendrook mcp` bridges, and a closed port → stderr `app_unreachable` with that p; or
  - add a `[manual]` clause AC-35.c that names this path explicitly, so ship knows it is otherwise unverified.

### F5 (P2) — AC-12 (l.60) / AC-24.a (l.199) / › App (l.309) · the app adapters behind NEEDS-CONFIRM 6 and D-8/D-12 are untested
- AC-12 uses the fake F, so nothing proves `AppWorkspaces::trusted()` = `recent_workspaces` ∩ trusted, which is NEEDS-CONFIRM 6.
- Nothing proves that a workspace open in no window is served via `registry.open(root)` (D-12).
- AC-24 only puts M1 and M2 on the same W. The D-8 branches "else the last focused booted main" and "skip windows that have not booted" have no clause.
- Fix: add AC-24.j (T11, T0 `ipc.rs`):
  - recent [W, U], trusted {W, X (not recent)} → `list_workspaces` over HTTP to the app = [W];
  - `list_collections W` works with no window open on W;
  - a send when no window shows W → the ask goes to the last focused booted main;
  - an unbooted main is never targeted.

### F6 (P2) — AC-24 (l.199–207) · a cancel while the Alert is open does not reach the UI in any clause
- AC-18.d checks only that K's cancel fires (using fake K). AC-24.d covers only the timeout case.
- Two D-8 rules have no app-level clause:
  - a dropped HTTP request or `notifications/cancelled` → the Alert is "closed with no response" (`mcp-server://ask-closed`, AppAsker "cancel → ask-closed");
  - the queue moves on.
- Scout AC 11 also expects "Alert dismissed".
- Fix: add AC-24.k: the client closes TCP while the ask is open on M2 → M2 gets `mcp-server://ask-closed {id}` within 1 s and the next queued ask is emitted. Owner: T11.

### F7 (P2) — AC-16.b (l.158) / NEEDS-CONFIRM 2 · "send uses the live unsaved draft = exactly what the Alert previews" is covered only for `get_request`
- AC-14.c (l.152) covers reads. No clause shows that the ask snippet *and* the wire request both use the unsaved draft.
- If the snippet comes from the draft but the send uses the saved file, the user approves X while Y is sent, and every AC still passes.
- Fix: add AC-16.h: edit `Post JSON` (unsaved) to `GET {{base}}/uuid` → the ask has `unsaved true` and its snippet contains `/uuid`; after Allow the result body contains `"uuid"`. With F1's echo route, assert the path directly instead. Owner: T8.

### F8 (P2) — AC-04 (l.103–111) · spec MUST #7 (legacy version header) is not covered
- D4 says a legacy request with no `_meta` follows legacy rules, "assume `2025-03-26` inside a session".
- MUST #7 says an unsupported `MCP-Protocol-Version` → 400.
- AC-03.d tests 400 only on a modern request.
- Fix: add AC-04.j (T5):
  - session `2025-11-25` + header `MCP-Protocol-Version: 2099-01-01` → 400;
  - the same session with no version header → handled as `2025-03-26` (the `tools/call` result has no `structuredContent`).

### F9 (P2) — AC-07.e (l.123) / AC-23.e · the D-6 "port in use → retry on the next settings change or toggle" is not covered
- The › Crate rule "settings/override unchanged while running → no-op" leaves the `Error` state undefined. An implementation that never retries passes every AC, and the user is stuck until restart.
- Fix: add AC-07.g: after AC-07.e, the test frees the port and calls `apply` with the same settings → `Running`.
  - Optionally add AC-23.e′: a `theme` change after the port is freed → `running`.

### F10 (P2) — PLAN l.62 (old-phase pins) / T14 (l.41) · M12A pin `assistant-footer` childElementCount 0 is missing
- `app/ui/src/dev/fixture.test.ts:1206` (the test "assistant shows the artboard exchange…", l.1164) asserts `one('assistant-footer')?.childElementCount).toBe(0)`.
- The pin turns red once T12 mounts `McpServerCard` and T14 makes the fixture `running` "Claude Desktop".
- T12's verify does not run `src/dev`, so the first red is in T14 or at gate `ui-test`, and the pin list does not name it.
- Fix:
  - Add it to PLAN l.62 and to T14's scope.
  - Extend AC-31.c: the footer holds `mcp-server-card` showing "Connected: Claude Desktop".

### F11 (P2) — › CLI (l.308) / D9 (l.380) / T9 · `sendrook mcp --env <NAME>` has no clause and no observable effect
- In bridge mode the app's tools run, and `get_request`/`send_request` take their own `environment` argument.
- Fallback mode refuses `send_request`. Nothing in the contract says what `--env` changes, yet it ships with the key `cli-mcp-env`.
- Fix, either:
  - drop the flag and the key (YAGNI); or
  - define it (for example the default `environment` when tool args omit it, used in fallback `get_request`) and add AC-22.g.

### F12 (P2) — D5 (l.376) vs D10 (l.381) / AC-26.d (l.215), AC-29 · the `token_unavailable` UI and the error shown in Settings have no clause, and the decisions disagree
- D5 says the switch is **disabled with a reason**. D10 and AC-26.d say "the switch reflects the setting", and AC-26.d tests only `port_in_use`.
- D6 says the error shows "inline in the card **and in Settings**". AC-29 has no status or error clause.
- Fix:
  - Pick one rule for the switch.
  - Add AC-26.d′: `error token_unavailable` → its message, with the switch per that rule.
  - Add AC-29.g: Settings shows the status error inline (testid in › UI).

### F13 (P2) — ROADMAP l.105 (M12B → M12C) / › App (l.309) · the exported "callable in-app without transport" has no handle and no clause
- The contract builds the Toolbox only inside `McpServer::new(tools, …)`. `AppState` exposes `mcp_server: Arc<McpServer>` but no `Arc<dyn Tools>`.
- No clause shows a tool call working in-process while the server is off, which is the default.
- M12C would have to rework `app_state()` to get the same Arc that ROADMAP promises.
- Fix:
  - Add `AppState.mcp_tools: Arc<dyn Tools>` (the Arc given to `McpServer::new`) to › App.
  - Add AC-24.l: with `mcp_server.enabled false`, an in-process `mcp_tools.call("send_request", {W, Post JSON}, CallCx{client:"test",…})` → ask on M2 → Allow → status 200.
  - Owners: T10/T11.

## Minor

- **F14 (P3) — AC-03.g/AC-05.d (l.102, 115): spec details without a clause.**
  - `resultType:"complete"` on modern `tools/call` results (the contract says Dispatcher adds it).
  - `Content-Type: application/json` on every response (D4).
  - Modern `DELETE /mcp` without a session → 405 (scout §5 #16 "GET/DELETE → 405"; AC-03.g covers only GET/OPTIONS).
  - Add these to AC-03.g/AC-05.d.
- **F15 (P3) — D2/D5: two rules have no clause.** The 30 s header-read timeout (slow-loris) and the check order Host → Origin → Bearer (wrong Host with no token → 403, not 401). An optional AC-08.e would cover the order.
- **F16 (P3) — D28 (l.399) and PLAN l.53 are stale.** `ROADMAP.md` (modified, uncommitted) already has the M12A → M12B (l.103) and M12B → M12C (l.105) text with `leaks::mask_text` and `Arc<dyn Tools>`. Mark D28 done and drop the "trước gate 2" action, or commit the ROADMAP change with the plan.
- **F17 (P3) — D7 "environment: id or name": an unknown environment has no code or clause.** Add an AC-16 edge: `environment: "Nope"` → isError `mcp_server.not_found {id: "Nope"}`, and K gets no ask.
- **F18 (P3) — PLAN l.52 Docs is incomplete.**
  - It names the knowledge map but not `CHANGELOG.md` `## [Unreleased]` (the repo's "8sync rule"; ship.md:121).
  - It also omits the README CLI section (README l.20–25 lists `sendrook send/run`). That is where `sendrook mcp` and the Claude Code/Desktop config belong, using `127.0.0.1` per D-12.
  - Add both to the Docs line.

## Coverage that is fine
- UC61 → AC-01…AC-35. Every AC is in some task's `[AC:]` (PLAN l.57 matches the CONTEXT "Task nguồn" column). AC-34/AC-35 sit only on TZ, which is correct for gate and manual ACs. Every task has `[UC: UC61]`.
- ROADMAP l.41: every part has an AC, and the demo is AC-35 `[manual]` (Claude Desktop is a real app and account, a valid `[manual]` reason):
  - HTTP 127.0.0.1:7731 → AC-07;
  - keychain token → AC-10;
  - Origin → AC-08;
  - stdio bridge → AC-21/22;
  - trust → AC-15;
  - masked Alert → AC-16/24/28;
  - card → AC-26;
  - Activity → AC-27;
  - Settings → AC-29.
- M12A → M12B: the footer card (AC-26), the Settings `assistant` card (AC-29), `assistant.ftl` (AC-30), the removal of the two `"phase": "M12B"` masks + exempt area + the AC-29.a pin + README + m4r table (T14, AC-31.a/c; gate `no-m12b-masks`), and the `mask_leaks` → `mask_text` move (T2, AC-32.c; gate `no-mask-leaks-left`). The `M12B` entries in the allowed-phase lists at `fixture.test.ts:392/503` are allowlists and stay green.
- M7B → M12B: `server` module after `trait Tools`, with no new mcp edge and tokio unchanged (AC-33.b, AC-32.a `ac25_e`).
- Regression ACs from D-11: M7B (AC-32.a + `ac13_j` alone), M9B (AC-32.b + `mock-src-unchanged`), M12A (AC-32.c + `regress-m12a-*`), M12R layering/statics (AC-33). The M12A context already pins `X-Api-Key: ***` (`acceptance_m5a/m12a/context.rs:76`), so D17's rerouting of `write_request` is a refactor that those pins guard.
- NEEDS-CONFIRM defaults: 1 → AC-10.e, 2 → AC-14.c/28.a (send side: F7), 3 → AC-24.f/i, 4 → AC-16.f, 5 → AC-29.b, 6 → AC-12 (app side: F5), 7 → AC-17.c/d, 8 → AC-22.c.
- Spec MUST items covered:
  - Origin → AC-08.b;
  - 202 → AC-04.e;
  - 405 → AC-03.g;
  - session id/404 → AC-04.b–d;
  - initialize → AC-04.a;
  - tools capability → AC-03.a;
  - rate limit → `busy` (AC-24.h);
  - cancel/unknown id → AC-18.a;
  - stdio stdout-only → AC-06.a/21.c/22.d;
  - modern discover/-32020/-32022/-32601 → AC-03;
  - `ttlMs`/`cacheScope` → AC-03.b.
- Gaps: MUST #7 legacy (F8), #10 (F2), modern DELETE (F14).
