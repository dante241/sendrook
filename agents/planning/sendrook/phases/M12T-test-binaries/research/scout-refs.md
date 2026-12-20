# Scout: references to test binaries (M12T)

I couldn't write `agents/planning/sendrook/phases/M12T-test-binaries/research/scout-refs.md`: this session's tools are read-only (no write or edit). Everything below has to be pasted into that file by whoever has write access. Counts come from grep; "~" means the line was truncated in the output and I estimated.

**1. Live files naming a test binary**
- **`.omp/rules`**: `--test layering` once each in `rust-crate-manifest.md:18`, `rust-feature-crates.md:20`, `rust-infra-crates.md:34`, `rust-protocol-crates.md:28` and `rust-pure-crates.md:27`. `rust-tests.md:17,21` only uses `<bin>`, `acceptance_m<latest>` and `tests/acceptance/main.rs`.
- **`.omp/skills/sendrook-architecture/SKILL.md:68`**: `--test layering ratchet`.
- **`agents/KNOWLEDGE.md`**: lines 44, 80, 92, 153, 157–159 name `translator`, `runner`, `bindings`, `i18n_codes`, `contract`, `acceptance_m5a` and `layering`. These are dated entries, so they could be left as history.
- **`docs/knowledge/`**: 42 files (13 flows, 29 modules).
  - Heaviest: `modules/engine.md:403` (~110 refs, ~75 names: every engine binary), `modules/import.md:63` (26 names), `modules/app.md:150,212` (~30), `modules/tests.md` (lines 4–14, 25, 29–31, 67; describes the current layout and must be rewritten), `flows/send-request.md:126` (~28), `flows/history.md:81`, `modules/cli.md:59`, `modules/http.md:66`, `modules/model.md:144`, `modules/workspace.md:295`, `modules/script.md:39`, `modules/auth.md:35`.
  - The rest have 1–4 refs each.
- **`crates/**` and `app/src-tauri/**`**: 81 files.
  - Mostly `//! Run: cargo test … --test acceptance_m5a mXX::` doc comments (about 60 files, one per milestone `mod.rs`).
  - Also `runner/main.rs:5`, `assertions/main.rs:4`, `acceptance_m4/CLAUSES.md:7-10` and `console.rs:956`.
  - Five string literals in test code tell the user to run `UPDATE_BINDINGS=1 cargo test -p sendrook-app --test bindings`: `bindings.rs:790`, `contract.rs:1839`, `run_ipc/extensions_ipc.rs:355`, `git_ipc.rs:263`, `mock_ipc.rs:228`.
- **Not affected:**
  - `.github/workflows/ci.yml` only runs `--workspace`. The brief says CI names binaries; it doesn't.
  - The `AGENTS.md` verify line is workspace-level.
  - `scripts/`, `tools/` and `app/ui/package.json` have no refs.
  - There is no Makefile, justfile or `.cargo` alias, and no nested `AGENTS.md`.
- **`GATE.steps`**: 11 files, all for shipped phases: M8B, M9A, M9B, M10, M11A, M11B, M12A, M12B, M12C, M12R (plus `M12R-SLICE.steps`).
  - M12B has about 27 lines, M12C about 35, the others 4–12.
  - These are only half history: `STATE.md:64` still plans a re-run of `gate_run.py M12B-GATE.steps --failed` (AC-34).
- **Historical planning docs** (PLAN, CONTEXT, VERIFICATION): 152 files, counted only.

**2. Ranking in live files** (files containing `--test <name>`)

| Name | Files |
|---|---|
| `acceptance_m5a` | 82 (plus ~60 lines in steps files) |
| `runner` | 23 |
| `layering` | 19 |
| `run_ipc` | 13 |
| `bindings` | 11 |
| `run_cli` | 11 |
| `contract` | 6 |
| `i18n_codes` | 3 (plus 6 in steps files) |

Next are `acceptance_m1`, `acceptance_m3b` and `windows`/`ipc`.

**3. Code that depends on a binary's own name or path**

**Tests that re-run their own binary with a test-path filter.** Each breaks once the module moves one level deeper:
- **`crates/engine/tests/runner/git_init.rs:210`** passes `"git_init::init_ignores_inherited_variables_naming_another_repository" --exact` and only checks `status.success()`. If nothing matches, the child runs 0 tests, still succeeds, and the test passes without testing anything.
- **`app/src-tauri/tests/ipc.rs:252`** passes `--exact startup_ms_is_logged_once`. A wrong path fails loudly (`lines.len()==1`).
- **`app/src-tauri/tests/run_ipc/rpc_live.rs:548`** uses `CHILD="rpc_live::ac19_i_child_probe_reports_the_stdio_path"` and expects "1 passed", so it fails loudly.
- **`app/src-tauri/tests/acceptance_m5a/m7b/ipc.rs:313`** uses `CHILD="m7b::ipc::…"`. It is fine only if `m7b` stays at the root of the acceptance binary.
- `crates/engine/src/transform.rs:387` falls back to `current_exe()` but doesn't depend on a name. Tests pass the worker via `env!("CARGO_BIN_EXE_*")` (`sendrook`, `sendrook-app`, `sendrook-transform-worker`), which keeps working for every test target.

**Tests that read other test files by path.** Moving or renaming these files breaks them:
- `crates/engine/tests/layering.rs` is read by `acceptance_m3/layering.rs:89`, `acceptance_m3b/layering.rs:106` and `layering/moved/mock.rs:162`.
- `tests/acceptance_m1/layering.rs` is read by `layering/m12c.rs:54`.
- `crates/model/tests/m2_model.rs` (`M12R_RUST_DEPS`) and `app/src-tauri/tests/acceptance_m2/contract.rs` (`LATER_RUST_DEPS`) are read by `layering/moved/{ai,load,mock,platform,proto_mqtt,report}.rs`.
- `app/src-tauri/tests/acceptance_m2/contract.rs:643-652` (`PRIOR_RUST_SUITES`) checks test and assert counts per file for the engine `acceptance_m1/*.rs` and the app `acceptance_m1/main.rs` / `acceptance_m1b/main.rs`.
- About 25 app tests do `read("tests/contract.rs")`, `read("tests/bindings.rs")` or `read("tests/acceptance_m2/contract.rs")`, for example `bindings.rs:462-524`, `trust_ipc.rs:32`, `acceptance_m5a/main.rs:63`, `m12b/ipc.rs:727-731` and `run_ipc/{extensions,plugins,rpc,session}_ipc.rs`.
- Fixture paths: `tests/acceptance_m5a/fixtures/history-v1.sqlite` (4 sites) and `crates/import/tests/acceptance_m4/fixtures` (about 9 sites in cli, engine and app).

**`#[path]` includes: 89 files, about 120 attributes.**
- Shared files are pulled into many binaries: `acceptance_m3/common.rs` and `acceptance_m3b/common.rs` into about 30 top-level engine binaries; `acceptance_m5a/*` into `runner`, `run_cli` and `run_ipc`; `import/tests/acceptance_m4c/drop.rs` into cli, engine and app.
- Merging an includer and its includee into one binary triggers clippy `duplicate_mod` (already noted at `docs/knowledge/modules/tests.md:14`) and duplicate items.
- Moving a file one level deeper changes every relative path it uses.

**Layout guard and other sites:**
- **`layering/arch.rs:445-498`** has `rule_scope("rust-tests")`, which requires the `scope:` frontmatter of `rust-tests.md` to contain `(crates/test-support/`. Keep that when editing the rule.
- No test checks that every `tests/*.rs` is registered or lists binaries. The src scans in `statics`, `spawns`, `m12r` and `cycles` skip `tests`. `m2_model/ids.rs:70` scans `app/src-tauri/tests` by content only.
- **`[[test]]` entries**:
  - auth: `acceptance_m3b`
  - cli: `acceptance_m1`, `acceptance_m3b`
  - engine: `acceptance_m1`, `acceptance_m3b`, `acceptance_m4r`
  - app: `acceptance_m1`, `acceptance_m3b`
  - All other acceptance suites are `#![cfg(feature="acceptance")]` binaries that build empty without the feature.
- `CARGO_TARGET_TMPDIR "/cli-data-<bin>"` appears as a literal in 12 cli tests. The dirs stay distinct after a merge but the names go stale.
- **Process-wide state:**
  - `set_var` runs inside `call_once` in engine `acceptance_m5a/m10/git_lib.rs:427` and `m7b/mcp_stdio.rs:59`; both already share one binary.
  - `bindings.rs:781` reads `UPDATE_BINDINGS`.
  - The M12B and M12C gates run `m7b::mcp_eras::ac13_j -- --test-threads=1`, so that test is sensitive to running in parallel.
- No test calls `cargo test --test` nested. Nested `cargo metadata/tree/deny` calls are in `layering*`, `acceptance_m1,m3,m3b,m4b,m4r/layering.rs` and `codes_m4c/m7a,m7b.rs`. The `target/acceptance-i18n-probe` probe is at `acceptance_m1/i18n.rs:288`.

**4. `rust-tests.md` lines on test layout, verbatim**
- "MUST NOT add a new top-level `tests/<name>.rs` or `tests/<dir>/main.rs`, and MUST NOT add a `[[test]]` entry to a `Cargo.toml`, unless the plan task names that binary explicitly and says why an existing one cannot hold it."
- "New behaviour tests go, in this order: 1. a `#[cfg(test)] mod tests` in the source file, when the test needs no public-API boundary; 2. an existing integration binary of the same topic (append to `tests/<topic>.rs`, or add `mod <x>;` in an existing `tests/<dir>/main.rs`)."
- "New milestone acceptance suites become a module of the crate's existing acceptance binary, not a new `acceptance_m<N>/main.rs`. Use `tests/acceptance_m<latest>/main.rs` until the suites are merged into one `tests/acceptance/main.rs`, adding `mod m<N>;` with the files under `m<N>/`. Keep `#![cfg(feature = "acceptance")]` and clause-coded test names (`ac04_b_*`) so one milestone stays runnable by filter: `cargo test -p <crate> --features acceptance --test <bin> m<N>::`."
- "Shared fixtures and helpers live in one module per binary (`support.rs` / `common.rs`). Never copy them into a new binary."
- "Run the narrowest command: `cargo test -p <crate> --test <bin> <filter>` (add `--features acceptance` for acceptance suites). Never `--workspace` or `--all-features` per task."
- The self-check block uses `git diff --diff-filter=A` on `tests/*.rs`, `tests/*/main.rs` and `+[[test]]`. M12T itself adds `tests/it/main.rs` and `tests/acceptance/main.rs`, so that check will flag the phase unless the plan names those binaries and says why, as the rule requires.

**Decisions for the planner**
1. If `m<N>` stays at the root of `tests/acceptance/main.rs`, every acceptance ref only changes `--test acceptance_m5a` to `--test acceptance` and its filters stay valid. That is about 80% of all refs.
2. Fix the four re-run filters, especially `git_init.rs`, which would otherwise pass while testing nothing.
3. Decide whether `contract.rs`, `bindings.rs`, `layering.rs`, `m2_model.rs`, `acceptance_m2/contract.rs` and `acceptance_m1/*` keep their paths. Otherwise about 40 path-reading assertions need updating.
4. Untangle the cross-binary `#[path]` includes before merging, because of `duplicate_mod`.