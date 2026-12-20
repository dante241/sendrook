---
description: "Rust test layout: a fixed set of test binaries per crate (autotests = false), new tests as #[path] mod lines in tests/it/main.rs or the acceptance root, scoped cargo runs; auto-loads when editing crates/**/tests/** or app/src-tauri/tests/**"
scope: "tool:edit(crates/**/tests/**), tool:write(crates/**/tests/**), tool:edit(app/src-tauri/tests/**), tool:write(app/src-tauri/tests/**), tool:edit(crates/test-support/**), tool:write(crates/test-support/**)"
condition: ".*"
---
# Rust tests: a fixed set of test binaries per crate

Auto-loads when editing `crates/**/tests/**` or `app/src-tauri/tests/**`; also the review checklist for every diff that adds a test file, a `mod` line in a test root, or a `[[test]]` entry.

Why: every test binary statically links the crate and all its deps (80–100 MB in debug) and is rebuilt per profile, feature set and engine worktree. About 190 binaries filled `target/` to 71 GB; the workspace now has 24. The table of binaries (package, target, root, required-features) is in `docs/knowledge/modules/tests.md` § Test binaries.

## Layout
- Every package with integration tests has `autotests = false` in `[package]` and one `[[test]]` block per root: `it` (`tests/it/main.rs`), plus where present `acceptance` (`required-features = ["acceptance"]`), `serial` (engine, http), and the kept roots `runner`, `layering` (engine), `run_ipc` (app), `run_cli` (cli).
- With `autotests = false` Cargo compiles only what a root reaches. A `tests/<topic>.rs` file that no root pulls in is silently never built; the guard below fails on it.
- Test files stay where they are; a root includes each one by path, so the test's full name gets the file name as prefix (`history_api::x`):

```rust
// crates/engine/tests/it/main.rs
#[path = "../history_api.rs"]
mod history_api;

// crates/engine/tests/acceptance_m5a/main.rs (#![cfg(feature = "acceptance")])
#[path = "../acceptance_m1/main.rs"]
mod m1;
mod m12c;
```

## Rules
- New test in an existing topic: add the `#[test]` to that file. Nothing else.
- New topic file `tests/<topic>.rs`: MUST add `#[path = "../<topic>.rs"] mod <topic>;` to the package's `tests/it/main.rs` (or `tests/serial/main.rs` when the test changes process-wide state: temp-dir override, scans of `temp_dir()`, child-process counts, time budgets; take `serial_guard()` there).
- New milestone acceptance suite: MUST be `mod m<N>;` in the package's acceptance root (`tests/acceptance_m5a/main.rs`; auth `tests/acceptance_m3b/main.rs`) with its files under `m<N>/`. Keep clause-coded names (`ac04_b_*`) so one milestone runs by filter: `cargo test -p <crate> --features acceptance --test acceptance m<N>::`.
- MUST NOT add a new root (`tests/<dir>/main.rs` that no root includes, or a `[[test]]` entry) unless the plan task names that binary and says why `it`, `serial` or `acceptance` cannot hold it. MUST NOT set `autotests = true` or drop `required-features = ["acceptance"]` from an `acceptance` target.
- Tests in one binary share a process and run on parallel threads: MUST NOT call `env::set_var` / `remove_var`, change the current dir, or bind a fixed port without a lock shared by every test that does it.
- Shared fixtures and helpers: include them once in the root (`#[path = "../acceptance_m4b/common.rs"] mod m4b_common;`) and reach them through `crate::`; a fixture several crates need goes to `crates/test-support`. MUST NOT copy a helper into another binary or `#[path]`-include the same file twice in one binary (clippy `duplicate_mod`).

## Running tests during a task
- Run the narrowest command: `cargo test -p <crate> --test it <file>::` (several filters after `--`: `--test it -- data_dir:: cookies::`); acceptance: `cargo test -p <crate> --features acceptance --test acceptance m<N>::`. Never `--workspace` or `--all-features` per task.
- The workspace gate (`AGENTS.md` verify line) runs once per slice or phase, not after each edit.
- Wait for the cargo job to finish; do not poll with `sleep` / `tail`.

## Self-check
```bash
cargo test -p sendrook-engine --test layering test_binaries::        # autotests off, every test file reached, acceptance needs its feature, target ceilings
git diff -U0 -- '*Cargo.toml' | grep -nE '^\+(\[\[test\]\]|autotests)'   # must be empty unless the plan names the new root
git diff --name-only --diff-filter=A -- 'crates/*/tests/*.rs' 'app/src-tauri/tests/*.rs' | awk -F/ 'NF==4' \
  | while read -r f; do m=$(basename "$f" .rs); grep -rqs "mod $m;" "$(dirname "$f")"/*/main.rs || echo "not included by a root: $f"; done
```
