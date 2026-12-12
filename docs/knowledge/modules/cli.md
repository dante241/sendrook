# sendrook-cli

`crates/cli`: the `sendrook` binary (clap). A thin caller of `sendrook-engine` + `sendrook-model` only (`crates/engine/tests/layering.rs`); no tokio of its own. Every human string comes from `locales/<lang>/cli.ftl` (errors from `errors.ftl`) through `Translator` ([i18n.md](i18n.md)). Send pipeline: [../flows/send-request.md](../flows/send-request.md#cli-sendrook-send); runner: [../flows/run-collection.md](../flows/run-collection.md).

## Shape
| File | Owns |
|---|---|
| `main.rs` | `Cli` / `Command::{Init, Send, Run, Import, Export}`, `SendArgs` / `ImportArgs` / `ExportArgs`, `Format::{Human, Json}` (`--format`, shared with `run`), `command` (help texts set from `cli.ftl` with `mut_arg`), `language` (`--lang` > `LC_ALL` > `LANG` > `en`, read before parsing), `Failure` + its exit mapping in `main`, `block_on` (hand-written poller for `import`/`export`), `cancel_on_ctrlc`, `cli_engine`, `send` / `send_context` / `send_failed` / `failure_diagnostic` / `save_cookie_jar`, `secret_options` / `secret_store` / `keychain`, `settings_path`, `write_private`, `print_warnings`, `print_tests` / `test_line`, `write_response`, `print_timing` |
| `run.rs` | `RunArgs`, `Reporter::{Junit, Json}`, `run` (event loop + exit), `prepare` (engine + `RunOptions` + target), `setup_error`, `print_item`, `summary`, `write_reports` (each file through engine `report::write_run_report`; `run.report_write` → `error[cli.io]`), `REPORTS_DIR` (`sendrook-reports`), `EVENT_BUFFER`, `EXIT_FAILED` / `EXIT_ERROR` / `EXIT_CANCELLED` |

- **Engine setup** (`cli_engine(path, ca_cert_paths)`, shared by `send` and `run`): `EngineShared::new(SharedOptions { secret_store, settings_path: settings_path(), script_writes_in_memory: true, network: ProxyMode::Env + CA paths, .. })`, no `data_dir` (no history, cookie jar in memory) → `Engine::with_shared`; returns the passphrase to unlock with once the workspace is open (`secret_unlock_blocking`).
- **Environment variables:** `SENDROOK_DATA_DIR` (folder of `settings.json`: trust list, same file as the app; default `default_data_dir(APP_IDENTIFIER)`), `SENDROOK_SECRET_STORE` (`os` | `file` | `none`), `SENDROOK_SECRETS_PASSPHRASE`. Details in [../flows/send-request.md](../flows/send-request.md#cli-sendrook-send).
- **Scripts:** `send` and `run` use `UntrustedScripts::Skip`; `--trust` switches that one invocation to `UntrustedScripts::Run` and never writes `trusted_workspaces`. `init` trusts the workspace it creates.
- **Cancel:** `cancel_on_ctrlc()` installs the `ctrlc` handler and returns the `CancellationToken`; it is the first call of `send` and `run`.
- **JSON output:** documents are built in the engine (`sendrook_engine::report`: `send_json_blocking`, `send_error_json(_blocking)`, `set_send_error`, `run_json`, `run_error_json`, `run_junit`); the CLI only prints them with `writeln!` + flush.

## Exit codes
| Command | 0 | 1 | 2 | 130 |
|---|---|---|---|---|
| `send` (human) | done, warnings and failed tests included | engine error (`error[<code>]`), `cli.io`, `cli.cookie_jar` | clap usage | Ctrl-C |
| `send --format json` | document without `error` | document with `error` (`Failure::Reported`, nothing more on stderr) | clap usage | `cancelled: true` |
| `run` | all passed | only failed tests | setup error, item error, `report.error`, report write failure, clap usage | cancelled (wins) |
| `import` | done | engine error, or `Failure::ImportIncomplete` (some source unreadable / nothing importable) | clap usage | — |

`run` returns its `ExitCode` directly from `run::run`; every other command goes through `Failure` in `main`.

## Want to change X → touch
| Want | Change |
|---|---|
| New flag on `send` | `SendArgs` field → `mut_arg` help + `cli-send-*` in `cli.ftl` en + vi → `send_context` (`SendContext`) |
| New flag on `run` | `RunArgs` field → `mut_arg` in the `run` subcommand + `cli-run-*` en + vi → `prepare` (`RunOptions`) |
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
`cargo test -p sendrook-cli` (`--test cli --test lang --test no_hardcoded --test vars_cli --test auth_net_cli --test send_scripts --test run_cli --test interop_cli`); acceptance `cargo test -p sendrook-cli --features acceptance --test acceptance_m5a` (`m5b::` for runner, `send --format json`, `--trust`, exit codes).
