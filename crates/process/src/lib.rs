//! Child processes for Sendrook: the one crate that builds `std::process::Command` and
//! `tokio::process::Command`. Callers describe a process with a [`Spec`] and spawn,
//! signal and kill it through the functions here.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#![allow(clippy::disallowed_methods)]

use std::ffi::{OsStr, OsString};
use std::io;
use std::path::PathBuf;
use std::process::{Child, Command, ExitStatus, Output, Stdio};
use std::sync::Mutex;
use std::time::Duration;

/// Held while a `serialized` [`Spec`] is spawned. std creates pipes without atomic
/// close-on-exec on some platforms (macOS), so a child spawned while another child's
/// pipes are being created could inherit them and hold that child's output open until
/// it exits.
static SPAWN_LOCK: Mutex<()> = Mutex::new(());

/// Where a standard stream of the child goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Io {
    Null,
    Piped,
    Inherit,
}

impl Io {
    fn stdio(self) -> Stdio {
        match self {
            Io::Null => Stdio::null(),
            Io::Piped => Stdio::piped(),
            Io::Inherit => Stdio::inherit(),
        }
    }
}

/// One change to the environment the child inherits; applied in order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EnvOp {
    /// Drops every variable, the ones set by earlier operations too.
    Clear,
    Remove(OsString),
    Set(OsString, OsString),
}

/// The process group the child runs in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group {
    /// This process's group.
    Inherit,
    /// A group of its own, led by the child (unix; elsewhere the same as `Inherit`).
    NewGroup,
    /// A session of its own (unix: no controlling terminal, its whole group can be
    /// killed; Windows: no console window).
    NewSession,
}

/// A child process to start.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Spec {
    pub program: OsString,
    pub args: Vec<OsString>,
    /// Working directory; `None` keeps this process's.
    pub cwd: Option<PathBuf>,
    pub env: Vec<EnvOp>,
    pub stdin: Io,
    pub stdout: Io,
    pub stderr: Io,
    pub group: Group,
    /// Spawn while holding the crate's spawn lock, so no other serialized spawn
    /// inherits this child's pipes.
    pub serialized: bool,
}

impl Spec {
    /// `program` with no arguments, this process's directory and environment, the
    /// three streams inherited, in this process's group, not serialized.
    pub fn new(program: impl Into<OsString>) -> Spec {
        Spec {
            program: program.into(),
            args: Vec::new(),
            cwd: None,
            env: Vec::new(),
            stdin: Io::Inherit,
            stdout: Io::Inherit,
            stderr: Io::Inherit,
            group: Group::Inherit,
            serialized: false,
        }
    }
}

/// Signal sent to a process group.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Signal {
    Term,
    Kill,
}

fn command(spec: &Spec) -> Command {
    let mut cmd = Command::new(&spec.program);
    cmd.args(&spec.args);
    if let Some(cwd) = &spec.cwd {
        cmd.current_dir(cwd);
    }
    for op in &spec.env {
        match op {
            EnvOp::Clear => cmd.env_clear(),
            EnvOp::Remove(name) => cmd.env_remove(name),
            EnvOp::Set(name, value) => cmd.env(name, value),
        };
    }
    cmd.stdin(spec.stdin.stdio())
        .stdout(spec.stdout.stdio())
        .stderr(spec.stderr.stdio());
    group(&mut cmd, spec.group);
    cmd
}

#[cfg(unix)]
fn group(cmd: &mut Command, group: Group) {
    use std::os::unix::process::CommandExt;
    match group {
        Group::Inherit => {}
        Group::NewGroup => {
            cmd.process_group(0);
        }
        // SAFETY: `setsid` is async-signal-safe and touches no memory of the parent.
        Group::NewSession => unsafe {
            cmd.pre_exec(|| {
                if libc::setsid() == -1 {
                    return Err(io::Error::last_os_error());
                }
                Ok(())
            });
        },
    }
}

#[cfg(windows)]
fn group(cmd: &mut Command, group: Group) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    if group == Group::NewSession {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
}

#[cfg(not(any(unix, windows)))]
fn group(_cmd: &mut Command, _group: Group) {}

/// Runs `start`, holding [`SPAWN_LOCK`] when `serialized`.
fn spawning<T>(serialized: bool, start: impl FnOnce() -> io::Result<T>) -> io::Result<T> {
    let _held = serialized.then(|| SPAWN_LOCK.lock().unwrap_or_else(|e| e.into_inner()));
    start()
}

/// Starts `spec`.
pub fn spawn(spec: &Spec) -> io::Result<Child> {
    let mut cmd = command(spec);
    spawning(spec.serialized, || cmd.spawn())
}

/// Starts `spec` on the tokio runtime; `kill_on_drop` kills the child when its handle
/// is dropped.
pub fn spawn_async(spec: &Spec, kill_on_drop: bool) -> io::Result<tokio::process::Child> {
    let mut cmd = tokio::process::Command::from(command(spec));
    cmd.kill_on_drop(kill_on_drop);
    spawning(spec.serialized, || cmd.spawn())
}

/// Runs `spec` to its end and collects the streams set to [`Io::Piped`].
pub fn output(spec: &Spec) -> io::Result<Output> {
    spawn(spec)?.wait_with_output()
}

/// Runs `spec` to its end.
pub fn status(spec: &Spec) -> io::Result<ExitStatus> {
    spawn(spec)?.wait()
}

/// Kills `child` with its whole process group and reaps it. On unix the child must
/// lead its group ([`Group::NewGroup`] or [`Group::NewSession`]); elsewhere only the
/// child is killed and its helpers end once their pipes close.
pub fn kill_tree(child: &mut Child) {
    #[cfg(unix)]
    if let Ok(pid) = i32::try_from(child.id()) {
        // SAFETY: the child leads its own process group, so `-pid` names only the
        // child and its descendants.
        unsafe { libc::kill(-pid, libc::SIGKILL) };
    }
    #[cfg(not(unix))]
    let _ = child.kill();
    let _ = child.wait();
}

/// Sends `signal` to the process group `pgid`; an empty group is ignored (unix only).
pub fn signal_group(pgid: u32, signal: Signal) {
    #[cfg(unix)]
    if let Ok(pgid) = i32::try_from(pgid) {
        let signal = match signal {
            Signal::Term => libc::SIGTERM,
            Signal::Kill => libc::SIGKILL,
        };
        // SAFETY: plain syscall; an empty group gives ESRCH, which is ignored.
        unsafe {
            libc::killpg(pgid, signal);
        }
    }
    #[cfg(not(unix))]
    let _ = (pgid, signal);
}

/// Whether a process of the group `pgid` is still running (never, off unix).
pub fn group_alive(pgid: u32) -> bool {
    #[cfg(unix)]
    if let Ok(pgid) = i32::try_from(pgid) {
        // SAFETY: plain syscall; signal 0 only checks that the group exists.
        return unsafe { libc::killpg(pgid, 0) } == 0;
    }
    #[cfg(not(unix))]
    let _ = pgid;
    false
}

/// The `PATH` login shell `shell` prints: `shell -ilc 'printf %s "$PATH"'` (interactive
/// and login, so `.zshrc` counts too), stdin null, in a process group of its own; the
/// answer is the last line of what it printed, so banner lines of rc files are dropped.
/// The lookup ends when the shell exits, not when its stdout closes, so a daemon an rc
/// file started (and that keeps stdout open) does not make it wait. `None` when the
/// shell is missing, fails, prints nothing or runs longer than `timeout` (its whole
/// group is then killed), and off unix.
#[cfg(unix)]
pub fn login_shell_path(shell: &OsStr, timeout: Duration) -> Option<String> {
    use std::io::Read;
    use std::sync::mpsc;
    use std::time::Instant;

    let mut spec = Spec::new(shell);
    spec.args = vec!["-ilc".into(), "printf %s \"$PATH\"".into()];
    spec.stdin = Io::Null;
    spec.stdout = Io::Piped;
    spec.stderr = Io::Null;
    spec.group = Group::NewGroup;
    let mut child = spawn(&spec).ok()?;
    let mut stdout = child.stdout.take()?;
    // Chunks as they arrive: the read never ends while a daemon holds the pipe.
    let (tx, rx) = mpsc::channel::<Vec<u8>>();
    std::thread::spawn(move || {
        let mut buf = [0u8; 4096];
        while let Ok(n @ 1..) = stdout.read(&mut buf) {
            if tx.send(buf[..n].to_vec()).is_err() {
                break;
            }
        }
    });
    let deadline = Instant::now() + timeout;
    let mut out = Vec::new();
    let exited = loop {
        while let Ok(chunk) = rx.try_recv() {
            out.extend(chunk);
        }
        match child.try_wait() {
            Ok(Some(_)) => break true,
            Ok(None) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(10));
            }
            _ => break false,
        }
    };
    if !exited {
        // The group's id is the shell's pid (`Group::NewGroup`).
        let group = format!("-{}", child.id());
        let _ = Command::new("kill").args(["-KILL", "--", &group]).status();
        let _ = child.wait();
        return None;
    }
    // What the shell wrote before exiting is in the pipe; take what the reader still
    // hands over, until it goes quiet (EOF, or a daemon keeping the pipe open).
    while let Ok(chunk) = rx.recv_timeout(Duration::from_millis(50)) {
        out.extend(chunk);
    }
    let out = String::from_utf8(out).ok()?;
    let path = out
        .trim_end_matches('\n')
        .rsplit('\n')
        .next()
        .unwrap_or_default();
    (!path.is_empty()).then(|| path.to_owned())
}

/// The `PATH` of a login shell: never asked off unix.
#[cfg(not(unix))]
pub fn login_shell_path(_shell: &OsStr, _timeout: Duration) -> Option<String> {
    None
}

#[cfg(test)]
mod tests;
