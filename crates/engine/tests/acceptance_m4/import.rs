//! AC-02.c–f (Postman environment/globals committed into a workspace + store), AC-05.f
//! (`import_curl` regression) and AC-07 (preview → commit → undo through the engine).

use std::fs;
use std::sync::Arc;

use sendrook_engine::SharedOptions;
use sendrook_model::{
    Auth, BearerAuth, Environment, ImportFormat, ImportItemKind, Item, NodeKind, ParentRef,
};
use sendrook_storage::SecretStore;

use crate::m4::common::*;

fn warning_args<'a>(
    warnings: &'a [sendrook_model::Diagnostic],
    code: &str,
) -> Vec<&'a std::collections::BTreeMap<String, String>> {
    warnings
        .iter()
        .filter(|w| w.code == code)
        .map(|w| &w.args)
        .collect()
}

fn env_names(snapshot: &sendrook_model::EnvironmentSnapshot) -> Vec<String> {
    snapshot
        .environments
        .iter()
        .map(|e| e.name.clone())
        .collect()
}

#[tokio::test]
async fn ac02_c_secret_row_on_disk_value_in_store_only() {
    let store = store();
    let (fx, ws) = empty(&store).await;
    let report = import(&fx, DEV, ParentRef::Workspace).await;
    assert_eq!(report.environments.len(), 1);
    let env_id = report.environments[0];

    let doc = yaml(&fx.path("environments/dev.env.yaml"));
    let token = doc["variables"]
        .as_array()
        .expect("variables")
        .iter()
        .find(|v| v["key"] == "token")
        .expect("token row");
    assert_eq!(token["secret"], true);
    assert_eq!(token["value"], "");

    assert_eq!(
        got(&store, &store_key(ws.id, &env_id.to_string(), "token")).as_deref(),
        Some("s3cr3t")
    );
    assert!(
        grep_tree(fx.root(), "s3cr3t").is_empty(),
        "secret value on disk: {:?}",
        grep_tree(fx.root(), "s3cr3t")
    );
}

#[tokio::test]
async fn ac02_d_env_name_clash_renamed_never_an_error() {
    let store = store();
    let ws = ws_env(vec![], environment("dev", vec![var("a", "1")]));
    let fx = open(&ws, opts(&store)).await;

    let first = import(&fx, DEV, ParentRef::Workspace).await;
    let renamed = warning_args(&first.warnings, "import.env_renamed");
    assert_eq!(renamed.len(), 1, "{:?}", first.warnings);
    assert_eq!(renamed[0].get("from").map(String::as_str), Some("Dev"));
    assert_eq!(renamed[0].get("to").map(String::as_str), Some("Dev (2)"));

    let second = import(&fx, DEV, ParentRef::Workspace).await;
    let renamed = warning_args(&second.warnings, "import.env_renamed");
    assert_eq!(renamed.len(), 1, "{:?}", second.warnings);
    assert_eq!(renamed[0].get("to").map(String::as_str), Some("Dev (3)"));

    let names = env_names(&fx.engine.environments().await.unwrap());
    for want in ["dev", "Dev (2)", "Dev (3)"] {
        assert!(names.contains(&want.to_string()), "{names:?}");
    }
}

#[tokio::test]
async fn ac02_e_existing_global_kept_new_keys_appended() {
    let store = store();
    let mut ws = workspace(vec![]);
    ws.variables = vec![var("baseUrl", "keep")];
    let fx = open(&ws, opts(&store)).await;

    let report = import(&fx, GLOBALS, ParentRef::Workspace).await;
    let exists = warning_args(&report.warnings, "import.global_exists");
    assert_eq!(exists.len(), 1, "{:?}", report.warnings);
    assert_eq!(exists[0].get("key").map(String::as_str), Some("baseUrl"));

    let globals = fx.engine.environments().await.unwrap().globals;
    let rows: Vec<(&str, &str)> = globals
        .iter()
        .map(|v| (v.key.as_str(), v.value.as_str()))
        .collect();
    assert_eq!(rows[0], ("baseUrl", "keep"));
    let keys: Vec<&str> = rows.iter().map(|(k, _)| *k).collect();
    assert_eq!(keys, ["baseUrl", "apiKey", "region"]);
    assert_eq!(
        got(&store, &store_key(ws.id, "globals", "apiKey")).as_deref(),
        Some("g-s3cr3t")
    );
}

#[tokio::test]
async fn ac02_f_demo_imported_env_sends_list_orders_with_secret_token() {
    let srv = serve_ok();
    let store = store();
    let (fx, _ws) = empty(&store).await;
    import(&fx, SHOP, ParentRef::Workspace).await;
    let report = import(&fx, DEV, ParentRef::Workspace).await;
    let env_id = report.environments[0];
    fx.select(env_id).await;

    let snap = fx.engine.environments().await.unwrap();
    let mut dev: Environment = snap
        .environments
        .iter()
        .find(|e| e.id == env_id)
        .cloned()
        .unwrap();
    for v in &mut dev.variables {
        if v.key == "baseUrl" {
            v.value = srv.base.clone();
        }
    }
    fx.engine
        .save_environment(dev, snap.revision)
        .await
        .unwrap();

    let list = id_of(&fx, "List orders").await;
    let (response, _, _) = fx.ok(list).await;
    assert_eq!(response.status, 200);
    let hit = srv.last();
    assert_eq!(hit.method, "GET");
    assert_eq!(hit.target, "/orders?page=1");
    assert_eq!(
        hit.header("authorization").as_deref(),
        Some("Bearer s3cr3t")
    );
}

#[tokio::test]
async fn ac05_f_import_curl_replaces_draft_keeping_id_and_name() {
    let r = request("Ping", "GET", "https://a.test/ping");
    let id = r.id;
    let fx = Fx::open(&workspace(vec![collection("Api", vec![Item::Request(r)])])).await;
    let (draft, _) = fx
        .engine
        .import_curl(id, "curl -X PUT https://x.test")
        .await
        .unwrap();
    assert_eq!(draft.request.id, id);
    assert_eq!(draft.request.name, "Ping");
    assert_eq!(draft.request.method, "PUT");
    assert_eq!(draft.request.url, "https://x.test");
    assert!(draft.dirty);
}

#[tokio::test]
async fn ac07_a_preview_counts_only_and_writes_nothing() {
    let store = store();
    let (fx, _ws) = empty(&store).await;
    let before = files(fx.root());
    let rev = fx.revision().await;

    let batch = preview(&fx, import_fixture(SHOP)).await;
    let p = &batch.sources[0];
    assert_eq!(p.format, Some(ImportFormat::PostmanCollection));
    assert_eq!(p.items.len(), 1, "{:?}", p.items);
    let c = &p.items[0];
    assert_eq!(c.kind, ImportItemKind::Collection);
    assert_eq!((c.folders, c.requests, p.examples, p.secrets), (2, 6, 1, 0));
    let set: std::collections::BTreeSet<&str> =
        p.warnings.iter().map(|w| w.code.as_str()).collect();
    assert_eq!(
        set,
        std::collections::BTreeSet::from([
            "import.file_outside_workspace",
            "import.auth_unsupported",
        ])
    );
    assert_eq!(files(fx.root()), before, "preview wrote files");
    assert_eq!(fx.revision().await, rev);

    let env = preview(&fx, import_fixture(DEV)).await;
    let env = &env.sources[0];
    let kinds: Vec<ImportItemKind> = env.items.iter().map(|i| i.kind).collect();
    assert_eq!((kinds, env.secrets), (vec![ImportItemKind::Environment], 1));
    assert_eq!(files(fx.root()), before);
}

#[tokio::test]
async fn ac07_b_commit_writes_tree_example_body_and_bumps_revision_once() {
    let store = store();
    let (fx, _ws) = empty(&store).await;
    let report = import(&fx, SHOP, ParentRef::Workspace).await;

    let tree = fx.engine.tree().await.unwrap();
    let shop = node(&tree, "Shop API");
    assert_eq!(shop.kind, NodeKind::Collection);
    assert_eq!(report.created, vec![shop.id]);
    assert_eq!(child_names(shop), ["Auth", "Orders"]);
    assert_eq!(
        child_names(node(&tree, "Orders")),
        [
            "List orders",
            "Get order",
            "Upload receipt",
            "Create order",
            "Legacy"
        ]
    );
    assert!(
        find_node(&report.tree.nodes, "Shop API").is_some(),
        "report carries the new tree"
    );
    assert!(
        files(fx.root()).values().any(|b| b == b"{\"id\":1}"),
        "no example body file with {{\"id\":1}}"
    );

    let rev = fx.revision().await;
    import(&fx, DEV, ParentRef::Workspace).await;
    assert_eq!(fx.revision().await, rev + 1);
}

#[tokio::test]
async fn ac07_c_commit_under_folder_turns_collection_into_folder() {
    let store = store();
    let base = collection("Base", vec![Item::Folder(folder("F", vec![]))]);
    let ws = workspace(vec![base]);
    let fx = open(&ws, opts(&store)).await;
    let f = id_of(&fx, "F").await;

    let report = import(&fx, SHOP, ParentRef::Folder(f)).await;
    let tree = fx.engine.tree().await.unwrap();
    let f_node = node(&tree, "F");
    assert_eq!(child_names(f_node), ["Shop API"]);
    let shop = &f_node.children[0];
    assert_eq!(shop.kind, NodeKind::Folder);
    assert_eq!(report.created, vec![shop.id]);
    assert_eq!(child_names(shop), ["Auth", "Orders"]);
    assert_eq!(tree.nodes.len(), 1, "no new top-level collection");

    let cfg = fx.engine.item_config(shop.id).await.unwrap();
    assert!(
        cfg.variables
            .iter()
            .any(|v| v.key == "baseUrl" && v.value == "https://api.shop.test"),
        "{:?}",
        cfg.variables
    );
    assert!(
        matches!(&cfg.auth, Auth::Bearer(BearerAuth { token, .. }) if token == "{{token}}"),
        "{:?}",
        cfg.auth
    );
}

#[tokio::test]
async fn ac07_d_undo_deletes_created_items_and_keeps_env() {
    let store = store();
    let (fx, _ws) = empty(&store).await;
    let before = item_files(&fx);
    let env = import(&fx, DEV, ParentRef::Workspace).await;
    let report = import(&fx, SHOP, ParentRef::Workspace).await;
    assert_ne!(item_files(&fx), before);

    fx.engine.delete_items(&report.created).await.unwrap();
    assert_eq!(item_files(&fx), before);
    let snap = fx.engine.environments().await.unwrap();
    assert!(
        snap.environments
            .iter()
            .any(|e| e.id == env.environments[0]),
        "imported env must stay: {:?}",
        env_names(&snap)
    );
}

#[tokio::test]
async fn ac07_e_expired_preview_and_stale_revision_write_nothing() {
    let store = store();
    let (fx, _ws) = empty(&store).await;
    let before = files(fx.root());
    let old = preview(&fx, import_fixture(SHOP)).await;
    let new = preview(&fx, import_fixture(SHOP)).await;
    assert_ne!(old.id, new.id);
    let rev = fx.revision().await;
    assert_eq!(
        err_code(
            fx.engine
                .import_commit(old.id, ParentRef::Workspace, keys(&old), rev)
                .await
        ),
        "import.preview_expired"
    );
    assert_eq!(files(fx.root()), before);

    fx.engine
        .set_globals(vec![var("g", "1")], rev)
        .await
        .unwrap();
    let before = files(fx.root());
    let latest = preview(&fx, import_fixture(SHOP)).await;
    assert_eq!(
        err_code(
            fx.engine
                .import_commit(latest.id, ParentRef::Workspace, keys(&latest), rev)
                .await
        ),
        "vars.stale_revision"
    );
    assert_eq!(files(fx.root()), before);
}

#[tokio::test]
async fn ac07_f_locked_store_fails_before_writing() {
    let ws = workspace(vec![]);
    let fx = open(
        &ws,
        SharedOptions {
            secret_store: std::sync::Arc::new(sendrook_storage::OneStore(
                Arc::new(LockedStore) as Arc<dyn SecretStore>
            )),
            ..SharedOptions::new(sendrook_test_support::memory_stores())
        },
    )
    .await;
    let before = files(fx.root());
    let p = preview(&fx, import_fixture(DEV)).await;
    let rev = fx.revision().await;
    assert_eq!(
        err_code(
            fx.engine
                .import_commit(p.id, ParentRef::Workspace, keys(&p), rev)
                .await
        ),
        "secret.locked"
    );
    assert_eq!(files(fx.root()), before);
}

#[tokio::test]
async fn ac07_g_plaintext_credential_in_imported_request_warns() {
    let store = store();
    let (fx, _ws) = empty(&store).await;
    let p = fx
        .engine
        .import_preview_text(
            "curl https://x.test/me -H 'Authorization: Bearer abcdef0123456789abcdef'".into(),
        )
        .await
        .unwrap();
    let report = fx
        .engine
        .import_commit(p.id, ParentRef::Workspace, keys(&p), fx.revision().await)
        .await
        .unwrap();
    assert!(
        codes(&report.warnings).contains(&"secret.plaintext".to_string()),
        "{:?}",
        report.warnings
    );
}

#[tokio::test]
async fn ac07_h_too_large_unreadable_and_no_secret_in_errors() {
    let store = store();
    let (fx, _ws) = empty(&store).await;
    let tmp = tempfile::tempdir().unwrap();

    let big = tmp.path().join("big.json");
    fs::write(&big, vec![b' '; 52_428_801]).unwrap();
    let (code, args) = source_error(&preview(&fx, big).await);
    assert_eq!(code, "import.too_large");
    assert_eq!(args.get("limit").map(String::as_str), Some("52428800"));

    let missing = tmp.path().join("missing.json");
    let (code, args) = source_error(&preview(&fx, missing).await);
    assert_eq!(code, "import.unreadable");
    assert!(
        args.get("path").is_some_and(|p| p.contains("missing.json")),
        "{args:?}"
    );

    let leaky = tmp.path().join("leaky.json");
    fs::write(
        &leaky,
        "{\n  \"info\": {\"name\": \"x\"},\n  \"token\": \"s3cr3t\" \"oops\"\n}\n",
    )
    .unwrap();
    let batch = preview(&fx, leaky).await;
    assert_eq!(source_error(&batch).0, "import.json");
    let shown = format!("{batch:?}");
    assert!(!shown.contains("s3cr3t"), "{shown}");
}

#[tokio::test]
async fn ac07_i_preview_text_curl() {
    let store = store();
    let (fx, _ws) = empty(&store).await;
    let p = fx
        .engine
        .import_preview_text("curl https://x.test".into())
        .await
        .unwrap();
    assert_eq!(p.sources[0].format, Some(ImportFormat::Curl));
    assert_eq!(p.sources[0].items[0].requests, 1);
}
