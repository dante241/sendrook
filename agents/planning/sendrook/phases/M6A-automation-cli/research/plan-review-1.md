# Plan review 1 (M6A)

I could not write `research/plan-review-1.md`: my tools here are read-only. The findings are below.

**Verdict: NEEDS-FIX.** I found 4 P1, 5 P2 and 6 P3. I checked every anchor against the real code: `Engine::run` (send.rs:234), `send_one`/`resolve`, `cookies::jar`/`after_send`, `select`/`environment`/`run_preflight`/`gate_scripts`/`stops_run`, `escape`/`attr`/`write_run_report`/`default_report_path`, `oauth2::user_lang`, `console_redact::url`, `LockedStore`, `is_report_name`, the 2 `"phase": "M6"` masks, the `serde-saphyr` workspace dependency, and the test binaries `runner`, `run_cli`, `run_ipc`, `cookies`, `scripts_pipeline`, `i18n_codes`, `bindings`. All exist. No i18n verify step sets `CARGO_BUILD_BUILD_DIR`. No M6B work leaks in beyond the public `load_plan`/`LoadPlan`, which are acceptable as a test seam. D38 is correct: `RunArgs` has no `--var`/`--env-file`, `SendArgs` does (main.rs:82-85). D26, D35 and D36 are fine.

**P1**
1. **`--folder` cannot reach the engine.** `LoadOptions` (CONTEXT:216) has no `folders` field, but `select` filters on `RunOptions.folders` (run.rs:560). So AC-16.d (CONTEXT:144), D8 and T5 (PLAN:54) cannot be met. Fix: add `folders: Vec<String>` to `LoadOptions` in T1, and have `load_plan` build a `RunOptions` from it.
2. **AC-21.a cannot pass.** It expects `&#39;` (CONTEXT:168). D9 (CONTEXT:293) requires the existing `escape`, which writes `&apos;` (report.rs:72-85). Two JUnit tests pin `&apos;` (runner/report_junit.rs:141, acceptance m5b/report.rs:117), and AC-19.b says JUnit bytes must not change. Fix: change AC-21.a to expect `&apos;`.
3. **T3 is missing two callers.** It changes the `Engine::run` signature (D25, CONTEXT:299), but its `[file:]` (PLAN:35) leaves out `report.rs:281` (`send_json`) and `response.rs:538` (`send_for_tab`). `report.rs` belongs to T1 then T4, and T4 can still be running when T3 starts. Simplest fix: keep `run` as a thin wrapper over a new `run_scoped(.., &SendScope)` so no caller changes. Otherwise add both files to T3 with `[depends: T4]`.
4. **T8 runs too early.** It depends only on T7 (PLAN:66), but the fidelity evidence is hashed over `app/ui/src` + `locales` (compare.py:43). T4, T5 and T6 edit `.ftl` files, so if any of them lands after T8 the evidence is a "stale capture" and TZ goes red. Fix: `[depends: T4, T5, T6, T7]`.

**P2**
5. **Pacer race at the deadline.** AC-08.e (CONTEXT:106), AC-10.b (113) and T3's events example (PLAN:37) assume an exact count, but ticks land exactly on the deadline (1000 / 2000 ms). Either can win, giving 1 or 2 requests and an extra `Tick(2000)`; the test will be flaky. Fix in D4/D40: hand out permits only while `k·period < duration_ms` (deadline checked first), and state in AC-10 that "end" = when the last in-flight send finishes, not the deadline.
6. **D27's premise is false (CONTEXT:301).** The host preview in `load_plan` needs the filled secrets that `resolve` takes; those come from `secret_fills` (vars.rs:953), which returns `Err(Locked)` before anything is sent. So AC-07.d (CONTEXT:100) conflicts with both discuss D4 and what the code will do naturally. Fix: go back to discuss D4 (`load_plan` returns `Err(secret.locked)`, 0 requests, exit 2), or require the preview to use empty fills. The contract must pick one.
7. **AC-26.d (CONTEXT:194) does not stop the step failing.** GitHub's `shell: bash` runs with `-eo pipefail`, so `sendrook run …; code=$?` aborts before writing the outputs. Require `set +e` or `|| code=$?`, and assert that string.
8. **T1's red set is about 61.9 KB, over the 60 KB limit** (`model_serde` 30.6 + `i18n_codes` 21.2 + `translator` 8.0 + `report_write` 2.1). Fix: drop `i18n_codes.rs` from `[red:]` and keep it in verify; put the AC-28.a/b assertions in a small runner module.
9. **Two `[file:]` lists are incomplete.** T1 creates 11 empty test modules (PLAN:21) that are not in its `[file:]` (PLAN:18), so they could be left out of its commit, leaving the new `mod` lines with no files. T6 needs `crates/cli/src/main.rs`, where the localized help for the `--reporter-*-export` flags is set (main.rs:293-297), so main.rs should pass from T6 to T5.

**P3**
10. The test layout (CONTEXT:240) says `run_cli/load.rs`, but the plan uses `run_cli/load/{mod,support}.rs`. Also, `cookie_list` (CONTEXT:89, PLAN:37) is really `cookies_list` (cookies.rs:271).
11. AC-22.c (CONTEXT:174): `ChartAxis` covers only the latency chart. Say how the throughput and error-rate charts get their y axes.
12. AC-26.f should also forbid `eval`. Separately, `rust-cache` does not cache what `cargo install --path` builds.
13. Small gaps in the task list:
    - T0 has no `[AC:]`.
    - T3's regression run should add `runner report_send::` and a `send_for_tab` test.
    - T1 should run `--test layering`, because it adds a dev-dependency.
    - T1's `cargo check --workspace --all-features` goes against `.omp/rules/rust-tests.md`; justify it or narrow it to `-p` plus `--features acceptance`.
14. T9 says to add the `/health` route only in `action.rs`, but the shared server (`m5b/server.rs`) has no `/health` and T9 does not own it. Say that `action.rs` runs its own small server.
15. Two smaller changes from discuss: D9 asked for a per-item latency chart in the run report, which AC-20 dropped. The AC-23.b check that `en` labels are absent from the `vi` render can match inside CSS or report data; limit it to visible text.
## Round 2

**Round 2 verdict: NEEDS-FIX.** One line still contradicts the `run_scoped` fix. Nothing else blocks: 14 of the 15 findings are fully resolved and P1-3 is resolved except for that line.

**New P2 (blocks): the frozen contract still has the old `Engine::run` signature.** CONTEXT:231 (Hợp đồng chung › Engine › Nội bộ) still reads `Engine::run(id, ctx, cancel, tab, scope: &SendScope, ran)`. D25 (CONTEXT:299) and T3 (PLAN:35) say `run` keeps its signature and wraps `run_scoped(.., &SendScope::default(), ..)`. T3 points at this contract, so an implementer who follows line 231 would edit `report.rs` and `response.rs`, which are outside T3's `[file:]`. Fix: change line 231 to the `run_scoped` form (one line, no re-review needed).

What I checked, by your focus points:
- **`run_scoped` wrapper (P1-3):** sound. All four existing callers (`execute`, `send_json`, `send_for_tab`, `send_item`) stay untouched. T3's verify now runs `runner report_send::` and `--test response_files`, which calls `send_for_tab` at line 107.
- **Pacer deadline (P2-5):** D40 now says a permit is issued only when `k·period < duration_ms`, and "end" is when the last in-flight send finishes. With that, AC-08.e (exactly 1 request) and AC-10.b (2 or 3 Ticks) are deterministic.
- **`secret.locked` (P2-6):** D27, AC-07 and AC-07.d now return `Err` before any send, which matches discuss D4. This is consistent with the code: `secret_fills` returns early when a request uses no secret. Strict does not trip the preview, since interpolation only applies strict while sending (vars.rs:751), so AC-07.c's mid-run `Ok(report)` still holds.
- **T1 red set (P2-8):** about 40.7 KB now (`model_serde` 30.6 + new `load_codes` + `translator` 8.0 + `report_write` 2.1). Dropping `i18n_codes.rs` is safe: no test pins the exact length of `ERROR_CODES` or `WARNING_CODES`. T7's red set is about 47.8 KB.
- **T8 deps (P1-4):** `[depends: T4, T5, T6, T7]` is correct. T0, T3 and T9 don't touch `app/ui/src` or `locales/`, so no capture goes stale. The layers `1·4·3·1·1·1` are right.
- **Also resolved:**
  - **P1-1:** `LoadOptions.folders` added.
  - **P1-2:** AC-21.a now expects `&apos;`.
  - **P2-7:** AC-26.d requires `set +e` or `|| code=$?`.
  - **P2-9:** `[file:]` lists are complete, and `main.rs` passes from T6 to T5.
  - **P3-10 to P3-15:** all applied. That covers `eval` forbidden, cache dropped (D43), per-item latency chart (D44), the visible-text-only check in AC-23.b, `action.rs` running its own `/health` server, `--test layering`, and `--all-features` narrowed to `-p … --features acceptance`.

New P3s (optional):
- T1's `[file:]` has a stray backtick before `crates/engine/src/oauth2.rs`, which could trip file-list parsing.
- AC-10.b's `totals.requests == 10` is exact. Because missed ticks are skipped, a pacer stall over 200 ms under CI load would lose permits. Consider `8–10`, or asserting `requests + dropped == 10`.

I couldn't write `plan-review-2.md` (read-only tools), so this reply is the round-2 review.