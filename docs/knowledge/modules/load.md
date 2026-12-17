# sendrook-load (load test)

`crates/load`, layer L5 feature: load tests and saved load tests. Depends on `sendrook-engine` (concrete `Engine`, errors stay `EngineError`), `sendrook-model`, `tokio`, `url`. Nothing in engine depends on it; the app (`commands/load.rs`) and the CLI (`load.rs`) call it. Report files of a load test (`write_load_report`, `load_json`, `load_html`) live in `sendrook-report` ([report.md](report.md)). Whole flow, caps, exit codes: [../flows/load-test.md](../flows/load-test.md). Types: [model.md](model.md#load-tests-loadrs).

## Shape
| File | Owns |
|---|---|
| `lib.rs` | `LoadEngine` (extension trait, `impl LoadEngine for Engine`: `load_plan`, `load_test`, `load_test_blocking`, `load_tests`, `save_load_test`, `delete_load_test`; callers `use sendrook_load::LoadEngine;`), `validate` (caps), `MAX_VUS` 100 / `MAX_RPS` 500 / `MAX_DURATION_MS` 10 min, `DEFAULT_VUS` 10, `DEFAULT_DURATION_MS` 30 s, `MAX_POINTS` 300; re-exports `metrics::*`, `parse::*`, `spec_config` |
| `drive.rs` | `load_plan`, private `prepare_load` (checks before any send) + `Driver` (VU schedule, pacer, in-flight sends, `launch` → `Engine::send_isolated`) + `finished` (one `Sample`), `load_test`, `load_test_blocking` (engine runtime via `Engine::runtime_handle`, `engine.blocking_in_async` inside a runtime), `remote_host` |
| `metrics.rs` | `Metrics` (one `Slot` per second: `record`, `dropped`, `active`, `bucket`, `finish` → `LoadSummary`; more than `MAX_POINTS` seconds merge adjacent seconds), `Sample`, `nearest_rank`, `evaluate_thresholds`, `MAX_ERROR_CODES` 10 |
| `spec.rs` | `spec_config(&LoadSpec) -> LoadConfig` (GUI text fields; `load.invalid {field}`; empty `rps` = unset; `ramp_up` accepts a written zero) |
| `parse.rs` | `parse_duration` (`500ms`, `30s`, `2m`, `1h`, `1m30s`, bare number = seconds; `load.duration_invalid`), `parse_error_rate` (`1`, `1.5`, `2%` in `[0, 100]`; `load.threshold_invalid`) |
| `saved.rs` | saved load tests in `UserSettings.load_tests` through the engine's saved-entry helpers ([engine.md](engine.md#saved-per-workspace-entries-settingsrs-run-history)); save checks the spec with `spec_config` + `validate` |

Engine facade it uses (public API only): `Engine::load_prepare(target, &RunOptions, &ctx)` → `run::LoadPrepared { info, requests, environment, sent, scripted, skipped }` (`select` + `environment` + `prompts` + chain dependencies + script census + skipped kinds, in `run.rs`), `Engine::send_isolated(id, ctx, cancel, jar)` (one VU send), `Engine::{preview_url, fresh_jar, discard, runtime_handle}`, the saved-entry helpers (`Engine::{saved_scope, workspace_of, edit_settings, user_settings}`, `settings::{in_scope, upsert, remove, require_name}`), `run::{diagnostic, stops_run, unix_ms}`, `console_redact::Secrets`, `chart::axis`.

## Behaviour
- **Same send path, other scope:** each VU sends through `Engine::send_isolated` = `run_scoped` with `SendScope { console: false, jar: Some(<the VU's fresh_jar()>), scripts: ScopeScripts::Skip }` — no console entry (`ConsoleStore::unrecorded` still learns secrets), no workspace jar read or saved, no script and no trust gate; `tab: None`, so no history. Assertion rows still run and count as checks.
- **Before the first send** (`prepare_load`, shared by `load_plan` and `load_test`): `validate`, then `Engine::load_prepare`; `scripted` → `load.scripts_skipped` warning; `preview_url` of each `sent` request → `load.remote_target {host}` per non-loopback host (masked with the values the preview read); a `stops_run` error from the preview fails the test.
- **Skipped kinds:** `load_prepare` returns one `run.kind_skipped {kind}` warning per skipped request (`Node::kind_skipped`: WebSocket, SSE, gRPC, MCP, Socket.IO, MQTT, GraphQL subscription); only sendable ones are driven.
- **Saved load tests** (`saved.rs`): name trimmed non-empty (`saved.name_required`), spec through `spec_config` + `validate`; scope rules as for every saved entry.

## Want to change X → touch
| Want | Change |
|---|---|
| New load-test option | `LoadConfig` / `LoadThresholds` (model) → `validate` / `Driver` / `evaluate_thresholds` → `LoadArgs` + `prepare` + `cli-load-*` in `cli.ftl` en + vi ([../flows/load-test.md](../flows/load-test.md)) |
| A new pre-send check that needs the session | extend `Engine::load_prepare` / `LoadPrepared` (engine `run.rs`), never reach into `pub(crate)` engine items |
| GUI text fields | `spec_config` (`spec.rs`) + Load Test window |

## Traps
- `load_test` sleeps in the pacer: a sync caller must use `load_test_blocking` (engine runtime), never poll the future itself.
- A load-test send must keep its own scope (`send_isolated`): a default `SendScope` would write every VU's session cookies into the workspace jar file and fill the console with thousands of entries.
- Load methods are not inherent on `Engine`: callers need `use sendrook_load::LoadEngine;`.

## Verify
`cargo test -p sendrook-engine --test runner load_` and `cargo test -p sendrook-engine --features acceptance --test acceptance_m5a m6a::` (engine tests use this crate as a dev-dependency), CLI `cargo test -p sendrook-cli --test run_cli load`, app `cargo test -p sendrook-app --test run_ipc load`; layer pin: `cargo test -p sendrook-engine --test layering moved_load`.
