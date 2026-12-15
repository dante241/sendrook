//! A repository for a workspace that has none.

use std::path::{Path, PathBuf};

use sendrook_git::Repo;

use crate::{Engine, EngineError};

impl Engine {
    /// `git init` in the workspace root and a first commit of its files and
    /// `.gitignore`, run with the engine's Git program and environment.
    /// `git.command_failed` (step `init`) when the root is already in a repository
    /// or a step fails; `git.not_installed` when Git does not run.
    pub async fn git_init(&self) -> Result<(), EngineError> {
        let (root, name, mut files) = {
            let s = self.session().await?;
            let files: Vec<PathBuf> = s.index.files().map(Path::to_path_buf).collect();
            (s.root.clone(), s.workspace.name.clone(), files)
        };
        files.push(PathBuf::from(".gitignore"));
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
            let files: Vec<&Path> = files.iter().map(PathBuf::as_path).collect();
            match super::init_repo(&program, env, &root, &name, true, &files) {
                Some(diagnostic) => Err(failed(diagnostic.message)),
                None => Ok(()),
            }
        })
        .await??;
        self.git.request_refresh();
        Ok(())
    }
}
