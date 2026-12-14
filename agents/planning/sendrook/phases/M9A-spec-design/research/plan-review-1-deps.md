# M9A plan-review 1 — lens `deps` (edges, shared files, red-first feasibility, cross-phase pins)

Read: M9A-01-PLAN.md (all tasks), M9A-CONTEXT.md (Hợp đồng chung, Decisions, AC-05/09/10/12/22–31), M9A-GATE.steps,
research/scout-{engine,ui}.md, M8B plan-review-1-deps.md + M8B-VERIFICATION.md (TZ first gate red on unowned pins),
KNOWLEDGE (red audit budget l.95, Lucide install l.46, worktree build cache l.74), `~/.omp/agent/extensions/ckit-engine.ts`
(`engine_red`, `auditTests`/`MAX_REVIEW_INPUT = 60_000`, `engine_advance` verify on the merged tree). Code checked at the cited
spots. Spike: `/tmp/m9a-review/dc` (a never-read private field of a `pub struct` / `pub(crate) struct` warns `dead_code`).

Checked and OK: width line `2·5·4·7·1·1·1` matches the graph as written; no cycles; every task has `[UC:]` + `[skill:]`;
TZ depends on every task. Parallel sets have no path-prefix overlap: T5 ‖ T3 ‖ T2 ‖ T11 ‖ T0a; T6 ‖ T7 ‖ T8 (distinct files under
`crates/spec/src/`); T9 (`spec.rs`, `watch.rs`, `tests/watch.rs`, `runner/spec_store.rs`) ‖ T10 (`spec_sync.rs`, `undo.rs`,
`import.rs`, `ops.rs`, `runner/spec_sync.rs`); T13 ‖ T14 ‖ T15 ‖ T16 (own files + own `.ftl`, UI i18n loads `locales/*/*.ftl` by glob,
`app/ui/src/lib/i18n/index.ts:8`). Shared hosts have one writer chain: `Cargo.toml`/lock, `crates/*/Cargo.toml`, engine `lib.rs`/`error.rs`,
`errors.ftl`, every `mod` line (T1); `acceptance_m2/contract.rs` T1 → T11; `screens.json` T4 → T17; `bindings.ts` T11.
`watch::start` takes `&Engine` (`crates/engine/src/watch.rs:50`) so T9 reaches `spec_events`/`spec_seen` without `lib.rs`;
`undo::Entry` matches use `_` arms (`undo.rs:150`), so `Entry::Sync` breaks no other file; `Engine`/`Session` literals live only in
`lib.rs` (T1). T0a/T0b compile against T1 seams only (`--no-run`, `vitest list`); `tests/acceptance` is outside `svelte-check`
(`app/ui/tsconfig.json` exclude). Engine `acceptance` feature implies `fixture` (`crates/engine/Cargo.toml`), so T0a reaches
`sendrook_spec::fixture`. T4's `vitest run src/dev` has no check that every `screens.json` screen is registered (only `NEW_PAIRS` lists).

## P1 — blockers

### P1-1 · T11 (PLAN l.38) · `[red:]` is ~95 KB; the red audit sees none of the new tests
`auditTests` sends the reviewer every `[red:]` file sorted by path and cut at `MAX_REVIEW_INPUT = 60_000` chars
(`ckit-engine.ts:84`, `cap(...)` in `auditTests`). T11's red list sorts as `app/src-tauri/tests/bindings.rs` (22.5 KB today) →
`contract.rs` (51.4 KB today) → `menu.rs` (13.9 KB) → `run_ipc/spec_ipc.rs` → `windows_support/apidesign.rs`. The cut lands inside
`contract.rs`, so the two new files that hold AC-22.a–b/.f and AC-23.a–d are never shown → INCOMPLETE every time → ESCALATE/BLOCKED.
This is the M7A failure recorded in KNOWLEDGE l.95 ("big files out of `[red:]`, keep a task's `[red:]` < 40 KB").
**Fix.** T11 `[red: app/src-tauri/tests/run_ipc/spec_ipc.rs, app/src-tauri/tests/windows_support/apidesign.rs]`. `contract.rs`,
`menu.rs`, `bindings.rs` stay in `[file:]` + `[verify:]`; their pin edits happen after the red (green step). If the M9A bindings
checks (`M9A_TYPES`, `M9A_COMMANDS`) must be red, put them in a small `#[path = "bindings_support/m9a.rs"] mod m9a;` (mod line by T1)
and list only that file.

### P1-2 · T11 (PLAN l.38) · AC-22.b and AC-22.f need T9, T11 depends on T1 only
T11 writes `run_ipc/spec_ipc.rs` for AC-22.a–b, .f (PLAN l.38 "test mới `run_ipc/spec_ipc.rs` (AC-22.a–b, .f)") and its verify runs
`--test run_ipc spec_ipc::`. AC-22.b (CONTEXT l.333): `spec_read("../x")` → `spec.path_invalid`, `spec_save` with an old revision →
`spec.changed_on_disk`. AC-22.f (l.337): an outside write reaches the ApiDesign window as `spec://changed`. At T11 the engine bodies are
T1 skeletons that return `spec.not_found` (D18, PLAN l.18) and no watcher emits `SpecChanged` (T9). Both clauses fail whatever T11 does;
the plan note "test IPC của task này chỉ bám đăng ký, lỗi, cửa sổ, sự kiện" (l.39) does not remove them from T11's file/AC.
**Fix.** T11 `[AC:]` keeps AC-22.a, .c–.e and AC-23.a–e; `spec_ipc.rs` covers registration, the 20-line bodies and the error object
shape only. AC-22.b and AC-22.f are asserted in T0b's `acceptance_m5a/m9a/ipc.rs` (runs at GATE `accept-app`, after T9).
(`[depends: T9]` on T11 would also work but serialises the whole UI chain behind the engine chain.)

### P1-3 · T13 (PLAN l.5, l.42, l.58) · merged-tree verify runs without `@codemirror/lang-yaml` → T13 can never merge
A worktree task's verify runs after `git merge --squash` in the main checkout and the merge is undone when it fails
(`ckit-engine.ts` `engine_advance`: "On the merged tree", `brokenChecks()` → `aborted()`). T13 installs the package only in its own
worktree; the main checkout's `app/ui/node_modules` has no `@codemirror/lang-yaml`, so `pnpm -C app/ui check` (`lib/cm/spec.ts`
`import('@codemirror/lang-yaml')` → TS2307) and the vitest files that load YAML fail on the merged tree. The plan's
"sau khi T13 merge, orchestrator chạy `pnpm install --frozen-lockfile`" comes after the step that refuses the merge. Same failure
for every later UI task if the install ever lands out of order, and T14–T16 worktrees symlink the main `node_modules`.
**Fix.** New task T13a `[file: app/ui/package.json, app/ui/pnpm-lock.yaml] [depends: T11]` (T11 for the npm pin of P2-2), main checkout (no worktree), network once:
`pnpm -C app/ui add -E @codemirror/lang-yaml@6.1.4`; verify `pnpm -C app/ui check` + the two GATE steps `pnpm-lock-allowlist`,
`lang-yaml-pinned`; it runs beside T12 and merges before T13–T16 are dispatched. T13 `[depends: T12, T13a]`, drops the two package
files and the install; ownership line "chỉ T13a sửa `package.json`/`pnpm-lock.yaml`"; l.5 and l.58 lose the "không symlink / install
sau merge" special case.

## P2 — should fix

### P2-1 · T1 (PLAN l.18) · `m2_model.rs` pins the workspace dependency set; not in any task
`crates/model/tests/m2_model.rs:552` `ac30_d_new_rust_deps_are_exactly_the_m2_set_in_workspace_dependencies` asserts the keys added
to `[workspace.dependencies]` equal the union of phase lists (`MQTT_SOAP_RUST_DEPS` is the last, l.473). T1 adds `granit-parser` and
`sendrook-spec` → red. M8B T1 edited this file for the same reason (`git show 39983354 --stat`). T1's verify does not run it, so it
surfaces only at GATE `test-workspace` (M8B TZ's first gate was red on exactly this class, M8B-VERIFICATION l.72).
**Fix.** T1 `[file:]` += `crates/model/tests/m2_model.rs` (`const SPEC_RUST_DEPS: [&str; 2] = ["granit-parser", "sendrook-spec"];`
chained in the assert); T1 verify += `cargo test -p sendrook-model --test m2_model ac30_d`; add it to the "Pin phase cũ" line (l.69).

### P2-2 · T13 (PLAN l.42) · two npm-set pins break when `@codemirror/lang-yaml` is added
(a) `crates/model/tests/m2_model.rs:724` `ac30_d_new_npm_deps_are_exact_and_exactly_the_m2_set` (added `dependencies` must equal
`dompurify, marked` + `M4R_NPM_DEPS` + `PROTOCOL_NPM_DEPS`); (b) `app/src-tauri/tests/acceptance_m2/contract.rs:483`
`new_dependencies_are_only_the_planned_crates_and_npm_packages` (`prior_deps` l.517–544). Neither file is in T13 (or T13a) `[file:]`;
GATE `test-workspace` goes red.
**Fix.** In the task that adds the package (T13a after P1-3, else T13): `[file:]` += both files (m2_model: `SPEC_NPM_DEPS = ["@codemirror/lang-yaml"]`;
contract: `"@codemirror/lang-yaml"` in `prior_deps` with a "M9A D9" comment); verify += `cargo test -p sendrook-model --test m2_model ac30_d_new_npm`
&& `cargo test -p sendrook-app --features acceptance --test acceptance_m2 new_dependencies`. Ownership: `m2_model.rs` T1 → T13a,
`acceptance_m2/contract.rs` T1 → T11 → T13a (hence T13a `[depends: T11]`).

### P2-3 · T11 (PLAN l.38) · the 173-permission pin is in `m8b/ipc.rs`, the plan lists `m8a/ipc.rs`
`app/src-tauri/tests/acceptance_m5a/m8b/ipc.rs:226` `assert_eq!(perms.len(), 173, "permission count")` breaks at 174.
T11 `[file:]`/verify name `acceptance_m5a/m8a/ipc.rs` + `m8a::`, but `m8a/ipc.rs:124-148` only checks `allow-session-*` and needs no
edit; `m8b/` is mentioned as "nếu đếm" in prose only. GATE `test-workspace` red.
**Fix.** T11 `[file:]`: replace `acceptance_m5a/m8a/ipc.rs` with `acceptance_m5a/m8b/ipc.rs`; verify: replace `m8a::` with
`m8b::ipc::ac15_g`. Update l.69 accordingly.

### P2-4 · T12 (PLAN l.40) · the design-token guard pins the component folder list
`app/ui/tests/acceptance/design-tokens.test.ts:25-61` `COMPONENT_DIRS` + l.225-230 "the guard has exactly one source-tree block per
component folder": `guardTreeNames` resolves `...SOURCE_TREES` from disk (`discoveredTrees()`, l.254), so the new
`lib/components/apidesign/` makes `names.filter(n => !expected.includes(n))` = `['apidesign']`. Not in any `[file:]`; T12's verify
does not run it; GATE `ui-acceptance` red (M6B added `loadtest`/`monitors` here the same way).
**Fix.** T12 `[file:]` += `app/ui/tests/acceptance/design-tokens.test.ts` (`'apidesign'` in `COMPONENT_DIRS`, comment "M9A adds apidesign");
verify += `pnpm -C app/ui test:acceptance tests/acceptance/design-tokens.test.ts`.

### P2-5 · T1 → T9/T10 (PLAN l.18) · skeleton fields need a lint attribute in a file only T1 may touch
T1 adds `spec_seen` (read first by T9) and `Session.spec_sync` (read first by T10) to `crates/engine/src/lib.rs`. A never-read private
field warns `dead_code` (spike), and T1's verify runs `clippy -p sendrook-engine --all-features --all-targets -D warnings`.
The house pattern is `#[expect(dead_code, reason = …)]` (M8B T1, `git show 39983354`); once T9/T10 read the field the expectation is
unfulfilled → `unfulfilled_lint_expectations` → their clippy fails, and they may not edit `lib.rs` (PLAN l.7).
**Fix.** State in T1: the skeleton bodies of `spec_save` / `spec_sync_preview` touch `spec_seen` / `session.spec_sync`
(no lint attribute), or allow T9 and T10 to delete exactly that attribute line (ownership exception; T9 ‖ T10 then race on `lib.rs`,
so prefer the first).

### P2-6 · T1 → T10 (PLAN l.18, l.36) · `Session.spec_sync` type is not frozen; T10 needs more than `SyncPlan`
Commit needs `sync::apply(collection, &Planned, …)` (`Planned.generated` holds the generated requests), the spec path and the
revision. T1 writes the field ("`Session.spec_sync`", type unstated); if it is `Option<SyncPlan>` T10 must change `lib.rs` (T1-only)
or re-plan at commit time (different keys if the collection moved).
**Fix.** Contract › Engine: `Session.spec_sync: Option<spec_sync::Pending>`, `pub(crate) struct Pending` declared in
`crates/engine/src/spec_sync.rs` (T1 skeleton, T10 owns its fields).

### P2-7 · T6 ‖ T7, T10 (PLAN l.28, l.30, l.36) · no owner for "text → Value + OpenAPI version → SpecError"
`lint` (T6), `doc` (T7) and `spec_sync_preview` (T10) all need decode via `sendrook_import::openapi::decode`
(`crates/import/src/openapi.rs:37`, returns `ImportError`), the `spec.syntax {line, column}` mapping and the
`not_openapi`/`version_unsupported {version}` detection; `sync::plan` takes a `&Value`. T6 and T7 run in parallel and T10 depends on
neither, so the logic is written three times (and an engine-side `From<ImportError>` would give `import.*`, not `spec.syntax`).
**Fix.** Contract › Crate: `pub fn parse(text: &str) -> Result<(serde_json::Value, schema::Dialect), SpecError>` in `lib.rs`, written
for real by T1 (small, like `hash.rs`); T6, T7, T10 call it.

### P2-8 · T3, T0a (PLAN l.14, l.22) · import tests cannot reach `sendrook_spec::fixture::PETS_V1`
T3's contract and AC-10.b–d use `PETS_V1`; T0a's `crates/import/tests/acceptance_m5a/m9a/resolver.rs` covers AC-10. `sendrook-spec`
depends on `sendrook-import`, so `sendrook-import` has no path to the fixture (and `crates/import/Cargo.toml` is T1-only, not in T1's list).
The obvious places are traps: a new `crates/import/tests/fixtures/openapi/pets_v1.yaml` turns GATE `import-goldens-unchanged`
(`git diff --quiet … -- crates/import/tests/fixtures`) red; the shared `crates/import/tests/common/mod.rs` is written by T3 ‖ T0a.
**Fix.** State in "Fixture chung": import tests inline `PETS_V1` as a `const` in their own file (`tests/openapi.rs`, `acceptance_m5a/m9a/mod.rs`),
byte-equal to CONTEXT; no new file under `tests/fixtures`, no edit to `tests/common`.

### P2-9 · T6, T8, T9 (PLAN l.10, l.28, l.32, l.34) · red size rule is per task, the plan states it per file
KNOWLEDGE l.95: "keep a task's `[red:]` < 40 KB" (the audit cap is the sum, 60 000 chars). PLAN l.10 says "mỗi file `[red:]` < 40 KB".
T9's red = `runner/spec_store.rs` + `tests/watch.rs` (19.3 KB already) + new `spec_` tests; T6 (≈35 clauses incl. 19 rule rows) and
T8 (AC-14–AC-19) are large single files.
**Fix.** PLAN l.10: "tổng `[red:]` của một task < 40 KB". T9: new AC-05 tests in `crates/engine/tests/watch_support/spec.rs` via
`#[path = "watch_support/spec.rs"] mod spec;` in `watch.rs` (mod line by T1), red = that file + `spec_store.rs`. T6: split
`lint/tests.rs` into `lint/tests.rs` (AC-06/07/09/11) and `lint/rules/tests.rs` (AC-08) only if the sum still exceeds 40 KB;
otherwise note the budget under the task.

### P2-10 · T6 (PLAN l.28) + GATE · `perf::` also runs in debug
GATE `accept-spec-lib` (`cargo test -p sendrook-spec --all-features --lib`, no filter) and `test-workspace` run the release-only
budget test `lint(big_spec(1600)) < 500 ms` in debug. Existing perf tests guard with `cfg!(debug_assertions)`
(`crates/engine/tests/perf_load.rs:27`, `perf_response.rs:71`, `perf_transform.rs:192`).
**Fix.** T6 contract: the 500 ms assertion applies only when `!cfg!(debug_assertions)` (debug still checks `paths 1600`,
`operations 3200`); GATE `perf-lint-release` stays the timing gate.

### P2-11 · T1 (PLAN l.5, l.18) · embedding the OAS schemas needs the network
`crates/spec/schemas/` (3.0 `2024-10-18`, 3.1 `schema-base`/`dialect`/`meta`/`schema`) are not in the repo, the cargo registry or
`/tmp`; they come from spec.openapis.org. PLAN l.5 says only T13 needs the network ("Không cần mạng cho Rust").
**Fix.** l.5: "Cần mạng một lần ở T1 (tải 5 schema OAS, ghi URL + ngày vào `SOURCE.txt`) và ở T13a".

## P3 — nits

### P3-1 · T1 (PLAN l.18) · the T1 red never runs the red tests
`[red:]` lists `m3_model/m9a.rs`, `codes_m4c/m9a.rs`; their hosts `m3_model.rs`, `codes_m4c.rs` are non-test files for `engine_red`
(must be unchanged before the red), so `mod m9a;` is absent and `--test m3_model m9a` passes with 0 tests; the recorded red comes from
`-p sendrook-spec` "package not found". **Fix.** Add `crates/model/tests/m3_model.rs` and `crates/engine/tests/codes_m4c.rs` to T1 `[red:]`.

### P3-2 · T1 (PLAN l.18) · one more layering pin to name
`crates/engine/tests/layering.rs:33` `ac32_c_boon_is_a_direct_dependency_of_the_engine_only` asserts `["sendrook-engine"]`; with
`sendrook-spec` → `boon` it must become `["sendrook-engine", "sendrook-spec"]`. The file is already T1's; name it in T1's description
and in l.69 as the replacement of that older clause.

### P3-3 · T9 (PLAN l.34) · `--test watch` runs without `--features fixture`
`sendrook_spec::fixture` is compiled only with the feature; new `spec_` tests in `watch.rs` must inline their spec text, or the verify
adds `--features fixture`.

### P3-4 · T1 (PLAN l.18) · "chữ ký đúng từng chữ" is impossible where the contract has no signature
`Resolver::new`, the return types of `Resolver::{parameters, example}`, the fields of `CollectionLink`/`RequestLink`, and the element type of
`Applied.examples` are unstated (CONTEXT l.428–430). T3/T8 will define them; T0a and T1 cannot freeze them. Write them into
**Hợp đồng chung** before T1.

## Edges after the fixes
T13a `[depends: T11]`; T13 `[depends: T12, T13a]`; TZ += T13a; tiers `2·5·5·7·1·1·1`
(T1 T4 · T0a T2 T3 T5 T11 · T6 T7 T8 T12 T13a · T0b T9 T10 T13 T14 T15 T16 · T17 · T18 · TZ). Update l.4, l.7 (owners: `package.json`/lock T13a;
`m2_model.rs` T1 → T13a; `acceptance_m2/contract.rs` T1 → T11 → T13a; `design-tokens.test.ts` T12; `m8b/ipc.rs` T11), l.68–69.

## Verdict
NEEDS-FIX — P1-1 (red audit cut), P1-2 (AC-22.b/.f before the engine exists) and P1-3 (merged-tree verify without the npm package)
each block one task in `/feature go`; P2-1…P2-4 are known GATE reds with no owner (same class as M8B TZ round 1).
