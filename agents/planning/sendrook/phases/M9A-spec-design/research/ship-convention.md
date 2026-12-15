# Ship review M9A-spec-design: convention

Scope: `git diff 2c1d90ec..HEAD` (evidence excluded), checked against ARCHITECTURE AR-*, `.omp/rules/{rust-tests,ui-contrast-layout}.md`, the M9A phase code convention (CONTEXT line 5), D17/D35/D36, and `docs/knowledge`.

## Findings

- P2 · AR-71 · `crates/spec/src/lib.rs:1` (sites: `hash.rs:17`, `schema.rs:78,81,87,156,161`, `sync.rs:481,487,658,659`, `link.rs:106`) · The new library crate has 9 `.expect(..)` and 2 `unreachable!` outside tests. AR-71 bans `unwrap`/`expect`/`panic!` in library crates. `lib.rs` also lacks the `#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]` that model, import, workspace, engine, template, auth, http, i18n, script and store carry, so clippy cannot catch these (`clippy.toml` already allows them in tests). soap, grpc and mcp miss the attribute too; that gap predates this phase. · Fix: add the deny line to `lib.rs`. In `hash.rs:17` use `value.to_string()`, since a `Value`'s Display is compact JSON and cannot fail. Give `link::group_name` a `match` that returns `&'static str` (this also saves a `Value` allocation per call). Rewrite `schema.rs:152-161` and `sync.rs:474-487` with `let … else`/`Option` instead of `expect`/`unreachable!`. In `sync.rs:658-659` use `.unwrap_or(Value::Null)`. Keep one scoped `#[expect(clippy::expect_used, reason = "embedded schemas, compiled in schema::tests")]` on `schema::compiled`.
- P3 · D35 (dead skeleton leftovers) · `crates/spec/src/link/tests.rs:1` + `crates/spec/src/link.rs:110-111` · The T1 skeleton test file is still empty: 1 byte, 0 `#[test]`. `#[cfg(test)] mod tests;` compiles an empty module, so `link::` looks tested when it is not. Every other `src/*/tests.rs` in the crate has 3-18 tests. · Fix: delete `link/tests.rs` and the `mod tests;` line. If unit tests for `link` are wanted, add them, but `strip`, `collection_link` and `set_collection_link` are already covered by `acceptance_m5a/m9a/link.rs`.
- P3 · ui-contrast-layout "Tokens and kit components only" · `app/ui/src/lib/components/apidesign/SpecToolbar.svelte:43,54-60` · The stale-spec dot is a `<span class="badge">` restyled locally. `.badge` is a kit class (`components.css:765`) that brings `padding: 0 calc(var(--s1) * 1.25)`. With the global `box-sizing: border-box`, the 8 px `inline-size` cannot hold the 10 px of padding, so the dot renders about 10×8 px, not round. The kit already has an 8 px dot, `.dotc` (`components.css:835`). The `m4r/guards` ownership list does not include `badge`, so the gate missed it. No fixture shows this dot, so no screenshot covers it. · Fix: `<span class="dotc stale" …>` and keep only `.stale { background: var(--warn); }` in the local style.
- P3 · ui-contrast-layout "New screens" · `tools/fidelity/responsive.js:79-83`, `app/ui/src/dev/screens/` · `SpecNameSheet` (New Spec / Rename) and `SpecDeleteSheet` are new sheets with no dev fixture and no responsive entry. The rule requires both for every new screen or sheet; the M6B `loadtest-save` sheet is the precedent. AC-33 lists only 5 screens, so this is a rule gap, not an AC failure. · Fix: add an `apidesign-name` fixture (vi long name, error line shown) and an `apidesign-delete` fixture, plus their `SCREENS` rows. Or record a D-line in M9A-CONTEXT that exempts the two kit `Sheet` dialogs.
- P3 · naming / one convention · `crates/engine/src/watch.rs:110-118` vs `crates/workspace/src/specs.rs:47-60` · The engine re-implements the spec-file rule (yaml/yml/json extension, hidden components skipped) that `sendrook_workspace::specs::collect` owns. If the list rule changes and the watcher copy does not, the two drift apart: `spec://changed` fires for files the sidebar never lists, or misses ones it does. · Fix: export one `pub fn is_spec_name(name: &str) -> bool` from `specs.rs` (next to `SPECS_DIR`), use it in `collect` and `spec_changed`, and keep the `p.is_dir()` check in the watcher.

P1: none.

## Verified clean (no finding)
- **AR-01/02/03/05, AC-34.c.** `cargo tree -p sendrook-spec -e normal --depth 1` gives exactly `boon, granit-parser, sendrook-import, sendrook-model, serde, serde_json, thiserror`. `cargo tree -i sendrook-spec -e normal --depth 1` gives only `sendrook-engine`. There is no `tokio` in the tree (count 0). `layering.rs` and `acceptance_m1/layering.rs` both have `sendrook-spec: {model, import}`, the engine set includes it, `FORBIDDEN_IN_PURE` includes it, and the `ac32_c` boon pin is {engine, spec}. The manifest uses `*.workspace = true` like `crates/soap`. The app never names `sendrook_spec`, `sendrook_workspace` or `sendrook_import` (only comments in test support do), and `app/src-tauri/Cargo.toml` is unchanged.
- **AR-70/62/120.** `SpecError` derives `thiserror` and has `code()`/`args()`. It is wired into `EngineError::Spec` (code + args forwarded). The new `WorkspaceError::Spec*` variants carry codes. All 12 errors and 29 warnings are in `ERROR_CODES`/`WARNING_CODES`. The UI shows errors through `tCode(code, args)` in SpecEditor, SpecNameSheet, SpecProblems and SpecSyncSheet; SpecDocs shows one generic key by design.
- **AR-61/84.** The 11 `spec_*` commands and `window_open_api_design` are thin `<domain>_<verb>` wrappers. `capabilities/apidesign.json` is an explicit allowlist for `apidesign-*`.
- **rust-tests rule.** With `:(glob)` pathspecs, no new `tests/*.rs` or `tests/*/main.rs` and no `[[test]]` were added. The m9a suites are modules of `acceptance_m5a` behind `#![cfg(feature = "acceptance")]`, and test names are `acNN_x_*`; the exception is `codes::codes_spec_errors_and_warnings_are_registered`, which is mapped in the clause table of `m9a/mod.rs`. `sendrook-spec` has lib tests only.
- **dead_code.** No `#[expect(dead_code)]` or `#[allow(dead_code)]` is left in non-test code: the D35 skeleton markers in `spec.rs`/`spec_sync.rs` were removed. The two `#![allow(dead_code)]` lines are in test `support.rs` files, which matches m4c through m8b. Every `pub` item of `sendrook-spec` and the new UI store exports has a non-self user.
- **IDs in comments.** In non-test source, the only hit is the `(AR-86)` architecture rule reference in `workspace/src/specs.rs:77`, which is not a plan, phase or ticket ID. Test files cite `M9A-CONTEXT`, AC, D and T codes; `fixture-m5a.test.ts` "Contract (M5A-CONTEXT, T17)" and `m3b/helpers.ts` show this is existing practice. `locales/**` and migrations are clean. The `screens.json` reasons `M9B (UC51)` and `phase: "D65"` are required by AC-32.c and D36.
- **i18n.** No em dash in any added `.ftl` line. en and vi have matching key counts for the `apidesign*.ftl` files, and the `menu`/`palette` keys exist in both.
- **ui-contrast-layout.** Styles use tokens only: no raw colour, no `opacity` on text, no fixed px widths, and sizes are `calc(var(--s*))` with flex/min-size. Segments use the kit `Segmented` (tint + `--sel-mark`, D36a). The Specs row selection is a solid `--accent` row with `--fg-on-accent`, the same as `LoadSidebar` (`.row.on`). The new lint-mark pairs `--warn`/`--warn-soft` and `--err`/`--err-soft` are in `contrast.test.ts`. The 5 screens are in `responsive.js` and the fidelity pairs are in `screens.json`. The artboard departures (selected segment, "+" button and file icons, `plainCount`, dark sidebar WARN) are recorded in D36 before ship.

## docs/knowledge: what the docs task must add (nothing for M9A exists yet; `grep -ril 'sendrook-spec|apidesign|spec_list|specs/' docs/knowledge` is empty)
1. **New `modules/spec.md`** (same shape as `soap.md`). Cover:
   - **Purpose and deps:** pure, sync; normal deps exactly the 7 above; engine-only.
   - **Modules:** `parse` (→ `Value` + `schema::Dialect`; 3.2 and `swagger: 2.0` → `VersionUnsupported`), `schema` (embedded OAS 3.0/3.1 + `schema-base` from `schemas/`, see `SOURCE.txt`; the boon leaf reducer, one issue per pointer), `map::LineMap` (granit-parser, JSON pointer → 1-based line/column), `lint` + `lint/rules.rs` (rule ids, severities, sort order), `doc`, `hash` (`fnv1a64`, `group_hash`), `link` (`extra.openapi` shape, `strip`, `collection_link`/`set_collection_link`), `sync` (plan keys `add:`/`upd:`/`con:`/`mov:`/`del:`, 8 `SyncGroup`s, three-way base hashes, `relink`, `apply`).
   - **Errors:** `SpecError` codes.
   - **Fixture:** feature `fixture` (`USERS_SPEC`, `PETS_*`, `big_spec`).
   - **"Want to change X → touch":** add a lint rule; add a sync group; add a code.
   - **Traps:** the spec text is never re-serialized. `spec_hash` (FNV-1a of the bytes) is a different value from the workspace `spec_revision`. An external `$ref` is a warning and is never followed. **`cargo test -p sendrook-spec` does not compile without `--features fixture`** (verified: 9 × E0432 `crate::fixture`).
   - **Verify:** `cargo test -p sendrook-spec --all-features --lib` and `--release … perf::`.
2. **`INDEX.md`:** a new row "OpenAPI spec design → modules/spec.md". Also extend the Model, Workspace files, Import / export, Engine, Desktop shell, UI, Translations and Tests rows as below.
3. **`modules/workspace.md`:**
   - `specs` module: `SPECS_DIR`, `SPEC_FILE_LIMIT`, `SpecFile`, `list_specs`/`read_spec`/`write_spec` (expected revision → `spec.changed_on_disk`)/`create_spec`/`rename_spec`/`trash_spec`, `spec_revision`.
   - `spec.*` `WorkspaceError` codes; `FileIndex::format_version`.
   - Layout: `specs/` holds raw user files outside the model; `format_version` stays 10.
4. **`modules/model.md`:**
   - DTOs `Spec*`, `Sync*`, `Doc*`, `ApiDesignOpen`, `SpecChanged`.
   - The `extra.openapi` link on a collection, folder or request (AR-12 round-trip, not typed).
5. **`modules/import.md`:**
   - Public resolver API in `openapi.rs`: `resolve`, `refs`/`RefIssue`, `operations`/`OperationRef`, `operation_key`, `generate` → `Generated { imported, origins, tags }`, `Resolver::{parameters, example}`.
   - Behaviour change: `%XX` refs are now percent-decoded once.
   - `export::har::unmapped` ignores the `openapi` key.
6. **`modules/engine.md`:**
   - File table: `spec.rs` (`Engine::spec_*`, `subscribe_specs`, `spec_seen`) and `spec_sync.rs` (`Pending`, preview/commit/undo, `spec.sync_expired`, `WorkspaceEvent` after commit/undo).
   - `undo.rs` gains `Entry::Sync(SyncUndo)`, with `delete_undo` restored too. `ops.rs`: `duplicate_item` strips `extra.openapi`, and `delete_in` was added. `import.rs`: shared `write_examples`.
   - `watch.rs`: paths under `specs/` become `SpecChanged` (own writes skipped through `spec_seen`) and never reload the workspace. This changes the "Watcher reload + events" text at line 129.
   - Line 355: `boon` is now a direct dependency of engine and spec.
   - Verify line: add `--test runner spec_store:: spec_sync::` and `--test watch spec::`.
7. **`modules/app.md`:**
   - The 11 `spec_*` commands and `window_open_api_design`; capability `apidesign.json`.
   - The window: `WindowKind::ApiDesign`, label `apidesign-<ULID>`, one window per engine, `apidesign://open`, `spec://changed` forwarding (`forward_spec_events`).
   - Close through `window://close-requested`, then UI flush, then `window_close`; with the last main window, `close_companion` and `FLUSH_TIMEOUT` (2 s).
8. **`modules/ui.md`:**
   - `ApiDesignWindow` and `components/apidesign/*`; stores `apidesign.ts` (`lint`, `reveal`, `view`, `selectedProblem`, editor hooks) and `spec-editor.ts` (autosave debounce + flush, changed-on-disk bar).
   - `lib/cm/spec.ts` (`@codemirror/lang-yaml`, engine linter, line-number markers, `cm-spec` theme block in `cm/index.ts`).
   - `startApiDesignMenuBridge`, the palette command `api-design`, and the `Segmented` `plainCount` prop.
   - The dev fixtures `apidesign`, `apidesign-docs`, `apidesign-sync`.
9. **`modules/i18n.md`:** the 5 `apidesign*.ftl` files (one per UI area, D23), the `spec.*` error and warning codes in `errors.ftl`, and the `menu-window-api-design` / `palette-cmd-api-design` keys.
10. **`modules/tests.md`:**
    - The `m9a` modules in `acceptance_m5a` (engine, import, app) and `app/ui/tests/acceptance/m9a`.
    - The topics `runner/{spec_store,spec_sync}`, `watch_support/spec`, `codes_m4c/m9a`, `m3_model/m9a`, `run_ipc/spec_ipc`, `windows_support/apidesign`.
    - Layering now includes `sendrook-spec`.
    - The fidelity `apidesign-*` pairs: `exempt` Mock areas (M9B) and D65 masks only.
11. **New `flows/api-design.md`** (recommended): palette or menu → `window_open_api_design` → `spec_list` → edit, autosave and conflict bar → `spec_lint` (300 ms, stale replies dropped) → Problems/gutter `reveal` → Docs (`spec_doc`) → Sync sheet (`spec_sync_preview` → `spec_sync_commit` → `workspace://changed` → undo through `spec_sync_undo`).
