//! T12: engine import — preview (counts only) → commit (tree + env + globals in one write,
//! secret values into the injected `MemoryStore`, example bodies, leak scan) → undo by
//! `delete_items`, plus `import_curl` sharing the cURL parser.
//!
//! Fixtures under `tests/fixtures/import/` are hand-built for a made-up "Shop API".
//! Everything talks to 127.0.0.1 only (AR-101); no OS keychain is touched.
//!
//! Clauses: AC-02.c, AC-02.d, AC-02.e, AC-02.f, AC-05.f, AC-07.a, AC-07.b, AC-07.c,
//! AC-07.d, AC-07.e, AC-07.f, AC-07.g, AC-07.h, AC-07.i, AC-03.d.

#[path = "acceptance_m3b/common.rs"]
mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

use common::*;
use sendrook_engine::SharedOptions;
use sendrook_model::{
    Auth, BearerAuth, Diagnostic, Environment, EnvironmentSnapshot, ImportBatch, ImportFormat,
    ImportItemKind, ImportReport, Item, NodeKind, ParentRef, TreeNode, Workspace, WorkspaceTree,
};
use sendrook_storage::{MemoryStore, SecretError, SecretStore};

// ---------------------------------------------------------------- fixtures

const SHOP: &str = "shop.postman_collection.json";
const DEV: &str = "dev.postman_environment.json";
const GLOBALS: &str = "workspace.postman_globals.json";

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/import")
        .join(name)
}

/// Empty saved workspace opened on an engine with the injected `store`.
async fn empty(store: &Arc<MemoryStore>) -> (Fx, Workspace) {
    let ws = workspace(vec![]);
    let fx = open(&ws, opts(store)).await;
    (fx, ws)
}

/// Previews fixture `name` and commits every item under `parent` at the current vars
/// revision.
async fn import(fx: &Fx, name: &str, parent: ParentRef) -> ImportReport {
    let batch = preview(fx, fixture(name)).await;
    fx.engine
        .import_commit(batch.id, parent, keys(&batch), fx.revision().await)
        .await
        .unwrap_or_else(|e| panic!("commit {name}: {e:?}"))
}

/// The pending batch of the one file `path`.
async fn preview(fx: &Fx, path: PathBuf) -> ImportBatch {
    fx.engine
        .import_preview_paths(vec![path])
        .await
        .unwrap_or_else(|e| panic!("preview: {e:?}"))
}

/// Every item key of `batch`.
fn keys(batch: &ImportBatch) -> Vec<String> {
    let items = batch.sources.iter().flat_map(|s| s.items.iter());
    items.map(|i| i.key.clone()).collect()
}

/// The error code and args of the only source of `batch`.
fn source_error(batch: &ImportBatch) -> (String, BTreeMap<String, String>) {
    assert_eq!(batch.sources.len(), 1, "{batch:?}");
    let s = &batch.sources[0];
    let e = s
        .error
        .as_ref()
        .unwrap_or_else(|| panic!("no error: {s:?}"));
    (e.code.clone(), e.detail.clone())
}

fn find_node<'a>(nodes: &'a [TreeNode], name: &str) -> Option<&'a TreeNode> {
    nodes.iter().find_map(|n| {
        if n.name == name {
            Some(n)
        } else {
            find_node(&n.children, name)
        }
    })
}

fn node<'a>(tree: &'a WorkspaceTree, name: &str) -> &'a TreeNode {
    find_node(&tree.nodes, name).unwrap_or_else(|| panic!("no node {name} in {tree:#?}"))
}

fn child_names(n: &TreeNode) -> Vec<&str> {
    n.children.iter().map(|c| c.name.as_str()).collect()
}

/// Relative paths of the request / folder / collection files under the workspace root.
fn item_files(fx: &Fx) -> Vec<String> {
    files(fx.root())
        .into_keys()
        .filter(|k| {
            k.ends_with(".req.yaml")
                || k.ends_with("_folder.yaml")
                || k.ends_with("_collection.yaml")
        })
        .collect()
}

fn warning_args<'a>(
    warnings: &'a [Diagnostic],
    code: &str,
) -> Vec<&'a std::collections::BTreeMap<String, String>> {
    warnings
        .iter()
        .filter(|w| w.code == code)
        .map(|w| &w.args)
        .collect()
}

fn env_names(snapshot: &EnvironmentSnapshot) -> Vec<String> {
    (snapshot.environments.iter())
        .map(|e| e.name.clone())
        .collect()
}

/// A secret store that is always locked.
struct LockedStore;

impl SecretStore for LockedStore {
    fn get(&self, _key: &str) -> Result<Option<String>, SecretError> {
        Err(SecretError::Locked)
    }

    fn set(&self, _key: &str, _value: &str) -> Result<(), SecretError> {
        Err(SecretError::Locked)
    }

    fn delete(&self, _key: &str) -> Result<(), SecretError> {
        Err(SecretError::Locked)
    }
}

// ---------------------------------------------------------------- AC-02

/// AC-02.c: commit env Dev → `environments/dev.env.yaml` has `secret: true`, `value: ""` for
/// `token`; store key `sendrook/<workspace_id>/<env_id>/token` = `s3cr3t`; no file under the
/// root contains `s3cr3t`.
#[tokio::test]
async fn ac_02_c_env_secret_row_on_disk_value_only_in_store() {
    let store = store();
    let (fx, ws) = empty(&store).await;
    let report = import(&fx, DEV, ParentRef::Workspace).await;
    assert_eq!(report.environments.len(), 1, "{report:?}");
    let env_id = report.environments[0];

    let doc = yaml(&fx.path("environments/dev.env.yaml"));
    let token = doc["variables"]
        .as_array()
        .expect("variables")
        .iter()
        .find(|v| v["key"] == "token")
        .expect("token row");
    assert_eq!(token["secret"], true, "{doc:#}");
    assert_eq!(token["value"], "", "{doc:#}");

    assert_eq!(
        got(&store, &store_key(ws.id, &env_id.to_string(), "token")).as_deref(),
        Some("s3cr3t")
    );
    let hits = grep_tree(fx.root(), "s3cr3t");
    assert!(hits.is_empty(), "secret value on disk: {hits:?}");
}

/// AC-02 (AR-80): a globals `type: secret` value goes to the store under scope `globals`,
/// never to a workspace file.
#[tokio::test]
async fn ac_02_globals_secret_value_only_in_store() {
    let store = store();
    let (fx, ws) = empty(&store).await;
    import(&fx, GLOBALS, ParentRef::Workspace).await;

    assert_eq!(
        got(&store, &store_key(ws.id, "globals", "apiKey")).as_deref(),
        Some("g-s3cr3t")
    );
    let hits = grep_tree(fx.root(), "g-s3cr3t");
    assert!(hits.is_empty(), "secret value on disk: {hits:?}");
}

/// AC-02.d: workspace already has env `dev` → import is named `Dev (2)` with warning
/// `import.env_renamed {from: "Dev", to: "Dev (2)"}`; importing again → `Dev (3)`; never an
/// error.
#[tokio::test]
async fn ac_02_d_edge_env_name_clash_renamed_dev_2_then_dev_3() {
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
    assert_eq!(renamed[0].get("from").map(String::as_str), Some("Dev"));
    assert_eq!(renamed[0].get("to").map(String::as_str), Some("Dev (3)"));

    let names = env_names(&fx.engine.environments().await.unwrap());
    for want in ["dev", "Dev (2)", "Dev (3)"] {
        assert!(names.iter().any(|n| n == want), "{want} missing: {names:?}");
    }
}

/// AC-02.e: globals already have `baseUrl = keep` → stays `keep` + warning
/// `import.global_exists {key: "baseUrl"}`; new keys are appended at the end.
#[tokio::test]
async fn ac_02_e_edge_existing_global_kept_new_keys_appended() {
    let store = store();
    let mut ws = workspace(vec![]);
    ws.variables = vec![var("baseUrl", "keep")];
    let fx = open(&ws, opts(&store)).await;

    let report = import(&fx, GLOBALS, ParentRef::Workspace).await;
    let exists = warning_args(&report.warnings, "import.global_exists");
    assert_eq!(exists.len(), 1, "{:?}", report.warnings);
    assert_eq!(exists[0].get("key").map(String::as_str), Some("baseUrl"));

    let globals = fx.engine.environments().await.unwrap().globals;
    let keys: Vec<&str> = globals.iter().map(|v| v.key.as_str()).collect();
    assert_eq!(keys, ["baseUrl", "apiKey", "region"]);
    assert_eq!(globals[0].value, "keep");
}

/// AC-02.f: import Shop API + env Dev, select Dev, point its `baseUrl` at a local server,
/// send `List orders` → the server receives `GET /orders?page=1` with
/// `Authorization: Bearer s3cr3t`.
#[tokio::test]
async fn ac_02_f_demo_imported_env_sends_list_orders_with_secret_token() {
    let srv = serve_ok();
    let store = store();
    let (fx, _ws) = empty(&store).await;
    import(&fx, SHOP, ParentRef::Workspace).await;
    let report = import(&fx, DEV, ParentRef::Workspace).await;
    let env_id = report.environments[0];
    fx.select(env_id).await;

    let snap = fx.engine.environments().await.unwrap();
    let mut dev: Environment = (snap.environments.iter())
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

    let list = node(&fx.engine.tree().await.unwrap(), "List orders").id;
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

// ---------------------------------------------------------------- AC-05.f

/// AC-05.f: `import_curl(id, "curl -X PUT https://x.test")` replaces the draft of `id`,
/// keeping id + name, method `PUT`.
#[tokio::test]
async fn ac_05_f_import_curl_replaces_draft_keeping_id_and_name() {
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
}

// ---------------------------------------------------------------- AC-07

/// AC-07.a: previewing `<shop.json>` → one source `{format: PostmanCollection}` offering one
/// collection item (folders 2, requests 6) and nothing else, examples 1, secrets 0; warning
/// codes as a set = `{import.file_outside_workspace, import.auth_unsupported}`
/// (its only event is a `test` script, imported typed); no workspace file changes a
/// byte, `vars_revision` unchanged.
#[tokio::test]
async fn ac_07_a_preview_file_counts_only_and_writes_nothing() {
    let store = store();
    let (fx, _ws) = empty(&store).await;
    let before = files(fx.root());
    let rev = fx.revision().await;

    let batch = preview(&fx, fixture(SHOP)).await;
    let p = &batch.sources[0];
    assert_eq!(p.format, Some(ImportFormat::PostmanCollection));
    assert_eq!(p.items.len(), 1, "{:?}", p.items);
    let c = &p.items[0];
    assert_eq!(c.kind, ImportItemKind::Collection);
    assert_eq!((c.folders, c.requests, p.examples, p.secrets), (2, 6, 1, 0));
    let set: BTreeSet<&str> = p.warnings.iter().map(|w| w.code.as_str()).collect();
    assert_eq!(
        set,
        BTreeSet::from(["import.file_outside_workspace", "import.auth_unsupported",])
    );
    assert_eq!(files(fx.root()), before, "preview wrote files");
    assert_eq!(fx.revision().await, rev);
}

/// AC-07.b: commit under `ParentRef::Workspace` → `workspace_tree` has collection `Shop API`
/// with the AC-01.a tree; `ImportReport.created = [<collection id>]`.
#[tokio::test]
async fn ac_07_b_commit_writes_shop_api_tree_and_reports_created_collection() {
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
}

/// AC-07.b: the imported example has a body file with bytes `{"id":1}`.
#[tokio::test]
async fn ac_07_b_commit_writes_example_body_file() {
    let store = store();
    let (fx, _ws) = empty(&store).await;
    import(&fx, SHOP, ParentRef::Workspace).await;
    assert!(
        files(fx.root()).values().any(|b| b == b"{\"id\":1}"),
        "no file with bytes {{\"id\":1}} under {:?}",
        files(fx.root()).keys().collect::<Vec<_>>()
    );
}

/// AC-07.b: importing an environment bumps `vars_revision` by exactly 1.
#[tokio::test]
async fn ac_07_b_env_import_bumps_vars_revision_by_one() {
    let store = store();
    let (fx, _ws) = empty(&store).await;
    let rev = fx.revision().await;
    import(&fx, DEV, ParentRef::Workspace).await;
    assert_eq!(fx.revision().await, rev + 1);
}

/// AC-07.c: `ParentRef::Folder(f)` → the collection becomes folder `Shop API` under `f`,
/// carrying the collection's variables and auth.
#[tokio::test]
async fn ac_07_c_commit_under_folder_turns_collection_into_folder() {
    let store = store();
    let base = collection("Base", vec![Item::Folder(folder("F", vec![]))]);
    let fx = open(&workspace(vec![base]), opts(&store)).await;
    let f = node(&fx.engine.tree().await.unwrap(), "F").id;

    let report = import(&fx, SHOP, ParentRef::Folder(f)).await;
    let tree = fx.engine.tree().await.unwrap();
    let f_node = node(&tree, "F");
    assert_eq!(child_names(f_node), ["Shop API"]);
    let shop = &f_node.children[0];
    assert_eq!(shop.kind, NodeKind::Folder);
    assert_eq!(report.created, vec![shop.id]);
    assert_eq!(
        tree.nodes.len(),
        1,
        "no new top-level collection: {tree:#?}"
    );

    let cfg = fx.engine.item_config(shop.id).await.unwrap();
    assert!(
        (cfg.variables.iter()).any(|v| v.key == "baseUrl" && v.value == "https://api.shop.test"),
        "{:?}",
        cfg.variables
    );
    assert!(
        matches!(&cfg.auth, Auth::Bearer(BearerAuth { token, .. }) if token == "{{token}}"),
        "{:?}",
        cfg.auth
    );
}

/// AC-07.d: `delete_items(&report.created)` → request/folder/collection files as before the
/// import; the imported environment stays.
#[tokio::test]
async fn ac_07_d_undo_restores_item_files_and_keeps_env() {
    let store = store();
    let (fx, _ws) = empty(&store).await;
    let before = item_files(&fx);
    let env = import(&fx, DEV, ParentRef::Workspace).await;
    let report = import(&fx, SHOP, ParentRef::Workspace).await;
    assert_ne!(item_files(&fx), before, "import wrote no item files");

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

/// AC-07.e: a newer preview, then commit with the old id → `import.preview_expired`; no file
/// written.
#[tokio::test]
async fn ac_07_e_edge_old_preview_id_expired_writes_nothing() {
    let store = store();
    let (fx, _ws) = empty(&store).await;
    let before = files(fx.root());
    let old = preview(&fx, fixture(SHOP)).await;
    let new = preview(&fx, fixture(SHOP)).await;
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
}

/// AC-07.e: an old `expected_vars_revision` → `vars.stale_revision`; no file written.
#[tokio::test]
async fn ac_07_e_edge_stale_vars_revision_writes_nothing() {
    let store = store();
    let (fx, _ws) = empty(&store).await;
    let stale = fx.revision().await;
    fx.engine
        .set_globals(vec![var("g", "1")], stale)
        .await
        .unwrap();
    let before = files(fx.root());
    let p = preview(&fx, fixture(SHOP)).await;
    assert_eq!(
        err_code(
            fx.engine
                .import_commit(p.id, ParentRef::Workspace, keys(&p), stale)
                .await
        ),
        "vars.stale_revision"
    );
    assert_eq!(files(fx.root()), before);
}

/// AC-07.f: locked store while the import has a secret → `secret.locked`; workspace file list
/// unchanged.
#[tokio::test]
async fn ac_07_f_edge_locked_store_fails_and_writes_nothing() {
    let fx = open(
        &workspace(vec![]),
        SharedOptions {
            secret_store: std::sync::Arc::new(sendrook_storage::OneStore(
                Arc::new(LockedStore) as Arc<dyn SecretStore>
            )),
            ..SharedOptions::new(sendrook_test_support::memory_stores())
        },
    )
    .await;
    let before: Vec<String> = files(fx.root()).into_keys().collect();
    let p = preview(&fx, fixture(DEV)).await;
    let rev = fx.revision().await;
    assert_eq!(
        err_code(
            fx.engine
                .import_commit(p.id, ParentRef::Workspace, keys(&p), rev)
                .await
        ),
        "secret.locked"
    );
    assert_eq!(files(fx.root()).into_keys().collect::<Vec<_>>(), before);
}

/// AC-07.g: an imported request with the literal header
/// `Authorization: Bearer abcdef0123456789abcdef` → `ImportReport.warnings` has
/// `secret.plaintext`.
#[tokio::test]
async fn ac_07_g_plaintext_authorization_header_warns_secret_plaintext() {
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
        codes(&report.warnings)
            .iter()
            .any(|c| c == "secret.plaintext"),
        "{:?}",
        report.warnings
    );
}

/// AC-07.h: a file larger than 50 MiB → `import.too_large {limit: "52428800"}`.
#[tokio::test]
async fn ac_07_h_edge_file_over_50_mib_too_large() {
    let store = store();
    let (fx, _ws) = empty(&store).await;
    let tmp = tempfile::tempdir().unwrap();
    let big = tmp.path().join("big.json");
    fs::File::create(&big).unwrap().set_len(52_428_801).unwrap();
    let (code, args) = source_error(&preview(&fx, big).await);
    assert_eq!(code, "import.too_large");
    assert_eq!(args.get("limit").map(String::as_str), Some("52428800"));
}

/// AC-07.h: an unreadable path → `import.unreadable {path}`.
#[tokio::test]
async fn ac_07_h_edge_unreadable_path() {
    let store = store();
    let (fx, _ws) = empty(&store).await;
    let tmp = tempfile::tempdir().unwrap();
    let missing = tmp.path().join("missing.json");
    let (code, args) = source_error(&preview(&fx, missing).await);
    assert_eq!(code, "import.unreadable");
    assert!(
        args.get("path").is_some_and(|p| p.contains("missing.json")),
        "{args:?}"
    );
}

/// AC-07.h (AR-72): an import error never carries a secret value of the file in its message
/// or args.
#[tokio::test]
async fn ac_07_h_error_carries_no_secret_value() {
    let store = store();
    let (fx, _ws) = empty(&store).await;
    let tmp = tempfile::tempdir().unwrap();
    let broken = tmp.path().join("broken.json");
    fs::write(
        &broken,
        "{\n  \"name\": \"Dev\",\n  \"values\": [{\"key\": \"token\", \"value\": \"s3cr3t\" \"type\": \"secret\"}],\n  \"_postman_variable_scope\": \"environment\"\n}\n",
    )
    .unwrap();
    let batch = preview(&fx, broken).await;
    let shown = format!("{batch:?}");
    assert!(!shown.contains("s3cr3t"), "{shown}");
}

/// AC-07.i: `import_preview_text("curl https://x.test")` → `format: Curl`, `requests: 1`.
#[tokio::test]
async fn ac_07_i_preview_text_curl() {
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

/// AC-03.d: previewing the import crate's `old.postman_collection.json` (collection
/// pre-request + `Get` post-response) → `ImportSource.scripts` = 2 non-empty blocks.
#[tokio::test]
async fn ac_03_d_preview_counts_non_empty_script_blocks() {
    let store = store();
    let (fx, _ws) = empty(&store).await;
    let old = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../import/tests/fixtures/postman/old.postman_collection.json");
    let batch = preview(&fx, old).await;
    assert_eq!(batch.sources[0].scripts, 2, "{:?}", batch.sources[0]);
}

/// AC-03.d: `ImportSource.scripts` counts blocks, not nodes — one request with both a
/// prerequest and a test event counts 2.
#[tokio::test]
async fn ac_03_d_preview_counts_each_block_of_one_request() {
    let store = store();
    let (fx, _ws) = empty(&store).await;
    let text = serde_json::json!({
        "info": {
            "name": "Two Blocks",
            "schema": "https://schema.getpostman.com/json/collection/v2.1.0/collection.json"
        },
        "item": [{
            "name": "Both",
            "request": {"method": "GET", "url": "https://x.test/"},
            "event": [
                {"listen": "prerequest", "script": {"type": "text/javascript", "exec": ["pm.variables.set(\"a\", \"1\");"]}},
                {"listen": "test", "script": {"type": "text/javascript", "exec": ["pm.test(\"t\", () => {});"]}}
            ]
        }]
    });
    let batch = fx
        .engine
        .import_preview_text(text.to_string())
        .await
        .unwrap();
    assert_eq!(
        batch.sources[0].format,
        Some(ImportFormat::PostmanCollection)
    );
    assert_eq!(batch.sources[0].scripts, 2, "{:?}", batch.sources[0]);
}
