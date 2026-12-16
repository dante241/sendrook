---
description: "L0/L1 pure crates (model, template, auth, import, spec, i18n, soap): no IO, no async; auto-loads when editing them"
scope: "tool:edit(crates/model/**), tool:write(crates/model/**), tool:edit(crates/template/**), tool:write(crates/template/**), tool:edit(crates/auth/**), tool:write(crates/auth/**), tool:edit(crates/import/**), tool:write(crates/import/**), tool:edit(crates/spec/**), tool:write(crates/spec/**), tool:edit(crates/i18n/**), tool:write(crates/i18n/**), tool:edit(crates/soap/**), tool:write(crates/soap/**)"
condition: ".*"
---
# L0/L1 pure crates — input → output, nothing else

Auto-loads when editing `crates/{model,template,auth,import,spec,i18n,soap}/**`; also the review checklist for those crates. Layer map: rule `architecture-index`; contract: `ARCHITECTURE.md` AR-02, AR-12, AR-13, AR-91.

## Rules
- MUST NOT do IO: no `std::fs`, `std::net`, `std::process`, env reads, `tokio`, threads, clocks or randomness. Time, nonce, entropy and file bytes are parameters (`FORBIDDEN_IN_PURE` in `layering.rs` fails the build on `tokio`).
- `model` depends on no `sendrook-*` crate. L1 crates depend on `model` only, unless `allowed()` lists the edge with a reason.
- Shared contracts live in `model`: domain types, ids, error codes, and (when introduced) the `Protocol` trait + `ProtocolCapabilities`. A type two outer crates both need moves here instead of one outer crate importing the other.
- Enums are tagged (`#[serde(tag = "type")]`), never untagged; models keep unknown fields (`#[serde(flatten)] extra`).
- Importers are pure `parse(bytes) -> Result<Imported, ImportError>`; anything not mapped becomes a located warning, never a silent drop.
- Errors: `thiserror` enum + stable `code()`; no `unwrap`/`expect`/`panic!` outside tests.

## Anti-pattern
```rust
// in crates/auth: reads the clock itself → untestable, breaks AR-02
let ts = std::time::SystemTime::now();
```
Take `now: SystemTime` (or `i64` ms) as an argument; the caller in engine supplies it.

## Self-check
- `rg -n 'std::(fs|net|process|env)|tokio|SystemTime::now|thread::spawn' crates/<crate>/src`
- `cargo test -p sendrook-engine --test layering`
