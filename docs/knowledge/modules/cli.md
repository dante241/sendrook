# sendrook-cli

`crates/cli`: the `sendrook` binary (clap). A thin caller of `sendrook-engine` + `sendrook-model` only (`crates/engine/tests/layering.rs`); no tokio of its own. Every human string comes from `locales/<lang>/cli.ftl` (errors from `errors.ftl`) through `Translator` ([i18n.md](i18n.md)). Send pipeline: [../flows/send-request.md](../flows/send-request.md#cli-sendrook-send); runner: [../flows/run-collection.md](../flows/run-collection.md); load test: [../flows/load-test.md](../flows/load-test.md); GitHub Action wrapping `run`: [../flows/github-action.md](../flows/github-action.md).

## Shape
| File | Owns |
|---|---|
| `main.rs` | `Cli` / `Command::{Init, Send, Run, Load, Import, Export}`, `SendArgs` / `ImportArgs` / `ExportArgs`, `Format::{Human, Json}` (`--format`, shared with `run` and `load`), `command` (help texts set from `cli.ftl` with `mut_arg`), `language` (`--lang` > `LC_ALL` > `LANG` > `en`, read before parsing), `Failure` + its exit mapping in `main`, `block_on` (hand-written poller for `import`/`export`), `cancel_on_ctrlc`, `cli_engine`, `send` / `send_context` / `send_failed` / `failure_diagnostic` / `save_cookie_jar`, `secret_options` / `secret_store` / `keychain`, `settings_path`, `write_private`, `print_warnings`, `print_tests` / `test_line`, `write_response`, `print_timing` |
| `run.rs` | `RunArgs` (`--reporter junit,json,html`, `--reporter-{junit,json,html}-export`), `Reporter::{Junit, Json, Html}`, `run` (event loop + exit), `prepare` (engine + `RunOptions` + target), `setup_error`, `print_item`, `summary`, `write_reports` (each file through engine `report::write_run_report(.., t)`; HTML labelled in the `--lang` language), `report_written` / `report_write_failed` (`run.report_write` → `error[cli.io]`; shared with `load`), `out_line`, `REPORTS_DIR` (`sendrook-reports`), `EVENT_BUFFER`, `EXIT_FAILED` / `EXIT_ERROR` / `EXIT_CANCELLED` |
| `load.rs` | `LoadArgs` (`--folder`, `--env`, `--var`, `--env-file`, `--vus` (default `DEFAULT_VUS`), `--rps`, `--duration` (30s), `--ramp-up` (0s), `--no-limits`, `--max-error-rate`, `--max-p95`, `--reporter json,html`, `--reporter-{json,html}-export`, `--format`), `Reporter::{Json, Html}` (no JUnit: clap usage error), `load` (driver on a scoped thread via `load_test_blocking`, `LoadEvent` loop: warnings on stderr, `cli-load-tick` per second in human mode), `prepare` (`LoadConfig` via `parse_duration` / `parse_error_rate`, `SendContext` with `UntrustedScripts::Skip`), `ramp_up_ms` (accepts `0s`/`0ms`/`0`), `print_summary` (`cli-load-summary-*`, `cli-load-threshold-*`), `write_reports` (`report::write_load_report`, default `default_load_report_path`), `EXIT_THRESHOLD` / `EXIT_ERROR` / `EXIT_CANCELLED` |

- **Engine setup** (`cli_engine(path, ca_cert_paths)`, shared by `send`, `run` and `load`): `EngineShared::new(SharedOptions { secret_store, settings_path: settings_path(), script_writes_in_memory: true, network: ProxyMode::Env + CA paths, .. })`, no `data_dir` (no history, cookie jar in memory) → `Engine::with_shared`; returns the passphrase to unlock with once the workspace is open (`secret_unlock_blocking`).
- **Environment variables:** `SENDROOK_DATA_DIR` (folder of `settings.json`: trust list, same file as the app; default `default_data_dir(APP_IDENTIFIER)`), `SENDROOK_SECRET_STORE` (`os` | `file` | `none`), `SENDROOK_SECRETS_PASSPHRASE`. Details in [../flows/send-request.md](../flows/send-request.md#cli-sendrook-send).
- **Scripts:** `send` and `run` use `UntrustedScripts::Skip`; `--trust` switches that one invocation to `UntrustedScripts::Run` and never writes `trusted_workspaces`. `init` trusts the workspace it creates. `load` has no `--trust`: scripts never run in a load test (engine `ScopeScripts::Skip`, warning `load.scripts_skipped`).
- **Request kinds:** `send` sends GraphQL and SOAP requests like any other (the engine lowers a GraphQL body; a SOAP request is a `POST` of its envelope with the automatic `Content-Type` / `SOAPAction`, and a Fault response adds a `soap.fault` warning without changing the exit code); a WebSocket, SSE, Socket.IO or MQTT request or a GraphQL subscription fails with `send.kind_unsupported {kind: websocket|sse|socketio|mqtt|graphql_subscription}` before any connection (human: `error[send.kind_unsupported]`, the same exit code as any other setup error such as `env.not_found`, 1; `--format json`: the document's `error`, with `error.args.kind`). A gRPC or MCP request is one call (`rpc.rs` `send`): gRPC `Engine::grpc_call_blocking` (first message, final status, every received message), MCP `Engine::mcp_once_blocking` (connect, the saved `call`, disconnect; `mcp.call_missing` without one). Human output is `report::grpc_text` / `mcp_text` (a non-OK gRPC status message goes to stderr, `cli-grpc-status-message`); `--format json` prints a `sendrook.grpc/1` / `sendrook.mcp/1` document (`report::grpc_json` / `mcp_json`, or `call_error_json` holding the error). A local MCP command follows the trust rule of scripts: refused without trust unless `--trust`. `run` and `load` send HTTP, SOAP and a GraphQL query or mutation and skip every other kind (WebSocket, SSE, gRPC, MCP, Socket.IO, MQTT, and a GraphQL subscription as `kind: graphql_subscription`) with a `run.kind_skipped {kind}` warning; `export --as` on a collection writes a SOAP request as a plain `POST` and leaves the skipped kinds out (`export.kind_skipped`).
- **Cancel:** `cancel_on_ctrlc()` installs the `ctrlc` handler and returns the `CancellationToken`; it is the first call of `send`, `run` and `load`.
- **JSON output:** documents are built in the engine (`sendrook_engine::report`: `send_json_blocking`, `send_error_json(_blocking)`, `set_send_error`, `run_json`, `run_error_json`, `run_junit`, `load_json`; HTML via `write_run_report` / `write_load_report`); the CLI only prints them with `writeln!` + flush.

## Exit codes
| Command | 0 | 1 | 2 | 130 |
|---|---|---|---|---|
| `send` (human) | done, warnings and failed tests included | engine error (`error[<code>]`), `cli.io`, `cli.cookie_jar` | clap usage | Ctrl-C |
| `send --format json` | document without `error` | document with `error` (`Failure::Reported`, nothing more on stderr) | clap usage | `cancelled: true` |
| `send` gRPC / MCP | status `OK` / tool result without `isError` | other status, `isError: true`, or an error before the result (JSON: `sendrook.grpc/1` / `sendrook.mcp/1` document with `error`) | clap usage | Ctrl-C |
| `run` | all passed | only failed tests | setup error, item error, `report.error`, report write failure, clap usage | cancelled (wins) |
| `load` | done (request errors alone do not fail it) | a threshold (`--max-error-rate`, `--max-p95`) failed | setup error (`load.*`, `env.not_found`, prompts …), run-stopping `report.error`, report write failure, clap usage (`--reporter junit`) | cancelled (wins over a failed threshold) |
| `import` | done | engine error, or `Failure::ImportIncomplete` (some source unreadable / nothing importable) | clap usage | — |

`run` and `load` return their `ExitCode` directly (`run::run`, `load::load`); every other command goes through `Failure` in `main`.

## Want to change X → touch
| Want | Change |
|---|---|
| New flag on `send` | `SendArgs` field → `mut_arg` help + `cli-send-*` in `cli.ftl` en + vi → `send_context` (`SendContext`) |
| New flag on `run` | `RunArgs` field → `mut_arg` in the `run` subcommand + `cli-run-*` en + vi → `prepare` (`RunOptions`) |
| New flag on `load` | `LoadArgs` field → `mut_arg` in the `load` subcommand + `cli-load-*` en + vi → `prepare` (`LoadOptions`) |
| New command | `Command` variant → subcommand help in `command` → handler returning `Result<(), Failure>` (or its own `ExitCode` like `run`) |
| New printed text | key in `locales/{en,vi}/cli.ftl` → `t.message(id, &args)`; never letters in a print macro's format string |
| New machine-readable output | renderer in `sendrook_engine::report` (engine) → CLI prints the `Value` / `String` |
| New error code of the CLI itself | constant next to `CLI_IO` / `CLI_COOKIE_JAR` → `errors.ftl` en + vi → `failure_diagnostic` if it must reach a JSON document |

## Traps
- `crates/cli/tests/no_hardcoded.rs` scans every print macro (`PRINT_MACROS`: `println!`, `eprintln!`, `print!`, `eprint!`, `writeln!`, `write!`) in `src/` and fails on letters outside `{…}` except `PROTOCOL_TOKENS` (`error[`, `HTTP/`). `format!` is not scanned, but JSON/XML text still belongs in the engine (`report.rs`), not built here.
- `block_on` polls on the CLI thread outside any tokio runtime: fine for engine methods that hop onto the engine runtime themselves, wrong for anything that uses tokio timers directly. Use the engine's `*_blocking` wrappers (`run_collection_blocking`, `send_json_blocking`, `execute_blocking`).
- A closed stdout must not panic or stop a run: `run` prints through `out_line` / `writeln!` and ignores write errors.
- `prepare` passes `path.join(MANIFEST)` to `cli_engine` so the secret store goes by the workspace even when `path` is the workspace root itself.
- Tests that start the binary must isolate `SENDROOK_DATA_DIR` (and HOME/XDG) and set `SENDROOK_SECRET_STORE=none`, or they read the machine's settings and keychain.

## Verify
`cargo test -p sendrook-cli` (`--test cli --test lang --test no_hardcoded --test vars_cli --test auth_net_cli --test send_scripts --test run_cli --test interop_cli`; `run_cli` modules `load::`, `html::`, `action::` cover `load`, HTML reports and the GitHub Action); acceptance `cargo test -p sendrook-cli --features acceptance --test acceptance_m5a` (`m5b::` for runner, `send --format json`, `--trust`, exit codes; `m6a::` for `load`, `--reporter html`, the action; `m7a::` for request kinds).
