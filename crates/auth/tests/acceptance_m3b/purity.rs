//! AC-12.a: `sendrook-auth` is pure (no IO crates, no upper Sendrook crates, no banned crypto).

use std::collections::BTreeSet;
use std::process::Command;

use crate::common::repo_root;

#[test]
fn ac12_a_auth_crate_has_no_io_or_banned_dependencies() {
    let out = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()))
        .current_dir(repo_root())
        .args([
            "tree",
            "-p",
            "sendrook-auth",
            "-e",
            "normal",
            "--prefix",
            "none",
            "--format",
            "{p}",
        ])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let deps: BTreeSet<String> = String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|l| l.split_whitespace().next())
        .map(str::to_string)
        .collect();
    assert!(deps.contains("sendrook-model"), "{deps:?}");
    for banned in [
        "tokio",
        "sendrook-http",
        "sendrook-workspace",
        "sendrook-engine",
        "reqwest",
        "aws-lc-rs",
        "aws-lc-sys",
        "openssl-sys",
        "rsa",
    ] {
        assert!(
            !deps.contains(banned),
            "sendrook-auth pulls {banned}: {deps:?}"
        );
    }
}
