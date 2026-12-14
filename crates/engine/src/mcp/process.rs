//! Local MCP servers: started without a shell, with a clean environment, in their own
//! process group; stopped by closing stdin, then SIGTERM to the group, then a kill.

use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use sendrook_mcp::error::McpError;
use tokio::process::{Child, Command};

use crate::transform::SPAWN;

/// Each wait of the stop sequence: after stdin closes, after SIGTERM.
pub(super) const STEP: Duration = Duration::from_millis(300);

/// Variables of this process a server gets (each when set), besides `PATH`.
#[cfg(unix)]
const KEPT: [&str; 4] = ["HOME", "USER", "LANG", "TMPDIR"];
#[cfg(windows)]
const KEPT: [&str; 12] = [
    "HOME",
    "USER",
    "LANG",
    "TMPDIR",
    "SystemRoot",
    "ComSpec",
    "PATHEXT",
    "TEMP",
    "TMP",
    "USERPROFILE",
    "APPDATA",
    "LOCALAPPDATA",
];

/// Starts `argv` in `cwd` with the kept variables, `PATH` = `path` (else this process's)
/// and the request's `env` rows; its stdin, stdout and stderr piped.
pub(super) fn spawn(
    argv: &[String],
    cwd: &Path,
    env: &[(String, String)],
    path: Option<&str>,
) -> Result<Child, McpError> {
    let Some((program, args)) = argv.split_first() else {
        return Err(McpError::SpawnFailed {
            program: String::new(),
            reason: "empty command".into(),
        });
    };
    let mut command = Command::new(program);
    command
        .args(args)
        .current_dir(cwd)
        .env_clear()
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    let parent_path = std::env::var_os("PATH");
    match path {
        Some(path) => {
            command.env("PATH", path);
        }
        None => {
            if let Some(path) = parent_path {
                command.env("PATH", path);
            }
        }
    }
    for name in KEPT {
        if let Some(value) = std::env::var_os(name) {
            command.env(name, value);
        }
    }
    command.envs(env.iter().map(|(k, v)| (k, v)));
    #[cfg(unix)]
    command.process_group(0);
    let _spawning = SPAWN.lock().unwrap_or_else(|e| e.into_inner());
    command.spawn().map_err(|e| McpError::SpawnFailed {
        program: program.clone(),
        reason: e.to_string(),
    })
}

/// `true` once `child` has exited (and is reaped) within `max`.
pub(super) async fn exited_within(child: &mut Child, max: Duration) -> bool {
    tokio::time::timeout(max, child.wait()).await.is_ok()
}

/// Stops `child`, whose stdin is closed already: SIGTERM to its group, then SIGKILL,
/// each after [`STEP`]; returns once it is reaped.
pub(super) async fn stop(child: &mut Child) {
    if exited_within(child, STEP).await {
        return;
    }
    signal(child, Signal::Term);
    if exited_within(child, STEP).await {
        return;
    }
    signal(child, Signal::Kill);
    let _ = child.kill().await;
}

enum Signal {
    Term,
    Kill,
}

/// Sends `signal` to the process group of `child` (Windows: kills the process).
fn signal(child: &mut Child, signal: Signal) {
    #[cfg(unix)]
    if let Some(pid) = child.id().and_then(|p| i32::try_from(p).ok()) {
        let signal = match signal {
            Signal::Term => libc::SIGTERM,
            Signal::Kill => libc::SIGKILL,
        };
        // SAFETY: plain syscall; `pid` leads its own group (`process_group(0)`), not yet
        // reaped, so the group id is still ours.
        unsafe {
            libc::killpg(pid, signal);
        }
    }
    #[cfg(not(unix))]
    {
        let _ = signal;
        let _ = child.start_kill();
    }
}
