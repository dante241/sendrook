use std::io::{Read, Write};
use std::net::TcpListener;
#[cfg(unix)]
use std::path::Path;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
#[cfg(unix)]
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use sendrook_model::GitSide;

use crate::testkit::{bare_remote, cli, env, git, repo, spawner};
use crate::{Cli, GitError};

fn no_cancel() -> AtomicBool {
    AtomicBool::new(false)
}

/// An executable shell script named `name` in `dir`.
#[cfg(unix)]
fn script(dir: &Path, name: &str, body: &str) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let path = dir.join(name);
    std::fs::write(&path, format!("#!/bin/sh\n{body}")).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}

/// An HTTP server on `127.0.0.1:0` answering every request with `401` and a
/// Basic challenge: its port.
fn server_401() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            std::thread::spawn(move || {
                let mut buf = Vec::new();
                let mut chunk = [0u8; 1024];
                while !buf.windows(4).any(|w| w == b"\r\n\r\n") {
                    match stream.read(&mut chunk) {
                        Ok(0) | Err(_) => return,
                        Ok(n) => buf.extend_from_slice(&chunk[..n]),
                    }
                }
                let _ = stream.write_all(
                    b"HTTP/1.1 401 Unauthorized\r\nWWW-Authenticate: Basic realm=\"r\"\r\n\
                      Content-Length: 0\r\nConnection: close\r\n\r\n",
                );
            });
        }
    });
    port
}

/// An HTTP server on `127.0.0.1:0` that accepts connections and never answers:
/// its port.
#[cfg(unix)]
fn server_hang() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        let mut held = Vec::new();
        for stream in listener.incoming().flatten() {
            held.push(stream);
        }
    });
    port
}

/// Sets `cancel` after `after`.
#[cfg(unix)]
fn cancel_after(cancel: &std::sync::Arc<AtomicBool>, after: Duration) {
    let cancel = cancel.clone();
    std::thread::spawn(move || {
        std::thread::sleep(after);
        cancel.store(true, Ordering::SeqCst);
    });
}

/// A repository whose `main` and `feat` both changed `a.txt` from `base`:
/// `main` (`mine`) is checked out and `feat` (`theirs`) is merged into it, stopped
/// on the conflict.
fn conflicted() -> (tempfile::TempDir, PathBuf) {
    let (tmp, dir) = repo();
    std::fs::write(dir.join("a.txt"), "base\n").unwrap();
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-q", "-m", "base"]);
    git(&dir, &["switch", "-q", "-c", "feat"]);
    std::fs::write(dir.join("a.txt"), "theirs\n").unwrap();
    git(&dir, &["commit", "-q", "-am", "theirs"]);
    git(&dir, &["switch", "-q", "main"]);
    std::fs::write(dir.join("a.txt"), "mine\n").unwrap();
    git(&dir, &["commit", "-q", "-am", "mine"]);
    let out = std::process::Command::new("git")
        .args(["merge", "--no-edit", "feat"])
        .current_dir(&dir)
        .envs(env())
        .output()
        .unwrap();
    assert!(!out.status.success(), "merge must stop on the conflict");
    (tmp, dir)
}

fn lines(s: &str) -> Vec<&str> {
    s.lines().filter(|l| !l.is_empty()).collect()
}

// --- AC-07.a: fixed environment, injected env, PATH, stdin -----------------

#[cfg(unix)]
#[test]
fn ac07_a_every_command_gets_the_fixed_env_without_ssh_askpass_and_null_stdin() {
    // SAFETY: the variable only has to reach the children `Cli` spawns; no other
    // test reads it.
    unsafe { std::env::set_var("SSH_ASKPASS", "/usr/bin/false") };
    let tmp = tempfile::tempdir().unwrap();
    let program = script(
        tmp.path(),
        "fake-git",
        "env\n\
         if read -r line; then echo STDIN=data; else echo STDIN=eof; fi\n\
         if (exec 3</dev/tty) 2>/dev/null; then echo TTY=yes; else echo TTY=no; fi\n",
    );
    let cli = Cli::new(
        program,
        Some("/opt/sendrook-test/bin:/usr/bin:/bin".to_owned()),
        vec![("SENDROOK_INJECTED".to_owned(), "yes".to_owned())],
        spawner(),
    );
    let out = cli
        .run(tmp.path(), "fetch", &["fetch"], &no_cancel())
        .unwrap();
    let got = lines(&out);
    for want in [
        "GIT_TERMINAL_PROMPT=0",
        "GIT_OPTIONAL_LOCKS=0",
        "LC_ALL=C",
        "GIT_ASKPASS=",
        "GIT_LITERAL_PATHSPECS=1",
        "SENDROOK_INJECTED=yes",
        "PATH=/opt/sendrook-test/bin:/usr/bin:/bin",
        "STDIN=eof",
        "TTY=no",
    ] {
        assert!(got.contains(&want), "missing {want:?} in {got:?}");
    }
    assert!(
        !got.iter().any(|l| l.starts_with("SSH_ASKPASS=")),
        "SSH_ASKPASS must be removed: {got:?}"
    );
}

/// Inherited variables that point `git` at another repository or index.
#[cfg(unix)]
const REPOSITORY_VARS: [&str; 7] = [
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_INDEX_FILE",
    "GIT_OBJECT_DIRECTORY",
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    "GIT_COMMON_DIR",
    "GIT_NAMESPACE",
];

/// Set in the re-run test process that carries [`REPOSITORY_VARS`].
#[cfg(unix)]
const CHILD_MARK: &str = "SENDROOK_CLI_REPOSITORY_VARS_CHILD";

#[cfg(unix)]
#[test]
fn ac07_a_inherited_repository_variables_do_not_reach_git() {
    if std::env::var_os(CHILD_MARK).is_none() {
        // The variables would redirect every other test's `git`, so they are only
        // set in a re-run of this one test.
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "cli::tests::ac07_a_inherited_repository_variables_do_not_reach_git",
                "--exact",
                "--nocapture",
                "--test-threads=1",
            ])
            .envs(REPOSITORY_VARS.map(|k| (k, "/nonexistent/elsewhere")))
            .env(CHILD_MARK, "1")
            .status()
            .unwrap();
        assert!(status.success(), "child test failed: {status}");
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let program = script(tmp.path(), "fake-git", "env\n");
    let cli = Cli::new(
        program,
        None,
        vec![("GIT_NAMESPACE".to_owned(), "injected".to_owned())],
        spawner(),
    );
    let out = cli
        .run(tmp.path(), "fetch", &["fetch"], &no_cancel())
        .unwrap();
    let got = lines(&out);
    for var in REPOSITORY_VARS {
        let prefix = format!("{var}=");
        let leaked: Vec<_> = got.iter().filter(|l| l.starts_with(&prefix)).collect();
        if var == "GIT_NAMESPACE" {
            assert_eq!(leaked, [&"GIT_NAMESPACE=injected"], "{got:?}");
        } else {
            assert!(leaked.is_empty(), "{var} leaked: {got:?}");
        }
    }
}

// --- pathspecs are literal ------------------------------------------------------

#[test]
fn stage_takes_a_glob_character_in_a_path_literally() {
    let (_tmp, dir) = repo();
    std::fs::write(dir.join("a[1].txt"), "x\n").unwrap();
    std::fs::write(dir.join("a1.txt"), "y\n").unwrap();
    cli().stage(&dir, &["a[1].txt".to_owned()]).unwrap();
    let staged = git(&dir, &["diff", "--cached", "--name-only"]);
    assert_eq!(lines(&staged), vec!["a[1].txt"]);
}

#[test]
fn take_and_remove_leave_a_file_matching_the_path_as_a_glob_alone() {
    let (_tmp, dir) = repo();
    std::fs::write(dir.join("c1.txt"), "keep\n").unwrap();
    std::fs::write(dir.join("c[1].txt"), "base\n").unwrap();
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-q", "-m", "files"]);
    std::fs::write(dir.join("c1.txt"), "unsaved work\n").unwrap();
    cli().take(&dir, "c[1].txt", GitSide::Ours).unwrap();
    assert_eq!(
        std::fs::read_to_string(dir.join("c1.txt")).unwrap(),
        "unsaved work\n"
    );
    cli().remove(&dir, "c[1].txt").unwrap();
    assert!(dir.join("c1.txt").exists());
    assert!(!dir.join("c[1].txt").exists());
}

#[test]
fn stage_does_not_read_pathspec_magic_in_a_path() {
    let (_tmp, dir) = repo();
    std::fs::create_dir(dir.join("api")).unwrap();
    std::fs::write(dir.join("outside.txt"), "x\n").unwrap();
    let err = cli()
        .stage(&dir.join("api"), &[":/outside.txt".to_owned()])
        .unwrap_err();
    assert_eq!(err.code(), "git.command_failed", "{err:?}");
    assert_eq!(git(&dir, &["diff", "--cached", "--name-only"]).trim(), "");
}

#[cfg(unix)]
#[test]
fn ac07_a_injected_env_is_set_and_path_defaults_to_the_process_path() {
    let tmp = tempfile::tempdir().unwrap();
    let program = script(tmp.path(), "fake-git", "env\n");
    let cli = Cli::new(
        program,
        None,
        vec![("SENDROOK_EXTRA".to_owned(), "1".to_owned())],
        spawner(),
    );
    let out = cli
        .run(tmp.path(), "fetch", &["fetch"], &no_cancel())
        .unwrap();
    let got = lines(&out);
    assert!(got.contains(&"SENDROOK_EXTRA=1"), "{got:?}");
    assert!(got.contains(&"LC_ALL=C"), "{got:?}");
    let path = format!("PATH={}", std::env::var("PATH").unwrap());
    assert!(got.contains(&path.as_str()), "{got:?}");
}

#[cfg(unix)]
#[test]
fn ac07_a_run_passes_args_and_runs_in_dir() {
    let tmp = tempfile::tempdir().unwrap();
    let program = script(
        tmp.path(),
        "fake-git",
        "pwd\nfor a in \"$@\"; do echo \"arg:$a\"; done\n",
    );
    let work = tmp.path().join("work");
    std::fs::create_dir(&work).unwrap();
    let out = Cli::new(program, None, vec![], spawner())
        .run(&work, "fetch", &["fetch", "--prune", "a b"], &no_cancel())
        .unwrap();
    let got = lines(&out);
    let work = dunce::canonicalize(work).unwrap();
    assert_eq!(
        got,
        vec![
            work.to_str().unwrap(),
            "arg:fetch",
            "arg:--prune",
            "arg:a b"
        ]
    );
}

// --- AC-07.b: program missing ------------------------------------------------

#[test]
fn ac07_b_missing_program_is_not_installed() {
    let tmp = tempfile::tempdir().unwrap();
    let cli = Cli::new(tmp.path().join("no-such-git"), None, env(), spawner());
    let err = cli
        .run(tmp.path(), "fetch", &["fetch"], &no_cancel())
        .unwrap_err();
    assert_eq!(err, GitError::NotInstalled);
    assert_eq!(err.code(), "git.not_installed");
    assert!(!cli.available());
}

#[test]
fn ac07_b_available_is_true_for_the_real_git() {
    assert!(cli().available());
}

// --- AC-07.c: auth failure without a helper ------------------------------------

#[test]
fn ac07_c_fetch_to_a_401_server_is_auth_failed_within_10s() {
    let (_tmp, dir) = repo();
    let port = server_401();
    git(
        &dir,
        &[
            "remote",
            "add",
            "origin",
            &format!("http://127.0.0.1:{port}/r.git"),
        ],
    );
    let started = Instant::now();
    let err = cli().fetch(&dir, &no_cancel()).unwrap_err();
    assert!(
        started.elapsed() <= Duration::from_secs(10),
        "took {:?}",
        started.elapsed()
    );
    assert_eq!(err.code(), "git.auth_failed", "{err:?}");
    let GitError::AuthFailed { message } = err else {
        unreachable!()
    };
    assert!(!message.is_empty());
}

// --- AC-07.d: no upstream, nothing staged, identity missing ---------------------

#[test]
fn ac07_d_pull_on_a_branch_without_upstream_is_no_upstream() {
    let (_tmp, dir) = repo();
    let (_rtmp, _remote) = bare_remote(&dir);
    git(&dir, &["switch", "-q", "-c", "feat"]);
    let err = cli().pull(&dir, &no_cancel()).unwrap_err();
    assert_eq!(
        err,
        GitError::NoUpstream {
            branch: "feat".to_owned()
        }
    );
    assert_eq!(err.code(), "git.no_upstream");
}

#[test]
fn ac07_d_push_on_a_branch_without_upstream_is_no_upstream() {
    let (_tmp, dir) = repo();
    let (_rtmp, _remote) = bare_remote(&dir);
    git(&dir, &["switch", "-q", "-c", "feat"]);
    let err = cli().push(&dir, &no_cancel()).unwrap_err();
    assert_eq!(
        err,
        GitError::NoUpstream {
            branch: "feat".to_owned()
        }
    );
}

#[test]
fn ac07_d_commit_with_nothing_staged_is_nothing_to_commit() {
    let (_tmp, dir) = repo();
    std::fs::write(dir.join("README"), "changed but not staged\n").unwrap();
    let err = cli().commit(&dir, "m").unwrap_err();
    assert_eq!(err, GitError::NothingToCommit);
    assert_eq!(err.code(), "git.nothing_to_commit");
}

#[test]
fn ac07_d_commit_with_only_untracked_files_is_nothing_to_commit() {
    let (_tmp, dir) = repo();
    std::fs::write(dir.join("new.req.yaml"), "untracked\n").unwrap();
    let err = cli().commit(&dir, "m").unwrap_err();
    assert_eq!(err, GitError::NothingToCommit);
}

#[test]
fn ac07_d_commit_without_identity_is_identity_missing() {
    let (_tmp, dir) = repo();
    git(&dir, &["config", "user.useConfigOnly", "true"]);
    std::fs::write(dir.join("a.req.yaml"), "a\n").unwrap();
    git(&dir, &["add", "-A"]);
    let anonymous: Vec<(String, String)> = env()
        .into_iter()
        .filter(|(k, _)| !k.starts_with("GIT_AUTHOR_") && !k.starts_with("GIT_COMMITTER_"))
        .collect();
    let err = Cli::new("git".into(), None, anonymous, spawner())
        .commit(&dir, "m")
        .unwrap_err();
    assert_eq!(err, GitError::IdentityMissing);
    assert_eq!(err.code(), "git.identity_missing");
}

// --- AC-07.e: other failures ---------------------------------------------------

#[test]
fn ac07_e_switch_to_a_missing_branch_is_command_failed_with_trimmed_stderr() {
    let (_tmp, dir) = repo();
    let err = cli().switch(&dir, "nope", false).unwrap_err();
    assert_eq!(err.code(), "git.command_failed");
    let GitError::CommandFailed { step, message } = err else {
        unreachable!()
    };
    assert_eq!(step, "switch");
    assert!(message.contains("nope"), "{message:?}");
    assert_eq!(message, message.trim());
    assert!(!message.is_empty() && message.chars().count() <= 400);
    assert_eq!(git(&dir, &["branch", "--show-current"]).trim(), "main");
}

#[test]
fn ac07_e_a_branch_name_is_never_read_as_an_option() {
    let (_tmp, dir) = repo();
    git(&dir, &["switch", "-q", "-c", "feat"]);
    git(&dir, &["switch", "-q", "main"]);
    for name in ["--orphan=x", "--detach", "-"] {
        let err = cli().switch(&dir, name, false).unwrap_err();
        let GitError::CommandFailed { step, .. } = err else {
            panic!("{name:?}: expected CommandFailed, got {err:?}")
        };
        assert_eq!(step, "switch", "{name:?}");
        assert_eq!(
            git(&dir, &["branch", "--show-current"]).trim(),
            "main",
            "{name:?}"
        );
        assert!(dir.join("README").exists(), "{name:?} emptied the tree");
    }
}

#[cfg(unix)]
#[test]
fn ac07_e_message_is_stderr_trimmed_to_at_most_400_chars() {
    let tmp = tempfile::tempdir().unwrap();
    let long = "é".repeat(1000);
    let program = script(
        tmp.path(),
        "fake-git",
        &format!("echo out-text\necho '  {long}  ' >&2\nexit 1\n"),
    );
    let err = Cli::new(program, None, vec![], spawner())
        .run(tmp.path(), "push", &["push"], &no_cancel())
        .unwrap_err();
    let GitError::CommandFailed { step, message } = err else {
        panic!("expected CommandFailed, got {err:?}")
    };
    assert_eq!(step, "push");
    assert!(!message.is_empty());
    assert!(
        message.chars().count() <= 400,
        "{}",
        message.chars().count()
    );
    let head: String = long.chars().take(50).collect();
    assert!(message.contains(&head), "{message:?}");
}

#[cfg(unix)]
#[test]
fn ac07_e_message_falls_back_to_trimmed_stdout_when_stderr_is_empty() {
    let tmp = tempfile::tempdir().unwrap();
    let program = script(
        tmp.path(),
        "fake-git",
        "printf '\\n  stdout says why  \\n'\nprintf '  \\n' >&2\nexit 3\n",
    );
    let err = Cli::new(program, None, vec![], spawner())
        .run(tmp.path(), "pull", &["pull"], &no_cancel())
        .unwrap_err();
    assert_eq!(
        err,
        GitError::CommandFailed {
            step: "pull",
            message: "stdout says why".to_owned()
        }
    );
}

#[cfg(unix)]
#[test]
fn ac07_e_stderr_texts_are_classified_case_by_case() {
    let tmp = tempfile::tempdir().unwrap();
    let cases: [(&str, &str); 12] = [
        ("remote: Authentication failed for 'x'", "git.auth_failed"),
        (
            "fatal: could not read Username for 'http://h': No such device",
            "git.auth_failed",
        ),
        ("fatal: terminal prompts disabled", "git.auth_failed"),
        ("git@h: Permission denied (publickey).", "git.auth_failed"),
        (
            "fatal: no upstream configured for branch 'x'",
            "git.no_upstream",
        ),
        (
            "fatal: The current branch x has no upstream branch.",
            "git.no_upstream",
        ),
        (
            "There is no tracking information for the current branch.",
            "git.no_upstream",
        ),
        ("*** Please tell me who you are.", "git.identity_missing"),
        (
            "fatal: unable to auto-detect email address (got 'a@b.(none)')",
            "git.identity_missing",
        ),
        (
            "nothing to commit, working tree clean",
            "git.nothing_to_commit",
        ),
        (
            "no changes added to commit (use \"git add\")",
            "git.nothing_to_commit",
        ),
        (
            "nothing added to commit but untracked files present (use \"git add\" to track)",
            "git.nothing_to_commit",
        ),
    ];
    for (i, (stderr, code)) in cases.into_iter().enumerate() {
        let program = script(
            tmp.path(),
            &format!("fake-git-{i}"),
            &format!(
                "printf '%s\\n' \"{}\" >&2\nexit 1\n",
                stderr.replace('"', "\\\"")
            ),
        );
        let err = Cli::new(program, None, vec![], spawner())
            .run(tmp.path(), "fetch", &["fetch"], &no_cancel())
            .unwrap_err();
        assert_eq!(err.code(), code, "{stderr:?} -> {err:?}");
    }
}

// --- AC-07.f: cancel ------------------------------------------------------------

#[cfg(unix)]
#[test]
fn ac07_f_fetch_to_a_hanging_server_cancelled_after_300ms_is_cancelled_within_1s() {
    let (_tmp, dir) = repo();
    let port = server_hang();
    git(
        &dir,
        &[
            "remote",
            "add",
            "origin",
            &format!("http://127.0.0.1:{port}/r.git"),
        ],
    );
    let cancel = std::sync::Arc::new(AtomicBool::new(false));
    cancel_after(&cancel, Duration::from_millis(300));
    let started = Instant::now();
    let err = cli().fetch(&dir, &cancel).unwrap_err();
    assert_eq!(err, GitError::Cancelled);
    assert_eq!(err.code(), "git.cancelled");
    assert!(
        started.elapsed() <= Duration::from_millis(1300),
        "took {:?}",
        started.elapsed()
    );
}

/// Whether any process of group `pgid` is still alive.
#[cfg(unix)]
fn group_alive(pgid: i32) -> bool {
    // SAFETY: signal 0 only checks that the group exists.
    unsafe { libc::kill(-pgid, 0) == 0 }
}

#[cfg(unix)]
#[test]
fn ac07_f_cancel_kills_the_whole_process_group_of_the_command() {
    let tmp = tempfile::tempdir().unwrap();
    let pid_file = tmp.path().join("pids");
    let program = script(
        tmp.path(),
        "fake-git",
        "sleep 30 &\nchild=$!\necho \"$$ $child\" > \"$PID_FILE.tmp\"\n\
         mv \"$PID_FILE.tmp\" \"$PID_FILE\"\nwait\n",
    );
    let cli = Cli::new(
        program,
        None,
        vec![(
            "PID_FILE".to_owned(),
            pid_file.to_string_lossy().into_owned(),
        )],
        spawner(),
    );
    let cancel = std::sync::Arc::new(AtomicBool::new(false));
    let watcher = {
        let cancel = cancel.clone();
        let pid_file = pid_file.clone();
        std::thread::spawn(move || {
            let deadline = Instant::now() + Duration::from_secs(10);
            let pids = loop {
                if let Ok(s) = std::fs::read_to_string(&pid_file) {
                    break s;
                }
                assert!(Instant::now() < deadline, "the script never started");
                std::thread::sleep(Duration::from_millis(10));
            };
            let pids: Vec<i32> = pids
                .split_whitespace()
                .map(|p| p.parse().unwrap())
                .collect();
            // SAFETY: plain queries of process ids.
            let (group, session) = unsafe { (libc::getpgid(pids[0]), libc::getsid(pids[0])) };
            cancel.store(true, Ordering::SeqCst);
            (pids, group, session)
        })
    };
    let started = Instant::now();
    let err = cli
        .run(tmp.path(), "fetch", &["fetch"], &cancel)
        .unwrap_err();
    let cancelled_in = started.elapsed();
    let (pids, group, session) = watcher.join().unwrap();
    assert_eq!(err, GitError::Cancelled);
    assert_eq!(
        group, pids[0],
        "the command must lead its own process group"
    );
    assert_eq!(session, pids[0], "the command must lead its own session");
    assert!(
        cancelled_in <= Duration::from_secs(11),
        "took {cancelled_in:?}"
    );
    let deadline = Instant::now() + Duration::from_secs(1);
    while group_alive(pids[0]) && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(
        !group_alive(pids[0]),
        "the command's process group survived"
    );
}

#[cfg(unix)]
#[test]
fn ac07_f_cancel_returns_within_1s_even_when_a_grandchild_holds_the_pipes() {
    let tmp = tempfile::tempdir().unwrap();
    let program = script(tmp.path(), "fake-git", "sleep 30 &\nsleep 30\n");
    let cancel = std::sync::Arc::new(AtomicBool::new(false));
    cancel_after(&cancel, Duration::from_millis(300));
    let started = Instant::now();
    let err = Cli::new(program, None, vec![], spawner())
        .run(tmp.path(), "fetch", &["fetch"], &cancel)
        .unwrap_err();
    assert_eq!(err, GitError::Cancelled);
    assert!(
        started.elapsed() <= Duration::from_millis(1300),
        "took {:?}",
        started.elapsed()
    );
}

#[test]
fn ac07_f_cancel_set_before_the_run_is_cancelled() {
    let (_tmp, dir) = repo();
    let cancel = AtomicBool::new(true);
    let err = cli().run(&dir, "fetch", &["fetch"], &cancel).unwrap_err();
    assert_eq!(err, GitError::Cancelled);
}

// --- AC-07.g: helpers give git's results ----------------------------------------

#[test]
fn ac07_g_stage_then_unstage_changes_the_index() {
    let (_tmp, dir) = repo();
    std::fs::write(dir.join("a.req.yaml"), "a\n").unwrap();
    let cli = cli();
    cli.stage(&dir, &["a.req.yaml".to_owned()]).unwrap();
    assert_eq!(
        git(&dir, &["diff", "--cached", "--name-only"]).trim(),
        "a.req.yaml"
    );
    cli.unstage(&dir, &["a.req.yaml".to_owned()]).unwrap();
    assert_eq!(git(&dir, &["diff", "--cached", "--name-only"]).trim(), "");
    assert!(dir.join("a.req.yaml").exists());
}

#[test]
fn ac07_g_stage_records_deletions() {
    let (_tmp, dir) = repo();
    std::fs::remove_file(dir.join("README")).unwrap();
    cli().stage(&dir, &["README".to_owned()]).unwrap();
    assert_eq!(
        git(&dir, &["diff", "--cached", "--name-status"]).trim(),
        "D\tREADME"
    );
}

#[test]
fn ac07_g_unstage_before_the_first_commit_leaves_the_file_untracked() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("repo");
    std::fs::create_dir(&dir).unwrap();
    git(&dir, &["init", "-q"]);
    std::fs::write(dir.join("a.req.yaml"), "a\n").unwrap();
    let cli = cli();
    cli.stage(&dir, &["a.req.yaml".to_owned()]).unwrap();
    assert_eq!(
        git(&dir, &["status", "--porcelain"]).trim(),
        "A  a.req.yaml"
    );
    cli.unstage(&dir, &["a.req.yaml".to_owned()]).unwrap();
    assert_eq!(
        git(&dir, &["status", "--porcelain"]).trim(),
        "?? a.req.yaml"
    );
}

#[test]
fn ac07_g_commit_returns_the_new_sha_and_keeps_the_message() {
    let (_tmp, dir) = repo();
    std::fs::write(dir.join("a.req.yaml"), "a\n").unwrap();
    let cli = cli();
    cli.stage(&dir, &["a.req.yaml".to_owned()]).unwrap();
    let sha = cli.commit(&dir, "m1").unwrap();
    assert_eq!(git(&dir, &["log", "-1", "--format=%s"]).trim(), "m1");
    assert_eq!(sha, git(&dir, &["rev-parse", "HEAD"]).trim());

    std::fs::write(dir.join("b.req.yaml"), "b\n").unwrap();
    cli.stage(&dir, &["b.req.yaml".to_owned()]).unwrap();
    let message = "subject line\n\nbody with 'quotes' and \"double\"\n-x not a flag";
    cli.commit(&dir, message).unwrap();
    assert_eq!(git(&dir, &["log", "-1", "--format=%B"]).trim(), message);
}

#[test]
fn ac07_g_switch_creates_and_switches_branches() {
    let (_tmp, dir) = repo();
    let cli = cli();
    cli.switch(&dir, "feat", true).unwrap();
    assert_eq!(git(&dir, &["branch", "--show-current"]).trim(), "feat");
    cli.switch(&dir, "main", false).unwrap();
    assert_eq!(git(&dir, &["branch", "--show-current"]).trim(), "main");
}

#[test]
fn ac07_g_commit_merge_commits_the_prepared_merge_message() {
    let (_tmp, dir) = conflicted();
    std::fs::write(dir.join("a.txt"), "merged\n").unwrap();
    git(&dir, &["add", "a.txt"]);
    let sha = cli().commit_merge(&dir).unwrap();
    assert_eq!(sha, git(&dir, &["rev-parse", "HEAD"]).trim());
    assert_eq!(
        git(&dir, &["log", "-1", "--format=%s"]).trim(),
        "Merge branch 'feat'"
    );
    assert_eq!(
        git(&dir, &["log", "-1", "--format=%p"])
            .split_whitespace()
            .count(),
        2
    );
}

#[test]
fn ac07_g_take_resolves_the_file_to_one_side() {
    for (side, want) in [(GitSide::Ours, "mine\n"), (GitSide::Theirs, "theirs\n")] {
        let (_tmp, dir) = conflicted();
        cli().take(&dir, "a.txt", side).unwrap();
        assert_eq!(std::fs::read_to_string(dir.join("a.txt")).unwrap(), want);
        assert_eq!(
            git(&dir, &["diff", "--name-only", "--diff-filter=U"]).trim(),
            ""
        );
    }
}

#[test]
fn ac07_g_merge_abort_ends_the_merge() {
    let (_tmp, dir) = conflicted();
    cli().merge_abort(&dir).unwrap();
    assert!(!dir.join(".git/MERGE_HEAD").exists());
    assert_eq!(
        std::fs::read_to_string(dir.join("a.txt")).unwrap(),
        "mine\n"
    );
}

#[test]
fn ac07_g_remove_deletes_and_stages_the_file() {
    let (_tmp, dir) = conflicted();
    cli().remove(&dir, "a.txt").unwrap();
    assert!(!dir.join("a.txt").exists());
    assert_eq!(
        git(&dir, &["diff", "--name-only", "--diff-filter=U"]).trim(),
        ""
    );
}

#[test]
fn ac07_g_user_email_reads_the_repository_config() {
    let (_tmp, dir) = repo();
    let cli = cli();
    assert_eq!(cli.user_email(&dir), None);
    git(&dir, &["config", "user.email", "bob@example.test"]);
    assert_eq!(cli.user_email(&dir), Some("bob@example.test".to_owned()));
}

#[test]
fn ac07_g_push_fetch_and_pull_move_commits_through_the_remote() {
    let (_tmp, dir) = repo();
    let (_rtmp, remote) = bare_remote(&dir);
    let cli = cli();
    std::fs::write(dir.join("a.req.yaml"), "a\n").unwrap();
    cli.stage(&dir, &["a.req.yaml".to_owned()]).unwrap();
    cli.commit(&dir, "pushed").unwrap();
    cli.push(&dir, &no_cancel()).unwrap();
    let remote_dir = remote.to_string_lossy().into_owned();
    assert_eq!(
        git(
            &dir,
            &["--git-dir", &remote_dir, "log", "-1", "--format=%s"]
        )
        .trim(),
        "pushed"
    );

    let other_tmp = tempfile::tempdir().unwrap();
    let other = other_tmp.path().join("other");
    git(
        other_tmp.path(),
        &["clone", "-q", &remote_dir, &other.to_string_lossy()],
    );
    std::fs::write(other.join("b.req.yaml"), "b\n").unwrap();
    git(&other, &["add", "-A"]);
    git(&other, &["commit", "-q", "-m", "theirs"]);
    git(&other, &["push", "-q"]);

    cli.fetch(&dir, &no_cancel()).unwrap();
    assert!(!dir.join("b.req.yaml").exists());
    assert_eq!(
        git(&dir, &["rev-list", "--count", "HEAD..@{u}"]).trim(),
        "1"
    );
    cli.pull(&dir, &no_cancel()).unwrap();
    assert_eq!(
        std::fs::read_to_string(dir.join("b.req.yaml")).unwrap(),
        "b\n"
    );
    assert_eq!(
        git(&dir, &["rev-list", "--count", "HEAD..@{u}"]).trim(),
        "0"
    );
}
