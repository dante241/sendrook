//! The theme and template commands through IPC on `MockRuntime` with the real engine:
//! registration (`invoke_handler`, `build.rs`, `tests/contract.rs`, the committed
//! `bindings.ts`), thin bodies, the main/Settings/Extensions capabilities, a coded IPC
//! error, `AppInfo.color_theme`, `themes://changed` to every window, `templates://changed`
//! to the windows of the engine only, the native theme reapplied after an install, and
//! native theme calls going through the effective mode.
//!
//! | Clause | Tests |
//! |---|---|
//! | AC-09.c | `ac09_c_native_theme_calls_pass_the_effective_mode` |
//! | AC-18.a–h | `ac18_*` |

use std::collections::BTreeSet;
use std::fs;
use std::thread;

use serde_json::{Value, json};

use super::support::*;
use crate::support::{commands_in_source, crate_dir, permissions, read};

/// › IPC: the 14 commands and the start of their TS call.
const COMMANDS: [(&str, &str); 14] = [
    ("theme_list", "themeList: ("),
    ("theme_preview", "themePreview: (path: string"),
    (
        "theme_install",
        "themeInstall: (path: string, replace: boolean",
    ),
    ("theme_remove", "themeRemove: (id: string"),
    ("theme_export", "themeExport: (id: string, path: string"),
    ("template_list", "templateList: ("),
    ("template_read", "templateRead: (path: string"),
    (
        "template_save_request",
        "templateSaveRequest: (requestId: Id, name: string, replace: boolean",
    ),
    (
        "template_save_snippet",
        "templateSaveSnippet: (name: string, snippet: SnippetDef_Deserialize, replace: boolean",
    ),
    (
        "template_rename",
        "templateRename: (path: string, name: string",
    ),
    ("template_delete", "templateDelete: (path: string"),
    (
        "template_instantiate",
        "templateInstantiate: (path: string, parent: ParentRef, name: string | null, index: number | null",
    ),
    (
        "template_insert_snippet",
        "templateInsertSnippet: (requestId: Id, path: string",
    ),
    (
        "window_open_extensions",
        "windowOpenExtensions: (item: string | null",
    ),
];

/// › Model types (and `ExtensionsSelect`) carried by the bindings.
const TYPES: [&str; 18] = [
    "ThemeSource",
    "ThemeDef",
    "ThemeVariant",
    "ThemeFonts",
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
];

/// › IPC: the new permissions of the main windows.
const MAIN_NEW: [&str; 7] = [
    "allow-window-open-extensions",
    "allow-template-list",
    "allow-template-read",
    "allow-template-save-request",
    "allow-template-save-snippet",
    "allow-template-instantiate",
    "allow-template-insert-snippet",
];

/// › IPC: the permissions of `capabilities/extensions.json`.
const EXTENSIONS_WINDOW: [&str; 29] = [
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

/// Whether permission `p` belongs to this phase's commands.
fn new_permission(p: &str) -> bool {
    p.starts_with("allow-theme-")
        || p.starts_with("allow-template-")
        || p == "allow-window-open-extensions"
}

fn capability(file: &str) -> Value {
    serde_json::from_str(&read(&format!("capabilities/{file}"))).unwrap()
}

fn strings(v: &Value) -> BTreeSet<String> {
    v.as_array()
        .unwrap_or_else(|| panic!("not an array: {v}"))
        .iter()
        .map(|p| match p {
            Value::String(s) => s.clone(),
            other => other["identifier"].as_str().unwrap_or_default().to_owned(),
        })
        .collect()
}

fn set(items: &[&str]) -> BTreeSet<String> {
    items.iter().map(|s| (*s).to_owned()).collect()
}

#[test]
fn ac18_a_commands_registered_and_bound() {
    let lib = read("src/lib.rs");
    let collected = lib
        .split("collect_commands!")
        .nth(1)
        .expect("no collect_commands!");
    let collected = &collected[..collected.find(']').unwrap_or(collected.len())];
    let build = read("build.rs");
    let contract = read("tests/contract.rs");
    let bindings = read("../ui/src/lib/bindings.ts");
    for (cmd, ts) in COMMANDS {
        assert!(
            collected.contains(&format!("::{cmd}")),
            "collect_commands! lacks {cmd}"
        );
        assert!(
            build.contains(&format!("\"{cmd}\"")),
            "build.rs COMMANDS lacks {cmd}"
        );
        assert!(
            contract.contains(&format!("\"{cmd}\"")),
            "tests/contract.rs lacks {cmd}"
        );
        assert!(bindings.contains(ts), "bindings.ts lacks {ts}");
    }
    for name in TYPES {
        assert!(
            bindings.contains(&format!("export type {name} =")),
            "bindings.ts lacks {name}"
        );
    }
}

#[test]
fn ac18_b_capabilities_hold_exactly_the_new_permissions() {
    let main: BTreeSet<String> = permissions()
        .into_iter()
        .filter(|p| new_permission(p))
        .collect();
    assert_eq!(main, set(&MAIN_NEW), "default.json");

    let settings: BTreeSet<String> = strings(&capability("settings.json")["permissions"])
        .into_iter()
        .filter(|p| new_permission(p))
        .collect();
    assert_eq!(
        settings,
        set(&["allow-theme-list", "allow-window-open-extensions"]),
        "settings.json"
    );

    let ext = capability("extensions.json");
    assert_eq!(ext["windows"], json!([EXTENSIONS]), "{ext}");
    assert_eq!(strings(&ext["permissions"]), set(&EXTENSIONS_WINDOW));

    for entry in fs::read_dir(crate_dir().join("capabilities")).unwrap() {
        let name = entry.unwrap().file_name().to_string_lossy().into_owned();
        if ["default.json", "settings.json", "extensions.json"].contains(&name.as_str()) {
            continue;
        }
        let others: Vec<String> = strings(&capability(&name)["permissions"])
            .into_iter()
            .filter(|p| p.starts_with("allow-theme-") || p.starts_with("allow-template-"))
            .collect();
        assert!(others.is_empty(), "{name} has {others:?}");
    }
}

#[test]
fn ac18_c_builtin_remove_is_a_coded_ipc_error() {
    let fx = fx();
    let ext = fx.open_extensions(fx.main(), None);
    let e = err(&ext, "theme_remove", json!({ "id": "builtin:nord" }));
    assert_eq!(e["code"], "color_theme.builtin_readonly", "{e}");
    assert!(e["message"].as_str().is_some_and(|m| !m.is_empty()), "{e}");
    assert_eq!(e["detail"]["id"], "builtin:nord", "{e}");
}

#[test]
fn ac18_d_app_info_carries_the_active_theme() {
    let fx = fx();
    let info = ok(fx.main(), "app_info", json!({}));
    assert_eq!(
        info["color_theme"]["info"]["id"], "builtin:sendrook-default",
        "{info}"
    );
    fx.choose(Some("builtin:nord"));
    let info = ok(fx.main(), "app_info", json!({}));
    assert_eq!(info["color_theme"]["info"]["id"], "builtin:nord", "{info}");
}

#[test]
fn ac18_e_theme_changes_reach_every_window() {
    let fx = fx2();
    let ext = fx.open_extensions(fx.main(), Some("themes"));
    let sinks: Vec<(&str, Sink)> = [
        ("main", fx.main()),
        ("main2", fx.main2()),
        ("extensions", &ext),
    ]
    .into_iter()
    .map(|(n, w)| (n, on_window(w, "themes://changed")))
    .collect();

    let f1 = fx.input("frost.sendrook-theme.json", F1);
    ok(
        &ext,
        "theme_install",
        json!({ "path": f1, "replace": false }),
    );
    for (n, s) in &sinks {
        s.wait(&format!("install at {n}"), |c| lists_theme(c, "file:frost"));
    }
    fx.choose(Some("file:frost"));
    for (n, s) in &sinks {
        s.wait(&format!("choose at {n}"), |c| active_id(c) == "file:frost");
    }
    ok(&ext, "theme_remove", json!({ "id": "file:frost" }));
    for (n, s) in &sinks {
        s.wait(&format!("remove at {n}"), |c| {
            !lists_theme(c, "file:frost") && active_id(c) == "builtin:sendrook-default"
        });
    }

    let seen: Vec<usize> = sinks.iter().map(|(_, s)| s.all().len()).collect();
    fx.set_settings(|_| {});
    thread::sleep(QUIET);
    let after: Vec<usize> = sinks.iter().map(|(_, s)| s.all().len()).collect();
    assert_eq!(
        after, seen,
        "themes://changed without a colour theme change"
    );
}

#[test]
fn ac18_f_templates_changed_reaches_the_engines_windows_only() {
    let fx = fx2();
    let ext = fx.open_extensions(fx.main(), Some("templates"));
    let at_main = on_window(fx.main(), "templates://changed");
    let at_ext = on_window(&ext, "templates://changed");
    let at_main2 = on_window(fx.main2(), "templates://changed");
    let path = "templates/auth-headers.snippet.yaml";
    let saved = ok(
        fx.main(),
        "template_save_snippet",
        json!({
            "name": "Auth headers",
            "snippet": { "name": "Auth headers", "headers": [{ "key": "X-Trace", "value": "{{trace}}" }] },
            "replace": false,
        }),
    );
    assert_eq!(saved["info"]["path"], path, "{saved}");
    at_main.wait("templates://changed at main", |v| names_path(v, path));
    at_ext.wait("templates://changed at extensions", |v| names_path(v, path));
    thread::sleep(QUIET);
    assert!(
        at_main2.all().is_empty(),
        "W2's window got W's templates: {:?}",
        at_main2.all()
    );
}

#[test]
fn ac18_g_theme_and_template_commands_are_thin() {
    let found = commands_in_source();
    for (cmd, _) in COMMANDS {
        let (_, lines) = found
            .iter()
            .find(|(n, _)| n == cmd)
            .unwrap_or_else(|| panic!("no #[tauri::command] fn {cmd}"));
        assert!(*lines <= 20, "{cmd} spans {lines} lines");
    }
}

/// The body of `pub async fn <name>` in `src`, up to the next `#[tauri::command]`.
fn command_body<'a>(src: &'a str, name: &str) -> &'a str {
    let start = src
        .find(&format!("fn {name}"))
        .unwrap_or_else(|| panic!("no fn {name}"));
    let rest = &src[start..];
    let end = rest.find("#[tauri::command").unwrap_or(rest.len());
    &rest[..end]
}

#[test]
fn ac18_h_installing_reapplies_the_native_theme() {
    let fx = fx();
    fx.set_settings(|s| s["theme"] = json!("Light"));
    let f1 = fx.input("frost.sendrook-theme.json", F1);
    let settings = fx.open_settings();
    let ext = fx.open_extensions(&settings, Some("themes"));
    ok(
        &ext,
        "theme_install",
        json!({ "path": f1, "replace": false }),
    );
    fx.choose(Some("file:frost"));
    let info = ok(fx.main(), "app_info", json!({}));
    assert_eq!(info["color_theme"]["forced"], Value::Null, "{info}");

    let dark = fx.input("frost-dark.sendrook-theme.json", FROST_DARK);
    let installed = ok(
        &ext,
        "theme_install",
        json!({ "path": dark, "replace": true }),
    );
    assert_eq!(installed["id"], "file:frost", "{installed}");
    let info = ok(fx.main(), "app_info", json!({}));
    assert_eq!(info["color_theme"]["info"]["id"], "file:frost", "{info}");
    assert_eq!(info["color_theme"]["forced"], "Dark", "{info}");
    // MockRuntime reports `Theme::Light` for every window whatever was set, so the
    // native side is checked on the commands: both reapply the shell after writing,
    // through `themes_changed`.
    let src = read("src/commands/themes.rs");
    assert!(
        command_body(&src, "themes_changed").contains("apply_shell"),
        "themes_changed does not reapply the native theme"
    );
    for name in ["theme_install", "theme_remove"] {
        assert!(
            command_body(&src, name).contains("themes_changed("),
            "{name} does not reapply the native theme"
        );
    }
}

#[test]
fn ac09_c_native_theme_calls_pass_the_effective_mode() {
    let mut offenders = Vec::new();
    let mut stack = vec![crate_dir().join("src")];
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
                continue;
            }
            if path.extension().is_none_or(|e| e != "rs")
                || path.file_name().is_some_and(|n| n == "appearance.rs")
            {
                continue;
            }
            let src = fs::read_to_string(&path).unwrap();
            for (i, line) in src.lines().enumerate() {
                if line.contains("native_theme(") && !line.contains("effective_mode()") {
                    offenders.push(format!("{}:{}: {}", path.display(), i + 1, line.trim()));
                }
            }
        }
    }
    assert!(offenders.is_empty(), "{offenders:#?}");
}
