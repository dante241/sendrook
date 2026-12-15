# M9A ship review: tester

HEAD `1a50ce0a`. Env `CARGO_TARGET_DIR=$PWD/target CARGO_BUILD_BUILD_DIR=$PWD/target/build-dir`. I ran every command below on 2026-12-15. Raw logs are in `/tmp/m9at/*.log`.

## Findings

- P2 · AC-07 (reducer step 2, Hợp đồng chung › Luật lint) · `crates/spec/src/schema.rs:141` · No test pins step (2), "drop a leaf that has a deeper leaf under its pointer". The mutation `i.pointer.len() > p.len()` → `<` (which disables `deeper`) passes `schema::` (6/6), `lint::` (31/31) and engine `acceptance_m5a m9a::` (135/135). A throwaway probe shows the behaviour does change. Input: 3.0 parameter `{name: a, schema: {type: 5}}`, with no `in`. Original code: one issue, `/paths/~1p/get/parameters/0/schema/type spec.schema_type`. Mutated code: also `/paths/~1p/get/parameters/0 spec.schema_required`. · Fix: add a test in `crates/spec/src/schema/tests.rs` with that input. It must assert that exactly the deeper `spec.schema_type` issue is returned and that no `spec.schema_required` appears at `…/parameters/0`.
- P3 · AC-07 (reducer step 3, `property` merge) · `crates/spec/src/schema.rs:169` · Deleting `props.dedup();` passes `schema::` (6/6). I did not show that boon ever emits the same property twice at one pointer, so this may be an equivalent mutant. · Fix (optional): one test where two `required` leaves at the same pointer share a property, asserting the merged `property` lists it once.

No P1.

## 1. Must-test ACs → tests (all 34 ACs are tier must-test)

| AC | Command (Cách verify) | Result |
|----|-----------------------|--------|
| AC-01 | `cargo test -p sendrook-model --test m3_model m9a` | PASS `test result: ok. 5 passed; 0 failed; … 53 filtered out` |
| AC-01, AC-22 | `cargo test -p sendrook-app --test bindings` | PASS `ok. 15 passed; 0 failed` |
| AC-02…AC-21 (T0a) | `cargo test -p sendrook-engine --features acceptance --test acceptance_m5a --no-fail-fast m9a::` | PASS `ok. 135 passed; 0 failed; … 834 filtered out` |
| AC-02, 14, 15, 16, 19, 20 | `cargo test -p sendrook-engine --features fixture --test runner spec_sync::` | PASS `ok. 25 passed; 0 failed; … 669 filtered out` |
| AC-03, AC-04 | `cargo test -p sendrook-workspace --lib specs::` | PASS `ok. 16 passed; 0 failed` |
| AC-03, 04, 06, 12, 13, 21 | `cargo test -p sendrook-engine --features fixture --test runner spec_store::` | PASS `ok. 28 passed; 0 failed; … 666 filtered out` |
| AC-05 | `cargo test -p sendrook-engine --test watch spec::` | PASS `ok. 6 passed; 0 failed; … 16 filtered out` |
| AC-06, 07, 09, 11 | `cargo test -p sendrook-spec --all-features --lib lint::` | PASS `ok. 31 passed; 0 failed; … 58 filtered out` |
| AC-07 | `cargo test -p sendrook-spec --all-features --lib schema::` | PASS `ok. 6 passed; 0 failed; … 83 filtered out` |
| AC-08 | `cargo test -p sendrook-spec --features fixture --lib lint::rules_tests::` | PASS `ok. 18 passed; 0 failed; … 71 filtered out` |
| AC-09 | `cargo test -p sendrook-import --test openapi refs_` | PASS `ok. 5 passed; 0 failed; … 42 filtered out` |
| AC-10 | `cargo test -p sendrook-import --features acceptance` | PASS on every binary: largest `ok. 70 passed`, plus 44, 42 and 4. No failures in the log |
| AC-10 (T0a) | `cargo test -p sendrook-import --features acceptance --test acceptance_m5a --no-fail-fast m9a::` | PASS `ok. 9 passed; 0 failed; … 33 filtered out` |
| AC-11 | `cargo test -p sendrook-spec --all-features --lib map::` | PASS `ok. 7 passed; 0 failed` |
| AC-12 | `cargo test -p sendrook-spec --release --all-features --lib perf::` | PASS `ok. 1 passed; 0 failed; … finished in 0.15s` |
| AC-13 | `cargo test -p sendrook-spec --all-features --lib doc::` | PASS `ok. 6 passed; 0 failed` |
| AC-14, 18, 19 | `cargo test -p sendrook-spec --features fixture --lib sync::tests::` | PASS `ok. 13 passed; 0 failed` |
| AC-15, 16, 17 | `cargo test -p sendrook-spec --features fixture --lib sync::update_tests::` | PASS `ok. 18 passed; 0 failed` |
| AC-19 | `cargo test -p sendrook-spec --features fixture --lib hash::` | PASS `ok. 3 passed; 0 failed` |
| AC-22 | `cargo test -p sendrook-app --test contract` | PASS `ok. 57 passed; 0 failed` |
| AC-22 | `cargo test -p sendrook-app --test run_ipc spec_ipc::` | PASS `ok. 8 passed; 0 failed; … 123 filtered out` |
| AC-22 (T0b) | `cargo test -p sendrook-app --features acceptance --test acceptance_m5a --no-fail-fast m9a::` | PASS `ok. 9 passed; 0 failed; … 134 filtered out` |
| AC-23 | `cargo test -p sendrook-app --test windows apidesign` | PASS `ok. 8 passed; 0 failed; … 52 filtered out` |
| AC-23 | `cargo test -p sendrook-app --test menu` | PASS `ok. 10 passed; 0 failed` |
| AC-23 | `vitest run src/lib/commands.test.ts` | PASS `Tests 37 passed (37)` |
| AC-23, AC-24 | `vitest run src/lib/components/apidesign/apidesign-shell.test.ts` | PASS `Tests 11 passed (11)` |
| AC-25, 26, 27 | `vitest run src/lib/components/apidesign/spec-editor.test.ts` | PASS `Tests 22 passed (22)` |
| AC-25 | `vitest run src/lib/menu-bridge.test.ts` | PASS `Tests 20 passed (20)` |
| AC-27 | `vitest run src/lib/cm/spec.test.ts` | PASS `Tests 6 passed (6)` |
| AC-28 | `vitest run src/lib/components/apidesign/spec-problems.test.ts` | PASS `Tests 9 passed (9)` |
| AC-29 | `vitest run src/lib/components/apidesign/spec-docs.test.ts` | PASS `Tests 9 passed (9)` |
| AC-30 | `vitest run src/lib/components/apidesign/spec-sync.test.ts` | PASS `Tests 8 passed (8)` |
| AC-23…31 (T0b UI) | `pnpm -C app/ui test:acceptance tests/acceptance/m9a` | PASS `Test Files 6 passed (6)`, `Tests 82 passed (82)` |
| AC-31 | `cargo test -p sendrook-engine --test codes_m4c m9a` | PASS `ok. 3 passed; 0 failed; … 20 filtered out` |
| AC-31 | `touch crates/i18n/build.rs; cargo test -p sendrook-i18n` (no build-dir) | PASS: `ok. 1`, `ok. 7`, `ok. 10 passed; 0 failed` |
| AC-32 | `python3 tools/fidelity/compare.py --evidence …/evidence/fidelity --screens apidesign,main,…,shortcut-sheet` | PASS `14 / 14 pass`. `apidesign-light` 99.59 % / SSIM 0.995; `apidesign-dark` 99.53 % / 0.994. Afterwards the tree was clean. With a fresh `--evidence /tmp` dir it reports "missing capture", because it scores the committed captures |
| AC-33 | `node tools/fidelity/responsive.js --check --evidence …/evidence/responsive` | PASS `(committed report, current source)` |
| AC-33 | `vitest run src/lib/styles/contrast.test.ts` | PASS `Tests 150 passed (150)` |
| AC-34 | `gate_run.py M9A-GATE.steps` | PASS 33/33 in `.cache/ckit/gate/M9A-GATE/last.json` (06:54, HEAD `22d959e3`; later commits touch only docs). I re-ran the cheap steps: fmt, ftl-no-em-dash, lock-allowlist, import-goldens-unchanged, no-new-test-binaries and format-version-10 all PASS. `rg MAX_REF_CHAIN crates/spec` is empty (AC-09, one resolver) |

## 2. Mutation (each file `git diff --quiet` before, `git checkout --` after, clean after each)

| # | Area / AC | file:line, what was broken | Scoped test | Result |
|---|-----------|----------------------------|-------------|--------|
| M1 | spec lint, AC-06 | `crates/spec/src/lint/rules.rs:114`, `is_some_and(char::is_lowercase)` → `is_uppercase` | `--all-features --lib lint::` | FAIL ✓ (21 failed) |
| M2 | schema check, AC-07 | `crates/spec/src/schema.rs:141`, `deeper`: `i.pointer.len() > p.len()` → `<` (step 2 off) | `--lib schema::` (also `lint::`, engine `m9a::`) | **SURVIVED** (see P2) |
| M2d | schema check, AC-07 | `crates/spec/src/schema.rs:125`, noise `want == ["$ref"]` → `!=` | `--lib schema::` | FAIL ✓ (1 failed) |
| M3 | positions, AC-11 | `crates/spec/src/map.rs:50`, `col() + 1` → `col()` | `--lib map::` | FAIL ✓ (7 failed) |
| M4 | generate, AC-14 | `crates/spec/src/sync.rs:246`, `included.contains(add:…)` → `!included.contains` | `--lib sync::tests::` | FAIL ✓ (7 failed) |
| M5 | sync conflict, AC-15 | `crates/spec/src/sync.rs:619`, `if base == Some(&group_hash(&ours))` → `!=` | `--lib sync::update_tests::` | FAIL ✓ (9 failed) |
| M6 | sync moved, AC-17 | `crates/spec/src/sync.rs:567`, deleted `matching.moved.insert(request.id, link.operation);` | `--lib sync::update_tests::` | FAIL ✓ (1 failed) |
| M7 | sync orphan, AC-15/16 | `crates/spec/src/sync.rs:117`, `&& !spec_ops.contains_key(&l.operation)` → no `!` | `--lib sync::update_tests::` | FAIL ✓ (3 failed) |
| M8 | undo, AC-20 | `crates/engine/src/spec_sync.rs:223`, `Some((r, _)) if r == a` → `r != a` | engine `--test runner spec_sync::` | FAIL ✓ (3 failed) |
| M9 | stale revision, AC-04 | `crates/workspace/src/specs.rs:130`, `if let Some(expected) = expected` → `= None::<&str>` (check dropped) | workspace `--lib specs::` | FAIL ✓ (1 failed) |
| M10 | spec store path guard, AC-03.g | `crates/workspace/src/specs.rs:96`, `if !real.starts_with(&root)` → `if false && …` | workspace `--lib specs::` | FAIL ✓ (1 failed) |
| M11 | watcher self-write skip, AC-05 | `crates/engine/src/watch.rs:84`, `(changed.revision.is_some() && changed.revision == own)` → `(false && …)` | engine `--test watch spec::` | FAIL ✓ (1 failed) |
| M12 | UI problems sort, AC-28 | `app/ui/src/lib/components/apidesign/SpecProblems.svelte:16`, `RANK {error: 0, warning: 1}` → `{error: 1, warning: 0}` | `vitest run …/spec-problems.test.ts` | FAIL ✓ (5 failed) |
| M13 | editor reveal, AC-25/28.d | `app/ui/src/lib/components/apidesign/SpecEditor.svelte:64`, `selection: { anchor: pos }` → `anchor: 0` | `vitest run …/spec-editor.test.ts` | FAIL ✓ (1 failed) |
| M2e | schema merge, AC-07 | `crates/spec/src/schema.rs:169`, deleted `props.dedup();` | `--lib schema::` | SURVIVED (P3, possibly equivalent) |

Score: of the 13 required areas, 12 mutants were killed and 1 survived (M2, the reducer's step 2). The other schema mutant M2d was killed.

## 3. `[manual]` clauses

- AC-23.h: ⌘S/⌘Z from the real macOS native menu reaching the ApiDesign bridge. The browser fixture cannot check this, because the native menu lives outside the webview. The bridge itself is covered by fake menu events (`menu-bridge.test.ts` 20/20, AC-25). The user checks it in the built app at ship.
- AC-32.e: native ApiDesign window chrome (traffic lights, vibrancy). The browser fixture cannot check this; it is native window chrome, which Tauri screenshots do not capture, and it is masked in `screens.json`. The user checks it visually at ship.

Tree at end: `git status --porcelain` shows only ` M AGENTS.md` and `?? .omp/rules/rust-tests.md`, both there before I started, plus this report.
