//! AC-08 (commit by item key) and AC-20 (the `drop/` demo end to end).

use std::collections::BTreeSet;
use std::fs;
use std::sync::Arc;

use sendrook_model::ParentRef;

use crate::m4c::common::*;

#[tokio::test]
async fn ac08_a_default_keys_create_auth_petstore_and_local_not_checkout() {
    let (_tmp, drop) = drop_dir();
    let (fx, _ws) = empty_ws(&store()).await;
    let batch = preview(&fx, &[drop]).await;
    let report = commit(&fx, &batch, default_keys(&batch)).await;
    let roots = root_names(&fx).await;
    assert!(roots.contains(&"Auth".to_string()), "{roots:?}");
    assert!(roots.contains(&"Petstore".to_string()), "{roots:?}");
    assert!(!roots.contains(&"checkout".to_string()), "{roots:?}");
    let envs: Vec<String> = fx
        .engine
        .environments()
        .await
        .unwrap()
        .environments
        .iter()
        .map(|e| e.name.clone())
        .collect();
    assert!(envs.contains(&"Local".to_string()), "{envs:?}");
    for name in ["Auth", "Petstore"] {
        let id = id_of(&fx, name).await;
        assert!(report.created.contains(&id), "{name} not in {report:?}");
    }
}

#[tokio::test]
async fn ac08_b_all_keys_add_checkout_with_hosts_and_examples() {
    let (_tmp, drop) = drop_dir();
    let (fx, _ws) = empty_ws(&store()).await;
    let batch = preview(&fx, &[drop]).await;
    commit(&fx, &batch, all_keys(&batch)).await;
    let tree = fx.engine.tree().await.unwrap();
    let checkout = find_node(&tree.nodes, "checkout").expect("checkout collection");
    let hosts: Vec<&str> = checkout.children.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(hosts, ["api.shop.test", "cdn.shop.test"]);
    let file = fx.engine.item_file(checkout.id).unwrap();
    let dir = if file.is_dir() {
        file
    } else {
        file.parent().unwrap().to_path_buf()
    };
    assert_eq!(files_with(&dir, ".example.yaml").len(), 3);
}

#[tokio::test]
async fn ac08_c_har_cookie_and_authorization_reported_as_plaintext_secrets() {
    let (_tmp, drop) = drop_dir();
    let (fx, _ws) = empty_ws(&store()).await;
    let batch = preview(&fx, &[drop]).await;
    let report = commit(&fx, &batch, all_keys(&batch)).await;
    let leaks = with_code(&report.warnings, "secret.plaintext");
    let shown = format!("{leaks:?}");
    for request in ["GET /cart", "POST /checkout"] {
        assert!(shown.contains(request), "{request} not reported: {shown}");
    }
}

#[tokio::test]
async fn ac08_d_empty_or_unknown_include_rejected_writing_nothing() {
    let (_tmp, drop) = drop_dir();
    let (fx, _ws) = empty_ws(&store()).await;
    let batch = preview(&fx, &[drop]).await;
    let before = files(fx.root());
    let rev = fx.revision().await;
    let none = fx
        .engine
        .import_commit(batch.id, ParentRef::Workspace, vec![], rev)
        .await;
    assert_eq!(err_code(none), "import.nothing_selected");
    let e = err_of(
        fx.engine
            .import_commit(batch.id, ParentRef::Workspace, vec!["nope".into()], rev)
            .await,
    );
    assert_eq!(e.code(), "import.unknown_item");
    assert_eq!(e.args().get("key").map(String::as_str), Some("nope"));
    assert_eq!(files(fx.root()), before);
    assert_eq!(fx.revision().await, rev);
}

#[tokio::test]
async fn ac08_e_expired_id_or_stale_revision_rejected_writing_nothing() {
    let (_tmp, drop) = drop_dir();
    let (fx, _ws) = empty_ws(&store()).await;
    let old = preview(&fx, &[drop.join("swagger.json")]).await;
    let batch = preview(&fx, &[drop.join("swagger.json")]).await;
    let before = files(fx.root());
    let rev = fx.revision().await;
    let expired = fx
        .engine
        .import_commit(old.id, ParentRef::Workspace, all_keys(&old), rev)
        .await;
    assert_eq!(err_code(expired), "import.preview_expired");
    let stale = fx
        .engine
        .import_commit(batch.id, ParentRef::Workspace, all_keys(&batch), rev + 1)
        .await;
    assert_eq!(err_code(stale), "vars.stale_revision");
    assert_eq!(files(fx.root()), before);
}

#[tokio::test]
async fn ac08_f_one_delete_undoes_the_whole_import() {
    let (_tmp, drop) = drop_dir();
    let (fx, _ws) = empty_ws(&store()).await;
    let batch = preview(&fx, &[drop]).await;
    let report = commit(&fx, &batch, all_keys(&batch)).await;
    fx.engine.delete_items(&report.created).await.unwrap();
    let roots = root_names(&fx).await;
    for name in ["Auth", "checkout", "Petstore"] {
        assert!(!roots.contains(&name.to_string()), "{name} left: {roots:?}");
    }
}

#[tokio::test]
async fn ac08_g_empty_bruno_secret_and_unselected_secrets_never_stored() {
    let (tmp, drop) = drop_dir();
    let env = tmp.path().join("dev.postman_environment.json");
    fs::copy(
        repo_root().join("crates/import/tests/acceptance_m4/fixtures/dev.postman_environment.json"),
        &env,
    )
    .unwrap();
    let spy = Arc::new(SpyStore::default());
    let fx = open(&workspace(vec![]), spy_opts(&spy)).await;
    let batch = preview(&fx, &[drop.join("auth"), env]).await;
    let auth = source(&batch, "auth");
    let include: Vec<String> = auth.items.iter().map(|i| i.key.clone()).collect();
    commit(&fx, &batch, include).await;
    assert!(spy.values().is_empty(), "stored: {:?}", spy.values());
    let local = fx
        .engine
        .environments()
        .await
        .unwrap()
        .environments
        .into_iter()
        .find(|e| e.name == "Local")
        .expect("Local imported");
    let token = local.variables.iter().find(|v| v.key == "token").unwrap();
    assert!(token.secret);
    assert_eq!(token.value, "");
    assert!(grep_tree(fx.root(), "s3cr3t").is_empty());
}

#[tokio::test]
async fn ac08_h_same_collection_twice_is_two_collections() {
    let (tmp, drop) = drop_dir();
    let copy = tmp.path().join("copy");
    fs::create_dir_all(&copy).unwrap();
    fs::copy(drop.join("swagger.json"), copy.join("swagger.json")).unwrap();
    let (fx, _ws) = empty_ws(&store()).await;
    let batch = preview(&fx, &[drop.join("swagger.json"), copy.join("swagger.json")]).await;
    commit(&fx, &batch, all_keys(&batch)).await;
    let tree = fx.engine.tree().await.unwrap();
    let pets: Vec<_> = tree.nodes.iter().filter(|n| n.name == "Petstore").collect();
    assert_eq!(pets.len(), 2, "{:?}", root_names(&fx).await);
    assert_ne!(pets[0].id, pets[1].id);
    for p in pets {
        assert_eq!(request_count(p), 3);
    }
}

#[tokio::test]
async fn ac20_a_demo_creates_exactly_three_collections() {
    let (_tmp, drop) = drop_dir();
    let (fx, _ws) = empty_ws(&store()).await;
    let before = root_names(&fx).await.len();
    let batch = preview(&fx, &[drop]).await;
    commit(&fx, &batch, all_keys(&batch)).await;
    let roots = root_names(&fx).await;
    assert_eq!(roots.len(), before + 3, "{roots:?}");
    let got: BTreeSet<&str> = roots.iter().map(String::as_str).collect();
    for name in ["Auth", "checkout", "Petstore"] {
        assert!(got.contains(name), "{roots:?}");
    }
}

#[tokio::test]
async fn ac20_b_everything_skipped_or_changed_is_warned() {
    let (_tmp, drop) = drop_dir();
    let (fx, _ws) = empty_ws(&store()).await;
    let batch = preview(&fx, &[drop]).await;
    let report = commit(&fx, &batch, all_keys(&batch)).await;
    let mut all: Vec<sendrook_model::Diagnostic> =
        batch_warnings(&batch).into_iter().cloned().collect();
    all.extend(report.warnings.iter().cloned());
    let found = skipped(&all);
    assert!(
        found.contains(&("notes.txt".into(), "unknown_format".into())),
        "{found:?}"
    );
    assert!(
        found.contains(&("README.md".into(), "not_bru".into())),
        "{found:?}"
    );
    let found_codes: BTreeSet<String> = codes(&all).into_iter().collect();
    for code in [
        "import.har_pseudo_headers",
        "import.script_kept",
        "import.bruno_secret_empty",
        "import.swagger_form_file",
    ] {
        assert!(
            found_codes.contains(code),
            "{code} missing: {found_codes:?}"
        );
    }
}

#[tokio::test]
async fn ac20_c_every_batch_warning_has_a_location_or_file() {
    let (_tmp, drop) = drop_dir();
    let (fx, _ws) = empty_ws(&store()).await;
    let batch = preview(&fx, &[drop]).await;
    for w in batch_warnings(&batch) {
        let located = ["location", "file"]
            .iter()
            .any(|k| w.args.get(*k).is_some_and(|v| !v.is_empty()));
        assert!(located, "no location or file: {w:?}");
    }
}
