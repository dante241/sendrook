# M10 plan-review round 2: did the round-1 fixes land, and did they break anything?

Reviewed 2026-12-15: `M10-CONTEXT.md`, `M10-01-PLAN.md` and `M10-GATE.steps` after the round-1 fixes (D28, D31–D40), compared against HEAD `6e1c6183`.
Every path named in a `[file:]` or `[verify:]` was checked to exist (rg/ls); there were 0 misses.
I recomputed the graph width from `[depends:]` and got `3·5·2·4·2·2·1·1`, which matches the header.
I re-checked the parallel pairs (T0a‖T2‖T3‖T4‖T10, T5‖T1‖T0b, T7‖T9, T8‖T9, T12‖T13, T15‖T17‖T16) against the new `[file:]` lines. They share no file.

## 1. Round-1 P1/P2 findings: status

| Round-1 finding | Status | Where |
|---|---|---|
| cov-1 AC-01.e has no owner | Fixed | PLAN l.18 (T1 `[file:]` has `i18n_codes.rs`; the verify runs `--test i18n_codes`), l.19; CONTEXT AC-01 l.47 |
| cov-2 Result of Pull when it stops on a conflict / is refused on a dirty tree | Fixed | CONTEXT AC-14.f/.g l.148-149, › Engine Luật l.254, D31; PLAN T8 l.33-34 |
| cov-3 Status load on workspace switch and on focus | Fixed | CONTEXT AC-22.f/.g l.182-183, › UI Store l.258, D33; PLAN T12 l.41-42 |
| cov-4 Renamed/Deleted → GitMark | Fixed | CONTEXT `GitItemMark` l.230, AC-10 l.56, AC-10.g l.128, D35; PLAN T6 l.29 |
| cov-5 Merge cannot be finished after "Use Mine" | Fixed | CONTEXT AC-17.g l.162, AC-24.b, D32; PLAN T7 l.31-32 (`commit_merge`), T14 l.45 |
| deps-F1 / contracts-2 T10 red needs the T7 body | Fixed | AC-19.d moved to T0a `ipc.rs` (CONTEXT l.168, D39; PLAN T0a l.14, T10 l.38) |
| deps-F2 / verify T14 has no edge to T0b | Fixed | PLAN T14 `[depends: T0b,T12,T13]` l.45 |
| deps-F3 T6 has to edit `git.rs` | **Partly fixed, new contradiction** | see N1 |
| deps-F4 / verify-P1 T10 capability pins | Fixed | PLAN T10 l.37 (`mock_ipc.rs`, `spec_ipc.rs`, `m9b/ipc.rs` in `[file:]` and verify) |
| deps-F5 / verify-P1 T12 command and shortcut pins | Fixed | PLAN T12 l.41 (`commands.test.ts`, `palette.test.ts`, `CheatSheet.svelte`; the verify runs `cheatsheet.test.ts` and the palette acceptance test) |
| deps-F8 T0a does not cover AC-01 to AC-07 | Fixed | PLAN T0a l.14 (`git_lib.rs`, `model.rs`); Kiểm tra phủ l.63 |
| contracts-1 `init_repo` env | Fixed | CONTEXT l.254, D28; PLAN T1 l.18-19. The caller `create_workspace_with` is in `lib.rs:536`, which T1 owns. |
| contracts-3 Header and `timeout_ms` rules | Fixed | CONTEXT › Field xung đột l.240, AC-16.e l.155, D36 |
| contracts-4 `request_conflict` naming | Fixed | AC-15.b; `Engine::request_conflict` exists at `drafts.rs:170` |
| contracts-6 Shape of `bind` | Fixed | CONTEXT › UI Lệnh UI, AC-22.e; there is no KeyG collision in `DEFAULTS`. The pixel side of the CheatSheet change is still open: see N2. |
| contracts-7 Permissions in `git.json` | Fixed | CONTEXT › IPC l.258: 25 entries, and the base matches `apidesign.json` |
| contracts-8 `companions_left_by` | Fixed | AC-20.d l.172; PLAN T10 l.37 |
| contracts-9/10 New Branch input and Keep keys | Fixed | AC-23.b l.185, AC-25.c l.197, › UI Kit `PromptDialog`, D40 |
| contracts-11 Signatures of the test helpers | Fixed | CONTEXT › Crate testkit, › Engine `git_support` l.250 |
| verify-P1 `m2_model.rs` `GIT_RUST_DEPS` | Fixed | PLAN T1 l.18 (in `[file:]` and verify) |
| verify-P2 T10 acceptance features | Fixed | PLAN T10 verify: clippy `--features acceptance`, `acceptance_m2 contract`, `m5c::`, `m6b::`, `m8b::`, `m9b::` |
| verify-P2 Windows cancel | Fixed | AC-07.f, AC-14.d `#[cfg(unix)]`, › Crate, D37 |
| verify-P2 askpass | Fixed | AC-07.a, `FIXED_ENV` with `GIT_ASKPASS=` + `env_remove("SSH_ASKPASS")`, D37 |

## 2. New findings

### N1 [P2] `request_refresh`: the skeleton is placed where T6 may not edit, and the signature cannot be implemented

Where: CONTEXT › Engine l.250; PLAN "Sở hữu" l.7; PLAN T1 l.18-19; PLAN T6 l.29.

**Placement.** PLAN l.7 puts the `request_refresh` skeleton (`todo!()`) in `crates/engine/src/git.rs`, which only T1 may touch. In the same sentence it says that T6 writes the body in `git/status.rs` through `impl GitState` and does not edit `git.rs`. Rust cannot define the same method twice. So T6 can replace the `todo!()` only by editing `git.rs`, which breaks the ownership rule. Alternatively, T6 deletes the skeleton, which is outside its `[file:]`.

**Signature.** The frozen signature is `pub(crate) fn request_refresh(&self)` on `GitState`. Its fields are exactly `events, ops, cancels, refresh, last, available`.

Computing a status needs data that `GitState` does not hold:
- the root and the `FileIndex`: `Engine.paths: Arc<Paths>`, `lib.rs:401`;
- the program, `git_env` and PATH: `EngineShared.options`;
- a thread or handle to run on.

The watcher thread (`watch.rs:78`) holds exactly these: `Arc<Paths>` and `Weak<EngineShared>`. They cannot reach `request_refresh(&self)`. To implement it, T6 would have to add fields to `GitState` (in `git.rs`, owned by T1) or change the frozen signature.

**Fix:**
- Move the skeleton of `impl GitState { request_refresh }` into `git/status.rs`. T1 writes the skeleton and T6 writes the body, the same handoff as for the other `git/*.rs` files.
- Freeze a signature that carries the inputs, for example `pub(crate) fn request_refresh(self: &Arc<Self>, paths: &Arc<Paths>, shared: &Arc<EngineShared>)`. Alternatively, T1 adds `paths: Arc<Paths>` and `shared: Weak<EngineShared>` to `GitState`.
- Update CONTEXT l.250, PLAN l.7 and PLAN l.19 together.

### N2 [P2, confidence 0.6] The `git-open` row in the CheatSheet breaks fidelity of the `shortcut-sheet` pair, and no mask decision or group is set

Where: PLAN T12 l.41, T15 l.47; CONTEXT AC-22.e, AC-28.b; GATE `fidelity`.

T12 adds `git-open` to `GROUPS`, which adds a row the artboard does not have. The plan does not say which group gets it. Every earlier command that added a row was masked under its own decision: `shortcut-sheet-light` has 12 `D59` masks for run-collection with the reason "a row the mockup predates…, pushing the rows after it down", and 94 `D70` masks.

The M10 plan only removes masks. T15 says "bỏ mọi mask M10 … mask chỉ native/D65" and D46 says masks are only for things that cannot be drawn. So T16 will likely fail `shortcut-sheet` at ≥ 98 % / SSIM 0.95, and nobody is authorised to fix it.

Fix: add a decision (D41) that sets:
- the group and position of `git-open` (for example, `requests` after `api-design`);
- that T15 masks the new row and the rows it pushes down on `shortcut-sheet-{light,dark}`, under `"phase": "D41"`. This is not `"M10"`, so GATE `no-m10-phase-masks` still holds.

### N3 [P3] The merge commit silently drops the message the user typed

Where: PLAN T7 l.31; CONTEXT Luật l.254, AC-24.b/.c.

During a merge, T7 always calls `Cli::commit_merge(dir)`, which is `--no-edit` and uses `MERGE_MSG`, "cả khi message rỗng". AC-24.c says the UI sends `git_commit(<message nguyên văn>)`, so a non-empty message typed in "Commit Merge" mode is thrown away.

Fix: use `commit_merge` only when the message is blank after trim; otherwise use `Cli::commit(dir, message)`. State this in the Luật and in the T7 contract.

### N4 [P3] Red clause budget of T6 is now 17 (over the ~15 rule)

AC-10.g was added in round 1. The T6 red now covers 17 clauses: AC-09 a–c (3), AC-10 a–g (7), AC-11 a–e (5), AC-18 a–b (2). This is above the KNOWLEDGE rule (PLAN l.11, "mỗi task red ≤ ~15 mệnh đề").

Fix: move AC-18 (`git_init`) to T0a only, or split T6 into status/init and refresh/watcher.

### N5 [P3] T1 clippy uses `--all-features`, which the plan forbids

The T1 verify (l.18) ends with `cargo clippy … --all-targets --all-features`. PLAN l.10 and `.omp/rules/rust-tests.md` both say "never `--all-features` per task".

Fix: use `--features sendrook-engine/acceptance,sendrook-engine/fixture` instead.

### N6 [P3] Stale decision range in the header

PLAN l.6 says tasks follow "Decisions D1–D30". The round-1 fixes live in D31–D40.

Fix: change it to "D1–D40".

## Checked with no finding

- **SharedOptions:** every `SharedOptions {…}` literal uses `..SharedOptions::default()`, so T1 needs no edits outside `lib.rs`.
- **Edit points:** `Engine::write` and the `publish` call sit in `ops.rs:473-523`, which T6 owns. `save_request` goes through it.
- **Code-list pins:** no test pins the length of `ERROR_CODES`/`WARNING_CODES`.
- **Menu:** `tests/menu.rs` has a `COMMAND_IDS` pin, and T10 owns it.
- **Kit guards:** no guard enumerates the kit components, so the new `PromptDialog` needs no registry file. `ui-controls.test.ts` uses a glob.
- **Shortcut editor:** `ShortcutEditor.svelte` derives its rows from `COMMAND_IDS`, so it needs no edit.
- **Verify filters:** the new filters `git::tests::`, `ac30_d`, `layering`, `mock_ipc::`, `spec_ipc::`, `m5c::`, `m6b::`, `m8b::`, `m9b::` and `ac01_e_m10` all point at existing or task-written tests. All the vitest paths exist.
- **Contract agreement:** T1 Hợp đồng chung agrees with the contract lines of T2–T14 on these points:
  - `Cli`/`Repo` signatures, `FIXED_ENV` (4 vars), `GitError` codes;
  - `GitMerge` and the Fluent keys and testids;
  - the IPC count (14 + 1), `git.json` (25 entries), `default.json` (174 → 177);
  - the capability file count (7).

## Verdict

**NEEDS-FIX.** All round-1 P1/P2 findings are fixed except deps-F3. Its fix brought in N1: the place of the `request_refresh` skeleton contradicts "T6 không sửa `git.rs`", and the frozen `&self` signature on `GitState` cannot reach root, index or options. N2 (fidelity masks for `shortcut-sheet`) should get a decision before T12/T15. N3–N6 are cheap and can go in the same pass.
