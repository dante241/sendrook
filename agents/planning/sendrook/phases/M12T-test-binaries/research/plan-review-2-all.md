# Plan review round 2

**Verdict: NEEDS-FIX.** All 12 round-1 fixes are applied. Two of them introduce new defects (1 P1, 3 P2). I ran the shell snippets under `bash -eo pipefail`; no cargo build or test.

**Fixes applied (item → where):**
1. CTX:176 (D6); PLAN:19 (T4 file list now includes `acceptance_m4c/main.rs` and `acceptance_m5a/main.rs`, verify adds `--features acceptance --no-run`); GATE isolation-sites uses `tauri::generate_context!\(`, which counts 13 today.
2. PLAN:6 and :18 (T3 limited to visibility edits; verify adds `--test runner --test it --no-run`); PLAN:16 (T2 verify adds `--features acceptance --no-run`). The include chain in the repo allows this.
3. Every cargo verify in PLAN:15–36 now starts with the TMPDIR and build-dir prefix.
4. `m12t.py` contract updated: CTX:134–141 and PLAN:14; the T1 verify now uses `stats`.
5. CTX:45, :50, :177 (D7), :181 (D11).
6. CTX:144, PLAN T11 contract, GATE guard step (all 7 names).
7. GATE pathspecs (base and now both count 3 `#[ignore`), rule-text uses `if … exit 1`, `|| true` added, compare-edge has the unpaired-row case, refs-edge, acceptance-needs-feature, cli-port-lock, self-exec-one, app-acceptance-link, test-i18n, and D17 (CTX:187).
8. CTX:68 and GATE isolation-sites. The regex and `-g '!…layering/**'` exclusion found exactly the 13 known files on base.
9. CTX:60, CTX:177, PLAN T2 and T8 name the serial helpers.
10. CTX:33–38 (AC ↔ task mapping).
11. Skill tags in PLAN and the coverage checklist line.
12. CTX:182 (disk note) and T1's `df` check.

**New findings:**
- **P1 — `refs` scans this phase's own gate file, so it can never pass** (CTX:138 default set includes `phases/*/*.steps`). `M12T-GATE.steps` has deliberate bad references:
  - line 88: a comment containing `--test target`;
  - line 98: `--test acceptance_m5a`;
  - line 99: a filter that selects nothing;
  - lines 100 and 135: `--test acceptance` without the feature;
  - line 108: `--test it %s`.

  This makes the T10 verify, the T12 verify and the gate `refs` step fail every time. Fix: drop `phases/M12T-*` from the default set; T10 already leaves M12T files alone (PLAN:30).
- **P2 — the feature rule from fix 4 fails on doc comments wrapped over two lines.**
  - `crates/auth/tests/acceptance_m3b/main.rs:5` and `crates/engine/tests/acceptance_m3b/main.rs:5` carry `--test acceptance_m3b` on a line without `--features`.
  - Once renamed to `--test acceptance`, the per-line `--features` check flags both.
  - T9 and T3 own these files but don't run `refs`; T10 hits the failure but can't edit them.
  - Fix: T3 and T9 rejoin the two lines.
- **P2 — the filter parsing in `refs --list` (CTX:138) reads prose and multi-command lines wrongly.**
  - 61 files / 71 lines in `docs/knowledge` end a command with a backtick, e.g. `run-collection.md:102` "`--test runner` (modules …". Under the contract the filter becomes `(modules`, because the stop tokens don't include a backtick and the target keeps its trailing backtick.
  - 35 lines hold several `-p` packages, e.g. `manage-workspaces.md:50`, and the rule "`-p` on the same line" picks the wrong package for some commands.
  - `--test a --test b` makes `b` the filter for `a`, because only the flag is skipped, not its value.
  - The selftest has no prose fixture, so this would first show up at T10 as a stream of false failures.
  - Fix: scope `-p`, features and filter to the current `cargo test …` command, end a command at a backtick, `,` or `)`, skip the value of a flag that takes one, and add a prose case to the selftest.
- **P2 — `snapshot` would run the real program binaries with `--list`** (CTX:134). It keeps any artifact whose `executable` is set and whose kind is `bin`. That includes `sendrook`, `sendrook-transform-worker` and `sendrook-app`, which `cargo test --no-run` builds for `CARGO_BIN_EXE_*` [INFERENCE: standard cargo JSON behaviour, not observed]. `sendrook-app --list` would start the GUI and can hang T1. Fix: also require `profile.test == true`.

**Checked and fine:** no `[file:]` overlap between T2, T4, T6, T7, T8 and T9 (cross-crate includes are only `drop.rs` and `reports.rs`, both unchanged). The binary table matches AC-01 (24 targets, engine 5). Thresholds and helper names are consistent everywhere. The i18n build-dir exception is consistent. Every evidence file a gate step reads exists after T12. Verify flags are valid. The serial temp-dir scan walks the overridden dir, since it sits inside the system temp dir.