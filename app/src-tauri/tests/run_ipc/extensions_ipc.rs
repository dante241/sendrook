//! The theme and template commands over IPC and the Extensions window: the 14 commands
//! of the contract (registration in `invoke_handler`, `build.rs` and `tests/contract.rs`,
//! thin bodies, the committed `bindings.ts` regenerated from the code), the capabilities
//! of the main, Settings and `extensions` windows, the single `extensions` window
//! (`index.html?view=extensions[&item=…]`) bound to the engine of the main window that
//! opened it, its `extensions://select` and the `extensions-open` item of the native
//! Window menu.
//!
//! These hold on the engine skeleton: a command is only ever invoked from a window that
//! is not bound to an engine, so it fails with the app's own `{code, message, detail?}`
//! before any engine body runs (an answer that never comes also means the command was
//! reached), while a command missing from `invoke_handler` or denied by the window's
//! capability fails with Tauri's string error. The binding of the Extensions window is
//! observed through what reaches it: `workspace://changed` of the engine it is bound to
//! and the `workspace` of its `extensions://select`.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use sendrook_app::AppState;
use sendrook_app::windows::{WindowKind, WindowSpec};
use sendrook_model::Id;
use serde_json::{Value, json};
use tauri::Manager;

use crate::mock_ipc::{assert_ipc_error, tauri_error};
use crate::support::*;

/// The 5 theme commands of the contract (› IPC).
const THEME_COMMANDS: [&str; 5] = [
    "theme_list",
    "theme_preview",
    "theme_install",
    "theme_remove",
    "theme_export",
];

/// The 8 template commands of the contract (› IPC).
const TEMPLATE_COMMANDS: [&str; 8] = [
    "template_list",
    "template_read",
    "template_save_request",
    "template_save_snippet",
    "template_rename",
    "template_delete",
    "template_instantiate",
    "template_insert_snippet",
];

/// The 14 commands of the contract: themes, templates and `window_open_extensions`.
fn commands() -> Vec<&'static str> {
    let mut all = THEME_COMMANDS.to_vec();
    all.extend(TEMPLATE_COMMANDS);
    all.push("window_open_extensions");
    all
}

/// Types of the contract (› Model), the app's `ExtensionsSelect` and the new
/// `UserSettings.color_theme` field.
const MODEL_TYPES: [&str; 19] = [
    "ThemeFonts",
    "ThemeVariant",
    "ThemeDef",
    "ThemeSource",
    "ThemeSwatch",
    "ThemeInfo",
    "ActiveTheme",
    "ThemeCatalog",
    "ThemePreview",
    "ThemeRemoved",
    "TemplateKind",
    "SnippetDef",
    "TemplateInfo",
    "TemplateList",
    "TemplateContent",
    "TemplateSaved",
    "TemplatesChanged",
    "ExtensionsSelect",
    "color_theme",
];

/// › IPC: what `default.json` (main windows) gains.
const MAIN_PERMISSIONS: [&str; 7] = [
    "allow-window-open-extensions",
    "allow-template-list",
    "allow-template-read",
    "allow-template-save-request",
    "allow-template-save-snippet",
    "allow-template-instantiate",
    "allow-template-insert-snippet",
];

/// › IPC: what `settings.json` gains.
const SETTINGS_PERMISSIONS: [&str; 2] = ["allow-theme-list", "allow-window-open-extensions"];

/// › IPC: the exact permission set of `capabilities/extensions.json`.
const EXTENSIONS_PERMISSIONS: [&str; 29] = [
    "core:default",
    "core:event:default",
    "core:window:allow-start-dragging",
    "core:window:allow-show",
    "dialog:allow-open",
    "dialog:allow-save",
    "allow-app-info",
    "allow-settings-get",
    "allow-settings-set",
    "allow-window-run-command",
    "allow-window-has-main",
    "allow-window-close",
    "allow-window-open-extensions",
    "allow-theme-list",
    "allow-theme-preview",
    "allow-theme-install",
    "allow-theme-remove",
    "allow-theme-export",
    "allow-template-list",
    "allow-template-read",
    "allow-template-rename",
    "allow-template-delete",
    "allow-plugin-list",
    "allow-plugin-preview",
    "allow-plugin-install",
    "allow-plugin-approve",
    "allow-plugin-set-enabled",
    "allow-plugin-set-grants",
    "allow-plugin-remove",
];

/// Valid arguments of each of the 14 commands, so Tauri never refuses them as malformed.
fn calls() -> Vec<(&'static str, Value)> {
    let missing = std::env::temp_dir().join("sendrook-missing.sendrook-theme.json");
    let path = "templates/a.req.yaml";
    let snippet = json!({ "name": "s", "description": null, "headers": [], "body": "x" });
    vec![
        ("theme_list", json!({})),
        ("theme_preview", json!({ "path": missing })),
        (
            "theme_install",
            json!({ "path": missing, "replace": false }),
        ),
        ("theme_remove", json!({ "id": "builtin:nord" })),
        (
            "theme_export",
            json!({ "id": "builtin:nord", "path": missing }),
        ),
        ("template_list", json!({})),
        ("template_read", json!({ "path": path })),
        (
            "template_save_request",
            json!({ "requestId": Id::new(), "name": "t", "replace": false }),
        ),
        (
            "template_save_snippet",
            json!({ "name": "s", "snippet": snippet, "replace": false }),
        ),
        ("template_rename", json!({ "path": path, "name": "u" })),
        ("template_delete", json!({ "path": path })),
        (
            "template_instantiate",
            json!({ "path": path, "parent": "Workspace", "name": null, "index": null }),
        ),
        (
            "template_insert_snippet",
            json!({ "requestId": Id::new(), "path": "templates/s.snippet.yaml" }),
        ),
        ("window_open_extensions", json!({ "item": null })),
    ]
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

/// Asserts `cmd` reached its own body from window `w` (registered and allowed): it
/// answers, fails with the app's IPC object, or never answers; never Tauri's string.
fn assert_allowed(w: &Window, cmd: &str, args: Value) {
    if let Some(Err(e)) = probe(w, cmd, args) {
        assert!(tauri_error(&e).is_none(), "{cmd} from {}: {e}", w.label());
        assert_ipc_error(cmd, &e);
    }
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

/// The permissions of `perms` that grant one of the 14 commands.
fn new_permissions(perms: &BTreeSet<String>) -> BTreeSet<String> {
    let granted: BTreeSet<String> = commands().into_iter().map(allow).collect();
    perms.intersection(&granted).cloned().collect()
}

fn set(items: &[&str]) -> BTreeSet<String> {
    items.iter().map(|s| (*s).to_owned()).collect()
}

/// Creates the empty workspace `name` from window `w` (which it binds); its root.
fn workspace(w: &Window, parent: &Path, name: &str) -> PathBuf {
    let made = ok(
        w,
        "workspace_create",
        json!({ "parent": parent, "name": name, "template": "Empty", "git": false, "gitignore": false }),
    );
    PathBuf::from(made["tree"]["root"].as_str().unwrap())
}

/// Opens a new main window on the workspace at `root`.
fn open_main(from: &Window, root: &Path) -> Window {
    let target = json!({ "type": "workspace", "path": root });
    let made = ok(from, "window_open", json!({ "target": target }));
    window(from, made["label"].as_str().unwrap())
}

fn open_extensions(from: &Window, item: Option<&str>) -> Window {
    assert_eq!(
        ok(from, "window_open_extensions", json!({ "item": item })),
        Value::Null
    );
    window(from, "extensions")
}

fn extensions_count(w: &Window) -> usize {
    let all = w.app_handle().webview_windows();
    all.keys().filter(|l| l.starts_with("extensions")).count()
}

/// Names of the workspaces whose `workspace://changed` reached the window so far.
fn workspace_names(events: &std::sync::Arc<std::sync::Mutex<Vec<Value>>>) -> Vec<String> {
    let events = events.lock().unwrap();
    let names = events
        .iter()
        .map(|e| e["tree"]["name"].as_str().unwrap_or_default());
    names.map(str::to_owned).collect()
}

/// Has the engine of main window `main` publish a `workspace://changed` to every window
/// bound to it.
fn touch(main: &Window) {
    ok(main, "env_select", json!({ "id": null }));
}

fn is_live(w: &Window, root: &Path) -> bool {
    w.state::<AppState>().registry.is_live(root)
}

#[test]
fn ac18_a_the_fourteen_commands_are_registered_with_thin_bodies() {
    let source = commands_in_source();
    let build = read("build.rs");
    let contract = read("tests/contract.rs");
    for cmd in commands() {
        // AC-18.a / AR-61: "mỗi thân ≤ 20 dòng", counted from the `fn` line.
        let (_, lines) = source
            .iter()
            .find(|(name, _)| name == cmd)
            .unwrap_or_else(|| panic!("no #[tauri::command] {cmd} under src/commands/"));
        assert!(*lines <= 20, "{cmd} spans {lines} lines");
        // AC-18.a: "`build.rs` `COMMANDS`, … `tests/contract.rs` có đúng 14 lệnh".
        let quoted = format!("\"{cmd}\"");
        assert!(build.contains(&quoted), "build.rs COMMANDS lacks {cmd}");
        assert!(contract.contains(&quoted), "tests/contract.rs lacks {cmd}");
    }
    // `commands/{themes,templates}.rs` new; `window_open_extensions` in `window.rs`.
    let themes = read("src/commands/themes.rs");
    for cmd in THEME_COMMANDS {
        assert!(
            themes.contains(&format!("fn {cmd}")),
            "themes.rs lacks {cmd}"
        );
    }
    let templates = read("src/commands/templates.rs");
    for cmd in TEMPLATE_COMMANDS {
        assert!(
            templates.contains(&format!("fn {cmd}")),
            "templates.rs lacks {cmd}"
        );
    }
    assert!(read("src/commands/window.rs").contains("fn window_open_extensions"));
}

#[test]
fn ac18_a_committed_bindings_have_every_model_type_and_the_fourteen_commands() {
    let ts = read("../ui/src/lib/bindings.ts");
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
fn ac18_a_committed_bindings_equal_the_generated_ones_with_the_fourteen_commands() {
    // AC-18.a: "`cargo test -p sendrook-app --test it bindings::` xanh (bindings khớp)".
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
fn ac18_a_ac18_b_an_extensions_window_reaches_exactly_its_listed_commands() {
    // AC-18.a: "`invoke_handler` … có đúng 14 lệnh"; AC-18.b: `extensions.json`.
    let h = harness();
    let w = unbound(&h.main, "extensions");
    let allowed = set(&EXTENSIONS_PERMISSIONS);
    for (cmd, args) in calls() {
        if allowed.contains(&allow(cmd)) {
            assert_allowed(&w, cmd, args);
        } else {
            assert_denied(&w, cmd, args);
        }
    }
    assert_denied(&w, "workspace_tree", json!({}));
    assert_denied(&w, "env_list", json!({}));
}

#[test]
fn ac18_a_ac18_b_a_main_window_reaches_exactly_the_main_set() {
    // AC-18.b: "`default.json` thêm đúng tập main"; no `theme_*`, rename or delete.
    let h = harness();
    let w = unbound(&h.main, &format!("workspace-{}", Id::new()));
    let allowed = set(&MAIN_PERMISSIONS);
    for (cmd, args) in calls() {
        if allowed.contains(&allow(cmd)) {
            assert_allowed(&w, cmd, args);
        } else {
            assert_denied(&w, cmd, args);
        }
    }
}

#[test]
fn ac18_b_the_settings_window_reaches_theme_list_and_open_extensions_only() {
    let h = harness();
    let w = unbound(&h.main, "settings");
    let allowed = set(&SETTINGS_PERMISSIONS);
    for (cmd, args) in calls() {
        if allowed.contains(&allow(cmd)) {
            assert_allowed(&w, cmd, args);
        } else {
            assert_denied(&w, cmd, args);
        }
    }
}

#[test]
fn ac18_b_git_and_runner_windows_get_none_of_the_fourteen_commands() {
    // AC-18.b: "window khác (`git-*`, `runner-*`) không có quyền `theme_*`/`template_*`".
    let h = harness();
    for prefix in ["git", "runner"] {
        let w = unbound(&h.main, &format!("{prefix}-{}", Id::new()));
        for (cmd, args) in calls() {
            assert_denied(&w, cmd, args);
        }
    }
}

#[test]
fn ac18_b_default_and_settings_capabilities_gain_exactly_the_listed_permissions() {
    let (_, default) = capability("default.json");
    assert_eq!(new_permissions(&default), set(&MAIN_PERMISSIONS));
    // + the 9 `allow-ai-*` (with `allow-ai-continue`, `allow-ai-conversation-end`), the 5
    // `allow-mcp-server-*` and the 3 `allow-update-*` added later.
    assert_eq!(
        default.len(),
        178 + MAIN_PERMISSIONS.len() + 9 + 5 + 3,
        "default.json"
    );
    let (cap, settings) = capability("settings.json");
    assert_eq!(cap["windows"], json!(["settings"]));
    assert_eq!(new_permissions(&settings), set(&SETTINGS_PERMISSIONS));
    assert_eq!(
        settings.len(),
        // + the 3 `allow-ai-*` and the 3 `allow-mcp-server-*` of the Assistant settings
        // added later.
        15 + SETTINGS_PERMISSIONS.len() + 3 + 3,
        "settings.json"
    );
}

#[test]
fn ac18_b_extensions_capability_is_exactly_the_listed_set_for_the_extensions_window() {
    let (cap, perms) = capability("extensions.json");
    assert_eq!(cap["windows"], json!(["extensions"]));
    assert_eq!(perms, set(&EXTENSIONS_PERMISSIONS));
}

#[test]
fn ac18_b_no_other_capability_grants_any_of_the_fourteen_commands() {
    let files = std::fs::read_dir(crate_dir().join("capabilities")).unwrap();
    for entry in files {
        let file = entry.unwrap().file_name().to_string_lossy().into_owned();
        if ["default.json", "settings.json", "extensions.json"].contains(&file.as_str()) {
            continue;
        }
        let (_, perms) = capability(&file);
        assert!(
            new_permissions(&perms).is_empty(),
            "{file} grants {:?}",
            new_permissions(&perms)
        );
    }
}

#[test]
fn ac19_a_extensions_window_spec_is_view_extensions_with_the_item() {
    let spec = WindowSpec::extensions(Some("templates"));
    assert_eq!(spec.label, "extensions");
    assert_eq!(spec.url, "index.html?view=extensions&item=templates");
    assert_eq!(spec.kind, WindowKind::Extensions);
    assert_eq!(spec.size, (1100.0, 720.0));
    assert_eq!(spec.min_size, (820.0, 520.0));
    assert_eq!(
        spec.traffic_light,
        WindowSpec::workspaces(None).traffic_light
    );
    let bare = WindowSpec::extensions(None);
    assert_eq!(bare.url, "index.html?view=extensions");
}

#[test]
fn ac19_a_ac19_b_one_extensions_window_follows_the_main_window_that_opens_it() {
    let h = harness();
    let parent = tempfile::tempdir().unwrap();
    let shop = workspace(&h.main, parent.path(), "Shop");
    let _repo = workspace(&h.main, parent.path(), "Repo");
    let w2 = open_main(&h.main, &shop);

    // AC-19.a: from main(W) → one `extensions` window on `view=extensions&item=templates`,
    // bound to W.
    let ext = open_extensions(&h.main, Some("templates"));
    let url = ext.url().unwrap();
    assert!(url.path().ends_with("index.html"), "{url}");
    assert_eq!(url.query(), Some("view=extensions&item=templates"), "{url}");
    assert_eq!(extensions_count(&h.main), 1);
    let changed = record(&ext, "workspace://changed");
    touch(&h.main);
    wait_until(|| workspace_names(&changed).contains(&"Repo".to_owned()));

    // AC-19.b: again from main(W2) on a theme → still one window, now bound to W2, told
    // which item and workspace to show.
    let select = record(&ext, "extensions://select");
    let again = open_extensions(&w2, Some("theme:builtin:nord"));
    assert_eq!(again.label(), "extensions");
    assert_eq!(extensions_count(&h.main), 1);
    let want = json!({ "item": "theme:builtin:nord", "workspace": "Shop" });
    wait_until(|| select.lock().unwrap().contains(&want));
    changed.lock().unwrap().clear();
    touch(&h.main);
    touch(&w2);
    wait_until(|| workspace_names(&changed).contains(&"Shop".to_owned()));
    thread::sleep(Duration::from_millis(500));
    assert!(
        !workspace_names(&changed).contains(&"Repo".to_owned()),
        "the Extensions window still follows W"
    );
}

#[test]
fn ac19_c_from_settings_without_a_main_window_the_extensions_window_is_idle() {
    let h = harness();
    ok(&h.main, "window_close", json!({}));
    let settings = unbound(&h.main, "settings");
    let ext = open_extensions(&settings, Some("themes"));
    let select = record(&ext, "extensions://select");
    open_extensions(&settings, Some("templates"));
    let want = json!({ "item": "templates", "workspace": null });
    wait_until(|| select.lock().unwrap().contains(&want));
}

#[test]
fn ac19_c_from_settings_with_a_main_window_the_extensions_window_takes_its_engine() {
    let h = harness();
    let parent = tempfile::tempdir().unwrap();
    let _repo = workspace(&h.main, parent.path(), "Repo");
    let settings = unbound(&h.main, "settings");
    let ext = open_extensions(&settings, None);
    let changed = record(&ext, "workspace://changed");
    touch(&h.main);
    wait_until(|| workspace_names(&changed).contains(&"Repo".to_owned()));
    let select = record(&ext, "extensions://select");
    open_extensions(&settings, Some("themes"));
    let want = json!({ "item": "themes", "workspace": "Repo" });
    wait_until(|| select.lock().unwrap().contains(&want));
}

#[test]
fn ac19_d_closing_the_last_main_window_of_its_engine_leaves_the_extensions_window_idle() {
    let h = harness();
    let parent = tempfile::tempdir().unwrap();
    let repo = workspace(&h.main, parent.path(), "Repo");
    let ext = open_extensions(&h.main, Some("templates"));
    assert!(is_live(&h.main, &repo), "W is open");
    let select = record(&ext, "extensions://select");
    ok(&h.main, "window_close", json!({}));
    let want = json!({ "item": null, "workspace": null });
    wait_until(|| select.lock().unwrap().contains(&want));
    // Nothing holds W any more: it ends as it would without the Extensions window.
    wait_until(|| !is_live(&ext, &repo));
}

#[test]
fn ac19_e_window_menu_has_extensions_open_right_after_git_open() {
    // AC-19.e: "Window menu có mục id `extensions-open` ngay sau `git-open`, nhãn từ
    // `menu-window-extensions`".
    let bar: String = read("src/menu.rs")
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    assert!(
        bar.contains(
            "Command(\"git-open\",\"menu-window-git\"),Command(\"extensions-open\",\"menu-window-extensions\")"
        ),
        "the Window menu lacks extensions-open right after git-open"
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
            (k.trim() == "menu-window-extensions").then(|| v.trim().to_owned())
        });
        let value = value.unwrap_or_else(|| panic!("{lang}/menu.ftl lacks menu-window-extensions"));
        assert!(!value.is_empty(), "{lang}");
    }
}
