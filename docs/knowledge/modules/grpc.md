# sendrook-grpc

gRPC client used by the engine (`crates/engine/src/grpc.rs`, `grpc/run.rs`). Library only, no Tauri, no engine types: descriptors, dynamic messages and calls over a `sendrook-http` HTTP/2 connection. Items are used through their module path (nothing re-exported). The request model (`GrpcSpec`, `GrpcSource`, `GrpcServices`, `GrpcStatus`) is in [model.md](model.md); live sessions in [../flows/live-session.md](../flows/live-session.md#grpc-call).

## How it works
- **Descriptors:** `proto::compile(files, import_paths)` compiles `.proto` files with `protox` (pure CPU; errors carry `file`/`line`/`column` relative to the root), or `reflection::fetch` asks server reflection (`grpc.reflection.v1`, then `v1alpha`). `services::services(pool)` → `Vec<GrpcServiceInfo>` sorted by service name, methods in declaration order, each tagged `GrpcMethodKind` (`unary`, `server`, `client`, `bidi`).
- **Messages:** `json::to_message(desc, text)` / `json::to_json(msg)` convert proto3 canonical JSON to and from `prost_reflect::DynamicMessage`; `skeleton::of(pool, path)` builds the example JSON of a method input (every field at its default, nested messages filled, one empty list item). `codec::DynamicCodec` frames them for `tonic`.
- **Calls:** `channel::Channel` is a tower service over `sendrook_http::h2_connect`'s `H2Conn` ([http.md](http.md#http2-connection-for-grpc)); `call::start` sends the first message, returns a `CallHandle { events, input }` and streams `CallEvent::{Headers, Message, Status, Failed}`. Dropping `input` half-closes the request stream (End stream). Messages above `MAX_MESSAGE_BYTES` (16 MiB) fail before buffering.
- **Status:** `status::from_headers` reads `grpc-status` / `grpc-message` / `grpc-status-details-bin` (trailers or trailers-only) into `GrpcStatus` (`details_json` decodes `google.rpc.Status`); `status::from_http` maps a non-200 HTTP answer; `status::local` builds `DEADLINE_EXCEEDED` when the deadline fires locally. `status::name(code)` gives the standard name.
- **Errors:** `GrpcError::code()` → stable `grpc.*` codes (`grpc.reflection_unavailable`, `grpc.proto_not_found`, `grpc.proto_invalid`, `grpc.method_not_found`, `grpc.message_invalid`, `grpc.metadata_invalid`, `grpc.message_too_large`, `grpc.compression_unsupported`, …), translated in `errors.ftl`.
- **Fixture** (feature `fixture`, tests only): `fixture::spawn(FixtureOptions)` serves `helloworld.Greeter` of `fixtures/proto/greeter.proto` with reflection, over h2c or TLS, on its own runtime, and records every call (`Fixture::calls`).

## Want to change X → touch
| Want | Change |
|---|---|
| A new descriptor source | `GrpcSource` variant (model, keep `extra`) → engine `grpc_pool` (`grpc.rs`) → `GrpcEditor` source control + `grpc-source-*` keys |
| What a call sends besides the message | engine `metadata` / `wire_request` (`grpc.rs`); the headers gRPC sets itself are `RESERVED` there (a user row of those names is dropped with a warning) |
| A new error | `GrpcError` variant + `code()` → `ERROR_CODES` in engine `error.rs` → `errors.ftl` en + vi |

## Traps
- Reflection pools are cached per request in the engine (`Engine::grpc_services`, cleared when another workspace opens); `.proto` sources are compiled again on every call.
- A cleartext `grpc://` server is reached with HTTP/2 prior knowledge; an h1-only server fails as a protocol error, not with a friendly code.
- `grpc-encoding` other than `identity` is refused (`grpc.compression_unsupported`) before any message is decoded.

## Verify
`cargo test -p sendrook-grpc --features fixture`, `cargo test -p sendrook-engine --test runner grpc_`, `cargo test -p sendrook-engine --features acceptance --test acceptance_m5a m7b::grpc_`.
