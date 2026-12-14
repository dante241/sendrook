# M7B ship review: security

Scope: `git diff 63715fb3..HEAD` (uncommitted `app/src-tauri/src/windows.rs` ignored). Read-only review: nothing was built or run. Every finding below comes from reading the code. Lines are at HEAD.

## Checked and found sound (no finding)

- **Trust gate (AR-82, D30, AC-12.d/e, AC-17.f).** `Engine::command_gate` (`crates/engine/src/trust.rs:127`) runs in `mcp_start` (`crates/engine/src/mcp.rs` ~360) before any prepare or spawn, on both the GUI and CLI paths. `spawn` runs only when the transport was already stdio at gate time, so editing the request between the gate and the prepare cannot start a process without the gate. `census_of` counts `commands`. In the UI, `denyCancels` means Deny never records a decision.
- **Clean environment (D38/D52, AC-12.b).** `crates/engine/src/mcp/process.rs:51-72` calls `env_clear()`, then keeps `PATH` plus `KEPT` (the Unix and Windows lists match AC-12), then adds the request rows. It passes `process_group(0)`, uses no shell, takes `SPAWN` lock against fd leaks, and sets `kill_on_drop`.
- **`cwd` stays inside the root (AR-86, AC-12.g).** `mcp_spawn` runs `checked(canonical_root)` unless the user setting allows outside paths. An absolute `cwd` replaces the join and is then refused.
- **Stop sequence timing (≤ 1 s, AC-12.j).** Close stdin (≤ 300 ms), then 300 ms, then `killpg(SIGTERM)`, then 300 ms, then `killpg(SIGKILL)` and reap. Worst case is about 0.9 s for the leader. The group gap is P2-4.
- **gRPC 16 MiB (D37, AC-09.d).** `DynamicCodec::decode` (`crates/grpc/src/codec.rs`) rejects a frame from its length prefix before buffering it. Reflection goes through tonic `ProstCodec`, which has a 4 MiB decode cap by default.
- **gRPC metadata and MCP HTTP headers in history and console (AC-11.a, AC-16.e).** These go through `console_redact::redact_exchange`, which masks by sensitive name plus known values. The stdio `sent.url = stdio:<command>` is scrubbed like a URL. The new code writes no `tracing` logs (AR-72).
- **Header injection.** `Mcp-Session-Id` / `Mcp-Name` values go through `sendrook_http::validate`, which rejects CR, LF and NUL (`crates/http/src/lib.rs:757`).
- **IPC owner checks.** `mcp_list`/`mcp_call` call `check_tab` + `check_owner`. `session_end` goes through `AppState::session(label, tab)`. The engine is per-window binding. The tab owner is recorded in `open_session` after the handshake. `grpc_services`/`grpc_skeleton` take a request id, the same as `request_edit`. All 5 new commands are in `capabilities/default.json` (AR-84).
- **TLS verify stays on for `grpcs`.** `h2_connect`'s `origin()` drops userinfo from errors.

## Findings

### P1

**P1-1: secrets interpolated by `mcp_call` reach history unmasked** (AR-83, D41, AC-16.d)
- Where: `crates/engine/src/mcp.rs:274`, `:195`; `crates/engine/src/session/history.rs:52-56`.
- Evidence:
  - The history `Entry` is built once, at `Ready` (`Starting::ready`). It takes `Seen::of(&rec)`, so its mask set holds only the secret values inserted while the request was prepared at connect.
  - `Engine::mcp_call` interpolates the arguments sent over IPC with a fresh `secret_fills(.., true)`. Values inserted there are never added to `rec`/`Seen`.
  - The `tools/call` line holds the plain value. `Session::forward` → `record.push` → `Entry::push` applies only `mask_json`, which works by key name. `Recorded::entry` then scrubs only `seen.secrets`.
  - The GUI hits this on its main path. `McpEditor.run()` calls `mcp_call` with the form arguments first and saves the call (`editMcp`) only afterwards. So typing `{{apiKey}}` into any form field after Connect writes `k-9f2c` in plain text into history.sqlite.
  - AC-16.d passes only because the fixture's saved call already references `{{apiKey}}` at connect.
- Fix:
  - Make `mcp_arguments` return the secret values it inserted. `interpolate` already reports them, as `resolve` does with `secrets`.
  - Add them to the session's history mask, for example a `Record::learn(values)` that extends `Entry.seen.secrets` (via a `Seen::add_values`) before the line is pushed.
  - Add an engine test: connect `Local tools` with no saved call, `mcp_call` with `{"pattern":"{{apiKey}}"}`, close, and assert that the history body has no `k-9f2c`.

### P2

**P2-1: history `request` template masks typed credentials for HTTP/WS/GraphQL but not for gRPC/MCP** (AR-83, the AC-11.a auto-decision "one masking rule for every kind", D41)
- Where: `crates/engine/src/history_mask.rs:20-77` (file not touched by the patch).
- Evidence:
  - `mask_template` runs `mask_json` over a raw body, GraphQL variables and `realtime.messages`. It does not touch `request.grpc.message`, `request.mcp.call.arguments` or the `request.mcp.transport` stdio `env` rows.
  - So a typed `{"password":"hunter2"}` in a gRPC message or in MCP arguments, or a typed env row `API_KEY=sk-…`, is stored verbatim in history's `request`. The same value in an HTTP body or a WS message is stored as `***`.
- Fix: in `mask_template`:
  - run `mask_json(.., true)` on `grpc.message` and on `mcp.call.arguments`;
  - mask stdio `env` row values whose key `is_secret_param` (any case), as is done for form rows;
  - add the `masked_fields` locations.

**P2-2: template values can inject argv words** (AC-12.a "split by POSIX words, no shell", D32)
- Where: `crates/engine/src/mcp.rs:475` (with `crates/template/src/lib.rs` walking `McpCommand` as one string).
- Evidence:
  - The command line is interpolated as a whole (`TemplateField::McpCommand`), and only the result goes to `split_command`.
  - A variable value with spaces or quotes therefore becomes several argv words, or breaks quoting. The value can come from an env file, `.env`, a secret or a chained response.
  - Examples:
    - `node srv.js --root {{dir}}` with `dir = "/x --inspect=0.0.0.0:9229"` adds a flag.
    - `dir = "/Users/me/My Projects"` silently splits a path.
    - A secret containing `'` gives an "unterminated quote" error.
- Fix:
  - Split the template command first.
  - Then interpolate each word on its own, so one word gives exactly one argv element.
  - Keep `stdio:<command>` for display only.

**P2-3: errors built from interpolated values reach the UI and CLI unmasked** (AR-83, D41; precedent `Prepared::hide`)
- Where:
  - `crates/mcp/src/stdio.rs:93-96`: `SpawnFailed { program: line }` holds the *whole* interpolated command line;
  - `crates/engine/src/mcp.rs:475,501`: no `hide`;
  - `crates/grpc/src/json.rs:12`: `message: e.to_string()`;
  - `crates/engine/src/grpc.rs:425`.
- Evidence:
  - The console scrubs `Finish::Failed`, but the `EngineError` returned to `session_open` (`error_info`) and printed by `sendrook send` is not scrubbed.
  - A secret holding a quote (P2-2) yields `mcp.spawn_failed {program: "node … --password p@ss'word"}` in the UI error notice and on stderr.
  - `{"times": "{{apiKey}}"}` gives a serde error of the form `invalid type: string "k-9f2c" …` in `grpc.message_invalid.message`. [INFERENCE: wording of the serde/prost-reflect error; not run]
  - HTTP already rewrites such errors to the as-written template through `Prepared::hide`.
- Fix:
  - Build `SpawnFailed.program` from the template `argv[0]` (after P2-2), never from the full line.
  - Scrub every error returned after `prepare` with `p.rec.secrets()`, for example a `Prepared::scrub(EngineError)` used by `mcp_start`/`mcp_spawn` and `grpc_connected`. Alternatively, drop the serde text from `MessageInvalid` (line and column are enough).

**P2-4: the process group is not signalled when its leader exits first** (D52 "process group … SIGTERM → SIGKILL ≤ 1 s", AC-12.j)
- Where: `crates/engine/src/mcp/process.rs:91-95`; also the `pump` → `exit_of` path in `crates/engine/src/mcp.rs`.
- Evidence:
  - `stop` returns as soon as the leader is reaped. On the exit-of-server path it has already been reaped by `child.wait()`, so `exited_within` is immediately true.
  - `killpg` is therefore never sent. Children of a wrapper (`npx -y …` → node, or a server that launches a browser or worker) outlive the session. `kill_on_drop` only kills the leader.
  - The process group exists precisely so the whole tree can be stopped.
- Fix: when the leader has exited, still `killpg(pgid, SIGTERM)`, wait `STEP`, then `killpg(SIGKILL)`. ESRCH means the group is empty. Keep the pgid from spawn time rather than re-reading `child.id()`, which is `None` after reap.

**P2-5: transitive `.proto` imports can leave the root** (AR-86, D36, AC-06.b)
- Where: `crates/engine/src/grpc.rs:285` (only `files` and `import_paths` are checked); `crates/grpc/src/proto.rs:38-50`.
- Evidence:
  - protox 0.10 `IncludeFileResolver::open_file` does `include.join(name)` with no `..` or absolute-path check.
  - In a checked file, `import "../../../../etc/x.proto";` or `import "/abs/x.proto";` is opened outside the root.
  - So is an in-root symlink (`common/meta.proto` → `~/…`).
  - The content is parsed into the pool that `grpc_services` shows, and parse errors echo it in `grpc.proto_invalid.message`. This needs no trust; it happens on `grpc_services`.
- Fix:
  - Pass protox a custom `FileResolver` wrapping the includes.
  - It rejects names with `..`/root components and canonicalizes each opened path.
  - It returns `workspace.path_outside` unless `allow_outside_workspace`.

**P2-6: MCP messages have no size limit and the full result is pushed over IPC** (AR-44 "never push 50 MB over IPC"; the WS/SSE/gRPC 16 MiB precedent, D37)
- Where:
  - `crates/mcp/src/stdio.rs:30-31,48`: `lines().next_line()` buffers an unbounded stdout or stderr line before `cut`;
  - `crates/mcp/src/http.rs:155`: a JSON answer is accumulated without bound;
  - `crates/mcp/src/http.rs:159,166`: `SseEvent::TooLarge` is ignored, so the waiting request hangs until its timeout (see P2-8);
  - `crates/mcp/src/client.rs:312`: `result_json` is pretty-printed in full and returned through `mcp_call`.
- Evidence: a remote HTTP server (no trust needed) can stream an endless `application/json` body, or answer with a result of hundreds of MB. That memory is held in the engine and then sent whole to the webview.
- Fix:
  - Add `MAX_MESSAGE_BYTES = 16 MiB` to the MCP transports: bounded line reader for stdout/stderr, cap on the body buffer, map `TooLarge` to an error for the pending ids.
  - Return `mcp.message_too_large {bytes, max}`.
  - Cap `result_json` sent over IPC at the 2 MiB preview, with the full text available via `session_message`.

**P2-7: `LIST_CAP` bounds entries, not pages** (D51, AC-14.k)
- Where: `crates/mcp/src/client.rs:266-276`.
- Evidence:
  - A server that keeps answering `{"tools":[],"nextCursor":"x"}`, or repeats the same cursor, never reaches 1 000 entries.
  - `list` then loops forever: one request per page, each logged. It cannot be cancelled (`CancellationToken::new()`, D55 has no cancel command).
  - AC-14.k only covers endless pages that carry items.
- Fix: stop on a page cap as well (for example `pages >= LIST_CAP` or a repeated cursor) with the same `mcp.list_truncated` warning. Add a fixture case for `--endless-pages` with empty pages.

**P2-8: default MCP request timeout is 24 h, not 60 s** (D40 "timeout 60 s default"; discuss.md D40 "`timeout_ms` or 60 s → `mcp.timeout`")
- Where: `crates/engine/src/mcp.rs:43,384`.
- Evidence: `settings.timeout_ms == 0` is the default (AR-43) and maps to `NO_TIMEOUT = 24 h`. A silent or hostile server therefore holds `sendrook send` (CLI/CI), `mcp_list` and the handshake for a day.
- Fix: `const DEFAULT_TIMEOUT: Duration = Duration::from_secs(60)`, used when `timeout_ms == 0`.

### P3

**P3-1: gRPC trailers in the history status line are not masked by header name** (AR-83, one rule as for response headers)
- Where: `crates/engine/src/grpc/run.rs:44-53,402`.
- Evidence: `push_line(status_line(..))` writes `trailers` raw. They get no `mask_json` and no `sensitive::HEADERS` masking, and only known secret values are scrubbed later. A `set-cookie`/`authorization`/`x-api-key` trailer is stored in plain text, while the same response header is `***`.
- Fix: mask trailer values whose name is in `sensitive::HEADERS` before `status_line` (reuse `console_redact::headers`).

**P3-2: login-shell PATH lookup is defeated by rc files that leave background children** (D52/D75)
- Where: `app/src-tauri/src/shell_path.rs:31-47`.
- Evidence:
  - `read_to_end` waits for EOF. A daemon started from `.zshrc` (tmux/agent autostart, `cmd &`) inherits stdout and keeps it open.
  - After 3 s, `child.kill()` kills only the shell, so the lookup always falls back to the process PATH (`npx` not found from Finder, AC-12.k).
  - The reader thread also leaks.
- Fix:
  - Run the shell with `process_group(0)` and `killpg` on timeout.
  - Print a sentinel (`printf '\n__SR__%s\n' "$PATH"`) and stop reading once the sentinel line has arrived, instead of waiting for EOF.

FINDINGS: P1=1 P2=8 P3=2
