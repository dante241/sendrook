//! The `sendrook load` tests' view of the `load-api` fixture of the CLI acceptance suite
//! (`shared`, compiled from its file): the server's requests by path and header, and
//! `sendrook load` run plain, with both streams interleaved, or interrupted.

use std::fs::{self, File};
use std::ops::Deref;
use std::process::Output;

#[path = "../../acceptance_m5a/m6a/support.rs"]
mod shared;

pub use shared::*;

/// `sendrook init load-api` with the files of the fixture and the secret `token`.
pub struct LoadApi(LoadFx);

impl Deref for LoadApi {
    type Target = LoadFx;

    fn deref(&self) -> &LoadFx {
        &self.0
    }
}

impl LoadApi {
    pub fn new() -> LoadApi {
        LoadApi(LoadFx::new())
    }

    /// `sendrook load <workspace>/<rel> <args…>`.
    pub fn load_raw(&self, rel: &str, args: &[&str]) -> Output {
        let mut cmd = self.command(PASSPHRASE);
        cmd.arg("load")
            .arg(self.path(rel))
            .args(args)
            .output()
            .unwrap()
    }

    /// Stdout and stderr of `sendrook load <workspace>/<rel> <args…>` interleaved in one
    /// text as written, with the exit code.
    pub fn load_interleaved(&self, rel: &str, args: &[&str]) -> (Option<i32>, String) {
        let file = self.tmp.path().join("interleaved.txt");
        let sink = File::create(&file).unwrap();
        let mut cmd = self.command(PASSPHRASE);
        cmd.arg("load").arg(self.path(rel)).args(args);
        let status = (cmd.stdout(sink.try_clone().unwrap()).stderr(sink))
            .status()
            .unwrap();
        (status.code(), fs::read_to_string(file).unwrap())
    }

    /// Runs `sendrook load <workspace>/<rel> --env Local <args…>`, sends SIGINT once the
    /// server received `/slow` and returns the output with the time from the signal.
    #[cfg(unix)]
    pub fn interrupted(&self, rel: &str, args: &[&str]) -> (Output, std::time::Duration) {
        let target = self.path(rel);
        let all = [&["load", target.as_str(), "--env", "Local"], args].concat();
        self.0.interrupted(&all, "/slow", 1)
    }

    /// Paths of the requests the server received, in arrival order.
    pub fn paths(&self) -> Vec<String> {
        self.server.paths()
    }

    /// Values of header `name` (lower-case) of the requests on `path`.
    pub fn header_values(&self, path: &str, name: &str) -> Vec<String> {
        (self.server.hits().iter().filter(|h| h.path() == path))
            .filter_map(|h| h.header(name).map(str::to_owned))
            .collect()
    }
}

/// Index of the first line of `text` starting with `prefix`.
pub fn line_index(text: &str, prefix: &str) -> Option<usize> {
    text.lines().position(|l| l.starts_with(prefix))
}
