# Flow: monitors (scheduled collection runs)

A monitor is a collection run on a schedule while the app is open: `Monitor { id, workspace_id, root, name, target, target_path, environment, schedule, notify, enabled, mute_until_ms }` saved in user settings (`UserSettings.monitors`). One loop in the app (`app/src-tauri/src/monitors.rs`, `Scheduler` on `AppState.monitors`) runs the monitors of **every** workspace, whether a window shows that workspace or not. Each run goes through the same `Engine::run_collection` as the Runner ([run-collection.md](run-collection.md)), is recorded in the run history (store `run` table, [../modules/storage.md](../modules/storage.md#run-history-runsrs)) and, when it fails, alerts. Types: [../modules/model.md](../modules/model.md#monitors--run-history-monitorrs). Engine side: [../modules/engine.md](../modules/engine.md#saved-per-workspace-entries-settingsrs-run-history). Shell side: [../modules/app.md](../modules/app.md#monitor-scheduler-monitorsrs). UI: [../modules/ui.md](../modules/ui.md#load-test-window).

```mermaid
sequenceDiagram
  participant UI as MonitorSheet (loadtest window)
  participant C as monitor_save (commands/monitor.rs)
  participant E as Engine (saved.rs / monitor.rs)
  participant S as Scheduler (monitors.rs)
  participant ST as History (run table)
  participant W as windows
  UI->>C: monitor_save(monitor)
  C->>E: save_monitor: require_name, schedule::validate, (workspace_id, root) of the caller → upsert into UserSettings.monitors
  C->>S: changed → reload(all monitors of settings, now) → wake
  C-->>W: settings://changed (every window)
  loop start(app): fire_due(now) → sleep until min(next) (≤ MAX_SLEEP_MS), wake or stop
    S->>S: take_due: enabled, not running, next ≤ now → running = true, earliest first
    S->>E: engine_of(root) (registry.open; a root gone from disk fails like opening it)
    E->>E: run_monitor: monitor_summary → monitor_options (environment, UntrustedScripts::Ask) → run_collection
    E->>ST: record_monitor_run → insert_monitor_run (insert_run + list_runs → streak)
    S-->>W: monitor://ran {monitor_id, run} (every window)
    alt failed && notify && not muted
      S-->>W: monitor://failed {monitor_id, run_id, name, error} to alert_target only
      S->>S: no window focused → Notifier::notify(title, body) (OS notification)
    end
    S->>S: running = false, next = next_fire(schedule, now)
  end
```

## Steps
1. **Save** (`MonitorSheet` → `monitor_save` / `monitor_delete`): `MonitorEngine::save_monitor` (`sendrook-monitor`, implemented for `Engine`) checks the name (`saved.name_required`) and the schedule (`schedule::validate` → `monitor.schedule_invalid {value}`), then stamps the caller's `(workspace_id, root)` over whatever the payload carried and `upsert`s it (an id another scope holds gets a new `Id`). `delete_monitor` / `mute_monitor` only touch an entry of the caller's scope (`saved.not_found` otherwise). The scope (`in_scope`) also adopts entries with the same workspace id whose stored root no longer exists on disk, so a moved workspace keeps its monitors; saving one rewrites its `root` to the current root (the scheduler then opens the new root). Every change goes through `edit_settings` (retries on `StaleRevision`), then `changed`: `Scheduler::reload(all monitors, now)` + `settings://changed` to every window. `settings_set` from the Settings window reloads the scheduler too.
2. **Schedule** (`crates/monitor/src/schedule.rs`, re-exported as `sendrook_monitor::{next_fire, next_fire_in, validate, MAX_INTERVAL_MINUTES}`): `Schedule::Interval { minutes }` (1..=`MAX_INTERVAL_MINUTES` 1440) or `Schedule::Cron { expr }` (five fields, no seconds or year, `croner`). `next_fire(s, after)` = `next_fire_in(s, after, &chrono::Local)`: interval = `after + minutes`, cron = first occurrence strictly after `after` in local time.
3. **Reload** (`Scheduler::reload`): replaces the entry list. A monitor already scheduled, still enabled, with the same schedule keeps its `next`; a new, re-enabled or rescheduled one gets `next_fire(now)`; a disabled one has `next: None`. `running` survives a reload. At start-up `app_state` loads `idle.all_monitors()` before the loop runs, so monitors fire without any window having opened their workspace.
4. **Tick** (`monitors::start`, spawned in `build_app` setup): `fire_due(app, now_ms())`, then `select!` on `stop` (cancelled by `on_exit`), `wake` (a reload) or `sleep_for(now)` (time to the earliest `next`, clamped to 1 ms..`MAX_SLEEP_MS` 60 s, so a machine waking from sleep fires what is overdue within a minute). Due monitors run one after the other, earliest first; each fires next at `next_fire(schedule, now)` of that tick, so missed fires collapse into one run.
5. **Run** (`Scheduler::run` → `MonitorEngine::run_monitor(m, now)`): the engine of `m.root` from `state.registry.open` (shared with any window showing it). `monitor_options`: the monitor's environment by name or id (`find_environment`; unknown → the run is recorded as an error), `UntrustedScripts::Ask` — a workspace with scripts that was never trusted fails with `workspace.trust_required` instead of asking. The run has no listener (progress channel dropped) and is not cancellable. A root that does not open becomes a failed record through `record_monitor_failure` on the idle engine.
6. **Record** (`record_monitor_run`): `RunRecordSummary { kind: Collection, source: Monitor, monitor_id, target_name (label_in: "Collection › Folder › Request", else target_path), outcome, passed/failed (tests), errors }` + `RunRecordReport::Collection(report)` or the error `Diagnostic`. `outcome`: run error or item error → `Error`, cancelled → `Cancelled`, failed item → `Failed`, else `Passed`. `cause`: first non-2xx status of a failing item, else its error code, else `tests_failed`. `insert_monitor_run` inserts, then reads the monitor's last `STREAK_WINDOW` (200) runs to count `streak` (failed runs in a row, this one included). History off or no data folder → `recorded: false`, `streak` 1 for a failure, and the alert still goes out.
7. **List** (`monitor_list` → `statuses`): each monitor of the window's workspace with its last run (`run_history_list { monitor_id, limit: 1 }`) and `Scheduler::next_of`; with history unavailable or too new (`history.unavailable` / `history.too_new`) the monitors are still listed, with no last run.
8. **Announce**: `monitor://ran` (`MonitorRan { monitor_id, run }`) to every window: the loadtest window's `followMonitorRuns` reloads the sidebar lists (`loadtest.settingsChanged`) and the runs of the monitor shown. An internal `Err` from the engine announces nothing.
9. **Alert** (`Scheduler::alert`, only when `failed && m.notify` and `mute_until_ms` is past): an `EngineError::MonitorFailed { target, environment, cause, streak }` as `ErrorInfo`, its `detail` extended with `has_environment` (`yes`/`no`) and `failed_tests`, so the `monitor-failed` / `monitor-notify-body` messages drop the parentheses without an environment and read `tests_failed` as "N tests failed".
   - **Card**: `monitor://failed` (`MonitorFailed { monitor_id, run_id, name, error }`) to `windows::alert_target` — the main or loadtest window focused last (`Windows.last_focused`), else the first main window by label, else none. UI `startMonitorAlerts` (`App.svelte` and `LoadTestWindow.svelte`) → `notify.error(error, { titleKey: 'monitor-card-title', action: Show Run, secondary: Mute 1 Hour })`.
   - **OS notification**: only when no window of the app has focus (`windows::any_focused`): `Notifier::notify(monitor-notify-title, monitor-notify-body)` translated with `idle.user_lang()`. `OsNotifier` uses `tauri-plugin-notification`.
10. **Show Run** (`monitor_show_run(monitor_id, run_id)`): finds the monitor across every workspace (`saved_monitor` over `all_monitors`), opens its root's engine and `show_in_load_test` with `LoadTestOpen { section: Monitors, monitor_id, run_id }` → the loadtest window of that workspace (created if none) gets `loadtest://open` → `monitorView.openRecord` → `run_history_get` → `RunRecordView`.
11. **Mute 1 Hour** (`monitor_mute(id)`): same cross-workspace lookup, then `mute_saved_monitor(m, now + MUTE_MS)` (1 h) in the monitor's own scope → `changed` (scheduler reload keeps `next`, the scheduler reads `mute_until_ms` from its reloaded copy).

## Want to change X → touch
| Want | Change |
|---|---|
| New schedule kind | `Schedule` (model) → `schedule::validate` + `next_fire_in` → `MonitorSheet` schedule `Segmented` + `monitors.ftl` en + vi |
| New monitor field | `Monitor` (model) → `save_monitor` (if checked) → `Scheduler::reload` if it changes timing → `MonitorSheet` / `MonitorsTable` → regen bindings |
| Another alert channel | `Notifier` impl set by `Scheduler::set_notifier` (tests inject a recording one) |
| Alert wording | `monitor-failed` (`errors.ftl`) for the card, `monitor-notify-title` / `monitor-notify-body` (`monitors.ftl`) for the notification; args come from `MonitorFailed.args()` + the `detail` added in `alert` |
| Who gets the card | `windows::alert_target` + the `Focused(true)` branches of `on_window_event` that set `last_focused` |

## Traps
- Saved monitors are scoped to `(workspace_id, root)` like workspace trust: a copy of the workspace at another root neither lists nor changes them while the original root still exists (see the `in_scope` adoption trap below), and `upsert` gives a colliding id a fresh one. Commands that act on a monitor from an alert (`monitor_mute`, `monitor_show_run`) must look it up across workspaces (`all_monitors`), not through the calling window's engine — the alert may land in a window of another workspace.
- `in_scope` adoption: an entry whose stored root is gone belongs to any root with the same workspace id. Until it is saved again its `root` still names the old path, and the scheduler's `engine_of(root)` records failed runs for it (root missing); saving it from the new root fixes that. A root that is only temporarily unavailable (unmounted volume) is treated as gone too.
- `statuses` must keep swallowing only `HistoryUnavailable` / `HistoryTooNew`: with history off the Monitors table still lists every monitor (no last run); other errors fail `monitor_list`.
- History off must not silence alerts: `record_monitor_run` (`crates/monitor/src/run.rs`) treats a `None` from `Engine::record_run_record` (no store) as "not recorded" and still returns the failed run; never `?` the store error there.
- Monitor methods are not inherent on `Engine` any more: callers need `use sendrook_monitor::MonitorEngine;` (the app's `lib.rs`, `commands/monitor.rs` and `monitors.rs` do).
- The scheduler only knows what `reload` gave it: any code path that writes `UserSettings.monitors` (commands, `settings_set`) must call `Scheduler::reload`, or the change waits for the next restart.
- `fire_due` awaits each run before the next: a slow monitor delays the others of that tick; its `running` flag keeps it from being started twice by a reload.
- Cron is local time (`chrono::Local`); tests use `next_fire_in` with a fixed zone, never `next_fire`.
- `run_history_get` is workspace-scoped (a run of another workspace is `run_history.not_found`): Show Run must open the loadtest window **of the monitor's root**, which `monitor_show_run` does through the registry.
- The monitor and run history commands are granted to loadtest windows (`capabilities/loadtest.json`); main windows only get `monitor_show_run` and `monitor_mute` (the failure card's buttons) and `window_open_load_test`.
- The OS notification goes out only while no app window has focus; under `MockRuntime` tests inject a `Notifier` and control focus.

## Verify
- The crate has no unit tests of its own; engine (the crate is a dev-dependency of the engine tests): `cargo test -p sendrook-engine --test runner -- schedule:: saved:: monitor_run:: run_history:: monitor_codes::`.
- Store: `cargo test -p sendrook-storage --test it history_store::runs::`.
- App: `cargo test -p sendrook-app --test run_ipc monitors::` (`commands`, `scheduler`, `alert`, `fresh`); acceptance `cargo test -p sendrook-app --features acceptance --test acceptance m6b::`.
- UI: `pnpm -C app/ui test src/lib/monitor-alerts src/lib/stores/monitors src/lib/components/monitors` and `pnpm -C app/ui test:acceptance tests/acceptance/m6b`.
- By hand: an OS notification while the app is in the background, and a monitor firing after the machine wakes.
