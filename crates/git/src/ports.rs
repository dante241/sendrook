//! What the crate needs from outside: a way to start the `git` command line. The
//! composition side implements it (the engine, over its process crate).

use std::ffi::OsStr;
use std::io;
use std::path::Path;
use std::process::{Child, ExitStatus};

/// One change to the environment the process inherits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GitEnv<'a> {
    Set(&'a OsStr, &'a OsStr),
    Remove(&'a OsStr),
}

/// A `git` process to start: stdin is always null.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitCommand<'a> {
    pub program: &'a Path,
    pub args: Vec<&'a OsStr>,
    /// Working directory; `None` keeps the caller's.
    pub dir: Option<&'a Path>,
    /// Applied in order.
    pub env: Vec<GitEnv<'a>>,
    /// stdout and stderr piped; else both null.
    pub piped: bool,
    /// In a session of its own (unix: no controlling terminal, the whole process
    /// group can be killed; Windows: no console window).
    pub detach: bool,
}

/// Starts and kills `git` processes exactly as a [`GitCommand`] describes.
pub trait GitSpawner: Send + Sync {
    fn spawn(&self, cmd: GitCommand<'_>) -> io::Result<Child>;
    /// Runs the command to its end.
    fn status(&self, cmd: GitCommand<'_>) -> io::Result<ExitStatus>;
    /// Kills `child` with its whole process group (it was started with `detach`)
    /// and reaps it.
    fn kill_tree(&self, child: &mut Child);
}
