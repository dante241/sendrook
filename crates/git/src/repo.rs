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
        let root = root.canonicalize().map_err(GitError::read)?;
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
        let workdir = workdir.canonicalize().map_err(GitError::read)?;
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
    pub(crate) fn open(&self) -> Result<gix::Repository, GitError> {
        gix::open(&self.git_dir).map_err(GitError::read)
    }

    /// Commits reachable from `a` but not from `b`, and from `b` but not from `a`.
    #[cfg_attr(not(test), expect(dead_code))]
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
mod tests {
    use super::*;
    use crate::testkit::{git, repo};

    #[test]
    fn a_folder_outside_any_repository_has_none() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(Repo::discover(dir.path()).unwrap(), None);
    }

    #[test]
    fn the_prefix_is_where_the_root_sits_in_the_work_tree() {
        let (_tmp, dir) = repo();
        let top = Repo::discover(&dir).unwrap().unwrap();
        assert_eq!(top.prefix(), "");
        assert_eq!(top.workdir(), dir.canonicalize().unwrap());
        let sub = dir.join("sub/dir");
        std::fs::create_dir_all(&sub).unwrap();
        let nested = Repo::discover(&sub).unwrap().unwrap();
        assert_eq!(nested.prefix(), "sub/dir/");
        assert_eq!(nested.workdir(), top.workdir());
    }

    #[test]
    fn ahead_behind_counts_each_side_since_the_merge_base() {
        let (_tmp, dir) = repo();
        let id = |rev: &str| {
            gix::ObjectId::from_hex(git(&dir, &["rev-parse", rev]).trim().as_bytes()).unwrap()
        };
        git(&dir, &["switch", "-q", "-c", "side"]);
        for n in 0..2 {
            std::fs::write(dir.join("side.txt"), n.to_string()).unwrap();
            git(&dir, &["add", "-A"]);
            git(&dir, &["commit", "-q", "-m", "side"]);
        }
        git(&dir, &["switch", "-q", "main"]);
        std::fs::write(dir.join("main.txt"), "m").unwrap();
        git(&dir, &["add", "-A"]);
        git(&dir, &["commit", "-q", "-m", "main"]);
        let r = Repo::discover(&dir).unwrap().unwrap();
        assert_eq!(r.ahead_behind(id("main"), id("side")).unwrap(), (1, 2));
        assert_eq!(r.ahead_behind(id("side"), id("main")).unwrap(), (2, 1));
        assert_eq!(r.ahead_behind(id("main"), id("main")).unwrap(), (0, 0));
        assert_eq!(r.ahead_behind(id("main"), id("main~1")).unwrap(), (1, 0));
    }
}
