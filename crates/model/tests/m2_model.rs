//! M2 model + dependency contract (T1): shortcuts, descriptions, window-local state, deps.
#![allow(clippy::disallowed_methods)]

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;

use sendrook_model::{
    Auth, Body, CREATE_FORMAT_VERSION, CURRENT_FORMAT_VERSION, Extra, Id, LocalState, Pane,
    Request, RequestKind, RequestSettings, ShortcutBinding, UserSettings, from_yaml, to_yaml,
};
use serde_json::{Value, json};

#[cfg(feature = "gen")]
#[path = "m2_model/ids.rs"]
mod ids;

#[path = "m2_model/protocol_api.rs"]
mod protocol_api;

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn request(description: &str) -> Request {
    Request {
        id: Id::new(),
        name: "Lấy người dùng".into(),
        kind: RequestKind::Http,
        method: "GET".into(),
        url: "https://example.com/users".into(),
        params: vec![],
        path_params: vec![],
        headers: vec![],
        disabled_auto_headers: vec![],
        body: Body::None,
        realtime: None,
        grpc: None,
        mcp: None,
        graphql_ws: None,
        socketio: None,
        mqtt: None,
        soap: None,
        auth: Auth::Inherit,
        settings: RequestSettings::default(),
        description: description.into(),
        extra: Extra::new(),
        scripts: Default::default(),
        assertions: vec![],
    }
}

fn top_level_keys(yaml: &str) -> BTreeSet<String> {
    let v: Value = from_yaml(yaml).unwrap();
    v.as_object().unwrap().keys().cloned().collect()
}

// ---- AC-04: shortcuts in settings.json ----

#[test]
fn ac04_a_missing_shortcuts_loads_empty_and_is_not_written() {
    let s: UserSettings = serde_json::from_str(r#"{"theme":"Dark"}"#).unwrap();
    assert!(s.shortcuts.is_empty());

    let out = serde_json::to_value(&s).unwrap();
    assert!(
        out.get("shortcuts").is_none(),
        "empty shortcuts map must not be written: {out}"
    );
    let default_out = serde_json::to_value(UserSettings::default()).unwrap();
    assert!(default_out.get("shortcuts").is_none());
}

#[test]
fn ac04_b_shortcuts_round_trip_keeps_unknown_command_ids() {
    let input = json!({"shortcuts":{"palette":[{"key":"p","code":"KeyP","mod_key":true,"alt":false,"shift":true}],"future-cmd":[]}});
    let s: UserSettings = serde_json::from_value(input.clone()).unwrap();

    let palette: &Vec<ShortcutBinding> = &s.shortcuts["palette"];
    assert_eq!(palette.len(), 1);
    let b = &palette[0];
    assert_eq!(b.key, "p");
    assert_eq!(b.code.as_deref(), Some("KeyP"));
    assert!(b.mod_key);
    assert!(!b.alt);
    assert!(b.shift);
    assert!(s.shortcuts["future-cmd"].is_empty());

    let out = serde_json::to_value(&s).unwrap();
    assert_eq!(out["shortcuts"], input["shortcuts"]);

    let again: UserSettings = serde_json::from_value(out.clone()).unwrap();
    assert_eq!(serde_json::to_value(&again).unwrap(), out);
}

// ---- AC-15: Request.description (model serde) ----

#[test]
fn ac15_a_empty_description_writes_no_key() {
    let yaml = to_yaml(&request("")).unwrap();
    assert!(
        !top_level_keys(&yaml).contains("description"),
        "empty description must not be written:\n{yaml}"
    );
}

#[test]
fn ac15_a_multiline_description_is_block_scalar_and_byte_stable() {
    let r = request("# T\n\nDòng 2");
    let first = to_yaml(&r).unwrap();
    assert!(
        first.contains("description: |"),
        "multi-line description must be a `|` block:\n{first}"
    );
    let back: Request = from_yaml(&first).unwrap();
    assert_eq!(back.description, "# T\n\nDòng 2");
    assert_eq!(back, r);
    let second = to_yaml(&back).unwrap();
    assert_eq!(first, second, "load → save must not change a byte");
}

#[test]
fn ac15_b_legacy_description_moves_from_extra_to_typed_field() {
    let id = Id::new();
    let legacy = format!(
        "id: {id}\nname: Legacy\nmethod: GET\nurl: https://example.com\ndescription: Mô tả cũ\nx-custom: keep me\n"
    );
    let r: Request = from_yaml(&legacy).unwrap();
    assert_eq!(r.description, "Mô tả cũ");
    assert!(!r.extra.contains_key("description"));
    assert_eq!(r.extra.get("x-custom"), Some(&json!("keep me")));

    let out = to_yaml(&r).unwrap();
    assert_eq!(
        out.lines()
            .filter(|l| l.starts_with("description:"))
            .count(),
        1,
        "description must be written exactly once:\n{out}"
    );
    assert!(
        out.contains("x-custom: keep me"),
        "unknown field lost:\n{out}"
    );
    let back: Request = from_yaml(&out).unwrap();
    assert_eq!(back, r);
}

// ---- AC-29: per-window local state ----

fn legacy_local(id: Id, env: Id) -> String {
    format!(
        "open_tabs:\n- id: {id}\n  pinned: true\nactive_tab: {id}\nactive_env: {env}\nx-future: 7\n"
    )
}

#[test]
fn ac29_a_migrate_legacy_moves_tabs_into_main_window() {
    let r1 = Id::new();
    let mut local: LocalState = from_yaml(&legacy_local(r1, Id::new())).unwrap();
    local.migrate_legacy();

    let main = &local.windows["main"];
    assert_eq!(main.tabs.len(), 1);
    assert_eq!(main.tabs[0].tab_id, r1.to_string());
    assert_eq!(main.tabs[0].request_id, r1);
    assert!(main.tabs[0].pinned);
    assert_eq!(main.active_tab.as_deref(), Some(r1.to_string().as_str()));
}

#[test]
fn ac29_a_first_write_after_migration_drops_legacy_keys_keeps_unknown() {
    let r1 = Id::new();
    let mut local: LocalState = from_yaml(&legacy_local(r1, Id::new())).unwrap();
    local.migrate_legacy();

    let out = to_yaml(&local).unwrap();
    let keys = top_level_keys(&out);
    assert!(keys.contains("windows"), "must write `windows:`:\n{out}");
    assert!(!keys.contains("open_tabs"), "legacy open_tabs left:\n{out}");
    assert!(
        !keys.contains("active_tab"),
        "legacy active_tab left:\n{out}"
    );
    assert!(keys.contains("x-future"), "unknown field lost:\n{out}");

    let back: LocalState = from_yaml(&out).unwrap();
    let main = &back.windows["main"];
    assert_eq!(main.tabs[0].request_id, r1);
    assert_eq!(main.active_tab.as_deref(), Some(r1.to_string().as_str()));
}

#[test]
fn ac29_d_active_env_stays_at_local_state_level() {
    let r1 = Id::new();
    let env = Id::new();
    let mut local: LocalState = from_yaml(&legacy_local(r1, env)).unwrap();
    local.migrate_legacy();
    assert_eq!(local.active_env, Some(env));

    let out = to_yaml(&local).unwrap();
    let v: Value = from_yaml(&out).unwrap();
    assert_eq!(v["active_env"], json!(env.to_string()));
    for (label, w) in v["windows"].as_object().unwrap() {
        assert!(
            w.get("active_env").is_none(),
            "active_env must not be inside windows.{label}:\n{out}"
        );
    }
}

#[test]
fn ac29_window_and_tab_unknown_fields_survive_and_unknown_pane_degrades() {
    let r1 = Id::new();
    let yaml = format!(
        "windows:\n  main:\n    tabs:\n    - tab_id: t1\n      request_id: {r1}\n      pinned: false\n      x-tab: 1\n    focused_pane: tertiary\n    x-window: 2\n"
    );
    let local: LocalState = from_yaml(&yaml).unwrap();
    let main = &local.windows["main"];
    assert_eq!(main.focused_pane, Pane::default());
    assert_eq!(main.tabs[0].request_id, r1);

    let v: Value = from_yaml(&to_yaml(&local).unwrap()).unwrap();
    assert_eq!(v["windows"]["main"]["x-window"], json!(2));
    assert_eq!(v["windows"]["main"]["tabs"][0]["x-tab"], json!(1));
}

// ---- Format constants (D36) ----

#[test]
fn format_versions_read_current_create_one() {
    // The newest request kinds need 10; plugin auth (M11B) needs the newest version, 11.
    assert_eq!(RequestKind::Mqtt.min_format_version(), Some(10));
    assert_eq!(CURRENT_FORMAT_VERSION, 11);
    assert_eq!(CREATE_FORMAT_VERSION, 1);
}

// ---- AC-30.d: dependency contract ----

/// Pre-M2 baseline commit for the "only these deps are new" checks.
const PRE_M2_REV: &str = "4737ed17ab";

/// File content at the baseline commit; `None` when the path did not exist then.
fn git_show_opt(path: &str) -> Option<String> {
    let out = Command::new("git")
        .args(["show", &format!("{PRE_M2_REV}:{path}")])
        .current_dir(repo_root())
        .output()
        .unwrap();
    out.status
        .success()
        .then(|| String::from_utf8(out.stdout).unwrap())
}

fn git_show(path: &str) -> String {
    git_show_opt(path).unwrap_or_else(|| panic!("git show {PRE_M2_REV}:{path} failed"))
}

/// Splits `s` on `sep` occurring outside TOML string literals.
fn split_outside_strings(s: &str, sep: char) -> Vec<String> {
    let mut parts = vec![String::new()];
    let mut quote: Option<char> = None;
    let mut escaped = false;
    for c in s.chars() {
        match quote {
            Some(q) => {
                if escaped {
                    escaped = false;
                } else if c == '\\' && q == '"' {
                    escaped = true;
                } else if c == q {
                    quote = None;
                }
            }
            None if c == '"' || c == '\'' => quote = Some(c),
            None if c == sep => {
                parts.push(String::new());
                continue;
            }
            None => {}
        }
        parts.last_mut().unwrap().push(c);
    }
    parts
}

fn unquote(s: &str) -> String {
    s.trim().trim_matches(['"', '\'']).to_string()
}

/// Net `{[` minus `}]` outside strings (multi-line inline tables / arrays).
fn bracket_delta(s: &str) -> i32 {
    let mut depth = 0;
    let mut quote: Option<char> = None;
    let mut escaped = false;
    for c in s.chars() {
        match quote {
            Some(q) => {
                if escaped {
                    escaped = false;
                } else if c == '\\' && q == '"' {
                    escaped = true;
                } else if c == q {
                    quote = None;
                }
            }
            None => match c {
                '"' | '\'' => quote = Some(c),
                '{' | '[' => depth += 1,
                '}' | ']' => depth -= 1,
                _ => {}
            },
        }
    }
    depth
}

/// `(dependency table, dependency name)`.
type DepKey = (String, String);

/// Dependency declarations of every table accepted by `is_dep_table`, keyed by
/// `(table, name)`; the value is the declaration with whitespace removed (inline
/// table, multi-line inline table, dotted keys like `workspace=true`, or the
/// comma-joined body of a `[<table>.<name>]` sub-table).
fn dep_decls(text: &str, is_dep_table: fn(&[String]) -> bool) -> BTreeMap<DepKey, String> {
    fn append(out: &mut BTreeMap<DepKey, String>, key: &DepKey, part: &str) {
        let e = out.entry(key.clone()).or_default();
        if !e.is_empty() && !part.is_empty() {
            e.push(',');
        }
        e.push_str(part);
    }
    let mut out: BTreeMap<DepKey, String> = BTreeMap::new();
    let mut table: Option<String> = None;
    let mut sub: Option<DepKey> = None;
    let mut current: Option<DepKey> = None;
    let mut depth = 0;
    for raw in text.lines() {
        let line = split_outside_strings(raw, '#').swap_remove(0);
        let t: String = line.split_whitespace().collect();
        if depth > 0 {
            depth += bracket_delta(&t);
            if let Some(k) = &current {
                out.get_mut(k).unwrap().push_str(&t);
            }
            continue;
        }
        if t.is_empty() {
            continue;
        }
        if t.starts_with('[') {
            let header = t.trim_start_matches('[').trim_end_matches(']');
            let path: Vec<String> = split_outside_strings(header, '.')
                .iter()
                .map(|p| unquote(p))
                .collect();
            table = None;
            sub = None;
            if is_dep_table(&path) {
                table = Some(path.join("."));
            } else if path.len() > 1 && is_dep_table(&path[..path.len() - 1]) {
                let k = (
                    path[..path.len() - 1].join("."),
                    path[path.len() - 1].clone(),
                );
                append(&mut out, &k, "");
                sub = Some(k);
            }
            continue;
        }
        if let Some(k) = &sub {
            append(&mut out, k, &t);
            continue;
        }
        let Some(tbl) = &table else { continue };
        let kv = split_outside_strings(&t, '=');
        if kv.len() < 2 {
            continue;
        }
        let value = kv[1..].join("=");
        let key_path = split_outside_strings(&kv[0], '.');
        let decl = if key_path.len() > 1 {
            format!("{}={value}", key_path[1..].join("."))
        } else {
            value.clone()
        };
        let k = (tbl.clone(), unquote(&key_path[0]));
        append(&mut out, &k, &decl);
        depth = bracket_delta(&value);
        current = Some(k);
    }
    out
}

fn is_workspace_deps(path: &[String]) -> bool {
    path == ["workspace", "dependencies"]
}

fn is_member_deps(path: &[String]) -> bool {
    let last = path.last().map(String::as_str);
    matches!(
        last,
        Some("dependencies" | "dev-dependencies" | "build-dependencies")
    ) && (path.len() == 1 || (path.len() == 3 && path[0] == "target"))
}

fn workspace_deps(text: &str) -> BTreeMap<String, String> {
    dep_decls(text, is_workspace_deps)
        .into_iter()
        .map(|((_, name), decl)| (name, decl))
        .collect()
}

const M2_RUST_DEPS: [&str; 5] = [
    "serde_json_path",
    "jaq-core",
    "jaq-std",
    "jaq-json",
    "similar",
];

/// Added by M3 (env-vars): the template crate and the engine's dynamic/dotenv sources.
const M3_RUST_DEPS: [&str; 4] = ["sendrook-template", "uuid", "fastrand", "dotenvy"];

/// Added by M3B (auth, secrets, cookies, network).
const M3B_RUST_DEPS: [&str; 11] = [
    "sendrook-auth",
    "age",
    "apple-native-keyring-store",
    "cookie_store",
    "keyring-core",
    "md-5",
    "p12-keystore",
    "proxy-watch",
    "ring",
    "windows-native-keyring-store",
    "zbus-secret-service-keyring-store",
];

/// Added by M4R (UI redesign): delete to the OS Trash.
const M4R_RUST_DEPS: [&str; 1] = ["trash"];

/// Added by request history: the SQLite history store crate and its driver.
const HISTORY_RUST_DEPS: [&str; 2] = ["rusqlite", "sendrook-storage"];

/// Added by interop: `libc` to open import files without following links (unix).
const INTEROP_RUST_DEPS: [&str; 1] = ["libc"];

/// Added by scripts: the script runtime crate and its QuickJS binding.
const SCRIPT_RUST_DEPS: [&str; 2] = ["rquickjs", "sendrook-script"];

/// Added by the collection runner: reading CSV data files.
const RUNNER_RUST_DEPS: [&str; 1] = ["csv"];

/// Added by no-code assertions: JSON Schema validation, used by the engine only.
const ASSERTION_RUST_DEPS: [&str; 1] = ["boon"];

/// Added by automation: local-time cron schedules and the desktop notification plugin.
const AUTOMATION_RUST_DEPS: [&str; 3] = ["chrono", "croner", "tauri-plugin-notification"];

/// Added by request kinds: the WebSocket protocol crate and its sink/stream helpers.
const PROTOCOL_RUST_DEPS: [&str; 2] = ["futures-util", "tokio-tungstenite"];

/// Added by gRPC and MCP requests: the two client crates and the gRPC stack.
const RPC_RUST_DEPS: [&str; 9] = [
    "sendrook-grpc",
    "sendrook-mcp",
    "tonic",
    "tonic-reflection",
    "prost",
    "prost-types",
    "prost-reflect",
    "protox",
    "tower",
];

/// Added by MQTT and SOAP requests: the MQTT packet codec, the XML parser and the
/// SOAP crate.
const MQTT_SOAP_RUST_DEPS: [&str; 3] = ["rumqttc", "quick-xml", "sendrook-soap"];

/// Added by OpenAPI spec design: the YAML event parser (positions) and the spec crate.
const SPEC_RUST_DEPS: [&str; 2] = ["granit-parser", "sendrook-spec"];

/// Added by source control: the Git reader and the Git crate.
const GIT_RUST_DEPS: [&str; 2] = ["gix", "sendrook-git"];

/// Added by WASM plugins: the sandbox, the module reader, the text-format
/// compiler of the test fixtures, the plugin crate and `tracing` (engine dev-dep: the
/// tests capture its events to prove no secret is logged, AC-19.c).
const PLUGIN_RUST_DEPS: [&str; 5] = [
    "wasmtime",
    "wasmparser",
    "wat",
    "sendrook-plugin",
    "tracing",
];

/// Added by the architecture restructure: the test fixtures crate, the crate that
/// spawns child processes, the OS seams crate, the load test crate, the mock server
/// crate, the monitors crate, the reports crate, the assistant crate and the MQTT
/// protocol crate.
const M12R_RUST_DEPS: [&str; 9] = [
    "sendrook-test-support",
    "sendrook-process",
    "sendrook-platform",
    "sendrook-load",
    "sendrook-mock",
    "sendrook-monitor",
    "sendrook-report",
    "sendrook-ai",
    "sendrook-proto-mqtt",
];

/// Added by the local MCP server: the server crate.
const M12B_RUST_DEPS: [&str; 1] = ["sendrook-mcp-server"];

/// Added by app updates: the updater plugin and the minisign signing/verifying pair.
const UPDATER_RUST_DEPS: [&str; 3] = ["minisign", "minisign-verify", "tauri-plugin-updater"];

/// Added for Windows paths: `canonicalize` without the `\\?\` verbatim prefix that
/// git, node and path comparisons do not take.
const PATH_RUST_DEPS: [&str; 1] = ["dunce"];

#[test]
fn ac30_d_dep_parser_handles_toml_forms() {
    let text = r#"
[workspace]
members = ["a"]

[workspace.dependencies]
plain = "1" # trailing comment with = and [
"quoted-name" = { version = "2", features = ["x"] }
multi = { version = "3", features = [
  "a",
  "b",
] }
dotted.version = "4"

[workspace.dependencies.sub-table]
version = "5"
default-features = false

[dependencies]
member-ws = { workspace = true }
member-dotted.workspace = true

[dev-dependencies.member-sub]
version = "6"

[target.'cfg(unix)'.build-dependencies]
member-target = "7"

[features]
not-a-dep = []
"#;
    let ws = workspace_deps(text);
    let expected = BTreeMap::from([
        ("plain".to_string(), "\"1\"".to_string()),
        (
            "quoted-name".to_string(),
            "{version=\"2\",features=[\"x\"]}".to_string(),
        ),
        (
            "multi".to_string(),
            "{version=\"3\",features=[\"a\",\"b\",]}".to_string(),
        ),
        ("dotted".to_string(), "version=\"4\"".to_string()),
        (
            "sub-table".to_string(),
            "version=\"5\",default-features=false".to_string(),
        ),
    ]);
    assert_eq!(ws, expected);

    let members: BTreeMap<String, String> = dep_decls(text, is_member_deps)
        .into_iter()
        .map(|((table, name), decl)| (format!("{table}/{name}"), decl))
        .collect();
    let expected = BTreeMap::from([
        (
            "dependencies/member-ws".to_string(),
            "{workspace=true}".to_string(),
        ),
        (
            "dependencies/member-dotted".to_string(),
            "workspace=true".to_string(),
        ),
        (
            "dev-dependencies/member-sub".to_string(),
            "version=\"6\"".to_string(),
        ),
        (
            "target.cfg(unix).build-dependencies/member-target".to_string(),
            "\"7\"".to_string(),
        ),
    ]);
    assert_eq!(members, expected);
}

#[test]
fn ac30_d_new_rust_deps_are_exactly_the_m2_set_in_workspace_dependencies() {
    let now = workspace_deps(&std::fs::read_to_string(repo_root().join("Cargo.toml")).unwrap());
    let pre = workspace_deps(&git_show("Cargo.toml"));
    assert!(
        pre.contains_key("serde_json"),
        "baseline parse failed: {pre:?}"
    );
    let added: BTreeSet<&str> = now
        .keys()
        .filter(|k| !pre.contains_key(*k))
        .map(String::as_str)
        .collect();
    let expected: BTreeSet<&str> = M2_RUST_DEPS
        .into_iter()
        .chain(M3_RUST_DEPS)
        .chain(M3B_RUST_DEPS)
        .chain(M4R_RUST_DEPS)
        .chain(HISTORY_RUST_DEPS)
        .chain(INTEROP_RUST_DEPS)
        .chain(SCRIPT_RUST_DEPS)
        .chain(RUNNER_RUST_DEPS)
        .chain(ASSERTION_RUST_DEPS)
        .chain(AUTOMATION_RUST_DEPS)
        .chain(PROTOCOL_RUST_DEPS)
        .chain(RPC_RUST_DEPS)
        .chain(MQTT_SOAP_RUST_DEPS)
        .chain(SPEC_RUST_DEPS)
        .chain(GIT_RUST_DEPS)
        .chain(PLUGIN_RUST_DEPS)
        .chain(M12R_RUST_DEPS)
        .chain(M12B_RUST_DEPS)
        .chain(UPDATER_RUST_DEPS)
        .chain(PATH_RUST_DEPS)
        .collect();
    assert_eq!(added, expected);
}

/// Member manifests: `crates/*/Cargo.toml` and `app/src-tauri/Cargo.toml`.
fn member_manifests() -> Vec<String> {
    let mut paths: Vec<String> = std::fs::read_dir(repo_root().join("crates"))
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .map(|dir| format!("crates/{dir}/Cargo.toml"))
        .filter(|p| repo_root().join(p).is_file())
        .collect();
    paths.push("app/src-tauri/Cargo.toml".to_string());
    paths.sort();
    paths
}

/// Names of every dependency the member manifests at `PRE_M2_REV` declared.
fn pre_m2_member_dep_names(manifests: &[String]) -> BTreeSet<String> {
    manifests
        .iter()
        .filter_map(|path| git_show_opt(path))
        .flat_map(|text| {
            dep_decls(&text, is_member_deps)
                .into_keys()
                .map(|(_, name)| name)
        })
        .collect()
}

#[test]
fn ac30_d_member_manifests_declare_no_new_crate_outside_workspace_dependencies() {
    let manifests = member_manifests();
    assert!(manifests.contains(&"crates/model/Cargo.toml".to_string()));
    let root_now =
        workspace_deps(&std::fs::read_to_string(repo_root().join("Cargo.toml")).unwrap());
    let root_pre = workspace_deps(&git_show("Cargo.toml"));
    let pre_members = pre_m2_member_dep_names(&manifests);
    assert!(
        pre_members.contains("serde_json"),
        "baseline member parse failed: {pre_members:?}"
    );
    for path in &manifests {
        let now = dep_decls(
            &std::fs::read_to_string(repo_root().join(path)).unwrap(),
            is_member_deps,
        );
        for ((table, name), decl) in &now {
            // Path deps are workspace crates, not third-party dependencies.
            if decl.contains("path=") {
                continue;
            }
            // sendrook-grpc names `miette` (already in the lock through protox) for parser line/column.
            if path == "crates/grpc/Cargo.toml" && name == "miette" {
                continue;
            }
            let known = root_pre.contains_key(name)
                || root_now.contains_key(name)
                || pre_members.contains(name);
            assert!(
                known,
                "{path}: [{table}] declares new crate `{name}` directly; new dependencies \
                 must be declared in the root [workspace.dependencies]"
            );
            if M2_RUST_DEPS.contains(&name.as_str()) {
                assert!(
                    decl.contains("workspace=true"),
                    "{path}: M2 dependency `{name}` must inherit the root declaration \
                     (`workspace = true`), got {decl:?}"
                );
            }
        }
    }
}

/// Resolved feature set of `package` across the workspace (`cargo metadata`);
/// `None` when no member depends on it.
fn resolved_features(package: &str) -> Option<BTreeSet<String>> {
    let out = Command::new(env!("CARGO"))
        .args(["metadata", "--format-version", "1"])
        .current_dir(repo_root())
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "cargo metadata failed:\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let meta: Value = serde_json::from_slice(&out.stdout).unwrap();
    let ids: BTreeSet<&str> = meta["packages"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|p| p["name"] == package)
        .map(|p| p["id"].as_str().unwrap())
        .collect();
    let nodes: Vec<&Value> = meta["resolve"]["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|n| ids.contains(n["id"].as_str().unwrap()))
        .collect();
    if nodes.is_empty() {
        return None;
    }
    Some(
        nodes
            .iter()
            .flat_map(|n| n["features"].as_array().unwrap())
            .map(|f| f.as_str().unwrap().to_string())
            .collect(),
    )
}

#[test]
fn ac30_d_serde_json_resolves_without_arbitrary_precision() {
    let features = resolved_features("serde_json").expect("serde_json must be resolved");
    assert!(
        !features.contains("arbitrary_precision"),
        "serde_json must not enable arbitrary_precision (D33): {features:?}"
    );
}

fn is_exact_version(v: &str) -> bool {
    let core = v.split(['-', '+']).next().unwrap_or("");
    let parts: Vec<&str> = core.split('.').collect();
    parts.len() == 3
        && parts
            .iter()
            .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
}

fn npm_names(pkg: &Value, field: &str) -> BTreeSet<String> {
    pkg[field]
        .as_object()
        .map(|m| m.keys().cloned().collect())
        .unwrap_or_default()
}

/// npm dependencies added by M4R (UI redesign, AC-05.a/D5): the icon set.
const M4R_NPM_DEPS: [&str; 1] = ["@lucide/svelte"];

/// npm dependencies added by request kinds: the GraphQL schema library and its editor mode.
const PROTOCOL_NPM_DEPS: [&str; 2] = ["cm6-graphql", "graphql"];

/// npm dependencies added by the spec editor: its YAML editor mode.
const SPEC_NPM_DEPS: [&str; 1] = ["@codemirror/lang-yaml"];

#[test]
fn ac30_d_new_npm_deps_are_exact_and_exactly_the_m2_set() {
    let text = std::fs::read_to_string(repo_root().join("app/ui/package.json")).unwrap();
    let now: Value = serde_json::from_str(&text).unwrap();
    let pre: Value = serde_json::from_str(&git_show("app/ui/package.json")).unwrap();
    let lock_text = std::fs::read_to_string(repo_root().join("app/ui/pnpm-lock.yaml")).unwrap();
    let lock: Value = from_yaml(&lock_text).unwrap();
    let importer = &lock["importers"]["."];
    assert!(importer.is_object(), "pnpm-lock.yaml has no `.` importer");

    for (field, expected) in [
        (
            "dependencies",
            BTreeSet::from(["dompurify", "marked"])
                .into_iter()
                .chain(M4R_NPM_DEPS)
                .chain(PROTOCOL_NPM_DEPS)
                .chain(SPEC_NPM_DEPS)
                .collect::<BTreeSet<_>>(),
        ),
        ("devDependencies", BTreeSet::from(["axe-core"])),
        ("optionalDependencies", BTreeSet::new()),
        ("peerDependencies", BTreeSet::new()),
    ] {
        let (now_names, pre_names) = (npm_names(&now, field), npm_names(&pre, field));
        let added: BTreeSet<&str> = now_names
            .difference(&pre_names)
            .map(String::as_str)
            .collect();
        assert_eq!(added, expected, "new {field}");
        for name in expected {
            let v = now[field][name].as_str().unwrap();
            assert!(
                is_exact_version(v),
                "{field}.{name} must pin an exact version, got {v:?}"
            );
            // The lockfile must be regenerated for the pinned version.
            let locked = &importer[field][name];
            assert_eq!(
                locked["specifier"].as_str(),
                Some(v),
                "pnpm-lock.yaml {field}.{name} specifier"
            );
            let resolved = locked["version"].as_str().unwrap_or_default();
            assert!(
                resolved == v || resolved.starts_with(&format!("{v}(")),
                "pnpm-lock.yaml {field}.{name} resolves {resolved:?}, expected {v:?}"
            );
        }
    }
}

#[test]
fn ac30_d_cargo_deny_licenses_bans_passes() {
    let out = Command::new(env!("CARGO"))
        .args(["deny", "check", "licenses", "bans"])
        .current_dir(repo_root())
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "cargo deny check licenses bans failed:\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
}
