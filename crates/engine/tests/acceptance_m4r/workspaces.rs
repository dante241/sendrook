//! AC-30: recent-workspace management by path through `WorkspaceRegistry` — list, info,
//! rename, move, default environment, request defaults, forget, relocate and trash —
//! plus `default_env` applied when a workspace opens without an active environment.
//! Fake bin, in-memory secret store, temporary settings file and data dir.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use sendrook_engine::{Engine, WorkspaceRegistry};
use sendrook_model::{EnvColor, Id, Item, RequestSettings, SecretScope, SettingsTarget, Workspace};
use sendrook_storage::{MemoryStore, SecretStore, secret_key};
use sendrook_workspace::TrashBin;
use tempfile::TempDir;

use crate::m4r::common::*;

/// Workspaces saved under one parent dir, the recent list naming them, and a registry
/// over an engine state with the in-memory store (and optionally a bin).
struct World {
    parent: TempDir,
    data: TempDir,
    store: Arc<MemoryStore>,
    registry: WorkspaceRegistry,
    paths: Vec<PathBuf>,
}

impl World {
    /// Saves each `(dir name, workspace)` (a `None` workspace leaves the dir absent) and
    /// lists them, in order, as the recent workspaces.
    fn new(list: &[(&str, Option<&Workspace>)], bin: Option<Arc<FakeBin>>) -> World {
        let parent = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let store = store();
        let mut paths = vec![];
        for (dir, ws) in list {
            let path = parent.path().join(dir);
            if let Some(ws) = ws {
                save_workspace(&path, ws);
            }
            paths.push(path);
        }
        let recent: Vec<String> = paths.iter().map(|p| p.display().to_string()).collect();
        fs::write(
            data.path().join("settings.json"),
            serde_json::json!({ "recent_workspaces": recent }).to_string(),
        )
        .unwrap();
        let shared = shared(opts(&store, data.path()));
        if let Some(bin) = bin {
            // The bin lives on the shared state: every engine of the app sees it.
            let _ = Engine::with_shared(shared.clone()).with_trash(bin as Arc<dyn TrashBin>);
        }
        World {
            parent,
            data,
            store,
            registry: WorkspaceRegistry::new(shared),
            paths,
        }
    }

    fn path(&self, i: usize) -> &Path {
        &self.paths[i]
    }

    fn listed(&self) -> Vec<PathBuf> {
        self.registry
            .list()
            .iter()
            .map(|e| PathBuf::from(Path::new(&e.path)))
            .collect()
    }

    fn manifest(&self, i: usize) -> PathBuf {
        self.path(i).join("sendrook.yaml")
    }
}

fn same_list(a: &[PathBuf], b: &[PathBuf]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| same_path(x, y))
}

fn named(name: &str) -> (Workspace, Shop) {
    shop_with(name, "http://127.0.0.1:9")
}

// ---------------------------------------------------------------- AC-30.b

#[tokio::test]
async fn ac30_b_default_env_applies_when_local_has_no_active_env() {
    let (mut ws, ids) = named("Shop");
    ws.default_env = Some(ids.prod);
    let w = World::new(&[("shop", Some(&ws))], None);
    let (engine, _) = w.registry.open(w.path(0)).await.unwrap();
    assert_eq!(engine.environments().await.unwrap().active, Some(ids.prod));
}

#[tokio::test]
async fn ac30_b_an_existing_active_env_in_local_yaml_wins() {
    let (mut ws, ids) = named("Shop");
    ws.default_env = Some(ids.prod);
    let w = World::new(&[("shop", Some(&ws))], None);
    {
        let (engine, _) = w.registry.open(w.path(0)).await.unwrap();
        engine.select_environment(Some(ids.dev)).await.unwrap();
    }
    let (engine, _) = w.registry.open(w.path(0)).await.unwrap();
    assert_eq!(engine.environments().await.unwrap().active, Some(ids.dev));
}

#[tokio::test]
async fn ac30_b_default_env_of_a_gone_environment_is_ignored() {
    let (mut ws, _) = named("Shop");
    ws.default_env = Some(Id::new());
    let w = World::new(&[("shop", Some(&ws))], None);
    let (engine, _) = w.registry.open(w.path(0)).await.unwrap();
    assert_eq!(engine.environments().await.unwrap().active, None);
}

// ---------------------------------------------------------------- AC-30.c

#[tokio::test]
async fn ac30_c_list_in_recent_order_with_names_missing_and_open() {
    let (shop_ws, _) = named("Shop");
    let (blog_ws, _) = named("Blog");
    let w = World::new(
        &[
            ("shop-dir", Some(&shop_ws)),
            ("gone-dir", None),
            ("blog-dir", Some(&blog_ws)),
            ("plain-dir", None),
        ],
        None,
    );
    fs::create_dir_all(w.path(3)).unwrap(); // exists but has no sendrook.yaml
    let (_live, _) = w.registry.open(w.path(2)).await.unwrap();

    let list = w.registry.list();

    assert!(
        same_list(&w.listed(), &w.paths),
        "order of recent_workspaces"
    );
    let got: Vec<(&str, bool, bool)> = list
        .iter()
        .map(|e| (e.name.as_str(), e.missing, e.open))
        .collect();
    assert_eq!(
        got,
        vec![
            ("Shop", false, false),
            ("gone-dir", true, false),
            ("Blog", false, true),
            ("plain-dir", true, false),
        ]
    );
}

#[tokio::test]
async fn ac30_c_open_is_false_once_every_engine_handle_is_dropped() {
    let (ws, _) = named("Shop");
    let w = World::new(&[("shop", Some(&ws))], None);
    {
        let (_engine, _) = w.registry.open(w.path(0)).await.unwrap();
        assert!(w.registry.list()[0].open);
        assert!(w.registry.is_live(w.path(0)));
    }
    assert!(!w.registry.list()[0].open);
    assert!(!w.registry.is_live(w.path(0)));
}

// ---------------------------------------------------------------- AC-30.d

#[tokio::test]
async fn ac30_d_info_counts_requests_and_lists_environments() {
    let (mut ws, ids) = named("Shop");
    ws.default_env = Some(ids.prod);
    ws.settings.timeout_ms = Some(7000);
    let w = World::new(&[("shop", Some(&ws))], None);

    let info = w.registry.info(w.path(0)).await.unwrap();

    assert_eq!(info.name, "Shop");
    assert_eq!(info.format_version, sendrook_model::CURRENT_FORMAT_VERSION);
    assert_eq!(info.request_count, 5);
    let envs: Vec<(Id, &str, Option<EnvColor>)> = info
        .environments
        .iter()
        .map(|e| (e.id, e.name.as_str(), e.color))
        .collect();
    assert!(envs.contains(&(ids.dev, "Dev", None)), "{envs:?}");
    assert!(
        envs.contains(&(ids.prod, "Production", Some(EnvColor::Red))),
        "{envs:?}"
    );
    assert_eq!(info.default_env, Some(ids.prod));
    assert_eq!(info.settings.timeout_ms, Some(7000));
    assert!(!info.open);
    assert!(
        !w.registry.is_live(w.path(0)),
        "the temporary session of info is dropped before it returns"
    );
}

#[tokio::test]
async fn ac30_d_info_of_a_missing_folder_is_not_found() {
    let w = World::new(&[("gone", None)], None);
    assert_eq!(
        err_code(w.registry.info(w.path(0)).await),
        "workspace.not_found"
    );
}

// ---------------------------------------------------------------- AC-30.e

#[tokio::test]
async fn ac30_e_rename_trims_changes_only_name_and_keeps_unknown_fields() {
    let (ws, _) = named("Shop");
    let w = World::new(&[("shop", Some(&ws))], None);
    let manifest = w.manifest(0);
    let original = text(&manifest);
    fs::write(&manifest, format!("{original}x_custom: keep me\n")).unwrap();
    let before = files(w.path(0));

    let info = w.registry.rename(w.path(0), " Shop 2 ").await.unwrap();

    assert_eq!(info.name, "Shop 2");
    let after = files(w.path(0));
    let changed: Vec<&String> = after
        .keys()
        .filter(|k| before.get(*k) != after.get(*k))
        .collect();
    assert_eq!(changed, vec!["sendrook.yaml"], "only the manifest changes");
    let now = text(&manifest);
    assert!(now.contains("name: Shop 2"), "{now}");
    assert!(
        now.contains("x_custom: keep me"),
        "unknown field lost:\n{now}"
    );
    let old_lines: Vec<&str> = original
        .lines()
        .filter(|l| !l.starts_with("name:"))
        .collect();
    for l in old_lines {
        assert!(now.contains(l), "line {l:?} lost:\n{now}");
    }
}

#[tokio::test]
async fn ac30_e_rename_of_an_open_workspace_goes_through_its_live_engine() {
    let (ws, _) = named("Shop");
    let w = World::new(&[("shop", Some(&ws))], None);
    let (engine, _) = w.registry.open(w.path(0)).await.unwrap();

    w.registry.rename(w.path(0), "Shop 2").await.unwrap();

    assert_eq!(engine.tree().await.unwrap().name, "Shop 2");
    assert!(text(&w.manifest(0)).contains("name: Shop 2"));
    assert!(w.registry.list()[0].open);
}

#[tokio::test]
async fn ac30_e_blank_name_is_invalid_and_changes_nothing() {
    let (ws, _) = named("Shop");
    let w = World::new(&[("shop", Some(&ws))], None);
    let before = files(w.path(0));
    assert_eq!(
        err_code(w.registry.rename(w.path(0), "   ").await),
        "workspace.invalid_name"
    );
    assert_eq!(files(w.path(0)), before);
}

// ---------------------------------------------------------------- AC-30.f

#[tokio::test]
async fn ac30_f_move_renames_the_folder_keeps_list_position_and_secrets() {
    let (a, _) = named("A");
    let (shop_ws, ids) = named("Shop");
    let (c, _) = named("C");
    let w = World::new(
        &[("a", Some(&a)), ("shop", Some(&shop_ws)), ("c", Some(&c))],
        None,
    );
    let key = secret_key(
        &ids.workspace,
        &SecretScope::Environment { id: ids.prod },
        "token",
    );
    w.store.set(&key, "s3cret").unwrap();
    let dest_parent = tempfile::tempdir_in(w.parent.path()).unwrap();
    let to = dest_parent.path().join("shop");
    let before = files(w.path(1));

    let info = w.registry.move_to(w.path(1), &to).await.unwrap();

    assert!(same_path(Path::new(&info.path), &to));
    assert!(!w.path(1).exists());
    assert_eq!(files(&to), before, "files move unchanged");
    let listed = w.listed();
    assert_eq!(listed.len(), 3);
    assert!(same_path(&listed[0], w.path(0)));
    assert!(same_path(&listed[1], &to), "replaced in place: {listed:?}");
    assert!(same_path(&listed[2], w.path(2)));

    let (engine, _) = w.registry.open(&to).await.unwrap();
    let value = engine
        .secret_reveal(SecretScope::Environment { id: ids.prod }, "token".into())
        .await
        .unwrap();
    assert_eq!(value.as_deref(), Some("s3cret"));
}

#[tokio::test]
async fn ac30_f_move_errors_change_nothing() {
    let (shop_ws, _) = named("Shop");
    let (other, _) = named("Other");
    let w = World::new(&[("shop", Some(&shop_ws)), ("other", Some(&other))], None);
    let snapshot = |w: &World| (files(w.path(0)), files(w.path(1)), w.listed());
    let before = snapshot(&w);

    // Target exists.
    assert_eq!(
        err_code(w.registry.move_to(w.path(0), w.path(1)).await),
        "workspace.move_target_exists"
    );
    assert_eq!(snapshot(&w), before);

    // Rename fails (parent of the target does not exist).
    let nowhere = w.parent.path().join("no/such/parent/shop");
    assert_eq!(
        err_code(w.registry.move_to(w.path(0), &nowhere).await),
        "workspace.io"
    );
    assert!(!nowhere.exists());
    assert_eq!(snapshot(&w), before);

    // Open in a window: a failed move leaves the folder and the session where they were.
    let (live, _) = w.registry.open(w.path(0)).await.unwrap();
    assert_eq!(
        err_code(w.registry.move_to(w.path(0), &nowhere).await),
        "workspace.io"
    );
    assert!(!nowhere.exists());
    assert_eq!(snapshot(&w), before);
    assert!(same_path(
        Path::new(&live.tree().await.unwrap().root),
        w.path(0)
    ));

    // Open in a window: the move succeeds and the open session follows the folder.
    let free = w.parent.path().join("moved");
    let shop_files = files(w.path(0));
    let info = w.registry.move_to(w.path(0), &free).await.unwrap();
    assert!(same_path(Path::new(&info.path), &free));
    assert!(!w.path(0).exists());
    assert_eq!(files(&free), shop_files);
    assert!(same_path(
        Path::new(&live.tree().await.unwrap().root),
        &free
    ));
    assert!(w.registry.is_live(&free));
}

// ---------------------------------------------------------------- AC-30.g

#[tokio::test]
async fn ac30_g_set_default_env_writes_and_clears_the_key() {
    let (ws, ids) = named("Shop");
    let w = World::new(&[("shop", Some(&ws))], None);

    let info = w
        .registry
        .set_default_env(w.path(0), Some(ids.prod))
        .await
        .unwrap();
    assert_eq!(info.default_env, Some(ids.prod));
    assert!(text(&w.manifest(0)).contains(&format!("default_env: {}", ids.prod)));

    let info = w.registry.set_default_env(w.path(0), None).await.unwrap();
    assert_eq!(info.default_env, None);
    assert!(!text(&w.manifest(0)).contains("default_env"));
}

#[tokio::test]
async fn ac30_g_default_env_must_be_an_environment_of_the_workspace() {
    let (ws, _) = named("Shop");
    let w = World::new(&[("shop", Some(&ws))], None);
    let before = files(w.path(0));
    assert_eq!(
        err_code(w.registry.set_default_env(w.path(0), Some(Id::new())).await),
        "engine.not_found"
    );
    assert_eq!(files(w.path(0)), before);
}

// ---------------------------------------------------------------- AC-30.h

#[tokio::test]
async fn ac30_h_set_defaults_writes_workspace_settings_seen_by_the_open_engine() {
    let (ws, _) = named("Shop");
    let w = World::new(&[("shop", Some(&ws))], None);
    let (engine, _) = w.registry.open(w.path(0)).await.unwrap();
    let settings = RequestSettings {
        timeout_ms: Some(1234),
        verify_tls: Some(false),
        ..RequestSettings::default()
    };

    let info = w
        .registry
        .set_defaults(w.path(0), settings.clone())
        .await
        .unwrap();

    assert_eq!(info.settings, settings);
    let manifest = text(&w.manifest(0));
    assert!(manifest.contains("timeout_ms: 1234"), "{manifest}");
    let explain = engine
        .settings_explain(SettingsTarget::Workspace)
        .await
        .unwrap();
    assert_eq!(explain.effective.timeout_ms, 1234);
    assert!(!explain.effective.verify_tls);
}

// ---------------------------------------------------------------- AC-30.i

#[tokio::test]
async fn ac30_i_forget_drops_the_entry_and_leaves_the_files() {
    let (a, _) = named("A");
    let (b, _) = named("B");
    let w = World::new(&[("a", Some(&a)), ("b", Some(&b))], None);
    let before = files(w.path(0));

    w.registry.forget(w.path(0)).unwrap();

    assert!(same_list(&w.listed(), &[w.path(1).to_path_buf()]));
    assert_eq!(files(w.path(0)), before);
    let settings = text(&w.data.path().join("settings.json"));
    assert!(
        !settings.contains(&w.path(0).display().to_string()),
        "{settings}"
    );
}

#[tokio::test]
async fn ac30_i_relocate_replaces_the_entry_in_place() {
    let (a, _) = named("A");
    let (b, _) = named("B");
    let (found, _) = named("Found");
    let w = World::new(&[("a", Some(&a)), ("lost", None), ("b", Some(&b))], None);
    let new = w.parent.path().join("found");
    save_workspace(&new, &found);

    let entry = w.registry.relocate(w.path(1), &new).await.unwrap();

    assert!(same_path(Path::new(&entry.path), &new));
    assert_eq!(entry.name, "Found");
    assert!(!entry.missing);
    let listed = w.listed();
    assert!(same_path(&listed[1], &new), "{listed:?}");
    assert_eq!(listed.len(), 3);
}

#[tokio::test]
async fn ac30_i_relocate_to_a_non_workspace_is_not_found() {
    let w = World::new(&[("lost", None)], None);
    let empty = w.parent.path().join("empty");
    fs::create_dir_all(&empty).unwrap();
    let before = w.listed();
    assert_eq!(
        err_code(w.registry.relocate(w.path(0), &empty).await),
        "workspace.not_found"
    );
    assert!(same_list(&w.listed(), &before));
}

// ---------------------------------------------------------------- AC-30.j / k

/// Shop with a secret row at every scope, each stored in `w.store`, plus a cookie jar file
/// and a secret of another workspace; returns the keys that belong to Shop.
fn seed_secrets(w: &World, ws: &Workspace, ids: &Shop) -> (Vec<String>, String, PathBuf) {
    let scopes = [
        (SecretScope::Globals, "g"),
        (SecretScope::Collection { id: ids.shop }, "c"),
        (SecretScope::Folder { id: ids.auth }, "f"),
        (SecretScope::Environment { id: ids.prod }, "token"),
    ];
    let keys: Vec<String> = scopes
        .iter()
        .map(|(scope, key)| secret_key(&ws.id, scope, key))
        .collect();
    for k in &keys {
        w.store.set(k, "v").unwrap();
    }
    let other = secret_key(&Id::new(), &SecretScope::Globals, "g");
    w.store.set(&other, "keep").unwrap();
    let jar = w
        .data
        .path()
        .join("cookies")
        .join(format!("{}.json", ws.id));
    write_file(&jar, b"[]");
    (keys, other, jar)
}

fn shop_with_secrets() -> (Workspace, Shop) {
    let (mut ws, ids) = named("Shop");
    ws.variables.push(secret_var("g"));
    ws.collections[0].variables.push(secret_var("c"));
    if let Item::Folder(auth) = &mut ws.collections[0].items[0] {
        auth.variables.push(secret_var("f"));
    }
    (ws, ids)
}

#[tokio::test]
async fn ac30_j_trash_moves_the_root_and_clears_secrets_cookies_and_recent() {
    let (ws, ids) = shop_with_secrets();
    let (b, _) = named("B");
    let bin = FakeBin::new();
    let w = World::new(&[("shop", Some(&ws)), ("b", Some(&b))], Some(bin.clone()));
    let (keys, other, jar) = seed_secrets(&w, &ws, &ids);

    w.registry.trash(w.path(0)).await.unwrap();

    let calls = bin.calls();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].len(), 1, "exactly the root: {calls:?}");
    assert!(same_path(&calls[0][0], w.path(0)), "{calls:?}");
    for k in &keys {
        assert_eq!(w.store.get(k).unwrap(), None, "{k} still stored");
    }
    assert_eq!(w.store.get(&other).unwrap().as_deref(), Some("keep"));
    assert!(!jar.exists(), "cookie jar left behind");
    assert!(same_list(&w.listed(), &[w.path(1).to_path_buf()]));
}

#[tokio::test]
async fn ac30_k_failing_bin_is_an_error_and_keeps_everything() {
    let (ws, ids) = shop_with_secrets();
    let bin = FakeBin::failing();
    let w = World::new(&[("shop", Some(&ws))], Some(bin));
    let (keys, _, jar) = seed_secrets(&w, &ws, &ids);
    let before = (files(w.path(0)), w.listed());

    let err = w.registry.trash(w.path(0)).await.expect_err("bin failed");

    assert_eq!(err.code(), "workspace.trash_unavailable");
    assert!(err.args().contains_key("path"), "{:?}", err.args());
    assert_eq!((files(w.path(0)), w.listed()), before);
    for k in &keys {
        assert_eq!(w.store.get(k).unwrap().as_deref(), Some("v"));
    }
    assert!(jar.exists());
}

#[tokio::test]
async fn ac30_k_without_a_bin_trash_is_unavailable() {
    let (ws, _) = named("Shop");
    let w = World::new(&[("shop", Some(&ws))], None);
    let before = files(w.path(0));
    assert_eq!(
        err_code(w.registry.trash(w.path(0)).await),
        "workspace.trash_unavailable"
    );
    assert_eq!(files(w.path(0)), before);
}

#[tokio::test]
async fn ac30_k_trash_of_an_open_workspace_is_in_use() {
    let (ws, ids) = shop_with_secrets();
    let bin = FakeBin::new();
    let w = World::new(&[("shop", Some(&ws))], Some(bin.clone()));
    let (keys, _, jar) = seed_secrets(&w, &ws, &ids);
    let (_live, _) = w.registry.open(w.path(0)).await.unwrap();

    assert_eq!(
        err_code(w.registry.trash(w.path(0)).await),
        "workspace.in_use"
    );
    assert!(bin.calls().is_empty());
    assert!(w.path(0).join("sendrook.yaml").is_file());
    assert_eq!(w.store.get(&keys[0]).unwrap().as_deref(), Some("v"));
    assert!(jar.exists());
    assert_eq!(w.listed().len(), 1);
}
