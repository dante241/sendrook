//! AC-08: deletes of requests, folders, environments and examples hand the known files to
//! the `TrashBin` port after the new state is written; Undo writes them back byte for
//! byte from the model; a failing bin falls back to a plain delete with warning
//! `workspace.trash_unavailable`; an engine without a bin deletes directly.

use std::fs;

use sendrook_model::{Item, TreeNode};

use crate::m4r::common::*;

const TRASH_UNAVAILABLE: &str = "workspace.trash_unavailable";

fn has_node(nodes: &[TreeNode], id: sendrook_model::Id) -> bool {
    nodes
        .iter()
        .any(|n| n.id == id || has_node(&n.children, id))
}

#[tokio::test]
async fn ac08_a_delete_request_hands_its_file_to_the_bin_after_the_new_state_is_written() {
    let (ws, ids) = shop();
    let bin = FakeBin::new();
    let fx = Fx::open(&ws, Some(bin.clone())).await;
    let login = fx.path("collections/shop/auth/login.req.yaml");
    assert!(
        login.is_file(),
        "fixture layout: {:?}",
        files(fx.root()).keys()
    );
    let folder_meta = find_file(fx.root(), "auth/_folder.yaml");
    *bin.probe.lock().unwrap() = Some(folder_meta.clone());

    let receipt = fx.engine.delete_items(&[ids.login]).await.unwrap();

    assert_eq!(bin.calls().len(), 1, "one bin call per delete");
    let received = bin.received();
    assert_eq!(received.len(), 1, "only the request file: {received:?}");
    assert!(
        received[0].is_absolute(),
        "absolute path: {:?}",
        received[0]
    );
    assert!(
        same_path(&received[0], &login),
        "{:?} != {login:?}",
        received[0]
    );
    // The parent's new order was already on disk when the bin ran.
    let seen = bin.probed.lock().unwrap()[0].clone().unwrap();
    assert!(
        !seen.contains(&ids.login.to_string()) && !seen.contains("login.req.yaml"),
        "folder meta still lists Login when the bin ran:\n{seen}"
    );
    assert!(!login.exists());
    assert!(!has_node(&receipt.tree.nodes, ids.login));
    assert!(
        receipt.warnings.is_empty(),
        "{:?}",
        codes(&receipt.warnings)
    );
    let _undo: sendrook_model::UndoId = receipt.undo;
}

#[tokio::test]
async fn ac08_a_delete_folder_hands_its_meta_and_loaded_children_to_the_bin() {
    let (ws, ids) = shop();
    let bin = FakeBin::new();
    let fx = Fx::open(&ws, Some(bin.clone())).await;
    let before: Vec<_> = files(fx.root())
        .into_keys()
        .filter(|k| k.starts_with("collections/shop/auth/"))
        .map(|k| fx.path(&k))
        .collect();
    assert_eq!(before.len(), 3, "_folder.yaml + 2 requests: {before:?}");

    fx.engine.delete_items(&[ids.auth]).await.unwrap();

    let received = bin.received();
    assert_eq!(received.len(), before.len(), "{received:?}");
    for f in &before {
        assert!(
            contains_path(&received, f),
            "{f:?} not trashed: {received:?}"
        );
    }
}

#[tokio::test]
async fn ac08_b_restore_deleted_writes_the_request_back_byte_for_byte_and_parent_order() {
    let (ws, ids) = shop();
    let bin = FakeBin::new();
    let fx = Fx::open(&ws, Some(bin.clone())).await;
    let before = files(fx.root());
    let receipt = fx.engine.delete_items(&[ids.login]).await.unwrap();

    let tree = fx.engine.restore_deleted(receipt.undo).await.unwrap();

    assert!(has_node(&tree.nodes, ids.login));
    let after = files(fx.root());
    assert_eq!(
        after.get("collections/shop/auth/login.req.yaml"),
        before.get("collections/shop/auth/login.req.yaml"),
        "request file differs after undo"
    );
    let meta = "collections/shop/auth/_folder.yaml";
    assert_eq!(
        after.get(meta),
        before.get(meta),
        "parent order not restored"
    );
}

#[tokio::test]
async fn ac08_c_delete_environment_trashes_its_file_and_restore_brings_it_back_active() {
    let (ws, ids) = shop();
    let bin = FakeBin::new();
    let fx = Fx::open(&ws, Some(bin.clone())).await;
    fx.engine.select_environment(Some(ids.prod)).await.unwrap();
    let env_file = find_file(fx.root(), "environments/production.env.yaml");
    let before = fx.engine.environments().await.unwrap();
    let prod_before = before
        .environments
        .iter()
        .find(|e| e.id == ids.prod)
        .unwrap()
        .clone();

    let receipt = fx
        .engine
        .delete_environment(ids.prod, before.revision)
        .await
        .unwrap();

    assert!(
        !receipt
            .snapshot
            .environments
            .iter()
            .any(|e| e.id == ids.prod)
    );
    assert_eq!(receipt.snapshot.active, None);
    assert!(
        contains_path(&bin.received(), &env_file),
        "{:?}",
        bin.received()
    );
    assert!(!env_file.exists());
    assert!(receipt.warnings.is_empty());

    let snap = fx.engine.restore_environment(receipt.undo).await.unwrap();

    let back = snap
        .environments
        .iter()
        .find(|e| e.id == ids.prod)
        .expect("Production restored with the same id");
    assert_eq!(back.variables, prod_before.variables);
    assert_eq!(back.color, prod_before.color);
    assert_eq!(snap.active, Some(ids.prod), "was active before the delete");
}

#[tokio::test]
async fn ac08_c_restoring_an_inactive_environment_does_not_activate_it() {
    let (ws, ids) = shop();
    let fx = Fx::open(&ws, Some(FakeBin::new())).await;
    fx.engine.select_environment(Some(ids.dev)).await.unwrap();
    let rev = fx.revision().await;
    let receipt = fx.engine.delete_environment(ids.prod, rev).await.unwrap();
    let snap = fx.engine.restore_environment(receipt.undo).await.unwrap();
    assert_eq!(snap.active, Some(ids.dev));
}

#[tokio::test]
async fn ac08_d_example_delete_trashes_yaml_and_body_and_restore_is_byte_exact() {
    let base = serve_json(r#"{"users":[{"id":1}]}"#);
    let (ws, ids) = shop_with("storefront-api", &base);
    let bin = FakeBin::new();
    let fx = Fx::open(&ws, Some(bin.clone())).await;
    let example = fx.save_example(ids.list, "ok").await;
    let yaml = files_ending(fx.root(), ".example.yaml");
    let body = files_ending(fx.root(), ".example.body");
    assert_eq!(
        (yaml.len(), body.len()),
        (1, 1),
        "{:?}",
        files(fx.root()).keys()
    );
    let before = files(fx.root());

    let receipt = fx.engine.example_delete(example).await.unwrap();

    let received = bin.received();
    for rel in yaml.iter().chain(body.iter()) {
        assert!(
            contains_path(&received, &fx.path(rel)),
            "{rel} not trashed: {received:?}"
        );
        assert!(!fx.path(rel).exists());
    }
    assert!(receipt.warnings.is_empty());

    let summary = fx.engine.restore_example(receipt.undo).await.unwrap();

    assert_eq!(summary.id, example);
    let after = files(fx.root());
    for rel in yaml.iter().chain(body.iter()) {
        assert_eq!(after.get(rel), before.get(rel), "{rel} differs after undo");
    }
}

#[tokio::test]
async fn ac08_e_failing_bin_deletes_for_good_with_a_warning_and_undo_still_restores() {
    let (ws, ids) = shop();
    let bin = FakeBin::failing();
    let fx = Fx::open(&ws, Some(bin.clone())).await;
    let login = fx.path("collections/shop/auth/login.req.yaml");
    let bytes = fs::read(&login).unwrap();

    let receipt = fx.engine.delete_items(&[ids.login]).await.unwrap();

    assert_eq!(bin.calls().len(), 1);
    assert!(!login.exists(), "file must be deleted for good");
    let warning = receipt
        .warnings
        .iter()
        .find(|w| w.code == TRASH_UNAVAILABLE)
        .unwrap_or_else(|| panic!("no {TRASH_UNAVAILABLE}: {:?}", codes(&receipt.warnings)));
    assert!(warning.args.contains_key("path"), "{:?}", warning.args);

    fx.engine.restore_deleted(receipt.undo).await.unwrap();
    assert_eq!(fs::read(&login).unwrap(), bytes);
}

#[tokio::test]
async fn ac08_e_failing_bin_for_environment_and_example_warns_too() {
    let base = serve_json(r#"{"a":1}"#);
    let (ws, ids) = shop_with("storefront-api", &base);
    let bin = FakeBin::failing();
    let fx = Fx::open(&ws, Some(bin.clone())).await;
    let rev = fx.revision().await;
    let env = fx.engine.delete_environment(ids.dev, rev).await.unwrap();
    assert!(codes(&env.warnings).contains(&TRASH_UNAVAILABLE.to_string()));
    assert!(files_ending(fx.root(), "dev.env.yaml").is_empty());
    let snap = fx.engine.restore_environment(env.undo).await.unwrap();
    assert!(snap.environments.iter().any(|e| e.id == ids.dev));

    let example = fx.save_example(ids.list, "ok").await;
    let receipt = fx.engine.example_delete(example).await.unwrap();
    assert!(codes(&receipt.warnings).contains(&TRASH_UNAVAILABLE.to_string()));
    assert!(files_ending(fx.root(), ".example.yaml").is_empty());
}

#[tokio::test]
async fn ac08_f_undo_older_than_twenty_deletes_is_expired() {
    let (mut ws, _) = shop();
    let mut many = collection("Many", vec![]);
    for i in 0..21 {
        many.items
            .push(Item::Request(request(&format!("R{i}"), "GET", "http://x/")));
    }
    let ids: Vec<_> = many
        .items
        .iter()
        .map(|i| match i {
            Item::Request(r) => r.id,
            Item::Folder(f) => f.id,
        })
        .collect();
    ws.collections.push(many);
    let fx = Fx::open(&ws, Some(FakeBin::new())).await;
    let first = fx.engine.delete_items(&[ids[0]]).await.unwrap();
    for id in &ids[1..] {
        fx.engine.delete_items(&[*id]).await.unwrap();
    }
    assert_eq!(
        err_code(fx.engine.restore_deleted(first.undo).await),
        "engine.undo_expired"
    );
}

#[tokio::test]
async fn ac08_j_unknown_file_in_a_deleted_folder_stays_and_the_dir_is_kept() {
    let (ws, ids) = shop();
    let bin = FakeBin::new();
    let fx = Fx::open(&ws, Some(bin.clone())).await;
    let notes = fx.path("collections/shop/auth/notes.txt");
    write_file(&notes, b"mine");

    fx.engine.delete_items(&[ids.auth]).await.unwrap();

    assert_eq!(fs::read(&notes).unwrap(), b"mine");
    assert!(
        !contains_path(&bin.received(), &notes),
        "{:?}",
        bin.received()
    );
    let folder_dir = fx.path("collections/shop/auth");
    assert!(
        !contains_path(&bin.received(), &folder_dir),
        "never a whole directory: {:?}",
        bin.received()
    );
    assert!(fx.path("collections/shop/auth").is_dir());
}

#[cfg(unix)]
#[tokio::test]
async fn ac08_k_failed_state_write_never_calls_the_bin_and_keeps_every_file() {
    use std::os::unix::fs::PermissionsExt;

    let (ws, ids) = shop();
    let bin = FakeBin::new();
    let fx = Fx::open(&ws, Some(bin.clone())).await;
    let before = files(fx.root());
    let dir = fx.path("collections/shop/auth");
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o555)).unwrap();

    let result = fx.engine.delete_items(&[ids.login]).await;

    fs::set_permissions(&dir, fs::Permissions::from_mode(0o755)).unwrap();
    assert!(result.is_err(), "write into a read-only folder must fail");
    assert!(bin.calls().is_empty(), "bin called: {:?}", bin.calls());
    assert_eq!(files(fx.root()), before);
}

#[tokio::test]
async fn ac08_l_engine_without_a_bin_deletes_directly() {
    let (ws, ids) = shop();
    let fx = Fx::open(&ws, None).await;
    let login = fx.path("collections/shop/auth/login.req.yaml");
    assert!(login.is_file());

    let receipt = fx.engine.delete_items(&[ids.login]).await.unwrap();

    assert!(!login.exists());
    assert!(!codes(&receipt.warnings).contains(&TRASH_UNAVAILABLE.to_string()));
    fx.engine.restore_deleted(receipt.undo).await.unwrap();
    assert!(login.is_file());
}
