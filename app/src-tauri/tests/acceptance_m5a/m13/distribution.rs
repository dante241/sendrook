//! Packaging configuration read from disk: bundle targets and metadata, the updater
//! public key, Windows signing kept in a CI-only overlay, the macOS entitlements and
//! ad-hoc hardened signing, the dependency tree of the app, and the repository URL of
//! every workspace package.

use serde_json::{Value, json};

use super::{RELEASE_URL, REPO_URL, b64_decode, b64_encode, json_file, read, run_in_repo};

fn conf() -> Value {
    json_file("tauri.conf.json")
}

fn cargo() -> String {
    std::env::var("CARGO").unwrap_or_else(|_| "cargo".into())
}

fn keys(v: &Value) -> Vec<String> {
    v.as_object()
        .unwrap_or_else(|| panic!("not an object: {v}"))
        .keys()
        .cloned()
        .collect()
}

#[test]
fn ac10_a_bundle_targets_are_the_five() {
    let c = conf();
    assert_eq!(
        c["bundle"]["targets"],
        json!(["app", "dmg", "msi", "appimage", "deb"]),
        "{}",
        c["bundle"]
    );
}

#[test]
fn ac10_b_identifier_kept_and_no_version_key() {
    let c = conf();
    assert_eq!(c["identifier"], "dev.sendrook.app");
    assert!(
        c.get("version").is_none(),
        "tauri.conf.json pins a version: {}",
        c["version"]
    );
}

#[test]
fn ac10_c_updater_artifacts_and_minisign_public_key() {
    let c = conf();
    assert_eq!(c["bundle"]["createUpdaterArtifacts"], true);
    assert_eq!(c["plugins"]["updater"]["endpoints"], json!([RELEASE_URL]));
    let pubkey = c["plugins"]["updater"]["pubkey"]
        .as_str()
        .expect("plugins.updater.pubkey");
    let text = String::from_utf8(b64_decode(pubkey)).expect("pubkey is base64 of text");
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    assert_eq!(lines.len(), 2, "{text}");
    assert!(lines[0].starts_with("untrusted comment:"), "{text}");
    let key = b64_decode(lines[1].trim());
    assert_eq!(key.len(), 42, "{text}");
    assert_eq!(&key[..2], b"Ed", "{text}");
}

fn is_uuid(s: &str) -> bool {
    let parts: Vec<&str> = s.split('-').collect();
    parts.iter().map(|p| p.len()).collect::<Vec<_>>() == [8, 4, 4, 4, 12]
        && parts
            .iter()
            .all(|p| p.chars().all(|c| c.is_ascii_hexdigit()))
}

#[test]
fn ac10_d_wix_upgrade_code_and_signing_only_in_overlay() {
    let c = conf();
    let code = c["bundle"]["windows"]["wix"]["upgradeCode"]
        .as_str()
        .expect("bundle.windows.wix.upgradeCode");
    assert!(is_uuid(code), "{code}");
    let base = read("tauri.conf.json");
    for k in ["signCommand", "certificateThumbprint"] {
        assert!(!base.contains(k), "base config has {k}");
    }
    let overlay = json_file("tauri.windows-sign.json");
    assert_eq!(keys(&overlay), ["bundle"], "{overlay}");
    assert_eq!(keys(&overlay["bundle"]), ["windows"], "{overlay}");
    assert!(
        overlay["bundle"]["windows"]
            .get("certificateThumbprint")
            .is_some(),
        "{overlay}"
    );
}

#[test]
fn ac10_e_bundle_metadata() {
    let b = &conf()["bundle"];
    for k in [
        "publisher",
        "homepage",
        "category",
        "shortDescription",
        "copyright",
    ] {
        let v = b[k].as_str().unwrap_or_default();
        assert!(!v.trim().is_empty(), "bundle.{k} missing: {b}");
    }
    assert_eq!(b["homepage"], REPO_URL);
}

#[test]
fn ac10_f_app_tree_has_no_native_tls_stacks() {
    let (code, out, errs) = run_in_repo(
        &cargo(),
        &[
            "tree",
            "--offline",
            "-p",
            "sendrook-app",
            "--target",
            "all",
            "-e",
            "normal,build",
            "--prefix",
            "none",
        ],
    );
    assert_eq!(code, 0, "cargo tree failed: {errs}");
    assert!(
        out.lines().any(|l| l.starts_with("tauri-plugin-updater ")),
        "tauri-plugin-updater not in the app tree"
    );
    for banned in ["aws-lc-rs", "aws-lc-sys", "openssl-sys", "native-tls"] {
        let hit = out
            .lines()
            .find(|l| l.split_whitespace().next() == Some(banned));
        assert!(hit.is_none(), "{banned} in the app tree: {hit:?}");
    }
}

#[test]
fn ac10_g_no_tracked_minisign_secret_key() {
    let marker = concat!("untrusted comment: ", "rsign encrypted secret key");
    let encoded = b64_encode(marker.as_bytes());
    for needle in [marker.to_string(), encoded] {
        let (code, out, errs) = run_in_repo("git", &["grep", "-l", "-I", "-F", "-e", &needle]);
        assert_eq!(
            code, 1,
            "tracked files hold a secret key ({needle}): {out}{errs}"
        );
    }
    let (_, files, _) = run_in_repo("git", &["ls-files", "*.key"]);
    assert!(files.trim().is_empty(), "tracked *.key files: {files}");
}

/// `<key>…</key>` followed by its value element, in a flat plist dict.
fn plist_entries(text: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(i) = rest.find("<key>") {
        let after = &rest[i + 5..];
        let end = after.find("</key>").expect("unterminated <key>");
        let key = after[..end].trim().to_string();
        let tail = after[end + 6..].trim_start();
        let value_end = tail.find('>').map(|j| j + 1).unwrap_or(tail.len());
        out.push((key, tail[..value_end].to_string()));
        rest = &after[end..];
    }
    out
}

#[test]
fn ac11_a_entitlements_are_exactly_the_two_jit_keys() {
    let text = read("Entitlements.plist");
    let entries = plist_entries(&text);
    let mut names: Vec<&str> = entries.iter().map(|(k, _)| k.as_str()).collect();
    names.sort();
    assert_eq!(
        names,
        [
            "com.apple.security.cs.allow-jit",
            "com.apple.security.cs.allow-unsigned-executable-memory",
        ],
        "{text}"
    );
    for (k, v) in &entries {
        assert_eq!(v, "<true/>", "{k} is not true");
    }
    assert!(!text.contains("com.apple.security.app-sandbox"));
    if cfg!(target_os = "macos") {
        let (code, out, errs) =
            run_in_repo("plutil", &["-lint", "app/src-tauri/Entitlements.plist"]);
        assert_eq!(code, 0, "plutil -lint: {out}{errs}");
    }
}

#[test]
fn ac11_b_macos_bundle_signs_ad_hoc_hardened_with_entitlements() {
    let c = conf();
    let mac = &c["bundle"]["macOS"];
    assert_eq!(mac["signingIdentity"], "-", "{mac}");
    assert_eq!(mac["hardenedRuntime"], true, "{mac}");
    assert_eq!(mac["entitlements"], "./Entitlements.plist", "{mac}");
}

#[test]
fn ac11_b_windows_of_both_configs_unchanged() {
    let base = conf();
    assert_eq!(
        base["app"]["windows"],
        json!([{
            "label": "main",
            "title": "Sendrook",
            "width": 1280,
            "height": 800,
            "minWidth": 800,
            "minHeight": 500,
            "visible": false
        }])
    );
    assert_eq!(base["app"]["macOSPrivateApi"], true);
    let mac = json_file("tauri.macos.conf.json");
    assert_eq!(
        mac["app"]["windows"],
        json!([{
            "label": "main",
            "title": "Sendrook",
            "width": 1280,
            "height": 800,
            "minWidth": 800,
            "minHeight": 500,
            "decorations": true,
            "titleBarStyle": "Overlay",
            "hiddenTitle": true,
            "trafficLightPosition": { "x": 21, "y": 21 },
            "transparent": true,
            "backgroundColor": "#00000000",
            "windowEffects": {
                "effects": ["sidebar"],
                "state": "followsWindowActiveState"
            },
            "visible": false
        }])
    );
}

#[test]
fn ac15_a_every_package_points_at_the_repository() {
    let (code, out, errs) = run_in_repo(
        &cargo(),
        &[
            "metadata",
            "--offline",
            "--no-deps",
            "--format-version",
            "1",
        ],
    );
    assert_eq!(code, 0, "cargo metadata failed: {errs}");
    let meta: Value = serde_json::from_str(&out).unwrap();
    let packages = meta["packages"].as_array().unwrap();
    assert!(packages.len() > 10, "{} packages", packages.len());
    for p in packages {
        let name = p["name"].as_str().unwrap();
        assert_eq!(p["repository"], REPO_URL, "{name}");
        let home = p["homepage"].as_str().unwrap_or_default();
        assert!(!home.trim().is_empty(), "{name} has no homepage");
        let manifest = std::fs::read_to_string(p["manifest_path"].as_str().unwrap()).unwrap();
        assert!(
            manifest.contains("homepage.workspace = true"),
            "{name} manifest lacks homepage.workspace = true"
        );
    }
}

#[test]
fn ac15_b_old_repository_url_is_gone() {
    let old = concat!("github.com/", "sendrook/sendrook");
    let (code, out, errs) = run_in_repo("git", &["grep", "-n", "-F", old, "--", ".", ":!agents/"]);
    assert_eq!(code, 1, "old URL still tracked:\n{out}{errs}");
}
