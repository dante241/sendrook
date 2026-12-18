# sendrook-platform (OS seams)

`crates/platform`, layer L6a: per-OS implementations that the composition roots (app, CLI) build and hand to the libraries. Depends on `sendrook-model`, `sendrook-storage` (the secret ports it implements), `sendrook-process` (login shell), `sendrook-proto-mqtt` (protocol registry); `age`, `keyring-core` + one native keyring store per OS (`apple-native-keyring-store`, `windows-native-keyring-store`, `zbus-secret-service-keyring-store`). Only `app/src-tauri` and `crates/cli` depend on it (engine only as a dev-dependency). Rules: ARCHITECTURE.md AR-06 (composition root), AR-08 (process / shell `PATH`); seam table in ARCHITECTURE.md.

## Modules
| File | Owns |
|---|---|
| `secrets.rs` (`pub mod secrets`) | `KeyringStore` (service `sendrook`, entry user = `sendrook_storage::secret_key`; never the process-global keyring-core store), `keychain()` (the OS keychain, or an always-unavailable store), `AgeFileStore` (scrypt passphrase, JSON object plaintext never on disk, temp file + rename), `FallbackStore` (OS store, else the age file at `<root>/.sendrook/secrets.age`, `Locked` until `unlock`), `PlatformSecretStores` (`SecretStores`: one `FallbackStore` per root, kept for the instance so an unlock lasts; `new()` over `keychain`; private `with_os` used by `stores_for_mode`), `stores_for_mode(mode, passphrase, os)` (CLI `SENDROOK_SECRET_STORE`: `none`, `file`, `os`/unset) |
| `shell.rs` (`pub mod shell`) | `ShellPath` (`new() -> Arc`, `prefetch` on a background thread, `get` waits for what is left; `None` = process `PATH` when the shell is missing/fails/takes > 3 s, and on Windows) over `sendrook_process::login_shell_path($SHELL)` |
| `protocols.rs` (`pub mod protocols`) | `registry()` → `ProtocolRegistry` with every protocol crate (today `MqttProtocol`) |

Ports live where they are needed (`SecretStore`, `SecretStores`, `MemoryStore`, `UnavailableStore`, `OneStore` in `sendrook-storage`; `Protocol` / `ProtocolRegistry` in `sendrook_model::protocol_api`); this crate only implements or assembles them. `lib.rs` re-exports `SecretStore`, `SecretStores` and `UnavailableStore` so the roots need no `sendrook-storage` dependency.

## Wiring in the roots
- App (`app/src-tauri/src/lib.rs` `app_state`): `SharedOptions { command_path_fn: Some(move || shell.get()), protocols: protocols::registry(), ..SharedOptions::new(Arc::new(PlatformSecretStores::new())) }`; `ShellPath::new()` + `prefetch()` in `run`.
- CLI (`crates/cli/src/main.rs`): `cli_engine` (send, run, load, mock) takes `secret_options()` = `stores_for_mode(&mode, passphrase, Arc::new(keychain))` (`SENDROOK_SECRET_STORE`, `SENDROOK_SECRETS_PASSPHRASE`) + `protocols::registry()`; `export` and `init` use `SharedOptions::new(Arc::new(PlatformSecretStores::new()))` + `protocols::registry()`.
- MCP server token (one machine key, not per workspace): the app passes `McpAppOptions::new(keychain())`; `sendrook mcp` reads it from `keychain()`, or `UnavailableStore` when `SENDROOK_SECRET_STORE=none`.

## Want to change X → touch
| Want | Change |
|---|---|
| New protocol crate | `registry()` in `protocols.rs` + the crate as a dependency here (both roots pick it up); recipe: skill `sendrook-architecture` §4 |
| New OS seam (store, notifier, path lookup) | port in the crate that needs it → impl here → built in both roots |
| New secret store mode | `stores_for_mode` + its unit tests (`secrets/tests.rs`) + CLI docs |

## Traps
- Tests never use `PlatformSecretStores::new()` (real keychain): engine/CLI/app tests pass `sendrook_test_support::memory_stores()`; the platform's own tests use fake OS stores.
- `SharedOptions::new` leaves `protocols` empty: a root that forgets `protocols::registry()` answers `send.kind_unsupported` for MQTT.
- A keychain that fails for now is not "no keychain": only `Unavailable` falls back to the age file.

## Verify
`cargo test -p sendrook-platform` (`secrets/tests.rs`, `shell/tests.rs`, `rc_file_tests`).
