//! Repositories for the tests, made with the `git` command line in an isolated
//! environment: no global or system config, identity `Ada <ada@example.test>`.

use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus};
use std::sync::Arc;

use sendrook_process::{EnvOp, Group, Io, Spec};

use crate::{Cli, GitCommand, GitEnv, GitSpawner};

/// Starts the commands of [`Cli`] with the process crate, as the engine does.
struct ProcessSpawner;

fn spec(cmd: GitCommand<'_>) -> Spec {
    let streams = if cmd.piped { Io::Piped } else { Io::Null };
    let mut spec = Spec::new(cmd.program);
    spec.args = cmd.args.into_iter().map(ToOwned::to_owned).collect();
    spec.cwd = cmd.dir.map(Path::to_owned);
    spec.env = cmd
        .env
        .into_iter()
        .map(|op| match op {
            GitEnv::Set(k, v) => EnvOp::Set(k.to_owned(), v.to_owned()),
            GitEnv::Remove(k) => EnvOp::Remove(k.to_owned()),
        })
        .collect();
    spec.stdin = Io::Null;
    spec.stdout = streams;
    spec.stderr = streams;
    if cmd.detach {
        spec.group = Group::NewSession;
    }
    spec
}

/// Runs `start` again while the program is "text file busy". A test writes its fake
/// `git` script and runs it at once; a process another test thread forks meanwhile
/// holds the script's write handle until it execs, and Linux refuses to run a file
/// open for writing.
fn unbusy<T>(mut start: impl FnMut() -> std::io::Result<T>) -> std::io::Result<T> {
    for _ in 0..50 {
        match start() {
            Err(e) if e.kind() == std::io::ErrorKind::ExecutableFileBusy => {
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            other => return other,
        }
    }
    start()
}

impl GitSpawner for ProcessSpawner {
    fn spawn(&self, cmd: GitCommand<'_>) -> std::io::Result<Child> {
        let spec = spec(cmd);
        unbusy(|| sendrook_process::spawn(&spec))
    }

    fn status(&self, cmd: GitCommand<'_>) -> std::io::Result<ExitStatus> {
        let spec = spec(cmd);
        unbusy(|| sendrook_process::status(&spec))
    }

    fn kill_tree(&self, child: &mut Child) {
        sendrook_process::kill_tree(child);
    }
}

/// The spawner of the tests' [`Cli`]s.
pub fn spawner() -> Arc<dyn GitSpawner> {
    Arc::new(ProcessSpawner)
}

/// The isolated Git environment of the tests.
pub fn env() -> Vec<(String, String)> {
    let global = if cfg!(windows) {
        let empty = std::env::temp_dir().join("sendrook-git-empty-config");
        std::fs::write(&empty, "").unwrap();
        empty.to_string_lossy().into_owned()
    } else {
        "/dev/null".to_owned()
    };
    [
        ("GIT_CONFIG_GLOBAL", global.as_str()),
        ("GIT_CONFIG_NOSYSTEM", "1"),
        ("GIT_AUTHOR_NAME", "Ada"),
        ("GIT_AUTHOR_EMAIL", "ada@example.test"),
        ("GIT_COMMITTER_NAME", "Ada"),
        ("GIT_COMMITTER_EMAIL", "ada@example.test"),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_owned(), v.to_owned()))
    .collect()
}

/// `git <args>` in `dir` with [`env`], `main` as the default branch and no line
/// ending conversion: its stdout. Panics when it fails.
pub fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .args(["-c", "init.defaultBranch=main", "-c", "core.autocrlf=false"])
        .args(args)
        .current_dir(dir)
        .envs(env())
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// A repository on `main` whose first commit `init` holds `README`.
pub fn repo() -> (tempfile::TempDir, PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("repo");
    std::fs::create_dir(&dir).unwrap();
    git(&dir, &["init", "-q"]);
    std::fs::write(dir.join("README"), "readme\n").unwrap();
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-q", "-m", "init"]);
    (tmp, dir)
}

/// A bare repository made the `origin` of `repo`, with `main` pushed to it and
/// set as its upstream.
pub fn bare_remote(repo: &Path) -> (tempfile::TempDir, PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let remote = tmp.path().join("remote.git");
    git(
        tmp.path(),
        &["init", "-q", "--bare", &remote.to_string_lossy()],
    );
    git(
        repo,
        &["remote", "add", "origin", &remote.to_string_lossy()],
    );
    git(repo, &["push", "-q", "-u", "origin", "main"]);
    (tmp, remote)
}

/// The `git` command line with [`env`].
pub fn cli() -> Cli {
    Cli::new("git".into(), None, env(), spawner())
}
