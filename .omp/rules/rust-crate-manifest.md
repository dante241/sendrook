---
description: "Cargo manifests: adding a crate or a sendrook-* dependency updates layering.rs and ARCHITECTURE.md together; auto-loads when editing Cargo.toml files"
scope: "tool:edit(Cargo.toml), tool:write(Cargo.toml), tool:edit(crates/*/Cargo.toml), tool:write(crates/*/Cargo.toml), tool:edit(app/src-tauri/Cargo.toml), tool:write(app/src-tauri/Cargo.toml)"
condition: ".*"
---
# Cargo manifests — the dependency graph is the architecture

Auto-loads when editing any `Cargo.toml`; also the review checklist for every diff that adds a crate or a `sendrook-*` dependency. Layer map: rule `architecture-index`; recipe: skill `sendrook-architecture` → "Add a crate".

## Rules
- A new `sendrook-*` edge MUST match the layer order (inward only) and MUST be added, with the same commit, to `allowed()` in `crates/engine/tests/layering.rs` and to the crate table in `ARCHITECTURE.md`. Pure crates also get a `FORBIDDEN_IN_PURE` entry for `tokio`.
- A new crate: path `crates/<name>`, package `sendrook-<name>`, `version/edition/rust-version/license/repository.workspace = true`, registered in `[workspace.dependencies]`; its `src/lib.rs` starts with `#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]` like every library crate (AR-71).
- External deps go through `[workspace.dependencies]` (AR-05) with `default-features = false` when the crate offers it; a dep that only one crate may use gets a `layering.rs` assertion like the existing `boon`/`hyper server` ones.
- Test-only crates (`sendrook-test-support`) appear only under `[dev-dependencies]`.
- After the change, `cargo deny check licenses bans` must pass (license allow-list in `deny.toml`).

## Self-check
- `cargo test -p sendrook-engine --test layering`
- `cargo deny check licenses bans`
