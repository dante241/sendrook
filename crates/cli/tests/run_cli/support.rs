//! The fixture of the `run` tests: the `shop-api` workspace (`Shop`), its recording
//! server and the output helpers of the CLI acceptance suite, compiled into this binary
//! from their files (not copied).

#![allow(dead_code)]

use std::fs;
use std::path::Path;
use std::process::Output;

#[path = "../acceptance_m5a/m5b/server.rs"]
mod server;
#[allow(clippy::module_inception, unused_imports)]
#[path = "../acceptance_m5a/m5b/support.rs"]
mod support;
#[path = "../acceptance_m5a/m5b/workspace.rs"]
mod workspace;

pub use self::support::*;

pub fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

/// Stdout lines that are neither a request line nor a test line.
pub fn other_lines(out: &Output) -> Vec<String> {
    let requests = request_lines(out);
    stdout(out)
        .lines()
        .filter(|l| !l.starts_with("[test] ") && !requests.iter().any(|r| r == l))
        .map(str::to_string)
        .collect()
}

/// The last stdout line (the run summary).
pub fn last_line(out: &Output) -> String {
    stdout(out)
        .lines()
        .rfind(|l| !l.trim().is_empty())
        .unwrap_or_else(|| panic!("empty stdout"))
        .to_string()
}

/// Whether some stderr line starts with `prefix`.
pub fn stderr_has(out: &Output, prefix: &str) -> bool {
    stderr(out).lines().any(|l| l.starts_with(prefix))
}

/// Names of the files in `dir`.
pub fn file_names(dir: &Path) -> Vec<String> {
    fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect()
}

/// `name` is `<stem>-<8 digits>-<6 digits>.<ext>`.
pub fn is_report_name(name: &str, stem: &str, ext: &str) -> bool {
    let Some(rest) = name
        .strip_prefix(stem)
        .and_then(|r| r.strip_prefix('-'))
        .and_then(|r| r.strip_suffix(ext))
        .and_then(|r| r.strip_suffix('.'))
    else {
        return false;
    };
    let digits = |s: &str, n: usize| s.len() == n && s.bytes().all(|b| b.is_ascii_digit());
    rest.split_once('-')
        .is_some_and(|(date, time)| digits(date, 8) && digits(time, 6))
}
