# Plan-review round 2, lenses: coverage + verify

Reviewed `M11B-CONTEXT.md`, `M11B-01-PLAN.md` and `M11B-GATE.steps` (2026-12-16 04:54) against the round-1 files `plan-review-1-coverage.md` and `plan-review-1-verify.md`. Code checked at HEAD `f8f0374f`: `tools/fidelity/responsive.js`, `app/ui/tests/acceptance/m11a/window.test.ts`, the struct-literal and match sites, the test targets, and the wasmtime 51.0.1 / wasmparser 0.263 sources in the cargo registry.

**Verdict: NEEDS-FIX.** Every round-1 P1 and P2 has been addressed. Two of those fixes are incomplete (N2, N3), and the fixes introduced two new P2s (N1, N4).

## Round-1 items: status

| Round-1 | Status | Evidence |
|---|---|---|
| cov P1-1 (AC-08.d send clause) | fixed | AC-08.d is now restart + `plugin.missing` only. AC-23.e (T11) covers the send. T7's contract says "không kiểm gửi". |
| cov P2-1 (`bad_json`) | fixed | The fixture is in Fixture chung and in T1's `.wat` list. AC-12.d is in T3's contract. |
| cov P2-2 (no template interpolation) | fixed | AC-17.g has been added to T10's contract. |
| cov P2-3 (jar/auth/history) | fixed | AC-17.a: W's jar `sid=c1`, collection Bearer, `/echo?set=1` + `cookies_list()`, history = 1. |
| cov P2-4 (widening rules, theme unregister) | fixed, see N4 | AC-08.b covers the three widenings plus "chỉ `reason`". AC-29.f is now in T8. |
| cov P2-5 (AC-28.b log) | fixed | The log wording is gone. |
| cov P2-6 (responsive regressions, empty catalog) | partly fixed, see N1, N2 | AC-31.g, AC-36.d (10 screens), T19 verify and GATE 30 rows are done. The T19 capture command was not updated. |
| cov P2-7 (M11B → M13 export) | fixed | `ROADMAP.md:89` has the line, including `allow-unsigned-executable-memory`. |
| cov P3-1…P3-6 | fixed | `m8b/format.rs:183` pin; `examples_tests::`; AC-11 row has `limits`; edge clauses AC-04.b/AC-28.d/AC-22.c/AC-21.b; CLI import is under "Không làm"; D30; T11 → T10. |
| ver F1 (`plugin-no-wasi`) | fixed | The step excludes `tests.rs`, `**/tests/**` and `examples_tests.rs`. AC-05.c lives in `module/tests.rs`. |
| ver F2 (cross-phase pins) | fixed | Every file is in T1 `[file:]`. T1 verify runs `m2_model`, `scripts_types`, `m3_model`, `acceptance_extra format_`, `templates::`, `acceptance_m1 layering::`, `acceptance_m5a format::` and `acceptance_m2 contract::`. All of these targets and filters exist. The rg is widened. |
| ver F3 (struct literals) | fixed | A scan of literals without `..` finds only `engine/src/{import,vars}.rs`, `acceptance_m3/*`, `template/tests/{auth_fields,template}.rs`, and all of these are in T1 `[file:]`. Every `UserSettings {…}` literal already has `..`. |
| ver F4 / F5 / F6 (runtime) | fixed | T3: `set_epoch_deadline(1)` + callback, lifetime erasure with SAFETY, a `ResourceLimiter` flag. T2 uses `new_with_features(wasm_features())`. wasmtime 51.0.1 depends on the same wasmparser 0.263, and `Config::wasm_features` exists (`config.rs:938`). |
| ver F7 / F8 / F9 / F10 | fixed | layering/i18n_codes run unfiltered and `cargo deny check licenses bans` is added; `version = "0.1.0"`; `test-i18n --no-fail-fast`; T6 clippy has `--features fixture`. |
| ver F11 | fixed | `app-backend.ts` + `harness.ts` are in T16, and T16 runs `pnpm -C app/ui test` in full. |
| ver F12 | fixed with a mistake | T16 has the wrong file name; see N3. T17 is fine. |
| ver F13 / F14 / F15 | fixed | T18 runs `responsive.js --self-test`. T15 depends on T0a and runs app `m11b::`. T1 runs `fixture::`. |

## New findings

### N1 (P2) AC-31.h tells T16 to rewrite an M11A pin that AC-31.g keeps valid
- **Where:**
  - CONTEXT AC-31.g: an empty catalog shows no `ext-section-plugins`, "sidebar như M11A".
  - CONTEXT AC-31.h: `m11a/window.test.ts` `ac23_a` "nay mong `ext-section-plugins` đứng trên Themes".
  - PLAN T16: the harness default `plugin_list` returns an empty catalog.
  - `app/ui/tests/acceptance/m11a/window.test.ts:44-52`: `ac23_a_window_has_themes_and_templates_sections_and_no_plugins` asserts that `one('ext-section-plugins')` is null.
- **What is wrong:**
  - The M11A tests boot over the shared `harness.ts`. T16 gives that harness an empty catalog, so the current `ac23_a` stays green after T16.
  - If the dev follows AC-31.h and rewrites the test to expect a Plugins section above Themes, the test goes red, because AC-31.g hides that section. The only way out would be to give the M11A helpers a non-empty catalog, which changes the M11A fixture.
- **Fix:** remove `ac23_a` from AC-31.h, from T16's contract and from the PLAN "Pin phase cũ" item. Keep `ac24_f`/`ac24_g` (the install flow now goes through the native menu). Optionally, state in AC-31.g that `m11a/window.test.ts` `ac23_a` stays unchanged.

### N2 (P2) T19's capture command still captures only 4 responsive screens
- **Where:**
  - PLAN T19 body: `responsive.js --port 5191 --screens extensions,extensions-vi,auth-plugin-missing,auth-plugin-missing-vi`.
  - T19 verify: `--check --screens <10 screens>`.
  - GATE `responsive-plugin-screens`: wants 30 rows.
- **What is wrong:**
  - `run()` overwrites `REPORT.md` with only the screens it was given (`responsive.js:406-455`).
  - `--check` ignores `--screens`. In `main`, `if (opts.check) process.exit(check(opts))` runs before the screen filter, and `check()` only checks the hash and the findings (`:461-486`).
  - Following the task body therefore produces a 12-row report. T19's verify passes on it, and the gate then fails at TZ with "want 30". The `--screens` list in T19's verify looks like a check but does nothing.
- **Fix:**
  - Put the 10 screens of the verify list in the T19 capture command: `extensions,extensions-vi,extensions-preview,extensions-preview-vi,extensions-template,extensions-template-vi,extensions-no-plugins,extensions-no-plugins-vi,auth-plugin-missing,auth-plugin-missing-vi`.
  - Replace the no-op `--screens` in T19's verify with the 30-row count from the gate.

### N3 (P2) T16's `test -f` names a file the task never creates
- **Where:** PLAN T16. The body lists the test `src/lib/components/extensions/plugins.test.ts`. The verify runs `test -f app/ui/src/lib/components/extensions/PluginDetail.test.ts`.
- **What is wrong:** a dev who follows the task text gets a verify that is always red, so `engine_advance` blocks until the orchestrator steps in.
- **Fix:** use the same name in both places, e.g. `test -f app/ui/src/lib/components/extensions/plugins.test.ts`.

### N4 (P2, confidence medium) AC-29.f in T8 needs the install path that T7 owns
- **Where:**
  - PLAN T8: "gỡ theme … khi T7 cài đè làm `new`", AC-29.f. T8's `[file:]` is `lifecycle.rs` + `plugins.rs` only.
  - The ownership line gives `plugins/store.rs` as T1 → T7.
  - T7's contract hands themes to T8 but names no hook.
  - CONTEXT › Engine — plugins: `plugins()` re-scans, but `themes()` does not.
- **What is wrong:** an overwrite install that widens grants runs `plugin_install` in `store.rs`. Unless T7 happens to route the registry update through a function in `plugins.rs`, T8 has to edit `store.rs`, which is outside its `[file:]`, to make `themes()` drop Aurora.
- **Fix (either one):**
  - Add `crates/engine/src/plugins/store.rs` to T8 `[file:]` and change the ownership line to "T1 → T7 → T8 (theme sync khi cài đè)".
  - Or name the seam in T7's contract, e.g. `plugin_install` updates the registry through a `plugins.rs` function that T8 extends to sync themes.

### N5 (P3) TZ routing leaves several gate steps without an owner
`test-workspace`, `fmt`, `clippy`, `test-i18n`, `examples-wasm-match` (T21), `plugin-commands-registered` (T15), `accept-engine-runner-plugins` (T6–T13 by module) and `accept-app-extensions-ipc` (T15) have no route in TZ. Round-1 F2 already raised `test-workspace`. Add the routes; `test-workspace`/`fmt`/`clippy` can go to the task that owns the failing file.

## Checks that hold
- AC-01…AC-38 each appear in the `[AC:]` of a code task and of TZ. The AC table's "Task nguồn" column matches the tags, including AC-23 → T11 for AC-23.e.
- Every verify filter and test target exists or is created by its task:
  - `acceptance_m1` (required-features `acceptance`), `acceptance_m2::contract`, `acceptance_m5a {m7b,m8a,m8b}::format`, `m3_model`, `acceptance_extra format_*`, `templates::tests`, `fixture::tests`.
  - The UI paths `template-complete.ts`, `m4r/fixture.test.ts`, `design-fixture-screens.test.ts` and `src/dev/fixture.test.ts` exist.
- In `responsive-plugin-screens`, the regex alternation backtracks correctly for `extensions-preview` / `extensions-template`.
- The UI has no exhaustive TS `Record<ImportFormat|AuthType>` other than `auth-fields.ts` `STARTS`, which T1 owns.

**Open P1/P2:** N1, N2, N3, N4.
