#![cfg(unix)]

use std::ffi::OsStr;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use super::login_shell_path;

/// An executable `sh` script at a per-test path that ignores its arguments.
fn fake_shell(name: &str, body: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("sendrook-process-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("create fake shell dir");
    let path = dir.join("shell");
    std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).expect("write fake shell");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))
        .expect("make fake shell executable");
    path
}

#[test]
fn login_shell_path_returns_the_last_line() {
    let shell = fake_shell("last-line", "printf 'a\\nb\\n'");
    let path = login_shell_path(OsStr::new(&shell), Duration::from_secs(5));
    let _ = std::fs::remove_dir_all(shell.parent().expect("fake shell dir"));
    assert_eq!(path.as_deref(), Some("b"));
}

#[test]
fn login_shell_path_times_out() {
    let shell = fake_shell("times-out", "sleep 5\necho late");
    let timeout = Duration::from_millis(200);
    let started = Instant::now();
    let path = login_shell_path(OsStr::new(&shell), timeout);
    let elapsed = started.elapsed();
    let _ = std::fs::remove_dir_all(shell.parent().expect("fake shell dir"));
    assert_eq!(path, None);
    assert!(
        elapsed < timeout + Duration::from_secs(1),
        "login_shell_path returned after {elapsed:?}, timeout {timeout:?}"
    );
}
