# Plan review round 1 — lens deps

**Verdict: NEEDS-FIX.** The graph and the width line are right. The problems are where helper files compile into several test binaries owned by different tasks, and the temp dir that concurrent verifies share.

1. **P2, T4 leaves app acceptance unbuildable until T5 (PLAN L20, CONTEXT D6 L173).** T4 makes `acceptance_m4c/support.rs` call the root `fn context()`. That file is also built by two temp targets that T5 owns: `acceptance_m4c` (`main.rs:12 mod support`) and `acceptance_m5a` (`support.rs:10`). Neither root has a `context()`, so `--features acceptance` stays red between the T4 and T5 commits, which is what D9 is meant to prevent. T4's verify never builds with that feature, so it would pass anyway. This also contradicts D6, which keeps the one expansion inside `support.rs`. `run_ipc` includes the file too (`run_ipc/support.rs:8`), so its root needs a `context()`. T4 owns that root, but the task text doesn't say so.
   - Fix: either follow D6, or give T4 those two roots and add `cargo test -p sendrook-app --features acceptance --no-run` to T4's verify.
2. **P2, `acceptance_m5a/support.rs` compiles into three engine binaries (PLAN L6, L16, L18).** It is built into `acceptance`, `runner` (`runner/support/data_scope.rs:6`) and `it` (`assertions/support.rs:8`). L6 only lists it as shared T2→T3. Except `git_init.rs`, no task owns anything under `runner/`, and only T2 owns `it/main.rs`.
   - T3's hoist has to break the nested chain `m5a/support.rs:11 → acceptance_m3b/common.rs:9 → acceptance_m3/common.rs`. Without that, clippy's duplicate-module lint fails in `acceptance`.
   - If T3 changes that chain to `use crate::…`, `runner` and `it` break, and T3 owns neither root.
   - Fix: add `runner/support/data_scope.rs` (or `runner/main.rs`) and `tests/it/main.rs` to T3's `[file:]`, or add a contract that `m5a/support.rs` stays self-contained (visibility edits only). Put `--test runner --test it --no-run` in T3's verify.
   - Related: T2 edits helpers that the 8 temp acceptance targets include (`acceptance_m4/common.rs`, `acceptance_m4c/common.rs`, `m5a/support.rs`), but its verify has no `--features acceptance` build.
3. **P2, concurrent verifies share `$TMPDIR` (PLAN L7, D12).** T2, T4, T6 and T8 can run three at a time, and the verify prefix never isolates the temp dir. It only uses `${TMPDIR:-/tmp}` for output paths.
   - http `send_stream_cancel.rs:25-40` picks any new `sendrook-*` file in `std::env::temp_dir()`. Engine `response_store.rs:210` and `snapshots.rs:205` walk that same directory.
   - Tests in other crates spill `sendrook-*` files there, so any of these checks can flake or give a false result.
   - The gate already isolates each step for this reason (GATE L5-7). Fix: add `export TMPDIR=$(mktemp -d /tmp/sendrook-task.XXXX);` to every task's verify prefix.
4. **P3, T0 has no verify (L13).** `m12t.py` (including its D4 name-mapping in `compare`) is what every task's verify relies on. T1's verify only compares each list with itself (L15). Fix: give T0 a verify on small made-up files covering a dropped row, a duplicated row and the prefix mapping. The T1→T0 edge is real; it just means T0 doesn't run alongside the code tasks as the template expects.
5. **P3, AC columns don't match CONTEXT.** CONTEXT lists T1 under AC-02 (L33) and AC-07 (L38), but PLAN T1 has `[AC: —]`. PLAN T3 carries AC-03, but CONTEXT L34 doesn't list T3.
6. **P3, skill column.** `sendrook-architecture` covers crate, Cargo-edge and layer recipes. It doesn't fit T0 (Python tool), T1/T12 (measurement) or T10 (docs); use `—` there and keep it on T11 (layering).

**What checks out:**
- **Edges:** T0→T1→{T2,T4,T6,T7,T8,T9}, T2→T3, T4→T5 and {T3,T5,T6–T9}→T11→T10→T12→TZ are all real; none is superfluous.
- **File ownership:** the six tasks in the third layer (T2, T4, T6, T7, T8, T9) own disjoint crates.
- **Cross-crate includes:** `drop.rs` and `reports.rs` contain no `crate::` or `super::` (searched), so they need no edge.
- **Other shared resources:** auth fixtures and import fixtures are only read, never moved (AC-08.c). `Cargo.lock` doesn't change, because the edits are only `autotests = false` and `[[test]]` blocks with explicit `path`.
- **Width line:** `1·1·6·2·1·1·1·1` is correct.
- **TZ:** depends on all 13 tasks, carries AC-01–08, is `[acceptance]` and must-test. That matches the pattern.