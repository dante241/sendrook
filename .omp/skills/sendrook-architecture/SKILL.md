---
name: sendrook-architecture
description: Sendrook Rust workspace architecture recipes — add a crate, move a module out of crates/engine, break a cross-module edge with a bridge adapter, add a protocol behind the Protocol registry, review a diff against the layer rules. Use for any structural change in sendrook (new crate, new Cargo edge, refactor of engine, new RequestKind).
---

# Sendrook architecture recipes

Rules (what is allowed) live in `.omp/rules/` — index: `rule://architecture-index`. Contract: `ARCHITECTURE.md` at the repo root. This skill is the HOW. Sources of the patterns: TablePro `core/ARCHITECTURE.md` (crate graph, driver contract, platform seams) and HireTrust `jobnow/backend` (ports per context, bridge adapter, composition root, depguard).

## Invariants every recipe keeps
- No behaviour change in a structural commit: move code, re-export, fix imports. Logic changes go in a separate commit.
- One commit per recipe run; verify-gate after each (bottom of this file).
- `crates/engine/tests/layering.rs::allowed()`, `LAYERS` in `crates/engine/tests/layering/arch.rs` and the ARCHITECTURE.md crate table change together with any `sendrook-*` edge.
- Confirm edges with `lsp references` (or `codegraph callers`) before moving; grep `crate::` misses `use super::` and re-exports.

## 1. Add a crate
1. Pick the layer (L0 model · L1 pure · L2 infra · L3 protocol · L4 engine · L5 feature · L6a platform · L6b root · dev test-support) and the minimal inward deps.
2. `crates/<name>/Cargo.toml`: `name = "sendrook-<name>"`, `version/edition/rust-version/license/repository.workspace = true`, deps via `.workspace = true`.
3. Root `Cargo.toml` `[workspace.dependencies]`: `sendrook-<name> = { path = "crates/<name>", version = "0.1.0" }`.
4. Layout:
   ```
   src/lib.rs    #![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]  + Service + pub use
   src/ports.rs  traits this crate needs from outside (declared HERE, implemented elsewhere)
   src/error.rs  thiserror enum, fn code(&self) -> &'static str
   ```
5. `layering.rs`: add the crate to `allowed()`; pure crate → add `("sendrook-<name>", "tokio")` to `FORBIDDEN_IN_PURE`; `layering/arch.rs`: add it to `LAYERS`.
6. ARCHITECTURE.md: add the row to `## Crate → được phép phụ thuộc` (crate · layer · may depend on); `.omp/rules/architecture-index.md`: add the glob to the right row (and the rule's `scope` if a new tier).

## 2. Move a module out of `crates/engine`
1. Measure the module's edges:
   ```bash
   rg -o 'crate::[a-z_0-9]+' crates/engine/src/<m>.rs crates/engine/src/<m>/ | sort -u   # what it uses
   rg -l 'crate::<m>\b' crates/engine/src                                              # who uses it
   ```
   - Uses nothing in engine → move DOWN (L2 `storage`, etc.).
   - Used by nothing in engine → move UP (L5 feature crate depending on engine).
   - Both → break edges first (recipe 3).
2. Create the target crate (recipe 1), `git mv` the files, fix `crate::` paths.
3. Keep callers compiling with `pub use sendrook_<new> as <m>;` in `engine/src/lib.rs` only if app/cli import it through engine; otherwise migrate callers in the same commit (clean cutover, no lingering aliases after the phase).
4. Moving UP: app/cli now depend on the new crate; wire it in the composition root.
5. Tests of the module move with it (`#[cfg(test)] mod tests` or the crate's existing test binary — see `rule://rust-tests`, no new test binaries).

## 3. Break a cross-module edge with a bridge adapter
When module A calls into module B (e.g. `history → send`) and A must move below B:
1. In A, declare only what A needs:
   ```rust
   // crates/storage/src/ports.rs (or engine/src/history/ports.rs before the move)
   pub trait SentRequestView: Send + Sync {
       fn summary(&self, id: Id) -> Option<SendSummary>;
   }
   ```
   Types in the signature live in A or in `model` — never in B.
2. A's service takes `Arc<dyn SentRequestView>` in `new`.
3. Implement the trait where both are visible (engine wiring or composition root):
   ```rust
   struct SendBridge(Arc<SendState>);
   impl SentRequestView for SendBridge { fn summary(&self, id: Id) -> Option<SendSummary> { self.0.summary(id) } }
   ```
4. Delete A's `use crate::send…`. A cycle (`history ↔ monitor`) is broken by applying this once in either direction.

## 4. Add a protocol (`RequestKind`)
1. Extend `model`: the `RequestKind` variant, its request fields, `format_version` bump + forward migration (AR-24), and — if the protocol needs a capability no other has — extend `ProtocolCapabilities` (not the engine).
2. Crate: own heavy dep → `crates/proto-<name>`; shares tungstenite/hyper → module in `proto-realtime`. Depends on `model`, `http`, `script` only.
3. `impl Protocol for <Name>`; outside needs (history, cookies, trust) via `ports.rs`.
4. Register in BOTH composition roots (`app/src-tauri` and `cli`): `registry.register(RequestKind::<Name>, Arc::new(<Name>::new(...)))`.
5. Done-check: `git diff --stat crates/engine/src/session.rs crates/engine/src/send.rs` is empty.

## 5. Remove global state
`static X: OnceLock<Mutex<…>>` / `LazyLock<Mutex<…>>` / `static N: AtomicU*` in non-test code:
1. Turn it into a field of the struct that owns its lifetime (`EngineShared`, a client struct).
2. Construct it in the composition root (or in `EngineShared::new` from explicit options) and pass it down.
3. Tests that relied on process-wide sharing now share an explicit instance.

## 6. Review a structural diff
1. `git diff --stat` → for each path, read the matching rule from `rule://architecture-index`'s table.
2. `cargo metadata --no-deps --format-version 1 | jq -r '.packages[]|"\(.name): \([.dependencies[]|select(.name|startswith("sendrook"))|.name]|join(", "))"'` — compare with the ARCHITECTURE.md table.
3. Flag: new `crate::` edge in engine, new `RequestKind::` in `session.rs`/`send.rs`, new `process::Command`, new mutable `static`, adapter constructed outside a root, trait declared in the adapter that implements it.

## Verify-gate (after every recipe run)
```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace
cargo deny check licenses bans
# bindings changed (command signatures / specta types):
pnpm -C app/ui check && pnpm -C app/ui test
```
End of a refactor phase: `cargo test --release --workspace --all-features`, `pnpm -C app/ui test:acceptance && pnpm -C app/ui build`.
