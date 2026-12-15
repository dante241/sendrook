//! A repository for a workspace that has none.

use std::ffi::OsStr;

use sendrook_git::Repo;

use crate::{Engine, EngineError};

/// Folder of the workspace's local state, kept out of the first commit.
const LOCAL_DIR: &str = ".sendrook";

impl Engine {
    /// `git init` in the workspace root and a first commit of every file in it
    /// that `.gitignore` (when there is one) does not ignore, but the local state
    /// folder, run with the engine's Git program and environment, one Git
    /// operation at a time. A step that fails after `git init` removes the
    /// repository it made, so Initialize can run again.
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
            let program = super::program(&engine.shared);
            let env = &engine.shared.options.git_env;
            let stage: Vec<Vec<&OsStr>> = vec![
                ["add", "-A", "--", "."].map(OsStr::new).into(),
                [
                    "rm",
                    "-r",
                    "--cached",
                    "--quiet",
                    "--ignore-unmatch",
                    "--",
                    LOCAL_DIR,
                ]
                .map(OsStr::new)
                .into(),
            ];
            let Some(diagnostic) = super::first_commit(&program, env, &root, &name, stage) else {
                return Ok(());
            };
            let mut message = diagnostic.message;
            let made = root.join(".git");
            if made.exists()
                && let Err(e) = std::fs::remove_dir_all(&made)
            {
                message = format!("{message}; {} was left behind: {e}", made.display());
            }
            Err(failed(message))
        })
        .await??;
        self.git.request_refresh();
        Ok(())
    }
}
