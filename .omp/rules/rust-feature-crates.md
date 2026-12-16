---
description: "L5 feature crates (ai, mock, load, monitor): sit above engine, optional, nothing depends on them; auto-loads when editing them"
scope: "tool:edit(crates/ai/**), tool:write(crates/ai/**), tool:edit(crates/mock/**), tool:write(crates/mock/**), tool:edit(crates/load/**), tool:write(crates/load/**), tool:edit(crates/monitor/**), tool:write(crates/monitor/**), tool:edit(crates/report/**), tool:write(crates/report/**)"
condition: ".*"
---
# L5 feature crates — optional products on top of the engine

Auto-loads when editing `crates/{ai,mock,load,monitor}/**`; also the review checklist for those crates. Layer map: rule `architecture-index`.

## Rules
- May depend on `engine` and L0–L2. MUST NOT be depended on by `engine` or any lower crate, nor by another feature crate (share through `engine` or `model`).
- Only composition roots (`app/src-tauri`, `cli`) depend on a feature crate. An optional feature is `Option<Arc<dyn Port>>` at the wiring point (HireTrust `cmd/jobnow/main.go`: AI off ⇒ nil ports); the rest of the app works without it.
- Layout per crate: `src/ports.rs` (traits it needs), `src/lib.rs` (`Service` holding `Arc<dyn Port>`, built by `new`), `src/error.rs` (`thiserror` + stable `code()`).
- Network goes through the engine's send path or `sendrook_http` (proxy, TLS, cookies apply). Never open your own client.
- Security contracts of the feature still hold: AI payload preview + secret masking (AR-131…), mock binds `127.0.0.1` (AR-132).

## Self-check
- `cargo test -p sendrook-engine --test layering`
- `cargo clippy -p sendrook-<crate> --all-targets --all-features -- -D warnings && cargo test -p sendrook-<crate>`
