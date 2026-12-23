//! `sendrook_git` through its public API on repositories built with the git command
//! line: status relative to a workspace folder, upstream counts, branches, log, diffs,
//! conflict stages, and the `Cli` environment, error mapping and cancel.

use std::path::Path;
use std::sync::atomic::AtomicBool;
#[cfg(unix)]
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use sendrook_git::{Cli, GitError, Repo};
use sendrook_model::{GitFile, GitFileState, GitRepo};

use super::support::*;

fn open(dir: &Path) -> Repo {
    Repo::discover(dir)
        .unwrap()
        .unwrap_or_else(|| panic!("no repo at {}", dir.display()))
}

fn status(dir: &Path) -> (GitRepo, Vec<GitFile>) {
    open(dir).status().unwrap()
}

fn entry<'a>(files: &'a [GitFile], path: &str) -> &'a GitFile {
    files
        .iter()
        .find(|f| f.path == path)
        .unwrap_or_else(|| panic!("no {path} in {files:#?}"))
}

fn commit_all(dir: &Path, message: &str) {
    git(dir, &["add", "-A"]);
    git(dir, &["commit", "-q", "-m", message]);
}

fn never() -> AtomicBool {
    AtomicBool::new(false)
}

// ---------------------------------------------------------------- AC-03

#[test]
fn ac03_a_paths_are_relative_to_the_workspace_folder() {
    let (_tmp, dir) = lib_repo();
    write(&dir, "root.req.yaml", "a\n");
    assert_eq!(open(&dir).prefix(), "");
    let (_, files) = status(&dir);
    entry(&files, "root.req.yaml");

    write(&dir, "api/a.req.yaml", "a\n");
    write(&dir, "other/b.req.yaml", "b\n");
    let api = open(&dir.join("api"));
    assert_eq!(api.prefix(), "api/");
    let (_, files) = api.status().unwrap();
    entry(&files, "a.req.yaml");
    assert!(
        files
            .iter()
            .all(|f| !f.path.contains("other/") && !f.path.starts_with("api/")),
        "{files:#?}"
    );
    assert!(
        files.iter().all(|f| f.path != "root.req.yaml"),
        "{files:#?}"
    );
}

#[test]
fn ac03_b_staged_and_unstaged_flags() {
    let (_tmp, dir) = lib_repo();
    for f in ["a.req.yaml", "b.req.yaml", "c.req.yaml"] {
        write(&dir, f, "one\n");
    }
    commit_all(&dir, "files");
    write(&dir, "a.req.yaml", "two\n");
    write(&dir, "b.req.yaml", "two\n");
    git(&dir, &["add", "b.req.yaml"]);
    write(&dir, "b.req.yaml", "three\n");
    write(&dir, "c.req.yaml", "two\n");
    git(&dir, &["add", "c.req.yaml"]);
    let (_, files) = status(&dir);
    let a = entry(&files, "a.req.yaml");
    assert_eq!(
        (&a.state, a.staged, a.unstaged),
        (&GitFileState::Modified, false, true)
    );
    let b = entry(&files, "b.req.yaml");
    assert_eq!(
        (&b.state, b.staged, b.unstaged),
        (&GitFileState::Modified, true, true)
    );
    let c = entry(&files, "c.req.yaml");
    assert_eq!(
        (&c.state, c.staged, c.unstaged),
        (&GitFileState::Modified, true, false)
    );
    assert!(files.iter().all(|f| f.item.is_none()), "{files:#?}");
}

#[test]
fn ac03_c_deleted_and_new_files_in_a_new_folder() {
    let (_tmp, dir) = lib_repo();
    write(&dir, "c.req.yaml", "c\n");
    commit_all(&dir, "c");
    std::fs::remove_file(dir.join("c.req.yaml")).unwrap();
    write(&dir, "d/e.req.yaml", "e\n");
    write(&dir, "d/f.req.yaml", "f\n");
    let (_, files) = status(&dir);
    assert_eq!(entry(&files, "c.req.yaml").state, GitFileState::Deleted);
    for p in ["d/e.req.yaml", "d/f.req.yaml"] {
        let e = entry(&files, p);
        assert_eq!((&e.state, e.staged), (&GitFileState::New, false), "{e:?}");
    }
    assert!(
        files.iter().all(|f| f.path != "d" && f.path != "d/"),
        "{files:#?}"
    );
}

#[test]
fn ac03_d_git_mv_is_one_renamed_entry() {
    let (_tmp, dir) = lib_repo();
    write(&dir, "x.req.yaml", "name: x\nurl: u\n");
    commit_all(&dir, "x");
    git(&dir, &["mv", "x.req.yaml", "y.req.yaml"]);
    let (_, files) = status(&dir);
    assert_eq!(
        files,
        vec![GitFile {
            path: "y.req.yaml".into(),
            from: Some("x.req.yaml".into()),
            state: GitFileState::Renamed,
            staged: true,
            unstaged: false,
            item: None,
        }]
    );
}

#[test]
fn ac03_e_ignored_files_are_left_out_and_files_are_sorted() {
    let (_tmp, dir) = lib_repo();
    write(&dir, ".gitignore", ".sendrook/local.yaml\n");
    commit_all(&dir, "ignore");
    write(&dir, ".sendrook/local.yaml", "x: 1\n");
    for f in ["z.req.yaml", "a.req.yaml", "m/b.req.yaml"] {
        write(&dir, f, "x\n");
    }
    let (_, files) = status(&dir);
    assert!(
        files.iter().all(|f| f.path != ".sendrook/local.yaml"),
        "{files:#?}"
    );
    let paths: Vec<&str> = files.iter().map(|f| f.path.as_str()).collect();
    let mut sorted = paths.clone();
    sorted.sort();
    assert_eq!(paths, sorted);
    assert_eq!(paths.len(), 3, "{paths:?}");
}

#[test]
fn ac03_f_outside_any_repo_and_unborn_repo() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = dunce::canonicalize(tmp.path()).unwrap();
    assert!(Repo::discover(&dir).unwrap().is_none());

    git(&dir, &["init", "-q"]);
    write(&dir, "a.req.yaml", "a\n");
    write(&dir, "sendrook.yaml", "name: x\n");
    let (repo, files) = status(&dir);
    assert_eq!(files.len(), 2, "{files:#?}");
    assert!(
        files.iter().all(|f| f.state == GitFileState::New),
        "{files:#?}"
    );
    assert_eq!(repo.branch.as_deref(), Some("main"));
    assert_eq!(repo.head, None);
    assert_eq!(repo.ahead, 0);
}

// ---------------------------------------------------------------- AC-04

#[test]
fn ac04_a_ahead_and_behind_the_upstream() {
    let (_tmp, dir) = lib_repo();
    let (_rtmp, r) = lib_remote(&dir);
    write(&dir, "a.req.yaml", "a\n");
    commit_all(&dir, "local");
    let (repo, _) = status(&dir);
    assert_eq!(repo.upstream.as_deref(), Some("origin/main"));
    assert_eq!((repo.ahead, repo.behind), (1, 0));

    git(&dir, &["push", "-q"]);
    let (_ttmp, t) = clone_of(&r);
    write(&t, "t.req.yaml", "t\n");
    commit_all(&t, "teammate");
    git(&t, &["push", "-q"]);
    git(&dir, &["fetch", "-q"]);
    let (repo, _) = status(&dir);
    assert_eq!((repo.ahead, repo.behind), (0, 1));
}

#[test]
fn ac04_b_no_upstream_and_detached_head() {
    let (_tmp, dir) = lib_repo();
    let (_rtmp, _r) = lib_remote(&dir);
    git(&dir, &["switch", "-q", "-c", "lone"]);
    let (repo, _) = status(&dir);
    assert_eq!(repo.branch.as_deref(), Some("lone"));
    assert_eq!((repo.upstream, repo.ahead, repo.behind), (None, 0, 0));

    git(&dir, &["checkout", "-q", "--detach"]);
    let sha = git(&dir, &["rev-parse", "HEAD"]);
    let (repo, _) = status(&dir);
    assert_eq!(repo.branch, None);
    assert_eq!(repo.head.as_deref(), Some(&sha.trim()[..7]));
}

#[test]
fn ac04_c_branches_sorted_with_one_current() {
    let (_tmp, dir) = lib_repo();
    let (_rtmp, _r) = lib_remote(&dir);
    git(&dir, &["branch", "zeta"]);
    git(&dir, &["branch", "alpha"]);
    write(&dir, "a.req.yaml", "a\n");
    commit_all(&dir, "ahead");
    let branches = open(&dir).branches().unwrap();
    let names: Vec<&str> = branches.iter().map(|b| b.name.as_str()).collect();
    assert_eq!(names, ["alpha", "main", "zeta"]);
    assert_eq!(branches.iter().filter(|b| b.current).count(), 1);
    let main = &branches[1];
    assert!(main.current);
    assert_eq!(main.upstream.as_deref(), Some("origin/main"));
    assert_eq!((main.ahead, main.behind), (1, 0));
    assert_eq!(branches[0].upstream, None);
    assert_eq!((branches[0].ahead, branches[0].behind), (0, 0));
}

#[test]
fn ac04_d_log_newest_first_with_mine() {
    let (_tmp, dir) = lib_repo();
    write(&dir, "a.req.yaml", "a\n");
    commit_all(&dir, "second\n\nbody text");
    write(&dir, "b.req.yaml", "b\n");
    commit_all(&dir, "third");
    let repo = open(&dir);
    let log = repo.log(2, Some("ada@example.test")).unwrap();
    assert_eq!(log.len(), 2, "{log:#?}");
    let head = git(&dir, &["rev-parse", "HEAD"]);
    assert_eq!(log[0].id, head.trim());
    assert_eq!(log[0].summary, "third");
    assert_eq!(log[1].summary, "second");
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64;
    for c in &log {
        assert_eq!(c.short.len(), 7);
        assert_eq!(c.short, c.id[..7]);
        assert_eq!(c.author, "Ada");
        assert!(c.mine);
        assert!((now_ms - c.time_ms).abs() < 3_600_000, "{c:?}");
    }
    let other = repo.log(2, Some("bob@example.test")).unwrap();
    assert!(other.iter().all(|c| !c.mine), "{other:#?}");

    let tmp = tempfile::tempdir().unwrap();
    git(tmp.path(), &["init", "-q"]);
    assert_eq!(open(tmp.path()).log(5, None).unwrap(), vec![]);
}

// ---------------------------------------------------------------- AC-05

#[test]
fn ac05_a_unstaged_diff_is_bare_hunks() {
    let (_tmp, dir) = lib_repo();
    write(&dir, "a.req.yaml", "a\nb\n");
    commit_all(&dir, "a");
    write(&dir, "a.req.yaml", "a\nc\n");
    let d = open(&dir).diff("a.req.yaml", false).unwrap();
    assert_eq!(d.path, "a.req.yaml");
    assert!(!d.staged && !d.binary);
    assert_eq!(d.text, "@@ -1,2 +1,2 @@\n a\n-b\n+c\n");
    for header in ["diff --git", "---", "+++"] {
        assert!(!d.text.lines().any(|l| l.starts_with(header)), "{}", d.text);
    }
}

#[test]
fn ac05_b_staged_diff_is_head_to_index() {
    let (_tmp, dir) = lib_repo();
    write(&dir, "a.req.yaml", "a\nb\n");
    commit_all(&dir, "a");
    write(&dir, "a.req.yaml", "a\nc\n");
    git(&dir, &["add", "a.req.yaml"]);
    write(&dir, "a.req.yaml", "a\nd\n");
    let d = open(&dir).diff("a.req.yaml", true).unwrap();
    assert!(d.staged);
    assert_eq!(d.text, "@@ -1,2 +1,2 @@\n a\n-b\n+c\n");
}

#[test]
fn ac05_c_untracked_file_diff() {
    let (_tmp, dir) = lib_repo();
    write(&dir, "x.req.yaml", "x\n");
    let d = open(&dir).diff("x.req.yaml", false).unwrap();
    assert_eq!(d.text, "@@ -0,0 +1 @@\n+x\n");
}

#[test]
fn ac05_d_binary_and_unchanged_files() {
    let (_tmp, dir) = lib_repo();
    std::fs::write(dir.join("bin.dat"), b"a\0b\n").unwrap();
    write(&dir, "same.req.yaml", "same\n");
    commit_all(&dir, "files");
    std::fs::write(dir.join("bin.dat"), b"a\0c\n").unwrap();
    let repo = open(&dir);
    let d = repo.diff("bin.dat", false).unwrap();
    assert!(d.binary);
    assert_eq!(d.text, "");
    let d = repo.diff("same.req.yaml", false).unwrap();
    assert!(!d.binary);
    assert_eq!(d.text, "");
}

// ---------------------------------------------------------------- AC-06

/// `main` and branch `other` both change `f` from `base`; `git merge other` stops.
/// `ours`/`theirs` `None` = that side deletes the file; `base` `None` = add/add.
fn conflicted(
    base: Option<&str>,
    ours: Option<&str>,
    theirs: Option<&str>,
) -> (tempfile::TempDir, std::path::PathBuf) {
    let (tmp, dir) = lib_repo();
    if let Some(b) = base {
        write(&dir, "f.req.yaml", b);
        commit_all(&dir, "base");
    }
    git(&dir, &["switch", "-q", "-c", "other"]);
    match theirs {
        Some(t) => write(&dir, "f.req.yaml", t),
        None => {
            git(&dir, &["rm", "-q", "f.req.yaml"]);
        }
    }
    commit_all(&dir, "theirs");
    git(&dir, &["switch", "-q", "main"]);
    match ours {
        Some(o) => write(&dir, "f.req.yaml", o),
        None => {
            git(&dir, &["rm", "-q", "f.req.yaml"]);
        }
    }
    commit_all(&dir, "ours");
    let out = git_out(&dir, &["merge", "other"]);
    assert!(!out.status.success(), "merge did not conflict");
    (tmp, dir)
}

#[test]
fn ac06_a_edit_edit_conflict_reads_the_three_stages() {
    let (_tmp, dir) = conflicted(Some("line\n"), Some("ours\n"), Some("theirs\n"));
    let blobs = open(&dir)
        .conflict("f.req.yaml")
        .unwrap()
        .expect("conflict");
    assert_eq!(blobs.base.as_deref(), Some(&b"line\n"[..]));
    assert_eq!(blobs.ours.as_deref(), Some(&b"ours\n"[..]));
    assert_eq!(blobs.theirs.as_deref(), Some(&b"theirs\n"[..]));
    for side in [&blobs.base, &blobs.ours, &blobs.theirs] {
        let text = String::from_utf8_lossy(side.as_deref().unwrap());
        assert!(!text.contains("<<<<<<<"), "{text}");
    }
}

#[test]
fn ac06_b_modify_delete_and_add_add() {
    let (_tmp, dir) = conflicted(Some("line\n"), Some("ours\n"), None);
    let blobs = open(&dir)
        .conflict("f.req.yaml")
        .unwrap()
        .expect("conflict");
    assert_eq!(blobs.ours.as_deref(), Some(&b"ours\n"[..]));
    assert_eq!(blobs.theirs, None);
    assert!(blobs.base.is_some());

    let (_tmp2, dir) = conflicted(None, Some("ours\n"), Some("theirs\n"));
    let blobs = open(&dir)
        .conflict("f.req.yaml")
        .unwrap()
        .expect("conflict");
    assert_eq!(blobs.base, None);
    assert_eq!(blobs.ours.as_deref(), Some(&b"ours\n"[..]));
    assert_eq!(blobs.theirs.as_deref(), Some(&b"theirs\n"[..]));
}

#[test]
fn ac06_c_conflicted_state_and_clean_path() {
    let (_tmp, dir) = conflicted(Some("line\n"), Some("ours\n"), Some("theirs\n"));
    let repo = open(&dir);
    let (_, files) = repo.status().unwrap();
    let f = entry(&files, "f.req.yaml");
    assert_eq!(
        (&f.state, f.staged, f.unstaged),
        (&GitFileState::Conflicted, false, true)
    );
    assert!(repo.conflict("README").unwrap().is_none());
}

// ---------------------------------------------------------------- AC-07

#[cfg(unix)]
fn script(dir: &Path, name: &str, body: &str) -> std::path::PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let path = dir.join(name);
    std::fs::write(&path, format!("#!/bin/sh\n{body}")).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}

#[cfg(unix)]
#[test]
fn ac07_a_every_command_gets_the_fixed_environment_and_null_stdin() {
    static PARENT: std::sync::Once = std::sync::Once::new();
    // SAFETY: set once, before the child is spawned; tests only read it through Cli.
    PARENT.call_once(|| unsafe { std::env::set_var("SSH_ASKPASS", "/usr/bin/false") });
    let tmp = tempfile::tempdir().unwrap();
    let program = script(
        tmp.path(),
        "fake-git",
        "env\nprintf 'STDIN=<%s>\\n' \"$(head -c 16)\"\n",
    );
    let cli = Cli::new(
        program,
        None,
        vec![("EXTRA_VAR".into(), "1".into())],
        spawner(),
    );
    let out = cli.run(tmp.path(), "fetch", &["fetch"], &never()).unwrap();
    let lines: Vec<&str> = out.lines().collect();
    for want in [
        "GIT_TERMINAL_PROMPT=0",
        "GIT_OPTIONAL_LOCKS=0",
        "LC_ALL=C",
        "GIT_ASKPASS=",
        "GIT_LITERAL_PATHSPECS=1",
        "EXTRA_VAR=1",
        "STDIN=<>",
    ] {
        assert!(lines.contains(&want), "no {want} in {out}");
    }
    assert!(
        !lines.iter().any(|l| l.starts_with("SSH_ASKPASS=")),
        "SSH_ASKPASS leaked: {out}"
    );
}

#[test]
fn ac07_b_missing_program_is_not_installed() {
    let tmp = tempfile::tempdir().unwrap();
    let missing = Cli::new(missing_program(), None, git_env(), spawner());
    assert!(!missing.available());
    let e = missing
        .run(tmp.path(), "status", &["status"], &never())
        .unwrap_err();
    assert_eq!(e, GitError::NotInstalled);
    assert_eq!(e.code(), "git.not_installed");
    assert!(cli().available());
}

#[test]
fn ac07_c_401_without_credential_helper_is_auth_failed_quickly() {
    let port = unauthorized_server();
    let (_tmp, dir) = lib_repo();
    let url = format!("http://127.0.0.1:{port}/r.git");
    git(&dir, &["remote", "add", "origin", &url]);
    let started = Instant::now();
    let e = cli().fetch(&dir, &never()).unwrap_err();
    assert!(
        started.elapsed() <= Duration::from_secs(10),
        "{:?}",
        started.elapsed()
    );
    assert!(matches!(e, GitError::AuthFailed { .. }), "{e:?}");
    assert_eq!(e.code(), "git.auth_failed");
}

#[test]
fn ac07_d_no_upstream_nothing_to_commit_identity_missing() {
    let (_tmp, dir) = lib_repo();
    let (_rtmp, _r) = lib_remote(&dir);
    git(&dir, &["switch", "-q", "-c", "lone"]);
    let cli = cli();
    let want = GitError::NoUpstream {
        branch: "lone".into(),
    };
    assert_eq!(cli.push(&dir, &never()).unwrap_err(), want);
    assert_eq!(cli.pull(&dir, &never()).unwrap_err(), want);
    assert_eq!(want.code(), "git.no_upstream");

    let e = cli.commit(&dir, "nothing").unwrap_err();
    assert_eq!(e, GitError::NothingToCommit);
    assert_eq!(e.code(), "git.nothing_to_commit");

    write(&dir, "a.req.yaml", "a\n");
    let anon = Cli::new("git".into(), None, no_identity_env(), spawner());
    anon.stage(&dir, &["a.req.yaml".into()]).unwrap();
    let e = anon.commit(&dir, "who").unwrap_err();
    assert_eq!(e, GitError::IdentityMissing);
    assert_eq!(e.code(), "git.identity_missing");
}

#[test]
fn ac07_e_other_failures_are_command_failed_with_stderr() {
    let (_tmp, dir) = lib_repo();
    let own = git_out(&dir, &["switch", "no-such-branch"]);
    assert!(!own.status.success());
    let stderr = String::from_utf8_lossy(&own.stderr).trim().to_owned();
    match cli().switch(&dir, "no-such-branch", false).unwrap_err() {
        GitError::CommandFailed { step, message } => {
            assert_eq!(step, "switch");
            assert!(!message.is_empty());
            assert!(message.chars().count() <= 400, "{message}");
            assert_eq!(message, stderr);
        }
        other => panic!("{other:?}"),
    }
}

#[cfg(unix)]
#[test]
fn ac07_f_cancel_stops_a_hanging_fetch_and_its_process_group() {
    let port = hanging_server();
    let (_tmp, dir) = lib_repo();
    let url = format!("http://127.0.0.1:{port}/r.git");
    git(&dir, &["remote", "add", "origin", &url]);
    let cancel = std::sync::Arc::new(AtomicBool::new(false));
    let flag = cancel.clone();
    let setter = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(300));
        flag.store(true, Ordering::SeqCst);
        Instant::now()
    });
    let e = cli().fetch(&dir, &cancel).unwrap_err();
    let done = Instant::now();
    let set_at = setter.join().unwrap();
    assert_eq!(e, GitError::Cancelled);
    assert_eq!(e.code(), "git.cancelled");
    assert!(
        done.duration_since(set_at) <= CANCEL_BUDGET,
        "{:?}",
        done.duration_since(set_at)
    );

    // A command whose own child keeps running: cancel kills the whole group.
    let tmp = tempfile::tempdir().unwrap();
    let pidfile = tmp.path().join("pid");
    let program = script(
        tmp.path(),
        "slow-git",
        "sleep 30 &\necho $! > \"$CHILD_PIDFILE\"\nwait\n",
    );
    let cli = Cli::new(
        program,
        None,
        vec![(
            "CHILD_PIDFILE".into(),
            pidfile.to_string_lossy().into_owned(),
        )],
        spawner(),
    );
    let cancel = std::sync::Arc::new(AtomicBool::new(false));
    let flag = cancel.clone();
    let watch = pidfile.clone();
    let setter = std::thread::spawn(move || {
        let until = Instant::now() + WAIT;
        while !std::fs::read_to_string(&watch).is_ok_and(|s| s.ends_with('\n')) {
            assert!(Instant::now() < until, "the child never started");
            std::thread::sleep(Duration::from_millis(10));
        }
        std::thread::sleep(Duration::from_millis(300));
        flag.store(true, Ordering::SeqCst);
        Instant::now()
    });
    let e = cli
        .run(tmp.path(), "fetch", &["fetch"], &cancel)
        .unwrap_err();
    let done = Instant::now();
    let set_at = setter.join().unwrap();
    assert_eq!(e, GitError::Cancelled);
    assert!(done.duration_since(set_at) <= CANCEL_BUDGET);
    let pid: i32 = std::fs::read_to_string(&pidfile)
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    let until = Instant::now() + CANCEL_BUDGET;
    // SAFETY: signal 0 only probes whether the process exists.
    while unsafe { libc::kill(pid, 0) } == 0 {
        assert!(
            Instant::now() < until,
            "child {pid} of the cancelled command still runs"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn ac07_g_stage_unstage_commit_switch() {
    let (_tmp, dir) = lib_repo();
    let cli = cli();
    write(&dir, "a.req.yaml", "a\n");
    cli.stage(&dir, &["a.req.yaml".into()]).unwrap();
    assert_eq!(
        git(&dir, &["diff", "--cached", "--name-only"]).trim(),
        "a.req.yaml"
    );
    cli.unstage(&dir, &["a.req.yaml".into()]).unwrap();
    assert_eq!(git(&dir, &["diff", "--cached", "--name-only"]).trim(), "");
    cli.stage(&dir, &["a.req.yaml".into()]).unwrap();
    let sha = cli.commit(&dir, "m1").unwrap();
    assert_eq!(git(&dir, &["log", "-1", "--format=%s"]).trim(), "m1");
    assert_eq!(sha.trim(), git(&dir, &["rev-parse", "HEAD"]).trim());
    cli.switch(&dir, "feat", true).unwrap();
    assert_eq!(git(&dir, &["branch", "--show-current"]).trim(), "feat");
}
