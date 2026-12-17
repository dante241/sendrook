---
description: "Sendrook architecture: layer map, invariants, and which path-scoped rule governs which files (index for edit AND review)"
alwaysApply: true
---
# Sendrook architecture — index (always on)

Source of truth: `ARCHITECTURE.md` at the repo root. Rules below point to it; they never override an `AR-xx` rule. How-to recipes (new crate, move a module out of engine, bridge, new protocol): skill `sendrook-architecture`.

Layers, dependencies point inward only (enforced by `crates/engine/tests/layering.rs` → `allowed()` + `FORBIDDEN_IN_PURE`, and `layering/arch.rs` → `LAYERS` + the `ARCHITECTURE.md` crate table):
L0 `model` → L1 pure (`template`, `auth`, `import`, `spec`, `i18n`, `soap`) → L2 infra (`http`, `storage`, `workspace`, `script`, `git`, `plugin`, `process`) → L3 protocols (`grpc`, `mcp`, `proto-*`) → L4 `engine` → L5 features (`ai`, `mock`, `load`, `monitor`, `report`, `mcp-server`) → L6a `platform` → L6b composition roots (`app/src-tauri`, `cli`). `dev` = `test-support`, dev-dependency only.

Invariants (every diff):
- Only a composition root (L6) builds adapters (keychain, SQLite, runtime, protocol registry) and wires modules; libraries take `Arc<dyn Port>`.
- A port (trait) is declared in the layer that NEEDS it, never inside the adapter that implements it.
- L3 protocol crates never depend on each other, on `engine`, or on `storage`.
- No mutable `static` (Mutex/RwLock/Atomic/HashMap in OnceLock/LazyLock) in non-test code; read-only `LazyLock<Regex>`/constants are fine.
- A dependency change between `sendrook-*` crates updates `allowed()` in `layering.rs` and the table in `ARCHITECTURE.md` in the same commit.

MANDATORY in code review / audit: before judging a diff, `read rule://<name>` for every row whose glob matches a changed file.

| Files | Rule |
|---|---|
| `crates/model/**`, `crates/template/**`, `crates/auth/**`, `crates/import/**`, `crates/spec/**`, `crates/i18n/**`, `crates/soap/**` | `rust-pure-crates` |
| `crates/http/**`, `crates/storage/**`, `crates/workspace/**`, `crates/script/**`, `crates/git/**`, `crates/plugin/**`, `crates/process/**` | `rust-infra-crates` |
| `crates/grpc/**`, `crates/mcp/**`, `crates/proto-*/**`, `crates/proto-mqtt/**` | `rust-protocol-crates` |
| `crates/engine/src/**` | `rust-engine` |
| `crates/ai/**`, `crates/mock/**`, `crates/load/**`, `crates/monitor/**`, `crates/report/**`, `crates/mcp-server/**` | `rust-feature-crates` |
| `app/src-tauri/src/**`, `crates/cli/src/**`, `crates/platform/**` | `rust-composition-root` |
| `Cargo.toml`, `crates/*/Cargo.toml` | `rust-crate-manifest` |
| `crates/**/tests/**`, `app/src-tauri/tests/**`, `crates/test-support/**` | `rust-tests` |
| `app/ui/**` | `ui-contrast-layout` |
