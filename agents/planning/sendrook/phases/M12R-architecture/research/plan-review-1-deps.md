# M12R plan review 1 — lens: deps (Phụ thuộc đúng · Nghiệm thu · Skill đúng)

Verdict: **NEEDS-FIX** (1 blocker, 4 must-fix, 4 minor)

Method: parsed every `[file:]`/`[depends:]` of M12R-01-PLAN.md, took the transitive closure, and checked each unordered
pair for path-prefix overlap the same way the engine does (`overlaps()` in `~/.omp/agent/extensions/ckit-engine.ts:249-258`;
`engine_ready` builds `busy` from EVERY in_progress task, worktree tasks included, :858-866). Then checked the symbols each
task moves with `rg` to find files the task must edit but does not list.

## Findings

### F1 [P0] Holding T0 in a worktree until TZ deadlocks `engine_ready` (PLAN l.7 "T0 chạy trong worktree tới TZ", CONTEXT D20 l.165, T0 l.100)
T0 owns `crates/engine/tests/layering/m12r.rs` and `crates/engine/tests/acceptance_m5a/m12r/`. T2, T7, T8, T9, T10 and T20
list the directory `crates/engine/tests/`, which is a path prefix of both. `engine_ready` skips any pending task that overlaps
an in_progress task's files, and a worktree task counts as in_progress. Nothing narrows that check for worktrees.
The engine walks tasks in plan order, and T0 is listed after T32. After T1, the engine marks T2 first, so T0 and T17 wait.
Once T2 is done, T0 starts and stays in_progress. From then on T7 (then T8, T9, T10, T20) can never be marked ready, and T7
is on the critical path, so the whole phase stops.
`engine_ready {worktree:true}` applies to the whole call, so the orchestrator cannot put only T0 into a worktree.
Fix: keep T0 out of the engine's in_progress set while it waits. Options:
(a) The tester writes the suite in a slice worktree opened with `engine_worktree open`, outside the plan. The plan's T0 then
gets `[depends: T30]` and is merged with `engine_worktree merge` (or committed) just before TZ.
(b) Change T0 `[depends:]` to T30 and dispatch the tester then.
Also state in the "Thực thi" line how T0 gets into a worktree.

### F2 [P1] `Cargo.lock` is in no task's `[file:]`, and T4‖T6 and T5‖T6 race on it (PLAN l.4, T4 l.26, T5 l.28, T6 l.30)
`Cargo.lock` is tracked (`git ls-files`). Every task that adds a crate or a dependency edge rewrites it:
T2, T3, T4 (engine → process), T5 (git dev-dep process), T6 (new crate platform), T8, T9, T10, T19, T20, T22, T24, T26, T30.
T4, T5 and T6 have no dependency path between them, so two agents rewrite the same lock file concurrently. `engine_advance`
commits only the files listed, so the lock is never committed with its task, and the scope check in execute.md (l.66) flags
it as an out-of-scope change.
Fix: add `Cargo.lock` to the `[file:]` of every task that changes a manifest. That serialises T4/T5 with T6; update the
width line to match.

### F3 [P1] T17 does not list 5 callers it must edit; one of them (`mcp.rs`) is owned by the parallel task T4 (T17 l.58)
`canonical_root` and `checked` move from send.rs to paths.rs, but these files import them via `crate::send`:
- `auth.rs:19`
- `grpc.rs:29`
- `mcp.rs:35`
- `ops.rs:17`
- `soap.rs:16`
T17's `[file:]` lists only `assertions/schema.rs` among the callers. A clean cutover (no re-export shim) must edit all 5.
`crates/engine/src/mcp.rs` is in T4's `[file:]`, and T4‖T17 → two tasks write the same file with no ordering.
Fix: add the 5 files to T17's `[file:]`. The engine then serialises T17 against T4.

### F4 [P2] T18 does not list the public callers of `report::diagnostic` in cli and app (T18 l.60)
`report::diagnostic` is a `pub fn` in `pub mod report`. It is called from:
- `crates/cli/src/main.rs:682`
- `crates/cli/src/mock.rs:53,84,112,114,181`
- `app/src-tauri/src/monitors.rs:145`
None of these files is in T18's `[file:]`, and T18's verify builds only the engine. T18 runs in parallel with S2, so the
cli/app break shows up in the slice gate after T7 and gets blamed on S2.
Fix: add the 3 files to T18 and `cargo check -p sendrook-cli -p sendrook-app --tests` to its verify. Ordering is still fine:
T20 rewrites these files and runs after T18.

### F5 [P2] T0 assumes an engine dev-dep on `sendrook-platform` that no task adds (T0 contract l.101, T10 l.41)
T0's contract says the engine dev-deps on storage, platform, proto-mqtt and test-support are added by T2/T9/T10/T30, and T0
does not edit `Cargo.toml`.
- T2 adds test-support.
- storage is already a normal dependency (T8).
- T30 explicitly adds proto-mqtt.
- T10's text and contract only move the keyring deps from engine to platform; neither mentions an engine → platform dev-dep.

Result: `acceptance_m5a/m12r` will not compile at TZ.
Fix: say it in the T10 or T30 contract. platform does not depend on engine, so there is no cycle.

### F6 [P2] Parallel branches share one working tree but every verify builds `sendrook-engine` (PLAN l.4, l.6, l.7)
The pairs that run in parallel are T2‖T18, T3‖T17/T18, T4‖T6‖T17‖T18, T14‖T27 and T22‖T28. Each verify compiles the other
agent's half-finished engine edits. Also, `members = ["crates/*"]` puts a half-created `crates/process`, `crates/platform` or
`crates/load` into the workspace immediately.
The slice gates after T7, T16 and T26 also run while T17/T18, T27 or T28 have uncommitted edits in the tree. Result:
spurious reds, which cost retries and can trip the doom-loop guard (3 identical failures blocks the task).
The plan sets up a worktree only for T0. M12A, by contrast, dispatched its Rust tasks with `engine_ready {worktree:true}`.
Fix: dispatch the parallel code tasks with `worktree:true`, or run each slice gate only once the parallel branch is idle.

### F7 [P3] T13 does not list workspace tests it must change (T13 l.47)
T13's contract puts `fail_after_writes` behind `cfg(any(test, feature="fault-injection"))` and requires cfg-gating the test
modules that use it. These files use it and are not in T13's `[file:]`:
- `crates/workspace/tests/examples.rs:14,250`
- `crates/workspace/tests/vars.rs:16,606`

T13 is sequential, so this is not a race, but the scope check will flag the edits.

### F8 [P3] T27 does not list `mcp.rs` and `grpc/run.rs` (T27 l.84)
Both import `crate::session::PREVIEW_BYTES` (`mcp.rs:37`, `grpc/run.rs:24`). With `PREVIEW_BYTES` moved to model and no
shim, both files must change, and they are not in `[file:]`. No parallel owner after T13, so this is only a scope-check issue.

### F9 [P3] Unnecessary edges and an overstated width (PLAN l.4, T14 l.49, T27 l.84, T19 l.65)
- `T14 → T13` and `T27 → T13` are not needed. T13 touches only `crates/workspace/*`, `crates/engine/Cargo.toml` and
  `statics.rs`. T14's shared files (`lib.rs`, `moved.rs`) and T27's (`model/src/lib.rs`) were last written by T12 or
  earlier, so both can depend on T12. That gives T13‖T14 and removes one step from the critical path.
- `T19 → T18` is implied already (T16 → … → T8 → T18).
- The claimed tier "T0 T2 T17" cannot happen. T17's `layering/cycles.rs` and T0's files sit under T2's and T7's
  `crates/engine/tests/` prefix, so the engine runs T17 only beside T3–T6, not beside "S2 T2–T7".

## Nghiệm thu
- T0 `[trivial][acceptance]` and TZ `[acceptance]` exist.
- TZ depends on all 33 other tasks and carries AC-01..AC-07; all 7 ACs are must-test in CONTEXT (l.34-40).
- TZ's verify is `gate_run.py M12R-GATE.steps`.

All correct. The only problem is how T0 interacts with the engine (F1, F5).

## Skill đúng
- Every code task (T1–T30) has `sendrook-architecture` and `karpathy-guidelines`; both exist (`.omp/skills/`,
  `~/.omp/skills`).
- T0 and T31 have `sendrook-architecture`.
- T32 has `[trivial]` and `[skill: —]` (measuring and docs), which is acceptable.

No skill gaps.

## Checked and OK
The write order of the shared files is a real dependency chain in the plan:
- `layering.rs` / ARCHITECTURE.md / architecture-index: T1 → T2 → T3 → T6 → T8 → T9 → T10 → T19 → T20 → T22 → T24 → T26 → T30
- `error.rs`: T18 → T8 → T9 → T16 → T29 → T30
- `SharedOptions` / `lib.rs`
- `acceptance_m1/layering.rs`
- `moved.rs`

Other results:
- No task edits `clippy.toml` except T7, and no task edits `deny.toml`.
- Dev-deps are not checked by `violations()` (`layering.rs:244`), so T5's git → process dev-dep needs no `allowed()` edit.
- T28 vs T22–T26: `send.rs` and `session.rs` do not reference the mock/ai/load/report modules, so there is no hidden overlap.
