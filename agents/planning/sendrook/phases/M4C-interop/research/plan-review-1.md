**Verdict: NEEDS-FIX.** I found 3 P1 and 6 P2 issues; the plan's overall structure holds up.

**P1**
1. **T8 is missing `[depends: T4]`** (PLAN L58). AC-07.c, AC-08.a and AC-20.a–b need real Swagger 2 parsing (Petstore, 3 requests, `import.swagger_form_file`). T8 may be dispatched as soon as T1–T3 are done, while `swagger2` still has T1's placeholder body. Then `swagger.json` comes back as an error source and T8's verify can never pass in that worktree. T9 and T13 inherit the problem.
2. **Literal credentials can leak in HAR export.** D21 (CONTEXT L300) says a literal Bearer or ApiKey value becomes `***`. The T5 contract (PLAN L44) only names Basic, and no clause has a literal Bearer token or a query-placed ApiKey (AC-09.c/f, AC-11.b at L136/139/157). The test reviewer only sees clauses and the contract (KNOWLEDGE L35), so nothing will test this. Add a clause and a contract line.
3. **Some existing tests that pin the old contract belong to no task.** TZ's `pnpm test:acceptance` will fail and no task owns the fix:
   - `app/ui/tests/acceptance/design-menu.test.ts:267` checks `ctx-export-postman`.
   - `m4/snippet.test.ts:142-169` uses `ctx-export-postman` and `export-postman-done`.
   - `m4/locales.test.ts:36,39` lists keys D26 deletes, plus `import-count-*`, which T10 may drop.
   - `m4r/docs.test.ts:48,60` expects `docs-export` to save directly, but it will now open a menu.
   - `crates/cli/tests/acceptance_m4/main.rs:264-300` pins a single `cli-import-summary` line.

   Add these to the `[file:]` and verify of T12, T10 and T13.

**P2**
4. **What happens to a known-but-broken file inside a scanned folder is unspecified** (AC-07.d/f at L114/116, D15 at L294). Examples: `detect` returns `import.json`, `.yaml` or `unsupported_version`; parsing fails after detection; the file is over 50 MB or unreadable. It is unclear whether that becomes an error source or `file_skipped`, and `reason` only allows `unknown_format` or `not_bru`. T0 and T8 will pick different answers.
5. **Folder walk safety:**
   - Only regular files should be opened. A FIFO, or a file symlink pointing to one, makes `File::open` block the worker forever.
   - There is no total size cap: 200 files × 50 MB means up to 10 GB held in `Pending`. `scout-engine.md:45` recommended "per file plus a total cap".
   - The walk should stop at the 201st file (someone drops `~`), not list everything and count afterwards.
6. **Folder export (AC-11.c, L158).** `container_in` (`export_collection.rs:124-139`) copies only the folder's own headers, auth and variables. HAR and OpenAPI need the parent headers, the inherited auth, and the collection variables for the server `default`. The T7 contract (L55) doesn't say how. Specify that this folding happens only for `Har`/`Openapi3`, so Postman bytes stay the same (AC-11.e).
7. **Drag-drop regression.** On macOS, Tauri's `onDragDropEvent` may fire `enter`/`drop` with `paths: []` during internal drags (this is from memory; I did not reproduce it). AC-15.g (L197) only tests HTML5 events. Add a clause: empty `paths` means no overlay and no IPC. Today only the manual check AC-15.i would catch it.
8. **Red test files are too big for the reviewer.** T8's single red file `import_batch.rs` carries 27 clauses, T2's `bruno.rs` 23, T10's `import-m4c.test.ts` 16. That won't fit in about 200 lines, and the reviewer cut off a 492-line file before (KNOWLEDGE L59). Give each of these tasks at least two `[red:]` files.
9. **AC-08.h (L133) can't be tested.** M4 has no duplicate-name rule for collections; commit just pushes them (`import.rs:105-113`). State the observable result (two collections with the same name and different ids) or drop the clause.

**P3**
10. AC-14.b (L177): the T10 contract doesn't say where `{platform}` for `import-caption-dropped` comes from.
11. T7 masking collection and folder headers for Postman produces `export.credential_masked` warnings for headers Postman leaves out anyway.
12. HAR import keeps response `Set-Cookie` values in example files with no warning, because `leaks::scan` only scans requests. Also pin `request.cookies` and `response.cookies` to `[]` in the HAR export contract.
13. Three KNOWLEDGE lessons are not in PLAN L7:
    - run `cargo fmt` on test files before `engine_red`;
    - re-run red with the code stashed after any approved test edit;
    - `touch crates/i18n/build.rs` after merging Fluent keys.
14. T8 removes `import_preview_file` and changes `import_commit`, so cli and app won't compile until T13/T9. Note this the same way the T9→T10 `pnpm check` gap is noted.

**Checks that passed:**
- Every UC45 clause has an AC, and every AC has a task and a runnable verify.
- The T1 placeholder bodies are safe: T2–T6 red tests plus TZ's `cargo test --workspace` catch any left over.
- File ownership (D28), the dependency order T12→T9→T10→T11 and the parallel tasks make sense, apart from item 1.
- `bindings.ts`, `build.rs` COMMANDS, capabilities, `contract.rs` and `WARNING_CODES`/`ERROR_CODES` are covered.
- Fidelity masks: the D27 caption mask is a recorded decision; the rest are native or other-phase masks copied from `main-light`.