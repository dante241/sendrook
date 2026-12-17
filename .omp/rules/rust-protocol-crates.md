---
description: "L3 protocol crates (grpc, mcp, proto-*): implement the Protocol contract, never depend on each other or on engine; auto-loads when editing them"
scope: "tool:edit(crates/grpc/**), tool:write(crates/grpc/**), tool:edit(crates/mcp/**), tool:write(crates/mcp/**), tool:edit(crates/proto-*/**), tool:write(crates/proto-*/**)"
condition: ".*"
---
# L3 protocol crates — one wire protocol each

Auto-loads when editing `crates/grpc/**`, `crates/mcp/**`, `crates/proto-*/**`; also the review checklist for those crates and for any new protocol. Layer map: rule `architecture-index`. Pattern: TablePro `DatabaseDriver` + `DriverCapabilities` + `DriverRegistry` (core/ARCHITECTURE.md, "Driver layer").

## Rules
- Depend on `model`, `http` (transport, TLS, proxy) and `script` only. MUST NOT depend on another protocol crate, on `engine`, on `storage`, or on a feature crate.
- Implement the `Protocol` trait from `sendrook_model::protocol_api` and describe yourself through `ProtocolCapabilities` (send / receive / stream / reconnect …). The engine reaches you only through `ProtocolRegistry`; registration happens in `sendrook_platform::protocols::registry()`, which the composition roots call.
- Adding a protocol MUST NOT require editing `engine`'s `session.rs`/`send.rs` or another protocol. If it does, the contract in `model` is missing a capability — extend the contract, not the engine `match`.
- A protocol becomes its own crate only when it brings its own heavy dependency (`tonic`, `rumqttc`). Protocols sharing a stack (WebSocket, SSE, Socket.IO, GraphQL-WS over tungstenite/hyper) share `proto-realtime`.
- Ports the protocol needs from outside (history sink, cookie jar, trust check, script host) are traits declared in this crate's `ports.rs`; the engine bridges them.
- Cancellation via `CancellationToken`; streaming via `tokio::mpsc` (AR-34, AR-52). Never poll.
- Errors: a `Protocol` impl returns `sendrook_model::protocol_api::ProtocolError` (stable code + args, e.g. `mqtt.connack_timeout`); no public error type of its own. A `pub(crate)` enum that converts into `ProtocolError` is fine (`proto-mqtt` `error.rs`). `grpc`/`mcp`, still called directly by the engine, keep their `thiserror` enum + `code()` until they move behind `Protocol`.

## Anti-pattern
```rust
// in crates/grpc: reaching into the engine's history to record a call
use sendrook_engine::history::HistoryStore; // upward edge; layering.rs fails
```
Declare `trait CallLog` in `crates/grpc/src/ports.rs`; the engine implements it over its history.

## Self-check
- `cargo metadata --no-deps --format-version 1 | jq -r '.packages[]|select(.name=="sendrook-<crate>")|.dependencies[].name' | rg sendrook`
- `cargo test -p sendrook-engine --test layering`
