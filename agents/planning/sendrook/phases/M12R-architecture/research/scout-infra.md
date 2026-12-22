I couldn't save the report to `agents/planning/sendrook/phases/M12R-architecture/research/scout-infra.md`: this session had no write or shell tool. The full report is below so you can save it as is. Because there was no shell, none of the `codegraph`, `lsp` or `rg` commands the brief asks for were run. Everything comes from grep, read and the clippy docs, and file-level counts come from paged grep, not `rg -c`.

**Summary**
- **Process spawns:** there are 6 non-test `Command::new` sites, not the 5 the brief names. The sixth is a second call in `shell_path.rs` that runs the external `kill` command. A process-wide `SPAWN` lock (`transform.rs:47`) is shared by the jq worker and MCP spawns.
- **Clippy:** the root `clippy.toml` applies to every crate. There is no `allow-*-in-tests` option for `disallowed_methods`, so tests need explicit `#![allow]` attributes. The `tokio::process::Command::new` entry needs `allow-invalid = true`, because that path doesn't exist in crates where tokio's `process` feature is off.
- **`git` → `process` dependency:** the brief allows it (only L3→L3 is banned). But if `process` pulls tokio, two existing tests fail: `ac02_a` (exact `{model}`) and `acceptance_m1::ac23_a_pure_crates_have_no_tokio`, which reads the feature-unified graph. You can either inject a port into git (no test changes), or make that change a Key Decision.
- **Mutable statics:** 6 in prod code, plus 2 in the fixture that S1 moves out, plus 4 write-once `OnceLock`s. Two can't become struct fields without a behaviour risk: `SPAWN` (file-descriptor leaks are process-wide) and `Id::monotonic NEXT`. I propose `SPAWN` as the single allowlisted static, in `sendrook-process`.
- **Secrets:** the default store is per workspace root and cached per process, so the required field has to be a per-root provider, not a single store. There are 5 prod construction sites. If `SharedOptions` stops being `Default`, about 88 test files with `SharedOptions` literals and about 75 `Engine::new()` calls in about 37 files change too.
- **Shell PATH:** the new AR-03 doesn't let app depend on L2 `process`. I propose starting `sendrook-platform` in S2 with the login-shell PATH code.

---

# scout-infra — M12R (S2 process, S3 storage/platform/statics)

## 1. `std::process::Command` / `tokio::process::Command` in non-test code

| # | Site | Crate | Runs | Sync/async | stdio | env | kill / group | Lock |
|---|---|---|---|---|---|---|---|---|
| P1 | `crates/engine/src/git.rs:176` `available()` | engine | `<program> --version` → `.output()` success | sync | output(): stdin null, out/err piped | inherited | none | – |
| P2 | `crates/engine/src/git.rs:272` `run_git()` (used by `init_repo`/`first_commit` = New Workspace `git init/add/commit`) | engine | `program args` in `dir` → `.output()` | sync | output() | `env_remove(REMOVED_ENV)` → `envs(FIXED_ENV)` → `envs(env)`; PATH inherited | none | – |
| P3 | `crates/engine/src/transform.rs:622` `jq()` | engine | `current_exe` / `SharedOptions.transform_worker` + `--sendrook-transform-worker` | sync spawn + 3 threads (stdin writer, stdout/err readers) + `try_wait` poll | all piped | `env_clear()` | `child.kill()` + `wait()` on cancel / deadline; no group | `SPAWN` |
| P4 | `crates/engine/src/mcp/process.rs:57` `spawn()` | engine | MCP stdio server `argv` in `cwd` | **tokio** `Child`, `kill_on_drop(true)` | all piped | `env_clear` → `PATH` = arg or parent's → `KEPT` (unix 4 / windows 12 vars) → request env | unix `process_group(0)`; `stop()`: SIGTERM, then SIGKILL to the group via `libc::killpg` (`group_alive` = `killpg(pgid, 0)`); windows `start_kill` | `SPAWN` |
| P5 | `crates/git/src/cli.rs:99` `Cli::command()` (callers: `available` `:89`, `exec` `:153`) | git | `git …` (status/commit/fetch/pull/push/switch/merge/rm…) | sync spawn + 2 drain threads + `try_wait` poll, `cancel: &AtomicBool` | stdin null; `exec`: out/err piped; `available`: out/err null | `PATH` = `Cli.path` → `env_remove(REMOVED_ENV)` → `FIXED_ENV` → `env` | unix `pre_exec(setsid)` (`detach` `:351`); `kill()` `:373` = `libc::kill(-pid, SIGKILL)` + `wait`; windows `CREATE_NO_WINDOW` + `child.kill` | – |
| P6a | `app/src-tauri/src/shell_path.rs:41` `path_of()` | app | `$SHELL -ilc 'printf %s "$PATH"'` | sync spawn + reader thread + `try_wait` poll, 3 s deadline | stdin null, stdout piped, stderr null | inherited | `process_group(0)` | – |
| P6b | `app/src-tauri/src/shell_path.rs:77` | app | external `kill -KILL -- -<pgid>` on timeout | sync `.status()` | inherited | inherited | – | – |

- `tokio::process` types without `::new`: `crates/mcp/src/stdio.rs:5` uses `ChildStdin`, `ChildStdout` and `ChildStderr` (type use only, allowed).
- `crates/engine/src/transform.rs:168` calls `std::process::exit`. That is not a spawn and is out of scope.
- `SPAWN` (`transform.rs:47`, `pub(crate) static SPAWN: Mutex<()>`) is taken by P3 and P4 only. Git spawns don't take it. Its reason: on macOS, std creates pipes without atomic close-on-exec, so a child spawned at the same moment could inherit another job's pipe. That makes it a **process-wide** invariant.
- `shell_path.rs` PATH logic:
  - `static PATH: OnceLock<Option<String>>` (`:7`).
  - `prefetch()` starts a thread at app start (`lib.rs:560`).
  - `command_path()` is handed to the engine as `SharedOptions.command_path_fn` (`lib.rs:514`).
  - The engine calls it at MCP spawn (`mcp.rs:571`) and in git's PATH lookup (`git.rs` `program_in`/`find`: a pure lookup over PATH with no spawn).
  - The answer is the last line of what the shell prints. Reading stops when the shell exits, not when stdout closes. On timeout the whole process group is killed. Windows returns `None`.
- In-tree test spawns (allowed, but they need allow attributes):
  - **About 26 integration-test crate roots** across `engine/tests`, `cli/tests`, `app/src-tauri/tests`, `model/tests`, `i18n/tests`, `import/tests`, `script/tests`, `auth/tests`.
  - **5 `#[cfg(test)]` modules in `src`:** `engine/src/git.rs` tests (`:302`), `git/src/{cli,read,status}/tests.rs` plus `git/src/testkit.rs` (behind `#[cfg(test)]` at `lib.rs:10`), and `mcp/src/{client,fixture,stdio}/tests.rs`.

### Proposed `sendrook-process` (L2; deps `libc` [unix], `tokio` with feature `process`; no `sendrook-*` deps)

```rust
// lib.rs — the only crate where Command::new appears (#![allow(clippy::disallowed_methods)])
pub enum Io { Null, Piped, Inherit }
pub enum EnvOp { Clear, Remove(OsString), Set(OsString, OsString) } // applied in order: keeps each site's exact order
pub enum Group { Inherit, NewGroup /* unix process_group(0) */, NewSession /* unix setsid; win CREATE_NO_WINDOW */ }
pub struct Spec {
    pub program: OsString, pub args: Vec<OsString>, pub cwd: Option<PathBuf>,
    pub env: Vec<EnvOp>, pub stdin: Io, pub stdout: Io, pub stderr: Io, pub group: Group,
    pub serialized: bool, // hold SPAWN_LOCK while spawning (P3, P4)
}
impl Spec { pub fn new(program: impl Into<OsString>) -> Spec; /* + chaining setters */ }

pub fn output(spec: &Spec) -> io::Result<std::process::Output>;        // P1, P2 (Command::output semantics)
pub fn status(spec: &Spec) -> io::Result<std::process::ExitStatus>;    // P5 available
pub fn spawn(spec: &Spec) -> io::Result<std::process::Child>;          // P3, P5 exec, P6a
pub fn spawn_async(spec: &Spec, kill_on_drop: bool) -> io::Result<tokio::process::Child>; // P4
pub fn kill_tree(child: &mut std::process::Child);   // P5 kill(): unix kill(-pid,SIGKILL)+wait; win kill+wait
pub enum Signal { Term, Kill }
pub fn signal_group(pgid: u32, sig: Signal);         // P4 (unix killpg; win: caller start_kill)
pub fn group_alive(pgid: u32) -> bool;               // P4
pub fn login_shell_path(shell: &OsStr, timeout: Duration) -> Option<String>; // P6a+P6b body of shell_path::path_of
pub fn find_in_path(name: &str, path: &str) -> Option<PathBuf>; // optional: engine git.rs `find`
```

- `SPAWN_LOCK` becomes a private `static Mutex<()>` inside `process`. It is the one allowlisted static (see §2).
- To keep P6b byte-identical, `login_shell_path` keeps the external `kill` command. Switching to `kill_tree` (libc) would be equivalent, but it is a mechanism change, so it belongs in its own commit.
- `tokio` as a hard dependency of `process` affects git (see §5).

### `clippy.toml` (root file, picked up by every member)

Clippy looks for `clippy.toml` in `CARGO_MANIFEST_DIR` and walks up to the root. No crate has its own `clippy.toml`, and the existing `rumqttc` `disallowed-types` already depends on this. Source: https://doc.rust-lang.org/clippy/configuration.html

```toml
disallowed-methods = [
  { path = "std::process::Command::new", reason = "spawn through sendrook-process" },
  { path = "tokio::process::Command::new", reason = "spawn through sendrook-process", allow-invalid = true },
]
```

- **`allow-invalid = true`:** the path doesn't resolve in crates where tokio's `process` feature is off. The documented behaviour is otherwise "emitting an error" (https://doc.rust-lang.org/clippy/lint_configuration.html#disallowed-methods).
- **No in-tests option:** clippy only has `allow-{unwrap,expect,panic,dbg,print,indexing-slicing,useless-vec,large-stack-frames}-in-tests`. Exemptions have to be attributes:
  - `crates/process/src/lib.rs`: `#![allow(clippy::disallowed_methods)]`.
  - Unit tests in `src` (engine, git, mcp lib.rs): `#![cfg_attr(test, allow(clippy::disallowed_methods))]`. `--all-targets` also builds the lib **without** `cfg(test)`, so prod code is still linted.
  - Each integration-test crate root (about 26 files: top-level `tests/*.rs` and `tests/*/main.rs` that reach a spawn): `#![allow(clippy::disallowed_methods)]`.
  - Alternative: point the tests at `sendrook_process` (dev-dep). That's more churn and I don't recommend it.
- `assert_cmd::Command::cargo_bin` calls std `Command::new` inside the external crate, so clippy doesn't lint it.
- `Command::from(std)` for tokio isn't covered by the `new` entry. It isn't used anywhere in prod.

## 2. Mutable statics in non-test code

| Site | Static | Purpose | Proposed owner | Callers affected |
|---|---|---|---|---|
| `engine/src/secrets.rs:344` | `STORES: OnceLock<Mutex<HashMap<PathBuf, Arc<dyn SecretStore>>>>` (inside `default_store`) | one `FallbackStore` per root for the process (an unlock lasts until exit) | field `stores: Mutex<HashMap<…>>` of `PlatformSecretStores` (platform), see §3 | `Engine::secret_store` `secrets.rs:446` (1); about 20 internal callers unchanged |
| `http/src/tls.rs:280` | `CONFIGS: LazyLock<Mutex<HashMap<ConfigKey, Arc<ClientConfig>>>>` | rustls `ClientConfig` cache, max 32 | see §4 | `tls::config` `:286` (2 uses) |
| `engine/src/undo.rs:23` | `NEXT_ID: AtomicU32` | undo handle unique across sessions | see §4 | `UndoStack::push` `:200` |
| `engine/src/transform.rs:47` | `SPAWN: Mutex<()>` | serialize spawns (fd inheritance) | `sendrook-process` private static; **allowlist** (per-engine would lose cross-engine serialization in parallel tests, which means flakes) | P3 `:621`, P4 `mcp/process.rs:85` |
| `model/src/lib.rs:224` | `NEXT: Mutex<ulid::Generator>` in `Id::monotonic()` (feature `gen`) | ids strictly increasing per process | **A:** `pub struct MonotonicIds(Mutex<Generator>)` in model, held as a field of `EngineShared`, callers `shared.ids.next()`; **B:** allowlist | 3: `engine/src/monitor.rs:100`, `send.rs:769`, `history/runs.rs:44` |
| `workspace/src/lib.rs:1290` | `thread_local! FAIL_AFTER: Cell<Option<usize>>` | test hook `fail_after_writes` (`#[doc(hidden)] pub`) | gate hook and counter behind `#[cfg(any(test, feature = "fault-injection"))]`; engine adds `sendrook-workspace = { features = ["fault-injection"] }` as a dev-dep | 4 `count_write` calls (`:572,:644,:1321,:1496`); users: `workspace/tests/{examples,save_faults,vars}.rs`, `engine/tests/acceptance_m1/workspace.rs`, `acceptance_m3/storage.rs` |
| `engine/src/fixture/trace.rs:9,53` | `TRACED: Mutex<String>`, `INSTALL: Once` | fixture tracing | moves with S1 to `sendrook-test-support` (dev-only, the scanner skips it) | – |

- **Write-once `OnceLock`s:** `app/src-tauri/src/shell_path.rs:7` `PATH`, and `startup.rs:7,9` `STARTED`/`STARTUP_MS`.
  - The rule as worded doesn't ban them, since they aren't mutable containers.
  - If you want them gone: `PATH` becomes an `Arc<OnceLock<Option<String>>>` captured by the `command_path_fn` closure and the prefetch thread (`lib.rs:514,560`).
  - The startup statics would need an `AppState` field. They are read at `commands/app.rs:72`.
- **Read-only (allowed): 6** — `engine/leaks.rs:48`, `themes.rs:201`, `vars.rs:241`, `ai/context.rs:37`, `themes/parse.rs:22`, `spec/schema.rs:78`.
- Instance atomics (`AtomicU64::new` inside struct constructors) are fields, not statics, so they're fine.

### Mutable-static scan proposed for `layering.rs`

1. Walk `crates/*/src/**/*.rs` and `app/src-tauri/src/**/*.rs`.
2. Skip:
   - files named `tests.rs` or `testkit.rs`, and anything under `/tests/`;
   - the crates `sendrook-test-support` and `sendrook-process` (the latter via the allowlist);
   - `engine/src/fixture/**` until S1.
3. Strip test regions. Whenever a line is `#[cfg(test)]` or `#[cfg(all(test…))]` and the next item line opens `mod … {`, drop everything up to the matching `}` by brace depth (rustfmt'd code, so this is reliable). `mod tests;` declarations point at `tests.rs`, which step 2 already skips.
4. Join each `static` item up to its `=`. Flag it when it matches `^\s*(pub(\(…\))?\s+)?static\s+(mut\s+)?[A-Z0-9_]+\s*:` and its type text contains `Mutex`, `RwLock`, `Atomic`, `Cell<`, `RefCell` or `UnsafeCell`. Also flag `static mut`, and any line containing `thread_local!`.
5. `ALLOWED_STATICS: &[(&str, &str, &str)]` holds (path, name, reason), at least `("crates/process/src/lib.rs", "SPAWN_LOCK", "fd inheritance is process-wide")`. Fail on any hit not in the allowlist, and also on any **stale** allowlist entry.
6. Add a tampered-input unit test of the scanner over an inline string, following the existing `tampered()` style.

## 3. Secret store wiring

- **`secrets.rs` layout:**
  - `SecretError` `:20`; `trait SecretStore` `:43` (`get/set/delete/unlock/in_workspace_only`).
  - `MemoryStore` `:60`, `UnavailableStore` `:95`, `AgeFileStore` `:117` (age), `FallbackStore::new(os, age_path)` `:202,:209`.
  - `KeyringStore::new` `:263,:268`; `os_store` `:280-305`, one per `cfg`; `keyring_error` `:307`.
  - `default_store(root)` `:343` → `FallbackStore(KeyringStore | UnavailableStore, root/.sendrook/secrets.age)`, cached in `STORES` per root.
  - `Engine::secret_store(&self, root)` `:446`: injected store if set, else `default_store(root)`. It has **about 20 internal callers** (ai, config ×3, import, leaks, network, oauth2 ×4, scripts, secrets ×5, vars, workspaces), all keyed by `root`.
  - All of these are re-exported at `engine/src/lib.rs:91-94`.
- **`SharedOptions`** (`lib.rs:116`, `Default` `:176`): the field is `secret_store: Option<Arc<dyn SecretStore>>` (`:128`), not `secrets`. `Engine::new()` (`lib.rs:487`) is `EngineShared::new(SharedOptions::default())`.
- **Prod construction sites (5):**
  1. `app/src-tauri/src/lib.rs:510` (`app_state`): no store, so it gets the per-root default.
  2. `crates/cli/src/main.rs:387` `import`: `secret_options` may return `None`.
  3. `:481` `export`: `Engine::new()`, so the default.
  4. `:528` `init`: `EngineShared::new`, default.
  5. `:585` `cli_engine` (send/run), `secret_options`.
  - The CLI's `secret_store()` `:772` returns `None`, meaning the engine default, only when the mode is `os`/unset **and** a passphrase is given. The CLI knows the root, so it can build `FallbackStore::new(keychain(), workspace_root(file)/.sendrook/secrets.age)` itself (same behaviour, minus the process cache, which a single-root CLI doesn't need).
- **Test sites:** about 88 files contain `SharedOptions {` or `SharedOptions::default()` (engine/tests, cli/tests, app/tests, `engine/src/mock.rs:259`, which is `cfg(test)`). About 75 `Engine::new()` calls sit in about 37 files: cli src 1, cli tests about 16, engine `src/send.rs` tests 2, engine/tests about 53+ (`ops.rs` alone is at least 10, which is where grep's cap cut off), app tests 3.
  - Many tests inject `MemoryStore`, `LockedStore` or `SpyStore` through shared `opts()`/`options()` helpers (one per `acceptance_*` support module, about 20).
  - [INFERENCE] Tests that use `Engine::new()` and never touch secrets currently reach the real keychain only if they read a secret.
- **Port shape** (because the default is per-root):
  - `storage`: `pub trait SecretStores: Send + Sync { fn for_root(&self, root: &Path) -> Arc<dyn SecretStore>; }` plus `pub struct OneStore(pub Arc<dyn SecretStore>)` (today's `Some(store)` semantics).
  - `platform`: `pub struct PlatformSecretStores { stores: Mutex<HashMap<PathBuf, Arc<dyn SecretStore>>> }` (today's `default_store` and `STORES`).
  - `SharedOptions.secret_store: Arc<dyn SecretStores>`.
- **What "required" costs:**
  - **(a)** Remove `impl Default` and add `SharedOptions::new(secrets)`: every site changes. That's 5 prod, about 88 files of `..SharedOptions::default()` (mechanical replace), and `Engine::new()` either takes `secrets` or moves to test-support (about 75 calls). `engine/tests/acceptance_m5a/m11b/runtime.rs:166` asserts `SharedOptions::default().plugin_limits` and would change too.
  - **(b)** Keep `Default` with `OneStore(UnavailableStore)`: only 5 prod sites change. It's weaker, because a forgotten wire would silently lose secrets.
  - Recommendation: (a) with helpers in `sendrook-test-support` (`test_options()`, `test_engine()`), so most test edits are a one-token swap.
- **Platform-specific deps in `crates/engine/Cargo.toml`:**
  - `[target.'cfg(target_os = "macos")'] apple-native-keyring-store` (workspace feature `keychain`).
  - `[target.'cfg(windows)'] windows-native-keyring-store`.
  - `[target.'cfg(target_os = "linux")'] zbus-secret-service-keyring-store` (feature `crypto-rust`).
  - `keyring-core` and `age` are on every target.
  - `[target.'cfg(unix)'] libc` stays in engine (watch, import walk, plugins).
  - Moves: `keyring-core` and the 3 OS stores go to `platform`; `age` goes to `storage`.

## 4. `CONFIGS` and `NEXT_ID`

- **`http/tls.rs:280` `CONFIGS`:**
  - Only `tls::config()` (`:286`) uses it, via `handshake()` `:36`, which is reached from `connect.rs:82` with `opts: &SendOptions`. grpc, mcp, ws and mqtt all go through `SendOptions`.
  - Proposal: `pub struct TlsConfigs(Mutex<HashMap<ConfigKey, Arc<ClientConfig>>>)` with `Default`, plus `SendOptions.tls: Arc<TlsConfigs>`. `SendOptions` is `#[derive(Clone, Default)]` (`lib.rs:72`), so a default gives a fresh cache. `config()` takes `&TlsConfigs`. The manual `Debug` `:92` can skip the field.
  - Lifetime owner: `EngineShared` (new field `tls: Arc<sendrook_http::TlsConfigs>`). The only prod constructor is `engine/src/network.rs:42` `send_options` (`..SendOptions::default()`), which sets `tls: Arc::clone(&engine.shared.tls)`.
  - About 40 `SendOptions {…}` literals in tests all use `..Default`, so no test edits.
  - Effect: one cache per process becomes one per `EngineShared`. App and CLI have one each, so nothing changes there; tests only lose the reuse between engines (a perf difference, not behaviour).
- **`engine/undo.rs:23` `NEXT_ID`:**
  - `UndoStack` (`:196`) belongs to a `Session` (`lib.rs:396`, built in `Session::new` `:443`, 6 callers). Ids must stay unique **across sessions**, so the owner must outlive sessions: an `EngineShared` field `undo_ids: AtomicU32`, which is per process in the app and shared by all windows.
  - Change: `UndoStack::push(&mut self, ids: &AtomicU32, entry)`, with 4 callers: `config.rs:605`, `examples.rs:282`, `ops.rs:697`, `spec_sync.rs:224`. Each one passes `&self.shared.undo_ids`.

## 5. Git and the `git` → `process` dependency

- **`crates/git/src/cli.rs`:**
  - `Cli { program, path, env }`, built in engine at `git.rs:150` (`cli()`); one prod construction site.
  - Spawns: `command()` `:98`, `available()` `:89` (status, null stdio), `exec()` `:153` (setsid, piped, drains, cancel poll, `kill_tree`).
  - `pub const FIXED_ENV/REMOVED_ENV` `:18,:28` are also used by engine `run_git`.
  - `libc` calls: `setsid` `:356`, `kill(-pid)` `:378`.
- **`engine/src/git.rs`:** P1 and P2 (§1). P2 duplicates `Cli::command` but differs: no PATH, no stdin null, no setsid. They must stay separate specs.
- **Rules:** brief AR-01 says dependencies go inward only and bans only L3↔L3 edges. A same-layer edge already exists (`spec`→`import` at L1). So L2→L2 `git`→`process` **is allowed**, provided there's no cycle.
- **Blockers if `process` depends on tokio:**
  - `layering.rs::ac02_a_git_in_the_layering_matrix_used_by_the_engine_only` (`:835`) asserts `allowed["sendrook-git"] == {model}` exactly.
  - `acceptance_m1/layering.rs::ac23_a_pure_crates_have_no_tokio` (`:160`) checks git's *transitive* graph through `cargo metadata` resolve, where features are **unified across the workspace**, so an optional `tokio` feature on `process` still shows up.
  - `FORBIDDEN_IN_PURE ("sendrook-git","tokio")` is direct-only, so it's fine.
- **Options:**
  - **(A, no test weakening)** Git declares a port in `crates/git/src/ports.rs`: `pub trait GitSpawner: Send + Sync { fn spawn(&self, program, args, dir, env_ops, piped: bool, detach: bool) -> io::Result<std::process::Child>; fn kill_tree(&self, child: &mut Child); }`. `Cli::new` takes an `Arc<dyn GitSpawner>`; engine implements it over `sendrook_process`. Git's tests implement it through a dev-dep on `sendrook-process` (dev deps are ignored by `violations()` and `normal_graph`). Git stays `{model}`, and the tests don't change.
  - **(B)** `git`→`process` direct, with `process` depending on tokio. Needs a Key Decision: git may reach tokio through `process`. Update `ac02_a`, `ac23_a` (drop git or stop at `sendrook-process`) and `allowed()`.
  - **(C)** Make `process` std-only: impossible, because P4 needs a tokio `Child` and the only bridge is `tokio::process::Command::from(std)`, which would leave `tokio::process::Command` text in engine and fail AC-3's grep wording.
  - Recommendation: **A**.
- **Other pinned matrices each new edge must update:**
  - `acceptance_m1/layering.rs:110` `ac23_a_layering_matrix` (engine set; app/cli = `{engine, model}`).
  - `layering.rs::allowed()` `:130`.
  - `acceptance_m3/layering.rs:70`, `acceptance_m3b/layering.rs:95`, `layering/m11b.rs:93`, `codes_m4c/m7a.rs:188`: negative pins that adapters don't reach template/auth/plugin/http; adding `platform` doesn't break them.
- **App path:** the new AR-03 lets app use engine, L5 and **platform**, not L2 `process`. So `shell_path` goes to `sendrook-platform` (platform → process).

## Proposed task split

### S2 — `sendrook-process`

| Task | Files owned | Sites touched |
|---|---|---|
| S2-T1 crate + API + `SPAWN_LOCK` | `crates/process/**`, root `Cargo.toml` (`[workspace.dependencies]` entry), `crates/engine/tests/layering.rs` (`allowed()` adds `sendrook-process: {}` and engine→process; `FORBIDDEN_IN_PURE` none), `crates/engine/tests/acceptance_m1/layering.rs` (engine set) | new crate; 2 matrices |
| S2-T2 engine sites | `crates/engine/src/{git.rs,transform.rs,mcp/process.rs,mcp.rs}`, `crates/engine/Cargo.toml` | P1, P2, P3, P4 (4 spawns, plus 2 `SPAWN.lock` removals, `libc::killpg` ×3 moved) |
| S2-T3 git via port (option A) | `crates/git/src/{cli.rs,ports.rs,lib.rs,cli/tests.rs,testkit.rs}`, `crates/git/Cargo.toml` (dev-dep), the engine impl in `crates/engine/src/git.rs` (after T2) | P5 (`command` ×2 callers, `detach`, `kill`); `Cli::new` 1 prod site + git tests |
| S2-T4 platform skeleton + shell PATH | `crates/platform/**` (`shell_path`), `app/src-tauri/src/{shell_path.rs→removed,lib.rs}`, `app/src-tauri/Cargo.toml`, `allowed()` (app→platform, platform→process), `acceptance_m1` app row | P6a, P6b; `lib.rs:514,560` |
| S2-T5 clippy gate | `clippy.toml`, `#![cfg_attr(test, allow(...))]` in `crates/{engine,git,mcp}/src/lib.rs`, `#![allow(...)]` in about 26 test crate roots | about 29 attribute lines |

### S3 — storage + platform + statics

| Task | Files owned | Sites touched |
|---|---|---|
| S3-T1 storage ports | `crates/storage/**` (or extended `store`): `SecretStore`, `SecretError`, `MemoryStore`, `UnavailableStore`, `AgeFileStore`, `FallbackStore`, `SecretStores`, `OneStore` (+ `age` dep); engine re-exports kept | secrets.rs split; `lib.rs:91-94` |
| S3-T2 platform keychain | `crates/platform/src/secrets.rs` (`KeyringStore`, `os_store`×4, `keyring_error`, `PlatformSecretStores`), `crates/platform/Cargo.toml` (3 cfg-target deps + `keyring-core`); remove them from `crates/engine/Cargo.toml` | – |
| S3-T3 required injection | `crates/engine/src/{lib.rs,secrets.rs}` (`SharedOptions::new`, drop `default_store`/`STORES`), `app/src-tauri/src/lib.rs:510`, `crates/cli/src/main.rs` (387, 481, 528, 585, `secret_options`/`secret_store`/`keychain` `:760-797`, tests `:999,:1008`), test-support helpers | 5 prod + about 88 + about 37 test files (mechanical) |
| S3-T4 `TlsConfigs` | `crates/http/src/{tls.rs,lib.rs}`, `crates/engine/src/{lib.rs,network.rs}` | 1 static, 2 uses, 1 prod `SendOptions` |
| S3-T5 undo ids + monotonic ids | `crates/engine/src/{undo.rs,config.rs,examples.rs,ops.rs,spec_sync.rs,lib.rs,monitor.rs,send.rs,history/runs.rs}`, `crates/model/src/lib.rs` | 4 `push` + 3 `Id::monotonic` callers |
| S3-T6 `FAIL_AFTER` gate | `crates/workspace/{src/lib.rs,Cargo.toml}`, `crates/engine/Cargo.toml` (dev-dep feature) | 1 hook, 4 `count_write` |
| S3-T7 static scan test | `crates/engine/tests/layering.rs` (+ `layering/statics.rs`) | allowlist: `SPAWN_LOCK` (+ `NEXT` if option B) |

## Bổ sung bản đồ

- **Entry points:**
  - `transform::run_worker_if_requested` (`app main.rs`, worker exe).
  - `shell_path::prefetch` / `command_path` → `SharedOptions.command_path_fn` → `mcp::Engine::mcp_spawn` → `mcp::process::spawn` / `stop`.
  - `git::cli` (engine) → `sendrook_git::Cli`; `git::init_repo` / `first_commit` / `available`.
  - `Engine::secret_store(root)` is the single place where secrets are resolved.
  - `network::send_options` is the single prod builder of `SendOptions`.
- **Recipes:**
  - New subprocess: `sendrook_process::Spec` → `spawn`/`output`. Never `Command::new`; clippy fails it.
  - New secret consumer: `self.secret_store(&s.root)` in engine. Never build a store outside app, cli or test-support.
  - New TLS knob: `ConfigKey` (`tls.rs`) plus a `SendOptions` field. The cache lives in `EngineShared.tls`.
  - New cross-session counter: a field on `EngineShared`, passed into the `Session` method. Not a static.
- **Traps:**
  - Env operation order differs between `run_git` (engine) and `Cli::command` (git). Keep the `EnvOp` order per site.
  - The `SPAWN` lock is shared by transform and MCP. A per-engine lock breaks parallel tests.
  - The default secret store is per root with a process-lifetime unlock. One shared store loses the per-workspace `secrets.age`.
  - `cargo metadata` resolve unifies features, so an optional tokio in `process` still breaks git's no-tokio test.
  - `acceptance_m1/layering.rs` keeps its **own** layering matrix next to `layering.rs::allowed()`. Update both.
  - `clippy.toml` `tokio::process::Command::new` needs `allow-invalid`.
  - The new AR-03 forbids app→`process`. Route through `platform`.