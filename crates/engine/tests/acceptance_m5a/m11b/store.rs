//! The plugin store and lifecycle on machine M: preview, install from a file or a
//! folder, replacing (`replaces`, `widens`), changes outside the app seen at restart,
//! approve / enable / grants, remove (trash, settings row, plugin theme in use) and an
//! engine without a settings folder.
//!
//! | Clause | Test |
//! |---|---|
//! | AC-06.a | `ac06_a_preview_reads_without_touching_the_store` |
//! | AC-06.b | `ac06_b_install_writes_store_and_settings` |
//! | AC-06.c | `ac06_c_install_runs_no_guest_code` |
//! | AC-06.d | `ac06_d_install_again_without_replace_is_refused` |
//! | AC-06.e | `ac06_e_unsafe_missing_large_and_wasi_sources_change_nothing` |
//! | AC-07.a | `ac07_a_folder_install_plugin_json_wins` |
//! | AC-07.b | `ac07_b_other_folder_files_are_not_copied` |
//! | AC-07.c | `ac07_c_incomplete_or_linked_folders_are_refused` |
//! | AC-08.a | `ac08_a_narrower_replacement_keeps_status_and_grants` |
//! | AC-08.b | `ac08_b_wider_replacements_ask_again` |
//! | AC-08.c | `ac08_c_changed_module_on_disk_asks_again_at_restart` |
//! | AC-08.d | `ac08_d_missing_store_folder_is_a_warning_at_restart` |
//! | AC-09.a | `ac09_a_approve_sets_the_given_grants` |
//! | AC-09.b | `ac09_b_grants_never_exceed_what_is_requested` |
//! | AC-09.c | `ac09_c_disable_and_enable_keep_grants` |
//! | AC-09.d | `ac09_d_set_grants_keeps_status` |
//! | AC-09.e | `ac09_e_enable_needs_approval_and_unknown_ids_fail` |
//! | AC-10.a | `ac10_a_remove_trashes_the_folder_and_drops_the_row` |
//! | AC-10.b | `ac10_b_removing_the_theme_in_use_resets_the_colour_theme` |
//! | AC-10.c | `ac10_c_remove_unknown_id_fails` |
//! | AC-10.d | `ac10_d_remove_with_store_folder_gone_drops_the_row_only` |
//! | AC-11.a | `ac11_a_storeless_catalog_is_empty_with_default_limits` |
//! | AC-11.b | `ac11_b_storeless_install_fails_preview_works` |

use std::fs;
use std::time::Instant;

use sendrook_model::{PluginCatalog, PluginInfo, PluginLimitsInfo, PluginReplaces, PluginStatus};
#[cfg(unix)]
use sendrook_test_support::plugin_wasm;
use serde_json::{Value, json};

use super::support::*;

const URL: &str = "http://127.0.0.1:9/echo";

fn url() -> [(&'static str, &'static str); 1] {
    [("__URL__", URL)]
}

fn row<'a>(c: &'a PluginCatalog, id: &str) -> Option<&'a PluginInfo> {
    c.plugins.iter().find(|p| p.installed.id == id)
}

/// The auth-http manifest with `edit` applied and version `2.0.0`.
fn auth_http_manifest(edit: impl FnOnce(&mut Value)) -> Value {
    let mut v = manifest_of("auth_http", &url());
    v["version"] = json!("2.0.0");
    edit(&mut v);
    v
}

// ---------------------------------------------------------------- AC-06

#[tokio::test]
async fn ac06_a_preview_reads_without_touching_the_store() {
    let m = M::new();
    let path = m.wasm("auth_const", "auth_const", &[]);
    let p = must(m.engine.plugin_preview(path).await);
    assert_eq!(p.manifest.id, "auth-const");
    assert_eq!(p.file, "auth_const.wasm");
    assert_eq!(p.sha256.len(), 64);
    assert!(
        p.sha256
            .chars()
            .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c)),
        "{}",
        p.sha256
    );
    assert_eq!(p.requested, NONE);
    assert_eq!(p.replaces, None);
    assert!(p.warnings.is_empty(), "{:?}", p.warnings);
    assert!(!m.store().exists(), "preview created the store");
}

#[tokio::test]
async fn ac06_b_install_writes_store_and_settings() {
    let m = M::new();
    let path = m.wasm("auth_const", "auth_const", &[]);
    let preview = must(m.engine.plugin_preview(path.clone()).await);
    let info = must(m.engine.plugin_install(path.clone(), false).await);
    assert_eq!(info.installed.status, PluginStatus::New);
    assert_eq!(info.installed.grants, NONE);
    assert_eq!(
        info.installed.source,
        dunce::canonicalize(&path).unwrap().to_string_lossy()
    );
    assert_eq!(info.installed.sha256, preview.sha256);
    let dir = m.store().join("auth-const");
    let manifest = sendrook_engine::plugins::embedded_manifest(&fs::read(&path).unwrap())
        .unwrap()
        .unwrap();
    assert_eq!(fs::read(dir.join("plugin.json")).unwrap(), manifest);
    assert_eq!(
        fs::read(dir.join("plugin.wasm")).unwrap(),
        fs::read(&path).unwrap()
    );
    assert!(
        m.settings_row("auth-const").is_some(),
        "{}",
        m.settings_json()
    );
    assert!(!names(&m.store()).contains(&".auth-const.tmp".to_owned()));
}

#[tokio::test]
async fn ac06_c_install_runs_no_guest_code() {
    let m = M::new();
    let path = m.wasm("loop", "loop", &[]);
    let started = Instant::now();
    let info = must(m.engine.plugin_install(path, false).await);
    assert!(
        started.elapsed().as_millis() < 1000,
        "{:?}",
        started.elapsed()
    );
    assert_eq!(info.manifest.id, "loop");
}

#[tokio::test]
async fn ac06_d_install_again_without_replace_is_refused() {
    let m = M::new();
    let path = m.wasm("auth_const", "auth_const", &[]);
    must(m.engine.plugin_install(path.clone(), false).await);
    let before = m.snapshot();
    let (code, a) = fail(m.engine.plugin_install(path, false).await);
    assert_eq!(
        (code.as_str(), a),
        ("plugin.exists", args(&[("plugin", "auth-const")]))
    );
    assert_eq!(m.snapshot(), before);
}

#[cfg(unix)]
#[tokio::test]
async fn ac06_e_unsafe_missing_large_and_wasi_sources_change_nothing() {
    let m = M::new();
    let real = m.wasm("auth_const", "auth_const", &[]);
    let before = m.snapshot();

    let link = m.base.join("in/link.wasm");
    std::os::unix::fs::symlink(&real, &link).unwrap();
    let (code, a) = fail(m.engine.plugin_install(link.clone(), false).await);
    assert_eq!(code, "plugin.path_unsafe");
    assert_eq!(a["path"], link.to_string_lossy());
    assert_eq!(m.snapshot(), before);

    let plain = m.input("plain.wasm", wat::parse_str("(module)").unwrap());
    let (code, a) = fail(m.engine.plugin_install(plain, false).await);
    assert_eq!(
        (code.as_str(), a),
        ("plugin.manifest_missing", args(&[("file", "plain.wasm")]))
    );
    assert_eq!(m.snapshot(), before);

    let big = m.input("big.wasm", vec![0u8; 16_777_217]);
    let (code, a) = fail(m.engine.plugin_install(big, false).await);
    assert_eq!(code, "plugin.too_large");
    assert_eq!(a["file"], "big.wasm");
    assert_eq!(a["bytes"], "16777217");
    assert_eq!(a["max"], "16777216");
    assert_eq!(m.snapshot(), before);

    let wasi = m.wasm("wasi", "wasi", &[]);
    let (code, _) = fail(m.engine.plugin_install(wasi, false).await);
    assert_eq!(code, "plugin.import_unknown");
    assert_eq!(m.snapshot(), before);
}

// ---------------------------------------------------------------- AC-07

fn cg_manifest() -> Value {
    let mut v = manifest_of("auth_const", &[]);
    v["id"] = json!("cg-auth");
    v
}

#[tokio::test]
async fn ac07_a_folder_install_plugin_json_wins() {
    let m = M::new();
    let dir = m.folder("cg", &cg_manifest(), "auth_const", &[]);
    let info = must(m.engine.plugin_install(dir, false).await);
    assert_eq!(info.manifest.id, "cg-auth");
    assert_eq!(info.installed.id, "cg-auth");
    assert_eq!(info.file, "cg");
    assert_eq!(
        names(&m.store().join("cg-auth")),
        ["plugin.json", "plugin.wasm"]
    );
    assert!(!m.store().join("auth-const").exists());
}

#[tokio::test]
async fn ac07_b_other_folder_files_are_not_copied() {
    let m = M::new();
    let dir = m.folder("cg", &cg_manifest(), "auth_const", &[]);
    fs::write(dir.join("notes.txt"), "notes").unwrap();
    fs::create_dir_all(dir.join("themes")).unwrap();
    fs::write(dir.join("themes/x.json"), "{}").unwrap();
    must(m.engine.plugin_install(dir, false).await);
    assert_eq!(
        names(&m.store().join("cg-auth")),
        ["plugin.json", "plugin.wasm"]
    );
}

#[cfg(unix)]
#[tokio::test]
async fn ac07_c_incomplete_or_linked_folders_are_refused() {
    let m = M::new();
    let bare = m.base.join("in/bare");
    fs::create_dir_all(&bare).unwrap();
    fs::write(
        bare.join("plugin.wasm"),
        wat::parse_str("(module)").unwrap(),
    )
    .unwrap();
    let (code, a) = fail(m.engine.plugin_install(bare, false).await);
    assert_eq!(
        (code.as_str(), a),
        ("plugin.manifest_missing", args(&[("file", "plugin.json")]))
    );

    let only_json = m.base.join("in/only-json");
    fs::create_dir_all(&only_json).unwrap();
    fs::write(only_json.join("plugin.json"), cg_manifest().to_string()).unwrap();
    let (code, _) = fail(m.engine.plugin_install(only_json, false).await);
    assert_eq!(code, "plugin.invalid_module");

    let linked = m.base.join("in/linked");
    fs::create_dir_all(&linked).unwrap();
    let target = m.input("cg.json", cg_manifest().to_string());
    std::os::unix::fs::symlink(&target, linked.join("plugin.json")).unwrap();
    fs::write(linked.join("plugin.wasm"), plugin_wasm("auth_const", &[])).unwrap();
    let (code, _) = fail(m.engine.plugin_install(linked, false).await);
    assert_eq!(code, "plugin.path_unsafe");
    assert!(!m.store().join("cg-auth").exists());
}

// ---------------------------------------------------------------- AC-08

#[tokio::test]
async fn ac08_a_narrower_replacement_keeps_status_and_grants() {
    let m = M::new();
    let old = m.install("auth_http", "auth_http", &url()).await;
    let v2 = auth_http_manifest(|v| {
        v["permissions"].as_object_mut().unwrap().remove("secrets");
    });
    let dir = m.folder("v2", &v2, "auth_http", &url());
    let p = must(m.engine.plugin_preview(dir.clone()).await);
    assert_eq!(
        p.replaces,
        Some(PluginReplaces {
            id: "auth-http".into(),
            version: old.manifest.version.clone(),
            widens: false,
        })
    );
    let info = must(m.engine.plugin_install(dir, true).await);
    assert_eq!(info.installed.status, PluginStatus::Enabled);
    assert_eq!(info.installed.grants, grants(true, true, false));
}

/// Installs `manifest` over the approved auth-http of `m`; preview and result.
async fn replace(m: &M, dir: &str, manifest: &Value) -> (PluginReplaces, PluginInfo) {
    let path = m.folder(dir, manifest, "auth_http", &url());
    let p = must(m.engine.plugin_preview(path.clone()).await);
    let info = must(m.engine.plugin_install(path, true).await);
    (p.replaces.expect("replaces"), info)
}

/// An edit of a manifest.
type Edit = fn(&mut Value);

#[tokio::test]
async fn ac08_b_wider_replacements_ask_again() {
    let wider: [(&str, Edit); 2] = [
        ("host", |v| {
            v["permissions"]["network"]["hosts"]
                .as_array_mut()
                .unwrap()
                .push(json!("api.example.test"));
        }),
        ("prefix", |v| {
            v["permissions"]["variables"]["prefix"] = json!("probe2");
        }),
    ];
    for (what, edit) in wider {
        let m = M::new();
        let old = m.install("auth_http", "auth_http", &url()).await;
        let (r, info) = replace(&m, what, &auth_http_manifest(edit)).await;
        assert_eq!(r.id, "auth-http", "{what}");
        assert_eq!(r.version, old.manifest.version, "{what}");
        assert!(r.widens, "{what}");
        assert_eq!(info.installed.status, PluginStatus::New, "{what}");
        assert_eq!(info.installed.grants, NONE, "{what}");
    }

    let m = M::new();
    m.install("auth_http", "auth_http", &url()).await;
    let no_secrets = auth_http_manifest(|v| {
        v["permissions"].as_object_mut().unwrap().remove("secrets");
    });
    replace(&m, "base", &no_secrets).await;
    must(m.engine.plugin_approve("auth-http", ALL).await);
    let mut with_secrets = auth_http_manifest(|_| {});
    with_secrets["version"] = json!("3.0.0");
    let (r, info) = replace(&m, "secrets", &with_secrets).await;
    assert_eq!(r.version, "2.0.0");
    assert!(r.widens, "secrets added");
    assert_eq!(info.installed.status, PluginStatus::New);
    assert_eq!(info.installed.grants, NONE);

    let m = M::new();
    m.install("auth_http", "auth_http", &url()).await;
    let reason = auth_http_manifest(|v| {
        v["permissions"]["network"]["reason"] = json!("Another reason");
    });
    let (r, info) = replace(&m, "reason", &reason).await;
    assert!(!r.widens, "a reason only");
    assert_eq!(info.installed.status, PluginStatus::Enabled);
}

#[tokio::test]
async fn ac08_c_changed_module_on_disk_asks_again_at_restart() {
    let m = M::new();
    m.install("auth_http", "auth_http", &url()).await;
    let wasm = m.store().join("auth-http/plugin.wasm");
    let mut bytes = fs::read(&wasm).unwrap();
    let last = bytes.len() - 1;
    bytes[last] ^= 0xff;
    fs::write(&wasm, bytes).unwrap();
    let engine = m.restart();
    let c = must(engine.plugins().await);
    let info = row(&c, "auth-http").expect("auth-http listed");
    assert_eq!(info.installed.status, PluginStatus::New);
    assert_eq!(info.installed.grants, NONE);
    assert!(
        has(&c.warnings, "plugin.changed", &[("plugin", "auth-http")]),
        "{:?}",
        c.warnings
    );
    let saved = m.settings_row("auth-http").unwrap();
    assert_eq!(saved["status"], "new", "{saved}");
    assert_eq!(
        saved["grants"],
        json!({"network": false, "variables": false, "secrets": false})
    );
}

#[tokio::test]
async fn ac08_d_missing_store_folder_is_a_warning_at_restart() {
    let m = M::new();
    m.install("auth_http", "auth_http", &url()).await;
    fs::remove_dir_all(m.store().join("auth-http")).unwrap();
    let engine = m.restart();
    let c = must(engine.plugins().await);
    assert!(
        has(&c.warnings, "plugin.missing", &[("plugin", "auth-http")]),
        "{:?}",
        c.warnings
    );
    assert!(row(&c, "auth-http").is_none());
    assert!(m.settings_row("auth-http").is_some());
}

// ---------------------------------------------------------------- AC-09

#[tokio::test]
async fn ac09_a_approve_sets_the_given_grants() {
    let m = M::new();
    m.install_new("auth_http", "auth_http", &url()).await;
    let g = grants(true, false, true);
    let info = must(m.engine.plugin_approve("auth-http", g).await);
    assert_eq!(info.installed.status, PluginStatus::Enabled);
    assert_eq!(info.installed.grants, g);
}

#[tokio::test]
async fn ac09_b_grants_never_exceed_what_is_requested() {
    let m = M::new();
    m.install_new("auth_const", "auth_const", &[]).await;
    let info = must(m.engine.plugin_approve("auth-const", ALL).await);
    assert_eq!(info.installed.grants, NONE);
}

#[tokio::test]
async fn ac09_c_disable_and_enable_keep_grants() {
    let m = M::new();
    m.install("auth_http", "auth_http", &url()).await;
    let off = must(m.engine.plugin_set_enabled("auth-http", false).await);
    assert_eq!(off.installed.status, PluginStatus::Disabled);
    assert_eq!(off.installed.grants, ALL);
    let on = must(m.engine.plugin_set_enabled("auth-http", true).await);
    assert_eq!(on.installed.status, PluginStatus::Enabled);
    assert_eq!(on.installed.grants, ALL);
}

#[tokio::test]
async fn ac09_d_set_grants_keeps_status() {
    let m = M::new();
    m.install("auth_http", "auth_http", &url()).await;
    let g = grants(false, true, false);
    let info = must(m.engine.plugin_set_grants("auth-http", g).await);
    assert_eq!(info.installed.grants, g);
    assert_eq!(info.installed.status, PluginStatus::Enabled);
}

#[tokio::test]
async fn ac09_e_enable_needs_approval_and_unknown_ids_fail() {
    let m = M::new();
    m.install_new("auth_http", "auth_http", &url()).await;
    let (code, a) = fail(m.engine.plugin_set_enabled("auth-http", true).await);
    assert_eq!(
        (code.as_str(), a),
        ("plugin.approval_required", args(&[("plugin", "auth-http")]))
    );
    let c = m.catalog().await;
    assert_eq!(
        row(&c, "auth-http").unwrap().installed.status,
        PluginStatus::New
    );
    let (code, a) = fail(m.engine.plugin_approve("zz", ALL).await);
    assert_eq!(
        (code.as_str(), a),
        ("plugin.not_installed", args(&[("plugin", "zz")]))
    );
}

// ---------------------------------------------------------------- AC-10

#[tokio::test]
async fn ac10_a_remove_trashes_the_folder_and_drops_the_row() {
    let m = M::new();
    m.install("auth_const", "auth_const", &[]).await;
    let removed = must(m.engine.plugin_remove("auth-const").await);
    assert_eq!(m.bin.paths(), [m.store().join("auth-const")]);
    assert!(!m.store().join("auth-const").exists());
    assert!(row(&m.catalog().await, "auth-const").is_none());
    assert!(m.settings_row("auth-const").is_none());
    assert!(removed.warnings.is_empty(), "{:?}", removed.warnings);
    assert_eq!(removed.settings, None);
}

const AURORA: &str = "plugin:aurora-themes:aurora";
const DEFAULT: &str = "builtin:sendrook-default";

#[tokio::test]
async fn ac10_b_removing_the_theme_in_use_resets_the_colour_theme() {
    let m = M::new();
    m.install("theme_only", "theme_only", &[]).await;
    let snap = m.engine.user_settings_snapshot();
    let mut settings = snap.settings.clone();
    settings.color_theme = Some(AURORA.into());
    let chosen = must(m.engine.set_user_settings_checked(settings, snap.revision));
    assert_eq!(m.engine.active_theme().info.id, AURORA);

    let removed = must(m.engine.plugin_remove("aurora-themes").await);
    let themes = must(m.engine.themes().await);
    assert!(themes.themes.iter().all(|t| t.id != AURORA));
    assert_eq!(m.engine.user_settings_snapshot().settings.color_theme, None);
    let after = removed.settings.expect("PluginRemoved.settings");
    assert!(after.revision > chosen.revision);
    assert_eq!(after.settings.color_theme, None);
    assert_eq!(themes.active.info.id, DEFAULT);
}

#[tokio::test]
async fn ac10_c_remove_unknown_id_fails() {
    let m = M::new();
    let (code, a) = fail(m.engine.plugin_remove("zz").await);
    assert_eq!(
        (code.as_str(), a),
        ("plugin.not_installed", args(&[("plugin", "zz")]))
    );
}

#[tokio::test]
async fn ac10_d_remove_with_store_folder_gone_drops_the_row_only() {
    let mut m = M::new();
    m.install("auth_const", "auth_const", &[]).await;
    fs::remove_dir_all(m.store().join("auth-const")).unwrap();
    m.engine = m.restart();
    must(m.engine.plugin_remove("auth-const").await);
    assert!(m.settings_row("auth-const").is_none());
    assert!(m.bin.paths().is_empty(), "{:?}", m.bin.paths());
}

// ---------------------------------------------------------------- AC-11

#[tokio::test]
async fn ac11_a_storeless_catalog_is_empty_with_default_limits() {
    let c = must(storeless().plugins().await);
    assert_eq!(
        c,
        PluginCatalog {
            plugins: vec![],
            auth_types: vec![],
            functions: vec![],
            limits: PluginLimitsInfo {
                timeout_ms: 5000,
                memory_bytes: 67_108_864,
            },
            warnings: vec![],
        }
    );
}

#[tokio::test]
async fn ac11_b_storeless_install_fails_preview_works() {
    let m = M::new();
    let path = m.wasm("auth_const", "auth_const", &[]);
    let engine = storeless();
    let (code, _) = fail(engine.plugin_install(path.clone(), false).await);
    assert_eq!(code, "plugin.no_store");
    let p = must(engine.plugin_preview(path).await);
    assert_eq!(p.manifest.id, "auth-const");
}
