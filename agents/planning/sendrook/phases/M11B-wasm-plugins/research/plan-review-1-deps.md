# Plan-review round 1, lens: dependencies (`deps`)

Scope: `[depends:]` edges, races on shared files and resources, layer width, T0/TZ shape, `[skill:]`, `[file:]` ownership.
Checked against the code at HEAD `f8f0374f` (= M11B_BASE). Scheduler semantics come from `engine_ready --help`: concurrent dispatch is blocked only by a **path-prefix overlap of `[file:]`**. A file a task edits but does not list is invisible to the scheduler. `engine_advance --files` commits only the listed paths while other tasks are in progress.

Verdict: **NEEDS-FIX**. There are 2 P1 and 4 P2 findings. The graph is acyclic and its layers match the header (`2·6·1·2·2·5·2·1·1·1` recomputed from the `[depends:]` column). T0a, T0b and TZ have the right shape.

---

## P1-1 T1 `[file:]` misses files T1 must edit. T1 commits from the main checkout with `--files`, so HEAD will not compile.
PLAN line 18 (T1) and line 7 (ownership header).

T1 runs in the main checkout (only T0a/T0b and T2–T13/T15–T18/T21 are said to use worktrees), at the same time as T0b. So `engine_advance` must commit with `--files`, which means T1's `[file:]` list. The list leaves out files that the new variants and fields force T1 to touch. I checked each site in the code:

| Forced by | Site (exhaustive, no `_`/`..`) | Listed owner in PLAN |
|---|---|---|
| `ImportFormat::Plugin` | `crates/cli/src/main.rs:462` `format_id` match | T11 (`crates/cli/src/`) |
| `ImportFormat::Plugin` | `crates/import/src/lib.rs:90` `parse_file` match | header says "`crates/import/src/**` chỉ T6" |
| `ImportSource.plugin` | `crates/engine/src/import.rs:122, :406` literals | header says "chỉ T13" |
| `VariableContext.functions`, `TemplateValues.functions` | `crates/engine/src/vars.rs:724, :1109, :1117` | T12 |
| `Auth['type']` gains `plugin` in bindings.ts | `app/ui/src/lib/components/auth/auth-fields.ts:124` `STARTS: Record<AuthType, Model>` (breaks `pnpm check` in T1's own verify) | T17 (`components/auth/`) |
| test literals | `crates/template/tests/auth_fields.rs`, `crates/engine/tests/acceptance_m3/{interpolate,precedence,sources}.rs`, `acceptance_m4c/common.rs`, `import_batch_support/{mod,hardening}.rs`, `crates/cli/tests/interop_cli.rs`, `app/src-tauri/tests/{import_ipc,ipc}.rs`, model/engine `UserSettings {…}` test literals that have no `..` (`rg -l 'UserSettings \{'`) | none |

Impact: T1's commit leaves these files out, or the diff reviewer rejects them as outside the task. Either way the HEAD every worktree branches from does not compile (non-exhaustive matches, missing fields). The ownership header also makes false claims ("`crates/engine/src/import.rs` chỉ T13", "`crates/import/src/**` chỉ T6"), so later tasks are told they own files T1 has already changed.

Fix: add the source sites above to T1 `[file:]`. For the test literal sites, add them by name or add a T1 line "plus every literal site listed by `rg -l '(ImportSource|VariableContext|TemplateValues|UserSettings) \{'` in `crates/*/tests`, `app/src-tauri/tests`". Rewrite the header entries as "T1 (arm/literal) → Tn".

## P1-2 `plugins/call.rs` (and in practice `plugins/auth.rs`) has 3 writers with no edge between T10 and T11. The plan's "T10 ‖ T11" cannot happen.
PLAN lines 36, 38, 64 (Dispatch "T10 ‖ T11 ‖ T12 ‖ T13 sau T9") and header line 7 ("`plugins/call.rs` + `plugins/auth.rs` T1 → T9").

- T10 `[file:]` lists `plugins/call.rs` (the Host bodies for `var_get`/`var_set`/`http`). T11 `[file:]` lists `plugins/call.rs` ("cùng kiểm cho mọi kind") and `plugins/auth.rs`. Both have only `[depends: T9]` (T11 also T0a).
- `engine_ready` will see the prefix overlap and serialize them in whichever order it picks. So the Dispatch line and the width count (5 at layer 5) are wrong. Whichever of the two merges second must rebase on the other's `call.rs`, and if the overlap check misses it you get a merge race.
- T10 also has to land `plugin.permission_denied` in "`warnings` của gửi" (AC-17.b). For auth that path is `AuthApplied.warnings` (`crates/engine/src/auth.rs:25`), filled in `plugins/auth.rs`, which T11 owns. T10 does not list `plugins/auth.rs`, so T10 would edit it undeclared while T11 runs.
- T12 (`functions.rs`) and T13 (`import.rs`) call the `call.rs` bridge at the same time T11 may change its signature to add the status check.

Fix (pick one):
(a) Make T11 `[depends: T9, T10, T0a]` and update the Dispatch line and width. T11 is small.
(b) Better: pin in T9's Hợp đồng the internal bridge, e.g. `pub(crate) async fn call(engine, id: &str, export: Export, input, host: &mut EngineHost, cancel) -> Result<Vec<u8>, EngineError>`, where `EngineHost` carries `warnings: Vec<Diagnostic>` and `secrets: Vec<String>`, and `plugins/auth.rs::apply` already moves them into `AuthApplied`. Then T10 touches only `net.rs`/`vars.rs`, and T11 touches only `plugins/auth.rs` plus a status helper. Remove `call.rs` from T10 or T11 accordingly.

Either way, fix header line 7 to show the real chain (`call.rs` T1 → T9 → T10 [→ T11]).

## P2-1 Startup hooks need `lib.rs` (T1-only) and private `themes.rs` internals that no task owns
PLAN lines 30, 32, header line 7 ("`crates/engine/src/{error,lib}.rs` chỉ T1").

- `EngineShared::new` is in `crates/engine/src/lib.rs:235`. T7 has to read the store and save sha/`new` there (AC-08.c). T8 has to register plugin themes "ngay sau `EngineShared::new`, trước mọi lời gọi `plugins()`" (AC-29.d). T1 only promises a "trường registry trên `EngineShared`". It does not promise that it calls a load hook from `EngineShared::new`. If T1 leaves that hook out, T7 and T8 must edit `lib.rs` undeclared. If T1 adds it as a `todo!()` like the other skeletons, every engine test panics after T1 (T1's own `m8b::` verify would catch this only after the fact).
- `register_external_theme` is `async` on `Engine` (`themes.rs:471`). `ThemeRegistry.external` is private to `themes.rs:71`. A synchronous registration inside `EngineShared::new` (no `Engine` exists yet) needs a new crate-private helper in `crates/engine/src/themes.rs`, which is in no task's `[file:]`.

Fix: in T1's Hợp đồng, state that `EngineShared::new` calls `plugins::load(&options, &mut user, &themes)` (a real no-op that returns an empty registry, not `todo!()`), and that T1 adds a sync `ThemeRegistry::register/unregister` skeleton in `themes.rs` (put `themes.rs` in T1 `[file:]`). Alternatively, add `crates/engine/src/themes.rs` to T8 `[file:]`.

## P2-2 The internal registry API is unnamed, so 5 later tasks may each extend `plugins.rs` while running in parallel
PLAN lines 28, 34–42.

- T6 ("manifest từ registry của T7"), T9 ("đọc `plugin.wasm` + sha từ registry"), T11 (row/file/status lookup), T12 (enabled functions → owner plugin) and T13 (enabled importers + extensions) all read the registry. None of them lists `plugins.rs`.
- The **› Engine — plugins** contract names only public `Engine::plugin*` methods, not the crate-private accessors.
- If T7/T8 do not happen to provide what T6 or T10–T13 need, those tasks add accessors to `plugins.rs` undeclared. T6 runs in parallel with T8 (which owns `plugins.rs`), and T10–T13 run in parallel with each other.

Fix: name the crate-private accessors in T7's Hợp đồng, e.g. `pub(crate) fn installed(&self, id) -> Option<InstalledEntry {installed, manifest, dir}>`, `pub(crate) fn enabled(&self) -> Vec<InstalledEntry>`, `pub(crate) fn wasm(&self, id) -> Result<(String /*sha*/, Arc<[u8]>), EngineError>`. Then declare `plugins.rs` closed after T8.

## P2-3 T13 `[file:]` misses `crates/engine/src/import/walk.rs`
PLAN line 42. T13 must apply the fallback to "từng file `import_preview_paths`". That per-file detect runs in `crates/engine/src/import/walk.rs:381` (`walk::load` is sync and runs without an `Engine`), not in `import.rs`. The prefix `crates/engine/src/import.rs` does not cover `crates/engine/src/import/`. The `Loaded` result shape also has to carry `PluginRef`.

Fix: add `crates/engine/src/import/` to T13 `[file:]`. Optionally pin in the Hợp đồng how `walk::load` gets the importer callback.

## P2-4 T20 is missing edges to tasks whose behavior it documents
PLAN line 54. T20 writes `modules/ui.md` (Plugins section + `Card attention`, which is T16), the "thêm auth type từ plugin" recipe (`auth-fields.ts`/`AuthEditor`, which is T17) and `modules/workspace.md` (`format_version` 11, which is T4). None of T4, T16 or T17 is an ancestor of T20. T4 is upstream only of TZ. T20 can therefore start at layer 6, before T16/T17 merge, and document behavior that does not exist yet (its Hợp đồng is "mô tả hành vi đã merge").

Fix: `[depends: T4, T6, T8, T10, T11, T12, T13, T15, T16, T17, T21]`. This costs no width, because T20 is not on the critical path.

## P3-1 Width: the UI chain is the critical path and can be split by contract
PLAN line 4 ("Chuỗi UI dài vì T15 test lệnh trên engine thật"), lines 44–48.

The critical path is T1→T2→T7→T8→T15→T16→T17→T18→T19→TZ, which is 10 layers. T16 needs only T15's **commands in `bindings.ts`**, because UI tests use a fake IPC. The real-engine dependency belongs only to T15's `plugins_ipc` test (AC-30.c–e).

Suggestion: split T15 into:
- **T15a** `[depends: T1]`: commands, `build.rs`, capabilities, permissions, bindings, `fixture-data.ts` handler, pins, with verify `contract`/`bindings`/`extensions_ipc`/m11a. This compiles against T1's skeleton `Engine::plugin*`.
- **T15b** `[depends: T8, T15a]`: `plugins_ipc.rs` red, AC-30.c–e.

Also move `stores/plugins.ts` (+ test), a pure contract in **› UI**, into T15a. Then T17 needs only T15a and can run in parallel with T16 (their files are disjoint: `components/auth|import` + `auth/import.ftl` vs `components/extensions` + `extensions.ftl` + `App.svelte` + `harness.ts`). The UI path drops to T1→T15a→{T16‖T17}→T18→T19→TZ (6 layers), and the engine path becomes critical.

## P3-2 Bookkeeping gaps in `[file:]`
- T16 (line 46): `App.svelte` boot gains `plugin_list`, but `app/ui/src/test/app-backend.ts` (shared App backend of 13 unit tests; `mockCommands` throws `engine.internal` "unmocked command" at `src/test/ipc-mock.ts:54`) is not listed. The KNOWLEDGE trap text names "App" backend tests but `[file:]` lists only `ExtensionsWindow.test.ts`. Add `app/ui/src/test/app-backend.ts` plus any App-mounting test that does not use it.
- T2 (line 20): "host từ `url::Url` hoặc tách tay". `url` is not in the plugin crate's contracted dependencies (**› Plugin crate**: model, wasmtime, wasmparser, serde, serde_json, thiserror). Choosing `url` makes T2 edit T1-owned `crates/plugin/Cargo.toml` + `Cargo.lock` while T3/T21 build the same crate. Either T1 adds `url.workspace = true` to the plugin crate now, or the "url::Url" option should be struck.

## P3-3 AC-37 verify filter does not match the module name
CONTEXT line 87 (AC-37 "Cách verify"): `cargo test -p sendrook-plugin --lib examples::`. The module is `examples_tests` (T21, GATE `examples-wasm-match` uses `examples_tests::`). `examples::` is not a substring of `examples_tests::…`, so this command runs 0 tests and passes vacuously at ship. Change it to `examples_tests::`.

---

## Checked and OK
- No cycles. Layers recomputed = `2·6·1·2·2·5·2·1·1·1` (but see P1-2: layer 5 is effectively 4 + 1 serialized).
- Layer-1 tasks T0a/T2/T3/T4/T5/T21 have disjoint `[file:]`. T0b (`app/ui/tests/acceptance/m11b/`) does not overlap T1. `tests/acceptance` is excluded from `tsconfig.json`, so T0b at `[depends: —]` cannot turn `pnpm check` red.
- Real edges: T7←T2 (parse/validate), T8←T7, T6←T7 (installed manifest, no approve needed per D14), T9←T3+T8 (runtime + approve), T12←T5+T9, T13←T9, T15←T8, T16←T15+T0b, T17←T16 (store; see P3-1), T18←T16+T17, T19←T18 (plus redundant but harmless T1/T15/T16/T17), T11←T0a (verify runs CLI acceptance; AC-24.c uses `Plain`, not `Fn`, so there is no hidden dependency on T5/T12).
- Same-file chains are ordered: `send.rs` T9→T12, `plugins.rs` T7→T8, `fixture-data.ts` T1→T15→T18, `bindings.ts` T1→T15, `templates.rs`/`import/src/export` T1→T6, `workspace/src/lib.rs` T1→T4, `template/src/lib.rs` T1→T5.
- Dependencies T7 needs exist in the engine already: `ring`, `libc` (`O_NOFOLLOW`), `url`. CLI/app dev-deps already enable `sendrook-engine/fixture`, so `plugin_wasm` is reachable from their acceptance tests without new Cargo edits.
- Cited symbols exist: `script_send` (send.rs:1125), `apply_writes` (scripts.rs:295), `register/unregister_external_theme`, `ThemeSource::Plugin`, `SharedOptions`, `with_trash`, `set_workspace_trust`, `apply_auth`/`AuthApplied`, `secret_fills`, `variable_context`, `import_preview_{paths,text}`, `template_save_from_request`, `har::auth_id`, `ConsoleScriptLog`, `save_with`, `MQTT_SOAP_FORMAT_VERSION`, `window_open_extensions`, `EXTENSIONS_PERMISSIONS [_;22]`, `177 +` pin, `EXTENSIONS_WINDOW [_;22]`, `template-complete.ts`, `Card.svelte`. All host test files and `mod` hosts exist.
- T0a/T0b: `[trivial] [acceptance]`, T0a `[depends: T1]` (M11A precedent: compiles against the skeleton). TZ: `[file: —]`, depends on every code task plus T0a/T0b, carries every AC, verify = `gate_run.py`, `[acceptance] [tier: must-test]`.
- Skills: no code task has `[skill: —]` (only T20 docs and TZ), and the column matches the M11A precedent. Optional extra: `senior-security` on T3/T7/T10 (sandbox, path-unsafe, network allowlist), since security is a stated review dimension.
