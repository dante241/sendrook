# M8A ship review: security

Range: `a8af5f95..a62b87a7` (committed only). T8 (history/masking) and T15 (live IPC) are still in progress, so the history-entry masking of CONNECT, `connection_init` and URL query tokens (AC-15) was **not** judged here. Method: I read `session.rs`, `session/{dialect,socketio,graphql_ws}.rs`, the `send.rs` prepare path, `sendrook-http::ws::connect_upgrade`, the IPC command and capability, the importer, and the leak, mask and template branches. For shipped deps I ran `cargo tree -e normal -i rcgen` on `sendrook-app` and `sendrook-cli`.

Totals: **P1 0 · P2 2 · P3 5**.

## What checks out

- **Shared connect path (AC-08, D9).** `Engine::connect` runs the normal `prepare` (trust gate, pre-request scripts, auth, cookies, `network::send_options`). After that, `dialect_setup` (`session.rs` ~407) only rewrites `p.request.url`, `params`, `headers` and `body`. The handshake still goes through `sendrook_http::ws::connect_upgrade` → `connect::open(&hop.url, &req.settings, opts)`, so proxy CONNECT, TLS roots and verification, and client certs follow `req.settings`/`opts` for the final ws/wss URL. Wire auth is signed in `hop.prepare` against the final `GET` URL. The cookie jar is matched and stored against `hop.url`, so a `graphql_ws.url` on another host does not get the request host's cookies. Neither dialect has a separate connect path.
- **Scripts on dialect sessions.** Pre-request scripts run on every connect, including each reconnect, under `self.gate(..)`. `p.has_post_scripts() || assertions` gives `session.post_skipped` in the console and in `handshake.warnings`. `ScriptCensus` is unchanged.
- **Secrets in errors.** The new error args are numbers, codes, or server-sent text only (`line/column`, `ms`, `status`, `reason`, `preview` of a received packet). Transport errors still go through `p.hide(e)`. The one new mapping is `HttpError::WsHandshake → SioHandshakeFailed {status}`, and it carries no URL. The diff adds no `tracing`, `println` or `eprintln`, and the UI diff adds no `console.*` or `{@html}`.
- **Secrets in console and prepare.** `socketio.auth`, `graphql_ws.init_payload` and `graphql_ws.url` are interpolated in `resolve`, and their secret values land in `Prepared.secrets` (unit test `prepare_interpolates_dialect_specs_and_keeps_their_secrets`). `console.begin` gets those secrets, so console redaction covers them. `history_mask::mask_template` masks both JSON texts in the stored template.
- **Fixtures and `rcgen` stay out of shipped builds.** `pub mod fixture` is behind `#[cfg(feature = "fixture")]`. In the engine, `rcgen` and `tokio-rustls` are optional and only pulled in by `fixture`. `app` and `cli` enable `fixture` only under `[dev-dependencies]`, and with `resolver = "3"` that does not unify into normal builds. `cargo tree -p sendrook-app -e normal,build -i rcgen` and `cargo tree -p sendrook-cli -e normal -i rcgen` both print "nothing to print", and the app's `sendrook-engine` node has no features. Neither app nor cli has a feature that forwards `sendrook-engine/fixture`. The fixture listens on `127.0.0.1` and its `unwrap` allowances are scoped to `fixture.rs`.
- **Hostile server vs. the parsers.** `socketio::parse` slices only after ASCII bytes and parses numbers with `.ok()?`, so overflowing ids or attachment counts are refused. `&text[1..]` follows an ASCII `4`. Recursion in `inline` and `message` is bounded by serde_json's depth limit of 128. The graphql-ws parser does no slicing (`unwrap_or_default` on parse). Size limits: attachment count ≤ 64 (`SIO_MAX_ATTACHMENTS`), total attachment bytes ≤ 16 MiB (`WsMessageTooLarge`), and the WS message and frame cap of 16 MiB is set on the stream. A text frame while attachments are pending is refused. `acks` drains on ack and on its 10 s timeout and only grows with user emits. The log ring stays 5 000 / 32 MiB, and each preview is cut to 64 KiB in `Run::logged`.
- **IPC.** `session_emit` is a thin shell over `SessionHandle::emit` and is looked up per window and tab like `session_send`. It has exactly one new permission, `allow-session-emit`. The event name is JSON-escaped via `Value::from(..).to_string()`. Args must parse as a JSON array before they are inserted, and the size is checked against the server's `maxPayload` before the frame is written.

## P2: real gaps or risks

### P2-1: Reconnect backoff resets on the 101, so a server that upgrades and then fails the dialect handshake gets redialled every 1 s forever
- **Where:** `crates/engine/src/session.rs:712` (`let mut attempt = 0u32;` is local to `redial`). Also `session/socketio.rs:157` and `:378-386` (ping and connect timeouts end with `reconnect: true`) and `:129-136` (EIO `1` ends with `reconnect: true`).
- **What happens:** `redial` returns as soon as `connect` gets a 101, and the next `End::Dropped` calls `redial` again starting from `attempt = 1`. Socket.IO adds three new ways to drop *before* the session is Open: EIO `1` right after the upgrade, a CONNECT that is never answered (`sio.connect_timeout`), and an open packet with `pingInterval + pingTimeout` near 0, which makes `ping_due = now` and so an immediate `sio.ping_timeout`. A misbehaving or hostile server can therefore keep the client in a 1 s loop indefinitely. Each turn re-runs `prepare`: pre-request scripts (including any `pm.sendRequest`, such as a login call), an OAuth2 token refresh, keychain reads, plus one console entry, a `Reconnecting` event and a reconnect row. The contract's "back-off 1→30 s" (D16) never gets past 1 s.
- **Fix:** keep `attempt` on `Run` (an `AtomicU32` or a field). Reset it only when the dialect reports `DialectEvent::Open` in `Run::step`, and when a plain WS/SSE connection opens, so the plain-WS behaviour is unchanged. Optionally floor `ping_wait` (for example at 1 s) so a zero interval cannot cause instant timeouts. Add a `sio_session` test: a fixture with `silent_ping` and `ping_interval_ms: 0` (or `bad_open` with reconnect) should see `delay_ms` 1000, 2000, 4000, and so on.

### P2-2: A hostile open packet panics the Socket.IO state machine in debug builds (integer overflow)
- **Where:** `crates/engine/src/session/socketio.rs:157`: `Duration::from_millis(interval + timeout)`, where both values are server-controlled `u64`s from `as_u64()`.
- **What happens:** `0{"sid":"x","pingInterval":18446744073709551615,"pingTimeout":1}` overflows the addition. In debug or test builds (`tauri dev`, `cargo test` without `--release`) this panics inside the spawned `drive` task. The session then never emits `Closed`, `live_sessions.release` never runs, and the tab stays stuck in "connecting". In release the addition wraps: `ping_wait` becomes about 0, which feeds P2-1. AR-71 forbids panics in library crates, and this is the one panic a hostile server can reach in the new parsers.
- **Fix:** `Duration::from_millis(interval.saturating_add(timeout))`. Add a table vector in `socketio/tests.rs` with `u64::MAX` intervals that expects no panic and a finite or saturated deadline.

## P3: polish

### P3-1: `ws_scheme` slices the URL by byte index and panics on non-ASCII input
- **Where:** `crates/engine/src/session/dialect.rs:68`, `url[..from.len()]`.
- **What happens:** a `graphql_ws.url` (or GraphQL request URL) without a scheme whose 5th or 6th byte falls inside a multibyte character, for example `日本.example/graphql`, panics. `open_session` catches this through the `JoinError` of the spawned connect, so the user sees `EngineError::Internal("task … panicked")` instead of the transport's invalid-URL error.
- **Fix:** `url.get(..from.len()).is_some_and(|s| s.eq_ignore_ascii_case(from))`.

### P3-2: Server-supplied error text is copied into `ErrorInfo` with no length cap
- **Where:** `session/graphql_ws.rs:186-197` (`message` falls back to `payload.to_string()`, which can be the whole payload) and `session/socketio.rs:199-208` (the full `44` string or `message`).
- **What happens:** a server can put up to 16 MiB of text into `Closed {by: Error {error}}`. That text crosses IPC in one event, lands in error toasts and goes into the history status, bypassing the 64 KiB preview cap that rows get. Compare `sio.packet_invalid`, which is capped at 64 characters.
- **Fix:** cut `message` and `reason` with the same `chars().take(N)` used for `INVALID_PREVIEW_CHARS`, with N of about 256–1024.

### P3-3: `secret.plaintext` scanning skips the new credential fields
- **Where:** `crates/engine/src/leaks.rs:72-118`. `scan` covers the URL, params, headers, body and auth. The only new entries are the `label` arms (`:256-257` in `label`), and there is no `field_mut` arm.
- **What happens:** a literal JWT or token pasted into `socketio.auth` or `graphql_ws.init_payload` is the most likely place a Socket.IO or GraphQL-ws credential is typed. It is not reported and is committed to the workspace YAML. The MCP and gRPC fields set the same precedent, which is why this is P3.
- **Fix:** add `out_field(&mut out, TemplateField::SocketioAuth, capped(&sio.auth), None)` and the matching `GraphqlInitPayload` line (patterns only, like the body). Add the two `field_mut` arms so `secret_extract` works on them.

### P3-4: Binary event previews build the full base64 of up to 16 MiB only to cut it to 64 KiB
- **Where:** `session/socketio.rs:300` and `:480`, plus `data.to_vec()` at `:262`.
- **What happens:** for each binary event at the cap, roughly 16 MiB of attachments, about 21 MiB of base64 inside the `Value`, and about 21 MiB of preview string all exist at once before `cut`. That is about 60 MiB of transient memory per hostile event, bounded but avoidable.
- **Fix:** inline at most `PREVIEW_BYTES` of base64 per attachment (`size` keeps the true length). Store the attachments as `Bytes` (`b.clone()`), not `to_vec()`.

### P3-5: An empty `operation_name` is a subscription for `open_session` but not for send, runner, load or monitor
- **Where:** `crates/engine/src/send.rs:60` passes `operation_name.as_deref()` unfiltered. `session/dialect.rs:45` and `send.rs:1734` filter `""`.
- **What happens:** a request with `operation_name: ""` (hand-edited YAML, or HTTP→GraphQL `lift_graphql` of a body with `"operationName": ""`) and a single `subscription` opens a session. However, `is_subscription` returns false (`graphql.operation_not_found {name: ""}` → `Err`), so `send` POSTs it over HTTP and runs, load tests and monitors send it instead of skipping it with `graphql_subscription`. This breaks the AC-16 and D28 contract for that input. It is not a security issue, but it sits on the same refusal path.
- **Fix:** `operation_type(query, operation_name.as_deref().filter(|n| !n.is_empty()))` in `is_subscription`, or move the filter into `operation_type` itself.

## Not assessed (in progress in the working tree)
- History entry for dialect sessions (T8). At HEAD, `Sending.url` and `method` are taken before `dialect_setup` (`send.rs` `full_url(&request)`), so a subscription would record `POST http://…/graphql` with the GraphQL body. `Entry::learn` is not yet fed the interpolated `auth`/`init_payload`. `mask_json` does not parse `40/admin,{…}`. T8 must cover all three for AC-15.
- Live session IPC and UI masking (T15). By AR-33 the live log shows the frames actually sent, so seeing the interpolated CONNECT or `connection_init` there is by design.
