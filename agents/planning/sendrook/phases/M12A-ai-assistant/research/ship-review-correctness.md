# M12A ship review: correctness (logic against the AC clauses)

Range: `git diff a906df14..HEAD -- . ':!agents' ':!docs'` (M12A commits up to `3fc96452`).
Scope: engine `ai/*` (prepare check order, preview TTL, stale and one-shot preview, streaming per kind including SSE and NDJSON edge cases, head/idle/total timeouts, cancel, reply truncation, artifact checks and dry run, `open_unsaved`, model discovery, Test connection); app `commands/ai.rs` (the `AiStreams` slot, release on close); UI store and panel (listener before send, cancel on close, Explain), Settings › Assistant forms.
Method: I read the code, traced each AC clause to its path, and checked the Tauri 2.12.5, wry 0.57.2 and @tauri-apps/api 2.12.4 sources for event and response delivery. I ran no tests.
Cross-model: this machine has no model from another provider, so no cross-model pass was run. All findings come from one model (Claude).

Verdict: **NEEDS-FIX** (1 P0, 1 P1, 2 P2, 2 P3)

## P0

### P0-1 The Settings window always uses the engine with no workspace: keys can't be saved, and model listing and Test Connection always fail
- Affects AC-27.d, AC-35.b, AC-35.d, AC-23.c (the path from the panel to Settings), AC-31.b; D4, D28; AR-131.
- Where:
  - `app/src-tauri/src/commands/ai.rs:123-131` (`ai_key_state`), `:150-170` (`ai_models`, `ai_test_connection`), plus the existing `secret_set`. Each one resolves `engine(&window)`.
  - `app/src-tauri/src/windows.rs:1690-1696`: `open_single` binds the `settings` label to `state.idle`. Nothing in the code rebinds it; `SETTINGS` appears only at `windows.rs:72`, `:134`, `:1437` and `:1445`.
  - `crates/engine/src/secrets.rs:488` (`ai_key_state` needs `session()`).
  - `crates/engine/src/ai.rs` `ai_api_key` and `network::send_options` both need `session()`.
- What happens in the real app:
  - The Settings window never has a session. `ai_key_state` always returns `engine.no_workspace`.
  - `AssistantSettings.svelte:123` then sets the key field to `no_workspace`: the field is disabled and shows "Open a workspace to save the key", even when the main window has a workspace open.
  - `secret_set({type:"ai"})` from that window would also fail, because `checked_key` needs a session.
  - `ai_models` always returns the warning `ai.models_unavailable {cause:"engine.no_workspace"}`, and `ai_test_connection` always fails with `engine.no_workspace`. This includes Ollama, because `ai_api_key` and `send_options` read the session before the `needs_key` check.
  - In the panel, "No API key" leads to "Set Up in Settings…", which leads to the disabled field. Gateway, Anthropic and OpenAI can never be used.
- Why tests are green: the UI acceptance tests mock IPC (`ai_key_state → true`). The app IPC tests call only from `main`-label windows that are bound to a workspace engine.
- Fix: from a non-main window, resolve the engine for these 4 calls through `AppState::main_engine(label)` (the last focused main window's engine, as `window_open_extensions` already does). Add an app IPC test that calls `ai_key_state`, `secret_set{ai}`, `ai_models` and `ai_test_connection` from the `settings` label while `main` has a workspace open.

## P1

### P1-1 The `done` result can be lost: the UI ends the turn when the IPC call returns, but the last event can still be in flight
- Affects AC-25.b, AC-26 (artifacts reach the panel only through the `done` event); D8, D16.
- Where: `app/ui/src/lib/stores/assistant.ts:103-110`, with `app/src-tauri/src/commands/ai.rs` `ai_send` and `forward`.
- What happens:
  - `forward` calls `emit_to`, which calls `Webview::eval`. That script is queued on the main thread through the event-loop proxy (tauri `webview/mod.rs:2230`).
  - The command's IPC response goes back through wry's async responder, which calls `WKURLSchemeTask didReceiveResponse/didReceiveData/didFinish` directly from the tokio thread (wry `wkwebview/class/url_scheme_handler.rs:190-290`). It does not wait for the main-thread queue.
  - So the JS `await ipc.call('ai_send')` can resolve before the queued `done` eval runs.
  - When that happens, `patch(mine, {phase:'cancelled'})` runs, and `stop()` unregisters the listener at once (`@tauri-apps/api/event.js:100` `unregisterListener` is synchronous).
  - The late `done` (or `failed`) event is then dropped. The panel shows "cancelled" with the raw text: no segments, no artifact cards, no error sentence.
  - Engine timing does not cause this; it is a race between the two delivery paths. It most likely hits the last event, which is emitted just before the command returns.
- Fix:
  - On resolve, do not mark the turn `cancelled` and do not unlisten while the phase is still `streaming`. Keep the listener until a terminal event arrives, and use only a short grace timeout as the fallback, as `stores/responses.ts` keeps its listener after `request_send` resolves.
  - Or have `ai_send` return the terminal `AiEvent`. That changes the IPC contract, so it needs a recorded decision.

## P2

### P2-1 A row with `enabled:false` misaligns the dry-run pills
- Affects AC-17.a, AC-26.a.
- Where: `crates/engine/src/assertions.rs:130` (`evaluate` filters out `!row.enabled`), `crates/engine/src/ai/output.rs` `check_assertions` (accepts `enabled:false`), `app/ui/src/lib/components/assistant/ArtifactCard.svelte:111` (`artifact.results[i]` pairs results with rows by index).
- What happens: if the reply has a disabled row in the middle (`"enabled": false` is valid serde input), every later row shows the Pass/Fail and `data-passed` of the next row, and the last row shows none.
- Fix: dry-run only on rows forced enabled, or emit a placeholder for skipped rows. Alternatively, have `check_assertions` refuse or normalize `enabled:false` with `row[i]`.

### P2-2 The dry run tests `response_time` against 0 ms
- Affects AC-17.a (results on snapshot V).
- Where: `crates/engine/src/ai/artifacts.rs:55` (`timing: Timing::default()`); `ResponseSnapshot` has no timing field.
- What happens: `response_time lt N` always shows Pass and `gt N` always shows Fail, whatever V really took. The Pass pill is misleading, and the user is invited to "Add to Request".
- Fix: keep `timing.total` on the snapshot (it is set in `send_for_tab` next to `tests` and `received`), or leave `response_time` rows without a dry-run result.

## P3

- P3-1 The panel never shows `ai.reply_truncated` (`AssistantPanel.svelte`: `result.warnings` is not rendered). The engine adds it (AC-14.e) and `errors.ftl` has the sentence, but the user gets no sign that the reply was cut. This is rarely reached at 4096 `max_tokens`.
- P3-2 Closing the panel (or pressing Stop) between `send()` setting `streamId` and `ai_send` reserving the slot (while `await listenWindow` is pending) makes `ai_cancel` return `false`. The reply then streams on with the panel closed, against D8. It is a small window: one listener round-trip.

## Checked and found correct (no finding)

- Prepare check order: disabled → model_missing (also when the first model is blank) → question_empty → endpoint_missing → endpoint_invalid (bad parse or a scheme other than http/https) → endpoint_insecure (`needs_key` and http to a non-loopback host; v4 `127/8`, `::1` and `localhost` count as loopback) → header_invalid in key order. `ai_test_connection` makes the same checks without `disabled` and `question_empty`. `ai_models` makes only the endpoint and header checks.
- Previews: one-shot (`take_preview` removes the preview before checking it); the TTL comparison is `>`; the stale target is `{provider, trimmed models[0], base_url, auth_scheme, custom_headers}`; when more than 16 are stored the oldest is dropped. Send headers are rebuilt from the current settings, which match the snapshot once the target check passes.
- Streaming:
  - SSE: an unnamed event is mapped from `message` to `""`; the type is read from the data. Anthropic `message_stop` gives Done. `ping` and `message_start` are ignored. An `error` event, or any payload with an `error` key, gives `provider_error {status:"200"}` with the key masked.
  - OpenAI: `[DONE]` gives Done; a chunk without content yields nothing.
  - NDJSON: a line split across two chunks is joined; a line over 1 MiB gives `provider_error 200`; the last line without `\n` is read by `finish`.
- Timeouts:
  - Head: `HttpError::Timeout` gives `secs = ceil(head_ms/1000)`.
  - Idle: the timer resets on every `next()`.
  - Total: an absolute deadline covers both head and body.
  - Cancel: a child token is cancelled through a drop guard; the result is `Cancelled {text so far}`, with no `Failed`.
  - Error bodies are read up to 64 KiB, and the message is cut to 512 characters after the key is masked.
- Reply truncation stops at a char boundary and ends with Done plus the warning.
- Artifacts:
  - Fence parsing: at most 5 artifacts; an unclosed fence stays as text.
  - Checks: `curl`, `json`, `too_many`, `row[i]`, `syntax` and `too_large`.
  - `check()` compiles through `Function(code)`, which matches how the runtime wraps scripts in a function.
  - The dry run masks its results with `mask_test`.
- `open_unsaved`: non-HTTP gives `not_http`; the draft gets a new id, is unsaved and not dirty, and no file is written.
- App: one `AiStreams` slot per label; `end` removes the slot only when its stream id still matches; `release` cancels it from both `close` and `Destroyed`. The command resolves only after `forward` has drained.
- UI:
  - The listener is registered before `ai_send` is invoked.
  - Unmounting the panel calls `stop()`.
  - Explain sets `include_error: true` with the target's request and snapshot.
  - Replies are rendered as text nodes; there is no `{@html}`.
  - An empty base URL is removed for the non-gateway kinds, so `Some("")` never reaches `wire::endpoint`.
