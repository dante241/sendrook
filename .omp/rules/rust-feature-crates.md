---
description: "L5 feature crates (ai, mock, load, monitor, report, mcp-server): sit above engine, optional, nothing depends on them; auto-loads when editing them"
scope: "tool:edit(crates/ai/**), tool:write(crates/ai/**), tool:edit(crates/mock/**), tool:write(crates/mock/**), tool:edit(crates/load/**), tool:write(crates/load/**), tool:edit(crates/monitor/**), tool:write(crates/monitor/**), tool:edit(crates/report/**), tool:write(crates/report/**), tool:edit(crates/mcp-server/**), tool:write(crates/mcp-server/**)"
condition: ".*"
---
# L5 feature crates — optional products on top of the engine

Auto-loads when editing `crates/{ai,mock,load,monitor,report,mcp-server}/**`; also the review checklist for those crates. Layer map: rule `architecture-index`.

## Rules
- May depend on `engine` and L0–L2; `mcp-server` (and `ai` from M12C) may also depend on the L3 `mcp` crate. MUST NOT be depended on by `engine` or any lower crate, nor by another feature crate (share through `engine` or `model`). `engine` may list them as dev-dependencies only.
- Only composition roots (`app/src-tauri`, `cli`) depend on a feature crate.
- Work against the concrete `sendrook_engine::Engine` through its public facade; no port is declared between a feature crate and the engine. Shapes in use: extension trait on `Engine` keeping the old method names (`MonitorEngine`, `LoadEngine` — callers add a `use`), or a service owning its state (`Mocks`, which implements the engine's `OwnWrites` port; `AiService`).
- An optional feature is held as its concrete service at the wiring point: the app keeps `ai: Option<Arc<AiService>>` (AI off ⇒ `None`); the rest of the app works without it.
- Errors stay variants of `EngineError` (AI/Mock/Load/Monitor), so IPC codes are unchanged (AR-62). Do not add a crate-local `error.rs`/`thiserror` enum; a new failure is a new `EngineError` variant with a stable `code()`.
- Network goes through the engine's send path or `sendrook_http` (proxy, TLS, cookies apply). Never open your own client.
- Security contracts of the feature still hold: AI payload preview + secret masking (AR-131…), mock binds `127.0.0.1` (AR-132).

## Self-check
- `cargo test -p sendrook-engine --test layering`
- `cargo clippy -p sendrook-<crate> --all-targets --all-features -- -D warnings && cargo test -p sendrook-<crate>`
