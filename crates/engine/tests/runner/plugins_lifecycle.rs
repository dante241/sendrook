//! Plugin preview, install, approval, enabling and removal (M11B).
//! Approval, enabling and grants of an installed plugin, its removal to the trash,
//! and the themes a plugin provides while it is enabled.
//!
//! | Clause  | Test |
//! |---------|------|
//! | AC-09.a | `ac09_a_approve_enables_with_the_given_grants` |
//! | AC-09.b | `ac09_b_grants_for_permissions_not_asked_for_are_dropped` |
//! | AC-09.c | `ac09_c_disable_keeps_grants_and_enable_restores` |
//! | AC-09.d | `ac09_d_set_grants_keeps_the_status` |
//! | AC-09.e | `ac09_e_enable_needs_approval_and_unknown_ids_fail` |
//! | D4      | `d4_dont_enable_disables_with_no_grants` |
//! | AC-30.b | `ac30_b_settings_set_keeps_the_plugin_rows` |
//! | AC-10.a | `ac10_a_remove_moves_the_folder_to_the_trash` |
//! | AC-10.b | `ac10_b_remove_theme_plugin_in_use_resets_color_theme` |
//! | AC-10.c | `ac10_c_remove_unknown_id_fails` |
//! | AC-10.d | `ac10_d_remove_with_folder_gone_only_drops_the_row` |
//! | AC-29.a | `ac29_a_new_plugin_theme_is_not_listed` |
//! | AC-29.b | `ac29_b_approved_plugin_theme_is_listed_and_selectable` |
//! | AC-29.c | `ac29_c_disable_hides_the_theme_and_keeps_color_theme` |
//! | AC-29.d | `ac29_d_enabled_plugin_theme_is_there_right_after_restart` |
//! | AC-29.e | `ac29_e_bad_theme_in_manifest_is_refused` |

use std::collections::BTreeMap;
use std::fs;

use sendrook_engine::{Engine, EngineError};
use sendrook_model::{
    Diagnostic, PluginGrants, PluginInfo, PluginStatus, SettingsSnapshot, ThemeSource,
};
use serde_json::{Value, json};

use crate::plugins_support::{ALL, M};

/// `__URL__` of fixture `auth_http` (never called here).
const HTTP_VARS: &[(&str, &str)] = &[("__URL__", "http://127.0.0.1:9/never")];
const AURORA: &str = "plugin:aurora-themes:aurora";
const DEFAULT: &str = "builtin:sendrook-default";

const NET_SECRETS: PluginGrants = PluginGrants {
    network: true,
    variables: false,
    secrets: true,
};

/// Code and args of an engine error.
fn err(e: EngineError) -> (String, BTreeMap<String, String>) {
    (e.code().to_string(), e.args())
}

fn args(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

/// Whether `ws` has a warning `code` whose args include every pair.
fn has(ws: &[Diagnostic], code: &str, pairs: &[(&str, &str)]) -> bool {
    ws.iter().any(|w| {
        w.code == code
            && pairs
                .iter()
                .all(|(k, v)| w.args.get(*k).map(String::as_str) == Some(*v))
    })
}

/// The catalog row of plugin `id`.
async fn info(engine: &Engine, id: &str) -> Option<PluginInfo> {
    let catalog = engine.plugins().await.unwrap();
    catalog.plugins.into_iter().find(|p| p.manifest.id == id)
}

/// Status and grants of plugin `id` in the catalog.
async fn state(engine: &Engine, id: &str) -> (PluginStatus, PluginGrants) {
    let row = info(engine, id).await.unwrap();
    (row.installed.status, row.installed.grants)
}

async fn theme_ids(engine: &Engine) -> Vec<String> {
    let catalog = engine.themes().await.unwrap();
    catalog.themes.into_iter().map(|t| t.id).collect()
}

/// Ids of the plugin rows in `settings.json`.
fn settings_ids(m: &M) -> Vec<String> {
    let json: Value =
        serde_json::from_slice(&fs::read(m.base.join("cfg/settings.json")).unwrap()).unwrap();
    match json.get("plugins").and_then(Value::as_array) {
        Some(rows) => rows
            .iter()
            .map(|row| row["id"].as_str().unwrap().to_owned())
            .collect(),
        None => Vec::new(),
    }
}

/// Sets the `color_theme` setting.
fn select(engine: &Engine, id: Option<&str>) -> SettingsSnapshot {
    let snap = engine.user_settings_snapshot();
    let mut settings = snap.settings;
    settings.color_theme = id.map(str::to_owned);
    engine
        .set_user_settings_checked(settings, snap.revision)
        .unwrap()
}

/// Installs `<tmp>/in/<file>.wasm` of fixture `name` (status `new`, not approved).
async fn install_new(m: &M, name: &str, file: &str, vars: &[(&str, &str)]) {
    let path = m.wasm(name, file, vars);
    let info = m.engine.plugin_install(path, false).await.unwrap();
    assert_eq!(info.installed.status, PluginStatus::New);
}

/// Machine M with `aurora-themes` installed and then approved.
async fn approved_aurora() -> M {
    let m = M::new();
    install_new(&m, "theme_only", "aurora", &[]).await;
    m.engine.plugin_approve("aurora-themes", ALL).await.unwrap();
    m
}

#[tokio::test(flavor = "multi_thread")]
async fn ac09_a_approve_enables_with_the_given_grants() {
    let m = M::new();
    install_new(&m, "auth_http", "auth_http", HTTP_VARS).await;
    let info = m
        .engine
        .plugin_approve("auth-http", NET_SECRETS)
        .await
        .unwrap();
    // AC-09.a: approve → status `enabled`.
    assert_eq!(info.installed.status, PluginStatus::Enabled);
    // AC-09.a: grants exactly as given.
    assert_eq!(info.installed.grants, NET_SECRETS);
    // AC-09.a: the catalog records the same status and grants.
    let expected = (PluginStatus::Enabled, NET_SECRETS);
    assert_eq!(state(&m.engine, "auth-http").await, expected);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac09_b_grants_for_permissions_not_asked_for_are_dropped() {
    let m = M::new();
    install_new(&m, "auth_const", "auth_const", &[]).await;

    let info = m.engine.plugin_approve("auth-const", ALL).await.unwrap();
    // AC-09.b: approve with every flag → enabled, grants all false (nothing asked).
    assert_eq!(info.installed.status, PluginStatus::Enabled);
    assert_eq!(info.installed.grants, PluginGrants::default());

    let info = m.engine.plugin_set_grants("auth-const", ALL).await.unwrap();
    // AC-09 (grants always false for `auth-const`): set_grants drops them too.
    assert_eq!(info.installed.grants, PluginGrants::default());
    // AC-09.b: the catalog records grants all false.
    let expected = (PluginStatus::Enabled, PluginGrants::default());
    assert_eq!(state(&m.engine, "auth-const").await, expected);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac09_c_disable_keeps_grants_and_enable_restores() {
    let m = M::new();
    install_new(&m, "auth_http", "auth_http", HTTP_VARS).await;
    m.engine
        .plugin_approve("auth-http", NET_SECRETS)
        .await
        .unwrap();

    let info = m
        .engine
        .plugin_set_enabled("auth-http", false)
        .await
        .unwrap();
    // AC-09.c: set_enabled(false) → `disabled`.
    assert_eq!(info.installed.status, PluginStatus::Disabled);
    // AC-09.c: grants kept.
    assert_eq!(info.installed.grants, NET_SECRETS);
    // AC-09.c: the catalog records `disabled` with the grants kept.
    let expected = (PluginStatus::Disabled, NET_SECRETS);
    assert_eq!(state(&m.engine, "auth-http").await, expected);

    let info = m
        .engine
        .plugin_set_enabled("auth-http", true)
        .await
        .unwrap();
    // AC-09.c: set_enabled(true) from `disabled` → `enabled`.
    assert_eq!(info.installed.status, PluginStatus::Enabled);
    assert_eq!(info.installed.grants, NET_SECRETS);
    // AC-09.c: the catalog records `enabled`.
    let expected = (PluginStatus::Enabled, NET_SECRETS);
    assert_eq!(state(&m.engine, "auth-http").await, expected);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac09_d_set_grants_keeps_the_status() {
    let m = M::new();
    install_new(&m, "auth_http", "auth_http", HTTP_VARS).await;
    m.engine.plugin_approve("auth-http", ALL).await.unwrap();
    let vars_only = PluginGrants {
        network: false,
        variables: true,
        secrets: false,
    };
    let info = m
        .engine
        .plugin_set_grants("auth-http", vars_only)
        .await
        .unwrap();
    // AC-09.d: status kept.
    assert_eq!(info.installed.status, PluginStatus::Enabled);
    // AC-09.d: grants changed to the given flags.
    assert_eq!(info.installed.grants, vars_only);
    // AC-09.d: the catalog records the same.
    let expected = (PluginStatus::Enabled, vars_only);
    assert_eq!(state(&m.engine, "auth-http").await, expected);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac09_e_enable_needs_approval_and_unknown_ids_fail() {
    let m = M::new();
    install_new(&m, "auth_http", "auth_http", HTTP_VARS).await;
    let e = m
        .engine
        .plugin_set_enabled("auth-http", true)
        .await
        .unwrap_err();
    // AC-09.e: set_enabled(true) while `new` → `plugin.approval_required {plugin}`.
    let expected = (
        "plugin.approval_required".to_owned(),
        args(&[("plugin", "auth-http")]),
    );
    assert_eq!(err(e), expected);
    // AC-09.e: status stays `new`.
    let (status, _) = state(&m.engine, "auth-http").await;
    assert_eq!(status, PluginStatus::New);

    let unknown = ("plugin.not_installed".to_owned(), args(&[("plugin", "zz")]));
    // AC-09.e: plugin_approve("zz", …) → `plugin.not_installed {plugin:"zz"}`.
    let e = m.engine.plugin_approve("zz", ALL).await.unwrap_err();
    assert_eq!(err(e), unknown);
    // AC-09 (unknown id): set_enabled and set_grants fail the same way.
    let e = m.engine.plugin_set_enabled("zz", false).await.unwrap_err();
    assert_eq!(err(e), unknown);
    let e = m.engine.plugin_set_grants("zz", ALL).await.unwrap_err();
    assert_eq!(err(e), unknown);
}

#[tokio::test(flavor = "multi_thread")]
async fn d4_dont_enable_disables_with_no_grants() {
    let m = M::new();
    install_new(&m, "auth_http", "auth_http", HTTP_VARS).await;
    m.engine
        .plugin_set_grants("auth-http", NET_SECRETS)
        .await
        .unwrap();

    let info = m
        .engine
        .plugin_set_enabled("auth-http", false)
        .await
        .unwrap();
    // D4 (Don't Enable): a `new` plugin becomes `disabled` with no grants.
    assert_eq!(info.installed.status, PluginStatus::Disabled);
    assert_eq!(info.installed.grants, PluginGrants::default());
    let expected = (PluginStatus::Disabled, PluginGrants::default());
    assert_eq!(state(&m.engine, "auth-http").await, expected);

    // Enabling it afterwards runs it with no permissions.
    let info = m
        .engine
        .plugin_set_enabled("auth-http", true)
        .await
        .unwrap();
    assert_eq!(info.installed.status, PluginStatus::Enabled);
    assert_eq!(info.installed.grants, PluginGrants::default());
    let expected = (PluginStatus::Enabled, PluginGrants::default());
    assert_eq!(state(&m.engine, "auth-http").await, expected);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac30_b_settings_set_keeps_the_plugin_rows() {
    let m = M::new();
    install_new(&m, "auth_http", "auth_http", HTTP_VARS).await;
    let snap = m.engine.user_settings_snapshot();
    let mut settings = snap.settings;
    settings.plugins[0].status = PluginStatus::Enabled;
    settings.plugins[0].grants = ALL;
    settings.editor_font_size += 1;
    let saved = m
        .engine
        .set_user_settings_checked(settings, snap.revision)
        .unwrap();
    // The other settings change, the plugin rows stay as the plugin_* methods left them.
    let row = &saved.settings.plugins[0];
    assert_eq!(
        (row.status.clone(), row.grants),
        (PluginStatus::New, PluginGrants::default())
    );
    let row = &m.engine.user_settings().plugins[0];
    assert_eq!(
        (row.status.clone(), row.grants),
        (PluginStatus::New, PluginGrants::default())
    );
    let expected = (PluginStatus::New, PluginGrants::default());
    assert_eq!(state(&m.engine, "auth-http").await, expected);
    // AC-30.b: the file on disk keeps the row `new` too.
    assert_eq!(settings_ids(&m), ["auth-http"]);
    let json: Value =
        serde_json::from_slice(&fs::read(m.base.join("cfg/settings.json")).unwrap()).unwrap();
    assert_eq!(json["plugins"][0]["status"], "new");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac10_a_remove_moves_the_folder_to_the_trash() {
    let m = M::new();
    install_new(&m, "auth_const", "auth_const", &[]).await;
    m.engine.plugin_approve("auth-const", ALL).await.unwrap();
    let dir = m.store().join("auth-const");
    assert!(dir.is_dir());

    let removed = m.engine.plugin_remove("auth-const").await.unwrap();
    // AC-10.a: `PluginRemoved {warnings: [], settings: null}`.
    assert_eq!(removed.warnings, []);
    assert_eq!(removed.settings, None);
    // AC-10.a: the bin got `<cfg>/plugins/auth-const`.
    assert_eq!(*m.bin.got.lock().unwrap(), [m.store().join("auth-const")]);
    // AC-10.a: the folder left the store.
    assert!(!dir.exists());
    // AC-10.a: `plugins()` no longer lists it.
    assert!(info(&m.engine, "auth-const").await.is_none());
    // AC-10.a: `settings.json` has no row for it.
    assert!(!settings_ids(&m).contains(&"auth-const".to_owned()));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac10_b_remove_theme_plugin_in_use_resets_color_theme() {
    let m = approved_aurora().await;
    let selected = select(&m.engine, Some(AURORA));
    assert_eq!(m.engine.active_theme().info.id, AURORA);

    let removed = m.engine.plugin_remove("aurora-themes").await.unwrap();
    // AC-10 (folder to the trash): the bin got `<cfg>/plugins/aurora-themes`.
    assert_eq!(
        *m.bin.got.lock().unwrap(),
        [m.store().join("aurora-themes")]
    );
    // AC-10.b: `themes()` no longer has Aurora.
    assert!(!theme_ids(&m.engine).await.contains(&AURORA.to_owned()));
    // AC-10.b: `color_theme` is `None`.
    assert_eq!(m.engine.user_settings().color_theme, None);
    // AC-10.b: `PluginRemoved.settings` = the new snapshot (revision up by one).
    let snap = removed.settings.unwrap();
    assert_eq!(snap.revision, selected.revision + 1);
    assert_eq!(snap.settings.color_theme, None);
    assert_eq!(snap.settings, m.engine.user_settings());
    // AC-10.b: active = Sendrook Default.
    assert_eq!(m.engine.active_theme().info.id, DEFAULT);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac10_c_remove_unknown_id_fails() {
    let m = M::new();
    let e = m.engine.plugin_remove("zz").await.unwrap_err();
    // AC-10.c: plugin_remove("zz") → `plugin.not_installed {plugin:"zz"}`.
    let expected = ("plugin.not_installed".to_owned(), args(&[("plugin", "zz")]));
    assert_eq!(err(e), expected);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac10_d_remove_with_folder_gone_only_drops_the_row() {
    let m = M::new();
    install_new(&m, "auth_const", "auth_const", &[]).await;
    fs::remove_dir_all(m.store().join("auth-const")).unwrap();
    let engine = m.restart();

    // AC-10.d: no error.
    engine.plugin_remove("auth-const").await.unwrap();
    // AC-10.d: the bin got nothing.
    assert!(m.bin.got.lock().unwrap().is_empty());
    // AC-10.d: the settings row is dropped.
    assert!(!settings_ids(&m).contains(&"auth-const".to_owned()));
    assert!(info(&engine, "auth-const").await.is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac29_a_new_plugin_theme_is_not_listed() {
    let m = M::new();
    install_new(&m, "theme_only", "aurora", &[]).await;
    // AC-29.a: installed (`new`) → `themes()` has no `plugin:aurora-themes:aurora`.
    assert!(!theme_ids(&m.engine).await.contains(&AURORA.to_owned()));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac29_b_approved_plugin_theme_is_listed_and_selectable() {
    let m = M::new();
    install_new(&m, "theme_only", "aurora", &[]).await;
    m.engine
        .plugin_approve("aurora-themes", PluginGrants::default())
        .await
        .unwrap();

    let catalog = m.engine.themes().await.unwrap();
    // AC-29.b: approved → `themes()` has id `plugin:aurora-themes:aurora`.
    let theme = catalog.themes.iter().find(|t| t.id == AURORA).unwrap();
    // AC-29.b: name "Aurora".
    assert_eq!(theme.name, "Aurora");
    // AC-29.b: source `Plugin {plugin_id: "aurora-themes"}`.
    let source = ThemeSource::Plugin {
        plugin_id: "aurora-themes".to_owned(),
    };
    assert_eq!(theme.source, source);
    // AC-29.b: dark true.
    assert!(theme.dark);

    select(&m.engine, Some(AURORA));
    // AC-29.b: selecting it makes `active_theme().info.id` that id.
    assert_eq!(m.engine.active_theme().info.id, AURORA);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac29_c_disable_hides_the_theme_and_keeps_color_theme() {
    let m = approved_aurora().await;
    select(&m.engine, Some(AURORA));
    assert_eq!(m.engine.active_theme().info.id, AURORA);

    m.engine
        .plugin_set_enabled("aurora-themes", false)
        .await
        .unwrap();
    let catalog = m.engine.themes().await.unwrap();
    // AC-29.c: disabled → Aurora is gone from `themes()`.
    assert!(!catalog.themes.iter().any(|t| t.id == AURORA));
    // AC-29.c: active = Sendrook Default.
    assert_eq!(m.engine.active_theme().info.id, DEFAULT);
    assert_eq!(catalog.active.info.id, DEFAULT);
    // AC-29.c: `themes().warnings` has `color_theme.missing {id}`.
    let w = &catalog.warnings;
    assert!(has(w, "color_theme.missing", &[("id", AURORA)]), "{w:?}");
    // AC-29.c: `color_theme` is still `Some(id)`.
    assert_eq!(
        m.engine.user_settings().color_theme.as_deref(),
        Some(AURORA)
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac29_d_enabled_plugin_theme_is_there_right_after_restart() {
    let m = approved_aurora().await;
    select(&m.engine, Some(AURORA));
    m.engine
        .plugin_set_enabled("aurora-themes", false)
        .await
        .unwrap();
    m.engine
        .plugin_set_enabled("aurora-themes", true)
        .await
        .unwrap();

    let engine = m.restart();
    // AC-29.d: the first `themes()` after `EngineShared::new` (no `plugins()` call
    // yet) has Aurora.
    let catalog = engine.themes().await.unwrap();
    assert!(catalog.themes.iter().any(|t| t.id == AURORA));
    // AC-29.d: active = Aurora.
    assert_eq!(catalog.active.info.id, AURORA);
    assert_eq!(engine.active_theme().info.id, AURORA);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac29_e_bad_theme_in_manifest_is_refused() {
    let m = M::new();
    let manifest = json!({
        "schema": "sendrook.plugin/1",
        "abi": 1,
        "id": "aurora-themes",
        "name": "Aurora Themes",
        "version": "1.0.0",
        "provides": {"themes": [{"schema": "sendrook.theme/1"}]},
        "permissions": {}
    });
    let dir = m.folder("badtheme", &manifest, "theme_only", &[]);
    let e = m.engine.plugin_install(dir, false).await.unwrap_err();
    let (code, args) = err(e);
    // AC-29.e: theme without a name → `plugin.manifest_invalid`.
    assert_eq!(code, "plugin.manifest_invalid");
    // AC-29.e: reason `provides.themes[0]`.
    assert_eq!(
        args.get("reason").map(String::as_str),
        Some("provides.themes[0]")
    );
}
