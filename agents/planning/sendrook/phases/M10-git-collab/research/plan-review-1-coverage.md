# M10 plan-review round 1 — lens: nguồn + phủ (UC/AR → AC → task)

Reviewed: M10-CONTEXT.md, M10-01-PLAN.md, M10-GATE.steps against REQUIREMENTS.md (UC53 line 121, UC59 line 127),
ROADMAP.md (M10 line 36), ARCHITECTURE.md, research/*.md, plan.md Step 1/3/3.5. Code checked at HEAD for
the claims below (`app/ui/src/App.svelte`, `crates/engine/tests/i18n_codes.rs`, `crates/engine/src/{ops,drafts,config}.rs`).

## What passes

- Each UC has at least one AC. UC53 has AC-01–20 and AC-23–30. UC59 has AC-01, 03, 08–11, 16, 18–22 and 27–30.
- Each of AC-01 to AC-30 sits in the `[AC:]` tag of at least one code task, and TZ carries all of them.
- Only T0a, T0b and T17 have no `[AC:]`. All three are `[trivial]` (acceptance-suite writers and docs), which plan.md allows, and every task has `[UC:]`.
- Luật trích matches ARCHITECTURE.md word for word for every AR code cited in the Nguồn column. AR-22 differs only in the table escape `\|`.
- ROADMAP M10 has no Integration Contract of its own. The demo "sửa request, commit + push không rời app" is covered by AC-29 (T8).
- The UC53 out-of-scope items (clone, force push, discard, stash, the `sendrook git` CLI, identity/credential) are listed under Chuyển phase.

## Findings

1. **P2 — Nobody owns tests for AC-01.e (error codes, args, en/vi sentences).** Context: CONTEXT line 84 (AC-01.e), PLAN T1 and T0a.
   - What is missing: no task writes tests that `code()` returns the right strings, that the args have the right names, that the codes are listed in `ERROR_CODES`, that each en sentence matches › Mã, or that vi differs from en.
   - T1's only `[red:]` file is `crates/model/src/git/tests.rs`, which covers AC-01.a–d.
   - T1's `[file:]` does not include `crates/engine/tests/i18n_codes.rs`. Every earlier phase pinned its own code list in that file (M3, M3B, M4B, M5A, run).
   - T0a explicitly leaves out AC-01 to AC-07.
   - The generic tests `every_error_code_has_a_key_in_en_and_vi` / `every_warning_code_has_a_key_in_en_and_vi` only check codes already in the lists. So a git code missing from `ERROR_CODES`, a wrong argument name, or a wrong en sentence would still pass.
   - Fix: add `crates/engine/tests/i18n_codes.rs` to T1 `[file:]` with an `ac01_e_m10_codes…` test (it is not a red file, so the one-red-file rule still holds), or move AC-01.e into T0a.

2. **P2 — The result of `git_sync(Pull)` when the merge stops on a conflict is not stated.** Context: CONTEXT line 35 (Kịch bản C), AC-14 (line 60), AC-16 (line 62), D7 (line 337).
   - Kịch bản C only says "→ merge có xung đột". It does not say whether `git_sync` returns `Ok` or `git.command_failed {step:"pull"}`.
   - Git prints `CONFLICT…/Automatic merge failed` to **stdout** and exits 1. Under the › Crate classification (stderr only), this lands in `command_failed` with an empty `message`. The UI (AC-24, `git-error`) would then show "Git pull failed: ".
   - D7 also promises "Git từ chối pull (cây bẩn) → `git.command_failed`", but no AC or clause covers it. AC-13.d covers only switch.
   - As written, T8, T0a and T14 can each pick a different contract for the main conflict path of UC53.
   - Fix: add AC-14 clauses for (a) pull that stops on a conflict → <chosen result, e.g. Ok + status `merging`> and (b) pull refused on a dirty tree → `command_failed {step:"pull"}` with a non-empty `message`.

3. **P2 — No AC says when the main window loads git status: after opening or switching a workspace, or on focus.** Context: PLAN T12 (line 40), AC-22 (line 68 / clauses 170–174), D19 (line 349), NEEDS-CONFIRM 4 (line 320).
   - T12 calls `loadGit()` only in `onMount` and on focus.
   - In `App.svelte`, the workspace opens later and asynchronously: `boot()` → `workspace.open` runs after `onMount`. A switch reuses the same window via `switching.ts` → `workspace.open`. The existing pattern reloads on a root change: `$effect(() => { if (workspaceRoot) void env.load(); })`.
   - Result: at startup the Git bar and the row letters can be empty, and after a switch they show the old workspace, until the next `git://changed`.
   - The main-window focus refresh that D19 and NEEDS-CONFIRM 4 rely on has no clause either. AC-26.c covers only the Git window.
   - Fix: in T12, call `resetGit()` + `loadGit()` when `workspaceRoot` changes. Add AC-22 clauses for: opening/switching a workspace → status of the new workspace; main window focus → `git_status`.

4. **P2 — No rule maps `GitFileState` to `GitMark` for Renamed and Deleted.** Context: › Model (lines 217, 224), AC-10 (line 56, clause 124).
   - `GitMark` has only New, Modified and Conflicted. The only rule given is the folder priority.
   - AC-03.d produces `Renamed` (a staged `git mv`). Renaming a request in the app (AR-21: rename = move) produces it once staged; before staging it appears as Deleted + New, so the request shows `A`.
   - AC-10 does not say which letter (or none) a renamed request gets. T6 and the T0a tester will have to guess, which affects UC59 "đã sửa".
   - Fix: add the rule to › Model and AC-10, e.g. Renamed → `modified`, Deleted → no mark (item `null`), plus one example.

5. **P2 — After choosing "Use Mine" for every conflict, the merge cannot be finished in the app.** Context: AC-24.b (clause 182), AC-17.d (line 155), D15.
   - In Kịch bản C, choosing "Use Mine" on the only conflicting file makes the index equal HEAD. Status then has `files []` while `merging` is still set.
   - AC-24.b disables `git-commit` when 0 files are staged, so the merge commit is never possible. The only way out is Abort, and Push stays rejected because the branch is behind.
   - AC-17.d tests only the case where the merged result differs from HEAD.
   - Fix: in AC-24.b, enable commit when `repo.merging` is set and no file is `conflicted`. Add an AC-17 case: Ours → `git_commit` → `merging null`, `behind 0`.

6. **P3 — The plan assigns AC-25 and AC-26 to tasks that do not hold the code.**
   - The row selection that triggers `git_diff` / `git_conflict` (AC-25.a/b, clause 186) lives in T14 (GitSidebar/GitWindow). AC-25 is assigned only to T13, and T14's `[AC:]` does not include AC-25.
   - AC-26.b (`git-open` disabled with a `reasonKey` when no workspace is open) is implemented in `lib/commands.ts`, which belongs to T12. T12's `[AC:]` does not include AC-26.
   - The verify step of the task that owns the code does not cover these clauses; only TZ/T0b does.
   - Fix: add AC-25 to T14 `[AC:]` and AC-26 to T12 `[AC:]`, or move those clauses.

7. **P3 — Branch selection (UC53 "chọn nhánh") is narrowed to local branches without saying so.**
   - AC-04.c / AC-23.a list only local branches. "New Branch…" creates the branch from HEAD.
   - A teammate's branch that exists only on `origin` cannot be chosen, even though this is the git-collab phase.
   - The "Không làm" column for UC53 does not mention it.
   - Fix: either list remote-tracking branches (`git switch <name>` tracks them through DWIM), or record the narrowing in "Không làm" and add a NEEDS-CONFIRM entry.

8. **P3 — UC59's four states ("mới, đã sửa, chưa commit, xung đột") are folded into three letters without a NEEDS-CONFIRM.**
   - AC-10.c treats staged the same as unstaged. "Chưa commit" has no letter of its own.
   - This interpretation appears only in the Requirement-scope table. NEEDS-CONFIRM 1–7 do not cover it.
   - Fix: add a NEEDS-CONFIRM row so the user approves it at gate 2.

## Verdict

NEEDS-FIX: findings 1–5 are P2. They are unowned or unspecified AC behaviour that would let T6/T8/T12/T14 and the acceptance tests diverge.
