# Ship review M9B-mock-server: convention

Scope: `git diff 61b63245..HEAD` (evidence PNGs excluded), checked against ARCHITECTURE AR-*, `.omp/rules/{rust-tests,ui-contrast-layout}.md`, the phase code convention (M9B-CONTEXT line 5), D1, D2, D5, D12, D16, D23, D31, and `docs/knowledge`. I read every file at HEAD. Other sessions edited the working tree while this review ran (mutation probes `runner/zz_probe.rs` and `zz-probe.test.ts`, a temporary `mock/live.rs` change, docs drafts, `AGENTS.md`). This review did not touch them and judges HEAD only.

Counts: **P1 1 · P2 2 · P3 4**, plus the docs gaps listed at the end.

## Findings

### P1

- **P1 · AR-86 (cited in CONTEXT › Luật trích: "AR-86 applies to the spec path and the example body file") · AC-19 example sources · `crates/engine/src/mock/examples.rs::body` (lines 94-102).**
  - **Problem:** The mock reads a saved example's body with `root.join(path)` → `fs::metadata` → `fs::read`. It never canonicalizes the path and never checks that the result stays under the root.
  - **Where the path comes from:** `body: {file: …}` comes verbatim from the user-editable `*.example.yaml`. The workspace loader keeps any value and only warns when the file is missing (`crates/workspace/src/lib.rs:1050-1064`). So `../../x`, an absolute path or a symlink makes the mock serve a file from outside the workspace.
  - **Impact:** `serve.rs::answer` adds `Access-Control-Allow-Origin: *` to every reply, so any web page in the user's browser can read that file while the mock runs. The engine already has the checked reader for this case, `crate::examples::body_file(root, e)` (`examples.rs:39`, which returns `workspace.path_outside` / `example.asset_missing`). `docs.rs:107` and `export_collection.rs:447` use it in the same read-then-cap pattern. The mock is the only reader of example bodies that bypasses it.
  - **Cross-check:** The security lens reproduced the read at runtime (`ship-security.md` S1). I verified it in code.
  - **Fix:** In `body()`, resolve with `crate::examples::body_file(root, e).map_err(|_| "unreadable")?` (`Session.root` is already canonical through `root_of`), then do the existing `MOCK_EXAMPLE_LIMIT` check and read that path. Add a runner test with a `../` body that expects `mock.example_skipped {reason: unreadable}` and `examples` not counting it.

### P2

- **P2 · AR-71 (no `unwrap`/`expect`/`panic!` in library crates) · AC-06/AC-07 code path · `crates/spec/src/mock/respond.rs::matched` (lines 39, 62).**
  - **Problem:** The pure crate gets two `unreachable!` back: "an operation route comes from a spec" and "MockTable::respond answers unmatched routes itself". The M9A ship review flagged the same pattern in this crate, and at the base `61b63245` the crate's non-test code had no `unreachable!` at all. `#![deny(clippy::panic)]` does not catch `unreachable!`, so clippy stayed green.
  - **Why it can fire:** `matched` is `pub` and `RouteMatch` has public fields, so any caller can reach the panic with `RouteMatch::NoRoute`/`MethodNotAllowed`, or with `Operation` on a table built with `doc: None`.
  - **Fix:** Return the 404 `NO_RESPONSE` problem in both arms; the T1 skeleton already answered that way. For example, `let Some(doc) = table.doc() else { return no_response(Some(key)) }`, where `no_response` is the `problem(404, "No response", NO_RESPONSE, MockHitSource::NoResponse, op)` helper that `operation()` already builds. Use the same value for the unmatched arm. Making `matched` `pub(crate)` is optional. No caller outside `table.rs:239` exists.

- **P2 · `.omp/rules/rust-tests.md` "Shared fixtures and helpers live in one module per binary… Never copy them" · `crates/engine/tests/runner/mock_{serve,live,examples,reload,saved}.rs`.** All five files are modules of the one `runner` binary, yet each carries its own copy of the same helpers:
  - the raw keep-alive HTTP/1.1 client `Reply` + `Conn` (`fill`/`line`/`take`/`read_reply`) + `exchange`, about 130 lines each: `mock_serve.rs:131-260` and `mock_live.rs:139-270`, which differ only in doc wording and one extra `Reply::code`;
  - scenario E (`struct E`, `scenario_e`, `build_e`), `fixture_server`/`fixture_reply`, the `Connection: close` `Reply` + `get`, `node` and `kv`: `mock_examples.rs:84-410` and `mock_reload.rs:139-370`, where `node`/`kv` are byte-identical;
  - three versions of the "port refused" probe: `mock_serve.rs:116 refused_within_budget`, `mock_saved.rs:156 refused_within_2s` and `mock_reload.rs:206 refused`.

  All of these already exist once in the acceptance support `crates/engine/tests/acceptance_m5a/m9b/support.rs` (`Conn`/`Reply` 429-480, `scenario_e` 266, `fixture_server` 380, `refused` 638, `eventually` 668). The runner's `support/mod.rs` already shares acceptance fixtures by path (`#[path = "../../acceptance_m5a/m6a/support.rs"] pub mod load_fx;`, `…/m5b/support.rs` `shop`).
  - **Fix:** Add `#[cfg(feature = "fixture")] #[path = "../../acceptance_m5a/m9b/support.rs"] pub mod mock;` to `runner/support/mod.rs`. Then delete the copies from the five topic files and use `crate::support::mock::{Conn, Reply, scenario_e, fixture_server, refused, eventually, …}`, adding `Reply::code` there if it is still needed. This removes about 600 duplicated lines from one binary.

### P3

- **P3 · one convention for engine modules · `crates/engine/src/lib.rs:31` `pub mod mock;`** Every item in `mock.rs` and its children is `pub(crate)`, and the public API lives only in `impl Engine`. So the `pub` exports an empty `sendrook_engine::mock` module that no crate names (`grep sendrook_engine::mock` finds nothing). The sibling `impl Engine` files are private (`mod spec;`, `mod saved;`, `mod monitor;`). · Fix: `mod mock;`.
- **P3 · duplicated CLI helper · `crates/cli/src/mock.rs:205` `fn args<const N: usize>`** is a verbatim copy of `crates/cli/src/load.rs:185`. · Fix: move one copy to `main.rs` as `pub(crate) fn args` (mock already imports `super::{Format, MANIFEST, block_on, …}`) and use it from both.
- **P3 · rust-tests "helpers live in `support.rs`" · `app/src-tauri/tests/run_ipc/spec_ipc.rs:16` `use crate::mock_ipc::{assert_ipc_error, tauri_error};`** The two IPC error helpers moved out of `spec_ipc.rs` into the topic module `mock_ipc.rs:89,95` (`pub(crate)`), so one topic now depends on another. · Fix: move both helpers to `run_ipc/support.rs` (already glob-imported by both topics).
- **P3 · one source for a UI constant · `app/ui/src/lib/components/apidesign/MockTraffic.svelte:15` `const LAST = 5;`** Its doc comment says it is "how many hits the mock store keeps per mock", which is `TRAFFIC_MAX` in `stores/mock.ts:14`. If one changes, the "last N" caption no longer matches the rows shown. · Fix: `export const TRAFFIC_MAX` from the store and use it for `mock-traffic-last`.

P1 items: the AR-86 example body read (above).

## Verified clean (no finding)
- **Layering / purity (AR-01/02/03/05, D1, D2).**
  - `crates/spec/Cargo.toml` is unchanged.
  - `sendrook_spec::mock::*` imports only `sendrook_model`, `sendrook_import::openapi`, `serde_json` and `std::collections`: no IO, no async, no tokio.
  - `layering.rs` gains `only_the_engine_has_a_normal_hyper_dependency_with_server` (hyper `server` + `http1`, engine only).
  - `Cargo.lock` adds only `http-body-util` to the engine's `dependencies` array, and no new `name =`.
  - The engine moves `hyper-util` from dev to normal deps.
  - `cli` and `app` name only `sendrook_engine` + `sendrook_model`.
  - The path matcher moved, not copied: `assertions/openapi.rs` now imports `route::{literal_count, matches, segments, server_path, MEDIA_FALLBACKS}`.
- **AR-132 / D5.** The only bind is `serve::bind` → `(Ipv4Addr::LOCALHOST, port)`. No host field, flag or code exists.
- **Codes (AR-62/120/122/123, D16).**
  - Five `EngineError::Mock*` variants have `code()` + `args()` and are in `ERROR_CODES`; `mock.example_skipped` is in `WARNING_CODES`.
  - `errors.ftl` has en + vi for all six plus `mock-no_response`, and each vi text differs from en. `reason` is a Fluent selector.
  - The problem-body codes are constants in `sendrook_spec::mock`, not in the registries.
  - en/vi key sets are identical for `apidesign-mock.ftl`, `apidesign-mock-traffic.ftl` and the `cli.ftl`/`errors.ftl` additions.
  - No `—` is in any added `.ftl` line.
  - No task, phase, AC or D id appears in any added non-test source, Svelte or `.ftl` line.
- **unwrap/expect/panic.** No `.unwrap(`/`.expect(`/`panic!` was added to library code. Clippy `-D warnings` passed (gate `09-clippy`). `crates/cli/src/mock.rs:150` `unreachable!` is in the binary crate, which does not deny it, and is guarded by the clap `ArgGroup` `required(true)`.
- **D31 `#[expect(dead_code)]`.** T1 added 15 markers (`git log -S`); T5, T7 and T8 removed exactly 15. None remain under `crates/*/src/mock*` or elsewhere in the diff's library code. The only `#![allow(dead_code)]` lines are in the two m9b test `support.rs` files, as in m4c through m9a.
- **File sizes.** No written limit exists (AGENTS, rules, PREFERENCES). The largest new library files are `spec/src/mock/respond.rs` (286 lines) and `table.rs` (285); the largest test file is `cli/tests/acceptance_m5a/m9b/mock.rs` (851). All are far below existing files (`send.rs` 2270, `session.rs` 1911).
- **Test layout (rust-tests).**
  - No new `tests/*.rs` or `tests/*/main.rs`, and no `[[test]]`.
  - The suites are modules: `mod m9b;` in the three `acceptance_m5a/main.rs` files, `runner/mock_*`, `codes_m4c/m9b`, `m3_model/m9b`, `run_ipc/mock_ipc`, `run_cli/mock`.
  - `run_cli/mock.rs` reuses the acceptance file through `#[path]` and does not copy it.
  - Every acceptance test name is clause-coded (`ac…`), and `#![cfg(feature = "acceptance")]` is kept.
- **IPC (AR-60/61/84).** The 8 `mock_*` commands are thin, at most 20 lines. `id: String` + `mock_id` is required by AC-24.d (`"nope"` → `mock.not_found`). `apidesign.json` adds exactly 8 `allow-mock-*`. Events go out only through `windows::emit_to` to `is_api_design` labels.
- **UI (ui-contrast-layout, kit, testids, i18n).**
  - The new styles use tokens only: no px, hex, rgba or `opacity`, and only logical properties.
  - The kit `Switch`, `TextField`, `Table`, `MethodBadge` and `Empty` are used, along with `.bar`, `.cap`, `.sp`, `.mono`, `.dim` and `.dotc env-green/env-gray`.
  - The `button.row` reset copies `SpecSidebar.svelte:102-107`.
  - All 19 contract testids and their data attributes are present.
  - Every displayed string goes through `t`/`tCode`.
  - The `t()` numeric-string → `FluentNumber` conversion (`i18n/index.ts:65`) makes `apidesign-mock-source` plurals work.
  - `--err` on `--bg-2` (the mock bar's ground) is already in the `SURFACES` text matrix (`contrast.test.ts:196`).
  - `apidesign-mock` / `-vi` are in `responsive.js`.
  - The fidelity pairs drop `exempt` for real regions, and no `M9*` phase mask was added.

## docs/knowledge: what the docs task must add (at HEAD `INDEX.md` has no mock entry and `modules/mock.md` does not exist; an uncommitted draft of both from another session appeared in the working tree during this review and was gone again before it ended)
1. **`INDEX.md`:** a "Mock servers" row pointing at a new `modules/mock.md`, and mock terms in the Model, Spec design, Import, Engine, Desktop shell, UI, CLI, Translations and Tests rows.
2. **`modules/mock.md` (new):**
   - model types and constants;
   - `sendrook_spec::mock` (`route`, `table`, `respond`, `prefer`, problem codes);
   - the engine files (`mock.rs`, `serve.rs`, `source.rs`, `examples.rs`, `live.rs`, `reload.rs`, `saved.rs`) and the hooks `mock_spec_saved` (`spec.rs`) and `mock_workspace_written` (`Engine::write`);
   - codes and the CLI;
   - traps: example bodies must go through `examples::body_file` (the P1 above), and spec-sync examples carry `extra.openapi.generated` and are skipped (D37);
   - verify commands.
3. **Stale lines to fix in existing modules:**
   - `ui.md:117` still says the Mock areas are "`exempt` boxes until mock servers exist". It should list the seven regions, the `MockBar`/`MockServerList`/`MockTraffic` components, `stores/mock.ts` and the `apidesign-mock` fixture.
   - `cli.md:8` `Command::{Init, Send, Run, Load, Import, Export}` is missing `Mock`. Add the `mock.rs` file row and exit codes 0/2 (D15).
   - `engine.md` needs module-map rows for `mock*` and `report/mock.rs`. Add to the watcher text (`watch.rs`) that it now seeds spec revisions at start (`spec_revisions`), and to `spec_sync.rs` the `generated` tag. Line 45's implication that `oauth2.rs` loopback is the only bind site is now false.
   - `http.md:53`: hyper is now also a normal engine dependency for the mock server (`server`, `http1`), not only h2.
   - `app.md`: the 8 commands, `forward_mock_events`, and the last API Design window calling `mock_stop_all`.
   - `model.md`: `UserSettings.mock_servers`.
   - `import.md`: `Resolver::{examples, generate}`.
   - `i18n.md`: `apidesign-mock*.ftl`, `cli-mock-*`, `mock.*` codes.
   - `tests.md`: the m9b modules, the runner `mock_*` topics, `codes_m4c/m9b`, `m3_model/m9b`, `run_ipc/mock_ipc`, `run_cli/mock` through `#[path]`, and the layering hyper check.
4. **Flow (recommended):** `flows/mock-server.md`, or a section in `flows/api-design.md`. GUI: switch → `mock_server_create` → `mock_start` → `mock://changed`/`mock://traffic` → knobs debounce → `mock_update`. CLI: `sendrook mock` → `listening`/`hit`/`reload`/`stopped` lines. Reload: `spec://changed`, `WorkspaceEvent` and own writes.
