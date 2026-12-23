//! Packaging and release configuration: `tauri.conf.json`, the Windows signing overlay,
//! the macOS entitlements, the updater dependency and the repository URL of every
//! workspace manifest. Everything is read from files and `cargo metadata`; no network.
//!
//! Not covered here: `cargo deny check licenses bans` and the layering test
//! `ac22b_banned_crates_absent_from_workspace` run in the task's verify commands, and the
//! unchanged window keys of `tauri.conf.json`/`tauri.macos.conf.json` are pinned by
//! `contract.rs`.
#![allow(clippy::disallowed_methods)]

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::process::Command;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use serde_json::{Value, json};

const REPO_URL: &str = "https://github.com/dante241/sendrook";
const UPDATE_ENDPOINT: &str =
    "https://github.com/dante241/sendrook/releases/latest/download/latest.json";
const ALLOW_JIT: &str = "com.apple.security.cs.allow-jit";
const ALLOW_UNSIGNED_MEMORY: &str = "com.apple.security.cs.allow-unsigned-executable-memory";
const APP_SANDBOX: &str = "com.apple.security.app-sandbox";

fn crate_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn workspace_root() -> PathBuf {
    dunce::canonicalize(crate_dir().join("../..")).unwrap()
}

fn read_json(path: &Path) -> Value {
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn conf() -> Value {
    read_json(&crate_dir().join("tauri.conf.json"))
}

fn cargo_metadata(no_deps: bool) -> Value {
    let manifest = workspace_root().join("Cargo.toml");
    let mut cmd = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()));
    cmd.args([
        "metadata",
        "--format-version",
        "1",
        "--offline",
        "--manifest-path",
    ])
    .arg(manifest);
    if no_deps {
        cmd.arg("--no-deps");
    }
    let output = cmd.output().expect("cargo metadata runs");
    assert!(
        output.status.success(),
        "cargo metadata failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).expect("valid json")
}

/// Every key name anywhere in a JSON tree.
fn all_keys(value: &Value, out: &mut BTreeSet<String>) {
    match value {
        Value::Object(map) => {
            for (k, v) in map {
                out.insert(k.clone());
                all_keys(v, out);
            }
        }
        Value::Array(items) => items.iter().for_each(|v| all_keys(v, out)),
        _ => {}
    }
}

fn is_uuid(s: &str) -> bool {
    let parts: Vec<&str> = s.split('-').collect();
    parts.len() == 5
        && parts
            .iter()
            .zip([8, 4, 4, 4, 12])
            .all(|(p, n)| p.len() == n && p.chars().all(|c| c.is_ascii_hexdigit()))
}

fn tracked_files() -> Vec<PathBuf> {
    let root = workspace_root();
    let output = Command::new("git")
        .args(["ls-files", "-z"])
        .current_dir(&root)
        .output()
        .expect("git ls-files runs");
    assert!(output.status.success(), "git ls-files failed");
    output
        .stdout
        .split(|b| *b == 0)
        .filter(|p| !p.is_empty())
        .map(|p| root.join(String::from_utf8_lossy(p).as_ref()))
        .collect()
}

#[test]
fn ac03_a_updater_endpoint_is_the_release_url_only() {
    assert_eq!(
        conf()["plugins"]["updater"]["endpoints"],
        json!([UPDATE_ENDPOINT])
    );
}

#[test]
fn ac10_a_bundle_targets_are_exactly_the_five_formats() {
    let conf = conf();
    assert_eq!(
        conf["bundle"]["targets"],
        json!(["app", "dmg", "msi", "appimage", "deb"])
    );
    let targets = conf["bundle"]["targets"].as_array().unwrap();
    assert!(!targets.contains(&json!("rpm")));
    assert!(!targets.contains(&json!("nsis")));
}

#[test]
fn ac10_b_identifier_kept_and_no_version_key() {
    let conf = conf();
    assert_eq!(conf["identifier"], "dev.sendrook.app");
    assert!(
        conf.get("version").is_none(),
        "the app version comes from Cargo, not tauri.conf.json"
    );
}

#[test]
fn ac10_c_updater_artifacts_on_and_pubkey_is_a_minisign_public_key() {
    let conf = conf();
    assert_eq!(conf["bundle"]["createUpdaterArtifacts"], json!(true));
    let updater = conf["plugins"]["updater"]
        .as_object()
        .expect("plugins.updater");
    let keys: BTreeSet<&str> = updater.keys().map(String::as_str).collect();
    assert_eq!(keys, BTreeSet::from(["endpoints", "pubkey"]));

    let pubkey = updater["pubkey"].as_str().expect("pubkey string");
    let text = String::from_utf8(STANDARD.decode(pubkey.trim()).expect("pubkey is base64"))
        .expect("decoded pubkey is text");
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    assert_eq!(lines.len(), 2, "decoded pubkey: {text:?}");
    assert!(lines[0].starts_with("untrusted comment:"), "{}", lines[0]);
    let raw = STANDARD
        .decode(lines[1].trim())
        .expect("second line is base64");
    assert_eq!(raw.len(), 42);
    assert_eq!(&raw[..2], b"Ed");
}

#[test]
fn ac10_d_upgrade_code_is_a_uuid_and_base_config_has_no_signing_keys() {
    let conf = conf();
    let code = conf["bundle"]["windows"]["wix"]["upgradeCode"]
        .as_str()
        .expect("bundle.windows.wix.upgradeCode");
    assert!(is_uuid(code), "not a UUID: {code}");

    let mut keys = BTreeSet::new();
    all_keys(&conf, &mut keys);
    assert!(!keys.contains("signCommand"));
    assert!(!keys.contains("certificateThumbprint"));
}

#[test]
fn ac10_d_windows_sign_overlay_holds_only_windows_signing_keys() {
    let overlay = read_json(&crate_dir().join("tauri.windows-sign.json"));
    assert_eq!(
        overlay,
        json!({"bundle": {"windows": {
            "certificateThumbprint": "__WINDOWS_CERTIFICATE_THUMBPRINT__",
            "timestampUrl": "http://timestamp.digicert.com",
            "digestAlgorithm": "sha256"
        }}})
    );
}

#[test]
fn ac10_e_bundle_metadata_present() {
    let conf = conf();
    let bundle = &conf["bundle"];
    for key in ["publisher", "category", "shortDescription", "copyright"] {
        let v = bundle[key].as_str().unwrap_or_default();
        assert!(!v.trim().is_empty(), "bundle.{key} missing or empty");
    }
    assert_eq!(bundle["homepage"], REPO_URL);
}

#[test]
fn ac10_f_updater_dependency_is_desktop_only_with_default_tls() {
    let meta = cargo_metadata(true);
    let app = meta["packages"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == "sendrook-app")
        .expect("sendrook-app package");
    let deps: Vec<&Value> = app["dependencies"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|d| d["name"] == "tauri-plugin-updater")
        .collect();
    assert_eq!(deps.len(), 1, "one tauri-plugin-updater entry");
    let dep = deps[0];
    assert_ne!(dep["kind"], "dev");
    assert_ne!(dep["kind"], "build");
    assert_eq!(dep["req"], "^2.14");
    assert_eq!(dep["uses_default_features"], json!(true));
    assert!(
        !dep["features"]
            .as_array()
            .unwrap()
            .iter()
            .any(|f| f.as_str().is_some_and(|f| f.contains("native-tls"))),
        "native-tls must never be enabled"
    );
    let target: String = dep["target"]
        .as_str()
        .expect("desktop target cfg")
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    assert_eq!(
        target,
        r#"cfg(any(target_os="macos",windows,target_os="linux"))"#
    );
}

#[test]
fn ac10_f_app_dependency_tree_has_no_native_tls_stack() {
    // The full resolve covers every target platform.
    let meta = cargo_metadata(false);
    let names: HashMap<&str, (&str, &str)> = meta["packages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| {
            (
                p["id"].as_str().unwrap(),
                (p["name"].as_str().unwrap(), p["version"].as_str().unwrap()),
            )
        })
        .collect();
    let nodes: HashMap<&str, &Value> = meta["resolve"]["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| (n["id"].as_str().unwrap(), n))
        .collect();
    let root = names
        .iter()
        .find(|(_, (name, _))| *name == "sendrook-app")
        .map(|(id, _)| *id)
        .expect("sendrook-app in resolve");

    let mut seen = BTreeSet::new();
    let mut stack = vec![root];
    while let Some(id) = stack.pop() {
        if !seen.insert(id) {
            continue;
        }
        for dep in nodes[id]["deps"].as_array().unwrap() {
            let normal = dep["dep_kinds"]
                .as_array()
                .unwrap()
                .iter()
                .any(|k| k["kind"].is_null() || k["kind"] == "build");
            if normal {
                stack.push(dep["pkg"].as_str().unwrap());
            }
        }
    }
    let reached: Vec<(&str, &str)> = seen.iter().map(|id| names[id]).collect();

    assert!(
        reached.iter().any(|(n, _)| *n == "tauri-plugin-updater"),
        "tauri-plugin-updater in the app tree"
    );

    for banned in ["aws-lc-rs", "openssl-sys", "native-tls"] {
        assert!(
            !reached.iter().any(|(n, _)| *n == banned),
            "{banned} reached from sendrook-app"
        );
    }
}

#[test]
fn ac10_g_no_minisign_secret_key_in_tracked_files() {
    let phrase = ["untrusted comment:", " rsign encrypted", " secret key"].concat();
    let plain = format!("{phrase}\n");
    // A Tauri key file is the base64 of the whole text; its prefix encodes the phrase.
    let whole = plain.len() / 3 * 3;
    let encoded = STANDARD.encode(&plain.as_bytes()[..whole]);
    let needles = [plain.as_bytes(), encoded.as_bytes()];

    let mut hits = Vec::new();
    for path in tracked_files() {
        let Ok(bytes) = std::fs::read(&path) else {
            continue;
        };
        if needles
            .iter()
            .any(|n| bytes.windows(n.len()).any(|w| w == *n))
        {
            hits.push(path.display().to_string());
        }
    }
    assert!(hits.is_empty(), "minisign secret key in: {hits:?}");
}

#[test]
fn ac11_a_entitlements_have_exactly_the_two_jit_keys() {
    let path = crate_dir().join("Entitlements.plist");
    let text = std::fs::read_to_string(&path).expect("Entitlements.plist exists");
    assert!(!text.contains(APP_SANDBOX));

    let keys: Vec<&str> = text
        .split("<key>")
        .skip(1)
        .map(|rest| rest.split("</key>").next().unwrap().trim())
        .collect();
    assert_eq!(keys, [ALLOW_JIT, ALLOW_UNSIGNED_MEMORY]);
    for key in keys {
        let after = text.split(&format!("<key>{key}</key>")).nth(1).unwrap();
        assert!(
            after.trim_start().starts_with("<true/>"),
            "{key} must be true"
        );
    }
}

#[cfg(target_os = "macos")]
#[test]
fn ac11_a_entitlements_pass_plutil() {
    let path = crate_dir().join("Entitlements.plist");
    let lint = Command::new("plutil")
        .arg("-lint")
        .arg(&path)
        .output()
        .unwrap();
    assert!(
        lint.status.success(),
        "{}",
        String::from_utf8_lossy(&lint.stdout)
    );

    let out = Command::new("plutil")
        .args(["-convert", "json", "-o", "-"])
        .arg(&path)
        .output()
        .unwrap();
    assert!(out.status.success());
    let parsed: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(
        parsed,
        json!({ALLOW_JIT: true, ALLOW_UNSIGNED_MEMORY: true})
    );
}

#[test]
fn ac11_b_macos_bundle_signs_ad_hoc_with_hardened_runtime() {
    let conf = conf();
    let mac = conf["bundle"]["macOS"].as_object().expect("bundle.macOS");
    let keys: BTreeSet<&str> = mac.keys().map(String::as_str).collect();
    assert_eq!(
        keys,
        BTreeSet::from([
            "entitlements",
            "hardenedRuntime",
            "minimumSystemVersion",
            "signingIdentity"
        ])
    );
    assert_eq!(mac["signingIdentity"], "-");
    assert_eq!(mac["hardenedRuntime"], json!(true));
    assert_eq!(mac["entitlements"], "./Entitlements.plist");
    assert!(
        mac["minimumSystemVersion"]
            .as_str()
            .is_some_and(|v| !v.is_empty())
    );
    assert!(crate_dir().join("Entitlements.plist").is_file());
}

#[test]
fn ac15_a_every_workspace_package_points_at_the_repo() {
    let meta = cargo_metadata(true);
    let members: BTreeSet<&str> = meta["workspace_members"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m.as_str().unwrap())
        .collect();
    let mut wrong = Vec::new();
    for pkg in meta["packages"].as_array().unwrap() {
        if !members.contains(pkg["id"].as_str().unwrap()) {
            continue;
        }
        if pkg["repository"] != REPO_URL || pkg["homepage"] != REPO_URL {
            wrong.push(format!(
                "{}: repository={} homepage={}",
                pkg["name"], pkg["repository"], pkg["homepage"]
            ));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn ac15_b_old_repo_url_gone_outside_agents() {
    let old = ["github.com/", "sendrook/sendrook"].concat();
    let output = Command::new("git")
        .args(["grep", "-n", "-F", &old, "--", ".", ":!agents/"])
        .current_dir(workspace_root())
        .output()
        .expect("git grep runs");
    // git grep exits 1 when nothing matches.
    assert_eq!(
        output.status.code(),
        Some(1),
        "old URL still present:\n{}",
        String::from_utf8_lossy(&output.stdout)
    );
}

#[test]
fn ac15_c_cli_installs_as_sendrook_binary_with_workspace_version() {
    let meta = cargo_metadata(true);
    let cli = meta["packages"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == "sendrook-cli")
        .expect("sendrook-cli package");
    assert_eq!(cli["version"], "0.1.0");
    assert!(
        cli["targets"]
            .as_array()
            .unwrap()
            .iter()
            .any(|t| t["name"] == "sendrook" && t["kind"] == json!(["bin"])),
        "sendrook-cli builds a `sendrook` binary"
    );
}

#[test]
#[ignore = "builds the CLI in release; run by the cargo-install gate"]
fn ac15_c_cargo_install_locked_prints_version() {
    let root = tempfile::tempdir().unwrap();
    let status = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()))
        .args(["install", "--locked", "--path"])
        .arg(workspace_root().join("crates/cli"))
        .arg("--root")
        .arg(root.path())
        .status()
        .expect("cargo install runs");
    assert!(status.success());
    let bin = root
        .path()
        .join("bin")
        .join(format!("sendrook{}", std::env::consts::EXE_SUFFIX));
    let out = Command::new(bin).arg("--version").output().unwrap();
    assert!(out.status.success());
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).trim(),
        "sendrook 0.1.0"
    );
}
