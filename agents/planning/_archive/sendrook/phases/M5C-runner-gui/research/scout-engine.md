I couldn't write `agents/planning/sendrook/phases/M5C-runner-gui/research/scout-engine.md`: I only had read/search tools in this session. The full report is below so you can save it as that file. I read only code and docs, and ran no builds or tests.

**Top findings**
1. Assertions are not stored anywhere yet. `TestSource::Assertion` already exists, and anything put in `ExecutionResult.tests` already reaches the GUI tab, history, `RunItem`, the totals, JUnit, `sendrook.run/1`, `sendrook.send/1` and the CLI lines. Adding `Request.assertions` breaks about 60 files that build `Request` without `..`.
2. Assertions should be evaluated in `send_one`, outside `if let Some(r) = scripted`. That way they also run when scripts are skipped on an untrusted workspace. Their name and error must be masked the same way script tests are.
3. `serde_json_path` and `regex` are already engine dependencies. jq is not needed.
4. For JSON Schema, use `boon` 0.6.1 (MIT OR Apache-2.0, drafts 4 to 2020-12, no network). `jsonschema` 0.66 turns on aws-lc-rs by default, which `deny.toml` bans. Neither crate is in `Cargo.lock` yet.
5. The collection keeps no link to an OpenAPI file, and the OpenAPI importer throws response schemas away. The smallest option is an assertion row that carries the spec path itself.
6. Bruno `assert` blocks are currently dropped (`import.block_kept`) and can be mapped cheaply. Postman and Insomnia have nothing to map.

**Open decisions:** Q1 data model · Q2 OpenAPI source · Q3 names/errors language · Q4 `{{var}}` in Expected · Q5 operators · Q6 format bump · Q7 Bruno mapping · Q8 export · Q9 `IterationDone` semantics · Q10 saved vs draft in the GUI runner · Q11 `send` exit code with failed assertions.

---

```markdown
# M5C research — engine: no-code assertions, JSON Schema/OpenAPI, runner leftovers

Scope: model + engine + CLI + import for UC47 and the two M5B leftovers (D40). The UI is in scout-ui.md.
Read: docs/knowledge/{flows/run-collection,modules/engine,modules/model,modules/workspace}.md, crates/engine/src/{send,run,chain,report,drafts}.rs, crates/model/src/{lib,scripts,vars}.rs, crates/import/src/bruno/map.rs, crates/import/src/openapi.rs, Cargo.toml, deny.toml, M5A/M5B CONTEXT.

## 1. Model + storage
- Nothing stores assertions yet. Already shipped (M5A): `TestSource { Script, Assertion }` (serde `script|assertion`), `TestResult { name, passed, error: Option<String>, source, owner, elapsed_us }` (model `scripts.rs`). The UI Tests tab already has `data-source="assertion"`, and `tests-source-assertion` is in `viewer.ftl`.
- How tests travel: `send_one` → `ExecutionResult::Completed.tests` → (a) `ResponseView.tests` (tab), (b) `Ended::Completed.tests` → `HistoryEntry.tests`, (c) `run::send_item` → `RunItem.tests` (scrubbed again) → `add` totals → `report::run_junit` (`<failure type="AssertionError">`) / `run_json`, (d) CLI `send` `print_tests` (`cli-test-pass|fail`) and `report::send_json` `tests`. **A new test source needs no reporter change.**
- Proposed type (model, new `assertions.rs`, specta):
  `Assertion { target: AssertTarget, op: AssertOp, expected: String, enabled: bool (written only when false), extra }`
  `AssertTarget` (tag `kind`): `Status | Header { name } | ResponseTime | JsonPath { path } | Schema { path } | OpenApi { path }`
  `AssertOp`: `eq | ne | gt | lt | contains | matches` (serde names `==`… are not good YAML keys; use words and show symbols in the UI).
- Placement: `Request.assertions: Vec<Assertion>` with `#[serde(default, skip_serializing_if = "Vec::is_empty")]`, so files without assertions keep their bytes. Request only: Postman and Bruno have no folder-level assertion table, and it avoids `ItemConfig` / `set_item_config` / `vars_revision`.
  YAML in `.req.yaml`:
  ```yaml
  assertions:
    - target: { kind: status }
      op: eq
      expected: '200'
    - target: { kind: json_path, path: $.json.roles }
      op: contains
      expected: '"admin"'
  ```
- Drafts: add `RequestEdit::Assertions(Vec<Assertion>)` (`model/src/edit.rs`, next to `Scripts`). Watcher diff, duplicate and history `request` pick the field up through `PartialEq` / `Clone`.
- Format: `extra` flatten means an old build keeps the key, but it silently skips the assertions, so an old CLI in CI would report green. Follow the scripts rule: `ASSERTIONS_FORMAT_VERSION = 6` and `uses_assertions` in `sendrook-workspace` `save`. Raise it only when a request has assertions; `CURRENT_FORMAT_VERSION` = 6 (pins in `model/tests/m2_model.rs`).

## 2. Where to evaluate
- `Engine::run` → `send_one` is the only send path (tab, CLI `send`, runner, dependencies). Put the evaluation in `send_one`, in the `Outcome::Completed` arm, **after** the post-response script block and **outside** `if let Some(r) = scripted`. `scripted` is `None` under `ScriptGate::Skip/None`, and assertions must still run then. Append them to `tests` before `ended` (history) and `completed` are built.
- Body: `head` (`chain_body`, ≤ `chain::BODY_LIMIT` 8 MiB, `None` past it). Read it once with `read_head` when either scripts or assertions need it. Over the limit: JSONPath/schema rows fail with "body over 8 MiB not checked" (the test fails; it is not an engine error).
- Inputs: `response.status`, `response.headers: Vec<(String,String)>` (case-insensitive, first match like `chain::select` `Selector::Header`), `response.timing.total` (µs → compare in ms), JSON via `serde_json::from_slice(head)` (`preserve_order` on; no `arbitrary_precision`, so 64-bit ints are fine and floats compare as f64).
- Request: `current(&s, id).request.assertions` (draft wins, same as everything else in the send). `owner` = the request's location string, in the same form scripts use for `owner` (`Blocks` owner).
- Dependencies: `run` sends deps through `send_one` too and throws the result away. Skip assertions for deps (pass a flag or use the `dep_gate` branch) to avoid wasted schema compiles.
- Masking: build the `name` from the row **as written** (template text, never resolved values). Pass the `error` (which shows the actual and resolved expected values) through `scripts::redact`-style masking with `known` (send secrets + `Set-Cookie` values). `run::send_item` re-scrubs `RunItem.tests` anyway.
- Trust: assertions are data, not code. `regex` is linear-time (ReDoS-safe), `serde_json_path` is pure, `boon` has no network loader by default. → **Run them on untrusted workspaces** (also under `UntrustedScripts::Skip`). Trust `Blocks::of` / census must **not** count them. Schema files read through the path guard (`send::checked` / `real_path`: inside the canonical root, symlinks resolved → `workspace.path_outside`).

## 3. Operators + JSONPath + regex
- JSONPath: `serde_json_path` 0.7 is already an engine dependency (`chain.rs` `select`, `transform.rs` `json_path`). Reuse it. jq (`jaq` in a worker process, `--sendrook-transform-worker`) is too heavy per row; do not use it. `regex` 1 is already a dependency (`leaks.rs`, `response.rs` search). Use `RegexBuilder` with a size limit. A bad pattern makes the test fail ("invalid regex: …"), not `engine.bad_regex`.
- Proposed semantics (the chai-like errors match M5A style, e.g. mockup Runner "expected 200, got 404"):
  - Status: integer compare; `contains`/`matches` on its decimal text.
  - ResponseTime: `timing.total/1000` ms vs `expected` as number; `== != > <`.
  - Header: missing → fail "header X not present" for every op. `> <` only when both parse as numbers, else fail "not a number".
  - JsonPath: 0 nodes → fail "no match for $.x"; 1 node → that value; >1 nodes → array of the nodes (so `$..id contains 3` works). `expected` is parsed as a JSON literal, with a string fallback (`200` → number, `"admin"` → string, `admin` → string). `==`/`!=`: number vs number by f64, otherwise JSON equality. `contains`: array → any element equals; string → substring; object → has key. `matches`: regex on the string form. `> <`: numbers only.
  - Schema / OpenApi: `op` is ignored (always "valid"); error = the first ≤5 validation errors `"<instance pointer>: <message>"`.

## 4. JSON Schema / OpenAPI
| crate | licence | drafts | deps (new to lock) | notes |
|---|---|---|---|---|
| `boon` 0.6.1 | MIT OR Apache-2.0 ✓ | 4, 6, 7, 2019-09, 2020-12 | serde, serde_json, regex, regex-syntax, url, fluent-uri, idna, percent-encoding, once_cell, base64, ahash, appendlist (most already in lock) | loads refs only through loaders you give it; passes the JSON-Schema-Test-Suite (README) |
| `jsonschema` 0.66 | MIT ✓ | 4–2020-12 | `default = ["resolve-http","resolve-file","tls-aws-lc-rs","idna"]` → **aws-lc-rs is banned in deny.toml**; needs `default-features=false`; pulls referencing, fancy-regex, … | heavier, faster |
→ **Recommend `boon`.** Neither crate is in `Cargo.lock` today (checked by grep). Add it to `crates/engine/tests/layering.rs` if that test pins direct deps.
- Use a custom `UrlLoader` that only reads `file:` URLs inside the canonical root (same rule as the path guard), and no `http(s)`.
- OpenAPI today: M4 `crates/import/src/openapi.rs` only **generates example bodies** from `responses.*.content.*.schema` and keeps no schema and no spec link. Model, workspace and `Collection` have no spec-file field (grep `openapi|spec` in model/workspace: only `ImportFormat::OpenApi3` / `ExportFormat::Openapi3`). M9 (api-design: spec ⇄ collection sync) will own that link.
- Minimal M5C: the row carries the file. `Schema { path }` = a workspace-relative JSON/YAML JSON Schema; `OpenApi { path }` = a workspace-relative spec. Parse with `sendrook_model::from_yaml` (also reads JSON).
  - Operation pick: method (lowercase) + resolved request URL path. Strip the path part of each `servers[].url` (`{var}` = any segment). Match `paths` keys segment by segment (`{param}` = any one segment; concrete paths before templated). Status `"404"` → `"4XX"` → `default`. Media type: response `Content-Type` exact → `application/json` → `*+json` → `*/*`.
  - No matching operation or no schema → the test fails with a clear message. A declared response with no `content` + empty body → pass.
  - Schema: compile the location `spec#/paths/<escaped>/<method>/responses/<code>/content/<mt>/schema` with the whole spec added as a resource, so `#/components/schemas/*` refs resolve.
  - 3.1 → draft 2020-12. 3.0 → draft 4 after a rewrite pass (`nullable: true` → `type: [T,"null"]`, add `null` to `enum`). Swagger 2.0 → fail "unsupported spec version" (out of scope).
- Cache: compiled `boon::Schemas` keyed by (canonical path, mtime, len) on `Engine`, so a 1000-request run doesn't reparse a multi-MB spec. Load and compile on `Engine::blocking`.

## 5. Import mapping
- Postman: tests are `pm.test` scripts (already imported as `Scripts`); nothing to map. Insomnia v4/v5: `insomnia.rs` has no assertion/test data (grep). [INFERENCE] Insomnia unit tests are JS suites, so nothing to map.
- **Bruno `assert { res.status: eq 200 }`** is consumed as `import.block_kept {block: assert}` → `extra.bruno.assert` (`bruno/map.rs` `keep_rest`; test `acceptance_m4c/bruno.rs` `ac01_i`).
  - Map it: `blocks.take_rows("assert")` (rows with `~` = disabled). `res.status` → Status, `res.responseTime` → ResponseTime, `res.headers.<n>` → Header, `res.body.<a.b[0]>` → JsonPath `$.a.b[0]`. `eq neq gt lt contains matches` → our six ops.
  - [INFERENCE: Bruno docs] Bruno also has `gte lte in notIn notContains length notMatches startsWith endsWith between isEmpty isNull isUndefined isDefined isTruthy isFalsy isJson isNumber isString isBoolean isArray`. Keep those rows in `extra.bruno.assert` with a new warning `import.assertion_kept {location, operator}`.
  - Update `ac01_i` (the `assert` block no longer appears in `block_kept`).

## 6. CLI + i18n + JSON
- No CLI code change is needed for output: `print_tests` (`cli/src/main.rs`) and `run.rs` item test lines print any `TestResult`. `run` totals/exit 1 already count failed tests. `--format json` (`sendrook.run/1`, `sendrook.send/1`) already serializes `tests` with `"source":"assertion"`. JUnit `type="AssertionError"`.
- `send` exit code: today `send` returns 0 with failed tests (D10, M5A AC-15.h kept, "waiting for the user"). Failing assertions in `send` will not fail CI. See Q11.
- i18n: `TestResult.error` is free text (script chai messages are English, not localized), and the engine has no language in `SendContext`. Assertion name/error built in English in the engine stays consistent with scripts and JUnit. Engine *errors* that stop a send (none needed here) would go to `errors.ftl` + `ERROR_CODES`. New warning codes (`import.assertion_kept`) → `WARNING_CODES` + `locales/{en,vi}/errors.ftl`.

## 7. M5B leftovers
- Current loop (`run_collection`): every iteration, halted or not, is pushed to `report.iterations`. `IterationDone` is emitted only when `!halt`. A cancel during the delay before an iteration's first request pushes an iteration with `items: []`.
- **Recommend:** (a) don't push an iteration that has 0 items **and** halted (cancel during delay/first send, stop error before any item); (b) emit `IterationDone { iteration }` for every iteration that was pushed, halted ones included, before `Finished`.
  - Invariant for the GUI: the `IterationDone` set == `report.iterations`, so the Runner can close an iteration group the same way on bail/cancel/error.
  - An empty target (0 requests) still emits empty, non-halted iterations as today.
  - Pins to update: `runner` tests `events::` / `flow::` and the flows/run-collection.md trap line.
- **Saved vs draft** (`drafts::current`: draft wins in `run` / `Blocks::of` / `resolve` / `chain::plan`): Postman's runner uses the saved collection. Sendrook's draft lives in the shared engine session (every window, chain deps, Send button all use it); the CLI never has drafts.
  - Saved-only means a flag threaded through `current` at ≥4 call sites + a new `SendContext`/`RunOptions` field (struct-literal churn; model trap).
  - **Recommend:** keep the engine as is (the run uses what the tabs show, same as Send and chaining). The Runner window shows "N requests have unsaved changes — the run uses them" from `dirty_requests` filtered to the target, with a "Save all" action, before Run.
  - Postman parity is weaker here because Sendrook has no explicit "collection version"; [INFERENCE] the report is still reproducible after Save all.

## Bổ sung bản đồ
- Entry points: `Engine::send_one` (Completed arm, after the post-response block) = only evaluation point; `run::send_item` (scrub); `report::{run_junit, run_json, send_json}` (no change); `Request.assertions` (model) → `RequestEdit::Assertions`; workspace `save` → `uses_assertions`; `bruno/map.rs` `keep_rest` / `take_rows`; `chain::select` (pattern for header/JSONPath lookups); `send::checked` / `real_path` (path guard for schema files).
- Want "new assertion target" → `AssertTarget` variant (model, specta) → engine evaluator (new `assertions.rs`: `evaluate(&[Assertion], &Response, head, root) -> Vec<TestResult>`) → UI Target picker → `model_serde` pins.
- Want "new operator" → `AssertOp` → `compare` in `assertions.rs` → Bruno op map → UI Check picker.
- Want "validate by OpenAPI" → `assertions.rs` `openapi::{pick_operation, schema_location}` → schema cache on `Engine` → boon `Compiler` with a root-bound `UrlLoader`.
- Traps:
  - Evaluating inside `if let Some(r) = scripted` loses assertions on untrusted workspaces.
  - Building `name` from resolved values leaks `{{secret}}` into history/JUnit; use the written row and mask `error` with `known`.
  - Adding `Request.assertions` breaks ~60 files with `Request { .. }` literals (grep `disabled_auto_headers:`); count before the red tests.
  - Do not count assertions in `Blocks::of` / trust census.
  - `jsonschema` default features pull aws-lc-rs (`deny.toml` ban).
  - Body over 8 MiB: `chain_body` returns `None`; read `head` once for scripts + assertions.
  - The `IterationDone` change touches `events::` pins and the run-collection.md trap line.

## Quyết định mở
- **Q1 Data model**: rows on `Request` only vs also folder/collection. → Request only (Postman/Bruno parity, no `ItemConfig` / `vars_revision` work).
- **Q2 OpenAPI source**: (a) row carries the spec path; (b) new `Collection.api_spec` field + collection settings UI; (c) wait for M9. → (a): zero container changes, satisfies "OpenAPI của collection" by pointing at the collection's spec file. M9 can add (b) as a default later.
- **Q3 Name/error language**: English from the engine vs localized. → English, deterministic (same as script chai messages, stable for JUnit/CI). The UI can render the Target/Check/Expected columns from the row itself if needed.
- **Q4 `{{var}}` in Expected**: literal vs interpolated with the send's scopes. → Interpolate with the send's scopes (Bruno/Postman habit; data-driven runs need `{{expected_status}}`). Names keep the template text; errors masked.
- **Q5 Operators**: the six from UC47 vs scout-ui's larger list (`<= >= !contains exists`). → The six only (UC). Note that Bruno `gte/lte/…` rows stay in extra with a warning.
- **Q6 Format bump**: 6 when used vs none (extra keeps the key). → Bump when used: an older CLI would silently pass CI.
- **Q7 Bruno `assert` mapping**: now vs later. → Now (small, removes a `block_kept` loss, gives the demo real data).
- **Q8 Export**: Postman/HAR/OpenAPI export of requests with assertions → drop with a warning `export.assertions_dropped` vs generate `pm.test` code for Postman. → Warning now; codegen is a later nice-to-have.
- **Q9 `IterationDone`**: as §7 (drop the empty halted iteration; emit for every pushed one). Alternative: keep the current behaviour and let the GUI infer from `Finished`. → §7, for one invariant.
- **Q10 GUI runner source**: draft (current engine) + unsaved notice + "Save all" vs saved-only flag. → Draft + notice (no engine churn, matches Send/chain).
- **Q11 `send` exit code with failed assertions** (D10 still open with the user): keep 0 vs 1 like `run`. → Ask the user in M5C intake, since UC47 says "chạy được trong CLI" and a 0 exit hides failures.
```