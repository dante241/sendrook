# M6 research: engine, CLI and app backend for load test, HTML report, GitHub Action and monitors

## Summary
- **Load test (UC52).** It can run on the same send path, but `Engine::run_collection` is not the right driver. It is sequential, builds a full `RunReport` with one `RunItem` per send, and has no time-based loop. The plan is a new `Engine::load_test` in `crates/engine/src/load.rs`. It would reuse the private `select`/`plan` helpers from `run.rs` and call `Engine::run(id, ctx, cancel.child_token(), None, &mut Ran)` once per send, the same way `send_item` does, so AR-30/AR-134 hold.
- **What blocks that today.** Four pieces of engine-wide state are not isolated per virtual user (VU), and two side effects never switch off:
  1. Every send writes a console entry. The console keeps only 256 entries, so a load test would push out the user's real console entries.
  2. The cookie jar is shared and saved to disk after each send that changes it.
  3. Script writes go to the session overlay; in the app, environment writes go to `local.yaml`.
  4. The chain cache is shared through the session.

  So AR-134 needs a small internal "send scope" parameter on `run`/`send_one`. It must not become a second pipeline.
- **HTML report (UC62).** This is a new `ReportKind::Html` plus a renderer in `report.rs` that takes a `Translator`, following the existing `oauth2::page` pattern. The input `RunReport` is already masked. The existing XML `escape` is also safe for HTML.
- **GitHub Action (UC62).** No CLI binaries are published before M13. The only option that works now is a composite `action.yml` that builds the CLI with `cargo install --git`. Downloading a prebuilt binary has to wait for M13.
- **Scheduled runs (UC63).** This is app-only: tokio tasks in the Tauri process, getting the workspace engine through `WorkspaceRegistry::open`. History needs a new migration in `sendrook-store`. OS notifications need a new plugin (`tauri-plugin-notification`); none is present today.
- **Size.** About 42–50 AC in M5B/M5C granularity. I recommend splitting into **M6A** (engine + CLI + Action) and **M6B** (GUI + monitors).

## Files
- `crates/engine/src/run.rs` — `Engine::run_collection` (sequential loop over iterations × requests; `delay` uses `tokio::select!` with cancel), `send_item` (`run(.., None, ..)`, then `redact_exchange`, scrubbing, `discard(response)`), private `plan`/`select`/`environment`/`gate_scripts`, `run_preflight`, `run_collection_blocking` (refuses inside a runtime), `open_run_path`, `stops_run`.
- `crates/engine/src/send.rs:46-49` — `Ran { secrets, history_id }`.
- `send.rs:234` — `run(id, ctx, cancel, tab, &mut Ran)`, the single send path.
- `send.rs:409-419` — history is recorded only when `tab` is `Some`.
- `send.rs:441-448` — `console.begin(...)` runs for every send, no switch.
- `send.rs:497-504` — `cookies::jar(self)` and `cookies::after_send`.
- `crates/engine/src/console.rs:20-24` — `CONSOLE_MAX_ENTRIES = 256`, 8 MiB budget; `changed()` evicts the oldest entry and broadcasts a revision on every change.
- `crates/engine/src/cookies.rs:174` — `jar()`: one jar per engine, loaded from `data_dir`.
- `cookies.rs:204` — `after_send`: saves the jar to disk and announces `CookiesChanged` whenever the jar changed.
- `crates/engine/src/scripts.rs:296` — `apply_writes`: collection and global writes go to `Session.script_vars`. Environment writes go to `local.yaml` or the secret store, unless `SharedOptions.script_writes_in_memory` is set (`lib.rs:113`; only the CLI sets it).
- `crates/engine/src/vars.rs:367` — `ScriptOverlay`.
- `crates/engine/src/lib.rs:254` — `session: Arc<Mutex<Option<Session>>>`, locked several times per send.
- `crates/engine/src/trust.rs:102` — `gate()`: a trusted workspace always runs scripts. No caller can force scripts off.
- `crates/http/src/connect.rs:325` — `TcpStream::connect` on every send. There is no connection pool or keep-alive reuse in `crates/http` (searched for pool/keep-alive/reuse).
- `crates/engine/src/report.rs` — `write_run_report(report, kind, path)` matches `Junit|Json`; `escape`/`attr` (XML escape, drops control characters); `run_junit`; `run_json` (`sendrook.run/1`); `default_report_path` (matches `kind` to `xml|json`).
- `crates/model/src/run.rs:245` — `ReportKind { Junit, Json }` (specta).
- `crates/model/src/run.rs:60` — `RunOptions`.
- `crates/model/src/run.rs:137` — `RunReport`.
- `crates/model/src/response.rs:17` — `Timing { dns, connect, tls, ttfb, download, total }` in µs.
- `crates/engine/src/oauth2.rs:675-700` — `page()`: HTML rendered by the engine with `Translator::new(lang)` and `negotiate` for `<html lang>`. `user_lang(engine)` (settings language, else `sys_locale`) is private and reusable.
- `crates/cli/src/run.rs` — `RunArgs`, `Reporter { Junit, Json }` (`--reporter` takes a comma list), `--reporter-{junit,json}-export`, `write_reports`, `EXIT_FAILED=1` / `EXIT_ERROR=2` / `EXIT_CANCELLED=130`, `REPORTS_DIR="sendrook-reports"`.
- `crates/cli/src/main.rs` — `Command::{Init, Send, Run, Import, Export}`, `cli_engine` (no `data_dir`, so no history and an in-memory cookie jar; `script_writes_in_memory: true`), `cancel_on_ctrlc`. `crates/cli/tests/no_hardcoded.rs` blocks letters in print macros.
- `app/src-tauri/src/commands/run.rs` — `run_start`/`Run::finish` (spawns `run_collection`, forwards `run://<id>`), `run_export(kind, path?)` → `write_report` → `report::write_run_report`. The last report lives in `Windows.runs[label].last`.
- `app/src-tauri/src/lib.rs:30` — `AppState { registry, idle, settings_path, data_dir, windows }`.
- `app/src-tauri/src/lib.rs:427` — `on_exit`.
- `crates/engine/src/sessions.rs:32` — `WorkspaceRegistry::open(root)`: one engine per root, held weakly. Holding the `Arc` keeps the session alive.
- `crates/store/src/schema.rs` — `MIGRATIONS` (v1 `entry` + FTS5, v2 tests/logs columns); append-only, versioned by `user_version`.
- `crates/store/src/history.rs` — `History::{open, memory, insert, list, get, body, delete, clear, prune, stats, count, backup_to}`; one `Mutex<Connection>`, sync only. Only the engine uses it (`layering.rs`).
- Root `Cargo.toml:82-86` — Tauri plugins are only `dialog` and `opener`. `deny.toml` allows MIT, Apache-2.0, BSD, ISC, Zlib, MPL-2.0, CC0, Unicode, CDLA. `jiff` and `chrono` are already in `Cargo.lock` transitively.
- `.github/workflows/ci.yml` — test (3 OS), msrv 1.98, deny. There is no release workflow and no `action.yml`.
- Design:
  - `docs/design/sendrook-ui/source/LoadTest.dc.html`:
    - config row: Virtual users / Target req/s / Duration / Ramp-up (defaults 50, 200, 2m, 30s);
    - "Target is not localhost" badge;
    - summary cards p50 / p95 / p99 / Throughput / Errors;
    - "Export HTML Report" button;
    - sidebar sections Load tests / Monitors / Reports;
    - Monitors table (Monitor, Runs, Schedule `0 2 * * *` / "Every 15 min", Last run, Next, Notify), with the note "Run while Sendrook is open, or with cron + sendrook run".
  - `UpdateAbout.dc.html:22` — "Monitor failed: Health check" notification.
  - `UI-HANDOFF.md:235` — `routes/LoadTest.svelte`.

## Architecture: how the pieces connect
`CLI load/run` or app command → engine `load_test`/`run_collection` → `Engine::run` → `send_one` → `sendrook_http::send`. Progress goes over `mpsc` (AR-52), then to the CLI printer or a `load://<id>` / `run://<id>` window event. Reports are rendered in the engine (`report.rs`); the CLI and app only write the files. The store is reached only through the engine. The scheduler lives in the app crate and calls `registry.open(root)`, then `run_collection`, then records the run in the store through the engine, then notifies.

## Report

### 1. Load test on the shared send path
**Driver.** New `Engine::load_test(target, LoadOptions, progress: mpsc::Sender<LoadEvent>, cancel) -> Result<LoadReport, EngineError>`, plus a `_blocking` wrapper because the CLI has no reactor (same trap as `run_collection_blocking`).

- **Plan.** Reuse `select(&s, target, &opts)` and `environment()` from `run.rs`; make them `pub(crate)` or move them into a shared `plan.rs`. Also reuse the trust gate (`gate_scripts`) and `run_preflight` for prompt variables. A prompt mid-run would fail every send, so it must be caught before start.
- **VUs.** Spawn N tasks on the engine runtime. VU *i* starts at `ramp_up * i / N`, giving a linear ramp. Each VU loops over the plan's requests in order; one pass is one iteration. `SendContext.iteration = Some(IterationInfo{index, count})` with a per-VU counter. Data rows are optional: row `vu % rows`.
- **Target RPS.** One pacer task runs `tokio::time::interval(1s/rps)` with `MissedTickBehavior::Skip` and hands permits to VUs over a channel. When every VU is busy, a missed tick counts as `dropped`, like k6's arrival-rate "dropped_iterations". With no RPS, VUs send back to back (closed model). Duration ends with `select!` on `sleep(duration)` or `cancel.cancelled()`.
- **Cancellation (AR-34).** A child token per send. Duration end is a soft stop: no new sends, in-flight sends finish. User cancel is a hard stop: cancel tokens, `report.cancelled = true`. A cancelled send is not counted, as in `send_item`.
- **History.** `tab: None` keeps load sends out of history (already true).
- **What `run` does today that load cannot accept:**

  | State | Today | Needed for load (and monitors) |
  |---|---|---|
  | Console | `console.begin`/`finish` on every send (`send.rs:441-448`); it also reads up to a 16 KiB body prefix per send | `console: false` → skip the entry. Errors still come back to the caller |
  | Cookie jar | one engine jar, saved to disk on change + `cookies://changed` (`cookies.rs:204`) | a fresh in-memory `CookieJar` per VU, never saved |
  | Script writes | `Session.script_vars` (shared, visible to the user's later GUI sends); app env writes go to `local.yaml` / keychain | per-load overlay, or force scripts off (see Quyết định mở Q2) |
  | Script gate | `gate()` always runs scripts in a trusted workspace (`trust.rs:102`) | an option to force `Skip`. Assertion rows still evaluate, since they are not scripts |
  | Chain cache | `Session.chain`, shared | acceptable to share (read-mostly); document it |

  Recommended shape: a `pub(crate) struct SendScope { console: bool, jar: Option<Arc<CookieJar>>, overlay: Option<…>, force_skip_scripts: bool }`. `run` would take `&SendScope` in place of `tab`, or alongside it, with defaults for the existing callers. This keeps one pipeline; it is the only send-path refactor M6 needs, and `send_item`/`send_json`/`execute` all pass the default.
- **Isolation per VU.** Cookies: separate per VU. Script locals: already reset per send. Collection/global/env writes: per-load overlay (shared by all VUs of the test), or scripts off. OAuth2 tokens and secrets: shared, single-flight (`oauth2` state), which is fine. Session mutex: short sync sections per send. Contention at 50 VUs is not a correctness problem.
- **Transport limit.** There is no keep-alive or connection pool (`connect.rs:325`), so every request opens a new TCP and TLS connection. The p50/p95/p99 figures will include connect + TLS. Report `connect` and `tls` medians separately, and document it in the result. Adding a pool would change `sendrook-http`; that is out of scope (Q5).
- **Metrics with no new dependencies.** The sample is `response.timing.total` (µs), which excludes script time. Store `u32` µs samples in a `Vec` per 1-second bucket. At bucket close, sort and compute p50/p95/p99, count, errors, active VUs; emit `LoadEvent::Tick{second, requests, errors, p50_us, p95_us, p99_us, vus}`. Overall percentiles come from merging all samples once at the end. This is exact and deterministic in tests. Memory at the caps (for example 1 000 rps × 30 min = 1.8 M samples × 4 B ≈ 7 MB) is acceptable.
  - Alternatives: an in-house log-linear histogram (~60 lines, ~1 % error, constant memory), or the `hdrhistogram` crate (MIT/Apache-2.0, allowed by `deny.toml`; with `default-features = false` it avoids flate2/nom). No new dependency is needed.
  - Outputs: throughput = requests / elapsed; error rate = (transport errors + status ≥ 400? — **Q4**) / requests; plus a status histogram, an error-code histogram, and per-request breakdown rows.
- **Caps and non-localhost warning (AR-134).** Constants in the engine, for example `LOAD_MAX_VUS = 100`, `LOAD_MAX_RPS = 500`, `LOAD_MAX_DURATION = 10 min`. Exceeding one returns `Err load.limit_exceeded {field, max}`; whether an override exists is Q3. Values 0 are invalid (`load.invalid`).
  - Remote check: resolve each planned request's URL host. Use the first send's `sent.url`, or better a preflight interpolation via the same resolve as `run_preflight`. If the host is not `localhost`, `*.localhost`, `127.0.0.0/8` or `::1`, add the warning `load.remote_target {host}` to `LoadPlan`/`LoadReport.warnings`. The CLI prints it on stderr; the GUI shows the badge before Start (artboard). It warns, it does not block.
- **JSON export.** `report::load_json(&LoadReport)` with `"schema": "sendrook.load/1"`. Contents: options, target, environment, started/finished, duration, totals {requests, errors, error_rate, rps, dropped}, latency {min, mean, p50, p90, p95, p99, max}, status/error-code maps, per-request rows, buckets[], warnings, tests {passed, failed} from assertion rows, cancelled.
  - URLs: use the stored template (`Node.url` masked with `console_redact::url`), never the resolved wire URL.
  - Error `Diagnostic`s: scrub with `Secrets::of(&ran.secrets)`, as in `send_item`.
- **CLI surface.** `sendrook load <path> --vus N --rps N --duration 2m --ramp-up 30s [--env] [--folder] [--data] [--trust] [--format human|json] [--reporter json,html] [--reporter-json-export F] [--reporter-html-export F]`.
  - Durations need a small parser (`30s|2m|1h`) or the `humantime` crate (MIT/Apache).
  - Human mode prints one line per second (`cli-load-tick`) and a summary, with all text from `cli.ftl` per the `no_hardcoded` guard.
  - Exit codes, proposed: 0 finished · 1 threshold or failed assertions (Q4) · 2 setup error / cap exceeded / report write failure · 130 cancelled.
- **Model types (specta).** `LoadOptions`, `LoadReport`, `LoadBucket`, `LoadEvent`, `LoadProgress`. Add a `ReportKind::Html` variant; `Json` is reused, with the load JSON going through the same `write_*` writer pattern.

### 2. HTML report
- **Renderers.** `report::run_html(&RunReport, &Translator, lang) -> String` and `report::load_html(&LoadReport, &Translator, lang)`. One file, no external assets: inline `<style>` with `prefers-color-scheme`, inline SVG charts (latency p50/p95/p99 polylines over buckets, downsampled to ≤ 300 points; a pass/fail bar for runs), `<details>` per iteration and item, and no JS (or tiny inline JS only if filtering is wanted).
- **Write path.** `write_run_report(report, kind, path)` must gain a language or `&Translator` argument. Callers to change: CLI `write_reports` (pass `t`) and app `write_report` (pass `user_lang(engine)`; make `oauth2::user_lang` `pub(crate)` and move it to `settings.rs`).
- **Other code changes.**
  - `default_report_path`: map `Html` to `.html`.
  - CLI: add `Reporter::Html` and `--reporter-html-export`.
  - Runner GUI: Export ▾ gains HTML. This undoes M5C D6: remove the `,html` fidelity mask `phase:"M6"` and add `html` to the `ciCommand` line from M5C AC-20.
- **Escaping.** Reuse `escape` (`report.rs:72`): `& < > " '` plus control-character drop, so every user string is safe in text and in quoted attributes. Never insert user text into `<style>` or `<script>`.
- **Masking (AR-33/AR-83).** `RunReport` is already masked. That covers `sent`, headers, tests, logs and errors (`send_item` + `redact_exchange`), and it has no bodies (M5B D35). The HTML must not add data beyond what the JSON has. Note: `iteration.data` (data-file rows) appears as-is in JSON today, so keep the same parity or mask it (Q7).
- **i18n.** Add `locales/{en,vi}/report.ftl` with `report-…` keys; parity tests cover them. Since `no_hardcoded` only scans the CLI, add a test that the HTML template contains no literal English outside `.ftl` (for example, render with a `vi` Translator and assert no `en` labels). Number and date formatting has no `Intl` in Rust: use ISO UTC timestamps and ms values.

### 3. GitHub Action
- **Location.** Root `action.yml`, used as `uses: sendrook/sendrook@<ref>`. This works for the Marketplace even in a monorepo. The alternative is `.github/actions/run/action.yml` (not listable on the Marketplace).
- **Feasible now.** A composite action:
  1. `dtolnay/rust-toolchain@stable` and `Swatinem/rust-cache`;
  2. `cargo install --locked --git https://github.com/sendrook/sendrook --rev ${{ github.action_ref }} sendrook-cli` (bin `sendrook`). This works because `include_str!` of `locales/` sees the full git checkout. crates.io is impossible per the i18n trap;
  3. `sendrook run ${{inputs.path}} --env … --reporter junit,json,html`;
  4. write `$GITHUB_STEP_SUMMARY` from the JSON with `jq` (preinstalled on hosted runners);
  5. `actions/upload-artifact` for the HTML;
  6. exit with the run's exit code.
  
  Inputs: `path`, `env`, `trust`, `args`, `sendrook-version` / `sendrook-path` (skip the build when a binary is given).
- **Cost.** A cold `cargo install` of engine + QuickJS + rustls takes several minutes; rust-cache makes it acceptable.
- **CI self-test.** A job in `ci.yml` with `uses: ./` against a fixture workspace plus a local server (the `shop-api` fixture of the M5A/M5B acceptance suites).
- **NEEDS-CONFIRM / deferred:**
  - Is `github.com/sendrook/sendrook` public with tags? `cargo install --git` needs that.
  - Prebuilt binary download is deferred to M13.
  - PR comment posting needs `pull-requests: write` and a token (optional input; Q8).
  - A real Marketplace run cannot be verified in local tests; mark it as a manual AC.

### 4. Scheduled runs (local monitor)
- **Scheduler.** New module `app/src-tauri/src/monitors.rs`, started in app setup and stopped with the process (`on_exit`). One tokio task per enabled monitor. Each task:
  1. computes the next fire time against wall-clock `SystemTime`, sleeping at most 60 s at a time so laptop sleep/wake is noticed (tokio `Instant` stops during sleep on macOS);
  2. `registry.open(root)`;
  3. `run_collection(target, RunOptions{environment, untrusted_scripts: Ask/Skip, ..})`;
  4. records the run;
  5. on failure (`totals.failed + errors > 0` or `report.error`), notifies.

  Overlapping fires are skipped. Missed fires while the app was closed or asleep are not caught up (Q11).
- **Schedule format.** The artboard shows both cron and intervals. Options:
  - a. intervals only;
  - b. intervals + 5-field cron in local time. Hand-written matcher (~150 lines) plus timezone from `jiff` (in `Cargo.lock`; license "Unlicense OR MIT" passes via MIT), or the `croner` crate (MIT).
- **Persistence of monitor definitions** (Q9):
  - A. `UserSettings.monitors` in app `settings.json` (per machine, visible at startup for every workspace, fits "while app open", follows the `trusted_workspaces` precedent of root + id);
  - B. `.sendrook/local.yaml` (`LocalState`, per checkout; the scheduler would still need a list of roots);
  - C. a shared workspace file `monitors.yaml` (team-shared, but a schedule on one laptop is odd);
  - D. a store table.
  
  **Recommendation: A**, with the target as `RunTarget` id plus `target_path` (`RunPlan.target_path`) as a fallback.
- **Run history.** Append migration `MIGRATIONS[2]` with a `run` table:
  - `id`, `workspace_id`, `kind` (`collection|load`), `source` (`runner|monitor|load`), `monitor_id`, `target_name`, `environment_name`, `started_unix_ms`, `duration_us`, `outcome`, totals columns, `report_json` (masked `RunReport` / `LoadReport`);
  - index `(workspace_id, started DESC)` and `(monitor_id, started DESC)`.
  
  Store API: `History::{insert_run, list_runs, get_run, delete_runs, prune_runs}`. Engine wrappers `run_history_*`, then thin app commands `run_history_*` (AR-61). Retention options: keep N per monitor, or reuse `history.max_days` (Q10). CLI runs have no `data_dir`, so they record nothing.
- **Failure notification.**
  - OS: add `tauri-plugin-notification` (MIT/Apache-2.0), called from Rust only. No frontend capability is needed, which keeps AR-84. macOS asks for permission and needs a bundled app: NEEDS-CONFIRM manual check in a release build.
  - In-app: `monitor://changed` event, status-bar/toast, and the "Monitor failed: <name>" card from UpdateAbout.
- **Background-run gotchas** (no user to ask):
  - Trust: `Ask` → `workspace.trust_required`, which is recorded as a failed run and notified. Alternatively use `Skip`.
  - Prompt variables and a locked secret store: `stops_run` → failure.
  - Session drafts: `current()` makes a monitor send the user's unsaved drafts when the workspace is open (Q12).
- **Cron path.** Document `sendrook run <path> --env … --reporter junit,json,html` in crontab / launchd / Task Scheduler. It needs `SENDROOK_SECRET_STORE` / `SENDROOK_SECRETS_PASSPHRASE` for the file store, and `--trust` for scripts.

### 5. Size and phase split
| UC | Main pieces | AC (M5B/M5C granularity) | Files |
|---|---|---|---|
| UC52 engine + CLI | `SendScope` refactor, `load.rs` (VUs, pacer, ramp, cancel), metrics, caps + remote warning, `LoadReport`/`load_json`, `sendrook load`, exit codes, i18n codes | 10–12 | engine send/run/load/report/error, model `load.rs`, cli `load.rs`, ftl ×4, tests |
| UC52 GUI | LoadTest route: config bar, live chart, cards, export JSON/HTML, saved load tests, fidelity + responsive | 7–9 | app `commands/load.rs`, capabilities, UI route + store, bindings |
| UC62 | `run_html` + `load_html`, `ReportKind::Html`, CLI reporter, Runner Export HTML (undo D6), `report.ftl`, `action.yml` + CI self-test + docs | 8–10 | report.rs, model, cli run.rs, app run.rs, UI runner, `action.yml`, `ci.yml` |
| UC63 | schedule model + persistence, cron/interval matcher, scheduler, store migration + run-history API, notification plugin, Monitors table + New Monitor dialog + history list, cron docs | 11–14 | store schema/history, engine run_history, app `monitors.rs`, `commands/monitor.rs`, Cargo (plugin), UI |
| Cross-cutting | i18n parity/codes, quality gate (`deny` with new crates), layering | 3 | — |
| **Total** | | **≈ 42–50** | |

**Recommendation: split, following the M5B/M5C precedent.**
- **M6A-automation-cli:** UC52 engine + `sendrook load` + JSON; UC62 HTML renderers + `--reporter html` + GitHub Action; the store `run` table + engine run-history API (no consumer yet besides tests). About 22–25 AC. Demo: `sendrook load … --vus 50` gives `load.html` with a p95 chart; CI posts the HTML.
- **M6B-automation-gui:** LoadTest route, Runner HTML export, monitors (scheduler, persistence, notifications, history UI), fidelity `LoadTest`/`UpdateAbout`. About 20–25 AC. Demo: a monitor fails and a notification appears.
- If the user wants only two deliverables, the UC split (M6A = UC52 + UC62, M6B = UC63) is uneven, because GUI load test work lands in M6A.

## Quyết định mở (open decisions)
1. **How load test isolates VU state.**
   - a. Internal `SendScope` (console off, per-VU in-memory jar, overlay per load test, forced script skip) passed to `Engine::run`.
   - b. A separate `Engine` per load test. This does not isolate the console (it is in `EngineShared`), and two engines on one workspace both save the same cookie file.
   - c. Accept shared state.
   - **Recommend a:** one pipeline (AR-30/AR-134), smallest blast radius.
2. **Scripts under load.**
   - a. Off (assertion rows still count as checks; warning `load.scripts_skipped`).
   - b. On, with writes in a load-scoped overlay.
   - **Recommend a for M6:** QuickJS pool queueing and `local.yaml`/keychain writes make b risky. Revisit if users ask.
3. **Caps.**
   - a. Hard engine constants, error when exceeded.
   - b. Defaults overridable with `--no-limits` / a setting.
   - **Recommend b** with the defaults VU 100 / RPS 500 / 10 min. AR-134 says "default" caps; the remote-target warning stays in either case.
4. **Error rate and exit code of `load`.**
   - What counts as an error: transport errors only, or also status ≥ 400 and failed assertion rows?
   - Thresholds (`--max-error-rate`, `--p95-max`): include them?
   - **Recommend:** error = transport error OR failed assertion row; status alone does not count. Add the two optional thresholds so CI can fail with exit 1. Otherwise exit 0.
5. **Keep-alive.** Latency includes connect + TLS on every request because `sendrook-http` has no pool. Document it and expose connect/TLS medians (recommended), or add pooling (an `http` crate change, out of M6 scope).
6. **Load metrics storage.** Exact samples per bucket (recommended: no dependency, deterministic tests, a few MB at the caps), an in-house log-linear histogram, or `hdrhistogram`.
7. **HTML content.** Show data-file rows (`iteration.data`) like the JSON does, or hide them? **Recommend parity with JSON** and no bodies (M5B D35).
8. **GitHub Action home and install.**
   - Home: root `action.yml` (recommended, Marketplace-listable) vs. `.github/actions/run`.
   - Install: `cargo install --git` now; binary download in M13.
   - Post results: step summary + artifact (recommended), with PR comments as optional input. NEEDS-CONFIRM that the repo is public.
9. **Where monitor definitions persist.** `UserSettings.monitors` (recommended), `local.yaml`, a workspace file, or a store table. Also: where load-test presets ("Checkout spike") persist. Recommend the same place, or v1 without presets, listing recent load runs from the run history instead.
10. **Run-history retention.** Separate limit (for example the last 100 runs per monitor and 30 days) vs. reusing `history.max_days`/`max_entries`. **Recommend separate**, so run reports do not push out request history.
11. **Schedule semantics.** Cron + intervals (recommended, because the artboard shows both) vs. intervals only. Local timezone via `jiff`/`croner`. No catch-up for missed fires. Skip a fire while the previous run is still going.
12. **What a monitor sends and how trust works.**
    - Drafts: send the open workspace's drafts (same as the Runner), or saved files only (needs a "saved-only" flag through `current()`)?
    - Trust: untrusted workspace → `Ask` fails and notifies (recommended), or `Skip` runs silently without scripts?
    - **Recommend:** drafts are acceptable, with a note in the Monitor dialog; trust uses `Ask`.
13. **OS notification.** Add `tauri-plugin-notification`, called from Rust only (recommended; needs a manual macOS check in a bundled build), vs. in-app toast only.