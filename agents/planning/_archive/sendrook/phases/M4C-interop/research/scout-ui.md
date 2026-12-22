I couldn't create `agents/planning/sendrook/phases/M4C-interop/research/scout-ui.md`: this session has no file-write tool. The full report is below so you can save it as is.

```markdown
# M4C scout — UI side (Import / Export / DragDrop / fidelity / locales)

## 1. Import sheet today (single source only)
- `app/ui/src/lib/components/import/ImportDialog.svelte`: a single `Sheet` (width lg, testid `import-dialog`) with three steps shown by a read-only `Segmented` (Source / Review / Done).
  - Source step: a `pick()` button calls `open({ multiple: false, directory: false })`, then `ipc.call('import_preview_file', { path })`. There is also a paste textarea that goes to `import_preview_text`.
  - Format detection happens in the engine. The UI only shows `t('import-format-${preview.format}')`.
  - Review step: a 1-row `Table` with columns Item / Format / Requests and no checkbox column. It holds `source ?? import-source-text` and the counts (collections, folders, environments, examples, plus globals).
  - Review left box: an "Import into" `PopUp` (Workspace or any collection/folder, built by `targets` walking the tree), a Secrets row (`preview.secrets`) and a Scripts and examples row.
  - Review right side: a warnings table. `warningParts()` splits `args.location` off the `tCode` message.
  - Commit: `import_commit({ id, parent, expectedVarsRevision })`. `vars.stale_revision` reloads env. The status toast offers Undo via `workspace.remove(created)` and shows `commitAdded()` warnings.
  - Footer: Back (review only), Cancel, and Import / "Import N Requests".
- Types (`app/ui/src/lib/bindings.ts:1498,1518`):
  - `ImportFormat` = postman_collection | postman_environment | postman_globals | insomnia4 | insomnia5 | open_api3 | curl.
  - `ImportPreview` is one preview: {id, format, collections, folders, requests, environments, globals, examples, secrets, warnings}. It has no per-file or per-item list, so bulk import needs a new shape or `Vec<ImportPreview>`.
- IPC (`app/src-tauri/src/commands/import.rs:12-50`): `import_preview_file(path: String)`, `import_preview_text(text)`, `import_commit(id, parent, expected_vars_revision)`. All of them take a single path or a single id.
- Entry points:
  - `'import-open'` (`App.svelte:566`) sets `importInto = 'Workspace'`. With no workspace it opens New Workspace first and then imports.
  - `App.svelte:939` mounts `<ImportDialog parent={importInto}>`.
  - Sidebar `ctx-import` (`Sidebar.svelte:403`).
  - `Welcome.svelte:62` and `NewWorkspaceSheet.svelte:114`.
- Drag-drop to import: **none exists**.
  - The only `ondrop` handlers are internal: `Sidebar.svelte:497`, `KvTable.svelte:295` and `TabBar.svelte:184`.
  - Nothing in app/ui or app/src-tauri uses `onDragDropEvent`, `dragDropEnabled` or `DragDrop`.
  - `tauri.conf.json:14-24` window "main" has no `dragDropEnabled` key, so the Tauri default (enabled) applies. [INFERENCE] Native drops therefore arrive as absolute paths through `getCurrentWebview().onDragDropEvent` (enter/over/drop/leave), as M4 research noted (`phases/M4-import-export/research/import.md:17,60`).
  - No folder reading exists in the UI. Directory expansion (Bruno folders, a dropped folder) must happen in the engine/Tauri side, because the capabilities have no `fs:` permission (`capabilities/default.json`; acceptance_m1 test at `:427` forbids `fs:`/`shell:`).
  - Capabilities `dialog:allow-open` and `dialog:allow-save` are already granted.
  - [INFERENCE] Tauri drag-drop enabled can swallow HTML5 dnd on Windows. The Sidebar, KvTable and TabBar drags rely on HTML5 dnd and must be re-tested if the window config changes.

## 2. Export UI today
- Collection/folder export exists only as Postman.
  - Sidebar context entry `ctx-export-postman` ("Export as Postman collection…", `Sidebar.svelte:404`) on collection/folder rows only. `exportPostman()` (`Sidebar.svelte:448-454`) calls `save({ defaultPath: name.postman_collection.json })`, then `collection_export({ id, format: 'postman', path })`, then the toast `export-postman-done {warnings}`.
  - Docs view Export button calls `exportDocs()` (`docs/docs-view.ts:91-104`, same flow, `fileStem()` slug).
- Backend: `collection_export(id, format: ExportFormat, path)` (`commands/collection.rs:24-37`) returns `ExportSaved {path, bytes, warnings}`. `ExportFormat = "postman"` only (`bindings.ts:1162`).
- There is no format picker and no export sheet. The toast shows only the warning count, so warnings are not listed. Tests: `export/export.test.ts:283-315` and `sidebar.test.ts:442-451`. `tree-keys.test.ts:186` pins the `ctx-export-postman` id.

## 3. Design
- `Import.dc.html` / `ImportDark.dc.html` (Review step, sheet 880 px wide, top 52):
  - Title "Import 4 files". Caption "Dropped from Finder · nothing is written until you click Import". Steps Source / **Review** / Done.
  - Table columns: [checkbox] | Item | Format (120) | Requests (70). Rows (`Import.dc.html:32-37`):
    - ☑ ▾ **Team API** `team.postman_collection.json` · Postman v2.1 · 36
    - ☑ (indented) Environment "dev" → **Development (2)** · Postman env
    - ☑ (indented) Globals · 5 variables · Postman globals
    - ☑ ▸ **Auth** `auth/ (12 .bru)` · **Bruno** · 12
    - ☑ ▸ **Petstore** `swagger.json` · **Swagger 2.0** · 19
    - ☐ ▸ dim "Browser session" `checkout.har` · **HAR 1.2** · 143, shown dim and **unchecked by default**
  - Box rows:
    - Import into = PopUp with options "Workspace CV, new collections" / "Workspace CV, merge into existing" / "New workspace…". The app has only the first, plus collection/folder targets.
    - "Secrets found" with a small line *listing names* (accessToken, clientSecret, apiKey, dbPassword) → "4 → Keychain".
    - "Scripts and examples" with "14 scripts kept with their requests · 6 saved responses".
  - Right side: "3 warnings":
    - "Auth "Hawk" isn't supported, set to No Auth" with location `Team API › Auth › Refresh token`
    - "Environment "dev" exists, renamed" with location `dev.postman_environment.json`
    - "Swagger formData file field mapped to multipart" with location `swagger.json › paths./pet/{petId}/uploadImage`, i.e. the location is prefixed by the file name.
  - Caption "Every skipped or changed field…⌘Z".
  - Footer: **Add Files…** (left), spacer, Cancel, **Import 67 Requests**. 67 = 36 + 12 + 19, so the HAR row is excluded and the total counts checked rows only.
- `DragDrop.dc.html` is the Main window with `drop-file` and `drag-demo`. Overlay (`Main.dc.html:478-484`, `div.drop role=status`): 40 px download icon in accent colour, **"Drop to import"** (15 px bold), caption "team.postman_collection.json · Postman v2.1 · 36 requests". That caption means the overlay previews name, format and count while hovering. `MainVi.dc.html` has the same block. The `drag-demo` part (sidebar row drag `dragging`/`drop-before`) is existing tree DnD, not M4C.
- **No Export artboard.** Export appears only as:
  - the Docs toolbar "Export" button (`Docs.dc.html:40`)
  - a DSControls "Export" popup with cURL/Postman (`DSControls.dc.html:73`)
  - Runner, LoadTest and Cookies export buttons, which are not M4C
  - Nothing designs HAR or OpenAPI export. `UpdateAbout.dc.html:37-40` copy says "Import and export… Secrets are masked in every export".
  - Format lists: Welcome "Postman, Insomnia, OpenAPI, Bruno, HAR, cURL" (`Welcome.dc.html:30`); NewWorkspace "Postman, Insomnia, OpenAPI, Bruno, HAR" (`NewWorkspace.dc.html:79`).
- Fidelity masks tagged M4C: 3 per theme.
  - `tools/fidelity/screens.json:8440-8460` (import-light) and `:8885-8905` (import-dark):
    - title [280,64,330,38]
    - per-file table [284,112,452,184]
    - Add Files… [284,462,110,32]
  - The overlay `import-dialog` cause note at `:8730` and `:9175` says "a single pasted source vs the mockup's four dropped files". After M4C, drop these masks and the cause notes.

## 4. Fidelity / responsive entries
- `tools/fidelity/screens.json`: entries `import-light` (8302) and `import-dark` (8755) exist. **There is no `dragdrop` entry** and no ref PNG in `tools/fidelity/refs`. `DragDrop.png` exists only in `docs/design/sendrook-ui/screens/`.
- Dev screen `app/ui/src/dev/screens/import.ts` pastes `{info:{name}}` and clicks Preview, so it lands on the review step with one source. Fixture: `fixture.ts:37` ('import'); `fixture-data.ts:51,606` `importPreview: {name, preview}` and `:907-908` mocks `import_preview_file`/`import_preview_text`.
- For M4C:
  - The fixture needs a multi-file preview (4 files, including Bruno, Swagger 2 and an unchecked HAR) reached through the new bulk path (drop or Add Files) so the title, table and Add Files are unmasked.
  - Add a `drag-drop` dev screen plus screens.json entries (light, maybe dark) driving the drop-hover overlay. Masks: native window, plus the M10/M7/M12/M5 masks copied from the main entries.
- `tools/fidelity/responsive.js:41`: SCREENS has `{ id: 'import', screen: 'import', theme: 'light', lang: 'en' }`. Add `drag-drop` there too.

## 5. Locales
- `locales/{en,vi}/import.ftl`:
  - Has title, pick, text-label, preview, steps, review-format, into, counts, done/undo, `import-format-{postman_collection,postman_environment,postman_globals,insomnia4,insomnia5,open_api3,curl}`, hint, secrets, warnings, `import-commit-requests`.
  - Missing:
    - the `import-format-*` labels for bruno, har and swagger2
    - "Import N files" title and "Dropped from Finder" caption
    - Add Files…
    - include-row aria label
    - Drop to import + overlay caption
    - folder row caption ("auth/ (12 .bru)")
    - per-file error rows
  - The mockup "Postman v2.1" / "Postman env" labels differ from the current `import-format-*` strings.
- `locales/{en,vi}/export.ftl`: only the snippet language strings and `export-postman-done`. Needs `export-har-done` / `export-openapi-done` (or a generic `export-done {format}`). `sidebar.ftl:14` has only `sidebar-export-postman`; add "Export as HAR…" and "Export as OpenAPI 3…" or an "Export…" submenu.
- `errors.ftl:67-76` has `export-*` codes. `export-field_dropped` hard-codes "Postman v2.1", so it needs a `$format` argument or new codes. Add new `import-*` warning codes for Bruno, HAR and Swagger (e.g. `formData` file → multipart).
- Stale format lists:
  - `workspace.ftl:52` `workspace-welcome-import-hint` = "Postman, Insomnia, OpenAPI, cURL" (the design adds Bruno and HAR)
  - `cli.ftl:33` `cli-help-import` (en and vi)
  - `cli.ftl:53` `cli-help-export` ("as a Postman collection")

## Bổ sung bản đồ (files and symbols the plan must touch)
- `app/ui/src/lib/components/import/ImportDialog.svelte` — multi-source state; per-item checkbox table with tree rows (collection ▾ / env / globals indented); "Import N files" head; Add Files… footer (`open({multiple:true})`, plus `directory:true` for a Bruno folder); commit sums checked rows; file-prefixed warning locations. Tests: `import.test.ts`, `import-m4r.test.ts`, `import-report*.test.ts`.
- `app/ui/src/App.svelte` (`import-open` at :566, mount at :939) — new drop overlay (`onDragDropEvent` enter/over/drop/leave) opening ImportDialog with `paths: string[]`. Probably a new `components/import/DropOverlay.svelte`.
- `app/src-tauri/src/commands/import.rs` — `import_preview_paths(paths: Vec<String>)` or bulk equivalent; `import_commit` with included item ids. `build.rs` COMMANDS, `capabilities/default.json` `allow-*`, `tests/acceptance_m2/contract.rs` exact command set; `bindings.ts` regenerated (`ImportFormat`, `ExportFormat`, new preview shape).
- `app/src-tauri/src/commands/collection.rs::collection_export` (format is already a parameter).
- `Sidebar.svelte:404,448` `exportPostman`, `docs/docs-view.ts:91` `exportDocs`, `export/export.test.ts`, `sidebar.test.ts:442`, `tree-keys.test.ts:186`.
- `app/ui/src/dev/screens/import.ts`, new `dev/screens/drag-drop.ts`, `dev/fixture.ts:37`, `dev/fixture-data.ts:51,606,907`; `tools/fidelity/screens.json:8440-8460,8730,8885-8905,9175` plus a new drag-drop entry and ref; `tools/fidelity/responsive.js:41`.
- `locales/{en,vi}/{import,export,errors,sidebar,workspace,cli}.ftl`.

## Open decisions (recommended option first)
1. **Bulk IPC shape** — recommended: one `import_preview_paths(paths)` returning an `ImportBatch {id, sources: [{path, name, format, items:[{key, kind, name, requests, included_default}], warnings}]}` and `import_commit(id, parent, include: Vec<key>, rev)`. This keeps single-file and paste as a 1-source batch, so there is one code path. Alternative: N × `import_preview_file`, with the UI aggregating and committing N times. Rejected: no atomic Undo and N vars-revision races.
2. **Folder expansion** — recommended: the engine walks the directory: `bruno.json` means a Bruno collection, otherwise recurse files by sniffing. Keep `fs:` out of capabilities (an acceptance test forbids it).
3. **HAR default unchecked** (as the mockup shows) — recommended: follow the mockup (`included_default=false` for HAR) because HAR sessions are noisy. Revisit if UC45 says otherwise.
4. **"merge into existing" / "New workspace…" targets** — recommended: defer (not in the AR-90 contract). Keep the current Workspace/collection/folder PopUp and add a mask with reason, phase M4C-later or M9.
5. **Export UI** (no artboard) — recommended: replace `ctx-export-postman` with one "Export…" context entry plus Docs button using a native save dialog. The format comes from a small PopUp (Postman v2.1 / OpenAPI 3 / HAR) in a light sheet, or from file-type filters on `save()`. The cheapest is `save({filters:[…]})` with the format read from the chosen extension. Alternative: three separate menu entries (`ctx-export-postman` / `-har` / `-openapi`), which is simplest and keeps existing ids and tests. Lean toward the three entries, since no design exists.
6. **Drop overlay preview caption** ("name · format · N requests" while hovering) — recommended: show only the file count / names during hover (no parse on hover) and parse on drop. Mask the caption with reason "count shown after drop".
7. **Secret names list** under "Secrets found" — recommended: add `secret_names` to the preview (cheap, matches the mockup), or mask it.
```

**Summary:**
1. The Import sheet (`ImportDialog.svelte`) handles one file or one paste: `open({multiple:false, directory:false})`, a 1-row review table, the Import into PopUp, secrets and warnings, then commit with Undo. `ImportPreview`, `ImportFormat` and the IPC commands are all single-source.
2. Dropping files to import doesn't exist at all: no `onDragDropEvent` and no overlay. Tauri drag-drop is on by default, and folder reading has to live in the engine because `fs:` is banned.
3. Export is Postman-only: sidebar `ctx-export-postman` and the Docs Export button call `save()`, then `collection_export(format)`. There is no Export artboard and no format picker.
4. The Import mockup shows 4 dropped files with checkboxes (Postman, env, globals, Bruno folder, Swagger 2.0, an unchecked HAR 1.2), "Add Files…" and "Import 67 Requests". DragDrop is a "Drop to import" overlay. 3 masks per theme are tagged M4C, and there is no dragdrop fidelity entry or dev screen.
5. The locales lack Bruno/HAR/Swagger 2 format labels, bulk and drop strings, and HAR/OpenAPI export strings. Several format lists are stale (welcome, cli), and `export-field_dropped` hard-codes Postman.