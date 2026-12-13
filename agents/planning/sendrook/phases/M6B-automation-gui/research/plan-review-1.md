# Plan review 1 (M6B)

**Verdict: NEEDS-FIX.** I found 5 P1 and 8 P2 issues. No two tasks that can run in parallel share a `[file:]` entry, but several sets are missing files that some task has to touch.

**P1**
1. **`nightly` can never pass.** `Prompted` uses Staging's prompt variable `order_id` and sits inside `Team API` (CONTEXT:33). `run_collection` checks prompts for every request before sending (`run.rs:440-457`), so `nightly` ends with `template.prompt_required`. That contradicts AC-06.a, AC-15.c and AC-16. If `Prompted` is in `Orders`, the `spike` load test fails the same way. Put `Prompted` in its own collection, or only in the AC-06.e copy.
2. **Three test implementations of `HistoryStore` break.** T6 (PLAN:44) adds three required trait methods. The trait is implemented in `tests/acceptance_m4b/common.rs:700`, `tests/history_limits_support/mod.rs:327` and `tests/history_record.rs:256`, and none of these is in T6's `[file:]` or verify. The break only shows up at TZ. Give the new methods default bodies, or add the three files to T6.
3. **An M4B acceptance test pins the old DB version.** `crates/engine/tests/acceptance_m4b/store.rs:30` asserts `user_version == 2`, which migration v3 makes red. No task owns that file. Add it to T3's `[file:]`, `[red:]` and verify (`--features acceptance --test acceptance_m4b store::`).
4. **`SettingsChanged` does not exist.** AC-05.b (CONTEXT:90) and T5 (PLAN:39) require this engine event. `EngineEvent` (`lib.rs:140`) only has `CookiesChanged` and `OAuth2Progress`, and `set_user_settings_checked` emits nothing. Today `settings://changed` is emitted by app commands (`commands/settings.rs:60`). Either add the variant to the Engine contract (T1 owns `lib.rs`), or move that clause and the scheduler rebuild to the IPC layer.
5. **AC-23.b can never be empty.** `cargo tree -p sendrook-app -e normal | rg croner` (CONTEXT:177, PLAN:96) always finds `croner`, because the app depends on the engine, which depends on `croner`. Use `--depth 1` or a layering-style direct-dependency check.

**P2**
6. **T1's `history/runs.rs` stub is never wired in.** It needs `mod runs;` in `history.rs`, which the plan gives to T6 only and leaves out of T1's `[file:]` (PLAN:6, 18). T0 then can't compile its calls to `Engine::run_history_*`.
7. **Nobody owns the focus tracking that D28 / AC-15.b need.** "Main or LoadTest window focused last" needs tracking in `windows.rs`, which today only has `last_main` (`windows.rs:264`). `windows.rs` is T7-only and T7's scope doesn't mention it; T8 can't edit it (PLAN:51, 56).
8. **No app-side server answers `GET /ok`.** `run_ipc/support.rs` `respond()` returns 404 for `/ok` (lines 40-54), and app `acceptance_m5a/support.rs` has no route table. The plan forbids copying or editing these, so T0/T7/T8 can't make `Health` or `nightly` pass. Give T0 a server in `m6b/support.rs`, or use `/status/200`.
9. **AC-06.f's secret is missing from the fixture.** The clause (CONTEXT:99) needs a Production secret `token` used in a query, which Fixture chung (CONTEXT:31-35) doesn't define.
10. **"Auth › Me" has no defined source.** AC-15.a (CONTEXT:143) and AC-17.b (CONTEXT:155) expect it, but `target_path` is `auth/me.req.yaml` and `RunTargetInfo.name` is just `Me`. The contract needs to say how the display string is built.
11. **The LoadTest window can't list collections or folders.** `loadtest.json` (CONTEXT:212) has no `allow-workspace-tree`. The MonitorSheet Target picker (AC-18.a) can't get collection/folder ids from `run_plan`, whose items are requests only.
12. **T13's `[file:]` (PLAN:85) is incomplete.** Adding the `loadtest` screen also requires editing `dev/fixture.ts` (`FIXTURE_SCREENS`) and `dev/fixture.test.ts` (test at line 152: "FIXTURE_SCREENS is exactly the screen table").
13. **AC-14.a/b depend on the time of day.** If the fixture saves `nightly` (`0 2 * * *`) enabled, `fire_due(now0+16m)` or `fire_due(now0+61m)` also fires it when local time is between 00:59 and 02:00 (CONTEXT:137). The clause should save only `health`, or disable `nightly`.

**P3**
14. **The layer header is wrong.** `1·4·4·2·2·1·1` (PLAN:14) puts T5 beside T4, but T5 depends on T4. The real layers are 1·3·5·2·2·1·1 (T2,T3,T4 · T0,T5,T6,T9,T12).
15. **croner accepts 6-field patterns by default.** In croner 5.x seconds and year are optional by default, so `0 0 2 * * *` parses. T4 (PLAN:35) should require `Seconds::Disallowed` and `Year::Disallowed` and pin the croner major version.
16. **The rust-tests self-check won't come back empty (AC-23.c, CONTEXT:178).** Git's default pathspec `crates/*/tests/*.rs` also matches nested files (259 tracked files under subfolders today), so this phase's new modules will show up. Use the `:(glob)` pathspec.
17. **Minor contract gaps.**
    - D19 (CONTEXT:265) says one tokio task per monitor; D29 replaces that with a single `fire_due` loop.
    - `RunQuery.before` has no defined meaning and no AC.
    - `lib/ui` isn't scanned by `no-inline-svg`, and `AppIcon.svelte` already contains `<svg`, so "exactly one exception" (AC-13.e) is ambiguous.
18. **T2's red set is close to the cap.** `contract.rs` is 42.3 KB now; with the new pins T2's red set comes to about 50 KB of the 55 KB limit.

**Checks that passed:**
- **Code anchors:** all exist (`load_plan`/`load_test`, `chart::axis`, `write_load_report`, `RUNNER_PREFIX`, `runners_left_by`, `startRunnerMenuBridge`, `runner.json`).
- **Verify commands:** each uses one cargo filter with both env prefixes, and i18n runs without the build dir.
- **`[red:]` sets:** they include the `main.rs` mod lines and stay ≤ 55 KB.
- **Test binaries:** no new ones.
- **Migration v3:** matches `VERSION = MIGRATIONS.len()`, and `TooNew` is checked before WAL.
- **Scheduler:** `fire_due(app, now)` and the no-catch-up rule are consistent.
- **Licences:** `croner` is MIT and `tauri-plugin-notification` is Apache-2.0/MIT, both allowed by `deny.toml`.
- **Notifications:** sent from Rust only, with no frontend capability.
- **Scope:** nothing from M7 or later leaks in.