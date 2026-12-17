# sendrook-process (child processes)

`crates/process`, layer L2 infra: the one crate that builds `std::process::Command` / `tokio::process::Command`. No `sendrook-*` dependency; deps `libc` (unix) and `tokio` (feature `process`). Users: engine (`git.rs` `ProcessGitSpawner` + `available` / `init_repo`, `transform.rs` jq worker, `mcp/process.rs` stdio servers), platform (`shell.rs` login-shell `PATH`), `sendrook-git` only as a dev-dependency (`testkit.rs`; production Git spawns go through the `GitSpawner` port, [git.md](git.md)). Rule: ARCHITECTURE.md AR-08.

## API (`lib.rs`)
| Item | Notes |
|---|---|
| `Spec { program, args, cwd, env: Vec<EnvOp>, stdin/stdout/stderr: Io, group: Group, serialized }` | `Spec::new(program)`: no args, this process's cwd and environment, streams inherited, this process's group, not serialized |
| `Io` | `Null` / `Piped` / `Inherit` |
| `EnvOp` | `Clear` / `Remove(name)` / `Set(name, value)`, applied in order (a site's env order is part of its behaviour: keep it) |
| `Group` | `Inherit`; `NewGroup` (unix `process_group(0)`); `NewSession` (unix `setsid` in `pre_exec`, Windows `CREATE_NO_WINDOW`) |
| `spawn` / `spawn_async(spec, kill_on_drop)` / `output` / `status` | std child, tokio child, run to end with piped streams, run to end |
| `kill_tree(&mut Child)` | SIGKILL to `-pid` (the child must lead its group), then reap; off unix only the child |
| `signal_group(pgid, Signal::{Term, Kill})` / `group_alive(pgid)` | `killpg`; `group_alive` = `killpg(pgid, 0) == 0`; no-ops / `false` off unix |
| `login_shell_path(shell, timeout)` | `shell -ilc 'printf %s "$PATH"'`, stdin null, own group; last printed line; waits for the shell's exit, not stdout EOF (a daemon from an rc file may hold the pipe); timeout kills the group; `None` off unix |

`SPAWN_LOCK` (a `static Mutex<()>`, held while a `serialized` spec spawns, because std creates pipes without atomic close-on-exec on macOS) is the one mutable static allowed outside tests (`ALLOWED_STATICS` in `crates/engine/tests/layering/statics.rs`).

## Enforcement
- `clippy.toml` `disallowed-methods`: `std::process::Command::new` and `tokio::process::Command::new` everywhere; this crate has `#![allow(clippy::disallowed_methods)]`. Crates whose tests spawn carry `#![cfg_attr(test, allow(clippy::disallowed_methods))]` (engine, git, mcp lib roots) or a crate-root `allow` in the test binary.
- `crates/engine/tests/layering/spawns.rs` (`ac03_a_command_new_only_in_process`): scans non-test sources for `Command::new` outside `crates/process` and for un-gated `allow(clippy::disallowed_methods)`.

## Want to change X → touch
| Want | Change |
|---|---|
| A new place that starts a program | build a `Spec` and call `spawn` / `spawn_async` / `output` here; in a library that must not depend on this crate (L1, L3) declare a port (pattern `sendrook_git::GitSpawner`) and implement it in the engine or a root |
| A new spawn option | field on `Spec` + `command()`; keep `Spec::new` defaults equal to `Command::new`'s |

## Traps
- Pipes inherited by a concurrent child keep a jq worker's or a test server's output open: spawns that pipe output and may run in parallel set `serialized: true`.
- `kill_tree` on a child that does not lead its group (`Group::Inherit`) would signal this process's group on unix: use `NewGroup` / `NewSession` for anything killed as a tree.

## Verify
`cargo test -p sendrook-process` (unit tests in `src/tests.rs`); `cargo test -p sendrook-engine --test layering -- spawns statics`.
