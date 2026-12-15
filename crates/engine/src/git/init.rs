//! A repository for a workspace that has none.

use std::ffi::OsStr;

use sendrook_git::Repo;

use crate::{Engine, EngineError};

/// `.gitignore` lines every save keeps: the local state folder and the secrets file.
const KEPT_OUT: [&str; 2] = [".sendrook/", ".env"];

impl Engine {
    /// `git init` in the workspace root and a first commit of every file in it
    /// that `.gitignore` does not ignore, after adding to `.gitignore` (made when
    /// missing) the local state folder and secrets file lines it lacks. Runs with
    /// the engine's Git program and environment, one Git operation at a time. A
    /// step that fails removes the `.git` folder this run made, so Initialize can
    /// run again; a `.git` folder that was there before stays.
    /// `git.command_failed` (step `init`) when the root is already in a repository
    /// or a step fails; `git.not_installed` when Git does not run.
    pub async fn git_init(&self) -> Result<(), EngineError> {
        let _op = self.git.ops.lock().await;
        let (root, name) = {
            let s = self.session().await?;
            (s.root.clone(), s.workspace.name.clone())
        };
        let failed = |message: String| EngineError::GitCommandFailed {
            step: "init".to_owned(),
            message,
        };
        let engine = self.share();
        self.blocking(move || {
            engine.git_cli()?;
            if Repo::discover(&root)?.is_some() {
                let message = format!("{} is already in a Git repository", root.display());
                return Err(failed(message));
            }
            sendrook_workspace::add_gitignore_lines(&root, &KEPT_OUT)?;
            let dot_git = root.join(".git");
            let existed = dot_git.symlink_metadata().is_ok();
            let program = super::program(&engine.shared);
            let env = &engine.shared.options.git_env;
            let stage = vec![["add", "-A", "--", "."].map(OsStr::new).into()];
            let Some(diagnostic) = super::first_commit(&program, env, &root, &name, stage) else {
                return Ok(());
            };
            let mut message = diagnostic.message;
            if !existed
                && dot_git.exists()
                && let Err(e) = std::fs::remove_dir_all(&dot_git)
            {
                message = format!("{message}; {} was left behind: {e}", dot_git.display());
            }
            Err(failed(message))
        })
        .await??;
        self.git.request_refresh();
        Ok(())
    }
}
