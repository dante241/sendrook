# M5A ship test, component C (UI)

Worktree `.cache/ckit/ship/wt-m5a-c`, HEAD `9cef220`. Tester: TestM5A_C, 2026-12-12.

## Verdicts

| AC | Verdict | Evidence |
|---|---|---|
| AC-17 (UI, .d) | PASS | `history-tests.test.ts` ac17_d green; mutation `ResponseViewer` `tests={view.tests ?? []}` → `[]` killed ac17_d |
| AC-18 (UI console, .c–.g) | PASS | `console-scripts.test.ts` 6 clause tests green; mutations: Scripts segment showing request rows (`{#if kind !== 'scripts'}` → `true`) killed ac18_c; dropping the `[script]` tag killed ac18_c/d/f |
| AC-19 | PASS | `scripts-panel.test.ts` (a–g), `request-tabs.test.ts`, `cm` green; mutation swap `scripts`/`settings` in `REQUEST_TABS` killed 5 tests (editor) |
| AC-20 (UI, .a–.d) | PASS | `config-scripts.test.ts` 5 tests green; mutation `if (scriptsChanged)` → `if (false)` before `item_scripts_set` killed Save + stale-revision tests |
| AC-21 | PASS | `tests-panel.test.ts` (a–g) + `contrast.test.ts` `--err on --sel-bg` pair green; mutations: drop `countTone` class in `SectionTabs` killed the new ac21_b tone test; 0-decimal time in `TestsPanel` killed ac21_d |
| AC-22 | PASS | `trust-alert.test.ts` + `app-trust.test.ts` green; mutations: `decision: 'trust'` hard-coded in `sendWithTrust` killed Deny/Escape tests; folder part shown at 0 killed "leaves out the parts that count zero"; browser fixture check below |
| AC-23 (UI, .a–.e) | PASS | `trust-status.test.ts` green (50 in workspace + workspaces); mutations: switcher suffix `{#if false}` killed 3 tests; `setTrust('revoke')` → `'deny'` killed the Revoke test |
| AC-24 | PASS | `cargo test -p sendrook-i18n` (7+1+9) and `--test i18n_codes` (14) green; `src/lib/i18n` green; `cargo test -p sendrook-cli --test no_hardcoded` green. Mutations: remove `trust-part-collection` from `vi/trust.ftl` → Rust parity `en_and_vi_have_the_same_message_ids…` + UI trust strings test FAIL; em dash appended to `en/errors.ftl` → `src/lib/i18n` FAIL; hard-coded text in `TrustAlert.svelte` → `no-hardcoded.test.ts` 2 FAIL |
| AC-25 | PASS | `compare.py --evidence …/fidelity`: 44/44 PASS, `scripts-tests-light` 99.08 % / 0.977, `workspace-trust-light` 98.12 % / 0.955; main-*, workspace-switch, welcome-*, workspace-settings, console-light all PASS; `screens.json` 0 `"phase": "M5"`, one `M5C` mask; `fixture-m5a.test.ts` (a–e) green |
| AC-26 | PASS | live `responsive.js --evidence …/responsive --port 5191`: PASS, scripts-tests and workspace-trust 0 findings at 1024×700, 1285×810, 1600×1000; `--check` PASS on current `src_hash 6946ea6d…` |

`pnpm -C app/ui check`: 0 errors, 2 pre-existing a11y warnings (`SectionTabs.svelte:204`, `LeakFix.svelte:134`, `aria-activedescendant` on button). Scoped vitest (all AC dirs): 39 files / 507 tests green before my edit; after it, viewer + scripts + contrast 88/88 green.

## Clause coverage notes

- AC-21.b "count in error colour (token), failing row error dot + error-coloured name, mono reason" was not asserted (the test header deferred it to the fidelity pair, whose fixture has no failing test). Added `ac21_b the failing count, mark and name take the error tone and the reason is mono` in `tests-panel.test.ts` (class `err` on the count only when a test fails, `fail` row, `.dot` instead of ✓, `.title`, `mono` reason). The colours themselves are `var(--err)` in CSS; the contrast pair covers the token.
- AC-19 'Cách verify' (`src/lib/components/editor src/lib/cm`) does not run `src/lib/components/scripts/scripts-panel.test.ts`, which holds clauses b–g. Those tests are green and run in the full suite; I ran them explicitly. Suggest adding `src/lib/components/scripts` to the AC-19 command.
- AC-18 `[script]` tag colour (comment colour) and AC-21 column widths 90/70 px are not clauses; visual, covered by the `console-light` / `scripts-tests-light` fidelity pairs.
- AC-24 'Cách verify' for `cargo test -p sendrook-i18n`: two probe tests in `crates/i18n/tests/parity.rs` (`a_locale_directory_added…`, `a_message_missing_in_vi…`) FAIL when `CARGO_BUILD_BUILD_DIR` is exported (the nested `cargo run` of the probe inherits it and reuses the shared build dir). They pass with only `CARGO_TARGET_DIR` set. Environment artefact of the private-target recipe, not a product bug.

## Fidelity / responsive evidence change

At HEAD the committed fidelity captures and responsive report were current (44/44, `--check` PASS). My test edit changes `src_hash` (it hashes all of `app/ui/src`), which makes every capture "stale" (0/44). I therefore recaptured all pairs (`capture.js`, dev server 5191) and reran the live responsive gate; scores are identical, `REPORT.md` files now carry `src_hash 6946ea6d…`. Modified: `evidence/fidelity/{REPORT.md,app/*,diff/*}`, `evidence/responsive/{REPORT.md, 6 png}`. If the test edit is not taken, `git checkout -- agents/planning/sendrook/phases/M5A-scripts/evidence` restores the HEAD evidence (current for HEAD). Dev server stopped; `tools/fidelity/__pycache__` removed.

## Browser check (omp headless browser, 1285×810)

- `/?fixture=scripts-tests&theme=light` → `evidence/ship/scripts-tests-light.webp`: Scripts tab selected with Post-response, `JavaScript · pm.*`, line numbers; response tab `Tests 3/3` selected, 3 ✓ rows (Assertion, Assertion, Script; 0.1/0.1/0.4 ms); count not in error tone (class `n`, colour accent, not `--err`); console `23:04 [script] lastUser = "Sendrook"` right after its POST row; error tone visible on the failed `GET https://api.cv.local/users → http.connect` row and `Errors 1`.
- `/?fixture=workspace-trust&theme=light` → `evidence/ship/workspace-trust-light.webp`: `role="alertdialog"`, app icon + warning badge, title `Do you trust the scripts in "payments-api"?`, body "came from Git and has 14 scripts (collection, 1 folder, 11 requests)…", "Without trust…" hint, 3 buttons `trust-alert-trust` (default, focused), `trust-alert-deny`, `trust-alert-review`. Enter and Escape each close the Alert (which answer each gives is asserted in `app-trust.test.ts`: Enter → trust, Esc → deny).
- Screenshots are WebP (the browser tool's format), hence `.webp`.

## Manual checklist (native macOS app, not reachable headless)

| Clause | Action | Expected |
|---|---|---|
| AC-19.f | In the built app, edit a request's Post-response script, press Cmd+S | Tab dirty mark clears; the request `.yaml` has `scripts: post_response: \|` with the text |
| AC-19.e | Type `pm.` in the Scripts editor in the WKWebView app | Completion popup lists environment, variables, collectionVariables, globals, request, response, test, expect, sendRequest, info |
| AC-22.d/e | Open an untrusted Git workspace with scripts, Send; press Return, then on another untrusted workspace press Esc | Return: trusts and sends once (Tests filled); Esc: scripts skipped, status bar says scripts were skipped, no second Alert on the next send |
| AC-22.f | In the Alert click Review Scripts… | No send; collection settings sheet opens on Scripts |
| AC-23.a/b/e | Open the workspace switcher and Welcome window with one untrusted recent workspace; trust it from Workspace Settings | `· not trusted` shown, then gone without reopening |
| AC-23.c/d | Workspaces window → open workspace: Trust…/Revoke Trust | Trust… opens the trust Alert; Revoke Trust flips group to "Not trusted" and badge `Untrusted` |
| AC-21.b | Send a request whose script has a failing `pm.test` | Tab `Tests 1/2` count in red, row with red dot, red name, mono reason |

## New / changed test files

- Changed: `app/ui/src/lib/components/viewer/tests-panel.test.ts` (+1 test `ac21_b …error tone…`, header clause map; prettier-clean). No new test files.

## Cleanup

Private cargo target `/tmp/TestM5A_C-target` deleted; dev server `testc-dev` stopped; browser tab released.
