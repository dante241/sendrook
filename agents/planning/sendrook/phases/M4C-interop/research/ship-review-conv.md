The M4C diff follows the code conventions with one exception: a localization bug in HAR/OpenAPI export warnings (P2). The other findings are docs debt (CHANGELOG, knowledge map) and plan ids in tests. This is a read-only review: no edits, builds or tests run.

**Findings**
1. **P2** · `crates/import/src/export/har.rs:183-191`, `crates/import/src/export/openapi.rs:308-317` · Fluent arg contract (`export.auth_unsupported` is reused, per the contract's "Mã" list). HAR and OpenAPI attach only `location`, but `locales/{en,vi}/errors.ftl:93` renders `{ $lang }: { $auth } …`, so the export warnings sheet (`WarningsSheet.svelte:14` → `tCode`) and CLI `t.diagnostic` print it with unfilled placeholders. **Fix:** add `.arg("lang", "har"|"openapi3").arg("auth", <kind id>)` at both sites, or give these exporters their own message.
2. **P3** · `app/ui/src/dev/fixture-m4c.test.ts:1` ("T15 spec … (orchestrator)"), `import-add-files.test.ts:70,188`, `import-batch.test.ts:145` ("Spec (T10 contract)", "như M4"), `import-m4c-batches.ts:151` ("AC-14.e") · rule: no task/phase/AI refs in comments. **Fix:** describe the behaviour instead. Older tests did the same (`design-request-tabs.test.ts:28` "T20 contract").
3. **P3** · `tools/fidelity/README.md:119` ("phase `M4C-D27`") · same rule in prose docs. **Fix:** name the decision without the phase. Leave the `phase` fields in `screens.json`: masks are keyed by them by design.

**Checks that pass**
- **Layering:** no Cargo.toml changed. `cli` and `app` depend only on `sendrook-engine` and `sendrook-model`. Only engine uses `sendrook_import`. The import crate has no IO, and its deps are still model/serde/serde_json/thiserror.
- **No `unwrap`/`expect`/`panic!`** in non-test code. The indexing in `bruno/map.rs:113` and `har.rs:139` is guarded and follows the existing `postman.rs` pattern.
- **Error codes:** the 6 new error codes have an `EngineError::code`/`args` arm or `ImportError::Bru`. All new warning codes are in `WARNING_CODES` and have en+vi keys, and en/vi key sets match in every `.ftl`. No em dash. Args match the Fluent variables, except finding 1.
- **No hardcoded UI strings** in `ImportDialog`, `DropOverlay`, `export-collection.ts` or `Sidebar`.
- **UI rule:** the overlay text pairs were added to `contrast.test.ts`. No text is dimmed with `opacity` and no fixed widths were added. `import` and `drag-drop` were added to `responsive.js`, with fidelity pairs.

**CHANGELOG.md [Unreleased] (not updated, P2 docs)**
- **Added:**
  - Import Bruno (collection folder + single `.bru`), HAR 1.2 (folder per host, responses become Examples, `Set-Cookie` masked), Swagger 2.0.
  - Bulk import of several files and folders on one sheet, with per-item checkboxes and Add Files…/Choose Folder….
  - Drag files or folders onto the window to import ("Drop to import").
  - Export a collection or folder as HAR 1.2 / OpenAPI 3.0.3 via sidebar "Export as ▸" and the Docs Export menu, with masking.
  - CLI `sendrook import PATH... --workspace` (one line per source, a source error exits 1) and `export --as har|openapi3`.
- **Changed:**
  - Line 17's menu label "Xuất thành collection Postman…" is now "Xuất dạng ▸ Postman Collection v2.1…".
  - Line 18's `sendrook import <file>` and `--as <ngôn ngữ|postman>` usage is outdated.
  - `export.field_dropped` now names the format.

**docs/knowledge/* (stale, P2 docs)**
- `modules/import.md`:
  - `ImportFormat` list: add Bruno/Har/Swagger2 and the detect order (Bruno before YAML).
  - Add `bruno::{parse,parse_collection}`, `har::parse`, `swagger2::parse`, `parse_file`, `export::{har,openapi}::export`, and `ImportError::Bru`.
  - Add the Bruno/HAR/Swagger 2 and HAR/OpenAPI warning codes.
  - Update the "New collection export format" recipe to the `ctx-export` submenu and `EXPORT_FILES`.
  - Add the new tests to the Verify list.
- `modules/engine.md:45,138-140`: `import_preview_paths` → `ImportBatch`, `walk.rs` limits and symlink/FIFO rules, `import_commit(include)`, HAR/OpenAPI folder export with inherited settings and masking.
- `modules/app.md:72`: `import_preview_file` is gone, replaced by `import_preview_paths`; `import_commit` takes `include`.
- `modules/model.md:42-43`: `ImportBatch`/`ImportSource`/`ImportItem`/`ImportItemKind` replace `ImportPreview`; `ExportFormat` gains Har/Openapi3.
- `modules/ui.md:86-90`: Import sheet batch flow, `DropOverlay` + `lib/import/drop.ts` `setDropBackend`, `export-collection.ts`, Docs export menu.
- `INDEX.md:12`: add the new formats to the import/export row.