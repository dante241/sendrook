//! Source control of the open workspace: status and its subscribers, local
//! changes, branches, sync with the upstream and merge conflicts, read with
//! `sendrook-git` and changed through the `git` command line. Also what New
//! Workspace asks of Git: whether it is installed, and a repository with a first
//! commit of the workspace files.

mod conflict;
mod init;
mod ops;
mod status;
mod sync;

use std::collections::HashMap;
use std::ffi::OsStr;
use std::path::{Component, Path, PathBuf};
use std::process::Output;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, OnceLock, PoisonError, Weak};

use sendrook_git::{Cli, FIXED_ENV, GitCommand, GitEnv, GitSpawner, REMOVED_ENV, Repo};
use sendrook_model::{Diagnostic, GitStatus, Id};
use sendrook_process::{EnvOp, Group, Io, Spec};
use tokio::sync::broadcast;

use crate::{Engine, EngineError, EngineShared, Paths};

/// The Git program looked up when `SharedOptions.git_program` is `None`.
pub(crate) const GIT: &str = "git";

/// `.gitignore` entries a new workspace gets when asked for one, on top of the
/// `.sendrook/` and `.env` lines every save keeps there.
pub(crate) const GITIGNORE_GENERAL: [&str; 4] = [".env.local", ".DS_Store", "Thumbs.db", "*.log"];

/// Source control state of an engine, shared with its watcher: the status sent to
/// [`Engine::subscribe_git`] subscribers, one Git operation at a time, the cancel
/// flags of running syncs and the refresh loop.
pub(crate) struct GitState {
    pub(crate) events: broadcast::Sender<GitStatus>,
    /// Held while a Git operation changes the repository.
    pub(crate) ops: tokio::sync::Mutex<()>,
    /// Cancel flag of each running sync, by operation id.
    pub(crate) cancels: Mutex<HashMap<Id, Arc<AtomicBool>>>,
    pub(crate) refresh: Mutex<RefreshState>,
    /// The status last sent to subscribers.
    pub(crate) last: Mutex<Option<GitStatus>>,
    /// Whether the Git program runs, asked once.
    pub(crate) available: OnceLock<bool>,
    /// Root and file index of the open session (the engine's own `Arc`).
    pub(crate) paths: Arc<Paths>,
    /// Options of the program, its environment and `PATH`.
    pub(crate) shared: Weak<EngineShared>,
}

/// The refresh loop: one status read running, at most one more asked for.
#[derive(Debug, Default)]
pub(crate) struct RefreshState {
    pub(crate) running: bool,
    pub(crate) pending: bool,
}

impl GitState {
    pub(crate) fn new(paths: Arc<Paths>, shared: Weak<EngineShared>) -> GitState {
        GitState {
            events: broadcast::channel(16).0,
            ops: tokio::sync::Mutex::new(()),
            cancels: Mutex::default(),
            refresh: Mutex::default(),
            last: Mutex::default(),
            available: OnceLock::new(),
            paths,
            shared,
        }
    }
}

impl Engine {
    /// The Git command line of this engine; `git.not_installed` when it does not run.
    /// Blocking: resolving the `PATH` and the first availability check run processes.
    pub(crate) fn git_cli(&self) -> Result<Cli, EngineError> {
        let cli = cli(&self.shared);
        if *self.git.available.get_or_init(|| cli.available()) {
            Ok(cli)
        } else {
            Err(EngineError::GitNotInstalled)
        }
    }

    /// The workspace root and the repository holding it; `git.not_a_repo` outside one.
    pub(crate) async fn git_repo(&self) -> Result<(PathBuf, Repo), EngineError> {
        let root = self
            .paths
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .map(|(root, _)| root.clone())
            .ok_or(EngineError::NoWorkspace)?;
        self.blocking(move || match Repo::discover(&root)? {
            Some(repo) => Ok((root, repo)),
            None => Err(EngineError::GitNotARepo),
        })
        .await?
    }

    /// Every later source control status of the open workspace that differs from the
    /// one sent before.
    pub fn subscribe_git(&self) -> broadcast::Receiver<GitStatus> {
        self.git.events.subscribe()
    }
}

/// `path` (relative to `root`, `/` separated) normalized: `.` and empty parts
/// dropped. `workspace.path_outside` for an empty, absolute or `..` path, or one
/// whose existing target resolves outside `root` through a link.
pub(crate) fn rel_path(root: &Path, path: &str) -> Result<String, EngineError> {
    let outside = || EngineError::PathOutside {
        path: PathBuf::from(path),
    };
    let mut parts = vec![];
    for c in Path::new(path).components() {
        match c {
            Component::Normal(part) => parts.push(part.to_str().ok_or_else(outside)?),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(outside());
            }
        }
    }
    if parts.is_empty() {
        return Err(outside());
    }
    let rel = parts.join("/");
    if let (Ok(target), Ok(root)) = (
        dunce::canonicalize(root.join(&rel)),
        dunce::canonicalize(root),
    ) && !target.starts_with(&root)
    {
        return Err(outside());
    }
    Ok(rel)
}

/// The Git program: `git_program`, else `git` found in the `PATH` of child
/// processes, else plain `git`. Blocking (see [`EngineShared::command_path`]).
pub(crate) fn program(shared: &EngineShared) -> PathBuf {
    program_in(shared, shared.command_path().as_deref())
}

/// The Git command line of `shared`'s options. Blocking (see [`program`]).
pub(crate) fn cli(shared: &EngineShared) -> Cli {
    let path = shared.command_path();
    let program = program_in(shared, path.as_deref());
    Cli::new(
        program,
        path,
        shared.options.git_env.clone(),
        Arc::new(ProcessGitSpawner),
    )
}

/// Starts the `git` command line of [`Cli`] with the process crate.
struct ProcessGitSpawner;

impl ProcessGitSpawner {
    fn spec(cmd: GitCommand<'_>) -> Spec {
        let streams = if cmd.piped { Io::Piped } else { Io::Null };
        let mut spec = Spec::new(cmd.program);
        spec.args = cmd.args.into_iter().map(OsStr::to_owned).collect();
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
}

impl GitSpawner for ProcessGitSpawner {
    fn spawn(&self, cmd: GitCommand<'_>) -> std::io::Result<std::process::Child> {
        sendrook_process::spawn(&Self::spec(cmd))
    }

    fn status(&self, cmd: GitCommand<'_>) -> std::io::Result<std::process::ExitStatus> {
        sendrook_process::status(&Self::spec(cmd))
    }

    fn kill_tree(&self, child: &mut std::process::Child) {
        sendrook_process::kill_tree(child);
    }
}

/// [`program`] looked up in `path`.
fn program_in(shared: &EngineShared, path: Option<&str>) -> PathBuf {
    match &shared.options.git_program {
        Some(program) => program.clone(),
        None => path
            .and_then(|path| find(GIT, path))
            .unwrap_or_else(|| PathBuf::from(GIT)),
    }
}

/// The first file named `name` (`name.exe` on Windows) in the directories of `path`.
fn find(name: &str, path: &str) -> Option<PathBuf> {
    let file = if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.to_owned()
    };
    std::env::split_paths(path)
        .map(|dir| dir.join(&file))
        .find(|candidate| candidate.is_file())
}

/// Whether `program --version` runs and succeeds.
pub(crate) fn available(program: impl AsRef<OsStr>) -> bool {
    let mut spec = Spec::new(program.as_ref());
    spec.args = vec!["--version".into()];
    spec.stdin = Io::Null;
    spec.stdout = Io::Piped;
    spec.stderr = Io::Piped;
    sendrook_process::output(&spec).is_ok_and(|o| o.status.success())
}

/// `git init` in `dir`, then a first commit named after the workspace of `files`
/// (relative to `dir`): the files the workspace was created with. Every step runs
/// `program` as [`run_git`] does, with `env`. Only a folder the workspace was
/// created in from scratch (`fresh`: missing or empty before) that is not inside a
/// Git work tree already gets a repository; otherwise the `workspace.git_not_empty`
/// or `workspace.git_inside_repo` warning says why none was made. A step that fails
/// becomes the `workspace.git_failed` warning. The workspace stays as created
/// either way.
pub(crate) fn init_repo(
    program: &Path,
    env: &[(String, String)],
    dir: &Path,
    name: &str,
    fresh: bool,
    files: &[&Path],
) -> Option<Diagnostic> {
    let path = dir.display().to_string();
    if !fresh {
        return Some(
            Diagnostic::new(
                "workspace.git_not_empty",
                format!("{path} already held files; no Git repository was made"),
            )
            .arg("path", path),
        );
    }
    let inside = run_git(
        program,
        env,
        dir,
        &["rev-parse".as_ref(), "--is-inside-work-tree".as_ref()],
    )
    .is_ok_and(|o| o.status.success() && o.stdout.trim_ascii() == b"true");
    if inside {
        return Some(
            Diagnostic::new(
                "workspace.git_inside_repo",
                format!("{path} is inside a Git repository; no new one was made"),
            )
            .arg("path", path),
        );
    }
    let mut add: Vec<&OsStr> = vec!["add".as_ref(), "--".as_ref()];
    add.extend(files.iter().map(|f| f.as_os_str()));
    first_commit(program, env, dir, name, vec![add])
}

/// `git init` in `dir`, the `stage` steps and a first commit named after workspace
/// `name`, each run as [`init_repo`] runs them; the first step that fails becomes
/// the `workspace.git_failed` warning.
pub(crate) fn first_commit(
    program: &Path,
    env: &[(String, String)],
    dir: &Path,
    name: &str,
    stage: Vec<Vec<&OsStr>>,
) -> Option<Diagnostic> {
    let message = format!("Create workspace {name}");
    let init = vec!["init".as_ref(), "--quiet".as_ref()];
    let commit = vec![
        "commit".as_ref(),
        "--quiet".as_ref(),
        "--message".as_ref(),
        message.as_ref(),
    ];
    let steps = std::iter::once(init).chain(stage).chain([commit]);
    for args in steps {
        let reason = match run_git(program, env, dir, &args) {
            Ok(Output { status, .. }) if status.success() => continue,
            Ok(Output { stderr, .. }) => String::from_utf8_lossy(&stderr).trim().to_owned(),
            Err(e) => e.to_string(),
        };
        let step = args[0].to_string_lossy().into_owned();
        return Some(
            Diagnostic::new("workspace.git_failed", format!("git {step}: {reason}"))
                .arg("step", step)
                .arg("reason", reason),
        );
    }
    None
}

/// `program` with `args` in `dir`, with [`FIXED_ENV`] without the inherited
/// [`REMOVED_ENV`], and then `env`.
fn run_git(
    program: &Path,
    env: &[(String, String)],
    dir: &Path,
    args: &[&OsStr],
) -> std::io::Result<Output> {
    let mut spec = Spec::new(program);
    spec.args = args.iter().map(|&a| a.to_owned()).collect();
    spec.cwd = Some(dir.to_owned());
    spec.env = REMOVED_ENV
        .iter()
        .map(|&var| EnvOp::Remove(var.into()))
        .chain(
            FIXED_ENV
                .iter()
                .map(|&(k, v)| EnvOp::Set(k.into(), v.into())),
        )
        .chain(env.iter().map(|(k, v)| EnvOp::Set(k.into(), v.into())))
        .collect();
    spec.stdin = Io::Null;
    spec.stdout = Io::Piped;
    spec.stderr = Io::Piped;
    sendrook_process::output(&spec)
}

#[cfg(test)]
mod tests {
    use std::process::Command;

    use super::*;

    const MISSING: &str = "sendrook-test-no-such-git";

    #[test]
    fn a_missing_program_is_not_available_and_init_reports_it() {
        assert!(!available(MISSING));
        let dir = tempfile::tempdir().unwrap();
        let warning =
            init_repo(Path::new(MISSING), &[], dir.path(), "W", true, &[]).expect("a warning");
        assert_eq!(warning.code, "workspace.git_failed");
        assert_eq!(warning.args.get("step").map(String::as_str), Some("init"));
        assert!(!dir.path().join(".git").exists());
    }

    /// `git <args>` in `dir`: its stdout when it succeeds.
    fn git(dir: &Path, args: &[&str]) -> Option<String> {
        let out = Command::new(GIT)
            .args(args)
            .current_dir(dir)
            .output()
            .ok()?;
        out.status
            .success()
            .then(|| String::from_utf8_lossy(&out.stdout).trim().to_owned())
    }

    fn needs_git() {
        assert!(available(GIT), "this test needs the git command line");
    }

    #[test]
    fn a_folder_that_held_files_gets_no_repository() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("notes.txt"), "mine").unwrap();
        let warning =
            init_repo(Path::new(GIT), &[], dir.path(), "W", false, &[]).expect("a warning");
        assert_eq!(warning.code, "workspace.git_not_empty");
        assert!(!dir.path().join(".git").exists());
    }

    #[test]
    fn a_folder_inside_a_work_tree_gets_no_nested_repository() {
        needs_git();
        let outer = tempfile::tempdir().unwrap();
        git(outer.path(), &["init", "--quiet"]).expect("git init");
        let dir = outer.path().join("api");
        std::fs::create_dir(&dir).unwrap();
        std::fs::write(dir.join("sendrook.yaml"), "name: W\n").unwrap();
        let files = [Path::new("sendrook.yaml")];
        let warning = init_repo(Path::new(GIT), &[], &dir, "W", true, &files).expect("a warning");
        assert_eq!(warning.code, "workspace.git_inside_repo");
        assert!(!dir.join(".git").exists());
        assert_eq!(git(outer.path(), &["ls-files"]).as_deref(), Some(""));
    }

    #[test]
    fn only_the_files_given_are_added() {
        needs_git();
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("sendrook.yaml"), "name: W\n").unwrap();
        std::fs::write(dir.path().join("stray.txt"), "not ours").unwrap();
        // The commit needs a Git identity; what was added is the point here.
        let files = [Path::new("sendrook.yaml")];
        let _ = init_repo(Path::new(GIT), &[], dir.path(), "W", true, &files);
        assert_eq!(
            git(dir.path(), &["ls-files"]).as_deref(),
            Some("sendrook.yaml")
        );
    }

    #[test]
    fn the_env_given_reaches_every_step() {
        needs_git();
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("sendrook.yaml"), "name: W\n").unwrap();
        let env: Vec<(String, String)> = [
            ("GIT_CONFIG_GLOBAL", "/dev/null"),
            ("GIT_CONFIG_NOSYSTEM", "1"),
            ("GIT_AUTHOR_NAME", "Ada"),
            ("GIT_AUTHOR_EMAIL", "ada@example.test"),
            ("GIT_COMMITTER_NAME", "Ada"),
            ("GIT_COMMITTER_EMAIL", "ada@example.test"),
        ]
        .map(|(k, v)| (k.to_owned(), v.to_owned()))
        .into();
        let files = [Path::new("sendrook.yaml")];
        let warning = init_repo(Path::new(GIT), &env, dir.path(), "W", true, &files);
        assert_eq!(warning, None);
        assert_eq!(
            git(dir.path(), &["log", "-1", "--format=%an %s"]).as_deref(),
            Some("Ada Create workspace W")
        );
    }

    #[test]
    fn rel_path_keeps_paths_inside_the_root() {
        let root = tempfile::tempdir().unwrap();
        let rel = |p: &str| rel_path(root.path(), p).map_err(|e| e.code());
        assert_eq!(rel("a/./b.req.yaml").as_deref(), Ok("a/b.req.yaml"));
        assert_eq!(rel("gone.req.yaml").as_deref(), Ok("gone.req.yaml"));
        for bad in ["../x", "a/../../x", "/etc/passwd", "", "."] {
            assert_eq!(rel(bad), Err("workspace.path_outside"), "{bad}");
        }
        #[cfg(unix)]
        {
            let away = tempfile::tempdir().unwrap();
            std::os::unix::fs::symlink(away.path(), root.path().join("link")).unwrap();
            assert_eq!(rel("link"), Err("workspace.path_outside"));
        }
    }
}
