# M9A-spec-design — engine scout (2026-12-15)

Scope: the engine/storage/lint/sync half of UC54. Verified the early scout (`phases/M9-api-design/research/scout.md`) against the code; spikes are in `/tmp/m9a-scout/spike` (boon + granit-parser + `sendrook_import::openapi`, built `--offline` against a copy of the repo `Cargo.lock`). Nothing in the repo was edited except this file. The UI contract (§6) was agreed with `ScoutM9aUi` (`scout-ui.md` §4).

## 0. Scout claims: verdict

| Claim | Verdict |
|---|---|
| `open` reads only `sendrook.yaml`, `collections/`, `environments/` | ✔ `sendrook_workspace::open` → `Loader::children(COLLECTIONS)`, `Loader::examples`, `Loader::environments`. `save_with` only renames/deletes files `FileIndex` knows → `specs/` is never touched by a model save |
| `watch::ignored` skips only `.sendrook`/`.tmp*` | ✔. Also: engine `watch::start` **ignores the batch paths**: every batch → `reload` → `open` + `merge`; an equal model → **no event** (engine.md). So today a `specs/` edit costs a full workspace reload and is invisible to the UI |
| granit-parser 2.1.0 in the lock, MIT OR Apache-2.0 | ✔. serde-saphyr 2.1.1 depends on it `version = "2.1.0"` (features std, error_messages, + comments via its feature). A direct dep adds **0 lock entries** (spike lock diff = only the spike crate). The registry also caches 2.2.0: pin `granit-parser = "2.1"` and no `cargo update` |
| boon 0.6.1 supports both OAS dialects | ✔ spike (§2). The only allow-list exception is `borrow-or-share` (MIT-0), already in `deny.toml` |
| Stamp `openapi.operation` in the importer → goldens change | Correct, but **avoidable**: only `swagger2/petstore.expected.yaml` (via `common::assert_golden(&imported)`) serialises `from_value` output. Recommend not stamping in `from_value` (§4) → no re-bless/re-red |
| No format bump | ✔ confirmed (§1.4) |

## 1. Spec storage

**1.1 Layout.** `specs/` under the root. Any `*.yaml|*.yml|*.json` in it (recursive, hidden files and `.tmp*` skipped) is a spec candidate. Files are user-owned raw text: read and written as bytes, never re-serialised (comments, key order and anchors kept). New specs: `specs/<slug>.yaml` (slug from the private `slug` module in `crates/workspace/src/slug.rs`, which needs a `pub fn` or `pub use`; `-2` suffix as for collections). The listing reports `version` = the raw `openapi` value, or `spec.not_openapi` / `spec.version_unsupported` (Swagger 2 can be listed but not synced in M9A [recommend]). Size cap: reuse `FILE_LIMIT` (50 MiB, `engine/src/import/walk.rs`) → `spec.too_large`. Non-UTF-8 → `spec.not_utf8`.
M9B room: `mocks/` sits next to `specs/` with the same rules; the per-machine running state goes in `.sendrook/local.yaml`.

**1.2 Read/write/conflict: same path as everything else, applied to raw files.** No raw-text workspace file exists today; the closest primitives:
- `sendrook_workspace::write_atomic` (pub; temp file in the same dir → fsync → persist; permissions kept) = AR-23 as-is. `write_if_changed` is private and is the right one to expose.
- `fingerprint(bytes)` (private, `DefaultHasher`) + `changed_on_disk(dir, &FileIndex)` are how the model detects outside writes. Recommend a new module `crates/workspace/src/specs.rs`: `SPECS_DIR`, `list_specs(root) -> Vec<SpecFile{rel, bytes_len}>`, `read_spec(root, rel) -> (String, Revision)`, `write_spec(root, rel, text, expected: Option<Revision>) -> Result<Revision, WorkspaceError>` (`expected` ≠ the on-disk fingerprint → new `WorkspaceError::SpecChanged` → code `spec.changed_on_disk`), `create_spec`, `rename_spec`, and delete through the existing `TrashBin` (`drop_files` is private; expose a `trash_files`). Path validation: `rel` must stay under `specs/` (reject `..`/absolute → `spec.path_invalid`, as AR-86 does for files).
- `Revision` = fingerprint as hex `String` (the IPC-safe CAS token, like `vars_revision` / `settings.stale_revision` but per file). It is in-memory only, so `DefaultHasher` is acceptable here (unlike §4.3).
- AR-25 flow: the UI holds `{text, revision}`. Save with a stale revision → `spec.changed_on_disk`; the UI offers keep mine (save with `expected: None` = overwrite) or take disk (`spec_read`). This reuses the file-conflict sheet.

**1.3 Watcher.** Change `engine/src/watch.rs::start`: split each batch, so paths under `<root>/specs/` → `SpecChanged { path, revision }` events on a new `broadcast` (Tauri `spec://changed`). Reload the model only when other paths remain (this also removes the useless full reload on every spec save). Own writes are filtered by a per-session `spec_seen: BTreeMap<rel, Revision>` that `spec_save` updates (same idea as `FileIndex.1`). Do **not** change `workspace::watch::ignored` (the M9B `mocks/` files need it too). Build the watcher off the async threads (KNOWLEDGE 2026-11-17 failure) — unchanged.

**1.4 Link spec ↔ collection: `extra`, not typed.** `Request` literals: ~333 `Request {` sites; `Collection {`: ~80. Every typed field added in M7/M8 meant fixing all of them (KNOWLEDGE T2). AR-12 already round-trips unknown keys (`#[serde(flatten)] extra` on `Request`, `NodeFile`, `Folder`), and `RequestEdit` never touches `extra`. Shape (typed accessors in the new crate, raw `extra["openapi"]` on disk):
- collection: `openapi: { spec: "specs/users.yaml", sync: { name: <h>, description: <h>, base_url: <h> } }`
- folder: `openapi: { tag: "pet" }` (tag folders found again after a user renames them)
- request: `openapi: { operation: "GET /users/{id}", sync: { name: <h>, url: <h>, params: <h>, headers: <h>, body: <h>, auth: <h>, description: <h> } }`

`format_version`: `kinds_format_version`/`uses_*` look only at typed fields; `extra` raises nothing. Old apps keep the key (AR-12) and never read `specs/` → **no bump, stays 10**. Old app edits a synced request → its hash goes stale → sync treats it as a user edit (safe direction). Duplicating a node copies `extra` (`Engine::duplicate*` in `ops.rs` copies the node whole) → recommend that duplicate drops `extra.openapi` from the copies. Sync also guards against duplicates: the first in tree order wins, the others get `spec.sync_duplicate_link {operation}` and are treated as unlinked.

## 2. Lint

**2.1 Spike results** (release, M-series):
- Both official schemas embedded with `include_str!` (no IO): 3.0 `oas/3.0/schema/2024-10-18` (draft-04, `id`), 35.7 KB; 3.1 `oas/3.1/schema-base/2025-09-15` + `dialect/2024-11-10` + `meta/2024-11-10` + `schema/2025-09-15` (2020-12, `$dynamicRef`), ≈37 KB. Total ≈73 KB of binary. Compiling both: 5–12 ms (do it once per process, `OnceLock`). Licence: Apache-2.0 (OAI repo `LICENSE`). Ship as `crates/spec/schemas/*.json` + `SOURCE.txt` (URL, date, licence), like `import/tests/fixtures/openapi/SOURCE.txt`.
- **Use `schema-base` for 3.1**: the plain 3.1 `schema` does not validate Schema Objects (`type: objekt` passes). `schema-base` catches it.
- boon's default `Compiler` registers a `FileLoader` for `file:` → call `use_loader(NoLoader)` (AR-02).
- Artboard spec: boon gives exactly 1 leaf, `/paths/~1users~1{id}/delete/responses` minProperties, mapped to line 14 col 7. The map also gives `…/get/summary` → 8 and `/components/responses/UserList` → 17, matching the artboard.
- **boon noise needs a reducer.** A 3.0 parameter without `in` gives 5 leaves at one pointer (`missing in`, `schema`, `content`, `$ref`, `oneOf failed`); every bad schema also adds `missing $ref` at each ancestor (Reference branch of `oneOf`). Reducer: (1) drop `Required{["$ref"]}` leaves and `Group`/`oneOf`/`anyOf` summary leaves when other leaves exist; (2) drop a leaf when a deeper leaf exists under its pointer; (3) merge the leaves of one pointer into one problem (`Required` lists merged); (4) drop a schema leaf whose pointer an own rule already reported (own rule wins). With the reducer the artboard spec gives 1 error (`operation-responses`) + 2 warnings.
- Line map (granit-parser events, ~120 lines in the spike): the key token's line/col for map members, the node start for sequence items. **Aliases**: an alias pointer → anchor pointer prefix rewrite (`/paths/~1pets~1{id}/get/responses/500/…/type` → the anchor's line 9). **Merge key** `<<: *a` (serde-saphyr applies it): members resolve to the `<<` line (fallback to the nearest ancestor). Flow style and JSON text: correct (`{"version": 1}` → 3:26). Unknown pointer → nearest ancestor.
- Syntax errors need no granit: `openapi::decode` already returns `ImportError::{Yaml,Json} { line, column }` → `spec.syntax`.
- **1 MB spec** (1 613 paths, 3 226 ops, 50 k pointers): decode 41–53 ms + map 33 ms + boon 7 ms + `from_value` 5 ms ≈ **86–100 ms**. A debug build is slower [INFERENCE ~5–10×]. Run lint in `Engine::blocking`, have the UI debounce (~300 ms) and drop stale replies. Optimisation if needed: build the line map only when problems exist.

**2.2 Types (new pure crate `sendrook-spec`, §7):**
```rust
pub enum SpecSeverity { Error, Warning, Hint }
pub struct SpecProblem { rule: String, code: String, severity: SpecSeverity, path: Vec<String>,
  line: u32, column: u32, end_line: u32, end_column: u32, args: BTreeMap<String,String>, message: String }
pub struct SpecLint { version: Option<String>, paths: u32, operations: u32, errors: u32, warnings: u32,
  problems: Vec<SpecProblem> /* sorted by line */ }
pub fn lint(text: &str) -> SpecLint   // pure; also the source of SpecEntry counts
```
`path` = unescaped segments (the UI renders `paths./users/{id}.delete`), positions 1-based on the key token. Reusing `Diagnostic` alone is not enough (no severity/position). `code` + `args` keep AR-120.

**2.3 Rule set (fixed in M9A; rule id = Spectral `oas` name where one exists).** E = error, W = warning, H = hint.
| rule | sev | code | args |
|---|---|---|---|
| (parse) | E | `spec.syntax` | `line`,`column` |
| (version) | E | `spec.not_openapi` / `spec.version_unsupported` | `version` |
| `oas-schema` | E | `spec.schema_required` / `_unknown_field` / `_type` / `_enum` / `_empty` / `_pattern` / `_format` / `_invalid` | `property` / `property` / `want`,`got` / `allowed` / – / `pattern` / `format` / `keyword` (from boon `ErrorKind::{Required, AdditionalProperties, Type, Enum, MinProperties\|MinItems, Pattern, Format, _}`) |
| `operation-responses` | E | `spec.operation_no_responses` | `operation` |
| `ref-unresolved` | E | `spec.ref_missing` | `ref` |
| `ref-cycle` | E | `spec.ref_cycle` | `ref` (a `$ref`→`$ref` chain loop only; recursive schemas are legal) |
| `ref-external` | W | `spec.ref_external` | `ref` (single-file specs in M9A) |
| `operation-operationId-unique` | E | `spec.operation_id_duplicate` | `id`,`first` |
| `path-params` | E | `spec.path_param_undeclared` / `_unused` / `_not_required` | `param`,`operation` |
| `path-declarations-must-exist` | E | `spec.path_param_empty` | `path` (`{}`) |
| `path-not-ambiguous` | E | `spec.path_ambiguous` | `path`,`other` (`/a/{x}` vs `/a/{y}`) |
| `operation-success-response` | W | `spec.operation_no_success` | `operation` (no 2xx/3xx/`default`) |
| `response-description` | W | `spec.response_no_description` | – (own rule beats the schema `required`, see artboard row 3) |
| `summary-capital` | W | `spec.summary_lowercase` | `operation` (artboard row 2) |
| `operation-operationId` | W | `spec.operation_id_missing` | `operation` |
| `operation-tag-defined` | W | `spec.tag_undefined` | `tag` |
| `oas3-api-servers` | W | `spec.no_servers` | – |
| `oas3-unused-component` | W | `spec.component_unused` | `name` |
| `path-keys-no-trailing-slash` | W | `spec.path_trailing_slash` | `path` |
| `info-description` | H | `spec.info_no_description` | – |
That is ~22 codes in `WARNING_CODES` (`engine/src/error.rs`) + `locales/{en,vi}/errors.ftl`. Severities are not configurable in M9A (NEEDS-CONFIRM). The artboard demo spec yields exactly: `operation-responses` (E, line 14), `summary-capital` (W, 8), `response-description` (W, 17) — provided the demo spec has `servers`, `operationId`s and an `info.description`, otherwise those warnings fire too. Fix the demo fixture text accordingly.

## 3. `$ref`: expose the existing resolver, add no second one

`Parser::{deref, target, cycle, external, external_refs}` (private, `crates/import/src/openapi.rs`) report against `location = "METHOD path"`, only for nodes the importer walks: a broken `$ref` in an unused component is never seen. Recommend refactoring in place, with no behaviour change for import:
- `pub enum RefIssue { Missing, Cycle, External }` and `pub fn resolve<'a>(root: &'a Value, reference: &str) -> Result<&'a Value, RefIssue>` holding the chain logic (`MAX_REF_CHAIN`). `deref`/`target` call it and keep emitting their `import.*` warnings.
- `pub fn refs(root: &Value) -> Vec<(String /*pointer of the $ref node*/, String /*ref*/, RefIssue)>`: walks every object with a string `$ref` (the `external_refs` walk, made pointer-aware). Lint maps it to `ref-*`.
- Also expose for SpecDoc/sync: `pub fn operations(root) -> Vec<OperationRef { method, path, pointer, op }>` (the `paths` × `METHODS` loop of `from_value`, path-item `$ref` deref'd) and `pub fn operation_key(method, path) -> String` (`"GET /users/{id}"`, `{}` names kept verbatim).
- Known nit: `target` does not percent-decode (`#/paths/~1a~1%7Bid%7D` misses) [INFERENCE: rare]. If fixed, fix it in `resolve` once.

## 4. Generate / sync

**4.1 Today.** `openapi::from_value(&Value) -> Imported { collections: [1], examples, warnings }`: folders by first tag (description from `tags`), `{{baseUrl}}` collection variable = `servers[0]` with defaults, requests with `name` = summary|operationId|`METHOD path`, `url` = `{{baseUrl}}` + `colon_params(path)`, `path_params` (enabled), query `params` / `headers` (enabled = `required`), body + `Content-Type` header, `auth` from `security`, `description`, `extra` **empty**. `Imported.examples` = spec response examples. No environments or secrets come from OpenAPI.
`Engine::import_preview_text(text)` → `import_preview(bytes, "")` (auto-detect + `parse_file`) → `pend` stores `Session.import = Some(Pending { id, sources })` and returns `ImportBatch`. `import_commit(id, parent, include, expected_vars_revision)` → `select` → secrets/leaks/`untrust` → `write_vars` (collections pushed) → `write_bodies` + an examples write (rolls back the created items on failure) → `ImportReport { created, … }`. Undo of an import = `delete_items(created)` → Trash + `undo::Entry::Items` → `restore_deleted`.

**4.2 Stamping without golden churn.** Keep `from_value` byte-identical. Add `pub fn generate(root) -> Generated { imported: Imported, origins: Vec<(Id /*request*/, String /*operation key*/)>, tags: Vec<(Id /*folder*/, String)> }`, then `from_value(root) = generate(root).map(|g| g.imported)`. The stamp + hashes are written by `sendrook-spec`. Goldens unchanged → no BLESS / re-red trap (KNOWLEDGE 2026-12-11 T4/T6).

**4.3 Three-way sync (pure, `sendrook_spec::sync`).** base = the stored hash per group (what the last sync wrote), ours = the current request field, theirs = freshly generated.
- Field groups (request): `name`; `url` = method + url + path_params keys; `params`; `headers`; `body`; `auth`; `description`. Collection: `name`, `description`, `base_url` (the `baseUrl` variable value). Never touched: scripts, assertions, settings, variables other than `baseUrl`, examples of existing requests, ids, order.
- Hash: **stable** across Rust versions (persisted!) → FNV-1a 64 over the canonical JSON of the group (serde_json, `preserve_order`; `KeyValue` → `[key, value, enabled]`, descriptions included in `params`/`headers`; ids excluded), as 16 hex chars, hand-rolled (~10 lines, no dep). `DefaultHasher` is NOT stable.
- Per group: hash(ours) = base → take theirs (`updated`); hash(theirs) = base → keep ours (nothing to do); both differ and ours ≠ theirs → `conflict` (default keep mine, per-group choice); no base (an imported request linked by matching) → ours = theirs → just stamp, else conflict.
- Matching: (1) `extra.openapi.operation`; (2) unstamped request whose method + normalised url (`{{baseUrl}}` prefix stripped, `:p` → `{p}`) equals the key (links a collection made by plain Import); (3) same operationId under a new path → `moved` (url group updated, user edits elsewhere kept).
- Operation gone → `orphaned` (offered for delete, **unchecked** by default). New operation → `added` into its tag folder (folder found by `extra.openapi.tag`, else by name, else created).
```rust
pub struct SyncPlan { id: Id, spec: String, spec_revision: String, collection: Option<Id> /*None = generate*/,
  added: Vec<SyncAdd{key, operation, folder: String}>, updated: Vec<SyncUpdate{key, request_id, name, groups: Vec<SyncGroup>}>,
  conflicts: Vec<SyncConflict{key, request_id, group: SyncGroup}>, moved: Vec<SyncMove{key, request_id, from, to}>,
  orphaned: Vec<SyncOrphan{key, request_id, name}>, unchanged: u32, warnings: Vec<Diagnostic> }
pub enum SyncGroup { Name, Url, Params, Headers, Body, Auth, Description, BaseUrl }
```
`key` = stable string (`add:GET /x`, `upd:<id>:url`, …), as `import_commit(include: Vec<String>)` does. Engine keeps `Session.spec_sync: Option<SyncPending { plan, generated }>`; commit = `spec_sync_commit(id, include, theirs: Vec<String> /*conflicts resolved to spec*/, expected_vars_revision)`. A spec revision changed since preview → `spec.sync_expired`. Generate = the same call with `collection: None` (everything `added`, new collection stamped with `spec`). Examples: only for newly added requests (generated examples go through the extracted `import_commit` examples step; extract `write_bodies` + rollback into a shared helper).

**4.4 Undo.** `undo::Entry` has only deletes (`Items`, `Example`, `Environment`). Recommend `Entry::Sync(SyncUndo { before: Vec<Request> /*replaced*/, after: Vec<Request>, created: Vec<Id>, collection_before: Option<CollectionFields> })` + `Engine::spec_sync_undo(undo) -> WorkspaceTree`: put `before` back for each request still equal to `after` (else `spec.sync_undo_stale {name}`, skipped), and send `created` to Trash. Orphans the user ticks go through the existing `delete_items` (own `Entry::Items`, `restore_deleted`). Report: `SyncReport { created, updated, deleted, undo: UndoId, delete_undo: Option<UndoId>, tree, warnings }`.

## 5. Docs preview data

Nothing reusable as-is: M2 `collection_docs` → `DocsPage { entries: Vec<DocsEntry{…method, url, examples}> }` is collection-based. `assertions/openapi.rs` `Spec { base, operations }` holds compiled response-schema indexes for assertions (useful to M9B routing via `segments`/`matches`/`is_param`/`server_path`, not to docs). Build `sendrook_spec::doc(text) -> SpecDoc` from the §3 `operations` + importer helpers `parameters` (path+op merge), `example` (`MAX_DEPTH` 8 / `MAX_EXAMPLE_NODES`) made `pub` through a `pub struct Resolver<'a>` wrapper over `Parser`:
```rust
SpecDoc { title, version, description, servers: Vec<{url, description}>, tags: Vec<DocTag{name, description, operations: Vec<DocOperation>}> /*untagged last*/ }
DocOperation { key, method, path, summary, description, operation_id, deprecated, line,
  params: Vec<DocParam{name, location, required, schema: String /*type label*/, description}>,
  body: Option<DocBody{media, example: String}>, responses: Vec<DocResponse{status, description, media, example: String}> }
```
`line` lets the docs jump back to the editor. Descriptions render through `lib/markdown.ts` (UI). Built from the saved or unsaved text (`spec_doc(text)`).

## 6. IPC / CLI

Commands (`app/src-tauri/src/commands/spec.rs`, thin wrappers, AR-61): `spec_list() -> Vec<SpecEntry{path, name, version, errors, warnings, revision, collections: Vec<Id>}>`, `spec_read(path) -> SpecText{path, text, revision}`, `spec_save(path, text, expected_revision: Option<String>) -> String`, `spec_create(name) -> SpecText` (skeleton text from the engine), `spec_rename(path, name)`, `spec_delete(path)` (Trash), `spec_lint(text) -> SpecLint`, `spec_doc(text) -> SpecDoc`, `spec_sync_preview(path, collection: Option<Id>) -> SyncPlan`, `spec_sync_commit(id, include, theirs, expected_vars_revision) -> SyncReport`, `spec_sync_undo(undo) -> WorkspaceTree`, `window_open_api_design(open)` (precedent `window_open_load_test` → `windows::open_load_test`). Event `spec://changed {path, revision}` (+ the existing `workspace://changed` after a commit). Error codes (`ERROR_CODES` + en/vi): `spec.not_found`, `spec.path_invalid`, `spec.exists`, `spec.changed_on_disk`, `spec.too_large`, `spec.not_utf8`, `spec.sync_expired`, `spec.sync_undo_stale`, `spec.not_openapi` (sync of a non-OAS file). Warning codes: §2.3 + `spec.sync_duplicate_link`. Must add to `bindings.ts` types (AR-60).
**CLI: not in M9A.** UC54 is editor/preview/sync (GUI); the only UC with a CLI verb is UC51 (`sendrook mock`, M9B). `sendrook lint` would be cheap (pure `lint`) but adds flags, exit codes and acceptance tests that no UC asks for → record as later. Recommend keeping it out of M9A.

## 7. Placement, AC, tasks

**New pure crate `sendrook-spec`** (precedent `sendrook-soap`, M8B: no `tests/` dir; tests live in `engine/tests/acceptance_m5a/m8b/`): deps `sendrook-model`, `sendrook-import`, `boon`, `granit-parser`, `serde_json`. Modules `lint`, `map` (pointer→line), `doc`, `sync`, `link` (extra accessors), `schemas/`. Needed edits: `layering.rs` `allowed` (`sendrook-spec: {model, import}`, engine += spec) + `FORBIDDEN_IN_PURE` `("sendrook-spec","tokio")`; `app/src-tauri/tests/acceptance_m2/contract.rs` `LATER_RUST_DEPS` += `granit-parser`, `sendrook-spec`; `[workspace.dependencies]` only. Gate: `Cargo.lock` adds exactly `+name = "sendrook-spec"`. M9B reuses the crate (route table).

**AC estimate: 25** (cap 40): storage/IPC + conflict + watcher event 4 · lint engine (schema + reducer + map + 20 rules + refs) 6 · Problems/gutter/editor UI 3 · docs preview 2 · generate + sync preview/commit/three-way/orphans/moved/undo 6 · window/sidebar shell (room for "Mock servers") 1 · i18n 1 · fidelity/responsive 1 · gate 1.

**Tasks** (← = depends on):
- T1 contract freeze: crate skeleton + types (§2.2, §4.3, §5, §6), codes, `bindings.ts`, layering/contract lists — owns `crates/spec/src/lib.rs`, `crates/model` (if shared DTOs live there), `error.rs`, `layering.rs`, `contract.rs`, `Cargo.toml`s.
- T2 ← T1 `crates/workspace/src/specs.rs` (+ `slug` exposure, `write_if_changed`/trash exposure). ‖ T3 ← T1 importer refactor `crates/import/src/openapi.rs` (`resolve`/`refs`/`operations`/`generate`/`Resolver`; import goldens must stay green). ‖ T4 ← T1 `crates/spec/src/{map,lint}.rs` + `schemas/` (needs T3 for refs; split lint-schema vs own-rules if parallelising).
- T5 ← T3 `crates/spec/src/doc.rs` ‖ T6 ← T3 `crates/spec/src/{sync,link}.rs` (pure planner + hash, property tests: edit → sync → edit kept).
- T7 ← T2,T4 engine `engine/src/spec.rs` (list/read/save/lint/doc, `spec_seen`) + `watch.rs` split → `spec://changed`.
- T8 ← T6,T7 engine sync commit/undo (`undo.rs` `Entry::Sync`, shared examples helper out of `import.rs`, `ops.rs` duplicate strips `extra.openapi`).
- T9 ← T7 Tauri `commands/spec.rs`, `windows.rs` (`window_open_api_design`).
- UI tasks ← T9 (see scout-ui.md); `@codemirror/lang-yaml` install is network-bound → not red-first on lockfiles (KNOWLEDGE T3 Lucide).
- Acceptance tests under `crates/engine/tests/acceptance_m5a/m9a/` (+ `crates/import/tests/acceptance_m5a/m9a/` for T3). New test **binaries** are forbidden by the gate pattern.

## 8. Risks

1. **boon noise / wrong severity**: without the §2.1 reducer and own-rule precedence the demo shows 4+ errors. Pin the demo fixture as a golden of `lint`.
2. **Persisted hash stability**: using `DefaultHasher`/`fingerprint` for `sync` would silently turn every field into a "user edit" after a toolchain bump. FNV-1a + canonical JSON, with a golden pinning one hash value.
3. **Spec save storms the watcher**: without the §1.3 split, each keystroke-save reloads the whole workspace (5k-request budget < 500 ms, AR §13).
4. **Duplicate links** via Duplicate / old apps → double updates; first-wins + warning + strip on duplicate.
5. **Lint latency in debug tests** (~100 ms release per 1 MB; debug slower): keep perf assertions on release or scaled-down inputs.
6. Undo of updates is new machinery (`Entry::Sync`); the staleness check prevents clobbering later edits.

## Bổ sung bản đồ

- `modules/workspace.md`: no word on raw (non-model) files. Add `specs/` (once built), that `save_with` never touches unknown dirs, and that `write_atomic` is the public AR-23 primitive (`write_if_changed`/`fingerprint`/`drop_files` are private).
- `modules/engine.md` watcher section: state that `watch::start` ignores batch **paths** (any batch → full `open`), so non-model files under the root cost a full reload and raise no event.
- `modules/import.md`: `Parser::deref` reports only refs on the walked paths (unused components are never checked) and `location` is `METHOD path`, not a pointer. `from_value` leaves `Request.extra` empty. Only `swagger2/petstore.expected.yaml` goldens `from_value` output.
- Missing everywhere: the YAML position story (`granit-parser` events → pointer map; `ImportError::{Yaml,Json}{line,column}` already carries syntax positions); boon's default `FileLoader` (pure crates must `use_loader`); persisted hashes must not use `DefaultHasher`.
- Dependency bookkeeping: a new `[workspace.dependencies]` key must also go into `LATER_RUST_DEPS` (`app/src-tauri/tests/acceptance_m2/contract.rs`) and `layering.rs` `allowed`/`FORBIDDEN_IN_PURE`. Not in the knowledge map today.
- `undo::Entry` covers deletes only (Items / Example / Environment). There is no undo for an in-place bulk update.
