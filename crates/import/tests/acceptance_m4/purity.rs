//! AC-15.a: `sendrook-import` stays pure — normal dependencies are `sendrook-model`,
//! `serde`, `serde_json`, `thiserror` only (no `tokio`, no `sendrook-template` anywhere in
//! its tree), and neither the app nor the CLI depends on it directly.

use std::collections::BTreeSet;
use std::process::Command;

use crate::helpers::repo_root;

/// Package names printed by `cargo tree -p <pkg> -e normal --prefix none [--depth N]`.
fn tree(pkg: &str, depth: Option<u32>) -> BTreeSet<String> {
    let mut cmd = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()));
    cmd.current_dir(repo_root())
        .args(["tree", "-p", pkg, "-e", "normal", "--prefix", "none"]);
    if let Some(d) = depth {
        cmd.args(["--depth", &d.to_string()]);
    }
    let out = cmd.output().unwrap();
    assert!(
        out.status.success(),
        "cargo tree -p {pkg}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout)
        .unwrap()
        .lines()
        .filter_map(|l| l.split_whitespace().next())
        .map(str::to_string)
        .collect()
}

#[test]
fn ac15_a_import_depends_on_model_and_serde_only() {
    let mut direct = tree("sendrook-import", Some(1));
    direct.remove("sendrook-import");
    let allowed: BTreeSet<String> = ["sendrook-model", "serde", "serde_json", "thiserror"]
        .into_iter()
        .map(str::to_string)
        .collect();
    let extra: Vec<&String> = direct.difference(&allowed).collect();
    assert!(extra.is_empty(), "sendrook-import depends on {extra:?}");
    assert!(direct.contains("sendrook-model"), "{direct:?}");

    let all = tree("sendrook-import", None);
    for banned in ["tokio", "sendrook-template"] {
        assert!(
            !all.contains(banned),
            "{banned} in the tree of sendrook-import"
        );
    }
    let workspace: Vec<&String> = all
        .iter()
        .filter(|p| p.starts_with("sendrook-") && *p != "sendrook-import")
        .collect();
    assert_eq!(
        workspace,
        ["sendrook-model"],
        "workspace crates under import"
    );
}

#[test]
fn ac15_a_app_and_cli_do_not_depend_on_import() {
    for pkg in ["sendrook-app", "sendrook-cli"] {
        let direct = tree(pkg, Some(1));
        assert!(
            !direct.contains("sendrook-import"),
            "{pkg} depends on sendrook-import directly: {direct:?}"
        );
    }
}
