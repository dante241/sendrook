//! Changes to the repository, made by running the `git` command line.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::AtomicBool;

use sendrook_model::GitSide;

use crate::GitError;

/// Environment every `git` process gets: no prompts, no optional locks, English
/// messages (errors are classified by their text) and no askpass helper (an empty
/// `GIT_ASKPASS` also turns off `core.askPass` and `SSH_ASKPASS`).
pub const FIXED_ENV: &[(&str, &str)] = &[
    ("GIT_TERMINAL_PROMPT", "0"),
    ("GIT_OPTIONAL_LOCKS", "0"),
    ("LC_ALL", "C"),
    ("GIT_ASKPASS", ""),
];

/// The `git` command line: `program` run with `PATH` = `path` (the process `PATH`
/// when `None`), [`FIXED_ENV`] and then `env`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cli {
    program: PathBuf,
    path: Option<String>,
    env: Vec<(String, String)>,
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
        cmd.envs(FIXED_ENV.iter().copied())
            .env_remove("SSH_ASKPASS")
            .envs(self.env.iter().map(|(k, v)| (k, v)))
            .stdin(Stdio::null());
        cmd
    }

    /// `git <args>` in `dir`: its stdout. A failure is classified from its output;
    /// `step` names it in [`GitError::CommandFailed`]. Setting `cancel` stops it.
    #[expect(unused_variables)]
    pub fn run(
        &self,
        dir: &Path,
        step: &'static str,
        args: &[&str],
        cancel: &AtomicBool,
    ) -> Result<String, GitError> {
        todo!()
    }

    /// `git add -A -- <paths>`.
    #[expect(unused_variables)]
    pub fn stage(&self, dir: &Path, paths: &[String]) -> Result<(), GitError> {
        todo!()
    }

    /// `git restore --staged -- <paths>`; before the first commit `git rm --cached -r --`.
    #[expect(unused_variables)]
    pub fn unstage(&self, dir: &Path, paths: &[String]) -> Result<(), GitError> {
        todo!()
    }

    /// Commits the index with `message`: the new commit's sha.
    #[expect(unused_variables)]
    pub fn commit(&self, dir: &Path, message: &str) -> Result<String, GitError> {
        todo!()
    }

    /// Commits a merge with its prepared message (`git commit --no-edit`): the sha.
    #[expect(unused_variables)]
    pub fn commit_merge(&self, dir: &Path) -> Result<String, GitError> {
        todo!()
    }

    /// Switches to `branch`, creating it when `create`.
    #[expect(unused_variables)]
    pub fn switch(&self, dir: &Path, branch: &str, create: bool) -> Result<(), GitError> {
        todo!()
    }

    #[expect(unused_variables)]
    pub fn fetch(&self, dir: &Path, cancel: &AtomicBool) -> Result<(), GitError> {
        todo!()
    }

    /// `git pull --no-rebase --no-edit`.
    #[expect(unused_variables)]
    pub fn pull(&self, dir: &Path, cancel: &AtomicBool) -> Result<(), GitError> {
        todo!()
    }

    #[expect(unused_variables)]
    pub fn push(&self, dir: &Path, cancel: &AtomicBool) -> Result<(), GitError> {
        todo!()
    }

    /// `git merge --abort`.
    #[expect(unused_variables)]
    pub fn merge_abort(&self, dir: &Path) -> Result<(), GitError> {
        todo!()
    }

    /// Resolves `path` to `side` whole: `git checkout --ours|--theirs -- path`, then
    /// `git add -- path`.
    #[expect(unused_variables)]
    pub fn take(&self, dir: &Path, path: &str, side: GitSide) -> Result<(), GitError> {
        todo!()
    }

    /// `git rm -- path`.
    #[expect(unused_variables)]
    pub fn remove(&self, dir: &Path, path: &str) -> Result<(), GitError> {
        todo!()
    }

    /// `user.email` of the repository in `dir`, when set.
    #[expect(unused_variables)]
    pub fn user_email(&self, dir: &Path) -> Option<String> {
        todo!()
    }
}

#[cfg(test)]
mod tests;
