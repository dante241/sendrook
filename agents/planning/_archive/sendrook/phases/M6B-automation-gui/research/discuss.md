# M6 discuss — split verdict, decisions, NEEDS-CONFIRM

Inputs: `research/scout-engine.md`, `research/scout-ui.md`, ROADMAP (M6 line, contracts, M5 split precedent 2026-12-12), REQUIREMENTS UC52/UC62/UC63, ARCHITECTURE AR-30/33/50–62/80–85/110–123/134, M5C-CONTEXT D1/D2/D4/D6/D10/D30/D45/D52.
Autonomous mode: every decision below is `(auto-decided via discuss)`; the user reviews afterwards.

## 1. Phase split verdict: **split into M6A → M6B**

The scouts estimate about 42–50 AC at M5B/M5C granularity. That is above the ~40 AC ceiling the user set when splitting M5, so M6 is split. The cut follows the M5B/M5C precedent: the engine and CLI ship first, then the GUI. UC52 is split the same way UC20 was: engine and CLI in M6A, GUI in M6B. Two changes from the scout proposal:
- **Runner "Export ▾ HTML report" moves into M6A.** It is the GUI half of UC62 and it undoes M5C D6. It is about one AC, and keeping it in M6A means M6A closes UC62 completely.
- **The store `run` table moves to M6B.** Its only consumer is monitors and load-run history. Shipping it in M6A would be an API with no caller.

| Phase | UC | Est. AC | Depends on | Goal | Demo |
|---|---|---|---|---|---|
| **M6A-automation-cli** | UC52 (engine + CLI + JSON/HTML report), UC62 (whole: HTML run/load report, `--reporter html`, Runner Export HTML, GitHub Action) | ≈ 24 | M5B, M5C (Runner export, `write_run_report`) | One shared send path drives N VUs (AR-134). Self-contained HTML reports for runs and load tests. A composite GitHub Action that runs `sendrook run` and posts the results | `sendrook load api/orders --vus 50 --rps 200 --duration 2m --reporter html` → `load.html` with a p50/p95/p99 chart. The CI self-test job uses `uses: ./`, writes a step summary and uploads the HTML artifact |
| **M6B-automation-gui** | UC52 (GUI), UC63 | ≈ 22 | M6A, M4B (`sendrook-store`) | LoadTest window from the artboard (light/dark), saved load tests, monitors (scheduler, history, notifications) | Run "Checkout spike" at 50 VU in the window and watch the live chart. Then the "Health check" monitor fails and both the OS notification and the in-app card "Monitor failed" appear; **Show Run** opens the run |

New ROADMAP lines (they replace the `[~] M6-automation-perf` line; a split entry goes into the Phase log as for M5):
```
- [~] **M6A-automation-cli** — `Engine::load_test` trên đường gửi chung (VU/RPS/thời lượng/ramp-up, trần mặc định + cảnh báo đích không phải localhost), `sendrook load` + report JSON `sendrook.load/1`, report HTML tự chứa cho run và load (`--reporter html`, Export ▾ HTML trong Runner), GitHub Action composite `action.yml`. *Demo: `sendrook load` 50 VU ra `load.html` có biểu đồ p95; job CI `uses: ./` đăng step summary + artifact HTML.* · cần: M5B, M5C · UC: UC52 (engine + CLI), UC62
- [ ] **M6B-automation-gui** — Cửa sổ LoadTest (artboard LoadTest, light/dark), load test đã lưu, monitor chạy theo lịch khi app mở (cron/khoảng), lịch sử chạy trong `sendrook-store`, thông báo OS + thẻ trong app khi fail. *Demo: chạy "Checkout spike" xem biểu đồ sống; monitor "Health check" fail → thông báo, Show Run mở lần chạy.* · cần: M6A, M4B · UC: UC52 (GUI), UC63
```
Phase log line: `- 2026-12-13 tách **M6-automation-perf** → M6A-automation-cli (UC52 engine+CLI, UC62) → M6B-automation-gui (UC52 GUI, UC63) — auto-decided via discuss (≈42–50 AC > ~40, theo tiền lệ M5; scout phases/M6-automation-perf/research/).`
Dependency graph: `M5B ─→ M5C ─→ M6A ─→ M6B (cần M4B)`. M12 is unaffected.

## 2. Decisions — M6A (plan now)

- **D1 — How does a load test isolate each VU's state?** → Add an internal `pub(crate) struct SendScope { console: bool, jar: Option<Arc<CookieJar>>, scripts: ScopeScripts }` and pass it to `Engine::run`/`send_one`. Existing callers (`send_item`, `send_json`, `execute`, chain) pass `SendScope::default()`, which keeps today's behaviour. Under load:
  - console off;
  - one fresh in-memory jar per VU, never saved, no `cookies://changed`;
  - scripts forced to `Skip`;
  - `tab: None`, so no history;
  - chain cache, OAuth2 tokens and secrets stay shared (read-mostly, single-flight).

  Reason: this keeps one pipeline (AR-30/AR-134). A second `Engine` would neither isolate the console nor avoid both engines saving one cookie file. (auto-decided via discuss)
- **D2 — Do scripts run under load?** → No. Pre-request and post-response scripts are skipped. Assertion rows (M5C) still run and count as checks. If the plan contains any script, the report gets the `Diagnostic` `load.scripts_skipped`, and the CLI prints it to stderr. No `--trust` is needed for `load`. Reason: a QuickJS pool that queues under N VUs, plus `local.yaml`/keychain writes from scripts, would distort latency and mutate user state. Revisit if users ask. (auto-decided via discuss)
- **D3 — Caps, override, and the remote warning.**
  - **Default caps:** VU ≤ 100, RPS ≤ 500, duration ≤ 10 min, ramp-up ≤ duration. Exceeding any of them is error `load.cap_exceeded {field, max}`.
  - **CLI override:** `--no-limits` lifts the three caps. Ramp-up ≤ duration and VU ≥ 1 still apply.
  - **GUI:** no override. Fields show `.err` messages at the cap.
  - **Remote target:** if the resolved host is not loopback (`localhost`, `127.0.0.0/8`, `::1`), the engine emits `Diagnostic load.remote_target {host}`. It warns and never blocks.

  Reason: AR-134 calls for "default" caps plus a warning, and CI soak tests need an explicit way out. The values go to user review (NEEDS-CONFIRM). (auto-decided via discuss)
- **D4 — Driver and pacing.**
  - **Entry points:** `Engine::load_test(target: RunTarget, LoadOptions, progress: mpsc::Sender<LoadEvent>, cancel) -> Result<LoadReport, EngineError>`, plus `load_test_blocking` for the CLI.
  - **Shared code with the runner:** reuse `select`/`environment`/`gate_scripts`/`run_preflight`, moved to `pub(crate)`. A prompt variable or a locked secret store is a setup error before start.
  - **VUs:** VU *i* starts at `ramp_up·i/N` and loops over the plan's requests in order.
  - **Pacer:** one task, `interval(1s/rate)` with `MissedTickBehavior::Skip`, hands out permits. `rate = --rps`, or the RPS cap when `--rps` is omitted and limits are on. A tick that finds every VU busy counts as `dropped`. With no `--rps` and `--no-limits`, the model is closed (back to back).
  - **Stopping:** reaching the duration is a soft stop: no new sends, in-flight sends finish. Cancel is a hard stop: `cancelled = true`, exit 130.
  - **Data files:** no `--data` in v1, because UC52 does not ask for it.

  Reason: k6 arrival-rate semantics, and the cap always bounds the real request rate. (auto-decided via discuss)
- **D5 — What is an error, and the exit codes of `load`.**
  - **Error:** transport or setup error per send (any `EngineError`/`HttpError` code), OR at least one failed assertion row. An HTTP status alone does not count, because users assert on status.
  - **Thresholds (optional):** `--max-error-rate <pct>` (e.g. `1` or `1%`) and `--max-p95 <duration>`.
  - **Exit codes:**
    - 0 = finished, no threshold breached. A load test is not a correctness gate on its own.
    - 1 = a threshold was breached.
    - 2 = setup error, cap exceeded, or report write failure.
    - 130 = cancelled.

  The thresholds and their verdict are recorded in `LoadReport.thresholds`. Reason: this matches `run` (0/1/2/130) and lets CI fail on purpose without failing on noise. (auto-decided via discuss)
- **D6 — Metrics: algorithm and dependencies.**
  - **Samples:** exact latency samples, `Vec<u32>` in µs, per 1 s bucket. Percentiles use nearest-rank on the sorted samples, per bucket and overall. Each bucket also holds count, errors, dropped and status-class counts.
  - **No new crate.** About 4 B per request, so about 1.2 MB at the caps.
  - **Report size:** the report keeps buckets downsampled to ≤ 300 points, merged from the samples, not by averaging percentiles. Raw samples are dropped after the summary is computed.
  - **Breakdowns:** connect and TLS medians are reported separately, because `sendrook-http` has no keep-alive pool. Latency therefore includes connect + TLS on every send, and the docs and report footnote say so.
  - **Error breakdown:** the top 10 error codes with counts. Codes only, no messages or bodies, so AR-33/AR-83 hold.

  Reason: deterministic tests, no dependency, honest numbers. Pooling would be an `http` crate change outside M6. (auto-decided via discuss)
- **D7 — Model and JSON.**
  - **specta types** in `sendrook_model::load`: `LoadOptions {vus, rps: Option, duration_ms, ramp_up_ms, environment, no_limits, thresholds}`, `LoadReport {schema:"sendrook.load/1", target, environment, started_unix_ms, duration_ms, totals{requests, errors, dropped, rps, p50,p95,p99,min,max (µs)}, connect_p50, tls_p50, buckets, errors_by_code, thresholds, warnings, cancelled, axis: ChartAxis}` and `LoadEvent::{Started, Tick(LoadBucket), Completed}`, with one `Tick` per second (AR-52).
  - **JSON:** `report::load_json` writes the file. `ReportKind` gains `Html`. Load JSON reuses `Json` through a `LoadReport` overload of the writer.

  Reason: the same shape as `sendrook.run/1`, and M6B binds these types directly. (auto-decided via discuss)
- **D8 — CLI surface and duration parsing.** `sendrook load <path>` takes the following flags:

  | Flag | Default / note |
  |---|---|
  | `--folder <name>` | same as `run` |
  | `--env <name>`, `--var`, `--env-file` | same global flags as `run` |
  | `--vus N` | 10 |
  | `--rps N` | none |
  | `--duration D` | `30s` |
  | `--ramp-up D` | `0s` |
  | `--no-limits` | see D3 |
  | `--max-error-rate P`, `--max-p95 D` | see D5 |
  | `--reporter json,html` | |
  | `--reporter-{json,html}-export <file>` | default `sendrook-reports/<slug>-load-<UTC>.{json,html}` |
  | `--format json` | `sendrook.load/1` on stdout |

  - **Human output:** one `cli-load-tick` line per second, then a summary. All text comes from `cli.ftl`, and the `no_hardcoded` guard applies.
  - **Durations:** parsed by the engine's `load::parse_duration`, which the GUI also calls through the command. It accepts `<int>(ms|s|m|h)`, compounds such as `1m30s`, and a bare integer as seconds. Zero or overflow gives `load.duration_invalid`.

  Reason: one parser for the CLI and the GUI (AR-04). (auto-decided via discuss)
- **D9 — HTML renderer.**
  - **API:** `report::{run_html(&RunReport, &Translator), load_html(&LoadReport, &Translator)}`. Strings are built by hand in Rust; there is no template engine dependency.
  - **One file, no assets:** an inline `<style>` with `prefers-color-scheme`, a `<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'">`, no JS, and `<details>` per iteration/item.
  - **Charts:** inline SVG.
    - Run report: pass/fail bar plus per-item latency.
    - Load report: a latency p50/p95/p99 chart plus throughput and error-rate charts. That is more than the artboard, which is fine.
  - **Escaping:** every user string goes through the existing `escape`/`attr` (`& < > " '` plus control characters dropped). User text never goes inside `<style>`, an SVG attribute without quotes, or a URL. Links are not clickable.
  - **Masking:** the content matches the JSON exactly (already masked, no bodies, M5B D35). `iteration.data` is shown as the JSON shows it.
  - **Timestamps:** ISO UTC; numbers in ms.

  Reason: self-contained and safe to open from a CI artifact. AR-83 holds because the HTML adds nothing the JSON lacks. (auto-decided via discuss)
- **D10 — HTML i18n.**
  - **Keys:** new `locales/{en,vi}/report.ftl` with `report-*` keys, covered by the parity test (AR-123).
  - **Language:** `write_run_report(report, kind, path, &Translator)` gets the translator. The CLI passes its own `t`. The app passes `user_lang(engine)`, which moves from `oauth2.rs` to `settings.rs` as `pub(crate)`. `<html lang>` comes from `negotiate`.
  - **Guard test:** rendering with `vi` must contain no `en` label from `report.ftl`.

  Reason: AR-120/121. The `oauth2::page` precedent already exists. (auto-decided via discuss)
- **D11 — Undo M5C D6 in M6A.**
  - Runner `Export ▾` gains "HTML report" (third item, `run_report_name(Html)` → `.html`), and the M5C AC-25 tests are updated to three items.
  - `ci-hint.ts` emits `--reporter junit,json,html`.
  - CLI `Reporter::Html` + `--reporter-html-export`; `default_report_path` maps `Html` → `html`.
  - Remove the `,html` mask `phase:"M6"` from `screens.json`. `runner-light/dark` must still pass D45 without it.

  Reason: D6 hid HTML only until M6. A leftover mask would be a lie. (auto-decided via discuss)
- **D12 — GitHub Action: feasibility before M13.**
  - **Location and type:** root `action.yml`, a composite action.
  - **Steps:** `dtolnay/rust-toolchain@stable` + `Swatinem/rust-cache`, then `cargo install --locked --path "$GITHUB_ACTION_PATH/crates/cli"`. The action checkout is the full repo at the ref, so `locales/` is present and this works for both `uses: ./` and `uses: <owner>/sendrook@ref`. Install is skipped when the `sendrook-path` input is set.
  - **Run:** `sendrook run "$path" --env … --reporter junit,json,html $args`.
  - **Posting results:** `$GITHUB_STEP_SUMMARY` gets a Markdown table built from the run JSON by `action/summary.sh` (bash + `jq`). `actions/upload-artifact` uploads `sendrook-reports/`. The action exits with the run's code.
  - **Inputs:** `path`, `env`, `trust`, `args`, `working-directory`, `sendrook-path`, `artifact-name`.
  - **Outputs:** `exit-code`, `report-dir`.
  - **Verification:**
    - a CI self-test job in `ci.yml` (`uses: ./` against the `shop-api` fixture + local server);
    - local AC: `actionlint` (or a YAML/schema test) plus `summary.sh` run on fixture JSON, with its output asserted.
  - **Out of scope:**
    - PR comments: dropped, because they need `pull-requests: write` and a token; the step summary covers "đăng kết quả".
    - Prebuilt-binary download and Marketplace publish: M13.

  Reason: `cargo install --git`/crates.io is impossible or slow (i18n trap). `--path` from the action checkout needs neither a public tag nor a release. (auto-decided via discuss)
- **D13 — Shared chart axis.** A pure engine helper `chart::axis(max_value, duration_ms) -> ChartAxis {y_max, y_ticks, x_ticks}` picks a 1-2-5 "nice" maximum, 4 y-ticks and m:ss x-ticks. It is embedded in `LoadReport.axis` and used by `load_html` now and by the M6B `LineChart`. Reason: one source for the UI and HTML axes (AR-04), unit-tested in Rust. (auto-decided via discuss)
- **D14 — Load reports in the app (M6A boundary).** M6A adds no IPC for load. `load_*` commands, `load://<id>` events and the window are M6B. M6A's app change is only the Runner HTML export (D11). Reason: no consumer-less IPC (AR-61 thin wrappers arrive with their UI). (auto-decided via discuss)

## 3. Decisions — M6B (fixed now; plan later)

- **D15 — Window choice.**
  - **Window:** `WindowKind::LoadTest`, label `loadtest-<ULID>`, one per workspace engine (same rules as Runner M5C D2/D10/D49). Size 1280×800, minimum 900×560. `?view=loadtest` mounts `LoadTestWindow.svelte`.
  - **Entry points:** palette "Load Test…" and "Monitors…" (same window, the second selects the Monitors section), the sidebar context menu on a request/folder/collection, and Request menu → "Load Test…".
  - **Capability:** `capabilities/loadtest.json`.

  Reason: the artboard is a top-level window with its own sidebar. There is no router. (auto-decided via discuss)
- **D16 — Load IPC.**
  - **Commands:** `load_start(run_id, target, LoadSpec{vus, rps, duration, ramp_up as text, environment})` (Rust parses with D8 and validates caps with D3; errors carry `{field}` for `.err`), `load_cancel`, `load_export(kind: Json|Html, path?)`, `load_report_name(kind)`.
  - **Events:** `load://<run_id>` carries `LoadEvent`.
  - **State:** the last report is kept in `Windows.loads[label].last` (M5C D4 pattern). A second start while running returns `load.busy`.

  Reason: the Runner pattern is proven. (auto-decided via discuss)
- **D17 — Running and idle states (artboard departures).**
  - Running: Start becomes Stop (`.btn` danger), the subtitle shows "running m:ss / m:ss", and the chart and stats update from `Tick`.
  - Idle: an `Empty` state before the first run.
  - Export: one `Export ▾` (HTML report / JSON results) replaces the single "Export HTML Report" button. That button region gets a fidelity mask with `phase:"D17"`.
  - Setup bar: an environment `PopUp`. The toolbar subtitle shows target kind + name + environment.

  Reason: UC52 requires JSON export, and the Runner keeps the same idiom. (auto-decided via discuss)
- **D18 — Persistence of saved load tests and monitors.**
  - **Where:** `UserSettings.load_tests` and `UserSettings.monitors` in app `settings.json`. Both are per machine and keyed by workspace id + root, the same way as `trusted_workspaces`.
  - **Load test:** `{id, name, target_id, target_path, environment, vus, rps, duration, ramp_up}`.
  - **Monitor:** `{id, name, target_id, target_path, environment, schedule, notify, enabled, mute_until_ms}`.
  - **Sidebar:**
    - "Load tests" lists the saved tests.
    - "Monitors" lists the monitors of this workspace.
    - "Reports" lists `*.html` files in `<root>/sendrook-reports/`, listed through the engine and opened with `plugin-opener`.

  Reason: a schedule belongs to a machine, and "Run while Sendrook is open" means the app, not a git-shared workspace file. No `format_version` bump, no new persistence path. (auto-decided via discuss)
- **D19 — Scheduler.**
  - **Where it runs:** `app/src-tauri/src/monitors.rs`. It starts in setup and stops in `on_exit`. There is one tokio task per enabled monitor; it is rebuilt on `settings://changed`.
  - **Timing:** wall-clock next-fire time, sleeping ≤ 60 s at a time to survive sleep/wake. Missed fires are not caught up. A fire is skipped while the previous run is still going.
  - **A fire:** `registry.open(root)` (the `Arc` is dropped after the run) → `run_collection(target, RunOptions{environment, scripts: Ask})`. Drafts are used as in the Runner (M5C D1), and the monitor sheet says so. An untrusted workspace, a prompt variable or a locked secret store gives a failed run, which is recorded and notified.

  Reason: AR-134 (same engine path). The UC text says "while the app is open". (auto-decided via discuss)
- **D20 — Schedule format.**
  - **Kinds:** `Schedule::{Interval{minutes ≥ 1}, Cron{expr}}`. Cron is 5 fields in local time and uses the `croner` crate (MIT; check `deny`) with `chrono` local, which is already in the lock.
  - **Display:** the engine's `schedule::{validate, next_fire, label}` gives the "Next" column and the sidebar's short form.
  - **Sheet input:** a `Segmented` control: "Every N min" or "Cron".

  Reason: the artboard mixes `0 2 * * *` and "Every 15 min". DST-correct next-fire math is not worth hand-writing. (auto-decided via discuss)
- **D21 — Run history table.**
  - **Migration:** `sendrook-store` gets migration v3, table `run(id, workspace_id, kind collection|load, source runner|monitor|load, monitor_id, target_name, environment_name, started_unix_ms, duration_us, outcome, passed, failed, errors, report_json)`, indexed on `(workspace_id, started DESC)` and `(monitor_id, started DESC)`.
  - **API:** `History::{insert_run, list_runs, get_run, prune_runs}` → engine `run_history_*` → IPC `run_history_list/get`.
  - **What is recorded:** monitor runs and GUI load runs. Runner GUI runs are not recorded, because UC63 does not ask.
  - **Retention:** separate from request history: the last 100 runs per monitor/target and 30 days.
  - **UI:** selecting a monitor shows its runs table in the content area (not drawn on the artboard). **Show Run** opens a run's report.

  Reason: run reports must not push out request history. (auto-decided via discuss)
- **D22 — Notifications: plugin and in-app.**
  - **OS notification:** `tauri-plugin-notification`, called from Rust only (no frontend capability, AR-84). Title "Monitor failed: <name>", body with the consecutive-failure count ("returned 500 three times in a row" comes from the history streak). Sent when the app is not focused.
  - **In-app:** always a `notify.error` card with **Show Run** (focus or open the LoadTest window on that run) and **Mute 1 Hour** (sets `mute_until_ms`). This keeps the UpdateAbout copy.

  Reason: desktop action buttons are not portable, so the actions live in the app. (auto-decided via discuss)
- **D23 — Chart rendering and the no-inline-svg rule.**
  - **Component:** `lib/ui/LineChart.svelte`, hand-rolled SVG with `viewBox 800×220` and the default `meet`. Colours come only through `style="stroke: var(--accent|--post|--err)"`. The axis comes from `ChartAxis` (D13); the `points → path` projection lives in `chart-scale.ts` (pure, tested).
  - **Accessibility:** `role="img"` with an i18n aria-label sentence.
  - **Test:** `no-inline-svg.test.ts` gains an explicit allowlist entry for `LineChart.svelte`.
  - **No libraries:** no uPlot or Chart.js.

  Reason: fidelity ≥ 98%/0.95 (D45) is reachable only with SVG that matches the ref, and it has no dependency. (auto-decided via discuss)
- **D24 — Dark variant and fidelity.**
  - **Refs:** `render-refs.sh` gets `VARIANTS['LoadTestDark'] = ('LoadTest','dark=true')`.
  - **Pairs:** `loadtest-light/dark` in `screens.json` (frame auto-detected).
  - **Masks:** native chrome only, plus the `Export ▾` button (D17).
  - **Fixture:** `dev/screens/loadtest.ts` uses the artboard data exactly.
  - **Notification card:** the `UpdateAbout` notification is checked by a unit test of the card copy/actions, not by a new fidelity pair.
  - **Responsive gate:** `loadtest` and `loadtest-vi` at 1024/1285/1600.

  Reason: there is no `LoadTestDark` export; the `dark` prop is the source (UI-HANDOFF §7). (auto-decided via discuss)

## 4. NEEDS-CONFIRM

1. **GitHub run of the Action (M6A, [manual/CI]).** The CI self-test job (`uses: ./`), step summary and artifact upload only execute on GitHub-hosted runners. Locally we can verify `actionlint` and `summary.sh`. Also confirm that the repo is on GitHub and public, so `uses: <owner>/sendrook@<ref>` works from other repos.
2. **Marketplace listing + prebuilt-binary install in the Action.** Deferred to M13 (it needs CLI releases). Record it as a phase hand-off, not an AC.
3. **Cap values (M6A D3):** VU 100 / RPS 500 / 10 min, plus the CLI `--no-limits` escape. Needs user review.
4. **OS notification on a bundled macOS build (M6B D22, [manual]).** Check the permission prompt and the delivery in a release `.app`. A dev build cannot prove it.
5. **Scheduler across real sleep/wake (M6B D19, [manual]).** Check a laptop lid close/open around a fire time: no catch-up, the next fire is correct.
6. **New dependencies pass `cargo deny`:** `croner` (M6B) and `tauri-plugin-notification` (M6B). This is checked in CI, so it is listed only so the planner does not assume.
