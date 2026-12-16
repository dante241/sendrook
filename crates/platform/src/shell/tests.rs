#[cfg(unix)]
mod unix {
    use std::ffi::OsString;
    use std::os::unix::fs::PermissionsExt;
    use std::path::{Path, PathBuf};
    use std::time::{Duration, Instant};

    use super::super::ShellPath;

    /// An executable `sh` script in `dir` that ignores its arguments.
    fn fake_shell(dir: &Path, name: &str, body: &str) -> PathBuf {
        let path = dir.join(name);
        std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).expect("write fake shell");
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))
            .expect("make fake shell executable");
        path
    }

    fn set_shell(shell: &std::ffi::OsStr) {
        // SAFETY: this is the only test of the binary that reads or writes `SHELL`,
        // and it runs its steps one after the other.
        unsafe { std::env::set_var("SHELL", shell) };
    }

    /// Every case that depends on `$SHELL` runs in this one test, in order, so no
    /// two of them race on the process environment.
    #[test]
    fn shell_path_answers_from_the_login_shell_named_by_shell() {
        let saved: Option<OsString> = std::env::var_os("SHELL");
        let dir = tempfile::tempdir().expect("temp dir");

        // A missing shell: the process PATH is kept.
        set_shell(dir.path().join("no-such-shell").as_os_str());
        assert_eq!(ShellPath::new().get(), None, "missing shell");

        // A shell that fails without printing a PATH.
        set_shell(fake_shell(dir.path(), "failing", "exit 1").as_os_str());
        assert_eq!(ShellPath::new().get(), None, "failing shell");

        // A shell that answers: the last line it printed.
        set_shell(
            fake_shell(dir.path(), "answering", "echo 'rc noise'\nprintf /fake/bin").as_os_str(),
        );
        assert_eq!(
            ShellPath::new().get().as_deref(),
            Some("/fake/bin"),
            "answering shell"
        );

        // A shell slower than 3 s: `None`, without waiting for it to finish.
        set_shell(fake_shell(dir.path(), "slow", "sleep 10\nprintf /late/bin").as_os_str());
        let started = Instant::now();
        assert_eq!(ShellPath::new().get(), None, "slow shell");
        let elapsed = started.elapsed();
        assert!(
            elapsed < Duration::from_secs(4),
            "get on a slow shell returned after {elapsed:?}"
        );

        // `prefetch` asks on a background thread and returns at once; a later `get`
        // finds the answer already there.
        set_shell(fake_shell(dir.path(), "late", "sleep 1\nprintf /prefetched/bin").as_os_str());
        let shell = ShellPath::new();
        let started = Instant::now();
        shell.prefetch();
        let prefetch_took = started.elapsed();
        assert!(
            prefetch_took < Duration::from_millis(100),
            "prefetch blocked for {prefetch_took:?}"
        );
        std::thread::sleep(Duration::from_millis(1500));
        let started = Instant::now();
        assert_eq!(
            shell.get().as_deref(),
            Some("/prefetched/bin"),
            "prefetched"
        );
        let get_took = started.elapsed();
        assert!(
            get_took < Duration::from_millis(500),
            "get after a finished prefetch waited {get_took:?}"
        );

        match saved {
            Some(shell) => set_shell(&shell),
            // SAFETY: as in `set_shell`.
            None => unsafe { std::env::remove_var("SHELL") },
        }
    }
}

/// Off unix the login shell is never asked: `get` keeps the process PATH.
#[cfg(windows)]
#[test]
fn shell_path_is_none_on_windows() {
    use std::time::{Duration, Instant};

    use super::ShellPath;

    let shell = ShellPath::new();
    shell.prefetch();
    let started = Instant::now();
    assert_eq!(shell.get(), None);
    assert!(started.elapsed() < Duration::from_secs(1));
}
