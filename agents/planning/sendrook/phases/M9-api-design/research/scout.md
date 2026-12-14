# M9-api-design — scout (early research, 2026-12-14)

Scope: ROADMAP M9 "Editor + lint OpenAPI, sinh/đồng bộ collection, mock server local" · needs M4, M4C, M2 · UC51, UC54.
Method: planning docs, `docs/knowledge/modules/{import,engine}.md`, `agents/KNOWLEDGE.md`, codegraph on the symbols below, artboard `ApiDesign.png` (+ its `.dc.html` source), one spike under `/tmp/m9-scout/ptr` (YAML pointer → line map). Nothing in the repo was edited.

## 1. UCs verbatim, size, split

- **UC51** — "**Mock server local**: dựng server giả từ example (UC35) hoặc OpenAPI; khớp method + path + query/header; độ trễ/lỗi giả lập; bind `127.0.0.1` mặc định; bật/tắt từ app và `sendrook mock`" (M9)
- **UC54** — "**Thiết kế OpenAPI**: editor OpenAPI 3.x có lint (quy tắc kiểu Spectral), xem trước tài liệu, sinh collection từ spec và đồng bộ khi spec đổi" (M9)
- Related: UC35 (example "dùng làm … nguồn cho mock server"), AR-132 (local servers bind `127.0.0.1` by default; opening to the network needs an explicit Settings toggle + a warning), AR-04 (no parsing in the UI), AR-02 (pure crates), AR-12 (unknown fields kept), AR-24/AR-110 (format bumps only for incompatible changes), AR-60/61/62 (IPC), AR-120–123 (i18n codes), AR-101 (tests use local servers), AR-112 (deny licences).

What each one needs:
- UC54: (a) spec files in the workspace (create / open / list: the artboard's "Specs" sidebar); (b) a YAML/JSON CodeMirror editor with atomic save + external-change handling (AR-23/25); (c) a lint engine that reports rule, severity, JSON path and line (artboard: "paths./users/{id}.delete · line 14") in a Problems panel filtered All/Errors, with gutter markers; (d) a docs preview (`Editor | Docs Preview` segmented control); (e) generate a collection from the spec; (f) sync when the spec changes (preview → apply, keeping user edits).
- UC51: (a) a route table built from the spec (examples + schema-generated bodies) **and/or** a collection's saved examples (artboard: "from spec + 6 saved examples"); (b) matching on method + path template + query/header; (c) latency (ms) + error-rate (%) injection; (d) loopback bind + an AR-132 opt-in; (e) start/stop from the app (toggle, "Mock servers" sidebar list with port/stopped), a traffic log ("Mock traffic · last 5": method, path, status, source = example "…" / injected error / generated from schema); (f) CLI `sendrook mock`.

AC estimate (house style: ~1 AC per user-visible behaviour + gates):
| Block | AC |
|---|---|
| UC54 spec files + sidebar + editor + save/watch | 6 |
| UC54 lint (rule set, line mapping, Problems panel, gutter, `$ref` checks) | 7 |
| UC54 docs preview | 3 |
| UC54 generate + sync (preview, apply, keep edits, orphans, link) | 7 |
| UC54 i18n/fidelity/a11y/gate | 3 |
| UC51 route table (spec + examples), matching rules, `Prefer` selection | 7 |
| UC51 schema-generated bodies, latency/error injection | 3 |
| UC51 lifecycle (engine handle, IPC, port conflict, multiple servers, AR-132 setting) | 5 |
| UC51 traffic log + GUI toggle/sidebar | 3 |
| UC51 CLI `sendrook mock` (flags, exit codes, JSON log) | 4 |
| UC51 fidelity/gate | 2 |
| **Total** | **≈ 50 (range 45–56)** |

**Recommendation: split** (≈50 > ~40 cap; same pattern as M5/M6/M7/M8):
1. **M9A-spec-design** (UC54): spec file layout + `ApiDesign` window/route, editor, lint, docs preview, generate/sync collection. ≈ 26 AC. Needs M4, M4C.
2. **M9B-mock-server** (UC51): engine mock server (spec + examples), matching, injection, traffic events, IPC, CLI `sendrook mock`, mock toggle/traffic panel/"Mock servers" sidebar inside the M9A window. ≈ 24 AC. Needs M9A (spec files, window), M2 (examples).
Order M9A → M9B: the mock reads spec files, and its GUI lives in the window M9A builds. The ROADMAP demo ("viết spec → mock chạy → collection gọi được mock") is met at the end of M9B; M9A's demo: "write a spec → lint shows 1 error/2 warnings → Sync Collection creates/updates requests". (Alternative: mock first from examples only is possible, but its GUI would have no home and the spec half would be redone.)

## 2. OpenAPI editor + lint

**CodeMirror today** (`app/ui/package.json`): `codemirror`, `@codemirror/{lang-json, lang-xml, lang-html, lang-javascript, lint, autocomplete, search, …}`, `marked`. **No `@codemirror/lang-yaml`** → one new UI dependency (`@codemirror/lang-yaml` + `@lezer/yaml`, MIT, pin exactly with `-E`; needs network, see KNOWLEDGE failure on Lucide T3: plan the install in a task that is not red-first on lockfiles). `@codemirror/lint` is already wired (`lib/cm/index.ts` `linter, lintGutter`; `lib/cm/graphql.ts` `forceLinting`): diagnostics from the engine can feed `linter()`. Same pattern as `cm/graphql.ts`.

**Where lint runs:** engine side (AR-04). The UI sends the text, gets `Vec<SpecProblem { code, severity, path, line, column, message, args }>` (codes `spec.*` in `WARNING_CODES` + both `errors.ftl`, AR-120/123).

**Lint engine options:**
- (A) **Own rules in Rust** over the parsed `serde_json::Value`, a curated Spectral-`oas`-like set (~12–15 rules): `oas3-schema`-style structure errors, operation must have ≥1 response / a 2xx, response `description` required, unresolved/cyclic `$ref`, path params declared ↔ used, duplicate `operationId`, `operationId` valid, `info.contact/description` (hint), summary capitalisation (artboard rule), tags defined, servers present, no `{}`-empty `paths`, unused components (hint). Pure, testable with goldens, i18n-able messages.
- (B) Spectral itself: Node only → rejected (no JS runtime besides QuickJS; size NFR).
- (C) **Structure via the official OAS JSON Schemas + `boon`** (already an engine dep; 3.0 schema = draft-04, 3.1 = 2020-12, both supported by boon; OAI schemas are Apache-2.0). Gives full structural validation without hand-writing it; messages are boon's English text → wrap as one code `spec.schema` with `{pointer, detail}`.
- **Recommend A + C**: C for "is it valid OpenAPI", A for style/semantic rules, each rule with a stable id and severity. Configurable rule severities: NEEDS-CONFIRM (artboard shows none) — default fixed set in M9A.

**Line numbers (the hard part):** `openapi::decode` → `value::decode` → `sendrook_model::from_yaml` (serde-saphyr) gives a `Value` with **no positions**. Spike `/tmp/m9-scout/ptr`: `granit-parser` 2.1.0 (already in `Cargo.lock` as serde-saphyr's parser, MIT OR Apache-2.0, `Parser::new_from_str` yields `(Event, Span)` with `Marker::line()/col()`) builds a JSON-pointer → line map in ~50 lines; output on the artboard spec matched the artboard (`/paths/~1users~1{id}/delete/responses` → line 14, `…/get/summary` → 8, `/components/responses/UserList` → 17). Notes: record the **key** scalar's line, not the mapping start; escape `~`/`/` per RFC 6901; JSON text parses through the same YAML parser. Zero new crates (add `granit-parser` to `[workspace.dependencies]` only).

**`$ref` reuse:** `sendrook_import::openapi::Parser::{deref, target, cycle, external, external_refs}` (local refs, `MAX_REF_CHAIN`, `import.ref_cycle`, `import.external_ref` "not followed"). M4 D-decision: `$ref` resolution in-house, 3.0/3.1, local only. For lint, expose the resolver (or a `pub fn` walking every `$ref`) so "unresolved ref" / "cycle" rules reuse it instead of a second resolver. External refs: engine already has a root-confined loader for schema assertions (`assertions/schema.rs` `RootLoader`: `file:` URLs under the workspace root only, never the network). M9A option: keep single-file specs (lint warns on external refs, like import) — **recommend**; multi-file specs = NEEDS-CONFIRM / later.

**File layout:** `open` (`crates/workspace/src/lib.rs`) only reads `sendrook.yaml`, `collections/` and `environments/`; the watcher (`watch::ignored`) only skips `.sendrook/` and `.tmp*`. Proposal: `specs/<slug>.openapi.yaml` (or `.json`), user-owned raw text (never re-serialised: comments/order kept), listed by the engine (`Engine::spec_list`), written atomically (AR-23), conflicts on external change like AR-25. Link spec ↔ collection: typed `Collection.spec: Option<String>` (relative path) — or `extra` key; per generated request `Request.openapi: Option<OpenapiOrigin { operation: "GET /users/{id}", synced: <hash of last generated fields> }>`. Mock definitions (sidebar "Mock servers", M9B): `mocks/<slug>.mock.yaml { id, name, source: spec path | collection id, port, latency_ms, error_rate }`; running state + chosen port overrides per machine in `.sendrook/local.yaml`.
**`format_version`:** M8B takes 10. Old apps never read `specs/`/`mocks/` and keep unknown request/collection keys (AR-12) → the change is backward compatible → **no bump needed** (D-candidate; if the planner prefers a typed marker, it is `SPEC_FORMAT_VERSION = 11` via a `uses_specs(ws)` branch in `save_with`, next to `uses_graphql_ws`). An old app editing a synced request leaves the `synced` hash stale, which the sync treats as a user edit (safe direction).

**Docs preview:** engine returns a typed `SpecDoc` (info, servers, tags → operations with params/body/responses/schemas flattened) — the UI only renders it, descriptions through the existing `lib/markdown.ts` (`marked`, sanitised for M2 docs). Layout: no artboard for the preview state (only the tab exists) → reuse the M2 `Docs.png` look; NEEDS-CONFIRM.

## 3. Generate / sync collection

- **Generate** = `sendrook_import::openapi::from_value` → `Imported` (one collection, folders by tag, `{{baseUrl}}` + `:param` URLs, examples) → write through the existing import machinery (`Engine::import_preview_text`/`import_commit`, secrets/env handling, undo = `delete_items(created)`). Missing today: the importer leaves `Request.extra` empty — no operation key — so it must stamp `openapi.operation` (`METHOD template`) on each request (pure, in the import crate; the import golden fixtures will change: plan a re-bless + re-red, KNOWLEDGE T4/T6 lesson).
- **Sync** (spec → collection only; collection → spec stays M4C `export::openapi`):
  - Key = `METHOD path-template` (normalised `{p}`); fallback match on `operationId` for renamed paths (reported as "moved").
  - `spec_sync_preview(spec, collection) -> SyncPlan { id, added, updated: [{request_id, fields: [url|params|headers|body|auth|name]}], conflicts, orphaned, warnings }`, kept as a session `Pending` (same pattern as `import.rs` `Pending`); `spec_sync_commit(id, include, expected_revision)`.
  - **Three-way per field group**: `synced` hash = hash of what the last sync generated. Field equal to last generated → update to new spec value; user changed it → keep user value, list as conflict (default keep). Never touch scripts, assertions, examples saved by the user, descriptions written by hand, variables values.
  - Operation removed from the spec → request **orphaned**, offered for delete unchecked (Trash + undo exist). New operation → added in its tag folder.
  - Trigger: "Sync Collection…" button (artboard) + a "spec changed" badge when the watcher sees the spec change; never automatic writes. Sync sheet has **no artboard** → NEEDS-CONFIRM (reuse Import sheet look, `ImportDark.png`).

## 4. Mock server local

- **Deps already present:** `hyper` 1.12 (workspace features `client, http2`; `server, http1, http2` enabled in `sendrook-engine` and `sendrook-http` **dev**-deps), `hyper-util` 0.1.21 (`server`, `server-auto` in http dev-deps), `tokio` 1.54, `http-body-util`, `tower` (no default features), `regex`, `fastrand`, `boon`. No axum in the tree. → Promoting `hyper`/`hyper-util` server features to a normal dependency adds **no new crate to `Cargo.lock`** and no licence change (`deny.toml` allow-list covers MIT/Apache; only exception `borrow-or-share` via boon). Binary NFR < 20 MB: server feature is small [INFERENCE].
- **Placement:** pure route table + responder (spec → routes, example selection, schema generation, latency/error decision with injected RNG) in a pure module (AR-02; candidate new crate `sendrook-mock` depending on `sendrook-model` + `sendrook-import`, or `sendrook_import::mock`); the socket loop in the engine on the engine-owned runtime (AR-50), like sessions/monitors. Layering test `crates/engine/tests/layering.rs` `allowed` must list any new crate.
- **Routing:** reuse the algorithm of `assertions/openapi.rs` `Spec::select` (operation by method + path template after `servers[0].url` base, most-literal-segments wins, status exact → `NXX` → `default`, media type fallback `MEDIA_FALLBACKS`) — extract `segments`/`matches`/`is_param` to a shared place rather than copy. Collection examples route by the parent request's method + URL path with `{{baseUrl}}`-style prefix stripped and `:p` / whole `{{p}}` segments as params (same normalisation as `export::openapi`).
- **Choosing a response:** among candidates for a route: (1) explicit selector headers — Prism-style `Prefer: code=201, example=page 1` and Postman-style `x-mock-response-name`/`x-mock-response-code`; (2) query/header match: candidate whose parent request's literal enabled query params/headers (skip `{{var}}` values) are all present in the call, most matches wins (`ExampleResponse` stores no original request, so matching must use the parent request — NEEDS-CONFIRM if a per-example match block is wanted); (3) spec `example`/`examples` of the lowest 2xx; (4) **schema-generated** body via `openapi::Parser::generate` (`MAX_DEPTH` 8, `MAX_EXAMPLE_NODES` 10 000; currently a private method → expose `pub fn example_for(schema)`); else 404 `sendrook.mock.no_route` JSON. Optional request validation against the spec (boon, already compiled per response in `Spec::compile`) → 422 — NEEDS-CONFIRM (not in UC text).
- **Injection:** latency ms (fixed; jitter = later) and error rate % (seeded `fastrand`, returns 500 with a JSON problem body; traffic row "injected error"), set per mock and overridable per call via `Prefer`.
- **Lifecycle:** `Engine::mock_start(MockDef) -> MockInfo { id, addr }` (bind `127.0.0.1:port`; port 0 = pick; port in use → `mock.port_in_use {port}`), `mock_stop(id)`, `mock_list`, events `mock://traffic` (method, path, status, source, ms) over `tokio::mpsc` → Tauri event (AR-52; ring of last N like the session log), `mock://changed`. Hot reload: spec/example file change → rebuild route table atomically (`ArcSwap`-free: `RwLock<Arc<Routes>>`). Stop all on workspace close/app quit. Non-loopback bind only with Settings toggle + warning (AR-132); CLI `--host` other than loopback prints the warning. Tauri commands `mock_start/stop/list/save` (`<domain>_<verb>`, AR-61).
- **CLI** `sendrook mock <spec.yaml | collection-dir | *.mock.yaml> [--port 4010] [--host 127.0.0.1] [--latency 120] [--error-rate 5] [--seed N] [--format json]`: foreground, one access-log line per call (`--format json` → `sendrook.mock/1` lines), Ctrl-C → exit 130, setup error → exit 2 (matches `run`/`load` exit conventions). New `Commands::Mock` next to `Load` in `crates/cli/src/main.rs`.
- **Tests:** AR-101 local only — the mock itself is a hyper server, tested by sending through `sendrook_http::send` (proves the demo end to end: collection request → mock).

## 5. Risks + NEEDS-CONFIRM candidates

Risks:
1. **Line mapping** (lint/problems need lines; parsed `Value` has none) — mitigated by the granit-parser spike; YAML anchors/aliases and flow style need tests.
2. **Sync data loss** — the three-way hash is the only thing that protects user edits; needs property tests (edit → sync → edit kept) and an undo entry per sync.
3. **Importer change ripples**: stamping `openapi.operation` changes M4/M4C goldens (re-bless + re-red trap from KNOWLEDGE).
4. **Server-in-engine**: first listening socket in the product; port conflicts, firewall prompt on macOS for non-loopback, clean shutdown on window/workspace close (precedent: session slots, monitors scheduler).
5. **Scope creep toward Spectral parity** (custom rulesets, `.spectral.yaml`) and Prism parity (validation, callbacks, dynamic faker data) — cap explicitly.
6. **New UI dep** `@codemirror/lang-yaml` needs network at install time.
7. Three windows/routes exist as precedents (`window_open_runner`, `window_open_load_test`); ApiDesign is a new window or a main-window route — artboard draws it as its own window with its own sidebar (Specs / Mock servers).

NEEDS-CONFIRM candidates:
- Artboard `ApiDesign.png` (light only; dark = `VARIANTS` entry `'ApiDesignDark': ('ApiDesign', 'dark=true')` in `tools/fidelity/render-refs.sh`, like `LoadTestDark`) shows the editor + Problems + mock bar + traffic only. **No artboard** for: Docs Preview state, Sync Collection sheet, new-spec flow, mock-server create/edit, empty states, AR-132 network-bind toggle in Settings.
- Rule set + severities (fixed vs configurable), multi-file `$ref`, request validation in the mock, per-example match rules, collection-only mocks without a spec (UC51 says "từ example **hoặc** OpenAPI" → both should be supported; artboard mixes them).
- Where ApiDesign is opened from (menu item, sidebar switcher, command palette) — UI-HANDOFF lists `routes/ApiDesign.svelte` under "Nền tảng".
- `format_version` stays 10 vs bump to 11.

## Bổ sung bản đồ

- `sendrook_import::openapi::{parse, decode, from_value}` (`crates/import/src/openapi.rs`): `Parser::{deref, target, external, external_refs, cycle}` = in-house `$ref` (local only, `MAX_REF_CHAIN`); `Parser::generate`/`example` = schema → example (`MAX_DEPTH` 8, `MAX_EXAMPLE_NODES`); `Parser::operation` builds `{{baseUrl}}` + `colon_params` URL, name from `summary`/`operationId`, `extra` empty (no operation key) — the M9 sync key must be added here.
- `sendrook_import::value::decode` → `sendrook_model::from_yaml` (serde-saphyr): no positions; `granit-parser` (in lock) gives `(Event, Span)` for a pointer → line map.
- Engine `assertions/openapi.rs` `Spec::{compile, select}` + `segments`/`matches`/`is_param`/`server_path`: the existing path-template router (reuse for mock routing); `assertions/schema.rs` `RootLoader` = root-confined `$ref` loader.
- `sendrook_workspace::{open, save_with}` + `kinds_format_version`, consts `*_FORMAT_VERSION` (2…9, M8B 10): `open` reads only manifest/`collections/`/`environments/`; `watch::ignored` skips only `.sendrook`/`.tmp*` → `specs/`/`mocks/` changes do reach the watcher.
- Model `Example { id, request_id, name, response: ExampleResponse { status, reason, version, headers, body: ExampleBody, extra } }` — no original request stored (mock query/header matching must use the parent request).
- Engine `import.rs` `Pending` (session-held preview → commit by keys) = pattern for `spec_sync_preview/commit`; `examples.rs` (`example_save`, sensitive headers dropped) feeds mock examples.
- UI: `lib/cm/index.ts` (`linter`, `lintGutter`), `lib/cm/graphql.ts` (`forceLinting` precedent), `lib/markdown.ts` (`marked`); window commands `app/src-tauri/src/commands/window.rs` (`window_open_runner`, `window_open_load_test`).
- CLI `crates/cli/src/main.rs` `Commands::{Init, Send, Run, Load, Import, Export}` → add `Mock`.
- Artboard `docs/design/sendrook-ui/screens/ApiDesign.png`, source `source/ApiDesign.dc.html` (prop `dark`, defaults latency 120 / error 5), UI-HANDOFF row "`ApiDesign` · OpenAPI design + mock — UC51, 54 · routes/ApiDesign.svelte".
