# sendrook-script

`crates/script`: pre-request and post-response scripts (Postman `pm.*` subset) on QuickJS (`rquickjs`, no `parallel` feature). No tokio, no disk or network IO; depends only on `sendrook-model` + `rquickjs`. Only `sendrook-engine` depends on it (`crates/engine/tests/layering.rs`: `allowed` + the tokio ban). The engine side (which blocks run, where writes go, trust) is in [engine.md](engine.md#scripts--workspace-trust); the send order in [../flows/send-request.md](../flows/send-request.md).

## Shape
| File | Owns |
|---|---|
| `lib.rs` | `Limits { timeout_ms, memory_bytes }` (default 5000 ms, 64 MiB), `Phase::{PreRequest, Test}` (`event_name`: `prerequest` / `test`), `ScriptJob { phase, scripts: Vec<ScriptSource { owner, code }>, request: ScriptRequest, response: Option<ScriptResponse>, vars: ScriptVars, info: ScriptInfo }`, `ScriptVars { global, collection, environment, resolved, local, environment_active, data }` (`data` = the run's data row), `ScriptInfo { request_name, request_id, iteration, iteration_count }`, `ScriptOutcome { request, writes: Vec<VarWrite>, tests, logs, error: Option<ScriptError>, warnings }`, `VarScope::{Environment, Collection, Global, Local}`, `SendRequestSpec`, trait `Host` (`send_request`) |
| `runtime.rs` | `run(job, host, limits, cancelled)`: one fresh `Runtime` + `Context::full` per job (nothing survives between jobs), `set_memory_limit`, interrupt handler (`script.cancelled` / `script.timeout` / over-cap → `script.memory`), each script wrapped in its own function and run in order; the first failure stops the job; `Clock` counts JS time only |
| `pm.rs` | `install` puts the job data on the global (`info.requestName/requestId/iteration/iterationCount`, `vars.{global, collection, environment, resolved, local, data}`); the `pm` global (`Pm`): variable writes, `pm.test` records, `pm.sendRequest` through `Host` (clock paused while the host waits), body cut at `BODY_LIMIT` 8 MiB (`script.body_truncated`), test text cut at 4 KiB, `RECORD_LIMIT` 10 000 tests + writes and the recorded bytes ≤ `memory_bytes` (`admit`) |
| `prelude.js` | builds `pm` from the job data: one `scope` per layer (`touched` values win over the initial ones), `pm.variables` (`resolve`: local first, then the data row, then a value a script set in this job (environment over collection over global), else `ScriptVars.resolved` (the AR-31 winner computed by the engine); unset of the scope that gave the value falls to the lower scopes' current values), `pm.iterationData` (read-only over the data row: `get`, `has`, `toObject()` returns a fresh copy; empty outside a run), `pm.request` (editable in `prerequest` only), `pm.response` (`code`, `status`, `responseTime`, `headers.get`, `text()`, `json()`, `to.have.status/header`, `to.be.ok`), `pm.info` (`eventName`, `requestName`, `requestId`, `iteration` (0-based), `iterationCount`; a single send outside a run is iteration 0 of 1 — the engine maps `SendContext.iteration: None` to `0` / `1`) |
| `expect.js` | chai-style `pm.expect` (`AssertionError`, `.not`, chain words; messages like `expected 404 to equal 200`) |
| `console.rs` | `console.log/info/warn/error` → `ConsoleScriptLog {level, text, elapsed_us}` (args joined by a space, strings raw, other values JSON); 500 lines × 4 KiB, then `script.logs_truncated` |
| `check.rs` | `check(code)` (re-exported with `CHECK_LIMIT`): syntax check of a test script without running it — compiles `code` as a function body through the `Function` constructor in a fresh runtime + context (memory capped at `Limits::default().memory_bytes`), never calls it. A syntax error or a script over `CHECK_LIMIT` (64 KiB) → `ScriptError { code: "script.error", owner: "check", line }` (`line` mapped back to the body: the constructor adds two header lines). The engine uses it for assistant test artifacts ([engine.md](engine.md#assistant-ai)) |
| `pool.rs` | `Pool::new(n)`: n plain std threads fed by a channel (`execute(Box<dyn FnOnce() + Send>)`); a QuickJS runtime is not `Send`, so a job lives on one thread |

- Error codes (`ScriptError.code`): `script.error` (thrown, with `line` read from the stack of file `sendrook-script`; stack overflow included), `script.timeout`, `script.memory`, `script.cancelled`. `owner` = `"<collection> / <folder> / <request>"` of the block that failed.
- Sandbox: no `require`, `fetch`, `XMLHttpRequest`, `process`, `std`, `os`; no module loader, so `import(...)` throws. The only way out is `Host::send_request` (`pm.sendRequest`, callback called before it returns).

## Want to change X → touch
| Want | Change |
|---|---|
| New `pm.*` API | `prelude.js` (shape) + a native in `pm.rs` when it records or reaches the host → `ScriptOutcome` field → engine `scripts.rs` / `send.rs` → `crates/script/tests/pm_api.rs` |
| New `pm.expect` assertion | `expect.js` (pass + fail message) → `crates/script/tests/expect.rs` |
| New limit | `Limits` field → `SharedOptions.script_limits` (engine) → interrupt handler or `Pm::admit` → code in `ERROR_CODES` + `errors.ftl` en + vi |
| Something new a script reaches outside | method on `Host` → `ChannelHost` + `Engine::run_job` in the engine (never IO here) |

## Traps
- `ScriptInfo` / `ScriptVars` are built as struct literals in the engine (`ScriptInfo` in `send.rs` `pre_request`, `ScriptVars` in `vars.rs` `script_vars`) and in script tests: a new field breaks them all.
- The data row is not a writable scope: no `pm.iterationData.set`, and `pm.variables.set` writes a local that wins over it.
- Deadline = JS time only: a `Host` call must pause the `Clock` (`pause`/`resume`), else a slow `pm.sendRequest` times the script out; a test must run JS after the call to see it (`tests/host_wait.rs`).
- Host-side records (`writes`, `tests`) are outside the QuickJS heap: they count through `Pm::admit`; a script that catches the over-cap error is stopped by the interrupt handler as `script.memory`. A real script with more than 10 000 `pm.test` / `set` calls ends the same way.
- `pm.request` edits in `test` are ignored for every later script of the job too (`editable` in `prelude.js`), and `run` returns `request: None` there.
- `ScriptVars` has no folder layer: `pm.variables.get` sees folder values only through `resolved`; after an environment unset it falls to collection/global and skips the folder value.
- The `unsafe` lifetime extension in `run` is sound only because `runtime` is dropped before `run` returns; keep the runtime local.
- `check` proves syntax only: no `pm` global is installed and nothing runs, so a script that passes can still throw when it runs as a test.

## Verify
`cargo test -p sendrook-script` (`--lib check::` for `check`; `--test runtime --test limits --test pm_api --test expect --test host_wait --test post_request_read_only`; `--features acceptance --test acceptance_m5a`, iteration/data clauses: `acceptance_m5a m5b::`; `pm_api` tests `m5b_ac06_g_*`); layering: `cargo test -p sendrook-engine --test layering`.
