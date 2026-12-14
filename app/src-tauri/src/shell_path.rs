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

/// `$SHELL -ilc 'printf %s "$PATH"'` (interactive + login, so `.zshrc` counts too),
/// stdin null, in a process group of its own; the answer is the last line of what it
/// printed, so banner lines of rc files are dropped. The lookup ends when the shell
/// exits, not when its stdout closes, so a daemon an rc file started (and that keeps
/// stdout open) does not make it wait; on timeout the whole group is killed.
#[cfg(unix)]
fn login_path() -> Option<String> {
    path_of(&std::env::var_os("SHELL")?)
}

/// The `PATH` login shell `shell` prints (see [`login_path`]).
#[cfg(unix)]
fn path_of(shell: &std::ffi::OsStr) -> Option<String> {
    use std::io::Read;
    use std::os::unix::process::CommandExt;
    use std::process::{Command, Stdio};
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    let mut child = Command::new(shell)
        .args(["-ilc", "printf %s \"$PATH\""])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()
        .ok()?;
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
    let deadline = Instant::now() + Duration::from_secs(3);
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
        // The group's id is the shell's pid (`process_group(0)`).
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
        // The background `sleep` inherits stdout and holds the pipe open for 30 s.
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
