#![cfg(feature = "acceptance")]
//! Acceptance suite for the macOS polish of the Tauri adapter: window
//! configuration per platform, the exact capability set, `app_info` platform and
//! appearance, the `Appearance` wire shape, and the pure theme/colour helpers.

use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;

use sendrook_app::appearance::{Appearance, Rgba, native_theme, to_rgba};
use serde_json::{Value, json};
use tauri::test::{INVOKE_KEY, MockRuntime, get_ipc_response, mock_builder};
use tauri::webview::InvokeRequest;
use tauri::{Manager, WebviewWindow};

/// Every custom command the app registers; window chrome adds none.
const COMMANDS: &[&str] = &[
    "workspace_open",
    "workspace_create",
    "workspace_tree",
    "workspace_recent",
    "workspace_local_get",
    "workspace_local_set",
    "workspace_dirty",
    "workspace_relative_path",
    "workspace_file_size",
    "item_create",
    "item_rename",
    "item_delete",
    "item_restore",
    "item_duplicate",
    "item_move",
    "item_path",
    "item_reveal",
    "settings_explain",
    "settings_set_level",
    "request_get",
    "request_edit",
    "request_save",
    "request_discard",
    "request_resolve_conflict",
    "request_auto_headers",
    "request_bulk_to_text",
    "request_bulk_from_text",
    "request_format_body",
    "request_import_curl",
    "request_export_snippet",
    "request_send",
    "request_cancel",
    "response_text",
    "response_bytes",
    "response_search",
    "response_save",
    "response_close",
    "settings_get",
    "settings_set",
    "app_info",
    "app_reveal_data_dir",
];

/// Non-command permissions for dialogs and core events.
const BASE_PERMISSIONS: &[&str] = &[
    "core:default",
    "core:event:default",
    "dialog:allow-open",
    "dialog:allow-save",
];

/// Window-extra permissions: dragging from the title strip and revealing the hidden window after first paint.
const WINDOW_PERMISSIONS: &[&str] = &["core:window:allow-start-dragging", "core:window:allow-show"];

const CSP: &str = "default-src 'self'; img-src 'self' blob: data:; media-src 'self' blob:; frame-src 'self' blob:; object-src 'none'; style-src 'self' 'unsafe-inline'; connect-src ipc: http://ipc.localhost; script-src 'self'";

fn crate_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn json_file(name: &str) -> Value {
    let path = crate_dir().join(name);
    let text = fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn main_window(conf: &Value) -> &Value {
    conf["app"]["windows"]
        .as_array()
        .expect("app.windows is an array")
        .iter()
        .find(|w| w["label"] == "main")
        .expect("window main")
}

// ---------------------------------------------------------------- runtime harness

struct Harness {
    _app: sendrook_app::ReleaseOnDrop<MockRuntime>,
    window: WebviewWindow<MockRuntime>,
    _data: tempfile::TempDir,
}

fn harness() -> Harness {
    let data = tempfile::tempdir().unwrap();
    let options = sendrook_app::AppOptions {
        data_dir: data.path().to_path_buf(),
        transform_worker: Some(env!("CARGO_BIN_EXE_sendrook-app").into()),
        secret_stores: sendrook_test_support::memory_stores(),
        mcp: sendrook_app::McpAppOptions::new(std::sync::Arc::new(
            sendrook_storage::MemoryStore::default(),
        )),
    };
    let app = sendrook_app::build_app(mock_builder(), options)
        .build(crate::context())
        .map(sendrook_app::ReleaseOnDrop)
        .unwrap();
    let window = match app.get_webview_window("main") {
        Some(w) => w,
        None => tauri::WebviewWindowBuilder::new(&*app, "main", Default::default())
            .build()
            .unwrap(),
    };
    Harness {
        _app: app,
        window,
        _data: data,
    }
}

#[cfg(any(windows, target_os = "android"))]
const LOCAL_ORIGIN: &str = "http://tauri.localhost";
#[cfg(not(any(windows, target_os = "android")))]
const LOCAL_ORIGIN: &str = "tauri://localhost";

impl Harness {
    fn ok(&self, cmd: &str, args: Value) -> Value {
        get_ipc_response(
            &self.window,
            InvokeRequest {
                cmd: cmd.into(),
                callback: tauri::ipc::CallbackFn(0),
                error: tauri::ipc::CallbackFn(1),
                url: LOCAL_ORIGIN.parse().unwrap(),
                body: tauri::ipc::InvokeBody::Json(args),
                headers: Default::default(),
                invoke_key: INVOKE_KEY.to_string(),
            },
        )
        .map(|b| b.deserialize::<Value>().unwrap())
        .unwrap_or_else(|e| panic!("{cmd} failed: {e:?}"))
    }
}

fn running_platform() -> &'static str {
    match std::env::consts::OS {
        "macos" => "macos",
        "windows" => "windows",
        _ => "linux",
    }
}

// ---------------------------------------------------------------- window configuration

#[test]
fn private_api_is_enabled_in_the_shared_config() {
    assert_eq!(json_file("tauri.conf.json")["app"]["macOSPrivateApi"], true);
}

#[test]
fn macos_window_uses_overlay_title_bar_with_inset_traffic_lights() {
    let conf = json_file("tauri.macos.conf.json");
    let w = main_window(&conf);
    assert_eq!(w["titleBarStyle"], "Overlay");
    assert_eq!(w["hiddenTitle"], true);
    assert_eq!(w["decorations"], true);
    let pos = &w["trafficLightPosition"];
    assert!(pos["x"].as_f64().is_some_and(|x| x > 0.0), "{pos}");
    assert!(pos["y"].as_f64().is_some_and(|y| y > 0.0), "{pos}");
}

#[test]
fn macos_window_is_transparent_with_sidebar_vibrancy_and_starts_hidden() {
    let conf = json_file("tauri.macos.conf.json");
    let w = main_window(&conf);
    assert_eq!(w["transparent"], true);
    assert_eq!(w["windowEffects"]["effects"], json!(["sidebar"]));
    assert_eq!(w["windowEffects"]["state"], "followsWindowActiveState");
    assert_eq!(w["visible"], false);
}

#[test]
fn macos_window_repeats_label_title_and_sizes() {
    let conf = json_file("tauri.macos.conf.json");
    let windows = conf["app"]["windows"].as_array().expect("app.windows");
    assert_eq!(
        windows.len(),
        1,
        "macOS replaces the window array with one window"
    );
    let w = &windows[0];
    assert_eq!(w["label"], "main");
    assert_eq!(w["title"], "Sendrook");
    assert_eq!(w["width"], 1280);
    assert_eq!(w["height"], 800);
    assert_eq!(w["minWidth"], 800);
    assert_eq!(w["minHeight"], 500);
}

#[test]
fn shared_window_starts_hidden_opaque_and_keeps_the_csp() {
    let conf = json_file("tauri.conf.json");
    assert_eq!(conf["app"]["macOSPrivateApi"], true);
    let w = main_window(&conf);
    assert_eq!(w["visible"], false);
    for key in ["transparent", "windowEffects", "titleBarStyle"] {
        assert!(w.get(key).is_none(), "shared window must not set {key}");
    }
    assert_eq!(conf["app"]["security"]["csp"], CSP);
}

/// The lines of TOML section `[name]` (until the next section header).
fn toml_section(text: &str, name: &str) -> Vec<String> {
    let header = format!("[{name}]");
    text.lines()
        .skip_while(|l| l.trim() != header)
        .skip(1)
        .take_while(|l| !l.trim_start().starts_with('['))
        .map(|l| l.split('#').next().unwrap_or("").trim().to_string())
        .filter(|l| !l.is_empty())
        .collect()
}

fn dependency_line(section: &[String], name: &str) -> Option<String> {
    section
        .iter()
        .find(|l| {
            l.split(['=', '.', ' '])
                .next()
                .is_some_and(|k| k.trim() == name)
        })
        .cloned()
}

#[test]
fn private_api_feature_sits_on_the_app_crate_tauri_dependency_only() {
    let app = fs::read_to_string(crate_dir().join("Cargo.toml")).unwrap();
    let deps = toml_section(&app, "dependencies");
    let tauri = dependency_line(&deps, "tauri").expect("[dependencies] tauri");
    let compact: String = tauri.chars().filter(|c| !c.is_whitespace()).collect();
    assert!(compact.contains("workspace=true"), "{tauri}");
    assert!(compact.contains("\"macos-private-api\""), "{tauri}");

    for line in app
        .lines()
        .filter(|l| l.trim_start().starts_with("[target."))
    {
        let section = line.trim().trim_start_matches('[').trim_end_matches(']');
        let deps = toml_section(&app, section);
        assert!(
            dependency_line(&deps, "tauri").is_none(),
            "tauri must not be a per-target dependency ({section})"
        );
    }

    let root = fs::read_to_string(crate_dir().join("../../Cargo.toml")).unwrap();
    let ws = toml_section(&root, "workspace.dependencies");
    let ws_tauri = dependency_line(&ws, "tauri").expect("[workspace.dependencies] tauri");
    assert!(!ws_tauri.contains("macos-private-api"), "{ws_tauri}");
}

// ---------------------------------------------------------------- capabilities

fn permissions() -> BTreeSet<String> {
    json_file("capabilities/default.json")["permissions"]
        .as_array()
        .expect("permissions")
        .iter()
        .map(|p| match p {
            Value::String(s) => s.clone(),
            other => other["identifier"].as_str().unwrap_or_default().to_string(),
        })
        .collect()
}

fn expected_permissions() -> BTreeSet<String> {
    BASE_PERMISSIONS
        .iter()
        .chain(WINDOW_PERMISSIONS)
        .map(|p| p.to_string())
        .chain(
            COMMANDS
                .iter()
                .map(|c| format!("allow-{}", c.replace('_', "-"))),
        )
        .collect()
}

/// `(missing, extra)` of `actual` against `expected`.
fn permission_diff(
    actual: &BTreeSet<String>,
    expected: &BTreeSet<String>,
) -> (Vec<String>, Vec<String>) {
    (
        expected.difference(actual).cloned().collect(),
        actual.difference(expected).cloned().collect(),
    )
}

#[test]
fn capability_grants_exactly_the_previous_set_plus_drag_and_show() {
    let (missing, extra) = permission_diff(&permissions(), &expected_permissions());
    assert!(missing.is_empty(), "missing permissions: {missing:?}");
    // D38: M2 adds commands; every extra grant must be an `allow-<command>` of build.rs.
    let granted_commands: BTreeSet<String> = build_rs_commands()
        .iter()
        .map(|c| format!("allow-{}", c.replace('_', "-")))
        .collect();
    let extra: Vec<_> = extra
        .iter()
        .filter(|p| !granted_commands.contains(*p))
        .collect();
    assert!(extra.is_empty(), "unexpected permissions: {extra:?}");
}

#[test]
fn permission_diff_names_missing_and_extra_entries() {
    let mut actual = expected_permissions();
    actual.remove("core:window:allow-show");
    actual.insert("core:window:allow-set-theme".to_string());
    let (missing, extra) = permission_diff(&actual, &expected_permissions());
    assert_eq!(missing, vec!["core:window:allow-show".to_string()]);
    assert_eq!(extra, vec!["core:window:allow-set-theme".to_string()]);
}

/// String literals of the `COMMANDS` array in `build.rs`.
fn build_rs_commands() -> BTreeSet<String> {
    let text = fs::read_to_string(crate_dir().join("build.rs")).unwrap();
    let start = text.find("COMMANDS").expect("COMMANDS in build.rs");
    let body = &text[start..];
    let body = &body[body.find('[').unwrap()..body.find("];").unwrap()];
    body.split('"')
        .skip(1)
        .step_by(2)
        .map(str::to_string)
        .collect()
}

/// Names of every `#[tauri::command]` fn under `src/commands/`.
fn source_commands() -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for entry in fs::read_dir(crate_dir().join("src/commands")).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|e| e != "rs") {
            continue;
        }
        let src = fs::read_to_string(&path).unwrap();
        let mut lines = src.lines();
        while let Some(line) = lines.next() {
            if !line.trim_start().starts_with("#[tauri::command") {
                continue;
            }
            for next in lines.by_ref() {
                if let Some(after) = next.split("fn ").nth(1) {
                    let name: String = after
                        .chars()
                        .take_while(|c| c.is_alphanumeric() || *c == '_')
                        .collect();
                    out.insert(name);
                    break;
                }
            }
        }
    }
    out
}

#[test]
fn no_new_ipc_command_is_added() {
    let expected: BTreeSet<String> = COMMANDS.iter().map(|c| c.to_string()).collect();
    // D38: M2 extends the command list; the exact list is asserted in tests/contract.rs.
    assert!(
        expected.is_subset(&build_rs_commands()),
        "build.rs COMMANDS"
    );
    assert!(
        expected.is_subset(&source_commands()),
        "#[tauri::command] fns"
    );
}

// ---------------------------------------------------------------- app_info

#[test]
fn app_info_reports_the_running_platform() {
    let h = harness();
    let info = h.ok("app_info", json!({}));
    assert_eq!(info["platform"], running_platform(), "{info}");
}

#[cfg(not(target_os = "macos"))]
#[test]
fn app_info_has_no_appearance_off_macos() {
    let h = harness();
    let info = h.ok("app_info", json!({}));
    assert!(info.get("appearance").is_some(), "{info}");
    assert!(info["appearance"].is_null(), "{info}");
}

fn assert_rgba(v: &Value) {
    for ch in ["r", "g", "b"] {
        let n = v[ch]
            .as_u64()
            .unwrap_or_else(|| panic!("{ch} not an integer: {v}"));
        assert!(n <= 255, "{v}");
    }
    let a = v["a"]
        .as_f64()
        .unwrap_or_else(|| panic!("a not a number: {v}"));
    assert!((0.0..=1.0).contains(&a), "{v}");
}

#[test]
fn app_info_appearance_is_null_or_a_pair_of_colours() {
    let h = harness();
    let info = h.ok("app_info", json!({}));
    let appearance = &info["appearance"];
    if !appearance.is_null() {
        assert_rgba(&appearance["accent"]);
        assert_rgba(&appearance["focus_ring"]);
    }
}

#[test]
fn appearance_serialises_as_accent_and_focus_ring_rgba() {
    let value = serde_json::to_value(Appearance {
        accent: Rgba {
            r: 255,
            g: 45,
            b: 85,
            a: 1.0,
        },
        focus_ring: Rgba {
            r: 10,
            g: 132,
            b: 255,
            a: 0.5,
        },
    })
    .unwrap();
    assert_eq!(
        value,
        json!({
            "accent": { "r": 255, "g": 45, "b": 85, "a": 1.0 },
            "focus_ring": { "r": 10, "g": 132, "b": 255, "a": 0.5 },
        })
    );
}

#[test]
fn bindings_expose_platform_and_appearance_types() {
    let bindings = fs::read_to_string(crate_dir().join("../ui/src/lib/bindings.ts")).unwrap();
    let declares = |ty: &str| {
        bindings.contains(&format!("export type {ty} ="))
            || bindings.contains(&format!("export type {ty}_Serialize ="))
    };
    for ty in ["Platform", "Appearance", "Rgba"] {
        assert!(declares(ty), "bindings.ts lacks type {ty}");
    }
    // AppInfo is emitted as one type or as a `_Serialize`/`_Deserialize` pair; check every body.
    let bodies: Vec<&str> = bindings
        .split("export type AppInfo")
        .skip(1)
        .map(|rest| &rest[..rest.find("\nexport ").unwrap_or(rest.len())])
        .filter(|body| body.contains('{'))
        .collect();
    assert!(!bodies.is_empty(), "AppInfo type");
    for body in bodies {
        let compact: String = body.split_whitespace().collect::<Vec<_>>().join(" ");
        assert!(
            compact.contains("platform: Platform") || compact.contains("platform?: Platform"),
            "{body}"
        );
        assert!(
            compact.contains("appearance") && compact.contains("Appearance"),
            "{body}"
        );
        assert!(compact.contains("| null"), "{body}");
    }
    let platform = bindings
        .split("export type Platform")
        .nth(1)
        .map(|rest| &rest[..rest.find('\n').unwrap_or(rest.len())])
        .expect("Platform type");
    for os in ["\"macos\"", "\"windows\"", "\"linux\""] {
        assert!(platform.contains(os), "Platform lacks {os}: {platform}");
    }
}

// ---------------------------------------------------------------- theme + colour helpers

#[test]
fn native_theme_follows_the_user_theme() {
    use sendrook_model::Theme;
    assert_eq!(native_theme(&Theme::System), None);
    assert_eq!(native_theme(&Theme::Light), Some(tauri::Theme::Light));
    assert_eq!(native_theme(&Theme::Dark), Some(tauri::Theme::Dark));
}

#[test]
fn theme_changes_through_settings_keep_the_app_running() {
    let h = harness();
    // D38: settings_get returns `{revision, settings}`; settings_set needs `expectedRevision`.
    let snap = h.ok("settings_get", json!({}));
    let mut s = snap["settings"].clone();
    let mut revision = snap["revision"].clone();
    for theme in ["Dark", "System", "Light"] {
        s["theme"] = json!(theme);
        revision = h.ok(
            "settings_set",
            json!({ "settings": s.clone(), "expectedRevision": revision }),
        )["revision"]
            .clone();
        assert_eq!(h.ok("settings_get", json!({}))["settings"]["theme"], theme);
    }
    assert!(h.window.theme().is_ok());
}

#[test]
fn colour_conversion_failure_yields_no_appearance() {
    assert!(to_rgba(None).is_none());
}

#[test]
fn colour_components_become_rounded_clamped_bytes() {
    let rgba = |c| serde_json::to_value(to_rgba(Some(c)).expect("colour")).unwrap();
    assert_eq!(
        rgba((1.0, 0.5, 0.0, 1.0)),
        json!({ "r": 255, "g": 128, "b": 0, "a": 1.0 })
    );
    assert_eq!(
        rgba((1.5, -0.2, 0.5, 2.0)),
        json!({ "r": 255, "g": 0, "b": 128, "a": 1.0 })
    );
    assert_eq!(
        rgba((0.0, 0.0, 0.0, -1.0)),
        json!({ "r": 0, "g": 0, "b": 0, "a": 0.0 })
    );
}

// ---------------------------------------------------------------- native theme + reveal wiring
//
// MockRuntime's `set_theme` is a no-op, `theme()` always returns Light and `is_visible()` always
// returns true, so the native theme sync (AC-07.g) and the 3 s reveal fallback cannot be observed
// at runtime here; these tests pin their wiring in the source instead.

fn source(rel: &str) -> String {
    let path = crate_dir().join(rel);
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// Text of the brace block that follows the first `marker` in `src`, without `// ` comments
/// and whitespace.
fn block_after(src: &str, marker: &str) -> String {
    let start = src
        .find(marker)
        .unwrap_or_else(|| panic!("source lacks `{marker}`"));
    let rest = &src[start..];
    let open = rest.find('{').expect("block opens");
    let mut depth = 0usize;
    for (i, c) in rest[open..].char_indices() {
        match c {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return rest[open..=open + i]
                        .lines()
                        .map(|l| l.split("// ").next().unwrap_or(""))
                        .flat_map(str::chars)
                        .filter(|c| !c.is_whitespace())
                        .collect();
                }
            }
            _ => {}
        }
    }
    panic!("unbalanced block after `{marker}`")
}

#[test]
fn ac_07_appearance_changed_event_name() {
    assert_eq!(
        sendrook_app::appearance::CHANGED_EVENT,
        "appearance://changed"
    );
}

#[test]
fn ac_07_g_native_theme_is_applied_at_setup_and_after_settings_set() {
    let appearance = source("src/appearance.rs");
    let apply = block_after(&appearance, "pub fn apply_native_theme");
    assert!(
        apply.contains("set_theme(native_theme(theme))"),
        "apply_native_theme must set native_theme(theme): {apply}"
    );

    let lib = source("src/lib.rs");
    let shell = block_after(&lib, "pub(crate) fn apply_shell");
    // M11A D34 / AC-09.c: the native theme follows the effective mode of the theme in use.
    assert!(
        shell.starts_with(
            "{appearance::apply_native_theme(app,&app.state::<AppState>().idle.effective_mode());"
        ),
        "apply_shell must apply the native theme unconditionally: {shell}"
    );
    let setup = block_after(&lib, ".setup(|app|");
    assert!(
        setup.contains("letsettings=app.state::<AppState>().idle.user_settings();")
            && setup.contains("apply_shell(app.handle(),&settings,true)?;"),
        "setup must apply the loaded settings to the shell: {setup}"
    );

    let settings = source("src/commands/settings.rs");
    let set = block_after(&settings, "pub async fn settings_set<");
    let stored = set
        .find(".set_user_settings_checked(settings,expected_revision)")
        .expect("settings_set stores the settings");
    let applied = set
        .find("apply_shell(&app,&snapshot.settings,")
        .expect("settings_set applies the shell");
    assert!(
        applied > stored,
        "the shell is applied after a successful store: {set}"
    );
}

#[test]
fn ac_14_rust_reveals_a_still_hidden_window_3s_after_page_load() {
    let lib = source("src/lib.rs");
    let hook = block_after(&lib, ".on_page_load(");
    // The hook also clears the window's loaded mark when a page starts loading.
    assert!(
        hook.contains("ifpayload.event()==tauri::webview::PageLoadEvent::Finished{"),
        "fallback runs once the page has loaded: {hook}"
    );
    assert!(
        hook.contains(
            "std::thread::spawn(move||{std::thread::sleep(std::time::Duration::from_secs(3));"
        ),
        "fallback waits 3 s off the main thread: {hook}"
    );
    assert!(
        hook.contains("ifwindow.is_visible().is_ok_and(|visible|!visible){let_=window.show();}"),
        "fallback shows the window only while it is still hidden: {hook}"
    );
}
