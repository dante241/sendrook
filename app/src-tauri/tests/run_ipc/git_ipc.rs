//! The Git commands over IPC: the 14 `git_*` commands and `window_open_git`
//! (registration in `invoke_handler` and `build.rs`, thin bodies, the committed
//! `bindings.ts` regenerated from the code), the
//! capabilities of the main and `git-*` windows, the `git-<ULID>` window (one per
//! engine, `index.html?view=git`, closed with the last main window of its engine) and the
//! `git-open` item of the native Window menu.
//!
//! These hold on the engine skeleton: a command is only ever invoked from a window that
//! is not bound to an engine (built directly, or released by a close), so it fails with
//! the app's own `{code, message, detail?}` before any engine body runs, while a command
//! missing from `invoke_handler` or denied by the window's capability fails with Tauri's
//! string error. `git_commit("")` → `git.empty_message` and `git://changed` reaching the
//! main and Git windows of one engine need the engine bodies; the app acceptance suite
//! checks them.

use std::collections::BTreeSet;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use sendrook_app::windows::{WindowKind, WindowSpec};
use sendrook_model::Id;
use serde_json::{Value, json};
use tauri::Manager;

use crate::mock_ipc::{assert_ipc_error, tauri_error};
use crate::support::*;

/// The 14 Git commands of the contract (› IPC).
const GIT_COMMANDS: [&str; 14] = [
    "git_status",
    "git_init",
    "git_branches",
    "git_log",
    "git_diff",
    "git_stage",
    "git_unstage",
    "git_commit",
    "git_switch",
    "git_sync",
    "git_cancel",
    "git_conflict",
    "git_resolve",
    "git_merge_abort",
];

/// The 15 commands of the contract: the Git commands and `window_open_git`.
fn commands() -> Vec<&'static str> {
    let mut all = GIT_COMMANDS.to_vec();
    all.push("window_open_git");
    all
}

/// Types of the contract (› Model).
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

/// › IPC: the exact permission set of `capabilities/git.json`.
const GIT_PERMISSIONS: [&str; 25] = [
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

/// Valid arguments of each Git command, so Tauri never refuses them as malformed.
fn git_calls() -> Vec<(&'static str, Value)> {
    let op = Id::new().to_string();
    vec![
        ("git_status", json!({})),
        ("git_init", json!({})),
        ("git_branches", json!({})),
        ("git_log", json!({ "limit": 20 })),
        ("git_diff", json!({ "path": "a.yaml", "staged": false })),
        ("git_stage", json!({ "paths": ["a.yaml"] })),
        ("git_unstage", json!({ "paths": ["a.yaml"] })),
        ("git_commit", json!({ "message": "m" })),
        ("git_switch", json!({ "branch": "b", "create": false })),
        ("git_sync", json!({ "kind": "fetch", "op": op })),
        ("git_cancel", json!({ "op": op })),
        ("git_conflict", json!({ "path": "a.yaml" })),
        (
            "git_resolve",
            json!({ "path": "a.yaml", "resolution": { "type": "ours" } }),
        ),
        ("git_merge_abort", json!({})),
    ]
}

/// `^git-[0-9A-HJKMNP-TV-Z]{26}$`
fn is_git_label(label: &str) -> bool {
    const ULID: &str = "0123456789ABCDEFGHJKMNPQRSTVWXYZ";
    label
        .strip_prefix("git-")
        .is_some_and(|u| u.len() == 26 && u.chars().all(|c| ULID.contains(c)))
}

fn window(from: &Window, label: &str) -> Window {
    let app = from.app_handle().clone();
    wait_until(|| app.get_webview_window(label).is_some());
    app.get_webview_window(label).unwrap()
}

/// A window `label` of the app that no engine is bound to.
fn unbound(from: &Window, label: &str) -> Window {
    tauri::WebviewWindowBuilder::new(from.app_handle(), label, Default::default())
        .build()
        .unwrap()
}

fn open_git(from: &Window) -> String {
    let label = ok(from, "window_open_git", json!({}));
    label.as_str().unwrap().to_owned()
}

fn git_count(w: &Window) -> usize {
    let all = w.app_handle().webview_windows();
    all.keys().filter(|l| l.starts_with("git-")).count()
}

/// `invoke` that gives up after 10 s (`None`): a command reaching an engine body the
/// skeleton leaves unwritten never answers.
fn probe(w: &Window, cmd: &str, args: Value) -> Option<Result<Value, Value>> {
    let (tx, rx) = mpsc::channel();
    let (w, cmd2) = (w.clone(), cmd.to_owned());
    thread::spawn(move || {
        let _ = tx.send(invoke(&w, &cmd2, args));
    });
    rx.recv_timeout(Duration::from_secs(10)).ok()
}

/// Asserts `cmd` reached its own body from window `w`: registered and allowed, so the
/// error is the app's IPC object (the window is unbound), never Tauri's string.
fn assert_reaches_command(w: &Window, cmd: &str, args: Value) {
    let e = match probe(w, cmd, args) {
        Some(Err(e)) => e,
        other => panic!("{cmd} from unbound {}: {other:?}", w.label()),
    };
    assert!(tauri_error(&e).is_none(), "{cmd} from {}: {e}", w.label());
    assert_ipc_error(cmd, &e);
}

/// Asserts Tauri refuses `cmd` from window `w` (not allowed by its capability).
fn assert_denied(w: &Window, cmd: &str, args: Value) {
    let e = err(w, cmd, args);
    assert!(
        tauri_error(&e).is_some(),
        "{cmd} is allowed from {}: {e}",
        w.label()
    );
}

fn capability(file: &str) -> (Value, BTreeSet<String>) {
    let cap: Value = serde_json::from_str(&read(&format!("capabilities/{file}"))).unwrap();
    let list: Vec<String> = cap["permissions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p.as_str().unwrap().to_owned())
        .collect();
    let perms: BTreeSet<String> = list.iter().cloned().collect();
    assert_eq!(perms.len(), list.len(), "duplicate permission: {list:?}");
    (cap, perms)
}

#[test]
fn ac19_a_the_fifteen_commands_are_registered_with_thin_bodies() {
    let source = commands_in_source();
    let build = read("build.rs");
    for cmd in commands() {
        // AC-19.a / AR-61: "mỗi lệnh ≤ 20 dòng", counted from the `fn` line.
        let (_, lines) = source
            .iter()
            .find(|(name, _)| name == cmd)
            .unwrap_or_else(|| panic!("no #[tauri::command] {cmd} under src/commands/"));
        assert!(*lines <= 20, "{cmd} spans {lines} lines");
        // AC-19.a: "15 lệnh có trong … `build.rs`".
        assert!(
            build.contains(&format!("\"{cmd}\"")),
            "build.rs COMMANDS lacks {cmd}"
        );
    }
    // `git.rs` holds the Git commands; `window_open_git` sits with the window commands.
    let git = read("src/commands/git.rs");
    for cmd in GIT_COMMANDS {
        assert!(
            git.contains(&format!("fn {cmd}")),
            "commands/git.rs lacks {cmd}"
        );
    }
    assert!(read("src/commands/window.rs").contains("fn window_open_git"));
}

#[test]
fn ac19_a_committed_bindings_have_every_model_type_and_the_fifteen_commands() {
    let ts = read("../ui/src/lib/bindings.ts");
    // AC-19.a: "`bindings.ts` (sinh lại)" carries the model types and the commands.
    let missing: Vec<&str> = MODEL_TYPES
        .into_iter()
        .filter(|name| !ts.contains(name))
        .collect();
    assert!(missing.is_empty(), "bindings.ts lacks types {missing:?}");
    let missing: Vec<&str> = commands()
        .into_iter()
        .filter(|cmd| !ts.contains(&format!("\"{cmd}\"")))
        .collect();
    assert!(missing.is_empty(), "bindings.ts lacks commands {missing:?}");
}

#[test]
fn ac19_a_committed_bindings_equal_the_generated_ones_with_the_fifteen_commands() {
    // AC-19.a: "`bindings.ts` (sinh lại, khớp code)".
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("bindings.ts");
    sendrook_app::specta_builder::<tauri::Wry>()
        .export(specta_typescript::Typescript::default(), &path)
        .unwrap();
    let generated = std::fs::read_to_string(path).unwrap();
    for cmd in commands() {
        assert!(
            generated.contains(&format!("\"{cmd}\"")),
            "specta_builder lacks {cmd}"
        );
    }
    assert!(
        generated == read("../ui/src/lib/bindings.ts"),
        "bindings.ts is stale: run UPDATE_BINDINGS=1 cargo test -p sendrook-app --test it bindings::"
    );
}

#[test]
fn ac19_a_ac19_b_every_git_command_is_invocable_from_a_git_window_and_nothing_else() {
    // AC-19.a: "15 lệnh có trong `invoke_handler`"; AC-19.b: `git.json` for `git-*`.
    let h = harness();
    let w = unbound(&h.main, &format!("git-{}", Id::new()));
    for (cmd, args) in git_calls() {
        assert_reaches_command(&w, cmd, args);
    }
    // AC-19.b: "không `spec-*`/`mock-*`/`env-*`/`workspace-*`"; no `window_open_git`.
    assert_denied(&w, "env_list", json!({}));
    assert_denied(&w, "workspace_tree", json!({}));
    assert_denied(&w, "spec_list", json!({}));
    assert_denied(&w, "mock_list", json!({}));
    assert_denied(&w, "window_open_git", json!({}));
}

#[test]
fn ac19_a_ac19_b_a_workspace_window_gets_git_status_init_and_open_only() {
    // AC-19.b: "`default.json` (main, `workspace-*`) thêm đúng `allow-git-status`,
    // `allow-git-init`, `allow-window-open-git` (không lệnh git ghi nào)".
    let h = harness();
    let w = unbound(&h.main, &format!("workspace-{}", Id::new()));
    let calls = git_calls();
    for (cmd, args) in &calls {
        if ["git_status", "git_init"].contains(cmd) {
            assert_reaches_command(&w, cmd, args.clone());
        } else {
            assert_denied(&w, cmd, args.clone());
        }
    }
    assert_reaches_command(&w, "window_open_git", json!({}));
}

#[test]
fn ac19_b_ac19_c_default_capability_adds_exactly_the_three_git_permissions() {
    // `default.json` had 177 permissions after the Git window; 202 since the Extensions window, templates,
    // the plugin list, the assistant (with `ai_continue`, `ai_conversation_end`),
    // `mcp_server_status`, `mcp_server_activity`, `mcp_server_answer`, `mcp_server_token`,
    // `mcp_server_token_reset` and `update_check`, `update_install`, `update_pending`.
    let perms = permissions();
    assert_eq!(perms.len(), 202, "default.json permission count");
    for p in [
        "allow-git-status",
        "allow-git-init",
        "allow-window-open-git",
    ] {
        assert!(perms.contains(p), "default.json lacks {p}");
    }
    for cmd in GIT_COMMANDS {
        if !["git_status", "git_init"].contains(&cmd) {
            assert!(
                !perms.contains(&allow(cmd)),
                "default.json has {}",
                allow(cmd)
            );
        }
    }
}

#[test]
fn ac19_b_git_capability_is_exactly_the_listed_set_for_git_windows() {
    // AC-19.b: "`git.json` mới cho `git-*` có đúng tập quyền liệt kê (25 quyền)".
    let (cap, perms) = capability("git.json");
    assert_eq!(cap["identifier"], "git");
    assert_eq!(cap["windows"], json!(["git-*"]));
    let want: BTreeSet<String> = GIT_PERMISSIONS.map(String::from).into();
    assert_eq!(perms, want);
    for p in &perms {
        for banned in ["spec-", "mock-", "env-", "workspace-"] {
            assert!(!p.contains(banned), "git.json has {p}");
        }
    }
}

#[test]
fn ac19_c_capability_files_are_the_window_kinds() {
    // AC-19.c: "7 file capability gồm `git.json`"; `extensions.json` since the Extensions
    // window.
    let files: BTreeSet<String> = std::fs::read_dir(crate_dir().join("capabilities"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    let want = [
        "apidesign.json",
        "default.json",
        "extensions.json",
        "git.json",
        "loadtest.json",
        "runner.json",
        "settings.json",
        "workspaces.json",
    ];
    assert_eq!(files, BTreeSet::from(want.map(String::from)));
}

#[test]
fn ac20_a_git_window_spec_is_view_git() {
    let spec = WindowSpec::git("git-x");
    assert_eq!(spec.label, "git-x");
    assert_eq!(spec.url, "index.html?view=git");
    assert_eq!(spec.kind, WindowKind::Git);
}

#[test]
fn ac20_a_open_returns_one_git_window_per_engine() {
    // AC-20.a: "`window_open_git` → nhãn `git-<ULID>`, URL `index.html?view=git`; lần
    // hai → cùng nhãn, không cửa sổ mới".
    let h = harness();
    let _ws = create_workspace(&h.main, "Repo");
    let label = open_git(&h.main);
    assert!(is_git_label(&label), "{label}");
    let g = window(&h.main, &label);
    let url = g.url().unwrap();
    assert!(url.path().ends_with("index.html"), "{url}");
    assert_eq!(url.query(), Some("view=git"), "{url}");
    assert_eq!(
        open_git(&h.main),
        label,
        "the second call reuses the window"
    );
    assert_eq!(git_count(&h.main), 1);

    // Another workspace (another engine) gets its own Git window.
    let other = shop(&server());
    let target = json!({ "type": "workspace", "path": other.root() });
    let made = ok(&h.main, "window_open", json!({ "target": target }));
    let w2 = window(&h.main, made["label"].as_str().unwrap());
    let second = open_git(&w2);
    assert!(is_git_label(&second) && second != label, "{second}");
    assert_eq!(open_git(&w2), second);
    assert_eq!(open_git(&h.main), label);
    assert_eq!(git_count(&h.main), 2);
}

#[test]
fn ac20_c_window_menu_has_git_open_right_after_api_design() {
    // AC-20.c: "menu Window có `Command("git-open", "menu-window-git")` ngay sau
    // `api-design`" (the `BAR` entry the contract names); `menu-window-git` = "Git".
    let bar: String = read("src/menu.rs")
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    assert!(
        bar.contains(
            "Command(\"api-design\",\"menu-window-api-design\"),Command(\"git-open\",\"menu-window-git\")"
        ),
        "the Window menu lacks git-open right after api-design"
    );
    for lang in ["en", "vi"] {
        let ftl = std::fs::read_to_string(
            crate_dir()
                .join("../../locales")
                .join(lang)
                .join("menu.ftl"),
        )
        .unwrap();
        let value = ftl.lines().find_map(|l| {
            let (k, v) = l.split_once('=')?;
            (k.trim() == "menu-window-git").then(|| v.trim().to_owned())
        });
        let value = value.unwrap_or_else(|| panic!("{lang}/menu.ftl lacks menu-window-git"));
        assert!(!value.is_empty(), "{lang}");
        if lang == "en" {
            assert_eq!(value, "Git");
        }
    }
}

#[test]
fn ac20_d_closing_the_last_main_window_closes_its_git_window() {
    // AC-20.d: "đóng cửa sổ main cuối của engine → cửa sổ `git-*` của engine đó đóng
    // theo". MockRuntime keeps closed windows registered; a closed window is one the app
    // released, so its commands no longer find a binding.
    let h = harness();
    let _ws = create_workspace(&h.main, "Repo");
    let g = window(&h.main, &open_git(&h.main));
    ok(&h.main, "window_close", json!({}));
    assert!(
        matches!(probe(&g, "git_status", json!({})), Some(Err(_))),
        "the Git window is still bound"
    );
}
