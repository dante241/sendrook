//! The Git window and `git://changed` through IPC on `MockRuntime` with the real engine:
//! one `git-<ULID>` window per engine on `index.html?view=git`, the status event to the
//! main and Git windows of the engine only (listeners confirmed live by a probe; a
//! second workspace in its own main window), the Window menu entry, and the Git window
//! closing with the last main window of its engine.

use std::thread;

use serde_json::json;
use tauri::Manager;

use super::support::*;
use crate::support::read;

#[test]
fn ac20_a_window_open_git_opens_one_git_window_per_engine() {
    let fx = fx();
    let (label, w) = fx.open_git();
    assert!(is_git_label(&label), "{label}");
    let url = w.url().unwrap();
    assert!(url.path().ends_with("index.html"), "{url}");
    assert_eq!(url.query(), Some("view=git"), "{url}");
    assert!(git_bound(&w), "bound to the caller's engine");

    let before = fx.h.app.webview_windows().len();
    let again = ok(fx.main(), "window_open_git", json!({}));
    assert_eq!(again, json!(label));
    assert_eq!(fx.h.app.webview_windows().len(), before, "no new window");
    assert_eq!(fx.git_labels(), vec![label]);
}

#[test]
fn ac20_b_git_changed_reaches_the_engines_windows_only() {
    let fx = fx();
    // A second workspace, shown in a main window of its own.
    let other = create_workspace(
        fx.main(),
        &dunce::canonicalize(fx.dir.path()).unwrap(),
        "Other",
    );
    commit_all(&other);
    ok(fx.main(), "workspace_open", json!({ "path": fx.root }));
    let receipt = ok(
        fx.main(),
        "window_open",
        json!({ "target": { "type": "workspace", "path": other } }),
    );
    let other_main = fx.window(receipt["label"].as_str().unwrap());
    let (_, git_window) = fx.open_git();

    let at_main = on_window(fx.main(), "git://changed");
    let at_git = on_window(&git_window, "git://changed");
    let at_other = on_window(&other_main, "git://changed");

    std::fs::write(fx.root.join("notes.md"), "hello\n").unwrap();
    for (name, sink) in [("main", &at_main), ("git", &at_git)] {
        let v = sink.wait(&format!("git://changed with notes.md at {name}"), |v| {
            lists(v, "notes.md")
        });
        for key in ["available", "repo", "files", "items"] {
            assert!(v.get(key).is_some(), "GitStatus lacks {key}: {v}");
        }
    }
    thread::sleep(QUIET);
    assert!(
        at_other.all().iter().all(|v| !lists(v, "notes.md")),
        "the other workspace's window got W's status: {:?}",
        at_other.all()
    );
}

#[test]
fn ac20_c_window_menu_has_git_after_api_design() {
    let menu = read("src/menu.rs");
    let design = menu
        .find("Command(\"api-design\", \"menu-window-api-design\")")
        .expect("api-design entry");
    let rest = &menu[design..];
    let next = rest[1..]
        .find("Command(")
        .map(|i| &rest[i + 1..])
        .expect("an entry after api-design");
    assert!(
        next.starts_with("Command(\"git-open\", \"menu-window-git\")"),
        "next entry: {}",
        &next[..next.len().min(60)]
    );
    let ftl = read("../../locales/en/menu.ftl");
    assert!(
        ftl.lines().any(|l| l.trim() == "menu-window-git = Git"),
        "menu.ftl lacks menu-window-git"
    );
}

#[test]
fn ac20_d_closing_the_last_main_window_closes_the_git_window() {
    let fx = fx();
    let (_, git_window) = fx.open_git();
    assert!(git_bound(&git_window));
    ok(fx.main(), "window_close", json!({}));
    eventually("the Git window to close", || {
        (!git_bound(&git_window)).then_some(())
    });
}
