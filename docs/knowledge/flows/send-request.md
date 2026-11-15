# Flow: send a request

```mermaid
sequenceDiagram
  participant CLI as sendrook send
  participant E as Engine
  participant W as sendrook-workspace
  participant H as sendrook_http::send
  CLI->>E: Engine::new()?, open_request_file(path)
  E->>W: read_request_file + nearest MANIFEST → open
  Note over E: workspace used only if FileIndex::path(id) resolves to this exact file, else standalone (root = file dir)
  CLI->>E: execute_blocking(id, cancel)
  E->>E: resolve: settings overlay workspace→collection→folders→request→defaults; enabled params/headers only; relative paths joined to root
  E->>H: send(ResolvedRequest, SendOptions::default(), cancel) on engine runtime
  H-->>E: Outcome
  E-->>CLI: ExecutionResult::{Completed{response, sent, warnings}, Cancelled}
  CLI->>CLI: print (-i headers, --timing to stderr), delete spilled body file
```

## Want to change X → touch
| Want | Change |
|---|---|
| New pipeline step (variables, auth, scripts) | `Engine::resolve` / `Engine::execute` — keep one path for GUI and CLI |
| New CLI flag | `crates/cli/src/main.rs` (CLI may only call `sendrook-engine` + `sendrook-model`, enforced by `crates/engine/tests/layering.rs`) |

## Traps
- `execute_blocking` inside a tokio runtime returns `engine.blocking_in_async` (call `execute` there).
- Engine API for opening workspaces is synchronous (blocking FS) — wrap or make async before calling from Tauri.

## Verify
`cargo test -p sendrook-engine -p sendrook-cli`; smoke: `sendrook init demo` then `sendrook send <file> -i --timing`.
