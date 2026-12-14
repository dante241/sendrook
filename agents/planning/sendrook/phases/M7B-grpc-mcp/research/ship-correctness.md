# M7B ship review: correctness

Scope: `git diff 63715fb3..HEAD`, checked against `M7B-CONTEXT.md` (AC-01..AC-25 clauses, Hop dong chung, D27-D75). This was a static review: I read the code and sampled the tests. I ran no builds or tests. I ignored the uncommitted `app/src-tauri/src/windows.rs` (emit-lock fix in progress).

Severity: **P1** fix before ship · **P2** a contract clause or decision is broken on a reachable path · **P3** edge case or robustness.

## Findings

### P1

**P1-1: secrets in a live `mcp_call` can reach history unmasked** (AC-16.d, AR-83/AR-85, D41)
- Where: `crates/engine/src/mcp.rs:250-299`, with `crates/engine/src/mcp.rs:165-196` and `crates/engine/src/session/history.rs:52-56`.
- Broken:
  - `mcp_call` interpolates the call's `arguments` using `secret_fills(id, ctx, files, true)`, so every secret is available to it.
  - The session's history `Entry` masks only the secrets that `Seen::of(&rec)` captured at open. The open-time prepare uses `secret_fills(.., false)`, so those are only the secrets the saved request used.
  - So a call made from the form with `{"topic":"{{token}}"}` (templates in arguments are supported, AC-14.g) leaves `token` in clear in the `↑ tools/call` JSONL line written to history. This happens whenever `token` is not also used by the saved request (URL, headers, auth, env, saved call).
  - No test catches it. In the `rpc-api` fixture, `apiKey` is also the collection's Bearer auth, so it is always "seen".
- Fix (either one):
  - Share the session's `Secrets` between the record and the calls (for example an `Arc<Mutex<Secrets>>` on `Live` or `Record`), and add each `mcp_call`'s fill values to it before the line is logged.
  - Or mask with every secret value of the active scopes (`secret_fills(.., true)`) when the entry is created.
- Test to add: a call whose arguments reference a secret not used by the request, then assert that the history body lacks the value.

### P2

**P2-1: MCP Streamable HTTP waits for each POST's response head before sending anything else, so cancel and `mcp.timeout` don't apply** (AC-15.f/g, D40)
- Where: `crates/mcp/src/http.rs:93` (`send` awaits `send_streaming` up to the head), `crates/mcp/src/client.rs:399` (`request_once` awaits that send before its `timeout`/`cancel` `select!` at 403-426), and the serial `write_loop` at `client.rs:567-586`.
- Broken:
  - For a JSON (non-SSE) answer, the head arrives only when the result is ready.
  - Cancelling that `mcp_call` sends `notifications/cancelled` only after the slow result has come back, so the call does not return `http.cancelled` within 1 s.
  - The MCP timeout never starts. A `timeout_ms` instead surfaces as the transport's `http.timeout`, not `mcp.timeout {method}`.
  - Every other message waits behind it: the UI's 3 parallel `mcp_list` calls, and ping answers.
  - Tests miss it because the fixture's `slow` answers over SSE (`fixture.rs:4-5`), and the cancel/timeout tests only use stdio (`runner/mcp_calls.rs:479-525`).
- Fix:
  - In `HttpTransport::send`, spawn the POST plus its answer handling, and return once the request is queued. Keep `initialize` synchronous so the session id is set before the next message.
  - Or in `request_once`, race the send itself against `cancel` and `timeout`.

**P2-2: an in-flight HTTP `mcp_call`/`mcp_list` hangs after Disconnect / Restart / tab close** (AC-15.f, AC-19.f, AC-21.j)
- Where: `crates/mcp/src/client.rs:598-699` (when `read_loop` ends, pending requests are not failed), `client.rs:403-415`, `crates/engine/src/mcp.rs:707`.
- Broken:
  - `Client::close` on HTTP cancels the answer readers. The SSE reader stops without an answer, and `read_loop` exits once the senders drop.
  - The oneshot senders stay inside `state.pending`, still held by the `Arc<Client>` that the in-flight call keeps alive.
  - The caller therefore waits for its timeout: 24 h when `timeout_ms` is 0 (see P2-3). The UI's Call button stays busy.
  - stdio does not have this problem: the process exit sends `Incoming::Closed`, which drains pending requests.
- Fix: after the `read_loop` `while` loop (and on `Out::Close`), set `state.exited` and drain `pending` with `ServerExited{code: None}`, or with `http.cancelled` when the close was ours.

**P2-3: the default MCP request timeout is 24 h, not 60 s** (D40, AC-15.g)
- Where: `crates/engine/src/mcp.rs:43` (`NO_TIMEOUT = 24*60*60`) and `crates/engine/src/mcp.rs:382-384`.
- Broken: D40 says the per-request timeout is `timeout_ms` or 60 s. The effective `timeout_ms` defaults to 0 (`crates/model/src/settings.rs:91`), so with defaults a stalled server never yields `mcp.timeout {method}`.
- Fix: `const DEFAULT_TIMEOUT: Duration = Duration::from_secs(60)`, used when `timeout_ms == 0`. Add a test with the default settings and a scaled-down constant, or check the selected constant.

**P2-4: ⌘↵ / ⌘. on an MCP tab use the WebSocket/SSE session store** (AC-20.e routing, AC-21.b/k)
- Where: `app/ui/src/App.svelte:490-503` (`sendByKind`) and `559-567` (`cancel`).
- Broken:
  - `sessionLive()` reads `$sessions` (`stores/session.ts`), but MCP sessions live in `stores/mcp.ts`.
  - ⌘↵ on an MCP tab with no session calls `connectSession` from `session.ts`. The engine spawns the server, but `mcp.ts` never sees `ready`: the editor stays `idle`, its Connect then fails with `session.busy`, and lists are never fetched.
  - That path also bypasses `sendWithTrust` (`McpEditor.svelte:198`), so `workspace.trust_required` shows as a toast instead of the `TrustAlert`.
  - With a live session, ⌘↵ shows a `session.busy` toast, and ⌘. is never enabled for MCP.
- Fix: in `sendByKind`, route `kind === 'mcp'` to the MCP store's connect (`sendWithTrust(.., {denyCancels: true})`) or make it a no-op. Have `sessionLive`/`cancel` also consult `mcpSessions` (use `stores/mcp.disconnect` there).
- Test to add: ⌘↵ in an `mcp` fixture tab, then `mcp-status` reads `stdio · connected`.

**P2-5: an invalid gRPC message is reported only after connecting (and after reflection), not "before any network"** (AC-07.f, AC-11.e, D37)
- Where: `crates/engine/src/grpc.rs:404-427`.
- Broken:
  - `grpc_connected` calls `grpc_connect` (line 404) before compiling the `.proto` / fetching reflection, and before `json::to_message` (line 425). This applies even to `source: proto`, which needs no network for its descriptors.
  - Against an unreachable server, a broken message reports `http.connect` or a timeout instead of `grpc.message_invalid {line, column}`. With a cold cache it also spends a reflection call.
  - The test only checks `fx.grpc.calls()` (`runner/grpc_call.rs:139`), which counts neither connects nor reflection calls.
- Fix:
  - Parse the interpolated message (`serde_json::from_str::<Value>`) before `grpc_connect` to catch syntax errors with line/column.
  - For `Proto`, compile and run `json::to_message` before connecting. Keep the post-descriptor check for reflection.

**P2-6: gRPC requests imported from Insomnia with a scheme-less URL cannot be invoked** (AC-18.a/b, D45)
- Where: `crates/import/src/insomnia.rs:336`, `crates/http/src/h2.rs:97-101`.
- Broken:
  - Insomnia's gRPC URL field is usually `host:port`, with `grpcs://` added only for TLS. The repo's own v5 fixture has `url: grpc.shop.test:443` (`crates/import/tests/fixtures/insomnia/shop.v5.yaml`).
  - The import keeps the URL as-is. `Url::parse` then reads `grpc.shop.test` as the scheme, so `h2::origin` returns `http.invalid_url` ("unsupported scheme"). For `127.0.0.1:50051` the parse itself fails.
  - The interop tests only use `grpc://h:1` (`crates/import/tests/format/m7b.rs:52,78,101`).
- Fix: in `Parser::grpc`, prefix `grpc://` when the URL has no `scheme://`. A leading `{{var}}` URL can be left alone, or prefixed after checking the template. Assert it on the v5 fixture.

### P3

1. **v1alpha fallback only covers a trailers-only `UNIMPLEMENTED`** (AC-05.b). `crates/grpc/src/reflection.rs:44-53,108-112`: when a server sends headers and then `UNIMPLEMENTED` in the trailers, tonic returns `Ok(stream)`, and the first `message()` maps to a protocol error through `status_error`, so v1alpha is never tried. The fixture always answers trailers-only (`fixture.rs:346-347`). Fix: in the macro, map `Err(status)` from `responses.message()` with `Code::Unimplemented` and no messages yet to `Fetched::Refused`.
2. **The handshake and history always say HTTP 200** (AC-07.c, AC-11.a). `crates/engine/src/grpc/run.rs:81` hard-codes `(200, "OK")`, and `CallEvent::Headers` (`crates/grpc/src/call.rs:151-152`) carries no `:status`. A proxy's 404 is therefore recorded as `200 OK` followed by `UNIMPLEMENTED "HTTP status 404"`. Fix: add the status to `CallEvent::Headers(u16, Vec<..>)` and use it in `Opening::open`.
3. **`list` never ends on empty pages that still carry `nextCursor`** (AC-14.k "khong treo"). `crates/mcp/src/client.rs:249-278` caps entries, not pages. A server that returns `{"tools":[],"nextCursor":"x"}` forever spins until the session closes, and the list has no cancel. Fix: cap the number of pages (for example `LIST_CAP`) or stop on a repeated cursor, then warn with `mcp.list_truncated`.
4. **An HTTP error on a notification or response POST fails unrelated requests.** `crates/mcp/src/http.rs:100-106` plus `client.rs:664-675`: an answer to a server `ping` has an `id` (often a string), so `as_u64` is `None` and every pending request fails with that status. A numeric server id can also hit an unrelated pending request with the same number. Fix: send `HttpStatus{id}` only when the POSTed message was a request (has both `method` and `id`); otherwise just log it.
5. **A session expiry seen on a notification POST is never re-initialised** (AC-13.f, D39). In `http.rs:95-98`, a 404 on `notifications/cancelled` or a ping answer clears the session and bumps `expiries`, but no request is waiting. The next request's `seen` already equals `expiries` (`client.rs:384-397,427-428`), so it goes without `Mcp-Session-Id`, gets a 400, and fails. Fix: at the start of `request`, if `expiries > *reinit`, call `reinitialise()` first.
6. **`mcp.server_exited` after `Ready` has an empty `stderr`** (AC-12). `crates/engine/src/mcp.rs:739-744` builds `ServerExited{stderr: String::new()}`, even though the client keeps a 4 KiB tail. Fix: expose the client's stderr tail and use it there.
7. **The census counts stdio `mcp:` blocks on requests that are no longer `kind: mcp`** (AC-12.f, AC-21.m). In `crates/engine/src/trust.rs:226-228`, AC-03.c keeps the block across kind changes, so the TrustAlert reports "N local commands" that cannot start. Fix: also require `r.kind == RequestKind::Mcp`.
8. **Reflection has no cancel and no deadline.** In `crates/engine/src/grpc.rs:265` and `:413`, `reflection::fetch` is not raced with `cancel` or bounded by `timeout_ms`. A server whose reflection stream stalls hangs `grpc_services` and Invoke, and `session_close` waits with it. Fix: wrap the fetch in `select!{cancel, bounded(timeout_ms, fetch)}`.
9. **Editors merge edits into a possibly stale spec.** `app/ui/src/lib/components/protocols/GrpcEditor.svelte:204-206` (and `McpEditor.svelte:153-155`) build `{...spec, ...change}` when the edit is queued, not when it runs. A method pick whose `request_edit` has not come back before the 300 ms message debounce fires gets reverted by the message edit. Fix: compose inside the queued step from the latest applied draft.

## Clause trace (code → tests → how strong the tests are)

| AC | Code | Tests | Notes |
|----|------|-------|-------|
| 01 | `model/src/protocol.rs` (kinds, specs, DTOs), `lib.rs:338-346` (field order), `scripts.rs:196-198` | `model/tests/m3_model/m7b.rs`, `app/src-tauri/tests/bindings.rs`, `engine/tests/acceptance_m5a/m7b/model.rs` | OK. `ScriptCensus.commands` has `#[serde(default)]`; the old census/run fixtures were updated, and the UI reads `commands ?? 0`. `GrpcSpec.source` is always written (allowed). |
| 02 | `workspace/src/lib.rs` (`kinds_format_version`, keyed on `kind`, not on the blocks) | `workspace/tests/acceptance_extra/format_rpc.rs`, `m7b/format.rs` | OK. A residual `grpc:` block does not raise the version (AC-02.c). |
| 03 | `model/src/edit.rs:107-128`, `Request::new_of_kind`, `App.svelte` palette | `m3_model/m7b.rs`, `run_ipc/rpc_ipc.rs`, `rpc-kinds.test.ts` | OK. |
| 04 | `http/src/h2.rs`, `connect.rs` (`tunnel` when `Alpn::H2`) | `http/tests/tls_info/h2_connect.rs` | OK. A cleartext h1-only server fails later, as a protocol error (not in the contract). |
| 05 | `grpc/src/reflection.rs`, `services.rs`, `engine/src/grpc.rs:40-63,244-268`, `lib.rs:583` (`clear` on workspace switch) | `reflection/tests.rs`, `runner/grpc_services.rs:106-136` | The cache, refresh and workspace-switch clear are tested. The v1alpha test asserts only `calls >= 2` and uses trailers-only refusals (P3-1). |
| 06 | `grpc/src/proto.rs`, `engine/src/grpc.rs:272-291` | `proto/tests.rs:105-115`, `runner/grpc_services.rs:260-268` | Line 7 is exact; column is only `> 0`. Recompiles on every call (AC-06.e). |
| 07 | `engine/src/grpc.rs:94-174,394-441`, `grpc/src/call.rs:54-100`, `channel.rs:81-101` | `call/tests.rs`, `runner/grpc_call.rs`, `codes_m4c/m7b.rs` | Ordering versus network is broken (P2-5). Reserved headers, `-bin`, Digest and `send.kind_unsupported` are OK. |
| 08 | `call.rs` `RequestBody` (dropping the input half-closes), `grpc/run.rs:342-424` | `call/tests.rs`, `runner/grpc_stream.rs:127-137` | OK. Half-close comes from dropping the `Sender`; a second `EndStream` does nothing. `close` → `call_stop` resets the stream (RST) within 1 s. |
| 09 | `status.rs`, `codec.rs:44-69`, `call.rs:116-169,195-247` | `call/tests.rs`, `runner/grpc_call.rs` | Status and trailers come from `tonic::Status::from_header_map`; `details_json` decodes `google.rpc.Status`. The deadline fires locally (DEADLINE_EXCEEDED). Size is checked before buffering. OK. |
| 10 | `grpc/src/skeleton.rs` | `skeleton/tests.rs:28-34` (exact string) | OK; relies on serde_json `preserve_order`. |
| 11 | `grpc/run.rs:56-129,246-339`, `session/history.rs` | `runner/grpc_history.rs` | OK. The first request message is not logged (by contract, only received messages plus status). |
| 12 | `engine/src/mcp/process.rs`, `mcp.rs:351-502`, `trust.rs:126-142` | `stdio/tests.rs`, `runner/mcp_stdio.rs`, `run_ipc/rpc_live.rs` | Gate before spawn, clean env, stop sequence about 300+300+300 ms (within 1 s). P3-6, P3-7. |
| 13 | `mcp/src/client.rs:127-238,330-367`, `http.rs` | `client/tests.rs`, `http/tests.rs`, `runner/mcp_connect.rs` | Ids: probe 0, `initialize` 1. Expiry and re-init are tested only for a 404 on a request (P3-5). `ac13_e` asserts `init >= 1` (weak). |
| 14 | `client.rs:241-317`, `engine/src/mcp.rs:224-299` | `runner/mcp_calls.rs`, `client/tests.rs` | OK on the fixture; P3-3. |
| 15 | `client.rs:403-426,598-641` | `runner/mcp_calls.rs:479-525`, `http/tests.rs` | Cancel and timeout are tested over stdio only (P2-1, P2-2, P2-3). |
| 16 | `engine/src/mcp.rs:582-748`, `send.rs:581-584` (`stdio:` URL) | `runner/mcp_history.rs` | Masking breaks for secrets used only in a call (P1-1). |
| 17 | `cli/src/rpc.rs`, `cli/src/main.rs:595-600`, `engine/src/report.rs` (`grpc_json`/`mcp_json`/`call_error_json`), `run.rs:47-58` | `run_cli/rpc_send.rs`, `runner/rpc_skip.rs` | Exit codes 0/1/130 are consistent; JSON error documents carry `schema`. OK. |
| 18 | `import/src/insomnia.rs:331-361`, `export/har.rs:475-490`, `engine/src/export.rs:46-60` | `import/tests/format/m7b.rs`, `runner/export_kinds.rs` | Export skips and `kind_unsupported` are OK; P2-6. |
| 19 | `app/src-tauri/src/commands/{grpc,mcp,session}.rs`, `lib.rs:55-67`, `shell_path.rs` | `run_ipc/rpc_ipc.rs`, `run_ipc/rpc_live.rs`, `acceptance_m5a/m7b/ipc.rs` | OK. `mcp_call` has no cancel IPC (none in the contract). |
| 20 | `GrpcEditor.svelte`, `GrpcServices.svelte`, `MessageLog.svelte`, `stores/grpc.ts`, `stores/session.ts` | `grpc-editor.test.ts`, `stores/grpc.test.ts`, `tests/acceptance/m7b/grpc.test.ts` | P3-9. |
| 21 | `McpEditor.svelte`, `SchemaForm.svelte`, `stores/mcp.ts`, `trust.ts` | `mcp-editor.test.ts`, `schema-form.test.ts`, `tests/acceptance/m7b/mcp.test.ts` | P2-4 (keyboard path not covered). |
| 22 | `locales/{en,vi}/*.ftl` | `i18n.test.ts`, `i18n_codes.rs` | All 22 new error/warning codes have en and vi keys (checked). |
| 23-24 | `tools/fidelity/*`, `dev/screens/{grpc,mcp}.ts` | `fixture.test.ts`, responsive `REPORT.md` | Not re-run (gate artefacts only). |
| 25 | `engine/tests/layering.rs`, `grpc/Cargo.toml` (fixture dependencies are optional) | the gate script | Not run. Non-test dependencies show no `rcgen`/`aws-lc-rs`. |

## Verified OK (focus areas)
- **gRPC status and trailers:** trailers-only responses and HTTP→gRPC mapping (`status.rs:74-84`) are handled; `grpc-encoding` ≠ identity gives `compression_unsupported` before any message.
- **Half-close:** CLI `once` drops `input` right after the first frame; bidi with an empty message sends 0 frames and then END_STREAM.
- **Proto errors:** errors carry `file`/`line`/`column` relative to the root, imported files included.
- **CLI:** non-OK status or `isError` gives exit 1 with a document; Ctrl-C gives exit 130.
- **Old run records:** census/run records without `commands` still deserialize (`serde(default)`; UI `?? 0`).

Verdict: NOT ready to ship. Fix P1-1 and P2-1..P2-6 first (the MCP secret leak, MCP HTTP cancel/timeout/hang and default timeout, MCP keyboard routing, gRPC pre-network message validation, Insomnia scheme-less URLs); gRPC streaming, status and trailers, reflection and proto paths otherwise trace cleanly to tests.
