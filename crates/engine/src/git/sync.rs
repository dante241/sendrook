//! Fetch, pull and push with the upstream branch, cancellable by operation id.

use std::sync::Arc;
use std::sync::PoisonError;
use std::sync::atomic::{AtomicBool, Ordering};

use sendrook_git::GitError;
use sendrook_model::{GitFileState, GitSyncKind, Id};

use crate::{Engine, EngineError};

impl Engine {
    /// Runs `kind` against the upstream as operation `op`, one Git operation at a
    /// time, then refreshes the status. A pull that stops at a conflict succeeds:
    /// the merge in progress and the conflicted files show in the status.
    pub async fn git_sync(&self, kind: GitSyncKind, op: Id) -> Result<(), EngineError> {
        let cancel = Arc::new(AtomicBool::new(false));
        self.cancels().insert(op, cancel.clone());
        let out = self.sync_locked(kind, cancel).await;
        self.cancels().remove(&op);
        out
    }

    /// Cancels sync `op`; `false` when none runs under that id.
    pub fn git_cancel(&self, op: Id) -> bool {
        match self.cancels().get(&op) {
            Some(cancel) => {
                cancel.store(true, Ordering::SeqCst);
                true
            }
            None => false,
        }
    }

    fn cancels(&self) -> std::sync::MutexGuard<'_, std::collections::HashMap<Id, Arc<AtomicBool>>> {
        self.git
            .cancels
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    async fn sync_locked(
        &self,
        kind: GitSyncKind,
        cancel: Arc<AtomicBool>,
    ) -> Result<(), EngineError> {
        let _op = self.git.ops.lock().await;
        let (root, repo) = self.git_repo().await?;
        let engine = self.share();
        let out = self
            .blocking(move || {
                let cli = engine.git_cli()?;
                let ran = match kind {
                    GitSyncKind::Fetch => cli.fetch(&root, &cancel),
                    GitSyncKind::Pull => cli.pull(&root, &cancel),
                    GitSyncKind::Push => cli.push(&root, &cancel),
                };
                match ran {
                    Err(GitError::CommandFailed { .. }) if kind == GitSyncKind::Pull => {
                        let conflicted = repo
                            .status()?
                            .1
                            .iter()
                            .any(|f| f.state == GitFileState::Conflicted);
                        if conflicted { Ok(()) } else { Ok(ran?) }
                    }
                    ran => Ok(ran?),
                }
            })
            .await?;
        self.git.request_refresh();
        if out.is_ok() && kind == GitSyncKind::Pull {
            // Like a branch switch: the pulled files (conflict markers included) are
            // the model before this returns, not whenever the watcher sees them.
            let mut s = self.session().await?;
            self.refresh(&mut s).await?;
        }
        out
    }
}
