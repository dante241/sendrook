//! The plugin commands over IPC on `MockRuntime` with the real engine (its settings and
//! plugin store in the harness's temp data folder): the 7 commands of the contract
//! (registration in `collect_commands!`, `build.rs` and `tests/contract.rs`, thin bodies
//! in `commands/plugins.rs`, the committed `bindings.ts` regenerated from the code), the
//! capabilities that reach them, a coded IPC error, `plugins://changed` after every
//! state change, and `themes://changed` / `settings://changed` when a plugin theme comes
//! or goes.
//!
//! | Clause | Tests |
//! |---|---|
//! | AC-30.a | `ac30_a_*` |
//! | AC-30.b | `ac30_b_*` |
//! | AC-30.c | `ac30_c_*` |
//! | AC-30.d | `ac30_d_*` |
//! | AC-30.e | `ac30_e_*` |
//! | AC-30.f | `ac30_f_*` |

use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use sendrook_model::Id;
use sendrook_test_support::plugin_wasm;
use serde_json::{Value, json};
use tauri::Manager;

use crate::mock_ipc::{assert_ipc_error, tauri_error};
use crate::support::*;

/// › IPC: the 7 commands, the start of their TS call, the type they return and the
/// arguments they send.
#[rustfmt::skip]
const COMMANDS: [(&str, &str, &str, &str); 7] = [
    ("plugin_list", "pluginList: (", "PluginCatalog", "undefined"),
    ("plugin_preview", "pluginPreview: (path: string", "PluginPreview", "{ path }"),
    ("plugin_install", "pluginInstall: (path: string, replace: boolean", "PluginInfo", "{ path, replace }"),
    ("plugin_approve", "pluginApprove: (id: string, grants: PluginGrants", "PluginInfo", "{ id, grants }"),
    ("plugin_set_enabled", "pluginSetEnabled: (id: string, enabled: boolean", "PluginInfo", "{ id, enabled }"),
    ("plugin_set_grants", "pluginSetGrants: (id: string, grants: PluginGrants", "PluginInfo", "{ id, grants }"),
    ("plugin_remove", "pluginRemove: (id: string", "PluginRemoved", "{ id }"),
];

/// Events are waited for at most this long.
const WAIT: Duration = Duration::from_secs(5);

const AURORA: &str = "plugin:aurora-themes:aurora";

type Sink = Arc<Mutex<Vec<Value>>>;

fn names() -> BTreeSet<String> {
    COMMANDS.iter().map(|c| c.0.to_owned()).collect()
}

fn set(items: &[&str]) -> BTreeSet<String> {
    items.iter().map(|s| (*s).to_owned()).collect()
}

fn all_grants() -> Value {
    json!({ "network": true, "variables": true, "secrets": true })
}

fn no_grants() -> Value {
    json!({ "network": false, "variables": false, "secrets": false })
}

/// The quoted `plugin_*` command names in `src`.
fn quoted_plugin_commands(src: &str) -> BTreeSet<String> {
    src.split('"')
        .skip(1)
        .step_by(2)
        .filter(|s| {
            s.starts_with("plugin_") && s.chars().all(|c| c.is_ascii_lowercase() || c == '_')
        })
        .map(str::to_owned)
        .collect()
}

/// Permissions of `capabilities/<file>` and the whole capability.
fn capability(file: &str) -> (Value, BTreeSet<String>) {
    let cap: Value = serde_json::from_str(&read(&format!("capabilities/{file}"))).unwrap();
    let perms = cap["permissions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| match p {
            Value::String(s) => s.clone(),
            other => other["identifier"].as_str().unwrap_or_default().to_owned(),
        })
        .collect();
    (cap, perms)
}

fn plugin_permissions(perms: &BTreeSet<String>) -> BTreeSet<String> {
    let p = perms.iter().filter(|p| p.starts_with("allow-plugin-"));
    p.cloned().collect()
}

/// A window `label` of the app that no engine is bound to.
fn unbound(from: &Window, label: &str) -> Window {
    tauri::WebviewWindowBuilder::new(from.app_handle(), label, Default::default())
        .build()
        .unwrap()
}

/// Valid arguments of each command, so Tauri never refuses them as malformed.
fn call_args(cmd: &str) -> Value {
    let missing = std::env::temp_dir().join("sendrook-missing-plugin.wasm");
    match cmd {
        "plugin_list" => json!({}),
        "plugin_preview" => json!({ "path": missing }),
        "plugin_install" => json!({ "path": missing, "replace": false }),
        "plugin_approve" | "plugin_set_grants" => json!({ "id": "zz", "grants": no_grants() }),
        "plugin_set_enabled" => json!({ "id": "zz", "enabled": false }),
        "plugin_remove" => json!({ "id": "zz" }),
        other => panic!("unknown command {other}"),
    }
}

/// The app with an empty workspace bound to `main`, the Extensions window opened from
/// it, and a temp folder for plugin files.
struct Fx {
    h: Harness,
    ext: Window,
    base: PathBuf,
    _dir: tempfile::TempDir,
}

fn fx() -> Fx {
    let dir = tempfile::tempdir().unwrap();
    let base = dunce::canonicalize(dir.path()).unwrap();
    fs::create_dir_all(base.join("w")).unwrap();
    fs::create_dir_all(base.join("in")).unwrap();
    let h = harness();
    ok(
        &h.main,
        "workspace_create",
        json!({ "parent": base.join("w"), "name": "Shop", "template": "Empty", "git": false, "gitignore": false }),
    );
    ok(&h.main, "window_open_extensions", json!({ "item": null }));
    let app = h.main.app_handle().clone();
    wait_until(|| app.get_webview_window("extensions").is_some());
    let ext = app.get_webview_window("extensions").unwrap();
    Fx {
        h,
        ext,
        base,
        _dir: dir,
    }
}

impl Fx {
    fn main(&self) -> &Window {
        &self.h.main
    }

    /// Writes fixture `name` as `<tmp>/in/<name>.wasm`; its path.
    fn input(&self, name: &str) -> PathBuf {
        let path = self.base.join("in").join(format!("{name}.wasm"));
        fs::write(&path, plugin_wasm(name, &[])).unwrap();
        path
    }

    /// `settings_set` from `main` choosing colour theme `id`.
    fn choose(&self, id: &str) {
        let snapshot = ok(self.main(), "settings_get", json!({}));
        let mut settings = snapshot["settings"].clone();
        settings["color_theme"] = json!(id);
        ok(
            self.main(),
            "settings_set",
            json!({ "settings": settings, "expectedRevision": snapshot["revision"] }),
        );
    }
}

/// Waits until a payload in `sink` satisfies `pred`.
fn seen(sink: &Sink, what: &str, pred: impl Fn(&Value) -> bool) {
    let end = Instant::now() + WAIT;
    while Instant::now() < end {
        if sink.lock().unwrap().iter().any(&pred) {
            return;
        }
        thread::sleep(Duration::from_millis(20));
    }
    panic!(
        "{what}: not received in 5 s; got {:?}",
        sink.lock().unwrap()
    );
}

fn clear(sinks: &[(&str, Sink)]) {
    for (_, s) in sinks {
        s.lock().unwrap().clear();
    }
}

/// Whether `ThemeCatalog` value `catalog` lists theme `id`.
fn lists_theme(catalog: &Value, id: &str) -> bool {
    catalog["themes"]
        .as_array()
        .is_some_and(|t| t.iter().any(|t| t["id"] == id))
}

#[test]
fn ac30_a_the_seven_commands_are_registered_in_build_rs_the_handler_and_the_contract() {
    // AC-30.a: "`build.rs` `COMMANDS`, `invoke_handler`, `tests/contract.rs` có đúng 7
    // lệnh".
    assert_eq!(
        quoted_plugin_commands(&read("build.rs")),
        names(),
        "build.rs"
    );
    let lib = read("src/lib.rs");
    let collected = lib
        .split("collect_commands!")
        .nth(1)
        .expect("no collect_commands!");
    let collected = &collected[..collected.find(']').unwrap_or(collected.len())];
    let registered: BTreeSet<String> = collected
        .split("plugins::")
        .skip(1)
        .map(|s| {
            s.chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .collect()
        })
        .collect();
    assert_eq!(registered, names(), "collect_commands!");
    let contract = read("tests/contract.rs");
    for cmd in names() {
        assert!(
            contract.contains(&format!("\"{cmd}\"")),
            "tests/contract.rs lacks {cmd}"
        );
    }
    let in_source: BTreeSet<String> = commands_in_source()
        .into_iter()
        .map(|(name, _)| name)
        .filter(|name| name.starts_with("plugin_"))
        .collect();
    assert_eq!(in_source, names(), "#[tauri::command] plugin_* fns");
    let plugins = read("src/commands/plugins.rs");
    for cmd in names() {
        assert!(
            plugins.contains(&format!("fn {cmd}")),
            "commands/plugins.rs lacks {cmd}"
        );
    }
}

#[test]
fn ac30_a_committed_bindings_carry_the_seven_commands_with_camel_case_args() {
    let ts = read("../ui/src/lib/bindings.ts");
    for (cmd, sig, ret, args) in COMMANDS {
        let line = ts
            .lines()
            .find(|l| l.contains(&format!("(\"{cmd}\",")))
            .unwrap_or_else(|| panic!("bindings.ts lacks {cmd}"));
        assert!(line.contains(sig), "{cmd}: {line}");
        assert!(
            line.contains(&format!("__TAURI_INVOKE<{ret}")),
            "{cmd} returns {ret}: {line}"
        );
        assert!(
            line.contains(&format!("(\"{cmd}\", {args}, options)")),
            "{cmd} sends {args}: {line}"
        );
    }
}

#[test]
fn ac30_a_committed_bindings_equal_the_generated_ones() {
    // AC-30.a: "`cargo test -p sendrook-app --test it bindings::` xanh".
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("bindings.ts");
    sendrook_app::specta_builder::<tauri::Wry>()
        .export(specta_typescript::Typescript::default(), &path)
        .unwrap();
    let generated = fs::read_to_string(path).unwrap();
    for cmd in names() {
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
fn ac30_f_every_command_body_spans_at_most_twenty_lines() {
    // AC-30.f / AR-61: "mỗi hàm lệnh … ≤ 20 dòng", counted from the `fn` line.
    let found = commands_in_source();
    for cmd in names() {
        let (_, lines) = found
            .iter()
            .find(|(name, _)| *name == cmd)
            .unwrap_or_else(|| panic!("no #[tauri::command] {cmd} under src/commands/"));
        assert!(*lines <= 20, "{cmd} spans {lines} lines");
    }
}

#[test]
fn ac30_b_extensions_json_is_the_m11a_set_plus_the_seven_plugin_permissions() {
    let all: Vec<String> = names().into_iter().map(|c| allow(&c)).collect();
    let all: Vec<&str> = all.iter().map(String::as_str).collect();
    let (cap, perms) = capability("extensions.json");
    assert_eq!(cap["windows"], json!(["extensions"]), "{cap}");
    assert_eq!(plugin_permissions(&perms), set(&all), "extensions.json");
    assert_eq!(perms.len(), 22 + all.len(), "extensions.json: {perms:?}");
}

#[test]
fn ac30_b_default_json_gains_only_plugin_list_and_no_other_capability_any() {
    let (_, default) = capability("default.json");
    assert_eq!(
        plugin_permissions(&default),
        set(&["allow-plugin-list"]),
        "default.json"
    );
    for entry in fs::read_dir(crate_dir().join("capabilities")).unwrap() {
        let file = entry.unwrap().file_name().to_string_lossy().into_owned();
        if ["default.json", "extensions.json"].contains(&file.as_str()) {
            continue;
        }
        let (_, perms) = capability(&file);
        let granted = plugin_permissions(&perms);
        assert!(granted.is_empty(), "{file} grants {granted:?}");
    }
}

#[test]
fn ac30_b_the_extensions_window_reaches_all_seven_and_a_main_window_only_the_list() {
    let fx = fx();
    for cmd in names() {
        if let Err(e) = invoke(&fx.ext, &cmd, call_args(&cmd)) {
            assert!(tauri_error(&e).is_none(), "{cmd} from extensions: {e}");
            assert_ipc_error(&cmd, &e);
        }
    }
    let catalog = ok(fx.main(), "plugin_list", json!({}));
    assert!(catalog["plugins"].is_array(), "{catalog}");
    for cmd in names().into_iter().filter(|c| c != "plugin_list") {
        let e = err(fx.main(), &cmd, call_args(&cmd));
        assert!(tauri_error(&e).is_some(), "{cmd} is allowed from main: {e}");
    }
}

#[test]
fn ac30_b_git_and_runner_windows_are_refused_plugin_install() {
    let fx = fx();
    // Control: the same call reaches the command from the Extensions window.
    let e = err(&fx.ext, "plugin_install", call_args("plugin_install"));
    assert!(
        tauri_error(&e).is_none(),
        "plugin_install from extensions: {e}"
    );
    for prefix in ["git", "runner"] {
        let w = unbound(fx.main(), &format!("{prefix}-{}", Id::new()));
        let e = err(&w, "plugin_install", call_args("plugin_install"));
        assert!(
            tauri_error(&e).is_some(),
            "plugin_install is allowed from {}: {e}",
            w.label()
        );
    }
}

#[test]
fn ac30_c_approving_an_unknown_plugin_is_a_coded_ipc_error() {
    let fx = fx();
    let e = err(
        &fx.ext,
        "plugin_approve",
        json!({ "id": "zz", "grants": all_grants() }),
    );
    assert_ipc_error("plugin_approve", &e);
    assert_eq!(e["code"], "plugin.not_installed", "{e}");
    assert!(e["message"].as_str().is_some_and(|m| !m.is_empty()), "{e}");
    assert_eq!(e["detail"]["plugin"], "zz", "{e}");
}

#[test]
fn ac30_d_every_state_change_reaches_main_and_extensions_as_plugins_changed() {
    let fx = fx();
    let sinks = [
        ("main", record(fx.main(), "plugins://changed")),
        ("extensions", record(&fx.ext, "plugins://changed")),
    ];
    let path = fx.input("auth_vars");
    let steps = [
        ("plugin_install", json!({ "path": path, "replace": false })),
        (
            "plugin_approve",
            json!({ "id": "auth-vars", "grants": all_grants() }),
        ),
        (
            "plugin_set_enabled",
            json!({ "id": "auth-vars", "enabled": false }),
        ),
        (
            "plugin_set_grants",
            json!({ "id": "auth-vars", "grants": no_grants() }),
        ),
        ("plugin_remove", json!({ "id": "auth-vars" })),
    ];
    for (cmd, args) in steps {
        clear(&sinks);
        ok(&fx.ext, cmd, args);
        let catalog = ok(fx.main(), "plugin_list", json!({}));
        for (label, sink) in &sinks {
            seen(sink, &format!("{cmd}: plugins://changed at {label}"), |v| {
                *v == catalog
            });
        }
    }
}

#[test]
fn ac30_e_aurora_theme_changes_reach_every_window_as_themes_changed() {
    let fx = fx();
    let settings_window = unbound(fx.main(), "settings");
    let windows = [
        ("main", fx.main()),
        ("extensions", &fx.ext),
        ("settings", &settings_window),
    ];
    let themes: Vec<(&str, Sink)> = windows
        .iter()
        .map(|(n, w)| (*n, record(w, "themes://changed")))
        .collect();
    let path = fx.input("theme_only");
    ok(
        &fx.ext,
        "plugin_install",
        json!({ "path": path, "replace": false }),
    );

    let approve = json!({ "id": "aurora-themes", "grants": all_grants() });
    clear(&themes);
    ok(&fx.ext, "plugin_approve", approve.clone());
    for (n, s) in &themes {
        seen(s, &format!("approve at {n}"), |c| lists_theme(c, AURORA));
    }
    clear(&themes);
    ok(
        &fx.ext,
        "plugin_set_enabled",
        json!({ "id": "aurora-themes", "enabled": false }),
    );
    for (n, s) in &themes {
        seen(s, &format!("disable at {n}"), |c| {
            c["themes"].is_array() && !lists_theme(c, AURORA)
        });
    }

    // Removing it while its theme is in use also sends the settings that dropped it.
    ok(&fx.ext, "plugin_approve", approve);
    fx.choose(AURORA);
    let settings: Vec<(&str, Sink)> = windows
        .iter()
        .map(|(n, w)| (*n, record(w, "settings://changed")))
        .collect();
    clear(&themes);
    ok(&fx.ext, "plugin_remove", json!({ "id": "aurora-themes" }));
    for (n, s) in &themes {
        seen(s, &format!("remove at {n}"), |c| {
            c["themes"].is_array() && !lists_theme(c, AURORA)
        });
    }
    for (n, s) in &settings {
        seen(s, &format!("settings://changed at {n}"), |v| {
            v["settings"].is_object() && v["settings"]["color_theme"].is_null()
        });
    }
}

#[test]
fn ac30_d_a_widening_replace_that_withdraws_aurora_sends_themes_changed() {
    // AC-29.f over IPC: the replaced entry is `new`, so Aurora leaves the theme catalog.
    let fx = fx();
    let windows = [("main", fx.main()), ("extensions", &fx.ext)];
    let themes: Vec<(&str, Sink)> = windows
        .iter()
        .map(|(n, w)| (*n, record(w, "themes://changed")))
        .collect();
    let path = fx.input("theme_only");
    ok(
        &fx.ext,
        "plugin_install",
        json!({ "path": path, "replace": false }),
    );
    let approve = json!({ "id": "aurora-themes", "grants": all_grants() });
    ok(&fx.ext, "plugin_approve", approve);

    let wider = fx.base.join("in").join("aurora-wider");
    fs::create_dir_all(&wider).unwrap();
    let manifest = json!({
        "schema": "sendrook.plugin/1", "abi": 1, "id": "aurora-themes",
        "name": "Aurora Themes", "version": "1.0.0",
        "provides": { "themes": [{ "schema": "sendrook.theme/1", "name": "Aurora",
            "dark": { "colors": { "bg": "#101820", "fg": "#e6f0ff" } } }] },
        "permissions": { "network": { "hosts": ["a.test"] } },
    });
    fs::write(wider.join("plugin.json"), manifest.to_string()).unwrap();
    fs::write(wider.join("plugin.wasm"), plugin_wasm("theme_only", &[])).unwrap();
    clear(&themes);
    let info = ok(
        &fx.ext,
        "plugin_install",
        json!({ "path": wider, "replace": true }),
    );
    assert_eq!(info["installed"]["status"], "new", "{info}");
    for (n, s) in &themes {
        seen(s, &format!("widening replace at {n}"), |c| {
            c["themes"].is_array() && !lists_theme(c, AURORA)
        });
    }
}
