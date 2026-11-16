# Flow: send a request

One pipeline for CLI and app: `Engine::execute` (CLI) and `Engine::send_for_tab` (app) both call `Engine::run` → private `resolve` in `crates/engine/src/send.rs`. Every send is recorded in the console.

```mermaid
sequenceDiagram
  participant CLI as sendrook send
  participant UI as responses.send (app/ui)
  participant A as request_send (commands/request.rs)
  participant E as Engine
  participant C as ConsoleStore
  participant H as sendrook_http::send
  CLI->>E: Engine::new()?, open_request_file(path), execute_blocking(id, cancel) → run(id, cancel, None)
  UI->>UI: commitEdits(), listenWindow response://<tabId>
  UI->>A: ipc.call('request_send', {tabId, id: requestId})
  A->>A: check_tab, start_send (caller owns the tab; cancels a previous send in it), emit Started to caller, spawn finish_send
  A->>E: send_for_tab(tabId, requestId, cancel) → run(id, cancel, Some(tabId))
  E->>E: resolve: draft-or-saved request; settings user.defaults < workspace < collection < folders < request; fill_path_params; relative paths joined to root
  E->>C: begin(Origin{workspace, request, tab_id}, method, url, headers, warnings) → Running entry (redacted) → console://changed
  E->>E: unless allow_outside_workspace: check_files → workspace.path_outside{path}
  E->>H: send(ResolvedRequest, SendOptions{extra_roots: ca_cert_path}, cancel) on engine runtime
  H-->>E: Outcome
  E->>C: finish(Completed{sent, response, body prefix} | Failed(err) | Cancelled) → console://changed
  E-->>CLI: ExecutionResult::{Completed{response, sent, warnings}, Cancelled}
  E->>E: send_for_tab: ResponseSnapshot → ResponseStore::rotate(tabId) (current → previous)
  E-->>A: Option<ResponseView{snapshot_id, previous_snapshot_id, source: live, …}>
  A->>A: end_send → current owner of tabId (may have changed by detach)
  A-->>UI: emit_to(owner) response://<tabId>: Completed(view) / Cancelled / Failed(ErrorInfo)
```

- `tabId` (UI-generated, `newTabId`) names the response slot and the event; `requestId` names what is resolved. They are different values.
- The console entry is redacted when recorded (`console_redact.rs`); warnings are kept even when the send fails or is cancelled. `SentRequest` returned to the caller is **not** redacted — only the console copy is.
- `open_request_file`: the nearest `MANIFEST` workspace is used only if `FileIndex::path(id)` resolves to this exact file, else standalone (root = file dir).
- The app reads the body afterwards in pages (`response_text` / `response_bytes` / `response_search`) and filters/compares it by `snapshot_id` ([response-tools.md](response-tools.md)); see [modules/engine.md](../modules/engine.md).

## Want to change X → touch
| Want | Change |
|---|---|
| New pipeline step (variables, auth, scripts) | `resolve` in `send.rs` — keep `run` the one path for GUI and CLI |
| New request setting | field on `RequestSettings` → `overlay` → `effective`/`EffectiveSettings` → `SettingsSources` + `explain` → use in `sendrook-http` → `RequestSettings.svelte` → `settings.ftl` en + vi |
| Record more in the console | `ConsoleStore::begin` / `finish` (+ redaction in `Secrets`) → `ConsoleEntry` model → `ConsolePanel.svelte` |
| New CLI flag | `crates/cli/src/main.rs` (CLI may only call `sendrook-engine` + `sendrook-model`, enforced by `crates/engine/tests/layering.rs`); text from `cli.ftl` |

## Traps
- `execute_blocking` inside a tokio runtime returns `engine.blocking_in_async` (call `execute` there).
- `Request.url` stores no query; params hold **decoded** values and the transport encodes them — storing encoded values double-encodes (`%20` → `%2520`).
- A path starting with `/` replaces the root in `root.join`; the guard must see absolute paths, `..` and symlinks (it canonicalizes both sides).
- The CLI deletes a spilled body file itself; in the app the `ResponseSnapshot` owns it (deleted when rotated out twice, on `close_response`, or engine drop — after the last reader).
- The response event goes to the tab's owner **when the send ends**, not to the window that started it; a tab cannot be detached while its send runs (`window.transfer_failed`).

## Verify
`cargo test -p sendrook-engine --test send_m1 --test path_outside --test execute --test console --test snapshots`, `cargo test -p sendrook-cli`, `cargo test -p sendrook-app --test ipc --test windows`; smoke: `sendrook init demo` then `sendrook send <file> -i --timing`.
