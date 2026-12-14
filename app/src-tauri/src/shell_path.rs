//! `PATH` of the user's login shell, handed to the commands of stdio MCP servers: an app
//! started from the Dock or Finder inherits only the system `PATH`, without what
//! `.zprofile` / `.zshrc` add (`node`, `npx`, …).

use std::sync::OnceLock;

static PATH: OnceLock<Option<String>> = OnceLock::new();

/// Starts asking the login shell on a background thread, so the app's start never waits
/// for it; [`command_path`] then waits only for what is left of it.
pub fn prefetch() {
    std::thread::spawn(command_path);
}

/// The login shell's `PATH`, asked once per process (a call during the question waits for
/// it); `None` (the process `PATH`) when the shell is missing, fails, prints nothing or
/// takes more than 3 s, and on Windows.
pub fn command_path() -> Option<String> {
    PATH.get_or_init(login_path).clone()
}

/// `$SHELL -ilc 'printf %s "$PATH"'` (interactive + login, so `.zshrc` counts too) with
/// stdin null; the text after the last newline of stdout, dropping any banner.
#[cfg(unix)]
fn login_path() -> Option<String> {
    use std::io::Read;
    use std::process::{Command, Stdio};
    use std::sync::mpsc;
    use std::time::Duration;

    let shell = std::env::var_os("SHELL")?;
    let mut child = Command::new(shell)
        .args(["-ilc", "printf %s \"$PATH\""])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut stdout = child.stdout.take()?;
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut out = Vec::new();
        let read = stdout.read_to_end(&mut out);
        let _ = tx.send(read.map(|_| out));
    });
    let out = rx.recv_timeout(Duration::from_secs(3));
    let _ = child.kill();
    let _ = child.wait();
    let out = String::from_utf8(out.ok()?.ok()?).ok()?;
    let path = out.rsplit('\n').next().unwrap_or_default();
    (!path.is_empty()).then(|| path.to_owned())
}

#[cfg(not(unix))]
fn login_path() -> Option<String> {
    None
}
