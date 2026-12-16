//! `PATH` of the user's login shell, handed to the commands of stdio MCP servers: an app
//! started from the Dock or Finder inherits only the system `PATH`, without what
//! `.zprofile` / `.zshrc` add (`node`, `npx`, …).

use std::sync::{Arc, OnceLock};
use std::time::Duration;

/// How long the login shell may take to print its `PATH`.
const TIMEOUT: Duration = Duration::from_secs(3);

/// The login shell's `PATH`, asked once per instance.
pub struct ShellPath {
    path: OnceLock<Option<String>>,
}

impl ShellPath {
    /// A lookup not asked yet.
    pub fn new() -> Arc<ShellPath> {
        Arc::new(ShellPath {
            path: OnceLock::new(),
        })
    }

    /// Starts asking the login shell on a background thread, so the app's start never
    /// waits for it; [`ShellPath::get`] then waits only for what is left of it.
    pub fn prefetch(self: &Arc<Self>) {
        let this = Arc::clone(self);
        std::thread::spawn(move || this.get());
    }

    /// The login shell's `PATH` (a call during the question waits for it); `None` (the
    /// process `PATH`) when the shell is missing, fails, prints nothing or takes more
    /// than 3 s, and on Windows.
    pub fn get(&self) -> Option<String> {
        self.path.get_or_init(login_path).clone()
    }
}

/// `$SHELL -ilc 'printf %s "$PATH"'`, see [`sendrook_process::login_shell_path`].
fn login_path() -> Option<String> {
    sendrook_process::login_shell_path(&std::env::var_os("SHELL")?, TIMEOUT)
}

#[cfg(test)]
mod tests;

#[cfg(all(test, unix))]
mod rc_file_tests {
    use std::os::unix::fs::PermissionsExt;
    use std::time::{Duration, Instant};

    use super::TIMEOUT;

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
            sendrook_process::login_shell_path(shell.as_os_str(), TIMEOUT).as_deref(),
            Some("/rc/bin:/usr/bin:/bin")
        );
        assert!(
            started.elapsed() < Duration::from_secs(2),
            "{:?}",
            started.elapsed()
        );
    }
}
