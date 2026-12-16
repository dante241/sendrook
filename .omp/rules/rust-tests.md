---
description: "Rust test layout: no new integration-test binaries, milestone suites as modules, scoped cargo runs; auto-loads when editing crates/**/tests/** or app/src-tauri/tests/**"
scope: "tool:edit(crates/**/tests/**), tool:write(crates/**/tests/**), tool:edit(app/src-tauri/tests/**), tool:write(app/src-tauri/tests/**), tool:edit(crates/test-support/**), tool:write(crates/test-support/**)"
condition: ".*"
---
# Rust tests: keep the number of test binaries flat

Auto-loads when editing `crates/**/tests/**` or `app/src-tauri/tests/**`; also the review checklist for every diff that adds a test file or a `[[test]]` entry.

Why: Cargo builds every `tests/*.rs` file and every `tests/<dir>/main.rs` as its own binary. Each one statically links the crate and all its deps (80–100 MB in debug) and is rebuilt per profile and feature set (`clippy --all-targets --all-features`, `test`, `test --release --all-features`) and per engine worktree. About 190 test binaries filled `target/` to 71 GB and each worktree to 22 GB.

## Rules
- MUST NOT add a new top-level `tests/<name>.rs` or `tests/<dir>/main.rs`, and MUST NOT add a `[[test]]` entry to a `Cargo.toml`, unless the plan task names that binary explicitly and says why an existing one cannot hold it.
- New behaviour tests go, in this order:
  1. a `#[cfg(test)] mod tests` in the source file, when the test needs no public-API boundary;
  2. an existing integration binary of the same topic (append to `tests/<topic>.rs`, or add `mod <x>;` in an existing `tests/<dir>/main.rs`).
- New milestone acceptance suites become a module of the crate's existing acceptance binary, not a new `acceptance_m<N>/main.rs`. Use `tests/acceptance_m<latest>/main.rs` until the suites are merged into one `tests/acceptance/main.rs`, adding `mod m<N>;` with the files under `m<N>/`. Keep `#![cfg(feature = "acceptance")]` and clause-coded test names (`ac04_b_*`) so one milestone stays runnable by filter: `cargo test -p <crate> --features acceptance --test <bin> m<N>::`.
- Shared fixtures and helpers live in one module per binary (`support.rs` / `common.rs`). Never copy them into a new binary.

## Running tests during a task
- Run the narrowest command: `cargo test -p <crate> --test <bin> <filter>` (add `--features acceptance` for acceptance suites). Never `--workspace` or `--all-features` per task.
- The workspace gate (`AGENTS.md` verify line) runs once per slice or phase, not after each edit.
- Wait for the cargo job to finish; do not poll with `sleep` / `tail`.

## Self-check
```bash
git diff --name-only --diff-filter=A -- 'crates/*/tests/*.rs' 'crates/*/tests/*/main.rs' 'app/src-tauri/tests/*.rs' 'app/src-tauri/tests/*/main.rs'   # must be empty
git diff -U0 -- '*Cargo.toml' | grep -n '^\+\[\[test\]\]'                                                                                     # must be empty
```
