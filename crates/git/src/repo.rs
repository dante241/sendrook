//! The repository a workspace folder belongs to.

use std::path::{Path, PathBuf};

use crate::GitError;

/// A Git work tree holding a workspace. Only paths are kept, so a `Repo` moves
/// between threads; each read opens the repository again with `gix`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Repo {
    git_dir: PathBuf,
    workdir: PathBuf,
    prefix: String,
}

impl Repo {
    /// The work tree `root` (canonicalized first) is in, searching up from it;
    /// `None` when no repository with a work tree holds it.
    pub fn discover(root: &Path) -> Result<Option<Repo>, GitError> {
        let root = dunce::canonicalize(root).map_err(GitError::read)?;
        let repo = match gix::discover(&root) {
            Ok(repo) => repo,
            Err(e) => {
                use gix::discover::upwards::Error as Up;
                return match e.downcast_any_ref::<Up>() {
                    Some(
                        Up::NoGitRepository { .. }
                        | Up::NoGitRepositoryWithinCeiling { .. }
                        | Up::NoGitRepositoryWithinFs { .. },
                    ) => Ok(None),
                    _ => Err(GitError::read(e)),
                };
            }
        };
        let Some(workdir) = repo.workdir() else {
            return Ok(None);
        };
        let workdir = dunce::canonicalize(workdir).map_err(GitError::read)?;
        let Ok(rel) = root.strip_prefix(&workdir) else {
            return Ok(None);
        };
        let prefix: String = rel
            .components()
            .map(|c| format!("{}/", c.as_os_str().to_string_lossy()))
            .collect();
        Ok(Some(Repo {
            git_dir: repo.git_dir().to_path_buf(),
            workdir,
            prefix,
        }))
    }

    /// Root of the work tree, canonicalized.
    pub fn workdir(&self) -> &Path {
        &self.workdir
    }

    /// Where the workspace root is in the work tree: `""` at its root, else
    /// `"sub/dir/"`.
    pub fn prefix(&self) -> &str {
        &self.prefix
    }

    /// The repository, opened again for one read.
    ///
    /// The folder may not be trusted yet, so the `filter`, `diff` and `merge`
    /// driver sections, which name commands to run, are dropped when they come
    /// from the repository's own config; user and system config still apply. A
    /// file whose attributes name such a filter is then hashed as it is on disk,
    /// so it may show as modified when Git itself would call it clean.
    pub(crate) fn open(&self) -> Result<gix::Repository, GitError> {
        let mut repo = gix::open(&self.git_dir).map_err(GitError::read)?;
        let mut config = repo.config_snapshot_mut();
        let local: Vec<_> = ["filter", "diff", "merge"]
            .into_iter()
            .flat_map(|name| config.sections_and_ids_by_name(name).into_iter().flatten())
            .filter(|(section, _)| {
                section.meta().source.kind() == gix::config::source::Kind::Repository
            })
            .map(|(_, id)| id)
            .collect();
        for id in local {
            config.remove_section_by_id(id);
        }
        config.commit().map_err(GitError::read)?;
        Ok(repo)
    }

    /// Commits reachable from `a` but not from `b`, and from `b` but not from `a`.
    pub(crate) fn ahead_behind(
        &self,
        a: gix::ObjectId,
        b: gix::ObjectId,
    ) -> Result<(u32, u32), GitError> {
        if a == b {
            return Ok((0, 0));
        }
        let repo = self.open()?;
        let base = repo
            .merge_base(a, b)
            .map_err(GitError::read)?
            .map(gix::Id::detach);
        let count = |tip: gix::ObjectId, other: gix::ObjectId| -> Result<u32, GitError> {
            if base == Some(tip) {
                return Ok(0);
            }
            let walk = repo
                .rev_walk([tip])
                .with_hidden([other])
                .all()
                .map_err(GitError::read)?;
            let mut n = 0u32;
            for info in walk {
                info.map_err(GitError::read)?;
                n += 1;
            }
            Ok(n)
        };
        Ok((count(a, b)?, count(b, a)?))
    }
}

#[cfg(test)]
mod tests;
