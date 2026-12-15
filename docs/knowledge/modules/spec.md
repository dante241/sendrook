# sendrook-spec

Pure OpenAPI spec design: spec text in, lint / docs preview / sync plan out. No IO, no async, no tokio: the engine reads and writes the files under `specs/` ([workspace.md](workspace.md#spec-files-specs)), runs this crate on its blocking pool and applies the sync ([engine.md](engine.md#spec-design-api-design-window)). Depends on `sendrook-model`, `sendrook-import` (its `openapi` decoder, `$ref` resolver and generator), `boon` (JSON Schema), `granit-parser` (YAML events with spans), `serde`, `serde_json`, `thiserror`. Feature `fixture` adds `fixture` (`USERS_SPEC`, `PETS_V1`/`PETS_V2`/`PETS_V3`, `PETS_SWAGGER2`, `big_spec(paths)`, mock specs `MOCK_USERS` / `MOCK_USERS_V2` / `MOCK_USERS_BROKEN`); the engine's `fixture` feature turns it on. Rules: AR-02 (pure crates), AR-04 (the UI never parses or lints a spec), AR-70 (`thiserror` errors) in `agents/planning/sendrook/ARCHITECTURE.md`. Flow: [../flows/api-design.md](../flows/api-design.md).

A spec is the user's raw text: nothing here serializes it back. Every result is computed from the text alone.

## Parse
- `parse(text) -> Result<(Value, schema::Dialect), SpecError>` (`parse.rs`): decodes YAML or JSON through `sendrook_import::openapi::decode`; a decode error → `SpecError::Syntax { line, column }` (1-based; a missing position becomes `1`); not an object, or no `openapi` key → `NotOpenapi`; any `swagger` key, or an `openapi` value not starting `3.0.` / `3.1.` → `VersionUnsupported { version }` (so OpenAPI 3.2 and Swagger 2.0 are refused). `Dialect::V30` / `V31` picks the schema.
- `SpecError::code()` / `args()`: `spec.syntax {line, column}`, `spec.not_openapi`, `spec.version_unsupported {version}`, `spec.sync_unknown_item {key}`, `spec.nothing_selected`. The engine wraps them as `EngineError::Spec` with the same code.

## Positions (`map.rs`)
- `LineMap::new(text)` walks the `granit-parser` events once and records, per JSON pointer, the `Position { line, column, end_line, end_column }` (1-based, column in chars) of the **key token** of a map member, the node start of a sequence element, and the root. A syntax error ends the map where it occurs (positions before it still resolve).
- `LineMap::position(pointer)`: the recorded position, else the nearest existing ancestor's. Anchors and aliases are followed (`aliases`: an alias pointer → its anchored node), and members merged with `<<` resolve to the anchored map they come from (`merges`).
- Built only when a lint has findings: a clean spec never pays for it.

## Schema check (`schema.rs`)
- `schema::validate(root, dialect) -> Vec<SchemaIssue { pointer, code, args }>` against the official OAS schemas, embedded with `include_str!` (`RESOURCES`: `schemas/oas-3.0.json`; for 3.1 `schemas/schema-base.json` plus the `schema.json`, `dialect.json`, `meta.json` it refers to; origin and dates in `schemas/SOURCE.txt`). The compiler's loader is `NoLoader`, which refuses every URL: no file or network is ever read. Compiled once (`compiled`, a `OnceLock`).
- Reducer (`reduce`): drop noise leaves (`is_noise`: "some branch failed", "not a `$ref`"), keep only the deepest leaves, one issue per pointer; several leaves at one pointer pick the first code in `CODES` order (`spec.schema_required`, `_unknown_field`, `_type`, `_enum`, `_empty`, `_pattern`, `_format`, `_invalid`), and their `property` lists merge alphabetically.

## Lint (`lint.rs`, `lint/rules.rs`)
`lint(text) -> SpecLint { version, paths, operations, errors, warnings, hints, problems }`. Text `parse` refuses → exactly one error problem (`unusable`: `parse` rule at the parser position, or `version` rule at the `openapi` / `swagger` key, `SpecLint.version` still set). Otherwise every function of `RULES` runs in order over the root and `sendrook_import::openapi::operations`, then the schema issues are added under rule `oas3-schema` (error) — except those at or under a key a rule already reported (`at_or_under`), so one mistake is not reported twice. Problems sort by (`line`, `column`, `rule`). `SpecProblem` carries `rule`, `code`, `severity`, `path` (unescaped pointer segments, e.g. `["paths", "/users/{id}", "delete"]`), the key's position, `args`, and `message` (English fallback from `message`, for logs; the UI renders `code` + `args` through `errors.ftl`).

| `rule` | Level | `code` | Shown at |
|---|---|---|---|
| `ref-unresolved` / `ref-cycle` | E | `spec.ref_missing` / `spec.ref_cycle` | the `$ref` key |
| `ref-external` | W | `spec.ref_external` (not followed) | the `$ref` key |
| `operation-responses` | E | `spec.operation_no_responses` | the `responses` key |
| `response-description` | W | `spec.response_no_description` | the response |
| `summary-capital` | W | `spec.summary_lowercase` | the `summary` key |
| `operation-operationId-unique` | E | `spec.operation_id_duplicate {id, first}` | the later `operationId` |
| `path-params` | E | `spec.path_param_undeclared` / `_unused` / `_not_required` | the operation / the parameter |
| `path-declarations-must-exist` | E | `spec.path_param_empty` | the path key |
| `path-not-ambiguous` | E | `spec.path_ambiguous {path, other}` | the later path key |
| `operation-success-response` | W | `spec.operation_no_success` | the `responses` key |
| `operation-operationId` | W | `spec.operation_id_missing` | the method key |
| `operation-tag-defined` | W | `spec.tag_undefined` | the tag |
| `oas3-api-servers` | W | `spec.no_servers` | the `openapi` key |
| `oas3-unused-component` | W | `spec.component_unused` | the component key |
| `path-keys-no-trailing-slash` | W | `spec.path_trailing_slash` | the path key |
| `info-description` | H | `spec.info_no_description` | the `info` key |
| `oas3-schema` | E | `spec.schema_*` | the reduced pointer |

Rule names follow Spectral's `oas` ruleset; two levels differ on purpose (`path-declarations-must-exist` is an error, `info-description` a hint). Levels are fixed (not configurable). Hints are not counted in the sidebar.

## Docs preview (`doc.rs`)
`doc(text) -> Result<SpecDoc, SpecError>` (same refusals as `parse`): title, version, description, `servers`, then `DocTag`s — operations grouped by their first tag in the order of the spec's `tags`, then unknown tags in encounter order, then untagged ones (`name ""`). Each `DocOperation` has `key` (`GET /pets/{id}`), method, path, summary, description, `operation_id`, `deprecated`, `line` (its method key, for "Show in Editor"), `params` (`DocParam` with a type label: a `$ref`'s component name, `array<item>`), the first request body media type with an example (`DocBody`, pretty JSON, generated from the schema when there is none) and `responses`. `$ref`s go through `sendrook_import::openapi::Resolver` (broken ones are left out silently; lint reports them).

## Hash + links (`hash.rs`, `link.rs`)
- `hash::fnv1a64(bytes)` (64-bit FNV-1a) and `hash::group_hash(value)` (16 lowercase hex over the compact `serde_json` text). The spec hash of a link is `{:016x}` of `fnv1a64` of the file bytes.
- Links live in `extra["openapi"]`, never in typed fields (`format_version` stays 10). `CollectionLink { spec, spec_hash, sync }` on the collection (`sync` = base hashes of `name`, `description`, `base_url`), `folder_tag` / `set_folder_tag` (`{tag}`) on a folder made from a tag, `RequestLink { operation, operation_id, sync }` on a request (`operation` = `METHOD /path` key, `operation_id` = the spec's `operationId` when it has one, `sync` = base hash per `SyncGroup`). Read with `collection_link` / `request_link`, written with `set_collection_link` / `set_request_link`; `strip` removes the key (the engine strips it from duplicated nodes). Unknown groups in `sync` are skipped when read.
- `SpecLink.stale` (sidebar badge, toolbar mark) = the collection's `spec_hash` differs from the file's hash now; listing never computes a plan.

## Generate + sync (`sync.rs`)
- `sendrook_import::openapi::generate(root) -> Generated { imported, origins, tags }` builds the collection exactly as an import would (`from_value` is `generate(..).imported`) plus the operation key of each request and the tag of each folder.
- `sync::plan(root, &SpecSource { path, hash }, collection: Option<&Collection>) -> Planned`: with no collection, every operation is an `add:<METHOD path>` (a new collection named `info.title`). Against a collection, `match_requests` pairs requests with operations, each operation once: (1) by `RequestLink.operation`; a second request linked to the same operation → warning `spec.sync_duplicate_link {operation}`; (2) a linked request whose operation is gone, by its `operation_id` → **moved** (`mov:<request id>`, from → to); (3) unlinked requests by method + URL (`{{baseUrl}}` dropped, `:name` read as `{name}`). A linked request whose operation is gone and has no matching `operationId` → **orphan** (`del:<request id>`). Operations nobody claimed → `add:` with the folder they would land in.
- Three-way by group (`three_way`): for each `SyncGroup` (request: `name`, `url`, `params`, `headers`, `body`, `auth`, `description`; collection: `name`, `description`, `base_url`), compare the canonical JSON hash (`request_group` / `collection_group`) of ours, theirs (the generated request) and the base in the link. Spec changed and ours still equals the base → update (`upd:<request id>` / `upd:collection`, groups listed); spec changed and ours changed too, or no base (never linked) → conflict `con:<request id>:<group>` / `con:collection:<group>` with ≤ 200-char previews; ours already equal → nothing. A moved request has no `url` group in `upd:` (its `mov:` key carries the URL). Scripts, assertion rows, examples and the user's variables are never touched (`base_url` replaces only the `baseUrl` collection variable). `Planned.relink` is set when the collection is not yet linked to this spec path + hash or a matched request has no link, so a plan with nothing to apply can still be committed to (re)link.
- `sync::apply(collection, &planned, include, theirs) -> Applied { collection, created, updated, delete, examples }`: unknown key → `SpecError::UnknownItem`; nothing selected and no relink → `NothingSelected`. Applies included `add:` / `upd:` / `mov:`, the `theirs` conflicts (others keep the user's value), collects included `del:` ids for the engine to delete. Every matched request and the collection get the link with the spec's hash of **every** group as the new base, kept conflicts included, so a conflict is not reported again until the spec changes that group. New folders follow tags (an existing folder linked to the tag, else one named after it, renamed folders stay linked).

## Mock routing (`mock.rs`, `mock/`)
The pure half of the mock server: `MockTable::build(spec, examples)` → `MockTable::route(&MockRequest) -> RouteMatch` (saved examples before spec operations, `servers[0]` base path optional) → `MockTable::respond(req, knobs, draw) -> MockReply` (`Prefer` through `prefer::parse_prefer`, response and media choice and body in `respond.rs`, problem codes `NO_ROUTE`, `METHOD_NOT_ALLOWED`, `NO_RESPONSE`, `INJECTED_ERROR`). The random draw comes from the engine; this crate has no rng, no socket, no clock. `mock::route` (`server_path`, `segments`, `matches`, `literal_count`, `request_template`, `MEDIA_FALLBACKS`) is the one path matcher, shared with the engine's response assertions. Details, traps and verify: [mock.md](mock.md).

## Want to change X → touch
| Want | Change |
|---|---|
| Mock routing or replies | [mock.md](mock.md#want-to-change-x--touch) |
| New lint rule | function in `lint/rules.rs` + entry in `RULES` (order = report order) → `message` template in `lint.rs` → code in engine `WARNING_CODES` / `ERROR_CODES` + `locales/{en,vi}/errors.ftl` → test in `lint/rules_tests.rs` |
| Update the OAS schemas | replace the file under `crates/spec/schemas/`, update `SOURCE.txt` and the `$id` URLs in `RESOURCES` (`V30_URL`, `V31_URL`) |
| New sync field group | `SyncGroup` variant (model, specta) → `REQUEST_GROUPS` / `COLLECTION_GROUPS`, `request_group` / `collection_group`, the replace functions in `sync.rs` → sheet label in `apidesign-sync.ftl` |
| More docs in the preview | `SpecDoc` / `Doc*` (model) → `doc.rs` → `SpecDocs.svelte` + `apidesign-docs.ftl` |

## Traps
- `LineMap` positions point at the **key**, not the value; a pointer that does not exist (missing required field) resolves to its nearest ancestor's key, which is what the gutter should mark.
- The 3.1 schema is the `schema-base` variant (validates Schema Objects too) and needs its three companions registered under their exact `$id`s; with `NoLoader` a missing one fails compilation, it never downloads.
- Schema issues under a rule's location are dropped on purpose; adding a rule that reports at a parent key can hide schema errors below it.
- Hashes are over `serde_json` compact text with `preserve_order`: changing how a group is turned into JSON changes every stored base and shows every linked request as changed.
- `operation_id` in a request link is what lets a path rename be a move instead of orphan + add; a link without it (operation had no `operationId`, or the user removed the key) gives orphan + add.
- `sendrook-spec` depends on `sendrook-import`, so import tests cannot use `sendrook_spec::fixture`; they keep their own copy of the fixture text.
- Body values for the mock come only from `sendrook_import::openapi::Resolver` (`example`, `examples`, `generate`): there is no second `$ref` resolver or example generator here.

## Verify
`cargo test -p sendrook-spec --all-features --lib` (lib tests: `parse`, `map`, `schema`, `lint` + `rules_tests`, `doc`, `hash`, `link`, `sync` + `update_tests`, `perf` count check; `perf` needs the `fixture` feature); budget `cargo test -p sendrook-spec --release --all-features --lib perf::` (lint of `big_spec(1600)` ≈ 1 MB, 1 600 paths × 2 operations, under 500 ms; timing skipped in debug). Acceptance `cargo test -p sendrook-engine --features acceptance --test acceptance_m5a m9a::`. Mock: `cargo test -p sendrook-spec --all-features --lib mock::` ([mock.md](mock.md#verify)).
