---
description: "L4 engine (crates/engine/src): orchestration only; no new cross-module edges, no new RequestKind matches, no default adapters; auto-loads when editing it"
scope: "tool:edit(crates/engine/src/**), tool:write(crates/engine/src/**)"
condition: ".*"
---
# L4 engine — the send/run pipeline, nothing more

Auto-loads when editing `crates/engine/src/**`; also the review checklist for engine diffs. Layer map: rule `architecture-index`; contract: `ARCHITECTURE.md` §5 (pipeline order AR-30..34), §7 (runtime AR-50..53). How to move code out: skill `sendrook-architecture`.

Every diff MUST leave the engine's module graph no more tangled than it is.

## Rules
- The engine owns: pipeline order (script → vars → auth → cookies → protocol → post-script → history), variable resolution, OAuth2 flows, and the public async facade. Feature areas (AI, mock, load test, monitor/schedule, report) live in L5 crates (`ai`, `mock`, `load`, `monitor`, `report`) and reach the engine only through that facade; MUST NOT add feature logic back here. Their error variants stay in `EngineError` so codes are unchanged.
- MUST NOT add a new `crate::<module>` edge between top-level modules that did not have one. If module A needs B, declare a trait in A (`A/ports.rs` or the top of `A.rs`) and implement it in the module that wires them (bridge adapter, HireTrust `internal/adapter/bridge`).
- MUST NOT add a new `match request.kind` / `RequestKind::` branch in `session.rs` or `send.rs`. Protocol-specific behaviour goes behind the protocol's `ProtocolCapabilities` / `Protocol` impl.
- MUST NOT build adapters with a hidden default (`None` → construct keychain/registry/runtime inside the engine). New dependencies are required fields of `SharedOptions` (like `secret_store`, `protocols`) or constructor args; the composition root builds them.
- Exception: adapters tied to the data dir (SQLite `History`, `DirCookieFiles`) are still opened by the engine through `sendrook-storage` functions, because the data dir can move at runtime. Do not add new adapters of that kind without a port in `SharedOptions`.
- Ports the engine needs from an upper crate are declared in `crates/engine/src/ports.rs` (e.g. `OwnWrites`, implemented by `sendrook-mock`).
- MUST NOT add a mutable `static`.
- MUST NOT call `std::process::Command`/`tokio::process::Command`; spawn through `sendrook-process`.
- User-facing text: return error `code()` + typed fields; translation only where the engine itself renders a document (`oauth2` callback page).
- Test-only servers go in `sendrook-test-support`, never as a new `pub mod` here.

## Example: thin bridge instead of a cross-module call
```rust
// history needs a send summary → history declares the port …
pub trait SentRequestView { fn summary(&self, id: Id) -> Option<SendSummary>; }
// … and the wiring module implements it over send's state.
impl SentRequestView for SendState { fn summary(&self, id: Id) -> Option<SendSummary> { /* … */ } }
```

## Self-check
- `rg -n 'crate::[a-z_]+' crates/engine/src/<module>` — no edge that `git diff` shows as new
- `rg -n 'RequestKind::' crates/engine/src/session.rs crates/engine/src/send.rs | wc -l` — must not grow
- `cargo clippy -p sendrook-engine --all-targets --all-features -- -D warnings && cargo test -p sendrook-engine`
