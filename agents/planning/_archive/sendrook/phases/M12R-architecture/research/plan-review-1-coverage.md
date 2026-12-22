# Plan review 1 — lens `coverage` (M12R-architecture)

Reviewer lens: brief fidelity (AC-1…AC-7, user decisions 1–7, slices S0–S7), AC→task coverage, missing tasks
(rule files, architecture-index, `omp ttsr list`, deny.toml, docs/knowledge).
Evidence was checked against the tree at `db3f0b80` (commands quoted inline).

**Verdict: NEEDS-FIX.** There are 2 blocking problems (F1, F2) and 4 more that should be fixed before execution (F3–F6). Everything else is minor (F7–F10).

## Blocking

### F1 — AC-01.d contradicts the planned graph: app/cli → platform is an L6→L6 edge (P1)
- AC-01.d (CONTEXT l.60) says every edge goes to a layer ≤ the crate's own layer, and same-layer edges are allowed only in L1/L2.
- T1 `LAYERS` (PLAN T1 Hợp đồng) puts `app/cli/platform/test-support` all in layer 6.
- T6 adds `app → platform`, and T10 adds `cli → platform` (Hợp đồng chung `allowed()`, D16).
- So `ac01_d_edges_point_inward` turns red from T6 on. The first slice gate that catches it is the one after T7 (`test-workspace` runs `--test layering`). At that point the developer either edits the test, which weakens it, or stalls.
- Fix: in AC-01.d and the T1 contract, also allow edges into `sendrook-platform` from `app`/`cli`. Alternatively, give platform its own rank (for example 5.5 or "L6-infra") in `LAYERS` and in the ARCHITECTURE table.

### F2 — The gate step `ac01-index-covers-new-crates` is vacuous, and `ac01-ttsr` asserts nothing (P1)
- GATE.steps uses the pattern `rg -q "crates/($c|proto-\*)/"`. The alternation matches the literal `crates/proto-*/`, which `architecture-index.md` already contains on the L3 row.
- I ran the loop on today's tree and all 10 crates PASS, even though `crates/report/` and `crates/test-support/` appear in no row. The other new crates are already listed by name.
- AC-01.i is therefore unverified.
- `=== ac01-ttsr` only runs `omp ttsr list`. It exits 0 no matter what, so it does not check the "liệt kê 7 rule tầng" part of AC-01.i, and it does not check that every new crate falls under some rule scope.
- The brief (Rules + skill) asks to run `omp ttsr list` after **each** slice that creates a crate. No task has it in `[verify:]`, and SLICE.steps does not have it either.
- Fix:
  - Make the check per crate, for example `rg -q "crates/$c/" || { [ "${c#proto-}" != "$c" ] && rg -q 'crates/proto-\*/'; }`.
  - Make `ac01-ttsr` assert something: for example, `omp ttsr list | rg -c '^  rust-(pure|infra|protocol|engine|feature|composition|crate-manifest)'` must equal 7, and every new crate path must appear in some `scope:`.
  - Add `omp ttsr list` (with that check) to SLICE.steps.

## Should fix

### F3 — Rule-file scopes and bodies are not updated; no task owns them (P2)
- `omp ttsr list` today shows no scope for `crates/report/**` (rust-feature-crates covers only ai/mock/load/monitor) and none for `crates/test-support/**`.
- T20 creates the L5 crate `report` but does not list `.omp/rules/rust-feature-crates.md`. T2 does not say which rule or index row governs test-support, which `LAYERS` puts at L6.
- After the phase, several rule bodies contradict the plan's own decisions, and nothing in the plan updates them. T31 touches only SKILL and docs/knowledge.
  - `rust-feature-crates.md`: "Layout per crate: ports.rs / Service holding Arc<dyn Port> / error.rs thiserror + code()" and "optional feature is `Option<Arc<dyn Port>>`". This contradicts D17 (extension traits on `Engine`, `Option<Arc<AiService>>`) and D9 (the error variants stay in `EngineError`).
  - `rust-composition-root.md`: "ONLY place that constructs … SQLite stores, data dirs". This contradicts D14.
  - `rust-engine.md`: "Today the engine is 48.9k LOC…", and "`STORES`, `NEXT_ID` are being removed". Both are stale after the phase.
  - `rust-protocol-crates.md`: "(once introduced)", and "Errors: thiserror enum + stable code()". These contradict T30's `ProtocolError` struct from model.
  - `architecture-index.md`: the L2 row still says `store`/`crates/store/**`.
- These rules are mandatory review checklists (architecture-index: "MANDATORY in code review"). Every review of the new crates would therefore flag T19–T30 as violations.
- Fix: add one task, or extend T31's `[file:]`, to cover:
  - the scope of `rust-feature-crates` (+`crates/report/**`), or a decided row/rule for `crates/test-support/**`;
  - the rule bodies, aligned with D9/D14/D17 or marked as exceptions that need confirmation;
  - dropping `store` from the index and from the rust-infra scope after T8.

### F4 — AC-01.g conflicts with AC-02.e on where the age fallback lives (user decision 3 vs D4) (P2)
- User decision 3 says: "Keychain theo từng OS **và age fallback** nằm ở crate `platform`."
- AC-01.g requires AR-80 to read "như quyết định 3".
- D4 and AC-02.e put `AgeFileStore` and `FallbackStore` in `sendrook_storage`. This follows brief S3, which itself says "FallbackStore/age → storage".
- D4 is marked `auto`, not NEEDS-CONFIRM. USER-REVIEW item 3 (D14) even says "the age fallback … built by app and cli", which hides the change.
- So one of the two clauses has to be broken. Either AR-80 is written to differ from decision 3, or the code differs from AR-80.
- Fix:
  - Mark D4 (age location) NEEDS-CONFIRM and cite the brief's internal conflict (decision 3 vs S3).
  - State in AC-01.g the exact AR-80 wording T1 writes: the age **store type** lives in storage, and it is **built** in platform.

### F5 — The gate does not check AC-01.g/h as written (P2)
- AC-01.g: `ac01-new-rules` only counts the `AR-06/07/08` rows. No step checks the AR-01 L0–L6 text, AR-03, AR-80 or the "bảng seam platform".
- CONTEXT's "Cách verify" names a step `ac01-docs` that does not exist; the work is split across 5 steps.
- AC-01.h, CHANGELOG:
  - `CHANGELOG.md` has only `## [Unreleased]` (line 6), and its line 131 holds the old path.
  - D15 says that unreleased section must be fixed, but `ac01-no-old-links` does not scan `CHANGELOG.md`.
- AC-01.h, PROJECT.md:
  - `ac01-no-old-links` does scan `PROJECT.md`, whose Key Decisions row l.100 (the user's decision 7 record) and l.103 contain `agents/planning/sendrook/ARCHITECTURE.md`.
  - The gate therefore forces T1 to rewrite the text of a `user` decision row. D15 treats only `phases/**` and released CHANGELOG as history.
- Fix:
  - Add rg checks for the AR-01 layer list, the "seam" table heading and the AR-80 storage/platform sentence.
  - Add `CHANGELOG.md` to `ac01-no-old-links`.
  - Exempt the `PROJECT.md` Key Decisions table, or say explicitly that T1 rewrites those rows, for example to "ra root (`ARCHITECTURE.md`)".

### F6 — The brief's "Template cho mọi crate mới" and decision 4's `Option<Arc<dyn Port>>` are neither covered nor waived (P2)
- The brief requires `src/ports.rs` + a Service holding `Arc<dyn Port>` + `src/error.rs` (thiserror + `code()`) for **every** new crate.
- No AC clause, decision or task addresses it:
  - D17 replaces it with extension traits.
  - D9 keeps the error variants in `EngineError`.
  - `process`, `platform` and `test-support` have no `error.rs`/`ports.rs` plan.
- Decision 4 (a `user` decision) says the optional AI is `Option<Arc<dyn Port>>`. T26 uses the concrete `Option<Arc<AiService>>`, "luôn `Some`", and no clause verifies optionality: nothing proves the app works when AI is `None`.
- USER-REVIEW item 4 (D17) has no "Brief rule" line, and its "How to revert: none needed" hides this deviation.
- Fix:
  - Add the template and the `dyn`-port deviation to the D17 NEEDS-CONFIRM, with its brief rule and how to revert.
  - Either add a clause (for example: app state builds with `ai: None` and non-AI commands still pass), or state that this part of decision 4 is not covered.

## Minor

- **F7 (P3) — D18 and D9 change brief methods without NEEDS-CONFIRM.**
  - Brief S3 says `saved` moves to storage. D18 instead splits it up to L5 and keeps `Scope`/`saved_scope`/`edit_settings`/`workspace_of` in engine as `settings.rs`. scout-modules §4 justifies this ("saved cannot go down"), but it is the same kind of "the content stays under another name" as D3, and D3 *is* flagged.
  - D9 removes cycles by moving helpers instead of the brief S5 bridge-trait method. scout-modules §Move order justifies it, and the outcome (AC-05) is the same.
  - Both are `auto`. List them under the existing USER-REVIEW M12R block.
- **F8 (P3) — Startup statics are not mentioned anywhere.** `startup.rs` `STARTED`/`STARTUP_MS` (write-once `OnceLock` statics, scout-infra §2) stay in place. The Goal claims "chỉ còn một static thay đổi được". Add a one-line D5 note that write-once `OnceLock` values (not containers) are allowed, and why.
- **F9 (P3) — AC→task tags disagree between CONTEXT and PLAN.**
  - AC-01 lists T3 in CONTEXT, but the PLAN coverage omits it.
  - AC-02: the PLAN adds T8, T21 and T25.
  - AC-05: CONTEXT lists T19, the PLAN lists T23.
  - Pick one source.
  - T31 and T32 carry no `[AC:]` tag. They map to brief S7 and the docs, so add a one-line justification.
- **F10 (P3) — Two loose ends.**
  - The brief says "Mỗi slice là 1 commit". The PLAN commits once per task, about 34 commits for 8 slices. There is no decision recording this.
  - S0 (T1) and S5 (T17–T18) get no slice gate of their own. The gates after T2 and T13 cover them, but D19 should state that.
  - T1 says to remove "while it is not there yet" from SKILL, but SKILL.md:8 actually reads "until moved: `agents/planning/sendrook/ARCHITECTURE.md`". `ac01-no-old-links` still catches it.

## Coverage that is fine
- Every brief slice S0–S7 has tasks: S1 T2, S2 T3–T7, S3 T8–T16, S5 T17–T18 (+T23), S4 T19–T26, S6 T27–T30, S7 T31–T32 + the Backlog in T32.
- D2 (deferring proto-realtime and gRPC/MCP) is justified by scout-protocols §5, and the brief allows it.
- D3 and D5 are backed by research (scout-modules "Decisions needed", scout-infra §2 SPAWN) and flagged.
- D14 is flagged; its only research basis is `EngineShared::new` → `data_dir::start` → `history::open`.
- Every mệnh đề AC-01…AC-06 has a named test or gate step, apart from the gaps in F2 and F5.
- deny.toml: there are no per-crate `wrappers`/`skip` entries (only `aws-lc-rs` is denied), and new crates follow the `path + version` workspace-dep form, so no deny.toml task is needed. The advisory comment "chrono, a direct engine dependency" goes stale after T19; that is cosmetic.
- `PROJECT.md` Key Decisions already record decisions 1–7 (l.94–100), so brief S0's "ghi Key Decisions" is done.
