#![cfg(feature = "acceptance")]
//! Acceptance suite of the CLI for scripts, black-box through the `sendrook` binary:
//! `sendrook send` skips scripts in an untrusted workspace and prints one line per test
//! in a trusted one. Fixture (`support.rs`): the `team-api` parts these clauses send
//! (collection `Team API` with its scripts, folder `Users` → `Echo user`, `Missing`,
//! environment `Development`) and the local fixture server; HOME and the XDG/AppData
//! folders point into temp directories.
//!
//! Run: `cargo test -p sendrook-cli --features acceptance --test acceptance`. The older
//! suites load as modules `m1`, `m3`, `m3b`, `m4`, `m4b`, `m4c` (filter `m4c::`).
//!
//! | Clause | Tests |
//! |---|---|
//! | AC-15.g | `ac15_g_untrusted_send_skips_scripts_with_a_warning` |
//! | AC-15.h | `ac15_h_trusted_send_prints_test_lines` |
#![allow(clippy::disallowed_methods)]

#[path = "../acceptance_m1/main.rs"]
mod m1;
mod m11b;
mod m12b;
#[path = "../acceptance_m3/main.rs"]
mod m3;
#[path = "../acceptance_m3b/main.rs"]
mod m3b;
#[path = "../acceptance_m4/main.rs"]
mod m4;
#[path = "../acceptance_m4b/main.rs"]
mod m4b;
#[path = "../acceptance_m4c/main.rs"]
mod m4c;
mod m5b;
mod m5c;
mod m6a;
mod m7a;
mod m7b;
mod m8a;
mod m8b;
mod m9b;
mod support;

use support::*;

#[test]
fn ac15_g_untrusted_send_skips_scripts_with_a_warning() {
    let fx = Fixture::new();
    let clone = fx.untrusted_copy();
    let out = fx.send(&clone.join(ECHO_FILE));
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr(&out));
    assert!(
        stderr(&out).contains("script.skipped_untrusted"),
        "{}",
        stderr(&out)
    );
    assert!(!stderr(&out).contains("[test]"), "{}", stderr(&out));
}

#[test]
fn ac15_h_trusted_send_prints_test_lines() {
    let fx = Fixture::new();
    let out = fx.send(&fx.root.join(ECHO_FILE));
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr(&out));
    let err = stderr(&out);
    for line in [
        "[test] pass collection ok",
        "[test] pass echoes name",
        "[test] pass status 200",
    ] {
        assert!(
            err.lines().any(|l| l == line),
            "missing {line:?} in:\n{err}"
        );
    }

    let out = fx.send(&fx.root.join(MISSING_FILE));
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr(&out));
    let err = stderr(&out);
    assert!(
        err.lines().any(
            |l| l == "[test] fail found: expected response to have status code 200 but got 404"
        ),
        "{err}"
    );
}
