//! Local Git operations: stage, commit, branches, the commit list and diffs.

use std::path::Path;

use sendrook_git::Repo;
use sendrook_model::{GIT_LOG_LIMIT, GitBranch, GitCommit, GitDiff};

use super::{cli, rel_path};
use crate::{Engine, EngineError};

impl Engine {
    /// Local branches of the repository.
    pub async fn git_branches(&self) -> Result<Vec<GitBranch>, EngineError> {
        let (_, repo) = self.git_repo().await?;
        self.blocking(move || Ok(repo.branches()?)).await?
    }

    /// The last `limit` commits (at most `GIT_LOG_LIMIT`), `mine` when authored with
    /// the user's email.
    pub async fn git_log(&self, limit: u32) -> Result<Vec<GitCommit>, EngineError> {
        let (root, repo) = self.git_repo().await?;
        let engine = self.share();
        self.blocking(move || {
            let me = engine.user_email(&root);
            Ok(repo.log(limit.min(GIT_LOG_LIMIT) as usize, me.as_deref())?)
        })
        .await?
    }

    /// Diff of `path` (relative to the workspace root), staged or not.
    pub async fn git_diff(&self, path: String, staged: bool) -> Result<GitDiff, EngineError> {
        let (root, repo) = self.git_repo().await?;
        let path = rel_path(&root, &path)?;
        self.blocking(move || Ok(repo.diff(&path, staged)?)).await?
    }

    /// Stages `paths` (relative to the workspace root); none stages nothing.
    pub async fn git_stage(&self, paths: Vec<String>) -> Result<(), EngineError> {
        if paths.is_empty() {
            return Ok(());
        }
        self.git_op(move |engine, root, _| {
            let paths = rel_paths(root, &paths)?;
            Ok(engine.git_cli()?.stage(root, &paths)?)
        })
        .await
    }

    /// Unstages `paths` (relative to the workspace root); none unstages nothing.
    pub async fn git_unstage(&self, paths: Vec<String>) -> Result<(), EngineError> {
        if paths.is_empty() {
            return Ok(());
        }
        self.git_op(move |engine, root, _| {
            let paths = rel_paths(root, &paths)?;
            Ok(engine.git_cli()?.unstage(root, &paths)?)
        })
        .await
    }

    /// Commits the staged changes with `message`. During a merge a blank message
    /// commits the merge with Git's prepared message and a typed one is used as
    /// typed, even with nothing newly staged; otherwise a blank message is
    /// `git.empty_message` before Git runs.
    pub async fn git_commit(&self, message: String) -> Result<GitCommit, EngineError> {
        self.git_op(move |engine, root, repo| {
            let merging = repo.status()?.0.merging.is_some();
            let blank = message.trim().is_empty();
            if blank && !merging {
                return Err(EngineError::GitEmptyMessage);
            }
            let cli = engine.git_cli()?;
            let sha = if blank {
                cli.commit_merge(root)?
            } else {
                cli.commit(root, &message)?
            };
            let me = engine.user_email(root);
            repo.log(1, me.as_deref())?
                .into_iter()
                .next()
                .filter(|c| c.id == sha)
                .ok_or_else(|| EngineError::GitReadFailed {
                    message: format!("commit {sha} is not HEAD"),
                })
        })
        .await
    }

    /// Switches to `branch`, creating it when `create`, then reloads the files the
    /// switch changed before returning, so later edits start from the new branch.
    pub async fn git_switch(&self, branch: String, create: bool) -> Result<(), EngineError> {
        self.git_op(move |engine, root, _| Ok(engine.git_cli()?.switch(root, &branch, create)?))
            .await?;
        let mut s = self.session().await?;
        self.refresh(&mut s).await?;
        Ok(())
    }

    /// Runs `f` with the workspace root and its repository on the blocking pool,
    /// one Git operation at a time, then refreshes the status.
    async fn git_op<T, F>(&self, f: F) -> Result<T, EngineError>
    where
        T: Send + 'static,
        F: FnOnce(&Engine, &Path, &Repo) -> Result<T, EngineError> + Send + 'static,
    {
        let _op = self.git.ops.lock().await;
        let (root, repo) = self.git_repo().await?;
        let engine = self.share();
        let out = self.blocking(move || f(&engine, &root, &repo)).await?;
        self.git.request_refresh();
        out
    }

    /// The email commits of the user carry: `GIT_AUTHOR_EMAIL` of the Git
    /// environment, else `user.email` of the repository in `dir`. Blocking.
    fn user_email(&self, dir: &Path) -> Option<String> {
        let env = &self.shared.options.git_env;
        match env.iter().rev().find(|(k, _)| k == "GIT_AUTHOR_EMAIL") {
            Some((_, email)) => Some(email.clone()),
            None => cli(&self.shared).user_email(dir),
        }
    }
}

/// [`rel_path`] of each of `paths`.
fn rel_paths(root: &Path, paths: &[String]) -> Result<Vec<String>, EngineError> {
    paths.iter().map(|p| rel_path(root, p)).collect()
}
