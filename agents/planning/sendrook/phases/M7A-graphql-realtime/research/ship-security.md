# M7A ship review — security dimension

Scope: `git diff 7c25299..HEAD`, judged against M7A-CONTEXT (AC-05, AC-06, AC-07, AC-10, AC-11, AC-13, AC-14, AC-28, D6, D9–D14, D17, M7A-D62), AR-72/82/83/85.

## Checked and clean
- **Handshake masking (AC-14.c, AC-10.f):** the session history `sent` and the response head go through `console_redact::redact_exchange` (`history.rs` `Recorded::entry`). The console gets one handshake entry via `console.finish(.., Finish::Completed)`. The JSONL body is scrubbed with the handshake's `Secrets` and `mask_json` (`history_mask::response_body`). `warnings` go through `scrub_warnings`.
- **JSONL injection (D14):** each line is built from numeric `seq/at/size` plus `serde_json::to_string` of `dir`, `kind` and `text` (`session/history.rs:58-66`). A message cannot add a line or a key.
- **Logging (AC-14.f, AR-72):** the diff adds no `tracing`, `log`, `println!` or `eprintln!`. Messages are not written to the console.
- **Trust gate (AC-10.d, AR-82):** `connect` runs `self.gate(.., ctx.untrusted_scripts)` before `prepare` on every handshake, reconnects included (`session.rs` `connect`). IPC `session_open` goes through `send_context`, which raises `workspace.trust_required`. Introspection uses `ScopeScripts::Skip` (`graphql.rs`), so it runs no script and needs no gate.
- **Size limits:**
  - WS: `max_message_size` and `max_frame_size` are both 16 MiB (`ws.rs`, `session.rs` `WebSocketConfig`). Outgoing frames are checked in `frame()`. Going over the limit closes with 1009.
  - Schema: the 8 MiB limit is checked on the decoded size before the file is read into memory (`graphql.rs`).
  - Response head: capped at 256 KiB (`h1::MAX_HEAD_BYTES`), which also bounds `leftover`.
  - History JSONL: `keep` = `max_body_bytes` + the longest secret, and `truncated` is set from `body_len`.
- **Proxy and TLS (AC-07.e/f/g, D9):**
  - `ws` and `wss` always get a CONNECT tunnel. PAC and env resolvers see `http`/`https` (`http_url`).
  - `wss` uses the same `tls::handshake` with `settings.verify_tls`, extra roots and client-cert selection, and offers ALPN `http/1.1` only. `Alpn` is part of `ConfigKey`, so no cached h2 config is reused and nothing is downgraded.
  - The jar maps `ws` to `http` and `wss` to `https`, so `Secure` cookies are sent only over `wss`.
  - Redirects and Digest are not followed on the handshake.
- **`Last-Event-ID`:** the value comes from the parser's `id` field, which cannot contain CR, LF or NUL. No header injection is possible.
- **IPC ownership:**
  - `session_open`, `session_send`, `session_close`, `session_message` and `session_clear` all call `check_owner`.
  - `session://<tab>` is sent with `emit_to` to the tab's current owner only. The UI listens with `listenWindow`.
  - `close_tab` checks the owner and then forgets the session. `detach` refuses a tab that has a live slot.
- **`wait_reporting` (`commands/auth.rs`):** the final `done`/`error` is sent only with `emit_to(&app, &label, ..)`, where `label` is the calling window. The payload is `{flow_id, status}` and holds no token.
- **Dependencies (AC-28.b):** the only new crates in `Cargo.lock` are `tokio-tungstenite` and `tungstenite`, both with `default-features = false`. They are normal dependencies only in `http` and `engine`; `app` gets them as dev-dependencies only. No TLS backend, `reqwest`, `aws-lc-rs` or `webpki-roots` was added. On the UI side, `graphql` and `cm6-graphql` are loaded lazily. Docs Markdown renders through the existing DOMPurify-sanitised `MarkdownView`.

## Findings

### P2-1 — Secret scrub misses JSON-escaped secret values in GraphQL bodies and session JSONL (AR-83, AC-05.c, AC-14.c)
- `crates/engine/src/send.rs:1612-1630` (`graphql_text`): the interpolated `query` is stored as a JSON string, and `variables` is parsed and serialized again with `Value::to_string()`.
- `crates/engine/src/session/history.rs:64`: each message `text` is JSON-encoded before the entry is scrubbed (`history_mask::response_body`).
- The masking (`Secrets::scrub` / `scrub_bytes`, `console_redact.rs:68-113`) looks for the exact raw bytes of the secret.

**Evidence.** These new paths change the secret's bytes before the scrub runs:
- A secret that contains `"`, `\` or a control character is escaped. Example: a PEM or multi-line secret in a GraphQL block string `"""{{key}}"""`, or a password with `"` or `\`.
- A JSON-valued secret placed unquoted in variables, as in `{"creds": {{sa}}}`, is re-serialized without its whitespace, so its bytes no longer match.
- The same happens to a WS Text or SSE message that contains such a value.

In all these cases the escaped form is no longer the stored needle, so the secret is written to history (on disk) and to the console in plaintext. The HTTP raw-body path never re-encodes, so this leak is new in this phase. The AC-05.c and AC-14.c tests only use `tok-7f3a`, which has no characters that need escaping, so they do not catch it.

**Fix.** In `Secrets::learn`, also learn the JSON-escaped form of each value when it differs: `serde_json::to_string(value)` with the outer quotes removed. For JSON-valued secrets, also learn the compact re-serialization when the value parses as JSON. Add an engine test: a secret `p"w\1` used in a GraphQL query, and the same secret as a WS text message. Neither the history body nor the console should contain the escaped secret.

### P2-2 — Saved WS/SSE composer messages are stored in history unmasked (AR-83, D14)
- `crates/engine/src/history_mask.rs:17-66` (`mask_template`): the diff adds a `Body::Graphql` branch but does not touch `request.realtime.messages[*].text`.
- `send.rs:534-540`: the session's history `template` is the full `current(&s, id)?.request`, so it includes `RealtimeSpec.messages`.

**Evidence.** Take a saved JSON message such as `{"type":"auth","token":"abc123"}`. The JSONL line of the sent message is masked to `"token":"***"` by `mask_json` in `Entry::push`. But the same entry's `request.realtime.messages[0].text` still holds `abc123`. A raw JSON body typed with the same text is masked by `mask_template`, so the two behave differently.

**Fix.** In `mask_template`, apply `mask_json(text.as_bytes(), true)` to every `SavedMessage.text` whose format is not `Binary`, and set `hit`. Make `history/api.rs` `masked_fields` report it the same way.

### P2-3 — SSE parser buffers a line or event without limit, so a server can exhaust app memory
- `crates/http/src/sse.rs:62` (`self.line.push(b)`) and `sse.rs:90` (`self.data.push_str(value)`).

**Evidence.** The WS path caps a message at 16 MiB (D11, `ws::MAX_MESSAGE_BYTES`). The SSE stream is read without buffering (`stream.rs`), but the parser grows its buffers until it sees a line end or a blank line. A server that sends one endless `data:` line, or `data:` lines that never dispatch, makes the app grow memory without bound. The 32 MiB log cap (AC-13) is applied only after dispatch, and the history `keep` limit applies only to dispatched messages.

**Fix.** Cap `line.len()` and `data.len()` at `ws::MAX_MESSAGE_BYTES` (16 MiB). When the cap is hit, end the session with an error. Reusing `ws.message_too_large {bytes, max}` as `CloseBy::Error` is simplest; alternatively add a new code in `errors.ftl`. Add a parser unit test that feeds more than the cap without a newline.

### P2-4 — Closing a window leaves the message logs of its ended sessions in the shared engine
- `app/src-tauri/src/windows.rs:793-827` (`release`): `forget_sessions(label, &binding.engine)` only goes through live `SessionSlot`s. A slot is dropped when its `Closed` event is forwarded (`forward_session`).
- The owned tabs are then removed from `tabs`, and only `close_response(tab)` is called (`:825`). `Engine::forget_session` is never called for them.

**Evidence.** A tab whose session already ended keeps its log in `engine.live_sessions`: up to 5,000 messages or 32 MiB per tab (`Registry::release` keeps any tab with `last_seq > 0`). When a secondary window closes while sharing the main window's engine, those logs are never freed (D17: "đóng khi đóng tab/cửa sổ").

The tab's `tabs` entry is also gone, so `check_owner` (`windows.rs:593`, absent tab → `Ok`) lets any other window bound to that engine call `session_message(tab_id, seq)` or `session_clear(tab_id)` on the dead window's log.

**Fix.** In `release`, call `binding.engine.forget_session(tab)` for every tab in `owned`, next to `close_response`.

### P3-1 — A session opened while a detach is pending ends up owned by the target but controlled by nobody
- `windows.rs:1376-1379` (`detach`) checks for a live slot only when the detach starts.
- `ready` (`:1473-1477`) moves `owner` to the target without checking `windows.sessions`.

**Evidence.** If the source window calls `session_open` on the tab before the target calls `ready`, events go to the target (the owner is looked up for each event). The slot stays keyed by `(source, tab)`. `session_send` and `session_close` then fail in both windows: the target finds no slot, and the source gets `not_owned`. The session (SSE reconnects by default) keeps running until a tab or window close.

**Fix.** In `ready`, also fail the transfer when `windows.sessions` holds `(transfer.source, tab)`. Or re-key the slot to the target when ownership moves.

### P3-2 — A handshake still in flight during a workspace rebind survives on the old engine
- `windows.rs:464-500` (`open_session`) takes the engine from `binding(label)` before the `open_session` await, and inserts the slot after it.
- `bind` (`:443`) calls `forget_sessions` in between, so it never sees that slot.

**Evidence.** The session then stays live on the old workspace's engine: it keeps sending, keeps SSE reconnects going with the old credentials, and writes history. It ends only when the window is released, rebound again, or the tab id is closed.

**Fix.** After the await, check that `binding(label)` still returns the same engine (`Arc::ptr_eq`). If not, cancel the handle's token and return `session.not_open`.

FINDINGS: P1=0 P2=4 P3=2
