---
description: "L2 infra crates (http, storage, workspace, script, git, plugin, process): implement ports, no upward deps, no global state; auto-loads when editing them"
scope: "tool:edit(crates/http/**), tool:write(crates/http/**), tool:edit(crates/storage/**), tool:write(crates/storage/**), tool:edit(crates/workspace/**), tool:write(crates/workspace/**), tool:edit(crates/script/**), tool:write(crates/script/**), tool:edit(crates/git/**), tool:write(crates/git/**), tool:edit(crates/plugin/**), tool:write(crates/plugin/**), tool:edit(crates/process/**), tool:write(crates/process/**)"
condition: ".*"
---
# L2 infra crates — IO behind a small API

Auto-loads when editing `crates/{http,storage,workspace,script,git,plugin,process}/**`; also the review checklist for those crates. Layer map: rule `architecture-index`; contract: `ARCHITECTURE.md` §2, §6, §7, AR-23, AR-40..44, AR-51, AR-80.

## Rules
- Depend on `model` and L1 crates only (plus the edges `allowed()` already lists, e.g. `http → auth`). MUST NOT depend on `engine`, a protocol crate, or a feature crate.
- An infra crate knows no product feature: no `RequestKind` branching, no history/monitor/AI concepts in `http`, `process`, `workspace`.
- `storage` (history SQLite, run records, saved cookie jars, data-folder move, secret-store ports) declares the ports `SecretStore`/`SecretStores`, `HistoryStore`, `CookieFiles`, `DataDirFs` its consumers use, with their file/SQLite implementations. The OS keychain and age-file stores belong to `platform`, not here.
- `process` is the only non-test code allowed to call `std::process::Command` / `tokio::process::Command`; everyone else spawns through it. `process` returns `io::Error` and has no ports.
- Ports an infra crate needs from outside go in its `src/ports.rs` (e.g. `git` `GitSpawner`).
- No mutable `static` caches: put the cache in a struct the composition root owns and pass it in.
- File writes are atomic (temp in same dir → fsync → rename) and deterministic (AR-22, AR-23).
- Errors: `thiserror` enum + stable `code()` (`storage` keeps its own `StoreError`/`SecretError` with `code()`; `process` uses `io::Error`); `anyhow` forbidden here (AR-70).

## Example: a port implemented here, declared by its consumer
```rust
// crates/storage/src/history_store.rs — the port the engine consumes
pub trait HistoryStore: Send + Sync {
    fn insert(&self, entry: NewEntry, limits: &HistorySettings, now_ms: i64)
        -> Result<HistorySummary, StoreError>;
    // …
}
```
The SQLite `History` implements it; the engine holds `Arc<dyn HistoryStore>`. Never move a consumer-declared trait into the adapter that implements it.

## Self-check
- `rg -n 'process::Command' crates/<crate>/src` (must be empty outside `process`)
- `rg -n 'static .*(Mutex|RwLock|Atomic|OnceLock<.*Mutex|HashMap)' crates/<crate>/src`
- `cargo test -p sendrook-engine --test layering`
