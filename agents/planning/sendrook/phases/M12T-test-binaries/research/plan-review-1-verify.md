# Plan review round 1 — lens verify

**Verdict: NEEDS-FIX.** The plan is sound, but 9 checks are wrong: 4 gate steps can never fail, 3 always fail, and the T1 verify and T0 `snapshot` fail by design.

**What I checked (read-only, no cargo build):**
- **Shell:** `gate_run.py:97` runs every step as `bash -eo pipefail -c`. I ran small probes in that mode to confirm the two shell findings.
- **Features (`cargo metadata`):** `acceptance` exists on engine, app, cli, import, script and auth; `fault-injection` on workspace. Every `--features` use in the plan is valid. Repeating `--test` and passing several `-p` is valid cargo usage.
- **`#[path]` (rustc and clippy-driver in /tmp):** a file loaded through `#[path]` is treated like `mod.rs`, so its child `mod common;` resolves to `tests/common/mod.rs`. CONTEXT:188 is correct. Loading that file twice fails `clippy::duplicate_mod` under `-D warnings`, so D5's hoisting is needed.
- **Manifest semantics:** `autotests = false` does not change benches or examples, and the workspace has none anyway. A target with `required-features` is silently skipped under `cargo test --workspace` with default features, which is what AC-05.c expects.

**Findings:**
1. **P1, GATE:70-71, 202-203, 211:** the git pathspecs `'crates/*/tests'` and `'crates/*/src'` match no crate files (`git ls-files` returns 0 and 0). As a result `ignore-count` reads base 2 / now 2 and misses `crates/engine/tests/console.rs:962`. `product-unchanged` and `no-test-file-moved` only check app. Fix: use `'crates/*/tests/*'` and `'crates/*/src/*'` (1001 and 398 files).
2. **P1, GATE:83:** `! rg -q -F 'until the suites are merged'` is not the last command, and `set -e` ignores a failing `!` command. The AC-06.e check never fails. Fix: `if rg -q …; then exit 1; fi`.
3. **P1, GATE:115:** http has 0 calls to `override_temp_dir(` today, and T8 adds none. `rg -c` then exits 1, pipefail fails the line `h=$(…)`, and the step aborts. Probed: exit 1.
4. **P1, GATE:121-123 (and AC-03.e, T5 contract line 23):** `rg -c 'generate_context!'` counts doc comments: `cookies_ipc.rs:2`, `history_ipc.rs:2,87`, `windows.rs:2`, `acceptance_m4c/support.rs:101`. That is 5 lines before any real call, so "≤ 3" fails. Fix: count `'generate_context!\('` instead.
5. **P1, PLAN:15 (T1 verify):** `compare before before` cannot pass a D4 compare. For example, `history_api x` should map to `history_api::x`, which the same file does not contain. Fix: check row counts or headers here, not `compare`.
6. **P1, CONTEXT:133 (T0 `snapshot`):** `Running tests/acceptance_m5a/main.rs (target/debug/deps/acceptance_m5a-<hash>)` does not say which package. The path is relative to the package (seen in old gate logs), and with build-dir unset the exe name has no package in it. Today `acceptance_m5a` exists in 5 packages and `acceptance_m1` in 3; after the phase `it` exists in 12. Fix: map exe to package and target with `cargo test --no-run --message-format=json`, then run each exe with `--list`. T0 is `[trivial]` with no verify, so nothing would catch this.
7. **P2, D6 (CONTEXT:173) contradicts T4 (PLAN:20):** D6 keeps the expansion inside `acceptance_m4c/support.rs`. T4 has `support.rs` call `crate::context()` instead.
   - With T4's version, the `run_ipc` root needs its own `fn context()`, which T4 doesn't list.
   - Between T4 and T5, the temporary `acceptance_m4c` and `acceptance_m5a` roots have no `crate::context()` and stop building. The T4 verify doesn't build with `--features acceptance`, so this goes unnoticed.
   - T2 has the same blind spot: it edits acceptance helpers and only builds with default features. Fix: add `cargo test -p <crate> --features acceptance --no-run` to the T2 and T4 verifies.
8. **P2, PLAN:16 and 28 (T2/T8 verify):** these don't use a private TMPDIR. `response_store.rs:210` and `snapshots.rs:205` scan `std::env::temp_dir()`, and up to 3 tasks run at once (D12). Other tasks' spill files then show up in the scan and cause false failures. Fix: add `export TMPDIR=$(mktemp -d …)` as the gate does.
9. **P2, CONTEXT:135 vs AC-01.a (CONTEXT:44):** `binaries` only checks engine ≤ 5, total ≤ 30 and `required-features`, but AC-01.a asks for an exact match with the 24-row table. A missing `serial` or an extra binary would still pass. AC-03.d ("`m9b/mock.rs` not in `it`") isn't checked by `binaries` or by the guard.
10. **P2, refs (CONTEXT:136):** the current rule already has `--test <bin>` placeholders at `rust-tests.md:17,21`, and the rewritten rule will likely have more. `refs` must skip `<…>`, or the T10 verify fails.
    - Separately, `refs` only proves that the target exists. A rewritten old-phase line that drops the prefix, e.g. `--test it foo` instead of `it history_api::foo`, selects 0 tests and still passes.
11. **P3, GATE:60, 63, 66:** `compare-edge` greps only the last path segment (`${name##*::}`). A common short name passes trivially. Grep the full `cut -f4` name instead.
12. **P3, disk (D12, CONTEXT:179):**
    - **Cold rebuild:** `CARGO_BUILD_BUILD_DIR` is set in the environment, and 18 of the 19 GB is warm cache in `target/build-dir` (7.1 GB debug, 11 GB release). `target/debug/deps` is empty, so unsetting the variable makes T1 a cold full rebuild, and the gate adds about 11 GB for release. Either delete `target/build-dir` before T1 or note the roughly 20 GB growth.
    - **RSS sampling:** sample `ps -A -o rss=,ucomm=` (`ucomm` gives the basename). RSS leaves out compressed memory, so record `vm_stat` and swap with each run.