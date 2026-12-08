# Tests: where they live and how to run them

## Rust
- Unit/integration tests per crate under `crates/<crate>/tests/*.rs` and `app/src-tauri/tests/*.rs`; servers are always localhost (hyper/raw TCP, rcgen TLS, local proxies), workspaces are temp dirs.
- Acceptance suites (black-box, named after acceptance clauses: `ac03_a_create_environment_new_ulid_file_and_revision`, …) sit behind the crate feature `acceptance`:
  - `acceptance_m1` is registered by `[[test]]` with `required-features = ["acceptance"]` in `crates/engine`, `crates/cli`, `app/src-tauri` `Cargo.toml`.
  - Later suites are directories Cargo discovers on its own (`tests/acceptance_m2/main.rs` in `app/src-tauri`, `tests/acceptance_m3/main.rs` in engine, cli and app) whose `main.rs` starts with `#![cfg(feature = "acceptance")]` — without the feature they build to an empty binary.
  - `acceptance_m3b` (M3B D26) is a `[[test]]` with `path = "tests/acceptance_m3b/main.rs"` + `required-features = ["acceptance"]` in `crates/auth`, `crates/engine`, `crates/cli`, `app/src-tauri`. The engine suite injects `MemoryStore` (`SharedOptions.secret_store`) and a fixed `auth_clock`/`auth_entropy` (`tests/acceptance_m3b/common.rs`); the app cannot inject a store or an opener, so successful secret/OAuth IPC paths are proven in the engine suite and the app suite checks wiring and error paths.
  - `acceptance_m4` is again an auto-discovered directory (`tests/acceptance_m4/main.rs` with `#![cfg(feature = "acceptance")]`) in `crates/import` (pure parsers + purity check), `crates/engine` (import/export through the engine with `MemoryStore`), `crates/cli` and `app/src-tauri`; the import suites share the hand-built fixtures of `crates/import/tests/acceptance_m4/fixtures/` (the engine reads them via `import_fixture`).
  - Run: `cargo test -p <crate> --features acceptance --test acceptance_m3` (or `--test acceptance_m3b`, `--test acceptance_m4`).
- Layering: `crates/engine/tests/layering.rs` (`allowed` dependency map; M3B: `sendrook-auth: {model}`, `sendrook-http: {model, auth}`, only engine and http may use auth, `tokio` forbidden in auth); template purity: `ac08_b_template_is_pure` (`cargo tree -p sendrook-template -e normal` per package — not `cargo metadata`, which unifies features across the workspace); auth purity: `crates/auth/tests/acceptance_m3b/purity.rs`.
- Performance budgets are release-only: `cargo test --release -p sendrook-engine --test perf_load --test perf_response --test perf_transform`; debug runs check shapes only unless `SENDROOK_PERF_BUDGET_MS` is set.
- Shared fixtures: `crates/template/tests/fixtures/tokens.json` is read by both the Rust tokenizer tests (`--test fixture`) and `app/ui/src/lib/template-tokens.test.ts`.

## UI
- Unit tests next to the code (`*.test.ts`, Vitest + jsdom, `src/test/ipc-mock.ts`).
- Acceptance: `pnpm -C app/ui test:acceptance` (`vitest.acceptance.config.ts`, `tests/acceptance/**/*.test.ts`, suites in `tests/acceptance/m2/`, `m3/` and `m3b/` — `m3b/helpers.ts` holds the secret/network/cookie/OAuth2 fixture builders) on the in-memory world of `tests/acceptance/harness.ts`; its `workspace_tree` throws `engine.no_workspace` until a workspace is opened, like the real command. See [ui.md](ui.md#tests--ipc-mock).

## Want to change X → touch
| Want | Change |
|---|---|
| New acceptance suite | `tests/<suite>/main.rs` with `#![cfg(feature = "acceptance")]` (auto-discovered) or a `[[test]]` with `required-features`; UI: `tests/acceptance/<suite>/*.test.ts` + mocks in `harness.ts` |
| New IPC command in UI acceptance | handler in `harness.ts` `handlers` (unmocked commands fail with `engine.internal`) |
