# sendrook-monitor

`crates/monitor`, layer L5 feature: saved monitors, their schedules, and one monitor run with its run-history record. Depends on `sendrook-engine` (concrete `Engine`, errors stay `EngineError`), `sendrook-model`, `croner` + `chrono`. Nothing in engine depends on it; only the app uses it (`monitors.rs` scheduler, `commands/monitor.rs`). Whole flow: [../flows/monitors.md](../flows/monitors.md). Model types: [model.md](model.md) (`Monitor`, `Schedule`, `RunRecord*`).

## Shape
| File | Owns |
|---|---|
| `lib.rs` | `MonitorEngine` (extension trait, `impl MonitorEngine for Engine`: `monitors`, `all_monitors`, `save_monitor`, `delete_monitor`, `mute_monitor`, `mute_saved_monitor`, `run_monitor`, `record_monitor_failure`); re-exports `MonitorRun` and the schedule functions. Callers write `use sendrook_monitor::MonitorEngine;` and call `engine.run_monitor(..)` as before |
| `saved.rs` | monitors in `UserSettings.monitors`, scoped to `(workspace_id, root)` through the engine's public settings helpers (`Engine::{saved_scope, workspace_of, edit_settings}`, `settings::{in_scope, is, upsert, remove, require_name, not_found}`, `impl Scoped for Monitor` in engine `settings.rs`); `mute_in` |
| `schedule.rs` | `validate` (`monitor.schedule_invalid {value}`), `next_fire` (machine local zone), `next_fire_in(s, after, tz)`, `MAX_INTERVAL_MINUTES` 1440; cron via `croner` (five fields) |
| `run.rs` | `MonitorRun { summary, recorded, failed, streak, cause }`, `run_monitor`, `record_monitor_failure`, `monitor_summary`, `monitor_options`, `record_monitor_run`, `outcome`, `cause` (`tests_failed`) |

The engine keeps what other crates share: saved-entry scoping (`settings.rs`, see [engine.md](engine.md#saved-per-workspace-entries-settingsrs-run-history)), the run history (`history/runs.rs`: `Engine::{record_run_record, run_history_list, run_history_get}`), `Engine::target_label` (`run.rs`), the `monitor.*` / `saved.*` error codes (`error.rs`).

## Behaviour
- **Save** (`save_monitor`): name trimmed non-empty (`saved.name_required`), schedule through `schedule::validate`, then `upsert` in the current scope (writes stamp `workspace_of()`, never the payload's `workspace_id` / `root`).
- **Run** (`run_monitor(m, now)`): `monitor_summary` (fresh `Id::monotonic`, `source: Monitor`, outcome `Error` until the run says otherwise) → `monitor_options` (environment by name/id, `UntrustedScripts::Ask`) → `Engine::run_collection` with a dropped progress channel and its own `CancellationToken` → summary fields from the `RunReport` → `record_monitor_run`. `record_monitor_failure(m, error, now)` records a run that could not start (root missing). `Err` only on an internal error.
- **Recording:** `record_monitor_run` → `Engine::record_run_record(record, now)`: `Some(streak)` when stored (`insert_run`, then the streak = the monitor's newest runs until the first `Passed`, over `STREAK_WINDOW` rows) → `recorded: true`; `None` (no data folder, history off) → `recorded: false`, `streak` = 1 if failed. History off still alerts.
- **Mute:** `mute_monitor(id, until)` in the current scope; `mute_saved_monitor(m, until)` by the monitor's own scope (the alert path, any workspace).

## Want to change X → touch
| Want | Change |
|---|---|
| New monitor field | `Monitor` (model) → `save_monitor` checks → the scheduler in app `monitors.rs` → Monitors UI |
| New schedule form | `Schedule` (model) → `schedule::{validate, next_fire_in}` |
| What a run records | `run.rs` (`monitor_summary`, `outcome`, `cause`) → `RunRecordSummary` (model) → storage `runs.rs` ([storage.md](storage.md#run-history-runsrs)) |
| A new engine need | a public method on `Engine` (facade), never a `pub(crate)` reach-in |

## Traps
- `next_fire` reads the machine's local zone; tests must use `next_fire_in` with a fixed zone.
- `record_monitor_run` must not propagate a run-store error: with history off the run is still returned (`recorded: false`) so the scheduler alerts.
- Never look a monitor up by id alone across scopes except for the alert path (`all_monitors`, `mute_saved_monitor`).
- Monitor methods are not inherent on `Engine` any more: a caller needs `use sendrook_monitor::MonitorEngine;` (and the crate as a dependency) to call `engine.run_monitor(..)`.

## Verify
`cargo test -p sendrook-engine --test runner monitor` and `cargo test -p sendrook-engine --features acceptance --test acceptance_m5a m6b::` (engine tests use this crate as a dev-dependency), app `cargo test -p sendrook-app --test run_ipc monitors`; layer pin: `cargo test -p sendrook-engine --test layering moved_monitor`.
