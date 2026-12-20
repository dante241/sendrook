//! Committing a batch by item key, the new batch error codes, and the `drop/` demo end
//! to end.
//!
//! | Clause  | Test |
//! |---------|------|
//! | AC-08.a | default_keys_create_auth_petstore_and_local_not_checkout |
//! | AC-08.b | all_keys_add_checkout_with_hosts_and_examples |
//! | AC-08.c | har_cookie_and_authorization_reported_as_plaintext |
//! | AC-08.d | empty_or_unknown_include_rejected_writing_nothing |
//! | AC-08.e | expired_id_or_stale_revision_rejected_writing_nothing |
//! | AC-08.f | one_delete_undoes_the_whole_import |
//! | AC-08.g | empty_bruno_secret_and_unselected_secrets_never_stored |
//! | AC-08.h | same_collection_twice_is_two_collections |
//! | AC-17.a | batch_error_codes_registered_and_translated |
//! | AC-20.a | demo_creates_exactly_three_collections |
//! | AC-20.b | demo_warns_everything_skipped_or_changed |
//! | AC-20.c | demo_batch_warnings_all_located |

use crate::import_batch_support;

use std::collections::BTreeSet;
use std::fs;
use std::sync::Arc;

use import_batch_support::*;
use sendrook_engine::ERROR_CODES;
use sendrook_model::{Diagnostic, ParentRef};

async fn env_names(fx: &Fx) -> Vec<String> {
    let snap = fx.engine.environments().await.unwrap();
    snap.environments.iter().map(|e| e.name.clone()).collect()
}

#[tokio::test]
async fn default_keys_create_auth_petstore_and_local_not_checkout() {
    let (_tmp, fx, batch) = drop_batch().await;
    let report = commit(&fx, &batch, default_keys(&batch)).await;
    let roots = root_names(&fx).await;
    assert!(!roots.contains(&"checkout".to_string()), "{roots:?}");
    assert!(env_names(&fx).await.contains(&"Local".to_string()));
    for name in ["Auth", "Petstore"] {
        let id = id_of(&fx, name).await;
        assert!(report.created.contains(&id), "{name} not in {report:?}");
    }
}

#[tokio::test]
async fn all_keys_add_checkout_with_hosts_and_examples() {
    let (_tmp, fx, batch) = drop_batch().await;
    commit(&fx, &batch, all_keys(&batch)).await;
    let tree = fx.engine.tree().await.unwrap();
    let checkout = find_node(&tree.nodes, "checkout").expect("checkout collection");
    let hosts: Vec<&str> = checkout.children.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(hosts, ["api.shop.test", "cdn.shop.test"]);
    let file = fx.engine.item_file(checkout.id).unwrap();
    let dir = if file.is_dir() {
        file.as_path()
    } else {
        file.parent().unwrap()
    };
    assert_eq!(files_with(dir, ".example.yaml").len(), 3);
}

#[tokio::test]
async fn har_cookie_and_authorization_reported_as_plaintext() {
    let (_tmp, fx, batch) = drop_batch().await;
    let report = commit(&fx, &batch, all_keys(&batch)).await;
    let shown = format!("{:?}", with_code(&report.warnings, "secret.plaintext"));
    for request in ["GET /cart", "POST /checkout"] {
        assert!(shown.contains(request), "{request} not reported: {shown}");
    }
}

#[tokio::test]
async fn empty_or_unknown_include_rejected_writing_nothing() {
    let (_tmp, fx, batch) = drop_batch().await;
    let before = files(fx.root());
    let rev = fx.revision().await;
    let engine = &fx.engine;
    let none = engine.import_commit(batch.id, ParentRef::Workspace, vec![], rev);
    assert_eq!(err_code(none.await), "import.nothing_selected");
    let nope = engine.import_commit(batch.id, ParentRef::Workspace, vec!["nope".into()], rev);
    let e = err_of(nope.await);
    assert_eq!(e.code(), "import.unknown_item");
    assert_eq!(e.args().get("key").map(String::as_str), Some("nope"));
    assert_eq!(files(fx.root()), before);
    assert_eq!(fx.revision().await, rev);
}

#[tokio::test]
async fn expired_id_or_stale_revision_rejected_writing_nothing() {
    let (tmp, drop) = drop_dir();
    let env = tmp.path().join("dev.postman_environment.json");
    fs::write(&env, postman_env()).unwrap();
    let spy = Arc::new(SpyStore::default());
    let fx = open(&workspace(vec![]), spy_opts(&spy)).await;
    let old = preview(&fx, &[drop.join("swagger.json")]).await;
    let batch = preview(&fx, &[drop.join("swagger.json"), env]).await;
    assert_eq!(batch.secret_names, ["token"]);
    let before = files(fx.root());
    let rev = fx.revision().await;
    let engine = &fx.engine;
    let expired = engine.import_commit(old.id, ParentRef::Workspace, all_keys(&old), rev);
    assert_eq!(err_code(expired.await), "import.preview_expired");
    let keys = all_keys(&batch);
    let stale = engine.import_commit(batch.id, ParentRef::Workspace, keys, rev + 1);
    assert_eq!(err_code(stale.await), "vars.stale_revision");
    assert_eq!(files(fx.root()), before);
    assert!(spy.values().is_empty(), "stored: {:?}", spy.values());
}

#[tokio::test]
async fn one_delete_undoes_the_whole_import() {
    let (_tmp, fx, batch) = drop_batch().await;
    let report = commit(&fx, &batch, all_keys(&batch)).await;
    fx.engine.delete_items(&report.created).await.unwrap();
    let roots = root_names(&fx).await;
    for name in ["Auth", "checkout", "Petstore"] {
        assert!(!roots.contains(&name.to_string()), "{name} left: {roots:?}");
    }
}

#[tokio::test]
async fn empty_bruno_secret_and_unselected_secrets_never_stored() {
    let (tmp, drop) = drop_dir();
    let env = tmp.path().join("dev.postman_environment.json");
    fs::write(&env, postman_env()).unwrap();
    let spy = Arc::new(SpyStore::default());
    let fx = open(&workspace(vec![]), spy_opts(&spy)).await;
    let batch = preview(&fx, &[drop.join("auth"), env]).await;
    assert!(String::from_utf8_lossy(&postman_env()).contains("s3cr3t"));
    assert_eq!(batch.secret_names, ["token"]);
    assert_eq!(source(&batch, "dev.postman_environment.json").secrets, 1);
    let include = source(&batch, "auth").items.iter().map(|i| i.key.clone());
    commit(&fx, &batch, include.collect()).await;
    assert!(spy.values().is_empty(), "stored: {:?}", spy.values());
    let envs = fx.engine.environments().await.unwrap().environments;
    let local = envs.into_iter().find(|e| e.name == "Local").expect("Local");
    let token = local.variables.iter().find(|v| v.key == "token").unwrap();
    assert!(token.secret);
    assert_eq!(token.value, "");
    assert!(grep_tree(fx.root(), "s3cr3t").is_empty());
}

#[tokio::test]
async fn same_collection_twice_is_two_collections() {
    let (tmp, drop) = drop_dir();
    let copy = tmp.path().join("copy/swagger.json");
    fs::create_dir_all(copy.parent().unwrap()).unwrap();
    fs::copy(drop.join("swagger.json"), &copy).unwrap();
    let (fx, _ws) = empty_ws(&store()).await;
    let batch = preview(&fx, &[drop.join("swagger.json"), copy]).await;
    commit(&fx, &batch, all_keys(&batch)).await;
    let tree = fx.engine.tree().await.unwrap();
    let pets: Vec<_> = tree.nodes.iter().filter(|n| n.name == "Petstore").collect();
    assert_eq!(pets.len(), 2, "{:?}", root_names(&fx).await);
    assert_ne!(pets[0].id, pets[1].id);
    assert!(pets.iter().all(|p| request_count(p) == 3));
}

#[test]
fn batch_error_codes_registered_and_translated() {
    let ftl = |lang: &str| text(&repo_root().join(format!("locales/{lang}/errors.ftl")));
    let (en, vi) = (ftl("en"), ftl("vi"));
    for code in [
        "import.too_many_files",
        "import.batch_too_large",
        "import.no_sources",
        "import.nothing_selected",
        "import.unknown_item",
    ] {
        assert!(ERROR_CODES.contains(&code), "{code} not in ERROR_CODES");
        let key = format!("\n{} =", code.replace('.', "-"));
        assert!(en.contains(&key), "en lacks {code}");
        assert!(vi.contains(&key), "vi lacks {code}");
    }
}

#[tokio::test]
async fn demo_creates_exactly_three_collections() {
    let (_tmp, fx, batch) = drop_batch().await;
    let before = root_names(&fx).await.len();
    commit(&fx, &batch, all_keys(&batch)).await;
    let roots = root_names(&fx).await;
    assert_eq!(roots.len(), before + 3, "{roots:?}");
    let got: BTreeSet<&str> = roots.iter().map(String::as_str).collect();
    assert!(
        ["Auth", "checkout", "Petstore"]
            .iter()
            .all(|n| got.contains(n))
    );
}

#[tokio::test]
async fn demo_warns_everything_skipped_or_changed() {
    let (_tmp, fx, batch) = drop_batch().await;
    let report = commit(&fx, &batch, all_keys(&batch)).await;
    let mut all: Vec<Diagnostic> = batch_warnings(&batch).into_iter().cloned().collect();
    all.extend(report.warnings);
    let found = skipped(&all);
    for skip in pairs(&[("notes.txt", "unknown_format"), ("README.md", "not_bru")]) {
        assert!(found.contains(&skip), "{skip:?} not in {found:?}");
    }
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
async fn demo_batch_warnings_all_located() {
    let (_tmp, _fx, batch) = drop_batch().await;
    for w in batch_warnings(&batch) {
        let has = |k: &str| w.args.get(k).is_some_and(|v| !v.is_empty());
        assert!(has("location") || has("file"), "no location or file: {w:?}");
    }
}
