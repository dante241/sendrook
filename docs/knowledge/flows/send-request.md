# Flow: send a request

One pipeline for CLI and app: both end in `Engine::execute` → private `resolve` in `crates/engine/src/send.rs`.

```mermaid
sequenceDiagram
  participant CLI as sendrook send
  participant UI as responses.send (app/ui)
  participant A as request_send (commands/request.rs)
  participant E as Engine
  participant H as sendrook_http::send
  CLI->>E: Engine::new()?, open_request_file(path), execute_blocking(id, cancel)
  UI->>UI: commitEdits(), ipc.listen response://<tab>
  UI->>A: ipc.call('request_send', {tabId, id})
  A->>A: check_tab, inflight token (cancels previous send in tab), emit Started, spawn finish_send
  A->>E: send_for_tab(tab, id, cancel) → execute
  E->>E: resolve: draft-or-saved request; settings user.defaults < workspace < collection < folders < request → effective(); enabled params/headers; fill_path_params (percent-encode, empty → request.path_param_empty); relative paths joined to root
  E->>E: unless allow_outside_workspace: check_files → workspace.path_outside{path}
  E->>H: send(ResolvedRequest, SendOptions{extra_roots: ca_cert_path}, cancel) on engine runtime
  H-->>E: Outcome
  E-->>CLI: ExecutionResult::{Completed{response, sent, warnings}, Cancelled}
  E-->>A: Option<ResponseView> (body kept in ResponseStore per tab)
  A-->>UI: response://<tab>: Completed(view) / Cancelled / Failed(ErrorInfo)
```

- `open_request_file`: the nearest `MANIFEST` workspace is used only if `FileIndex::path(id)` resolves to this exact file, else standalone (root = file dir).
- The app reads the body afterwards in pages (`response_text` / `response_bytes` / `response_search`), see [modules/engine.md](../modules/engine.md).

## Want to change X → touch
| Want | Change |
|---|---|
| New pipeline step (variables, auth, scripts) | `resolve` in `send.rs` — keep one path for GUI and CLI |
| New request setting | field on `RequestSettings` → `overlay` → `effective`/`EffectiveSettings` → `SettingsSources` + `explain` → use in `sendrook-http` → `RequestSettings.svelte` → `settings.ftl` en + vi |
| New CLI flag | `crates/cli/src/main.rs` (CLI may only call `sendrook-engine` + `sendrook-model`, enforced by `crates/engine/tests/layering.rs`); text from `cli.ftl` |

## Traps
- `execute_blocking` inside a tokio runtime returns `engine.blocking_in_async` (call `execute` there).
- `Request.url` stores no query; params hold **decoded** values and the transport encodes them — storing encoded values double-encodes (`%20` → `%2520`).
- A path starting with `/` replaces the root in `root.join`; the guard must see absolute paths, `..` and symlinks (it canonicalizes both sides).
- The CLI deletes a spilled body file itself; in the app `ResponseStore` owns it (deleted on replace, `close_response`, engine drop).

## Verify
`cargo test -p sendrook-engine --test send_m1 --test path_outside --test execute`, `cargo test -p sendrook-cli`, `cargo test -p sendrook-app --test ipc`; smoke: `sendrook init demo` then `sendrook send <file> -i --timing`.
