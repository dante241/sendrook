**VERDICT: NEEDS-FIX.** I found 11 problems, 5 of them serious; most are cheap to fix in the plan. Every runnable piece of the gate and the `[verify:]` lines is correct: crate names, features (`acceptance`, `fixture`, `specta`), test targets, filters, pnpm scripts and the `compare.py`/`responsive.js` flags. The gate has no `&&` chains.

**Serious (P1):**
1. **T5 can't reach two helpers.** `insert_node` (private, `crates/engine/src/ops.rs:623`) and `renew` (private, `ops.rs:351`) can't be called from `templates.rs`, and no task owns `ops.rs`. Add `ops.rs` (make both `pub(crate)`) to T1's or T5's `[file:]`.
2. **The watcher plan will break AC-17.**
   - `spec_seen` is a map of path to revision string (`crates/engine/src/lib.rs:336`). If `template_seen` copies it, a rename's old path or a delete (which has no revision) can't be marked as the engine's own change. The watcher then sends a second `TemplatesChanged`, failing AC-17.c and AC-17.d.
   - Fix in T1: make the revision optional in `template_seen` and in `note_template_write`.
   - Fix in T6: take the whole `templates/` folder out of the batch, the way specs do (`watch.rs:104`). Otherwise the temp files `write_atomic` creates, the folder itself and `.DS_Store` fall through to a full reload (`watch.rs:131`), failing AC-17.a and AC-17.b.
   - Also in T6: keep a "last reported" map seeded at start, as specs do, so one outside write arriving in several batches still gives exactly one event.
3. **T8 breaks an existing test.** `tests/acceptance/design-typography.test.ts:21-22` asserts that `--font` starts with `-apple-system…`. The D16 change to `var(--theme-font, …)` makes it fail. Add the file to T8's `[file:]` now, and add `pnpm -C app/ui test:acceptance tests/acceptance/design-typography.test.ts tests/acceptance/m4r/tokens.test.ts` to T8's verify.
4. **Captures can go stale.** T4 edits `app/ui/src/lib/styles/contrast.test.ts`, and `compare.py` hashes all of `app/ui/src` plus `locales`. T13 doesn't depend on T4, so T4 could land after the capture. Add T4 to T13's `[depends:]` and fix the coverage line that says T13 comes after every task touching `app/ui/src`.
5. **`extensions-dark` will likely fail fidelity.** The artboard hard-codes the Sendrook Default swatch as `#E6E6EA` / `#fff` (`Extensions.dc.html:59`) and its dot as `#fff` / `#222` (line 28), so they stay light in the dark render. The contract draws a null swatch with the current tokens, which are dark in a dark capture. The "themes gallery" region would then fail the 98 % pixel threshold. In the T11 contract, draw Default's swatch and dot from the fixed light-variant colours, or give the built-in an explicit swatch.

**Medium (P2):**
6. **T7's verify misses three permission-count pins (177).** They are `acceptance_m5a/m8b/ipc.rs:227`, `m9b/ipc.rs:159` and `run_ipc/mock_ipc.rs:296`; the other three pins (`git_ipc`, `bindings`, `contract`) are already covered. Add `cargo test -p sendrook-app --test run_ipc mock_ipc::`, plus `--features acceptance --test acceptance_m5a m8b::` and the same for `m9b::`.
7. **The forced dark/light mode can fight the OS listener.** In `window-look.ts:35-44` the system light/dark listener is set up only inside `settings()`. With settings on System:
   - switching to Nord (forced Dark) leaves the listener running, so an OS change overrides the forced mode;
   - switching from Nord back to Frost leaves no listener, so the window stops following the OS.

   Add clause AC-20.h, and in T8 use one apply function reading `forced ?? settings.theme` with an always-on listener.
8. **The title bar can stay stale after a reinstall.** If `theme_install(…, true)` replaces the active theme with one that has different variants, the effective mode changes with no settings change. Only `themes://changed` is sent and `apply_shell` never runs. In T7, re-apply the native theme after every install and remove.
9. **The fidelity regression set is too small.** T8 changes the boot code of the git, runner, loadtest, apidesign and workspaces windows and edits `tokens.css`, but the gate re-captures only main, settings, palette and auth-types. Add `git,runner,loadtest,apidesign,welcome` to D25 and the `fidelity` step, or give a reason for leaving them out.

**Minor (P3):**
10. **T7's `[file:]` is too wide.** `app/src-tauri/tests/` overlaps T0a's `acceptance_m5a/m11a/`, so `engine_ready` won't run T0a and T7 in parallel as the plan says. It also lets T7 edit the independent acceptance tests. List the exact pin files instead.
11. **AC-22 failures show up late.** T10 doesn't depend on T0b and doesn't run `tests/acceptance/m11a/settings-theme.test.ts`, so a failure only appears at TZ.

**Plan risks I checked that are already handled:**
- All 8 window entries have a boot and reveal step.
- The 30 theme colour keys exist in both the light and dark blocks of `tokens.css`.
- Template events are sent to whichever windows are bound at that moment (`labels_of`), so re-binding Extensions works.
- The D65 mask uses app coordinates moved per region, so the selected-row difference is masked correctly.
- Mask phases match the screens.json format.