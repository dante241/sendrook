//! The plugin commands through IPC on `MockRuntime` with the real engine: registration
//! (`collect_commands!`, `build.rs`, `tests/contract.rs`, the committed `bindings.ts`),
//! capabilities (Extensions, main, none elsewhere; `git-*`/`runner-*` refused), a coded
//! IPC error, `plugins://changed` after every state change, `themes://changed` and
//! `settings://changed` for a plugin theme, and thin command bodies. Plugin modules are
//! the engine fixtures written to a temp folder.
//!
//! | Clause | Test |
//! |---|---|
//! | AC-30.a | `ac30_a_commands_registered_and_bound` |
//! | AC-30.b | `ac30_b_capabilities_hold_exactly_the_plugin_permissions` |
//! | AC-30.c | `ac30_c_unknown_plugin_is_a_coded_ipc_error` |
//! | AC-30.d | `ac30_d_state_changes_emit_the_catalog_to_main_and_extensions` |
//! | AC-30.e | `ac30_e_plugin_theme_changes_reach_every_window` |
//! | AC-30.f | `ac30_f_plugin_commands_are_thin` |

use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;

use sendrook_engine::fixture::plugin_wasm;
use serde_json::{Value, json};
use tauri::Manager;

use crate::support::{
    AppFx, Sink, Window, app, commands_in_source, crate_dir, err, eventually, invoke, ok,
    on_window, permissions, read,
};

/// › IPC: the 7 commands and the start of their TS call.
const COMMANDS: [(&str, &str); 7] = [
    ("plugin_list", "pluginList: ("),
    ("plugin_preview", "pluginPreview: (path: string"),
    (
        "plugin_install",
        "pluginInstall: (path: string, replace: boolean",
    ),
    (
        "plugin_approve",
        "pluginApprove: (id: string, grants: PluginGrants",
    ),
    (
        "plugin_set_enabled",
        "pluginSetEnabled: (id: string, enabled: boolean",
    ),
    (
        "plugin_set_grants",
        "pluginSetGrants: (id: string, grants: PluginGrants",
    ),
    ("plugin_remove", "pluginRemove: (id: string"),
];

/// › IPC: the permissions of `capabilities/extensions.json` (22 of M11A + 7).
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

const EXTENSIONS: &str = "extensions";
const AURORA: &str = "plugin:aurora-themes:aurora";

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

fn plugin_permissions(all: BTreeSet<String>) -> BTreeSet<String> {
    all.into_iter()
        .filter(|p| p.starts_with("allow-plugin-"))
        .collect()
}

/// The app with the Extensions window open and a temp folder of plugin modules.
struct Fx {
    h: AppFx,
    ext: Window,
    dir: tempfile::TempDir,
}

fn fx() -> Fx {
    let h = app();
    ok(&h.main, "window_open_extensions", json!({ "item": null }));
    let handle = h.app.handle().clone();
    let ext = eventually("window extensions", || {
        handle.get_webview_window(EXTENSIONS)
    });
    Fx {
        h,
        ext,
        dir: tempfile::tempdir().unwrap(),
    }
}

impl Fx {
    /// Writes fixture `name` (with `vars`) as `<tmp>/<name>.wasm`; its path.
    fn wasm(&self, name: &str, vars: &[(&str, &str)]) -> PathBuf {
        let path = self.dir.path().join(format!("{name}.wasm"));
        fs::write(&path, plugin_wasm(name, vars)).unwrap();
        path
    }

    /// `cmd` with `args` from the Extensions window.
    fn call(&self, cmd: &str, args: Value) -> Value {
        ok(&self.ext, cmd, args)
    }
}

/// The installed row of plugin `id` in a `PluginCatalog` value.
fn plugin(catalog: &Value, id: &str) -> Option<Value> {
    catalog["plugins"]
        .as_array()
        .and_then(|p| p.iter().find(|p| p["installed"]["id"] == id).cloned())
        .map(|p| p["installed"].clone())
}

/// Waits for an event of `sink` after the first `seen` matching `pred`.
fn next(sink: &Sink, seen: usize, what: &str, pred: impl Fn(&Value) -> bool) -> Value {
    eventually(&format!("{what} in {:?}", sink.all()), || {
        sink.all().into_iter().skip(seen).find(|v| pred(v))
    })
}

fn all_grants() -> Value {
    json!({ "network": true, "variables": true, "secrets": true })
}

#[test]
fn ac30_a_commands_registered_and_bound() {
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
    for name in [
        "PluginCatalog",
        "PluginInfo",
        "PluginPreview",
        "PluginGrants",
        "PluginRemoved",
    ] {
        assert!(
            bindings.contains(&format!("export type {name} =")),
            "bindings.ts lacks {name}"
        );
    }
}

#[test]
fn ac30_b_capabilities_hold_exactly_the_plugin_permissions() {
    let ext = capability("extensions.json");
    assert_eq!(ext["windows"], json!([EXTENSIONS]), "{ext}");
    let want: BTreeSet<String> = EXTENSIONS_WINDOW.iter().map(|s| (*s).to_owned()).collect();
    assert_eq!(strings(&ext["permissions"]), want);
    assert_eq!(
        plugin_permissions(permissions()),
        BTreeSet::from(["allow-plugin-list".to_owned()]),
        "default.json"
    );
    for entry in fs::read_dir(crate_dir().join("capabilities")).unwrap() {
        let name = entry.unwrap().file_name().to_string_lossy().into_owned();
        if ["default.json", "extensions.json"].contains(&name.as_str()) {
            continue;
        }
        let others = plugin_permissions(strings(&capability(&name)["permissions"]));
        assert!(others.is_empty(), "{name} has {others:?}");
    }

    let fx = fx();
    let path = fx.wasm("auth_const", &[]);
    for label in [
        "git-01ARZ3NDEKTSV4RRFFQ69G5FAV",
        "runner-01ARZ3NDEKTSV4RRFFQ69G5FAV",
    ] {
        let w = tauri::WebviewWindowBuilder::new(&fx.h.app, label, Default::default())
            .build()
            .unwrap();
        let r = invoke(
            &w,
            "plugin_install",
            json!({ "path": path, "replace": false }),
        );
        let refused = r
            .as_ref()
            .err()
            .and_then(Value::as_str)
            .is_some_and(|s| s.contains("not allowed"));
        assert!(refused, "{label}: {r:?}");
    }
}

#[test]
fn ac30_c_unknown_plugin_is_a_coded_ipc_error() {
    let fx = fx();
    let e = err(
        &fx.ext,
        "plugin_approve",
        json!({ "id": "zz", "grants": all_grants() }),
    );
    assert_eq!(e["code"], "plugin.not_installed", "{e}");
    assert!(e["message"].as_str().is_some_and(|m| !m.is_empty()), "{e}");
    assert_eq!(e["detail"]["plugin"], "zz", "{e}");
}

#[test]
fn ac30_d_state_changes_emit_the_catalog_to_main_and_extensions() {
    let fx = fx();
    let sinks = [
        ("main", on_window(&fx.h.main, "plugins://changed")),
        ("extensions", on_window(&fx.ext, "plugins://changed")),
    ];
    let path = fx.wasm("auth_http", &[("__URL__", "http://127.0.0.1:9/echo")]);
    let id = "auth-http";
    type Step = (&'static str, Value, fn(&Value) -> bool);
    let steps: [Step; 6] = [
        (
            "plugin_install",
            json!({ "path": path, "replace": false }),
            |c| plugin(c, "auth-http").is_some_and(|p| p["status"] == "new"),
        ),
        (
            "plugin_approve",
            json!({ "id": id, "grants": all_grants() }),
            |c| plugin(c, "auth-http").is_some_and(|p| p["status"] == "enabled"),
        ),
        (
            "plugin_set_enabled",
            json!({ "id": id, "enabled": false }),
            |c| plugin(c, "auth-http").is_some_and(|p| p["status"] == "disabled"),
        ),
        (
            "plugin_set_enabled",
            json!({ "id": id, "enabled": true }),
            |c| plugin(c, "auth-http").is_some_and(|p| p["status"] == "enabled"),
        ),
        (
            "plugin_set_grants",
            json!({ "id": id, "grants": { "network": false, "variables": true, "secrets": false } }),
            |c| plugin(c, "auth-http").is_some_and(|p| p["grants"]["network"] == false),
        ),
        ("plugin_remove", json!({ "id": id }), |c| {
            c["plugins"].is_array() && plugin(c, "auth-http").is_none()
        }),
    ];
    for (cmd, args, pred) in steps {
        let seen: Vec<usize> = sinks.iter().map(|(_, s)| s.all().len()).collect();
        fx.call(cmd, args);
        for ((at, sink), seen) in sinks.iter().zip(seen) {
            next(sink, seen, &format!("{cmd} at {at}"), pred);
        }
    }
}

fn lists(catalog: &Value, id: &str) -> bool {
    catalog["themes"]
        .as_array()
        .is_some_and(|t| t.iter().any(|t| t["id"] == id))
}

#[test]
fn ac30_e_plugin_theme_changes_reach_every_window() {
    let fx = fx();
    let windows = [("main", &fx.h.main), ("extensions", &fx.ext)];
    let themes: Vec<(&str, Sink)> = (windows.iter())
        .map(|(n, w)| (*n, on_window(w, "themes://changed")))
        .collect();
    let settings = on_window(&fx.h.main, "settings://changed");
    let path = fx.wasm("theme_only", &[]);
    fx.call("plugin_install", json!({ "path": path, "replace": false }));

    let step = |cmd: &str, args: Value, listed: bool| {
        let seen: Vec<usize> = themes.iter().map(|(_, s)| s.all().len()).collect();
        fx.call(cmd, args);
        for ((at, sink), seen) in themes.iter().zip(seen) {
            next(sink, seen, &format!("{cmd} at {at}"), |c| {
                lists(c, AURORA) == listed
            });
        }
    };
    let id = "aurora-themes";
    step(
        "plugin_approve",
        json!({ "id": id, "grants": all_grants() }),
        true,
    );
    step(
        "plugin_set_enabled",
        json!({ "id": id, "enabled": false }),
        false,
    );
    step(
        "plugin_set_enabled",
        json!({ "id": id, "enabled": true }),
        true,
    );

    let snapshot = ok(&fx.h.main, "settings_get", json!({}));
    let mut chosen = snapshot["settings"].clone();
    chosen["color_theme"] = json!(AURORA);
    ok(
        &fx.h.main,
        "settings_set",
        json!({ "settings": chosen, "expectedRevision": snapshot["revision"] }),
    );
    let seen_settings = settings.all().len();
    step("plugin_remove", json!({ "id": id }), false);
    next(&settings, seen_settings, "settings://changed", |s| {
        !s.to_string().contains(AURORA)
    });
}

#[test]
fn ac30_f_plugin_commands_are_thin() {
    let src = read("src/commands/plugins.rs");
    let found = commands_in_source();
    for (cmd, _) in COMMANDS {
        assert!(
            src.contains(&format!("fn {cmd}<")),
            "{cmd} not in commands/plugins.rs"
        );
        let (_, lines) = found
            .iter()
            .find(|(n, _)| n == cmd)
            .unwrap_or_else(|| panic!("no #[tauri::command] fn {cmd}"));
        assert!(*lines <= 20, "{cmd} spans {lines} lines");
    }
}
