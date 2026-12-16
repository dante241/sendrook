//! Changes to the repository, made by running the `git` command line.

use std::ffi::OsStr;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::Duration;

use sendrook_model::GitSide;

use crate::GitError;
use crate::ports::{GitCommand, GitEnv, GitSpawner};

/// Environment every `git` process gets: no prompts, no optional locks, English
/// messages (errors are classified by their text), no askpass helper (an empty
/// `GIT_ASKPASS` also turns off `core.askPass` and `SSH_ASKPASS`) and paths taken
/// literally (no globs or `:` magic in a pathspec).
pub const FIXED_ENV: &[(&str, &str)] = &[
    ("GIT_TERMINAL_PROMPT", "0"),
    ("GIT_OPTIONAL_LOCKS", "0"),
    ("LC_ALL", "C"),
    ("GIT_ASKPASS", ""),
    ("GIT_LITERAL_PATHSPECS", "1"),
];

/// Inherited variables removed from every `git` process: the askpass helper, and
/// those that would point it at another repository or index than the one read.
pub const REMOVED_ENV: &[&str] = &[
    "SSH_ASKPASS",
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_INDEX_FILE",
    "GIT_OBJECT_DIRECTORY",
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    "GIT_COMMON_DIR",
    "GIT_NAMESPACE",
];

/// How often a running command is checked for exit and cancellation.
const POLL: Duration = Duration::from_millis(10);

/// Longest `message` kept from a failed command, in characters.
const MESSAGE_MAX: usize = 400;

const AUTH: &[&str] = &[
    "Authentication failed",
    "could not read Username",
    "terminal prompts disabled",
    "Permission denied (publickey",
];
const NO_UPSTREAM: &[&str] = &[
    "no upstream",
    "has no upstream branch",
    "no tracking information",
];
const IDENTITY: &[&str] = &[
    "Please tell me who you are",
    "unable to auto-detect email address",
];
const NOTHING: &[&str] = &[
    "nothing to commit",
    "no changes added to commit",
    "nothing added to commit",
];

/// The `git` command line: `program` run with `PATH` = `path` (the process `PATH`
/// when `None`), [`FIXED_ENV`] without the inherited [`REMOVED_ENV`], and then `env`;
/// started through `spawner`.
#[derive(Clone)]
pub struct Cli {
    program: PathBuf,
    path: Option<String>,
    env: Vec<(String, String)>,
    spawner: Arc<dyn GitSpawner>,
}

impl std::fmt::Debug for Cli {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Cli")
            .field("program", &self.program)
            .field("path", &self.path)
            .field("env", &self.env)
            .finish_non_exhaustive()
    }
}

/// A finished command.
struct Output {
    success: bool,
    stdout: String,
    stderr: String,
}

impl Cli {
    pub fn new(
        program: PathBuf,
        path: Option<String>,
        env: Vec<(String, String)>,
        spawner: Arc<dyn GitSpawner>,
    ) -> Cli {
        Cli {
            program,
            path,
            env,
            spawner,
        }
    }

    /// Whether `git --version` runs and succeeds.
    pub fn available(&self) -> bool {
        let mut cmd = self.command();
        cmd.args.push("--version".as_ref());
        self.spawner.status(cmd).is_ok_and(|s| s.success())
    }

    /// `program` with its environment set, stdin closed, stdout and stderr null.
    fn command(&self) -> GitCommand<'_> {
        let path = self
            .path
            .as_deref()
            .map(|path| GitEnv::Set("PATH".as_ref(), path.as_ref()));
        let env = path
            .into_iter()
            .chain(REMOVED_ENV.iter().map(|var| GitEnv::Remove(var.as_ref())))
            .chain(
                FIXED_ENV
                    .iter()
                    .map(|(k, v)| GitEnv::Set(k.as_ref(), v.as_ref())),
            )
            .chain(
                self.env
                    .iter()
                    .map(|(k, v)| GitEnv::Set(k.as_ref(), v.as_ref())),
            )
            .collect();
        GitCommand {
            program: &self.program,
            args: Vec::new(),
            dir: None,
            env,
            piped: false,
            detach: false,
        }
    }

    /// `git <args>` in `dir`: its stdout. A failure is classified from its output;
    /// `step` names it in [`GitError::CommandFailed`]. Setting `cancel` stops it.
    pub fn run(
        &self,
        dir: &Path,
        step: &'static str,
        args: &[&str],
        cancel: &AtomicBool,
    ) -> Result<String, GitError> {
        let out = self.exec(dir, args, cancel)?;
        if out.success {
            return Ok(out.stdout);
        }
        let text = format!("{}\n{}", out.stderr, out.stdout);
        let has = |needles: &[&str]| needles.iter().any(|n| text.contains(n));
        let message = || {
            let trimmed = match out.stderr.trim() {
                "" => out.stdout.trim(),
                stderr => stderr,
            };
            trimmed.chars().take(MESSAGE_MAX).collect::<String>()
        };
        Err(if has(AUTH) {
            GitError::AuthFailed { message: message() }
        } else if has(NO_UPSTREAM) {
            GitError::NoUpstream {
                branch: self.current_branch(dir),
            }
        } else if has(IDENTITY) {
            GitError::IdentityMissing
        } else if has(NOTHING) {
            GitError::NothingToCommit
        } else {
            GitError::CommandFailed {
                step,
                message: message(),
            }
        })
    }

    /// Runs `git <args>` in `dir` to the end, or until `cancel` is set.
    fn exec(&self, dir: &Path, args: &[&str], cancel: &AtomicBool) -> Result<Output, GitError> {
        if cancel.load(Ordering::SeqCst) {
            return Err(GitError::Cancelled);
        }
        let mut cmd = self.command();
        cmd.args.extend(args.iter().map(OsStr::new));
        cmd.dir = Some(dir);
        cmd.piped = true;
        cmd.detach = true;
        let mut child = self.spawner.spawn(cmd).map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => GitError::NotInstalled,
            _ => GitError::CommandFailed {
                step: "spawn",
                message: e.to_string(),
            },
        })?;
        let stdout = drain(child.stdout.take());
        let stderr = drain(child.stderr.take());
        let status = loop {
            if cancel.load(Ordering::SeqCst) {
                // The pipe readers are left behind: a process outside the group may
                // still hold the pipes open.
                self.spawner.kill_tree(&mut child);
                return Err(GitError::Cancelled);
            }
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) => std::thread::sleep(POLL),
                Err(e) => {
                    self.spawner.kill_tree(&mut child);
                    return Err(GitError::CommandFailed {
                        step: "wait",
                        message: e.to_string(),
                    });
                }
            }
        };
        Ok(Output {
            success: status.success(),
            stdout: collect(stdout),
            stderr: collect(stderr),
        })
    }

    /// Name of the checked out branch, `""` when detached or unknown.
    fn current_branch(&self, dir: &Path) -> String {
        match self.exec(dir, &["branch", "--show-current"], &AtomicBool::new(false)) {
            Ok(out) if out.success => out.stdout.trim().to_owned(),
            _ => String::new(),
        }
    }

    /// `run` without cancellation.
    fn run_now(&self, dir: &Path, step: &'static str, args: &[&str]) -> Result<String, GitError> {
        self.run(dir, step, args, &AtomicBool::new(false))
    }

    /// Sha of `HEAD`.
    fn head(&self, dir: &Path, step: &'static str) -> Result<String, GitError> {
        Ok(self
            .run_now(dir, step, &["rev-parse", "HEAD"])?
            .trim()
            .to_owned())
    }

    /// `git add -A -- <paths>`.
    pub fn stage(&self, dir: &Path, paths: &[String]) -> Result<(), GitError> {
        let mut args = vec!["add", "-A", "--"];
        args.extend(paths.iter().map(String::as_str));
        self.run_now(dir, "stage", &args).map(drop)
    }

    /// `git restore --staged -- <paths>`; before the first commit `git rm --cached -r --`.
    pub fn unstage(&self, dir: &Path, paths: &[String]) -> Result<(), GitError> {
        let born = self
            .exec(
                dir,
                &["rev-parse", "--verify", "-q", "HEAD"],
                &AtomicBool::new(false),
            )?
            .success;
        let mut args = if born {
            vec!["restore", "--staged", "--"]
        } else {
            vec!["rm", "--cached", "-r", "-q", "--"]
        };
        args.extend(paths.iter().map(String::as_str));
        self.run_now(dir, "unstage", &args).map(drop)
    }

    /// Commits the index with `message`: the new commit's sha.
    pub fn commit(&self, dir: &Path, message: &str) -> Result<String, GitError> {
        self.run_now(dir, "commit", &["commit", "-q", "-m", message])?;
        self.head(dir, "commit")
    }

    /// Commits a merge with its prepared message (`git commit --no-edit`): the sha.
    pub fn commit_merge(&self, dir: &Path) -> Result<String, GitError> {
        self.run_now(dir, "commit", &["commit", "-q", "--no-edit"])?;
        self.head(dir, "commit")
    }

    /// Switches to `branch`, creating it when `create`. A name starting with `-` is
    /// refused: no branch can have one, and git would read it as an option (or `-`
    /// as the previous branch).
    pub fn switch(&self, dir: &Path, branch: &str, create: bool) -> Result<(), GitError> {
        if branch.starts_with('-') {
            return Err(GitError::CommandFailed {
                step: "switch",
                message: format!("'{branch}' is not a valid branch name"),
            });
        }
        let args: &[&str] = if create {
            &["switch", "-q", "-c", branch]
        } else {
            &["switch", "-q", "--", branch]
        };
        self.run_now(dir, "switch", args).map(drop)
    }

    pub fn fetch(&self, dir: &Path, cancel: &AtomicBool) -> Result<(), GitError> {
        self.run(dir, "fetch", &["fetch", "-q"], cancel).map(drop)
    }

    /// `git pull --no-rebase --no-edit`.
    pub fn pull(&self, dir: &Path, cancel: &AtomicBool) -> Result<(), GitError> {
        self.run(
            dir,
            "pull",
            &["pull", "-q", "--no-rebase", "--no-edit"],
            cancel,
        )
        .map(drop)
    }

    pub fn push(&self, dir: &Path, cancel: &AtomicBool) -> Result<(), GitError> {
        self.run(dir, "push", &["push", "-q"], cancel).map(drop)
    }

    /// `git merge --abort`.
    pub fn merge_abort(&self, dir: &Path) -> Result<(), GitError> {
        self.run_now(dir, "merge_abort", &["merge", "--abort"])
            .map(drop)
    }

    /// Resolves `path` to `side` whole: `git checkout --ours|--theirs -- path`, then
    /// `git add -- path`.
    pub fn take(&self, dir: &Path, path: &str, side: GitSide) -> Result<(), GitError> {
        let side = match side {
            GitSide::Ours => "--ours",
            GitSide::Theirs => "--theirs",
        };
        self.run_now(dir, "take", &["checkout", side, "--", path])?;
        self.run_now(dir, "take", &["add", "--", path]).map(drop)
    }

    /// `git rm -- path`.
    pub fn remove(&self, dir: &Path, path: &str) -> Result<(), GitError> {
        self.run_now(dir, "remove", &["rm", "-q", "--", path])
            .map(drop)
    }

    /// `user.email` of the repository in `dir`, when set.
    pub fn user_email(&self, dir: &Path) -> Option<String> {
        let out = self
            .exec(
                dir,
                &["config", "--get", "user.email"],
                &AtomicBool::new(false),
            )
            .ok()?;
        let email = out.stdout.trim();
        (out.success && !email.is_empty()).then(|| email.to_owned())
    }
}

/// Reads `pipe` to its end on its own thread.
fn drain(pipe: Option<impl Read + Send + 'static>) -> Option<JoinHandle<Vec<u8>>> {
    pipe.map(|mut pipe| {
        std::thread::spawn(move || {
            let mut buf = Vec::new();
            let _ = pipe.read_to_end(&mut buf);
            buf
        })
    })
}

fn collect(reader: Option<JoinHandle<Vec<u8>>>) -> String {
    reader
        .and_then(|r| r.join().ok())
        .map(|buf| String::from_utf8_lossy(&buf).into_owned())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests;
