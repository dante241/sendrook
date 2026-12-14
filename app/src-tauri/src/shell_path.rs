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

/// Marks the line holding the `PATH` among whatever the shell's rc files print.
#[cfg(unix)]
const SENTINEL: &str = "__SR__";

/// `$SHELL -ilc` (interactive + login, so `.zshrc` counts too) printing the `PATH` on a
/// line of its own after [`SENTINEL`], stdin null, in a process group of its own. The
/// answer is the first such line: reading stops there, so a daemon an rc file started
/// (and that keeps stdout open) does not make the lookup wait; on timeout the whole
/// group is killed.
#[cfg(unix)]
fn login_path() -> Option<String> {
    path_of(&std::env::var_os("SHELL")?)
}

/// The `PATH` login shell `shell` prints (see [`login_path`]).
#[cfg(unix)]
fn path_of(shell: &std::ffi::OsStr) -> Option<String> {
    use std::io::{BufRead, BufReader};
    use std::os::unix::process::CommandExt;
    use std::process::{Command, Stdio};
    use std::sync::mpsc;
    use std::time::Duration;

    let script = format!("printf '\\n{SENTINEL}%s\\n' \"$PATH\"");
    let mut child = Command::new(shell)
        .args(["-ilc", &script])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()
        .ok()?;
    let stdout = child.stdout.take()?;
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let path = (BufReader::new(stdout).lines())
            .map_while(Result::ok)
            .find_map(|line| line.strip_prefix(SENTINEL).map(str::to_owned));
        let _ = tx.send(path);
    });
    let path = rx.recv_timeout(Duration::from_secs(3));
    if path.is_err() {
        // The group's id is the shell's pid (`process_group(0)`).
        let group = format!("-{}", child.id());
        let _ = Command::new("kill").args(["-KILL", "--", &group]).status();
    }
    let _ = child.kill();
    let _ = child.wait();
    path.ok()?.filter(|path| !path.is_empty())
}

#[cfg(not(unix))]
fn login_path() -> Option<String> {
    None
}

#[cfg(all(test, unix))]
mod tests {
    use std::os::unix::fs::PermissionsExt;
    use std::time::{Duration, Instant};

    use super::path_of;

    #[test]
    fn a_daemon_left_by_an_rc_file_does_not_hide_the_path() {
        // A "shell" whose rc starts a child that keeps stdout open, then runs the script.
        let dir = tempfile::tempdir().unwrap();
        let shell = dir.path().join("fake-shell");
        let rc = "#!/bin/sh\necho 'rc noise'\nsleep 30 &\nPATH=/rc/bin:/usr/bin:/bin /bin/sh -c \"$2\"\n";
        std::fs::write(&shell, rc).unwrap();
        std::fs::set_permissions(&shell, std::fs::Permissions::from_mode(0o755)).unwrap();
        let started = Instant::now();
        assert_eq!(
            path_of(shell.as_os_str()).as_deref(),
            Some("/rc/bin:/usr/bin:/bin")
        );
        assert!(
            started.elapsed() < Duration::from_secs(2),
            "{:?}",
            started.elapsed()
        );
    }
}
