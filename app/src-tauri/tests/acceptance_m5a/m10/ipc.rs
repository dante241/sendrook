//! The source control commands through IPC on `MockRuntime` with the real engine:
//! registered in `invoke_handler`, `build.rs` and the committed `bindings.ts` (thin
//! bodies, camelCase TS calls, model types), the main and Git window capabilities, and
//! the IPC error object of a refused commit.

use std::collections::BTreeSet;

use serde_json::{Value, json};

use super::support::*;
use crate::support::{allow, commands_in_source, permissions, read};

/// › IPC: the 15 commands and their TS calls.
const COMMANDS: [(&str, &str); 15] = [
    ("git_status", "gitStatus: ("),
    ("git_init", "gitInit: ("),
    ("git_branches", "gitBranches: ("),
    ("git_log", "gitLog: (limit: number"),
    ("git_diff", "gitDiff: (path: string, staged: boolean"),
    ("git_stage", "gitStage: (paths: string[]"),
    ("git_unstage", "gitUnstage: (paths: string[]"),
    ("git_commit", "gitCommit: (message: string"),
    ("git_switch", "gitSwitch: (branch: string, create: boolean"),
    ("git_sync", "gitSync: (kind: GitSyncKind, op: "),
    ("git_cancel", "gitCancel: (op: "),
    ("git_conflict", "gitConflict: (path: string"),
    (
        "git_resolve",
        "gitResolve: (path: string, resolution: GitResolution",
    ),
    ("git_merge_abort", "gitMergeAbort: ("),
    ("window_open_git", "windowOpenGit: ("),
];

/// › Model types carried by the bindings.
const MODEL_TYPES: [&str; 15] = [
    "GitFileState",
    "GitMark",
    "GitSide",
    "GitSyncKind",
    "GitFile",
    "GitItemMark",
    "GitMerge",
    "GitRepo",
    "GitStatus",
    "GitBranch",
    "GitCommit",
    "GitDiff",
    "GitConflictField",
    "GitConflict",
    "GitResolution",
];

/// › IPC: the permissions of `capabilities/git.json`.
const GIT_WINDOW: [&str; 25] = [
    "core:default",
    "core:event:default",
    "core:window:allow-start-dragging",
    "core:window:allow-show",
    "allow-app-info",
    "allow-app-open-link",
    "allow-settings-get",
    "allow-window-open",
    "allow-window-run-command",
    "allow-window-close",
    "allow-git-available",
    "allow-git-status",
    "allow-git-init",
    "allow-git-branches",
    "allow-git-log",
    "allow-git-diff",
    "allow-git-stage",
    "allow-git-unstage",
    "allow-git-commit",
    "allow-git-switch",
    "allow-git-sync",
    "allow-git-cancel",
    "allow-git-conflict",
    "allow-git-resolve",
    "allow-git-merge-abort",
];

fn strings(v: &Value) -> BTreeSet<String> {
    v.as_array()
        .unwrap_or_else(|| panic!("not an array: {v}"))
        .iter()
        .map(|p| match p {
            Value::String(s) => s.clone(),
            other => other["identifier"].as_str().unwrap_or_default().to_string(),
        })
        .collect()
}

#[test]
fn ac19_a_commands_registered_bound_and_thin() {
    let lib = read("src/lib.rs");
    let collected = lib
        .split("collect_commands!")
        .nth(1)
        .expect("no collect_commands!");
    let collected = &collected[..collected.find(']').unwrap_or(collected.len())];
    let build = read("build.rs");
    let bindings = read("../ui/src/lib/bindings.ts");
    let found = commands_in_source();
    for (cmd, ts) in COMMANDS {
        assert!(
            collected.contains(&format!("::{cmd}")),
            "collect_commands! lacks {cmd}"
        );
        assert!(
            build.contains(&format!("\"{cmd}\"")),
            "build.rs COMMANDS lacks {cmd}"
        );
        assert!(bindings.contains(ts), "bindings.ts lacks {ts}");
        let (_, lines) = found
            .iter()
            .find(|(n, _)| n == cmd)
            .unwrap_or_else(|| panic!("no #[tauri::command] fn {cmd}"));
        assert!(*lines <= 20, "{cmd} spans {lines} lines");
    }
    for name in MODEL_TYPES {
        assert!(
            bindings.contains(&format!("export type {name} =")),
            "bindings.ts lacks {name}"
        );
    }
}

#[test]
fn ac19_b_main_and_git_window_capabilities() {
    let main = permissions();
    for p in [
        "allow-git-status",
        "allow-git-init",
        "allow-window-open-git",
    ] {
        assert!(main.contains(p), "default.json lacks {p}");
    }
    let git_in_main: Vec<&String> = main
        .iter()
        .filter(|p| p.starts_with("allow-git-"))
        .collect();
    let allowed: BTreeSet<String> = ["status", "init", "available"]
        .iter()
        .map(|c| allow(&format!("git_{c}")))
        .collect();
    assert!(
        git_in_main.iter().all(|p| allowed.contains(*p)),
        "a git write command in default.json: {git_in_main:?}"
    );

    let caps: Value = serde_json::from_str(&read("capabilities/git.json")).unwrap();
    assert_eq!(caps["identifier"], "git", "{caps}");
    assert_eq!(caps["windows"], json!(["git-*"]), "{caps}");
    let want: BTreeSet<String> = GIT_WINDOW.iter().map(|s| (*s).to_owned()).collect();
    assert_eq!(strings(&caps["permissions"]), want);
}

#[test]
fn ac19_d_refused_commit_is_a_coded_ipc_error() {
    // Committing is a Git window command (main windows only read the status).
    let fx = fx();
    let (_, git_window) = fx.open_git();
    for message in ["", "  \n"] {
        let e = err(&git_window, "git_commit", json!({ "message": message }));
        assert_eq!(e["code"], "git.empty_message", "{message:?}: {e}");
        assert!(e["message"].as_str().is_some_and(|m| !m.is_empty()), "{e}");
        assert!(e.get("detail").is_none_or(Value::is_object), "{e}");
    }
    assert_eq!(git(&fx.root, &["rev-list", "--count", "HEAD"]).trim(), "1");
}
