//! Git for Sendrook: the repository around a workspace is read with `gix` (status,
//! branches, log, diffs, conflict stages) and changed only through the `git` command
//! line (stage, commit, switch, fetch, pull, push), never by writing `.git` by hand.
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#![cfg_attr(test, allow(clippy::disallowed_methods))]

mod cli;
mod ports;
mod read;
mod repo;
mod status;
#[cfg(test)]
mod testkit;

pub use cli::{Cli, FIXED_ENV, REMOVED_ENV};
pub use ports::{GitCommand, GitEnv, GitSpawner};
pub use read::ConflictBlobs;
pub use repo::Repo;

/// Why a Git read or command failed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum GitError {
    #[error("Git is not installed")]
    NotInstalled,
    #[error("not in a Git repository")]
    NotARepo,
    /// `step` is the Git command that failed; `message` its trimmed stderr, else stdout.
    #[error("git {step} failed: {message}")]
    CommandFailed { step: &'static str, message: String },
    #[error("Git could not sign in to the remote: {message}")]
    AuthFailed { message: String },
    #[error("branch {branch} has no upstream branch")]
    NoUpstream { branch: String },
    #[error("nothing is staged to commit")]
    NothingToCommit,
    #[error("Git does not know who the user is")]
    IdentityMissing,
    #[error("the Git operation was cancelled")]
    Cancelled,
    #[error("could not read the Git repository: {message}")]
    Read { message: String },
}

impl GitError {
    /// Stable code of the error, as the engine reports it.
    pub fn code(&self) -> &'static str {
        match self {
            Self::NotInstalled => "git.not_installed",
            Self::NotARepo => "git.not_a_repo",
            Self::CommandFailed { .. } => "git.command_failed",
            Self::AuthFailed { .. } => "git.auth_failed",
            Self::NoUpstream { .. } => "git.no_upstream",
            Self::NothingToCommit => "git.nothing_to_commit",
            Self::IdentityMissing => "git.identity_missing",
            Self::Cancelled => "git.cancelled",
            Self::Read { .. } => "git.read_failed",
        }
    }

    /// A failed `gix` read.
    pub(crate) fn read(e: impl std::fmt::Display) -> Self {
        Self::Read {
            message: e.to_string(),
        }
    }
}
