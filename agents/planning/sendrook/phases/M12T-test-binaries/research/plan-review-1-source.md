# Plan review round 1 — lens source

**Verdict: NEEDS-FIX.** The AC set covers every brief Ràng buộc (1–5) and every Acceptance bullet, and every AC has at least one task. Two items weaken or block the brief and need fixing before the plan is READY. The rest are small mapping and wording fixes.

**Must fix:**

1. **P2: "chạy được" has been reduced to "the target exists".** Brief Acceptance bullet 4 says every `--test …` command must run.
   - `refs` (CONTEXT:136) only checks that the `--test <name>` target exists. AC-06.a (CONTEXT:83) and gate `refs` (GATE:75-77) therefore pass if a rewritten filter selects 0 tests.
   - Example: `--test acceptance_m3 ac04_` rewritten as `--test acceptance m3::ac04_` (the correct form is `m3::engine::ac04_`). It passes `refs` but runs 0 tests and exits 0.
   - Only 5 sample filters are actually run (AC-06.d).
   - T10 rewrites about 200 lines and its verify (PLAN:32) runs only `refs` + `arch::`.
   - Fix: `refs` should also match each filter (substring, or `--exact`) against `list-after-all.tsv` for that package/binary and require at least 1 hit. It should also require `--features acceptance` (or `--all-features`) whenever the command uses `--test acceptance`, because `required-features` makes cargo error otherwise. Today every reference has the feature, so the check is cheap to add.
2. **P2: the fallbacks contradict the ACs, and the brief allows more than the AC does.**
   - D11 (CONTEXT:178) says that if the after-measurement is not lower, split engine `it` by topic. That gives 6 engine targets, which AC-01.b (≤ 5, CONTEXT:45), AC-01.g ("engine 6 target → fail", CONTEXT:50) and the guard (CONTEXT:141) all reject. The brief allows engine ≤ 6.
   - D7 (CONTEXT:174) lets app m2 become its own binary, making 25 targets. That breaks AC-01.a (exact table) and the gate's `test "$n" -eq 24` (GATE:84-87).
   - Fix: align the thresholds with the brief (engine ≤ 6, workspace ≤ 30), or state that taking a fallback requires amending the D3 table, the guard and the gate counts.
3. **P2: AC-01.a "đúng bằng bảng" is not checked anywhere.**
   - The `binaries` contract (CONTEXT:135) only enforces thresholds and `required-features`.
   - The gate `binaries` step (GATE:30-32) and T12 (PLAN:36) would pass if cli kept 4 targets or the workspace had 25.
   - The 24-row count in `rule-text` checks the doc, not the real targets.
   - Fix: `binaries` should compare the target set against the D3 table.

**Minor:**

4. **P3: the gate runs the brief's command with an extra thread cap.** AC-05.c/d (CONTEXT:78-79, GATE:20,25) add `-- --test-threads=4`. The brief and CI (`ci.yml:46,48`) run plain `cargo test --workspace`, which uses 10 threads on the M4. The merged `it` binaries are therefore never proven at default parallelism, which is the very risk Ràng buộc 2 is about. Add one plain `cargo test --workspace` step, or record this as a deliberate deviation.
5. **P3: one Ràng buộc 2 audit item is undocumented.** The `static`/`OnceLock` in `tests/common` item has no AC clause or recorded outcome. Scout found nothing unsafe (`scout-crates.md:67`, and my rg agrees), so add one line to AC-03 or the CONTEXT map.
6. **P3: the task ↔ AC mapping is inconsistent in two places.**
   - T1 has `[AC: —]` (PLAN:15), but the AC-02 and AC-07 rows list T1 (CONTEXT:33,38).
   - T3 lists AC-03 (PLAN:18), but the AC-03 row omits T3 (CONTEXT:34).
7. **P3: two AC clauses cite the wrong evidence.**
   - AC-03.e (CONTEXT:64) cites `test-workspace` for the app `--features acceptance` link. That step runs without features; only `test-release-all-features` links the app acceptance binary.
   - AC-03.d (cli `it` excludes `PORT_LOCK`) cites "binaries + guard", but neither one checks which files a binary includes.
8. **P3: `refs` does not scan everything the brief names.** Its default set (CONTEXT:136) leaves out `AGENTS.md` and `.github`. Both have 0 `--test` today (I checked root plus every `crates/*/tests/AGENTS.md`), so adding them costs nothing and covers the brief's bullet literally.

**Checked and covering the brief:**
- **List parity:** AC-02 checks both `--all-features` and default lists with a one-to-one row mapping, which is stricter than the brief.
- **Release build:** AC-05.d runs `--release --all-features`.
- **Clippy:** AC-05.b.
- **Paths, env and probes (Ràng buộc 4):** AC-04.
- **No product-code change (Ràng buộc 5):** AC-08.
- **Measurement:** AC-07 uses the brief's exact command with `-j 6`.
- **Live references:** I found no live file with `--test` outside the `refs` set.
- **Scope:** every part of the Goal has a task, and no task is needed for anything beyond it.