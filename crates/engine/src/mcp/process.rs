//! Local MCP servers: started without a shell, with a clean environment, in their own
//! process group; stopped by closing stdin, then SIGTERM to the group, then a kill.

use std::path::Path;
use std::process::Stdio;
use std::time::Duration;

use sendrook_mcp::error::McpError;
use tokio::process::{Child, Command};
use tokio::time::Instant;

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

/// A started server: its leader process and the process group it leads.
pub(super) struct Server {
    pub(super) child: Child,
    /// Taken at spawn: `child.id()` is gone once the leader is reaped.
    pgid: Option<u32>,
}

/// Starts `argv` in `cwd` with the kept variables, `PATH` = `path` (else this process's)
/// and the request's `env` rows; its stdin, stdout and stderr piped.
pub(super) fn spawn(
    argv: &[String],
    cwd: &Path,
    env: &[(String, String)],
    path: Option<&str>,
) -> Result<Server, McpError> {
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
    let child = command.spawn().map_err(|e| McpError::SpawnFailed {
        program: program.clone(),
        reason: e.to_string(),
    })?;
    let pgid = child.id();
    Ok(Server { child, pgid })
}

/// How often [`Server::settled`] looks whether the group is empty.
const POLL: Duration = Duration::from_millis(20);

impl Server {
    /// `true` once the leader is reaped and no process of its group is left, within
    /// `max`.
    async fn settled(&mut self, max: Duration) -> bool {
        let deadline = Instant::now() + max;
        if tokio::time::timeout(max, self.child.wait()).await.is_err() {
            return false;
        }
        while self.group_alive() {
            if Instant::now() >= deadline {
                return false;
            }
            tokio::time::sleep(POLL).await;
        }
        true
    }

    /// Whether a process of the group is still running (Windows: never asked).
    fn group_alive(&self) -> bool {
        #[cfg(unix)]
        if let Some(pgid) = self.pgid.and_then(|p| i32::try_from(p).ok()) {
            // SAFETY: plain syscall; signal 0 only checks that the group exists.
            return unsafe { libc::killpg(pgid, 0) } == 0;
        }
        false
    }

    /// Sends `signal` to the process group (Windows: kills the process).
    fn signal(&mut self, signal: Signal) {
        #[cfg(unix)]
        if let Some(pgid) = self.pgid.and_then(|p| i32::try_from(p).ok()) {
            let signal = match signal {
                Signal::Term => libc::SIGTERM,
                Signal::Kill => libc::SIGKILL,
            };
            // SAFETY: plain syscall; the group was created by `process_group(0)` at
            // spawn and an empty group gives ESRCH, which is ignored.
            unsafe {
                libc::killpg(pgid, signal);
            }
        }
        #[cfg(not(unix))]
        {
            let _ = signal;
            let _ = self.child.start_kill();
        }
    }
}

/// Stops `server`, whose stdin is closed already: SIGTERM to its group, then SIGKILL,
/// each after [`STEP`]; the group is signalled even when its leader exited first, so
/// the processes it started stop too. Returns once the leader is reaped.
pub(super) async fn stop(server: &mut Server) {
    if server.settled(STEP).await {
        return;
    }
    server.signal(Signal::Term);
    if server.settled(STEP).await {
        return;
    }
    server.signal(Signal::Kill);
    let _ = server.child.kill().await;
}

enum Signal {
    Term,
    Kill,
}
