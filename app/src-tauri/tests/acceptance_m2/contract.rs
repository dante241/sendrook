//! Static contract of the adapter and the repository: capability allowlist and
//! permissions, every new command wired end to end, the dependency budget, and
//! the earlier acceptance suites kept intact.

use std::collections::BTreeSet;
use std::fs;

use serde_json::Value;

use crate::m2::{crate_dir, repo_root};

/// Commands of the previous phases (M1B capability set).
const PRIOR_COMMANDS: &[&str] = &[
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

/// Commands this phase adds.
const NEW_COMMANDS: &[&str] = &[
    "window_open",
    "window_bootstrap",
    "window_detach",
    "window_ready",
    "window_close",
    "response_filter",
    "response_filter_text",
    "response_diff",
    "response_diff_page",
    "response_document_close",
    "response_transform_cancel",
    "example_save",
    "example_list",
    "example_rename",
    "example_delete",
    "example_open",
    "item_description",
    "item_set_description",
    "collection_docs",
    "console_list",
    "console_get",
    "console_clear",
    "console_copy",
    "app_open_link",
];

/// Commands added by later phases (M3, M3B AC-22.c, M4 AC-14.a, M4R Workspaces window
/// AC-31/D40 and menu bindings, M4B request history and data folder, M5C Runner
/// AC-16.i/D41, M6B D27 monitors and the LoadTest window, M7A AC-18.g GraphQL schema and
/// live sessions, the API Design window, the Git status and window, the templates and the
/// Extensions window); granted by the same capability.
const LATER_COMMANDS: &[&str] = &[
    "env_list",
    "env_select",
    "env_create",
    "env_save",
    "env_delete",
    "globals_set",
    "item_config_get",
    "item_config_set",
    "vars_context",
    "request_inherited_headers",
    "secret_set",
    "secret_reveal",
    "secret_unlock",
    "secret_extract",
    "auth_oauth2_authorize",
    "auth_oauth2_wait",
    "auth_oauth2_cancel",
    "auth_oauth2_token_get",
    "auth_oauth2_token_clear",
    "request_inherited_auth",
    "cookie_list",
    "cookie_set",
    "cookie_delete",
    "cookie_clear",
    "import_preview_paths",
    "import_preview_text",
    "import_commit",
    "collection_export",
    "env_restore",
    "example_restore",
    "workspace_reveal",
    "window_open_settings",
    "menu_set_bindings",
    "workspaces_list",
    "workspaces_info",
    "workspaces_rename",
    "workspaces_move",
    "workspaces_set_default_env",
    "workspaces_set_defaults",
    "workspaces_forget",
    "workspaces_relocate",
    "workspaces_trash",
    "workspaces_reveal",
    "workspaces_open",
    "window_open_workspaces",
    "env_duplicate",
    "env_usage",
    "env_set_local",
    "env_sources",
    "env_yaml",
    "cookies_import",
    "cookies_export",
    "workspaces_set_file_change",
    "workspaces_set_reload",
    "request_conflict_versions",
    "git_available",
    "history_list",
    "history_get",
    "history_view",
    "history_open",
    "history_save",
    "history_delete",
    "history_clear",
    "request_save_as",
    "app_data_dir_set",
    "app_data_dir_notice",
    "app_restart",
    "window_run_command",
    "window_has_main",
    "workspaces_history_clear",
    "workspace_trust_get",
    "workspace_trust_set",
    "workspace_trust_roots",
    "item_scripts_set",
    "window_open_runner",
    "window_reveal_request",
    "run_plan",
    "run_data_load",
    "run_start",
    "run_cancel",
    "run_report_name",
    "run_export",
    "monitor_mute",
    "monitor_show_run",
    "window_open_load_test",
    "graphql_schema",
    "session_open",
    "session_send",
    "session_close",
    "session_message",
    "session_clear",
    "session_end",
    "grpc_services",
    "grpc_skeleton",
    "mcp_list",
    "mcp_call",
    "session_emit",
    "session_publish",
    "session_subscribe",
    "session_unsubscribe",
    "soap_operations",
    "soap_envelope",
    "window_open_api_design",
    "git_status",
    "git_init",
    "window_open_git",
    "window_open_extensions",
    "template_list",
    "template_read",
    "template_save_request",
    "template_save_snippet",
    "template_instantiate",
    "template_insert_snippet",
    "plugin_list",
    "ai_prepare",
    "ai_send",
    "ai_cancel",
    "ai_key_state",
    "ai_open_request",
    "ai_models",
    "ai_test_connection",
    "ai_continue",
    "ai_conversation_end",
    "mcp_server_status",
    "mcp_server_activity",
    "mcp_server_answer",
    "mcp_server_token",
    "mcp_server_token_reset",
    "update_check",
    "update_install",
    "update_pending",
];

/// Non-command permissions of the previous phase.
const PRIOR_PERMISSIONS: &[&str] = &[
    "core:default",
    "core:event:default",
    "dialog:allow-open",
    "dialog:allow-save",
    "core:window:allow-start-dragging",
    "core:window:allow-show",
];

fn allow(cmd: &str) -> String {
    format!("allow-{}", cmd.replace('_', "-"))
}

fn capability() -> Value {
    serde_json::from_slice(&fs::read(crate_dir().join("capabilities/default.json")).unwrap())
        .unwrap()
}

fn permissions(caps: &Value) -> BTreeSet<String> {
    caps["permissions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| match p {
            Value::String(s) => s.clone(),
            other => other["identifier"].as_str().unwrap_or_default().to_string(),
        })
        .collect()
}

#[test]
fn capability_covers_main_and_workspace_windows_with_exactly_the_command_permissions() {
    let caps = capability();
    assert_eq!(caps["windows"], serde_json::json!(["main", "workspace-*"]));
    // Every window the app opens is covered by exactly one capability file.
    for (window, file) in [
        ("settings", "settings.json"),
        ("workspaces", "workspaces.json"),
        ("runner-*", "runner.json"),
    ] {
        let own: Value =
            serde_json::from_slice(&fs::read(crate_dir().join("capabilities").join(file)).unwrap())
                .unwrap();
        assert_eq!(own["windows"], serde_json::json!([window]), "{file}");
    }
    assert!(caps.get("remote").is_none(), "no remote origins");
    let want: BTreeSet<String> = PRIOR_COMMANDS
        .iter()
        .chain(NEW_COMMANDS)
        .chain(LATER_COMMANDS)
        .map(|c| allow(c))
        .chain(PRIOR_PERMISSIONS.iter().map(|p| p.to_string()))
        .collect();
    let got = permissions(&caps);
    assert_eq!(got, want);
    assert!(!got.contains("core:webview:allow-create-webview-window"));
}

/// `(name, body line count)` of every `#[tauri::command]` fn under `src/commands/`.
fn commands_in_source() -> Vec<(String, usize)> {
    let mut out = Vec::new();
    for entry in fs::read_dir(crate_dir().join("src/commands")).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|e| e != "rs") {
            continue;
        }
        let src = fs::read_to_string(&path).unwrap();
        let lines: Vec<&str> = src.lines().collect();
        let mut i = 0;
        while i < lines.len() {
            if !lines[i].trim_start().starts_with("#[tauri::command") {
                i += 1;
                continue;
            }
            let mut j = i + 1;
            while !lines[j].contains("fn ") {
                j += 1;
            }
            let after = lines[j].split("fn ").nth(1).unwrap();
            let name: String = after
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .collect();
            let (mut depth, mut started, mut end) = (0i32, false, j);
            'outer: for (k, line) in lines.iter().enumerate().skip(j) {
                for c in line.chars() {
                    match c {
                        '{' => {
                            depth += 1;
                            started = true;
                        }
                        '}' => {
                            depth -= 1;
                            if started && depth == 0 {
                                end = k;
                                break 'outer;
                            }
                        }
                        _ => {}
                    }
                }
            }
            out.push((name, end - j + 1));
            i = end + 1;
        }
    }
    out
}

#[test]
fn every_new_command_is_registered_bound_permitted_and_thin() {
    let bindings = fs::read_to_string(crate_dir().join("../ui/src/lib/bindings.ts")).unwrap();
    let build = fs::read_to_string(crate_dir().join("build.rs")).unwrap();
    let contract = fs::read_to_string(crate_dir().join("tests/contract.rs")).unwrap();
    let perms = permissions(&capability());
    let found = commands_in_source();
    for cmd in NEW_COMMANDS {
        let quoted = format!("\"{cmd}\"");
        assert!(bindings.contains(&quoted), "bindings.ts lacks {cmd}");
        assert!(build.contains(&quoted), "build.rs COMMANDS lacks {cmd}");
        assert!(contract.contains(&quoted), "tests/contract.rs lacks {cmd}");
        assert!(
            perms.contains(&allow(cmd)),
            "capability lacks {}",
            allow(cmd)
        );
        let (_, lines) = found
            .iter()
            .find(|(n, _)| n == cmd)
            .unwrap_or_else(|| panic!("no #[tauri::command] fn {cmd}"));
        assert!(*lines <= 20, "{cmd} spans {lines} lines");
    }
    for ty in [
        "SettingsSnapshot",
        "WindowBootstrap",
        "ConsoleChanged",
        "DiffPage",
        "ExampleSaved",
        "DocsPage",
    ] {
        assert!(bindings.contains(ty), "bindings.ts lacks type {ty}");
    }
}

// ---------------------------------------------------------------- dependency budget

/// `[workspace.dependencies]` keys before this phase.
const PRIOR_RUST_DEPS: &[&str] = &[
    "sendrook-model",
    "sendrook-workspace",
    "sendrook-http",
    "sendrook-engine",
    "sendrook-import",
    "sendrook-i18n",
    "anyhow",
    "assert_cmd",
    "base64",
    "block2",
    "brotli",
    "bytes",
    "clap",
    "ctrlc",
    "deunicode",
    "flate2",
    "fluent-bundle",
    "fluent-syntax",
    "hickory-resolver",
    "http",
    "http-body-util",
    "httparse",
    "hyper",
    "hyper-util",
    "mime_guess",
    "multer",
    "notify",
    "notify-debouncer-full",
    "objc2",
    "objc2-app-kit",
    "objc2-foundation",
    "predicates",
    "proptest",
    "rcgen",
    "regex",
    "rustls",
    "rustls-pki-types",
    "rustls-platform-verifier",
    "serde",
    "serde-saphyr",
    "serde_json",
    "specta",
    "specta-typescript",
    "sys-locale",
    "tauri",
    "tauri-build",
    "tauri-plugin-dialog",
    "tauri-plugin-opener",
    "tauri-specta",
    "tempfile",
    "thiserror",
    "tokio",
    "tokio-rustls",
    "tokio-socks",
    "tokio-util",
    "ulid",
    "unic-langid",
    "url",
    "x509-parser",
];

const NEW_RUST_DEPS: &[&str] = &[
    "jaq-core",
    "jaq-json",
    "jaq-std",
    "serde_json_path",
    "similar",
];

/// Crates added by later phases (M3, M3B, M4R: `trash` for `sendrook-workspace`, M4B:
/// the history store, M4C: `libc` for opening import files without following links; then
/// the script runtime; then `csv` for collection-run data files; then `boon` for JSON
/// Schema assertions; then `chrono`, `croner` and `tauri-plugin-notification` for
/// scheduled monitors and their notifications; then `tokio-tungstenite` and `futures-util`
/// for WebSocket sessions, M7A D54; then `rumqttc`, `quick-xml` and `sendrook-soap` for
/// MQTT sessions and SOAP requests; then `wasmtime`, `wasmparser`, `wat`,
/// `sendrook-plugin` and `tracing` (engine tests) for WASM plugins; then
/// `tauri-plugin-updater`, with `minisign` and `minisign-verify` for test-signed
/// releases, for the in-app updater).
const LATER_RUST_DEPS: &[&str] = &[
    "dotenvy",
    "fastrand",
    "sendrook-template",
    "uuid",
    "age",
    "apple-native-keyring-store",
    "cookie_store",
    "keyring-core",
    "md-5",
    "p12-keystore",
    "proxy-watch",
    "dunce",
    "ring",
    "sendrook-auth",
    "windows-native-keyring-store",
    "zbus-secret-service-keyring-store",
    "trash",
    "rusqlite",
    "sendrook-storage",
    "libc",
    "rquickjs",
    "sendrook-script",
    "csv",
    "boon",
    "chrono",
    "croner",
    "tauri-plugin-notification",
    "tokio-tungstenite",
    "futures-util",
    "sendrook-grpc",
    "sendrook-mcp",
    "tonic",
    "tonic-reflection",
    "prost",
    "prost-types",
    "prost-reflect",
    "protox",
    "tower",
    "rumqttc",
    "quick-xml",
    "sendrook-soap",
    "granit-parser",
    "sendrook-spec",
    "gix",
    "sendrook-git",
    "wasmtime",
    "wasmparser",
    "wat",
    "sendrook-plugin",
    "tracing",
    "sendrook-test-support",
    "sendrook-process",
    "sendrook-platform",
    "sendrook-load",
    "sendrook-mock",
    "sendrook-monitor",
    "sendrook-report",
    "sendrook-ai",
    "sendrook-proto-mqtt",
    "sendrook-mcp-server",
    "tauri-plugin-updater",
    "minisign",
    "minisign-verify",
];

/// `(key, line)` of every entry of the root `[workspace.dependencies]` table.
fn workspace_deps() -> Vec<(String, String)> {
    let text = fs::read_to_string(repo_root().join("Cargo.toml")).unwrap();
    let mut inside = false;
    let mut out = Vec::new();
    for line in text.lines() {
        let t = line.trim();
        if t.starts_with('[') {
            inside = t == "[workspace.dependencies]";
            continue;
        }
        if inside && !t.starts_with('#') && t.contains('=') {
            let key = t.split(['=', '.', ' ']).next().unwrap().trim().to_string();
            out.push((key, t.to_string()));
        }
    }
    out
}

#[test]
fn new_dependencies_are_only_the_planned_crates_and_npm_packages() {
    let deps = workspace_deps();
    let keys: BTreeSet<&str> = deps.iter().map(|(k, _)| k.as_str()).collect();
    let prior: BTreeSet<&str> = PRIOR_RUST_DEPS
        .iter()
        .chain(LATER_RUST_DEPS)
        .copied()
        .collect();
    let added: BTreeSet<&str> = keys.difference(&prior).copied().collect();
    assert_eq!(added, NEW_RUST_DEPS.iter().copied().collect());
    let line = |k: &str| deps.iter().find(|(key, _)| key == k).unwrap().1.clone();
    // D49 overrides D26: jaq-std needs its `log` feature to export its natives, and
    // AC-30.d does not restrict jaq-std features, so no assertion on `log` here.
    assert!(!line("serde_json").contains("arbitrary_precision"));

    // Member crates take the new crates from the workspace table only.
    for entry in fs::read_dir(repo_root().join("crates")).unwrap() {
        let manifest = entry.unwrap().path().join("Cargo.toml");
        let Ok(text) = fs::read_to_string(&manifest) else {
            continue;
        };
        for l in text.lines() {
            for dep in NEW_RUST_DEPS {
                if l.trim_start().starts_with(dep) && l.contains('=') {
                    assert!(
                        l.contains("workspace = true") || l.contains(".workspace"),
                        "{}: {l}",
                        manifest.display()
                    );
                }
            }
        }
    }

    let pkg: Value =
        serde_json::from_slice(&fs::read(crate_dir().join("../ui/package.json")).unwrap()).unwrap();
    let prior_deps: BTreeSet<&str> = [
        "@codemirror/autocomplete",
        "@codemirror/commands",
        "@codemirror/lang-html",
        "@codemirror/lang-javascript",
        "@codemirror/lang-json",
        "@codemirror/lang-xml",
        "@codemirror/language",
        "@codemirror/lint",
        "@codemirror/search",
        "@codemirror/state",
        "@codemirror/view",
        "@fluent/bundle",
        // Added later (M4R icons).
        "@lucide/svelte",
        "@fluent/langneg",
        "@lezer/highlight",
        "@tauri-apps/api",
        "@tauri-apps/plugin-dialog",
        "codemirror",
        "lossless-json",
        "svelte",
        // Added later (M7A D54: GraphQL editor, loaded by dynamic import only).
        "graphql",
        "cm6-graphql",
        // Added later (M9A D9: spec editor YAML mode).
        "@codemirror/lang-yaml",
    ]
    .into_iter()
    .collect();
    let prior_dev: BTreeSet<&str> = [
        "@sveltejs/vite-plugin-svelte",
        "@tauri-apps/cli",
        "@testing-library/svelte",
        "jsdom",
        "svelte-check",
        "typescript",
        "vite",
        "vitest",
    ]
    .into_iter()
    .collect();
    let names = |section: &str| -> BTreeSet<String> {
        pkg[section].as_object().unwrap().keys().cloned().collect()
    };
    let added = |section: &str, prior: &BTreeSet<&str>| -> BTreeSet<String> {
        names(section)
            .into_iter()
            .filter(|n| !prior.contains(n.as_str()))
            .collect()
    };
    assert_eq!(
        added("dependencies", &prior_deps),
        BTreeSet::from(["dompurify".to_string(), "marked".to_string()])
    );
    assert_eq!(
        added("devDependencies", &prior_dev),
        BTreeSet::from(["axe-core".to_string()])
    );
    for (section, name) in [
        ("dependencies", "marked"),
        ("dependencies", "dompurify"),
        ("devDependencies", "axe-core"),
    ] {
        let v = pkg[section][name].as_str().unwrap();
        assert!(
            v.split('.').count() == 3
                && v.split('.')
                    .all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit())),
            "{name} must be pinned exactly, got {v}"
        );
    }
}

// ---------------------------------------------------------------- earlier suites intact

/// `(file, test count, assertion count)` of the earlier Rust acceptance suites when this phase began.
const PRIOR_RUST_SUITES: &[(&str, usize, usize)] = &[
    ("crates/engine/tests/acceptance_m1/engine.rs", 69, 192),
    ("crates/engine/tests/acceptance_m1/http.rs", 11, 30),
    ("crates/engine/tests/acceptance_m1/i18n.rs", 10, 32),
    ("crates/engine/tests/acceptance_m1/import.rs", 25, 45),
    ("crates/engine/tests/acceptance_m1/layering.rs", 3, 8),
    ("crates/engine/tests/acceptance_m1/model.rs", 13, 46),
    ("crates/engine/tests/acceptance_m1/perf.rs", 2, 7),
    ("crates/engine/tests/acceptance_m1/workspace.rs", 5, 20),
    ("app/src-tauri/tests/acceptance_m1/main.rs", 10, 35),
    ("app/src-tauri/tests/acceptance_m1b/main.rs", 21, 60),
];

fn count(text: &str, pattern: &[&str]) -> usize {
    pattern.iter().map(|p| text.matches(p).count()).sum()
}

#[test]
fn earlier_rust_acceptance_suites_keep_every_test_and_assertion() {
    for (file, tests, asserts) in PRIOR_RUST_SUITES {
        let text = fs::read_to_string(repo_root().join(file)).unwrap();
        let t = count(&text, &["#[test]", "#[tokio::test"]);
        let a = count(
            &text,
            &["assert!(", "assert_eq!(", "assert_ne!(", "assert_matches!("],
        );
        assert!(t >= *tests, "{file}: {t} tests < {tests}");
        assert!(a >= *asserts, "{file}: {a} assertions < {asserts}");
    }
}
