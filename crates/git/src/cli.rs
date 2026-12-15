//! Changes to the repository, made by running the `git` command line.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::Duration;

use sendrook_model::GitSide;

use crate::GitError;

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
/// when `None`), [`FIXED_ENV`] without the inherited [`REMOVED_ENV`], and then `env`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cli {
    program: PathBuf,
    path: Option<String>,
    env: Vec<(String, String)>,
}

/// A finished command.
struct Output {
    success: bool,
    stdout: String,
    stderr: String,
}

impl Cli {
    pub fn new(program: PathBuf, path: Option<String>, env: Vec<(String, String)>) -> Cli {
        Cli { program, path, env }
    }

    /// Whether `git --version` runs and succeeds.
    pub fn available(&self) -> bool {
        self.command()
            .arg("--version")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    }

    /// `program` with its environment set and stdin closed.
    fn command(&self) -> Command {
        let mut cmd = Command::new(&self.program);
        if let Some(path) = &self.path {
            cmd.env("PATH", path);
        }
        for var in REMOVED_ENV {
            cmd.env_remove(var);
        }
        cmd.envs(FIXED_ENV.iter().copied())
            .envs(self.env.iter().map(|(k, v)| (k, v)))
            .stdin(Stdio::null());
        cmd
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
        cmd.args(args)
            .current_dir(dir)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        detach(&mut cmd);
        let mut child = cmd.spawn().map_err(|e| match e.kind() {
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
                kill(&mut child);
                return Err(GitError::Cancelled);
            }
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) => std::thread::sleep(POLL),
                Err(e) => {
                    kill(&mut child);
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

/// Runs the command in a session of its own: no controlling terminal, and its whole
/// process group can be killed.
#[cfg(unix)]
fn detach(cmd: &mut Command) {
    use std::os::unix::process::CommandExt;
    // SAFETY: `setsid` is async-signal-safe and touches no memory of the parent.
    unsafe {
        cmd.pre_exec(|| {
            if libc::setsid() == -1 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
}

/// Runs the command without a console window.
#[cfg(windows)]
fn detach(cmd: &mut Command) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    cmd.creation_flags(CREATE_NO_WINDOW);
}

/// Kills the command's whole process group and reaps it.
#[cfg(unix)]
fn kill(child: &mut Child) {
    if let Ok(pid) = i32::try_from(child.id()) {
        // SAFETY: the child leads its own process group (`setsid`), so `-pid` names
        // only the command and its descendants.
        unsafe { libc::kill(-pid, libc::SIGKILL) };
    }
    let _ = child.wait();
}

/// Kills `git.exe`; its helpers end once their pipes close.
#[cfg(windows)]
fn kill(child: &mut Child) {
    let _ = child.kill();
    let _ = child.wait();
}

#[cfg(test)]
mod tests;
