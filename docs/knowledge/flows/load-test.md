# Flow: load test

`LoadEngine::load_test(target, LoadOptions, progress, cancel) -> Result<LoadReport, EngineError>` (crate `sendrook-load`, `crates/load/src/drive.rs`; the `LoadEngine` trait is implemented for `Engine`, so callers `use sendrook_load::LoadEngine` and call `engine.load_test(..)`) has virtual users (VUs) send the requests of a run target over and over for a fixed time and sums latencies, statuses and errors per second. Every send goes through the same `run_scoped` path as a single send ([send-request.md](send-request.md)), with a scope that keeps it out of the console, the workspace cookie jar and scripts. Callers: CLI `sendrook load` (`crates/cli/src/load.rs`, through `load_test_blocking`) and the app's Load Test window (`commands/load.rs`, `load_start` on the async runtime; see [GUI path](#gui-path-load-test-window)). Types: [modules/model.md](../modules/model.md#load-tests-loadrs). Engine side: [modules/engine.md](../modules/engine.md#load-test-engine-facade). CLI shape: [modules/cli.md](../modules/cli.md).

```mermaid
sequenceDiagram
  participant CLI as sendrook load (cli/src/load.rs)
  participant T as std thread (scope)
  participant E as load_test (sendrook-load, engine runtime)
  participant D as Driver::run
  participant S as Engine::send_isolated → run_scoped (send.rs)
  CLI->>CLI: cancel_on_ctrlc() first
  CLI->>E: prepare: parse_duration / parse_error_rate → LoadConfig + LoadThresholds → cli_engine(path/sendrook.yaml) → open_run_path → secret_unlock_blocking? → find_environment_blocking(--env) → read_env_file(--env-file) → SendContext{UntrustedScripts::Skip}
  CLI->>T: spawn load_test_blocking(target, options, progress, cancel)
  T->>E: handle.block_on(load_test)
  E->>E: prepare_load: validate (caps) → Engine::load_prepare (select + environment + prompts + scripts + skipped kinds) → preview_url per request (remote hosts) → LoadPlan + warnings
  E-->>CLI: LoadEvent::Started{requests, warnings} (warnings on stderr)
  E->>D: Driver::new: VU start times (ramp-up), pacer rate, one SendScope per VU
  loop until duration (or cancel / stopping error)
    D->>D: join VUs whose start time passed → idle queue
    D->>S: permit due + idle VU → send_isolated(id, ctx, child token, VU jar) (no console, scripts skipped)
    D->>D: permit due, no idle VU → dropped
    S-->>D: Done{vu, result, secrets} → finished → Metrics::record
    D-->>CLI: LoadEvent::Tick(bucket) once per second (human: cli-load-tick line)
  end
  D->>D: drain in-flight sends (not on cancel) → last ticks
  E->>E: Metrics::finish → totals, buckets, errors_by_code; evaluate_thresholds; chart::axis
  E-->>CLI: LoadEvent::Completed{totals, cancelled}; Ok(LoadReport)
  CLI->>CLI: print_summary (human) or load_json (json) → error[code] if report.error → write_reports → exit code
```

## Steps
1. **Arguments** (`LoadArgs`): `--vus` (default `DEFAULT_VUS` 10), `--rps`, `--duration` (30s), `--ramp-up` (0s), `--no-limits`, `--max-error-rate`, `--max-p95`, `--folder`, `--env`, `--var`, `--env-file`, `--reporter json,html`, `--reporter-{json,html}-export`, `--format`. Durations use `parse_duration` (`500ms`, `30s`, `2m`, `1h`, `1m30s`, a bare number = seconds; units largest first, each once; zero refused → `load.duration_invalid`); `ramp_up_ms` lets a zero (`0s`, `0ms`, `0`) through. `--max-error-rate` via `parse_error_rate` (`1`, `1.5`, `2%`, in `[0, 100]` → else `load.threshold_invalid`). No `--trust`, no `--data`, no iterations.
2. **Checks before any send** (`prepare_load`, also behind `LoadEngine::load_plan`), each an `Err` → exit 2 with nothing sent:
   - `validate(&LoadConfig)` in the order vus, rps, duration, ramp-up: `vus == 0`, `rps == Some(0)`, `duration_ms == 0`, `ramp_up_ms > duration_ms` → `load.invalid {field}`; then, unless `no_limits`, the caps `MAX_VUS` 100, `MAX_RPS` 500, `MAX_DURATION_MS` 10 min → `load.cap_exceeded {field, max}`.
   - Target + `--folder` filter + environment: the runner's `select` / `environment` (`run.folder_not_found`, `env.not_found`, …), then `prompts` → `template.prompt_required` (a load test cannot ask).
   - `has_scripts` (any script block on a request, its folders or collection) → warning `load.scripts_skipped`.
   - `preview_url` of each request (interpolated non-strict, secrets filled, nothing sent): a `stops_run` error (strict, prompt, locked secret) fails here; other errors show later at the send. Each distinct host that is not loopback (`remote_host`: not `localhost`, `*.localhost`, `127.0.0.0/8`, `::1`) → warning `load.remote_target {host}`.
   - WebSocket, SSE, gRPC, MCP and Socket.IO requests and GraphQL subscriptions (`kind: graphql_subscription`) in the target: one `run.kind_skipped {kind}` warning each; the driver only sends the rest (`sendable`).
   - `LoadPlan.requests` keep the saved URL template with secrets masked (`console_redact::url`).
3. **VUs and ramp-up** (`Driver::new`): VU `i` starts at `ramp_up_ms · i / vus` ms (starts at or after the end are dropped). Each VU sends the plan's requests in order, round after round (`next_request`), one at a time.
4. **Pacer**: `rate` = `--rps`, else `MAX_RPS` when limits apply, else none. With a rate, permit `k` is due at `k / rate` s and only before the end (`permit_due`); each due permit takes the first idle VU or, with none idle, counts as `dropped` (not a request, not an error). Without a rate (`--no-limits` and no `--rps`), every idle VU sends again at once.
5. **Each send** (`launch`): `run_scoped(id, ctx, cancel.child_token(), None, &scopes[vu], ..)` with `SendScope { console: false, jar: Some(cookies::fresh_jar()), scripts: ScopeScripts::Skip }` — no console entry (`ConsoleStore::unrecorded` still learns secrets), the VU's own in-memory jar, no scripts and no trust gate, no history (`tab: None`). Chained dependencies and assertion rows still run.
6. **Sample** (`finished`): a completed send → latency `timing.total`, connect/TLS times, status class; a failed assertion is an error with its `reason.code` (else `assert.mismatch`); passed/failed rows add to `checks_passed` / `checks_failed`; the response is discarded. A send error → sample without latency, error = its code (connection refused, timeout, … do not stop the test). A `stops_run` error (strict, prompt, locked secret) sets `report.error` (scrubbed), stops new sends and ends the test once in-flight sends finish. A cancelled send is not counted.
7. **End**: at `duration_ms` no new send starts; sends in flight are awaited (elapsed = max(duration, last finish)). Cancel (Ctrl-C) breaks at once and drops in-flight sends (their child tokens cancel); `report.cancelled`. Remaining seconds get their `Tick` so every second up to `elapsed_ms` has one.
8. **Metrics** (`load/metrics.rs`): one `Slot` per second; `Tick` buckets are 1000 ms wide, `vus` = VUs started by the end of that second. `Metrics::finish`: totals (`error_rate` = errors / requests in percent, `rps` = requests / elapsed), percentiles by `nearest_rank` over all latencies, `errors_by_code` (count desc, at most `MAX_ERROR_CODES` 10), `connect_p50_us` / `tls_p50_us`; more than `MAX_POINTS` (300) seconds merge adjacent seconds into wider buckets with recomputed percentiles. `evaluate_thresholds`: error rate (%) then p95 (ms), `passed = actual <= limit`. `chart::axis(max p99 in ms, elapsed_ms)` gives the HTML chart scales.
9. **Output** (CLI): human mode prints a `cli-load-tick` line per second, then `print_summary` (`cli-load-summary-requests|errors|latency|dropped`, one `cli-load-threshold-*` line per threshold); `--format json` prints only `report::load_json` (`sendrook.load/1`). Warnings always go to stderr; `report.error` as `error[<code>]` on stderr.
10. **Reports** (`write_reports` → `report::write_load_report(report, kind, path, t)`): JSON when `--reporter json` or `--reporter-json-export`, HTML likewise (`load_html`, labelled in the `--lang` language); default `report::default_load_report_path("sendrook-reports", target name, started_unix_ms, kind)` = `<slug>-load-<YYYYMMDD-HHMMSS UTC>.{json,html}`; written after cancel too. `--reporter junit` is a clap usage error; the engine refuses `ReportKind::Junit` with `report.unsupported`. Write failure → `error[cli.io]`, exit 2.
11. **Exit** (`EXIT_*` in `cli/src/load.rs`): 130 cancelled (wins, even over a failed threshold) · 2 setup `Err`, `report.error` or a report write failure · 1 a threshold failed · 0 otherwise — request errors alone never fail a load test without `--max-error-rate`. Clap usage errors are 2.

## GUI path (Load Test window)
Window shell: [../modules/app.md](../modules/app.md#load-test-window). UI: [../modules/ui.md](../modules/ui.md#load-test-window).
1. **Open**: palette / Request menu `load-test` ("Load Test…"), palette `monitors`, or sidebar context entry `ctx-load-test` → `window_open_load_test(LoadTestOpen { target, section, monitor_id, run_id })` → `windows::open_load_test`: one `loadtest-<ULID>` window per engine (an open one gets `loadtest://open` + focus), page `index.html?view=loadtest&section=load|monitors[&target=…][&monitor=…][&run=…]`.
2. **Setup**: the UI keeps the fields as typed text (`LoadSpec { vus, rps, duration, ramp_up, environment }`) and, 300 ms after the last edit (`CHECK_DELAY_MS`), calls `load_check(target, spec)` → `load_options` (`load::spec_config`: fields parsed in the order vus, rps, duration, ramp-up, each failure `load.invalid {field}`; empty `rps` = unset; `ramp_up` accepts a written zero; `no_limits` always `false`, so the caps apply) → `LoadEngine::load_plan`. The plan's warnings (`load.remote_target`) show in the setup bar; the error marks its field. No thresholds and no `--folder` from the GUI.
3. **Start**: the UI listens on `load://<run_id>` **first**, then `load_start(run_id, target, spec)`: `check_tab(run_id)` → `Load::reserve` (`AppState::reserve_load`, one load per window, `load.busy`) → `prepare` (same `load_options` + `load_plan`; any `Err` frees the slot and returns before any event) → spawn `Load::finish`.
4. **Progress** (`Load::finish`): `LoadEngine::load_test` on a spawned task; every `LoadEvent` goes out as `LoadProgress::Event { event, axis }` with `chart::axis(largest p99 so far, configured duration)`, targeted at the calling window. At the end: `record_load_run(&report)` (run history row `kind: Load, source: Load`; a failure to record is ignored), `end_load` keeps the report as the window's last, then `LoadProgress::Completed(report)`; an engine error → `Failed(ErrorInfo)`. Stop = `load_cancel` (the run still ends with `Completed { cancelled }`).
5. **Export / reports**: `load_report_name(kind)` and `load_export(kind, path?)` on the window's last report (`load.no_report` without one), named like the CLI (`default_load_report_path` → `<slug>-load-<YYYYMMDD-HHMMSS>.{json,html}`), default folder `<root>/sendrook-reports` (`REPORTS_DIR`), HTML in the user's language. The sidebar's Reports list is `load_report_list` (`*.html` files directly in that folder, newest first, links and folders skipped); `load_report_open(name)` opens one through the OS (a name with a separator or `..` → `workspace.path_outside`; not an existing `.html` file → `saved.not_found`).
6. **Saved load tests**: `load_test_save(SavedLoadTest)` / `load_test_delete(id)` / `load_test_list` → `LoadEngine::save_load_test` (name required, spec must parse and pass `validate`), stored in `UserSettings.load_tests` scoped to `(workspace_id, root)`, then `settings://changed` to every window.

## Want to change X → touch
| Want | Change |
|---|---|
| New load option | `LoadConfig` (model) → `validate` (+ cap) → `Driver` → `LoadArgs` + `prepare` + `cli-load-*` help en + vi; GUI: `LoadSpec` + `spec_config` + `SETUP_FIELDS` / `LoadSetupBar` + `loadtest.ftl` |
| New threshold | `LoadThresholds` + `LoadThresholdKind` (model) → `evaluate_thresholds` → CLI flag + `cli-load-threshold-*` → `load_html` thresholds table |
| New per-second measure | `Slot` + `Slot::bucket` / `add` in `crates/load/src/metrics.rs` → `LoadBucket` (model) → `load_charts` / `load_tables` in `crates/report/src/html.rs` |
| New pre-send warning | `prepare_load` → code in `WARNING_CODES` + `errors.ftl` en + vi |

## Traps
- Session cookies of a load test are never written to the workspace cookie jar file: each VU has its own `fresh_jar` (`SendScope.jar`), so `cookies::after_send` is skipped, the Cookies sheet never sees them, and a VU starts without the workspace's saved cookies. A `/login` in the plan only logs in that VU.
- Scripts never run (`ScopeScripts::Skip`), whatever the trust list says; a request that needs a pre-request script to set a variable sends with the variable unresolved. Assertion rows are the only checks.
- `load_test` sleeps on tokio timers (pacer, ticks): a sync caller must use `load_test_blocking` on its own thread (the CLI's `block_on` has no reactor); it refuses to run inside a runtime (`engine.blocking_in_async`).
- `ramp_up_ms` exists because `parse_duration` refuses zero; reuse it (not `parse_duration`) for any option whose default is zero.
- `cargo test -p sendrook-i18n` (parity over the new `report.ftl` and `cli-load-*` keys) must run with only `CARGO_TARGET_DIR`; with `CARGO_BUILD_BUILD_DIR` set its scratch probe sees the real locale set and two parity tests fail ([modules/i18n.md](../modules/i18n.md#traps)).
- `remote_host` only warns: a load test against a remote host still runs.
- GUI: keep every user-answerable check in `Load::prepare` (it runs before the spawn); a failure after it only reaches the UI as `LoadProgress::Failed`. `reserve_load` must happen before the first `.await`, and every early `Err` must call `end_load`, or the window stays `load.busy`.
- GUI: the window's load slot (`Windows.loads`) is per label and dropped by `release`; closing the window cancels a running load. The last report lives only in memory — Export after closing the window has nothing to write.
- GUI: a prompt variable cannot be answered in a load test either; `load_check` / `load_start` return `template.prompt_required`.

## Verify
- Engine (`sendrook-load` and `sendrook-report` have no unit tests; they are dev-dependencies of the engine tests): `cargo test -p sendrook-engine --test runner -- load_plan:: load_drive:: load_scope:: load_metrics:: load_parse:: load_codes:: load_report:: report_html:: chart_axis::`.
- CLI: `cargo test -p sendrook-cli --test run_cli load::` (black-box `sendrook load` on the `load-api` fixture: ticks, summary, warnings, caps, exit 0/1/2/130, `--format json`, reports).
- Acceptance: `cargo test -p sendrook-engine --features acceptance --test acceptance_m5a m6a::`, same for `sendrook-cli`; model serde: `cargo test -p sendrook-model --test model_serde`.
- GUI: `cargo test -p sendrook-engine --test runner load_spec::`; `cargo test -p sendrook-app --test run_ipc -- load:: loadtest_window::`; `cargo test -p sendrook-app --features acceptance --test acceptance_m5a m6b::`; UI `pnpm -C app/ui test src/lib/components/loadtest src/lib/stores/loadtest src/lib/ui/line-chart src/lib/ui/chart-scale` and `pnpm -C app/ui test:acceptance tests/acceptance/m6b`.
