# sendrook-test-support (test fixtures)

`crates/test-support`, layer `dev`: fixture servers and helpers shared by the test binaries of engine, CLI, app, mock. It is a **dev-dependency only** (`layering/arch.rs` `LAYERS` = `dev`; no crate lists it under `[dependencies]`). Depends on `sendrook-model`, `sendrook-soap` (feature `fixture`: the currency WSDL), `sendrook-storage` (secret ports for `memory_stores`), and the server-side stack the libraries must not carry: `hyper` `server`, `hyper-util`, `http-body-util`, `tokio-tungstenite` `handshake`, `tokio-rustls`, `rcgen`, `rumqttc`, `wat`, `tracing`. Rule: `rule://rust-tests` (no new test binaries; this crate is where shared fixtures go).

## Modules
| Module | Owns |
|---|---|
| `lib.rs` | `memory_stores()` (one fresh `MemoryStore` behind `OneStore` for every root: what tests pass to `SharedOptions::new`), the shared `Server` (thread + own runtime, `127.0.0.1` listener, optional TLS for `localhost`, recorded handshakes / text frames / closes, `kill` / `restart` on the same port), `RecordedHandshake` |
| `sio` | Socket.IO (Engine.IO 4) server: `SioOptions`, `SioFixture`, `spawn`, `handshakes` |
| `graphql_ws` | graphql-transport-ws + legacy graphql-ws server: `GqlOptions`, `GqlFixture`, `spawn` |
| `mqtt` | MQTT 3.1.1 / 5 broker over TCP, TLS or WebSocket: records every `MqttRecord` packet, retained store, subscriptions per client id, wills; `MqttOptions`, `MqttFixture` (`publish`, `server_disconnect`, `kill` / `restart` keeping both stores), `spawn` |
| `soap` | SOAP server: serves the currency WSDL of `sendrook_soap::fixture` and answers `POST /currency.asmx`; one request per connection, optional TLS and Basic, every `RecordedRequest` kept; `SoapOptions`, `SoapFixture`, `spawn` |
| `ai` | fake AI provider (Anthropic, OpenAI-compatible, Ollama wires; model lists, errors, stalls, redirects: `FakeProvider`, `FakeScript`, `FakeFormat`, `Stall`, `Captured`; scripted replies `FakeScript.replies: VecDeque<FakeReply>`, `FakeReply::{Text, Tools}`, and a tool-history check that answers 400 `invalid tool history` on a malformed history), an echo server, a 502 recorder, a closed port |
| `plugins` | `plugin_wasm(name, vars)`: the `.wat` modules of `crates/plugin/tests/fixtures/` compiled after their `__KEY__` placeholders are filled |
| `trace` | one global `tracing` subscriber per test binary into one buffer; `mark()` / `since(mark)` so parallel tests read only their own lines |

## Want to change X → touch
| Want | Change |
|---|---|
| A fixture several test binaries need | a module here (not a copy per binary, not `crates/engine/src`) |
| A fixture only one binary needs | that binary's `support.rs` / `common.rs` |
| A new server dependency for tests | `[dependencies]` here; never in a library crate (`layering.rs` `only_the_mock_has_a_normal_hyper_dependency_with_server` allows hyper `server` only in `sendrook-mock` and here) |

## Traps
- Fixture servers panic on setup failure by design (crate-level `allow(clippy::unwrap_used, …)`); never call them from non-test code.
- `plugins.rs` embeds the `.wat` files with `include_str!("../../plugin/tests/fixtures/…")`, relative to `crates/test-support/src/`: moving either side means fixing these paths.
- `trace` installs one global subscriber: a test binary that installs its own will not see `trace::since` output.
- The MQTT broker uses rumqttc only for its packet codec; the `clippy.toml` `disallowed-types` ban on rumqttc clients / event loops applies here too.
- A dev-dependency on this crate is the only allowed edge: `layering/arch.rs` fails on any normal or build dependency on `sendrook-test-support`.

## Verify
`cargo test -p sendrook-test-support` (fixture self-tests in `src/tests.rs`, `soap/tests.rs`, `mqtt/tests.rs`).
