# M5A ship review: convention

Range `4e56214^..9cef220` (24 commits, 479 files). Lens: AGENTS.md, agents/DECISIONS.md, agents/PREFERENCES.md (empty),
ARCHITECTURE (AR-01/03/04/61/62/120/122/123), `.omp/rules/ui-contrast-layout.md`, `.omp/rules/rust-tests.md`,
crate conventions, i18n, test hygiene, file size, naming, over-engineering. Then the AC check (AC-24/25/26/28).

## What I ran (all on the code under review, private target, deleted afterwards)
- `cargo fmt --all --check`: clean.
- `cargo clippy -p sendrook-script -p sendrook-engine -p sendrook-cli -p sendrook-workspace -p sendrook-import -p sendrook-model -p sendrook-store -p sendrook-app --all-targets --all-features -- -D warnings`: exit 0.
- `pnpm -C app/ui exec vitest run src/lib/i18n src/lib/styles`: 10 files, 355 tests pass (no-hardcoded guard, locale parity, contrast).
- `python3 tools/fidelity/compare.py --hash` gives `7c43f421bbcb5fb5…`, the same as both evidence REPORTs, so the evidence matches the current UI source.
- Locale parity checked by script for every changed `.ftl` (en and vi have the same keys). No `—` in any added `.ftl` line.
- Headless Chrome probe of the TestsPanel cell CSS (finding P2-1).
- Static checks: no `unwrap`/`expect`/`panic!` in non-test code (every crate keeps `#![deny(clippy::unwrap_used, …)]`, `sendrook-script` included), layering pins `sendrook-script → {model}` and engine-only use (`crates/engine/tests/layering.rs:21,33,57,500-534`), and every new command is ≤ 20 lines (AR-61).
- Not run, per the "no full suite" rule: `cargo test --workspace --all-features`, `cargo deny`, `pnpm test:acceptance|build`, the `$TMPDIR` count. These are recorded green in STATE (`TZ cổng chất lượng 15/15 xanh`).

## Findings

### P2-1 Failing-test reason is cut mid-word with no `…`, and `.name { overflow-wrap: anywhere }` does nothing
`app/ui/src/lib/components/viewer/TestsPanel.svelte:185-188, 245-252`. The kit `.tbl td` sets `white-space: nowrap; overflow: hidden; text-overflow: ellipsis` (`styles/components.css:989-994`). The reason line is a `display: block` span, which gets no `text-overflow`. Text-overflow does not inherit, and the span keeps `overflow: visible`. So the td clips a long reason at the cell edge, mid-word.

The `overflow-wrap: anywhere` on `.name` has no effect, because `nowrap` is inherited. A headless Chrome probe of this exact CSS (a 300 px table) gave the title `found a very long test …` (ellipsis works) and the reason `expected response to have` (clipped: scrollWidth 351 > clientWidth 160, `text-overflow: clip`).

The chai reasons are long by nature (`expected response to have status code 200 but got 404`). At 1024 px the Test column is about 250 px, so this breaks the rule "no text clipped mid-word" (ui-contrast-layout.md) and the AC-26 intent. The responsive gate misses it because the `scripts-tests` fixture has only passing rows.

Fix:
- Add `.reason { overflow: hidden; text-overflow: ellipsis; }` and `title={r.error}` on the reason span.
- Drop the dead `.name` rule.
- Add one failing long-reason row to the scripts-tests fixture (or a responsive variant), so the gate covers it.

### P2-2 CLI copies the app's data-folder resolution and hard-codes the bundle identifier
`crates/cli/src/main.rs:446-476` (`settings_path`, `app_data_dir`, `const IDENTIFIER = "dev.sendrook.app"`) duplicates `app/src-tauri/src/lib.rs:424-438`. The app takes the identifier from `tauri.conf.json:5`.

Trust only carries over between GUI and CLI if the two paths agree. That is UC48: `sendrook init` trusts the workspace, then `send` runs its scripts. Any change to the identifier or to the platform rules silently splits trust.

The CLI also honours `SENDROOK_DATA_DIR` and the app does not. That contradicts the doc comment "The user settings file the desktop app uses too".

Fix: one `pub fn default_data_dir(identifier: &str) -> Option<PathBuf>` in `sendrook-engine`, used by both adapters, with the identifier passed in. The app already has it from the config; the CLI can use a shared engine const.

### P2-3 Test layout: 26 new test binaries, verbatim duplicate tests, copied fixtures (`.omp/rules/rust-tests.md`)
The rule bans new top-level `tests/<name>.rs` and `tests/<dir>/main.rs` unless the plan names the binary. It also says helpers must never be copied into a new binary. Caveat: the rule file is untracked and was created on 2026-12-12 at 14:26, after the plan (13:05). It reads as a reaction to target bloat, so treat this as a cleanup to do, not a regression.

New binaries:
- 5× `acceptance_m5a/main.rs` (script, import, engine, cli, app).
- engine: `console_scripts`, `history_scripts`, `item_scripts`, `scripts_chain`, `scripts_errors`, `scripts_pipeline`, `scripts_same_send`, `scripts_send_request`, `scripts_vars`, `trust`.
- script: `expect`, `limits`, `pm_api`, `runtime`, `scripts_types` (a 14-line binary for one `Limits::default()` test that also exists as an acceptance clause).
- import: `postman_scripts`.
- model: `edit_scripts`, `scripts_types`.
- workspace: `scripts_store`.
- cli: `send_scripts`.
- app: `trust_ipc`.

Duplicates:
- `app/src-tauri/tests/trust_ipc.rs:170-199` (`bindings_carry_script_and_trust_types`, `no_fs_or_shell_permission`) repeats `app/src-tauri/tests/acceptance_m5a/main.rs:205-233` (`ac16_f_…`, `ac16_g_…`) line for line.
- `crates/engine/tests/trust.rs:207-218` (`ac_23_f_trusted_roots_canonical`) repeats `crates/engine/tests/acceptance_m5a/trust.rs:233-244`.
- `app/src-tauri/tests/trust_ipc_support/team.rs` (241 lines) copies `acceptance_m5a/support.rs`: `read_request`, `fixture_server`, `var`, `scripts`, `nested`, `team_dir`. The engine side reuses its support through `#[path]` instead.

Fix:
- Fold each crate's new non-acceptance tests into one existing topic binary per crate (e.g. `crates/script/tests/runtime.rs`, which gets `expect`/`limits`/`pm_api`/`scripts_types`).
- Delete the tests that duplicate acceptance clauses.
- Make `trust_ipc` reuse `acceptance_m5a/support.rs`, or merge it into `contract.rs`.

### P3-1 Plan ids in code comments (phase convention: "comment trong code không ghi mã task/phase/AC")
- Production code: `crates/engine/src/scripts.rs:256` `(D3, D18)`, `crates/engine/src/vars.rs:357` `(D3)`, `crates/script/src/runtime.rs:46` `(D21)`, `app/ui/src/dev/fixture-data.ts:396` ("come in a later phase").
- Non-acceptance tests carry AC clause maps and ac-coded names, for example `crates/script/tests/pm_api.rs` (16 hits), `crates/engine/tests/scripts_vars.rs` (11), `scripts_pipeline.rs`/`scripts_errors.rs` (10), `app/ui/src/dev/fixture-m5a.test.ts` (14, and the file name itself), `tests-panel.test.ts` (9).
- The 2026-11-16 DECISIONS entry exempts only acceptance test names. Older phases did the same in non-acceptance tests (`layering.rs`, `secrets_auth.rs`), so this is precedent, not new.

Fix: describe the behaviour instead of the id in the 4 production comments. Optionally strip the clause maps from non-acceptance tests.

### P3-2 Stale doc comment
`crates/engine/src/scripts.rs:113-114` `apply_locals`: "writes to other layers are not kept yet". They are kept, by `Engine::apply_writes` (same file, line 256 on). Fix: "the other layers are applied by `apply_writes`".

### P3-3 Three copies of "count non-empty script blocks"
`crates/engine/src/import.rs:317-331` (`blocks` returning `usize`, `item_blocks`), `crates/engine/src/trust.rs:185-188` (`blocks` returning `u32`) plus `census`, and `crates/engine/src/scripts.rs` `Blocks::count`. Fix: add `Scripts::block_count()` in the model, and have import use `trust::census(&ws).total` (or a walk over the imported collections) instead of its private copy.

### P3-4 en plural missing for a status-bar message
`locales/en/errors.ftl:252` `script-skipped_untrusted = { $count } scripts were skipped…` shows "1 scripts were skipped" in the status bar (`app/ui/src/lib/stores/responses.ts:53-54`). `:255` `workspace-trust_required … { $total } scripts` has the same problem. `viewer.ftl` `tests-skipped` already uses a `[one]` select. Fix: same select in both keys.

### P3-5 vi label left in English
`locales/vi/viewer.ftl:124` `tests-col-time = Time` should be "Thời gian" (`sent.ftl:15 sent-timing = Thời gian`). Its neighbours `tests-col-source = Nguồn` and `tests-col-result` are translated.

### P3-6 Mockup departure not recorded as a decision
The trust title uses straight quotes where the artboard has typographic ones (`locales/en/trust.ftl:4`). The fidelity REPORT lists this as a WARN (`overlay trust-alert 96.50 / 0.923`) but there is no D-number. The rule says any departure "MUST be recorded as a decision in the phase context before it ships".

Fix: record it as a D, or use “{ $name }” as the house style already does (`workspaces.ftl:74`). The second option also needs the AC-22.a test text updated.

### P3-7 The same untrusted-roots effect is written three times
`Welcome.svelte:26-32`, `WorkspaceSwitcher.svelte:36-42`, `WorkspacesWindow.svelte:36-42`. Each copy has the same unordered `.then` race: an older reply can overwrite a newer set after `trusted_workspaces` changes. Fix: one helper in `lib/trust.ts` (a store keyed by the path list that drops stale replies).

### P3-8 Fidelity README is stale and contradicts screens.json
`tools/fidelity/README.md:122-133`:
- It still says the new pairs "are `missing capture` until those are captured" and "re-measured on the fixture DOM when it lands". Both fixtures exist.
- It says the M5C mask is "in both pairs", but `screens.json` has the single `phase: "M5C"` mask only on `scripts-tests-light`. The REPORT says it is scored, not masked, on `workspace-trust-light`.

### P3-9 Small leftovers
- `TrustAlert.svelte:15` `const answer = (a) => onanswer(a)` is a pass-through; call `onanswer` directly.
- `no-hardcoded.test.ts:74-87` "covers the workspace trust UI" re-runs what the all-components test right below already asserts. It is a wiring test, so delete it.

### P3-10 `send.rs` keeps growing
`crates/engine/src/send.rs` is now 1440 lines (+485). The script hooks (`Scripted` :69, `script_send` :651, `read_head` :809, `pre_request` :831) belong in the `scripts.rs` module this phase created. Fix: move them, so `send.rs` keeps the HTTP pipeline only.

### P3-11 User-facing docs not updated yet (due at close, as in M4B/M4C)
- `CHANGELOG.md:15,19` still say imported scripts are kept but not run.
- `docs/knowledge/` has no `sendrook-script` module, no trust notes, and no script hooks in `flows/send-request.md`.
- The AGENTS.md stack line does not list `crates/script`.

### Notes (not findings)
- `ScriptError` implements `Display`/`Error` by hand instead of `thiserror`. That is justified: AC-04 limits `sendrook-script` to model, rquickjs, serde and serde_json. `EngineError::Script`/`TrustRequired` use thiserror and `code()` as before.
- The `unsafe` lifetime casts in `crates/script/src/runtime.rs:115-121` and `pm.rs:166-168` carry SAFETY comments. Soundness is for the security lens.
- UI contrast: the new text pairs (`--warn`, `--c-comment` on the console, `--err` on `--sel-bg`) are covered by the D10 matrix plus the new `contrast.test.ts:446-451` pair. The selected Tests tab uses the kit SectionTabs selected style.
- New screens have a fixture, a responsive entry and a fidelity pair (`fixture.ts:50-51`, `responsive.js:49-50`, `screens.json` last 2).

## AC status (beyond the lens)
- **AC-24: met.** 10 codes are in `ERROR_CODES`/`WARNING_CODES` (`crates/engine/src/error.rs:357-361, 431-438`), with en+vi keys (`errors.ftl` +10 each). Parity holds, there is no em dash, and the guard tests pass. Grammar gaps: P3-4, P3-5.
- **AC-25: met.**
  - `screens.json` has 0 `phase: "M5"` masks, and the only new `M5C` mask (with a D26 reason) is on `scripts-tests-light`.
  - `scripts-tests-light` 99.08 % / 0.977; `workspace-trust-light` 98.12 % / 0.955, just over D45.
  - The REPORT `src_hash` equals the current hash.
  - The trust-alert region WARN lacks a D (P3-6).
- **AC-26: evidence PASS, with a gap.** 0 findings at 3 sizes for both screens, and the `--check` hash matches. However a failing test's reason is clipped without `…` (P2-1) and the gate fixture never shows one. AC-26.a, as the AC example states it, is not proven for failure rows.
- **AC-28: partly re-checked.** fmt and clippy (`-D warnings`, all touched crates plus the app) are green in my run, and layering is pinned. `cargo test --workspace --all-features`, `cargo deny`, pnpm check/test/acceptance/build and the `$TMPDIR` before/after count were not re-run here; STATE records them green (TZ 15/15).
