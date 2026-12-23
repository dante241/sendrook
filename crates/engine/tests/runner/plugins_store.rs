//! The plugin store on disk and its loading at start (M11B).
//! Preview and install from a `.wasm` file or a folder, the order of the install
//! checks, replacing an installed plugin (kept or reset approval), the sha and
//! folder checks at start, and the engine without a settings folder.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use sendrook_engine::plugins::embedded_manifest;
use sendrook_engine::{Engine, EngineError, EngineShared, SharedOptions};
use sendrook_model::{
    Diagnostic, PluginCatalog, PluginGrants, PluginInfo, PluginLimitsInfo, PluginPreview,
    PluginReplaces, PluginStatus,
};
use sendrook_test_support::plugin_wasm;
use serde_json::{Value, json};

use crate::plugins_support::{ALL, M, workspace_w};

/// `__URL__` of fixture `auth_http` (never called here: nothing runs at install).
const HTTP_VARS: &[(&str, &str)] = &[("__URL__", "http://127.0.0.1:9/never")];
const AURORA: &str = "plugin:aurora-themes:aurora";
/// A module with no manifest section.
const BARE_WASM: &[u8] = b"\0asm\x01\0\0\0";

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

fn is_sha256(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// The manifest embedded in fixture `name`, as JSON.
fn manifest(name: &str, vars: &[(&str, &str)]) -> Value {
    let bytes = embedded_manifest(&plugin_wasm(name, vars))
        .unwrap()
        .unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

/// Every file under `dir` (hidden ones too) as `(relative path, bytes)`, sorted.
fn files(dir: &Path) -> Vec<(String, Vec<u8>)> {
    fn walk(root: &Path, dir: &Path, out: &mut Vec<(String, Vec<u8>)>) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for entry in entries {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(root, &path, out);
            } else {
                let name = path.strip_prefix(root).unwrap().to_string_lossy();
                out.push((name.replace('\\', "/"), fs::read(&path).unwrap()));
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, dir, &mut out);
    out.sort();
    out
}

fn names(dir: &Path) -> Vec<String> {
    files(dir).into_iter().map(|(name, _)| name).collect()
}

fn settings_path(m: &M) -> PathBuf {
    m.base.join("cfg/settings.json")
}

/// `settings.json` as JSON.
fn settings_json(m: &M) -> Value {
    serde_json::from_slice(&fs::read(settings_path(m)).unwrap()).unwrap()
}

/// The `settings.json` row of plugin `id`.
fn settings_row(m: &M, id: &str) -> Option<Value> {
    let json = settings_json(m);
    let rows = json["plugins"].as_array()?;
    rows.iter().find(|row| row["id"] == id).cloned()
}

/// Store files and `settings.json` bytes, to prove an operation changed nothing.
type Snapshot = (Vec<(String, Vec<u8>)>, Option<Vec<u8>>);

fn snapshot(m: &M) -> Snapshot {
    (files(&m.store()), fs::read(settings_path(m)).ok())
}

/// Approval as stored: marks the `settings.json` row of `id` enabled with `grants`
/// and restarts the app (the store files are untouched, so the sha still matches).
fn approve(m: &mut M, id: &str, grants: PluginGrants) {
    let mut json = settings_json(m);
    let row = (json["plugins"].as_array_mut().unwrap().iter_mut())
        .find(|row| row["id"] == id)
        .unwrap();
    row["status"] = json!("enabled");
    row["grants"] = serde_json::to_value(grants).unwrap();
    fs::write(settings_path(m), serde_json::to_vec_pretty(&json).unwrap()).unwrap();
    m.engine = m.restart();
}

/// The catalog row of plugin `id`.
async fn info(engine: &Engine, id: &str) -> Option<PluginInfo> {
    let catalog = engine.plugins().await.unwrap();
    catalog.plugins.into_iter().find(|p| p.manifest.id == id)
}

async fn theme_ids(engine: &Engine) -> Vec<String> {
    let catalog = engine.themes().await.unwrap();
    catalog.themes.into_iter().map(|t| t.id).collect()
}

/// Machine M with `auth-http` installed from folder `<tmp>/in/base/` (manifest
/// `base`) and approved with `grants`.
async fn approved_http(base: &Value, grants: PluginGrants) -> M {
    let mut m = M::new();
    let dir = m.folder("base", base, "auth_http", HTTP_VARS);
    m.engine.plugin_install(dir, false).await.unwrap();
    approve(&mut m, "auth-http", grants);
    let row = info(&m.engine, "auth-http").await.unwrap();
    assert_eq!(row.installed.status, PluginStatus::Enabled);
    assert_eq!(row.installed.grants, grants);
    m
}

/// Preview, then install with `replace`, of a new `auth-http` in folder
/// `<tmp>/in/<dir>/` with manifest `manifest`.
async fn replace_http(m: &M, dir: &str, manifest: &Value) -> (PluginPreview, PluginInfo) {
    let path = m.folder(dir, manifest, "auth_http", HTTP_VARS);
    let preview = m.engine.plugin_preview(path.clone()).await.unwrap();
    let info = m.engine.plugin_install(path, true).await.unwrap();
    (preview, info)
}

fn widens(version: &str, widens: bool) -> Option<PluginReplaces> {
    Some(PluginReplaces {
        id: "auth-http".into(),
        version: version.into(),
        widens,
    })
}

/// The fixture manifest of `auth-http` at version `1.1.0`.
fn http_v2() -> Value {
    let mut v = manifest("auth_http", HTTP_VARS);
    v["version"] = json!("1.1.0");
    v
}

/// The fixture manifest of `auth-http` without `permissions.secrets`.
fn http_no_secrets() -> Value {
    let mut v = manifest("auth_http", HTTP_VARS);
    v["permissions"].as_object_mut().unwrap().remove("secrets");
    v
}

// ---------------------------------------------------------------- AC-06

#[tokio::test(flavor = "multi_thread")]
async fn ac06_a_preview_of_a_wasm_file_reads_it_and_writes_nothing() {
    let m = M::new();
    let path = m.wasm("auth_const", "auth_const", &[]);
    let preview = m.engine.plugin_preview(path).await.unwrap();
    assert_eq!(preview.manifest.id, "auth-const");
    assert_eq!(preview.file, "auth_const.wasm");
    assert!(is_sha256(&preview.sha256), "sha256 {}", preview.sha256);
    assert_eq!(preview.requested, PluginGrants::default());
    assert_eq!(preview.replaces, None);
    assert!(preview.warnings.is_empty(), "{:?}", preview.warnings);
    assert!(!m.store().exists(), "preview created the plugin store");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac06_b_install_copies_the_manifest_and_module_and_adds_a_new_row() {
    let m = M::new();
    let path = m.wasm("auth_const", "auth_const", &[]);
    let bytes = fs::read(&path).unwrap();
    let preview = m.engine.plugin_preview(path.clone()).await.unwrap();
    let info = m.engine.plugin_install(path.clone(), false).await.unwrap();

    let row = &info.installed;
    assert_eq!(row.id, "auth-const");
    assert_eq!(row.status, PluginStatus::New);
    assert_eq!(row.grants, PluginGrants::default());
    let canonical = dunce::canonicalize(path).unwrap();
    assert_eq!(row.source, canonical.to_string_lossy());
    assert_eq!(row.sha256, preview.sha256);

    let dir = m.store().join("auth-const");
    let section = embedded_manifest(&bytes).unwrap().unwrap();
    assert_eq!(fs::read(dir.join("plugin.json")).unwrap(), section);
    assert_eq!(fs::read(dir.join("plugin.wasm")).unwrap(), bytes);
    assert!(!m.store().join(".auth-const.tmp").exists());
    assert_eq!(
        names(&m.store()),
        ["auth-const/plugin.json", "auth-const/plugin.wasm"]
    );

    assert_eq!(
        m.engine.user_settings_snapshot().settings.plugins,
        std::slice::from_ref(row)
    );
    let saved = settings_row(&m, "auth-const").expect("settings.json has the plugin row");
    assert_eq!(saved["status"], "new");
    assert_eq!(saved["sha256"], row.sha256.as_str());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac06_c_install_runs_no_plugin_code() {
    let m = M::new();
    let path = m.wasm("loop", "loop", &[]);
    let start = Instant::now();
    let info = m.engine.plugin_install(path, false).await.unwrap();
    assert!(
        start.elapsed() < Duration::from_secs(1),
        "{:?}",
        start.elapsed()
    );
    assert_eq!(info.installed.id, "loop");
    assert_eq!(info.installed.status, PluginStatus::New);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac06_d_install_again_without_replace_is_exists_and_changes_nothing() {
    let m = M::new();
    let path = m.wasm("auth_const", "auth_const", &[]);
    m.engine.plugin_install(path.clone(), false).await.unwrap();
    let before = snapshot(&m);
    let e = m.engine.plugin_install(path, false).await.unwrap_err();
    assert_eq!(
        err(e),
        ("plugin.exists".into(), args(&[("plugin", "auth-const")]))
    );
    assert_eq!(snapshot(&m), before);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac06_e_a_file_without_manifest_section_is_manifest_missing() {
    let m = M::new();
    m.engine
        .plugin_install(m.wasm("auth_const", "auth_const", &[]), false)
        .await
        .unwrap();
    let before = snapshot(&m);
    let path = m.base.join("in/bare.wasm");
    fs::write(&path, BARE_WASM).unwrap();
    let e = m.engine.plugin_install(path, false).await.unwrap_err();
    assert_eq!(
        err(e),
        (
            "plugin.manifest_missing".into(),
            args(&[("file", "bare.wasm")])
        )
    );
    assert_eq!(snapshot(&m), before);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac06_e_a_file_over_16_mib_is_too_large() {
    let m = M::new();
    m.engine
        .plugin_install(m.wasm("auth_const", "auth_const", &[]), false)
        .await
        .unwrap();
    let before = snapshot(&m);
    let path = m.base.join("in/big.wasm");
    fs::write(&path, vec![0u8; 16_777_217]).unwrap();
    let e = m.engine.plugin_install(path, false).await.unwrap_err();
    assert_eq!(
        err(e),
        (
            "plugin.too_large".into(),
            args(&[
                ("file", "big.wasm"),
                ("bytes", "16777217"),
                ("max", "16777216")
            ])
        )
    );
    assert_eq!(snapshot(&m), before);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac06_e_a_module_importing_wasi_is_import_unknown() {
    let m = M::new();
    m.engine
        .plugin_install(m.wasm("auth_const", "auth_const", &[]), false)
        .await
        .unwrap();
    let before = snapshot(&m);
    let e = (m.engine.plugin_install(m.wasm("wasi", "wasi", &[]), false))
        .await
        .unwrap_err();
    assert_eq!(e.code(), "plugin.import_unknown");
    assert_eq!(snapshot(&m), before);
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn ac06_e_a_symlinked_source_is_path_unsafe() {
    let m = M::new();
    let target = m.wasm("auth_const", "auth_const", &[]);
    m.engine
        .plugin_install(target.clone(), false)
        .await
        .unwrap();
    let before = snapshot(&m);
    let link = m.base.join("in/link.wasm");
    std::os::unix::fs::symlink(&target, &link).unwrap();
    let e = m
        .engine
        .plugin_install(link.clone(), false)
        .await
        .unwrap_err();
    assert_eq!(
        err(e),
        (
            "plugin.path_unsafe".into(),
            args(&[("path", link.to_str().unwrap())])
        )
    );
    assert_eq!(snapshot(&m), before);
}

// ---------------------------------------------------------------- AC-07

/// Folder `cg`: `plugin.json` of id `cg-auth`, `plugin.wasm` = `auth_const` (whose
/// section says `auth-const`), plus `notes.txt` and `themes/x.json`.
fn folder_cg(m: &M) -> PathBuf {
    let mut json = manifest("auth_const", &[]);
    json["id"] = json!("cg-auth");
    let dir = m.folder("cg", &json, "auth_const", &[]);
    fs::write(dir.join("notes.txt"), "notes").unwrap();
    fs::create_dir_all(dir.join("themes")).unwrap();
    fs::write(dir.join("themes/x.json"), "{}").unwrap();
    dir
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_a_a_folder_installs_from_its_plugin_json() {
    let m = M::new();
    let dir = folder_cg(&m);
    let preview = m.engine.plugin_preview(dir.clone()).await.unwrap();
    assert_eq!(preview.manifest.id, "cg-auth");
    assert_eq!(preview.file, "cg");
    let info = m.engine.plugin_install(dir.clone(), false).await.unwrap();
    assert_eq!(info.installed.id, "cg-auth");
    assert_eq!(info.file, "cg");
    let store = m.store().join("cg-auth");
    assert_eq!(
        fs::read(store.join("plugin.json")).unwrap(),
        fs::read(dir.join("plugin.json")).unwrap()
    );
    assert_eq!(
        fs::read(store.join("plugin.wasm")).unwrap(),
        fs::read(dir.join("plugin.wasm")).unwrap()
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_b_other_files_of_the_folder_are_not_copied() {
    let m = M::new();
    m.engine.plugin_install(folder_cg(&m), false).await.unwrap();
    assert_eq!(
        names(&m.store()),
        ["cg-auth/plugin.json", "cg-auth/plugin.wasm"]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_c_a_folder_with_only_a_bare_module_is_manifest_missing() {
    let m = M::new();
    let dir = m.base.join("in/bare");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("plugin.wasm"), BARE_WASM).unwrap();
    let e = m.engine.plugin_install(dir, false).await.unwrap_err();
    assert_eq!(
        err(e),
        (
            "plugin.manifest_missing".into(),
            args(&[("file", "plugin.json")])
        )
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_c_a_folder_without_plugin_wasm_is_invalid_module() {
    let m = M::new();
    let dir = folder_cg(&m);
    fs::remove_file(dir.join("plugin.wasm")).unwrap();
    let e = m.engine.plugin_install(dir, false).await.unwrap_err();
    assert_eq!(e.code(), "plugin.invalid_module");
    assert!(!m.store().join("cg-auth").exists());
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn ac07_c_a_symlinked_plugin_json_is_path_unsafe() {
    let m = M::new();
    let dir = folder_cg(&m);
    let real = m.base.join("in/real.json");
    fs::rename(dir.join("plugin.json"), &real).unwrap();
    std::os::unix::fs::symlink(&real, dir.join("plugin.json")).unwrap();
    let e = m
        .engine
        .plugin_install(dir.clone(), false)
        .await
        .unwrap_err();
    let child = dir.join("plugin.json");
    assert_eq!(
        err(e),
        (
            "plugin.path_unsafe".into(),
            args(&[("path", child.to_str().unwrap())])
        )
    );
    assert!(!m.store().join("cg-auth").exists());
}

// ---------------------------------------------------------------- AC-08

#[tokio::test(flavor = "multi_thread")]
async fn ac08_a_a_narrower_version_keeps_the_approval() {
    let m = approved_http(&manifest("auth_http", HTTP_VARS), ALL).await;
    let mut v2 = http_v2();
    v2["permissions"].as_object_mut().unwrap().remove("secrets");
    let (preview, info) = replace_http(&m, "v2", &v2).await;
    assert_eq!(preview.replaces, widens("1.0.0", false));
    assert_eq!(info.installed.version, "1.1.0");
    assert_eq!(info.installed.status, PluginStatus::Enabled);
    let grants = PluginGrants {
        network: true,
        variables: true,
        secrets: false,
    };
    assert_eq!(info.installed.grants, grants);
}

/// Replacing an approved `auth-http` by `v2` widens the permissions: the preview says
/// so and the plugin is `new` again with no grants.
async fn assert_widens(m: &M, v2: &Value) {
    let (preview, info) = replace_http(m, "v2", v2).await;
    assert_eq!(preview.replaces, widens("1.0.0", true));
    assert_eq!(info.installed.status, PluginStatus::New);
    assert_eq!(info.installed.grants, PluginGrants::default());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac08_b_a_new_host_widens() {
    let m = approved_http(&manifest("auth_http", HTTP_VARS), ALL).await;
    let mut v2 = http_v2();
    v2["permissions"]["network"]["hosts"] = json!(["127.0.0.1", "api.example.test"]);
    assert_widens(&m, &v2).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn ac08_b_a_new_prefix_widens() {
    let m = approved_http(&manifest("auth_http", HTTP_VARS), ALL).await;
    let mut v2 = http_v2();
    v2["permissions"]["variables"]["prefix"] = json!("probe2");
    assert_widens(&m, &v2).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn ac08_b_asking_for_secrets_widens() {
    let grants = PluginGrants {
        network: true,
        variables: true,
        secrets: false,
    };
    let m = approved_http(&http_no_secrets(), grants).await;
    assert_widens(&m, &http_v2()).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn ac08_b_a_new_reason_only_does_not_widen() {
    let m = approved_http(&manifest("auth_http", HTTP_VARS), ALL).await;
    let mut v2 = http_v2();
    v2["permissions"]["network"]["reason"] = json!("Probes the API");
    v2["permissions"]["secrets"]["reason"] = json!("Reads another secret");
    let path = m.folder("v2", &v2, "auth_http", HTTP_VARS);
    let preview = m.engine.plugin_preview(path).await.unwrap();
    assert_eq!(preview.replaces, widens("1.0.0", false));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac08_c_a_module_changed_on_disk_needs_approval_again() {
    let mut m = approved_http(&manifest("auth_http", HTTP_VARS), ALL).await;
    let wasm = m.store().join("auth-http/plugin.wasm");
    let mut bytes = fs::read(&wasm).unwrap();
    let last = bytes.len() - 1;
    bytes[last] ^= 0xff;
    fs::write(&wasm, bytes).unwrap();

    m.engine = m.restart();
    let catalog = m.engine.plugins().await.unwrap();
    let row = (catalog.plugins.iter())
        .find(|p| p.manifest.id == "auth-http")
        .unwrap();
    assert_eq!(row.installed.status, PluginStatus::New);
    assert_eq!(row.installed.grants, PluginGrants::default());
    assert!(
        has(
            &catalog.warnings,
            "plugin.changed",
            &[("plugin", "auth-http")]
        ),
        "{:?}",
        catalog.warnings
    );
    let saved = settings_row(&m, "auth-http").unwrap();
    assert_eq!(saved["status"], "new");
    assert_eq!(
        saved["grants"],
        serde_json::to_value(PluginGrants::default()).unwrap()
    );
}

/// Bytes only the `import_const` importer (plugin `thunder`) claims.
const THUNDER_TEXT: &[u8] = b"{\"tc\":1}";

/// Whether an import preview of [`THUNDER_TEXT`] was read by plugin `thunder`.
async fn thunder_reads(engine: &Engine) -> bool {
    let batch = engine
        .import_preview(THUNDER_TEXT.to_vec(), "x.json".into())
        .await;
    batch.is_ok_and(|b| {
        b.sources[0]
            .plugin
            .as_ref()
            .is_some_and(|p| p.id == "thunder")
    })
}

#[tokio::test(flavor = "multi_thread")]
async fn ac08_c_files_changed_while_running_are_not_run_under_the_old_approval() {
    let w = workspace_w().await;
    w.m.install("import_const", "import_const", &[]).await;
    assert!(thunder_reads(w.engine()).await);

    // The manifest changes in the store while the app runs; no rescan in between.
    let json = w.m.store().join("thunder/plugin.json");
    let mut bytes = fs::read(&json).unwrap();
    bytes.push(b'\n');
    fs::write(&json, bytes).unwrap();
    assert!(!thunder_reads(w.engine()).await);

    let row = info(w.engine(), "thunder").await.unwrap();
    assert_eq!(row.installed.status, PluginStatus::New);
    assert_eq!(row.installed.grants, PluginGrants::default());
}

#[tokio::test(flavor = "multi_thread")]
async fn catalog_rescan_keeps_an_approval_made_meanwhile() {
    let w = workspace_w().await;
    let path = w.m.wasm("import_const", "import_const", &[]);
    w.engine().plugin_install(path, false).await.unwrap();

    // The rescan reads the rows first; the approval lands before it writes back.
    let (catalog, approved) = tokio::join!(
        w.engine().plugins(),
        w.engine().plugin_approve("thunder", ALL)
    );
    catalog.unwrap();
    approved.unwrap();
    assert!(thunder_reads(w.engine()).await);
}

#[tokio::test(flavor = "multi_thread")]
async fn d17_a_duplicate_theme_name_gets_a_numbered_id() {
    let m = M::new();
    let mut v = manifest("theme_only", &[]);
    let theme = v["provides"]["themes"][0].clone();
    v["provides"]["themes"] = json!([theme.clone(), theme.clone(), theme]);
    let dir = m.folder("twins", &v, "theme_only", &[]);
    let info = m.engine.plugin_install(dir, false).await.unwrap();
    let expected = [
        AURORA.to_owned(),
        format!("{AURORA}-2"),
        format!("{AURORA}-3"),
    ];
    assert_eq!(info.theme_ids, expected);

    m.engine.plugin_approve("aurora-themes", ALL).await.unwrap();
    let ids = theme_ids(&m.engine).await;
    assert!(expected.iter().all(|id| ids.contains(id)), "{ids:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac08_d_a_missing_store_folder_is_a_warning_and_keeps_the_row() {
    let mut m = approved_http(&manifest("auth_http", HTTP_VARS), ALL).await;
    fs::remove_dir_all(m.store().join("auth-http")).unwrap();

    m.engine = m.restart();
    let catalog = m.engine.plugins().await.unwrap();
    assert!(
        has(
            &catalog.warnings,
            "plugin.missing",
            &[("plugin", "auth-http")]
        ),
        "{:?}",
        catalog.warnings
    );
    assert!(catalog.plugins.iter().all(|p| p.manifest.id != "auth-http"));
    assert!(settings_row(&m, "auth-http").is_some());
}

// ---------------------------------------------------------------- AC-11

/// An engine without a settings path.
fn storeless() -> Engine {
    Engine::with_shared(
        EngineShared::new(SharedOptions::new(sendrook_test_support::memory_stores())).unwrap(),
    )
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_a_without_settings_the_catalog_is_empty() {
    let catalog = storeless().plugins().await.unwrap();
    let empty = PluginCatalog {
        plugins: vec![],
        auth_types: vec![],
        functions: vec![],
        limits: PluginLimitsInfo {
            timeout_ms: 5000,
            memory_bytes: 67_108_864,
        },
        warnings: vec![],
    };
    assert_eq!(catalog, empty);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_b_without_settings_install_is_no_store_and_preview_works() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("auth_const.wasm");
    fs::write(&path, plugin_wasm("auth_const", &[])).unwrap();
    let engine = storeless();
    let e = engine
        .plugin_install(path.clone(), false)
        .await
        .unwrap_err();
    assert_eq!(e.code(), "plugin.no_store");
    let preview = engine.plugin_preview(path).await.unwrap();
    assert_eq!(preview.manifest.id, "auth-const");
}

// ---------------------------------------------------------------- AC-29

#[tokio::test(flavor = "multi_thread")]
async fn ac29_f_a_widening_replace_drops_the_plugin_theme() {
    let mut m = M::new();
    let path = m.wasm("theme_only", "theme_only", &[]);
    m.engine.plugin_install(path, false).await.unwrap();
    approve(&mut m, "aurora-themes", PluginGrants::default());
    assert!(theme_ids(&m.engine).await.iter().any(|id| id == AURORA));

    let mut v2 = manifest("theme_only", &[]);
    v2["version"] = json!("1.1.0");
    v2["permissions"]["network"] = json!({"hosts": ["a.test"]});
    let dir = m.folder("aurora2", &v2, "theme_only", &[]);
    let info = m.engine.plugin_install(dir, true).await.unwrap();
    assert_eq!(info.installed.status, PluginStatus::New);
    assert!(!theme_ids(&m.engine).await.iter().any(|id| id == AURORA));
}
