# M10 plan review 1: verify + risk lens (`[verify:]`, `M10-GATE.steps`, gix/deny/MSRV, process spawning, CI)

Reviewed 2026-12-15 against `M10-01-PLAN.md`, `M10-GATE.steps`, `M10-CONTEXT.md` (AC table, clauses, Fixture chung, › Crate, D1/D9/D18) and the repo at HEAD `6e1c6183`. The M9A/M9B precedents were also used. Spikes are in `/tmp/gixprobe/` (a crate with `gix = { version = "0.91", default-features = false, features = ["sha1","status","revision"] }`) and `/tmp/p401/` (a git fetch against a fake 401 server).

**Verdict: NEEDS-FIX** (3 P1, 4 P2, 2 P3).

## Findings

- **P1 · T1 (PLAN l.18), AC-02/AC-30.c.** `crates/model/tests/m2_model.rs:556` `ac30_d_new_rust_deps_are_exactly_the_m2_set_in_workspace_dependencies` checks one thing: the `[workspace.dependencies]` keys added since PRE_M2 must equal the union of `M2_RUST_DEPS … SPEC_RUST_DEPS`. T1 adds `gix` and `sendrook-git`, so this test goes red. The file is not in T1 `[file:]` and T1 verify does not run it. It surfaces only at GATE `test-workspace`, and no task owns the fix. M9A T1 edited this same file (`SPEC_RUST_DEPS`) and ran `--test m2_model ac30_d`.
  - Fix: add `crates/model/tests/m2_model.rs` to T1 `[file:]`, with `const GIT_RUST_DEPS: [&str; 2] = ["gix", "sendrook-git"]` chained in.
  - Fix: add `cargo test -p sendrook-model --test m2_model ac30_d` to T1 verify.
- **P1 · T10 (PLAN l.36), AC-19.** T10 adds `capabilities/git.json` and 3 permissions to `default.json`, which today has 174. Three exact pins outside T10 `[file:]` break:
  - `app/src-tauri/tests/run_ipc/mock_ipc.rs`: l.296 checks `perms.len() == 174`; l.305–313 checks the capability file set is exactly 6 files.
  - `app/src-tauri/tests/run_ipc/spec_ipc.rs:298–310` `ac22_e_capability_files_are_the_six_window_kinds`.
  - `app/src-tauri/tests/acceptance_m5a/m9b/ipc.rs`: l.158 checks the count 174; l.164–176 asserts "no new capability file".

  T10 verify runs `--test run_ipc git_ipc::`, which filters all of these out. They go red only at GATE `test-workspace`/`accept-app`.
  - Fix: add the 3 files to T10 `[file:]`.
  - Fix: add `cargo test -p sendrook-app --test run_ipc mock_ipc:: spec_ipc::` to T10 verify. libtest takes one filter, so run it twice: `… mock_ipc::` and `… spec_ipc::`.
  - Fix: add `--features acceptance --test acceptance_m5a m9b::` to T10 verify.
- **P1 · T12 (PLAN l.40), AC-22.e/AC-26.** `app/ui/src/lib/commands.test.ts:41` `EXPECTED_IDS` and l.285–291 (`ac02_b_command_ids_are_exactly_the_catalog`, `…_command_list_has_every_id_once`) pin the exact `CommandId` set. T12 adds `git-open` to `commands.ts`, but `commands.test.ts` is not in T12 `[file:]` and not in its verify. GATE `ui-test` goes red with no owner.
  - Fix: add `app/ui/src/lib/commands.test.ts` to T12 `[file:]`, plus `vitest run src/lib/commands.test.ts src/lib/shortcuts.test.ts`.
- **P2 · T10 verify.** T10 edits 11 acceptance-gated test files: `acceptance_m1/main.rs`, `m1b`, `m2/contract.rs`, `m3/contract.rs`, `m3b/contract.rs`, `m4`, `m4b`, `m4c/support.rs`, and `acceptance_m5a/{m5c,m6b,m8b}`. Each crate root is `#![cfg(feature = "acceptance")]`. T10 verify has no `--features acceptance`, and its clippy has no `--all-features`, so none of these files is even compiled before TZ.
  - Fix: add `cargo clippy -p sendrook-app --all-targets --features acceptance -- -D warnings` to T10 verify.
  - Fix: add `cargo test -p sendrook-app --features acceptance --test acceptance_m2 contract` and `--test acceptance_m5a m8b::` (plus `m5c::`, `m6b::`).
- **P2 · T14 (PLAN l.44) `[depends: T12,T13]`.** T14's verify runs `pnpm -C app/ui test:acceptance tests/acceptance/m10`, but those files come from T0b. T0b runs in its own worktree and is depended on only by TZ. If T0b is not merged when T14's worktree is cut, vitest exits 1 ("No test files found") and T14 can never go green.
  - Fix: `[depends: T0b,T12,T13]`.
- **P2 · T4/T8, AC-07.f, AC-14.d (Windows CI).** `ci.yml` runs `cargo test --workspace` on `windows-latest`. On Windows the plan only sets `CREATE_NO_WINDOW`, so cancelling kills `git.exe` but not `git-remote-http.exe`. That grandchild inherits the stdout/stderr pipes. Draining or joining the pipes after the kill then blocks on the hanging test server: either a hang or a leftover process. Nothing marks the "group dead" or hang-server tests `cfg(unix)`. Precedent: `crates/engine/src/mcp/process.rs:114–121` checks group death on Unix only ("Windows: never asked").
  - Fix: state `#[cfg(unix)]` for the group-death assertion and the hang-server cancel tests in AC-07.f and AC-14.d.
  - Fix: on Windows, `Cli::run` must not join the pipe readers after a cancel. The alternative is a Job Object.
- **P2 · T4 › Crate env, AC-07.a/c, D9/AR-101.** The probe in `/tmp/p401` shows that git still runs `SSH_ASKPASS`/`GIT_ASKPASS` when `GIT_TERMINAL_PROMPT=0`:
  - with no askpass: `could not read Username … terminal prompts disabled`;
  - with `SSH_ASKPASS=/usr/bin/true`: git ran the program, then `Authentication failed`.

  This dev shell already exports `SSH_ASKPASS=/usr/bin/false`. Neither the Cli env contract nor Fixture chung clears askpass, and user config `core.askPass` is not cleared either. A GUI askpass would therefore prompt or hang, which breaks "never prompts" and the ≤ 10 s bound.
  - Fix: Cli always sets `GIT_ASKPASS=` (empty). Git's lookup is GIT_ASKPASS → core.askPass → SSH_ASKPASS and it skips an empty value, so this disables all three.
  - Fix: also `env_remove("SSH_ASKPASS")` for ssh. Assert both in AC-07.a.
- **P3 · T2 text (PLAN l.20).** "gix 0.91 chưa có tree↔index" (gix 0.91 has no tree↔index) is false. The `status` feature pulls in `gix-diff/index`. The probe crate with exactly the T1 feature set compiles `repo.status(Discard)?.untracked_files(Files).into_iter(None)` matching `gix::status::Item::{IndexWorktree, TreeIndex}`, as well as `repo.merge_base`, `rev_walk`, `index entry.stage()` and the `Conflict` status.
  - Fix: use the built-in tree↔index pass (it has rename tracking) instead of a hand-written HEAD-tree↔index diff.
- **P3 · T13 verify (PLAN l.42).** T13 adds `locales/{en,vi}/git-conflict.ftl` but does not run `cargo test -p sendrook-i18n`, the en/vi id parity check. A miss shows up first in T14.
  - Fix: add `touch crates/i18n/build.rs && env -u CARGO_BUILD_BUILD_DIR CARGO_TARGET_DIR="$PWD/target" cargo test -p sendrook-i18n`.

## Checked OK (no finding)

- **Names, features and targets:**
  - Crate names `sendrook-{git,model,engine,app,workspace,i18n}` are correct.
  - Feature `acceptance` exists on engine (and implies `fixture`) and on app.
  - Test targets exist and compile under the right cfg: `acceptance_m5a`, `acceptance_m1`, `acceptance_m2` (auto-discovered, `#![cfg(feature="acceptance")]`), `runner` (git mods need `--features fixture`), `run_ipc`, `layering`, `i18n_codes`, `watch`, `workspace_fs`, `contract`, `bindings`, `menu`.
  - The filters `git::`, `status::`, `read::`, `cli::`, `conflict::`, `git_<x>::`, `git_` and `m10::` collide with no existing test (rg).
- **UI scripts and files:**
  - `pnpm` scripts `check`, `test` and `test:acceptance` exist.
  - The vitest default include `src/**/*.test.ts` and the acceptance include `tests/acceptance/**` cover every path in the verifies.
  - Every existing path named in the verifies exists: `src/lib/styles`, `src/lib/i18n`, `src/dev`, `ui-controls.test.ts`, `design-fixture-screens.test.ts`, `m4r/fixture.test.ts`.
- **Fidelity tools:**
  - `compare.py --evidence/--screens` takes screen names. The GATE list is exactly the 27 screens carrying the 83 `"phase": "M10"` masks (34 pairs), plus `git`.
  - `responsive.js` accepts `--check/--evidence/--port/--screens`. `responsive-git-screens` counts rows, so a run without `git*` cannot pass.
- **Gate steps:**
  - The `cargo tree` pipelines run without error at HEAD with `-i boon` (`[sendrook-engine sendrook-spec ]`).
  - No step chains independent checks with `&&`. The `$(…)` assignments fail closed under `bash -eo pipefail`.
  - `ftl-no-em-dash` is clean at HEAD.
- **gix:**
  - gix 0.91.0 exists, with rust-version 1.95 (MSRV 1.98 OK).
  - Its normal tree under the T1 features has no tokio, hyper, reqwest, openssl or curl.
  - Licences are MIT/Apache plus Zlib (`zlib-rs`, `foldhash`), all allowed.
  - `deny.toml` `multiple-versions = "allow"`.
  - `cargo deny check` on the probe with the repo `deny.toml` prints "advisories ok, bans ok, licenses ok, sources ok".
- **Environment:**
  - git is preinstalled on every GitHub runner.
  - Cancel ≤ 1 s on Unix is feasible: `setsid` puts `git-remote-http` in the leader's group, so `kill(-pid)` closes the pipes. A 401 fetch fails in under 1 s (probe).
