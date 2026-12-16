// Generating and syncing a collection from a spec through the engine: links kept on
// save and dropped from duplicates (AC-02), generate commit (AC-14.b–h), the default
// commit of scenario S (AC-15.d–h), deletions and unknown keys (AC-16.c–d), guards
// (AC-19.a–e), undo and workspace events (AC-20.a–f), sync after a spec rename (AC-04.j),
// after a comment-only edit (AC-21.b) and of a deleted spec (AC-21.d).
//
// Scenario S (fixture block): generate from `PETS_V1`, then the user renames
// `List pets` → `All pets`, adds header `X-Trace: 1` (on) to `Get pet`, adds the
// post-response script `pm.test("ok", () => {})` to `Create pet`, renames folder
// `pets` → `Pet ops`, adds collection variable `token = abc`; then `PETS_V2` is written
// over `specs/pets.yaml` outside the app. Default selection (contract › Khoá của plan):
// `include` = every `add:`/`upd:`/`mov:` key, `theirs` = `[]`.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use sendrook_engine::{Engine, EngineError, EngineShared, SharedOptions, TrashBin};
use sendrook_model::{
    Collection, Folder, Id, Item, KeyValue, ParentRef, Request, RequestEdit, Scripts, SyncPlan,
    SyncReport, TreeNode, Variable, Workspace, WorkspaceEvent, WorkspaceTemplate,
};
use sendrook_spec::fixture::{PETS_SWAGGER2, PETS_V1, PETS_V2};
use sendrook_storage::{MemoryStore, SecretStore};
use serde_json::{Value, json};
use tempfile::TempDir;
use tokio::sync::broadcast::Receiver;
use tokio::time::{Instant, timeout};

const PETS: &str = "specs/pets.yaml";
const POST_SCRIPT: &str = r#"pm.test("ok", () => {})"#;
/// Listening window when exactly one event is expected (no fixed sleep for results).
const QUIET: Duration = Duration::from_millis(2500);

/// A trash bin moving every path into its own temp folder, recording the paths.
struct Bin {
    store: TempDir,
    got: Mutex<Vec<PathBuf>>,
}

impl TrashBin for Bin {
    fn trash(&self, paths: &[PathBuf]) -> io::Result<()> {
        for p in paths {
            let mut got = self.got.lock().unwrap();
            let name = p.file_name().unwrap().to_string_lossy().into_owned();
            fs::rename(p, self.store.path().join(format!("{}-{name}", got.len())))?;
            got.push(p.clone());
        }
        Ok(())
    }
}

struct Fx {
    _tmp: TempDir,
    root: PathBuf,
    data: TempDir,
    bin: Arc<Bin>,
    engine: Engine,
}

fn engine(data: &Path, bin: &Arc<Bin>) -> Engine {
    let options = SharedOptions {
        secret_store: Some(Arc::new(MemoryStore::default()) as Arc<dyn SecretStore>),
        settings_path: Some(data.join("settings.json")),
        data_dir: Some(data.to_path_buf()),
        ..SharedOptions::default()
    };
    Engine::with_shared(EngineShared::new(options).unwrap())
        .with_trash(bin.clone() as Arc<dyn TrashBin>)
}

/// A new trusted workspace with `specs/pets.yaml` = `text`.
async fn fx(text: &str) -> Fx {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().canonicalize().unwrap().join("spec-api");
    let data = tempfile::tempdir().unwrap();
    let bin = Arc::new(Bin {
        store: tempfile::tempdir().unwrap(),
        got: Mutex::new(vec![]),
    });
    let engine = engine(data.path(), &bin);
    engine
        .create_workspace(&root, "spec-api", WorkspaceTemplate::Empty)
        .await
        .unwrap();
    let fx = Fx {
        _tmp: tmp,
        root,
        data,
        bin,
        engine,
    };
    fx.put(PETS, text);
    fx
}

impl Fx {
    fn put(&self, rel: &str, text: &str) {
        let p = self.root.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, text).unwrap();
    }

    /// Same workspace on a new engine; `edit` runs on the saved model in between.
    async fn reopen(self, edit: impl FnOnce(&mut Workspace)) -> Fx {
        let Fx {
            _tmp,
            root,
            data,
            bin,
            engine: old,
        } = self;
        drop(old);
        let mut opened = sendrook_workspace::open(&root).unwrap();
        edit(&mut opened.workspace);
        sendrook_workspace::save(&opened.workspace, &root, &mut opened.file_index).unwrap();
        let engine = engine(data.path(), &bin);
        engine.open_workspace(&root).await.unwrap();
        Fx {
            _tmp,
            root,
            data,
            bin,
            engine,
        }
    }

    async fn vars(&self) -> u64 {
        self.engine.environments().await.unwrap().revision
    }

    async fn id(&self, name: &str) -> Id {
        node(&self.engine.tree().await.unwrap().nodes, name)
            .unwrap_or_else(|| panic!("no node {name}"))
            .id
    }

    fn model(&self) -> Workspace {
        sendrook_workspace::open(&self.root).unwrap().workspace
    }

    fn request(&self, id: Id) -> Request {
        find_request(&self.model(), id).unwrap_or_else(|| panic!("no request {id}"))
    }

    fn collection(&self, id: Id) -> Collection {
        let ws = self.model();
        ws.collections.into_iter().find(|c| c.id == id).unwrap()
    }

    fn folder(&self, id: Id) -> Folder {
        fn find(items: &[Item], id: Id) -> Option<Folder> {
            items.iter().find_map(|i| match i {
                Item::Folder(f) if f.id == id => Some(f.clone()),
                Item::Folder(f) => find(&f.items, id),
                Item::Request(_) => None,
            })
        }
        let ws = self.model();
        ws.collections
            .iter()
            .find_map(|c| find(&c.items, id))
            .unwrap()
    }

    fn base_url(&self, collection: Id) -> Option<String> {
        let c = self.collection(collection);
        c.variables
            .into_iter()
            .find(|v| v.key == "baseUrl")
            .map(|v| v.value)
    }

    /// Every file under `collections/` with its bytes.
    fn files(&self) -> BTreeMap<PathBuf, Vec<u8>> {
        fn walk(dir: &Path, out: &mut BTreeMap<PathBuf, Vec<u8>>) {
            let Ok(entries) = fs::read_dir(dir) else {
                return;
            };
            for e in entries {
                let p = e.unwrap().path();
                if p.is_dir() {
                    walk(&p, out);
                } else {
                    out.insert(p.clone(), fs::read(&p).unwrap());
                }
            }
        }
        let mut out = BTreeMap::new();
        walk(&self.root.join("collections"), &mut out);
        out
    }

    async fn preview(&self, collection: Option<Id>) -> SyncPlan {
        self.engine
            .spec_sync_preview(PETS, collection)
            .await
            .unwrap()
    }

    async fn commit(
        &self,
        plan: &SyncPlan,
        include: Vec<String>,
        theirs: Vec<String>,
    ) -> Result<SyncReport, EngineError> {
        let vars = self.vars().await;
        self.engine
            .spec_sync_commit(plan.id, include, theirs, vars)
            .await
    }

    /// Preview into `collection` committed with the default keys.
    async fn sync(&self, collection: Option<Id>) -> SyncReport {
        let plan = self.preview(collection).await;
        self.commit(&plan, default_include(&plan), vec![])
            .await
            .unwrap()
    }

    async fn stale(&self, path: &str) -> Vec<bool> {
        let list = self.engine.spec_list().await.unwrap();
        let entry = list.into_iter().find(|e| e.path == path).unwrap();
        entry.collections.iter().map(|l| l.stale).collect()
    }
}

struct S {
    fx: Fx,
    collection: Id,
    list: Id,
    create: Id,
    get: Id,
}

async fn scenario_s() -> S {
    Box::pin(build_s()).await
}

async fn build_s() -> S {
    let fx = fx(PETS_V1).await;
    fx.sync(None).await;
    let e = &fx.engine;
    let (collection, folder) = (fx.id("Pets API").await, fx.id("pets").await);
    let list = fx.id("List pets").await;
    let (create, get) = (fx.id("Create pet").await, fx.id("Get pet").await);
    e.rename_item(list, "All pets").await.unwrap();
    let headers = RequestEdit::Headers(vec![kv("X-Trace", "1")]);
    e.edit_request(get, headers).await.unwrap();
    e.save_request(get).await.unwrap();
    let scripts = Scripts {
        post_response: POST_SCRIPT.into(),
        ..Scripts::default()
    };
    e.edit_request(create, RequestEdit::Scripts(scripts))
        .await
        .unwrap();
    e.save_request(create).await.unwrap();
    e.rename_item(folder, "Pet ops").await.unwrap();
    let c = e.item_config(collection).await.unwrap();
    let mut variables = c.variables;
    variables.push(var("token", "abc"));
    e.set_item_config(collection, variables, c.headers, c.auth, c.revision)
        .await
        .unwrap();
    fx.put(PETS, PETS_V2);
    S {
        fx,
        collection,
        list,
        create,
        get,
    }
}

impl S {
    async fn commit_default(&self) -> SyncReport {
        self.fx.sync(Some(self.collection)).await
    }
}

fn default_include(plan: &SyncPlan) -> Vec<String> {
    let added = plan.added.iter().map(|a| a.key.clone());
    let updated = plan.updated.iter().map(|u| u.key.clone());
    let moved = plan.moved.iter().map(|m| m.key.clone());
    added.chain(updated).chain(moved).collect()
}

fn kv(key: &str, value: &str) -> KeyValue {
    KeyValue {
        key: key.into(),
        value: value.into(),
        enabled: true,
        description: None,
        extra: Default::default(),
    }
}

fn var(key: &str, value: &str) -> Variable {
    serde_json::from_value(json!({"key": key, "value": value})).unwrap()
}

fn code(e: EngineError) -> String {
    e.code().to_string()
}

fn node<'a>(nodes: &'a [TreeNode], name: &str) -> Option<&'a TreeNode> {
    nodes.iter().find_map(|n| {
        if n.name == name {
            Some(n)
        } else {
            node(&n.children, name)
        }
    })
}

fn find_request(ws: &Workspace, id: Id) -> Option<Request> {
    ws.collections
        .iter()
        .flat_map(|c| requests(&c.items))
        .find(|r| r.id == id)
}

fn requests(items: &[Item]) -> Vec<Request> {
    items
        .iter()
        .flat_map(|i| match i {
            Item::Request(r) => vec![r.clone()],
            Item::Folder(f) => requests(&f.items),
        })
        .collect()
}

fn openapi(extra: &sendrook_model::Extra) -> Value {
    extra.get("openapi").cloned().unwrap_or(Value::Null)
}

fn rows(kvs: &[KeyValue]) -> Vec<(&str, &str, bool)> {
    kvs.iter()
        .map(|p| (p.key.as_str(), p.value.as_str(), p.enabled))
        .collect()
}

fn is_hex16(v: &Value) -> bool {
    let s = v.as_str().unwrap_or_default();
    s.len() == 16 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// Every event received during `window`.
async fn collect<T: Clone>(rx: &mut Receiver<T>, window: Duration) -> Vec<T> {
    let deadline = Instant::now() + window;
    let mut out = vec![];
    while let Ok(Ok(v)) = timeout(
        deadline.saturating_duration_since(Instant::now()),
        rx.recv(),
    )
    .await
    {
        out.push(v);
    }
    out
}

// ---------------------------------------------------------------- AC-02

#[tokio::test(flavor = "multi_thread")]
async fn ac02_a_b_synced_links_survive_load_and_save_in_format_10() {
    let fx = fx(PETS_V1).await;
    fx.sync(None).await;
    // Edge of AC-02: a workspace in format 10 with only linked items stays 10.
    let fx = fx.reopen(|ws| ws.format_version = 10).await;
    let list = fx.id("List pets").await;
    // The files of a linked request, folder and collection, each with its `openapi:` key.
    let mut items = vec![];
    for id in [list, fx.id("pets").await, fx.id("Pets API").await] {
        let file = fx.engine.item_file(id).unwrap();
        let bytes = fs::read(&file).unwrap();
        assert!(
            String::from_utf8_lossy(&bytes).contains("openapi:"),
            "{file:?}"
        );
        items.push((file, bytes));
    }
    let before = fx.files();
    let mut opened = sendrook_workspace::open(&fx.root).unwrap();
    sendrook_workspace::save(&opened.workspace, &fx.root, &mut opened.file_index).unwrap();
    for (file, bytes) in &items {
        assert_eq!(&fs::read(file).unwrap(), bytes, "{file:?}");
    }
    assert_eq!(fx.files(), before);
    fx.engine.rename_item(list, "Pets").await.unwrap();
    let ws = fx.model();
    assert_eq!(ws.format_version, 10);
    assert!(openapi(&ws.collections[0].extra)["spec"].is_string());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac02_c_d_duplicates_drop_only_the_openapi_key() {
    let fx = fx(PETS_V1).await;
    let report = fx.sync(None).await;
    let fx = fx
        .reopen(|ws| {
            let c = &mut ws.collections[0];
            c.extra.insert("x-team".into(), json!("core"));
            let Item::Folder(f) = &mut c.items[0] else {
                panic!("no folder")
            };
            f.extra.insert("x-team".into(), json!("core"));
            let Item::Request(r) = &mut f.items[0] else {
                panic!("no request")
            };
            r.extra.insert("x-team".into(), json!("core"));
        })
        .await;
    let (folder, list) = (fx.id("pets").await, fx.id("List pets").await);
    let e = &fx.engine;
    let (rc, _) = e.duplicate_item(list, "List copy").await.unwrap();
    let (fc, _) = e.duplicate_item(folder, "pets copy").await.unwrap();
    let (cc, _) = e.duplicate_item(report.collection, "copy").await.unwrap();
    let r = fx.request(rc);
    assert_eq!(openapi(&r.extra), Value::Null);
    assert_eq!(r.extra.get("x-team"), Some(&json!("core")));
    let f = fx.folder(fc);
    assert_eq!(openapi(&f.extra), Value::Null);
    assert_eq!(f.extra.get("x-team"), Some(&json!("core")));
    assert!(
        requests(&f.items)
            .iter()
            .all(|r| openapi(&r.extra).is_null())
    );
    let c = fx.collection(cc);
    assert_eq!(openapi(&c.extra), Value::Null);
    assert_eq!(c.extra.get("x-team"), Some(&json!("core")));
    for item in &c.items {
        if let Item::Folder(f) = item {
            assert_eq!(openapi(&f.extra), Value::Null);
        }
    }
    assert!(
        requests(&c.items)
            .iter()
            .all(|r| openapi(&r.extra).is_null())
    );
    // The originals keep their links.
    assert!(openapi(&fx.request(list).extra)["operation"].is_string());
    assert_eq!(openapi(&fx.folder(folder).extra), json!({"tag": "pets"}));
    assert_eq!(
        openapi(&fx.collection(report.collection).extra)["spec"],
        json!(PETS)
    );
}

// ---------------------------------------------------------------- AC-14

#[tokio::test(flavor = "multi_thread")]
async fn ac14_b_generate_writes_the_imported_requests_under_folder_pets() {
    let fx = fx(PETS_V1).await;
    let report = fx.sync(None).await;
    let c = fx.collection(report.collection);
    assert_eq!(c.name, "Pets API");
    assert_eq!(
        fx.base_url(c.id).as_deref(),
        Some("https://pets.example.test/v1")
    );
    let [Item::Folder(folder)] = c.items.as_slice() else {
        panic!("not one folder: {:?}", c.items)
    };
    assert_eq!(folder.name, "pets");
    let root = sendrook_import::openapi::decode(PETS_V1.as_bytes()).unwrap();
    let imported = sendrook_import::openapi::from_value(&root).unwrap();
    let want = requests(&imported.collections[0].items);
    let got = requests(&folder.items);
    assert_eq!(got.len(), 3);
    for (mut g, mut w) in got.into_iter().zip(want) {
        g.id = w.id;
        g.extra.clear();
        w.extra.clear();
        assert_eq!(g, w);
    }
    assert_eq!(
        fx.request(fx.id("Get pet").await).url,
        "{{baseUrl}}/pets/:id"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_c_links_on_requests_collection_and_folder() {
    let fx = fx(PETS_V1).await;
    let report = fx.sync(None).await;
    let groups = [
        "name",
        "url",
        "params",
        "headers",
        "body",
        "auth",
        "description",
    ];
    for (name, operation) in [
        ("List pets", "GET /pets"),
        ("Create pet", "POST /pets"),
        ("Get pet", "GET /pets/{id}"),
    ] {
        let link = openapi(&fx.request(fx.id(name).await).extra);
        assert_eq!(link["operation"], json!(operation));
        let sync = link["sync"].as_object().unwrap();
        let mut keys: Vec<&str> = sync.keys().map(String::as_str).collect();
        keys.sort();
        let mut want = groups.to_vec();
        want.sort();
        assert_eq!(keys, want, "{name}");
        assert!(sync.values().all(is_hex16), "{link}");
    }
    let link = openapi(&fx.collection(report.collection).extra);
    assert_eq!(link["spec"], json!(PETS));
    assert!(is_hex16(&link["spec_hash"]), "{link}");
    let mut keys: Vec<&str> = link["sync"]
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort();
    assert_eq!(keys, ["base_url", "description", "name"]);
    let folder = fx.folder(fx.id("pets").await);
    assert_eq!(openapi(&folder.extra), json!({"tag": "pets"}));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_d_e_example_written_and_report_names_collection_and_requests() {
    let fx = fx(PETS_V1).await;
    let report = fx.sync(None).await;
    let list = fx.id("List pets").await;
    let examples = fx.engine.example_list(list).await.unwrap();
    assert_eq!(examples.len(), 1, "{examples:?}");
    assert_eq!(examples[0].status, 200);
    assert_eq!(report.collection, fx.id("Pets API").await);
    let mut created = report.created.clone();
    created.sort();
    let mut want = vec![list, fx.id("Create pet").await, fx.id("Get pet").await];
    want.sort();
    assert_eq!(created, want);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_f_second_generate_gets_slug_pets_api_2() {
    let fx = fx(PETS_V1).await;
    let first = fx.sync(None).await;
    let second = fx.sync(None).await;
    assert_ne!(first.collection, second.collection);
    let named = fx
        .model()
        .collections
        .iter()
        .filter(|c| c.name == "Pets API")
        .count();
    assert_eq!(named, 2);
    let rel = |p: &PathBuf| {
        p.strip_prefix(fx.root.join("collections"))
            .unwrap()
            .to_owned()
    };
    assert!(
        fx.files().keys().any(|p| rel(p)
            .components()
            .any(|c| c.as_os_str().to_string_lossy().starts_with("pets-api-2"))),
        "{:?}",
        fx.files().keys().collect::<Vec<_>>()
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_g_empty_selection_without_relink_writes_nothing() {
    let fx = fx(PETS_V1).await;
    let before = fx.files();
    let plan = fx.preview(None).await;
    assert!(!plan.relink);
    let e = fx.commit(&plan, vec![], vec![]).await.unwrap_err();
    assert_eq!(code(e), "spec.nothing_selected");
    assert_eq!(fx.files(), before);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_h_importer_auth_warning_comes_before_sync_warnings() {
    let text = format!(
        "{}components:\n  securitySchemes:\n    oidc:\n      type: openIdConnect\n      openIdConnectUrl: https://id.example.test/.well-known/openid-configuration\n",
        PETS_V1.replacen(
            "      operationId: listPets\n",
            "      operationId: listPets\n      security:\n        - oidc: []\n",
            1
        )
    );
    let fx = fx(&text).await;
    let plan = fx.preview(None).await;
    let codes: Vec<&str> = plan.warnings.iter().map(|w| w.code.as_str()).collect();
    let auth = codes.iter().position(|c| *c == "import.auth_unsupported");
    let auth = auth.unwrap_or_else(|| panic!("{codes:?}"));
    if let Some(sync) = codes.iter().position(|c| c.starts_with("spec.sync_")) {
        assert!(auth < sync, "{codes:?}");
    }
}

// ---------------------------------------------------------------- AC-15

#[tokio::test(flavor = "multi_thread")]
async fn ac15_d_e_default_commit_keeps_ours_and_applies_params() {
    let s = scenario_s().await;
    s.commit_default().await;
    let list = s.fx.request(s.list);
    assert_eq!(list.name, "All pets");
    let params = rows(&list.params);
    assert!(params.iter().any(|p| p.0 == "limit" && p.2), "{params:?}");
    assert!(params.iter().any(|p| p.0 == "offset" && !p.2), "{params:?}");
    assert_eq!(rows(&s.fx.request(s.get).headers), [("X-Trace", "1", true)]);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac15_f_create_kept_delete_added_to_pet_ops_base_url_v2() {
    let s = scenario_s().await;
    let report = s.commit_default().await;
    assert!(
        find_request(&s.fx.model(), s.create).is_some(),
        "Create pet gone"
    );
    assert_eq!(s.fx.request(s.create).scripts.post_response, POST_SCRIPT);
    let delete = s.fx.id("Delete pet").await;
    assert_eq!(report.created, [delete]);
    let d = s.fx.request(delete);
    assert_eq!(
        (d.method.as_str(), d.url.as_str()),
        ("DELETE", "{{baseUrl}}/pets/:id")
    );
    let folder = s.fx.folder(s.fx.id("Pet ops").await);
    assert!(requests(&folder.items).iter().any(|r| r.id == delete));
    assert_eq!(
        s.fx.base_url(s.collection).as_deref(),
        Some("https://pets.example.test/v2")
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac15_g_user_data_ids_and_order_survive_commit_and_undo() {
    let s = scenario_s().await;
    let keep = |fx: &Fx| {
        let c = fx.collection(s.collection);
        let token = c
            .variables
            .iter()
            .any(|v| v.key == "token" && v.value == "abc");
        let reqs: Vec<_> = requests(&c.items)
            .into_iter()
            .filter(|r| [s.list, s.create, s.get].contains(&r.id))
            .map(|r| (r.id, r.assertions, r.settings))
            .collect();
        (token, reqs)
    };
    // Ids of every request of the collection in tree order.
    let order = |fx: &Fx| -> Vec<Id> {
        let c = fx.collection(s.collection);
        requests(&c.items).into_iter().map(|r| r.id).collect()
    };
    let before = keep(&s.fx);
    assert!(before.0);
    let ids = order(&s.fx);
    assert_eq!(ids.len(), 3);
    let examples = s.fx.engine.example_list(s.list).await.unwrap();
    assert_eq!(examples.len(), 1);
    let report = s.commit_default().await;
    assert_eq!(keep(&s.fx), before);
    // The existing requests keep their ids and relative order; the new one is extra.
    let now: Vec<Id> = order(&s.fx)
        .into_iter()
        .filter(|id| !report.created.contains(id))
        .collect();
    assert_eq!(now, ids);
    assert_eq!(s.fx.engine.example_list(s.list).await.unwrap(), examples);
    s.fx.engine.spec_sync_undo(report.undo).await.unwrap();
    assert_eq!(keep(&s.fx), before);
    assert_eq!(order(&s.fx), ids);
    assert_eq!(s.fx.engine.example_list(s.list).await.unwrap(), examples);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac15_h_preview_after_commit_is_unchanged_but_the_orphan() {
    let s = scenario_s().await;
    s.commit_default().await;
    let plan = s.fx.preview(Some(s.collection)).await;
    assert!(
        plan.added.is_empty() && plan.updated.is_empty(),
        "{plan:#?}"
    );
    assert!(
        plan.conflicts.is_empty() && plan.moved.is_empty(),
        "{plan:#?}"
    );
    let orphans: Vec<Id> = plan.orphaned.iter().map(|o| o.request).collect();
    assert_eq!(orphans, [s.create]);
    // `unchanged` is a count; the three are the other requests of the collection:
    // All pets, Get pet and Delete pet.
    assert_eq!(plan.unchanged, 3);
    let delete = s.fx.id("Delete pet").await;
    let mut rest: Vec<Id> = requests(&s.fx.collection(s.collection).items)
        .into_iter()
        .map(|r| r.id)
        .filter(|id| *id != s.create)
        .collect();
    rest.sort();
    let mut want = vec![s.list, s.get, delete];
    want.sort();
    assert_eq!(rest, want);
    assert_eq!(s.fx.request(s.list).name, "All pets");
    assert!(!plan.relink);
}

// ---------------------------------------------------------------- AC-16

#[tokio::test(flavor = "multi_thread")]
async fn ac16_c_included_orphan_goes_to_trash_and_restores() {
    let s = scenario_s().await;
    let plan = s.fx.preview(Some(s.collection)).await;
    let mut include = default_include(&plan);
    include.push(format!("del:{}", s.create));
    let file = s.fx.engine.item_file(s.create).unwrap();
    let mut rx = s.fx.engine.subscribe();
    let report = s.fx.commit(&plan, include, vec![]).await.unwrap();
    assert_eq!(report.deleted, [s.create]);
    assert!(find_request(&s.fx.model(), s.create).is_none());
    assert!(s.fx.bin.got.lock().unwrap().contains(&file), "not trashed");
    // The commit's one event names the deleted request as removed.
    let events: Vec<WorkspaceEvent> = collect(&mut rx, QUIET).await;
    assert_eq!(events.len(), 1, "{events:#?}");
    assert_eq!(events[0].removed, [s.create]);
    let undo = report.delete_undo.expect("delete_undo");
    s.fx.engine.restore_deleted(undo).await.unwrap();
    assert_eq!(s.fx.request(s.create).scripts.post_response, POST_SCRIPT);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac16_d_unknown_keys_are_refused_and_write_nothing() {
    let s = scenario_s().await;
    let plan = s.fx.preview(Some(s.collection)).await;
    let before = s.fx.files();
    let bad = "add:PATCH /nowhere".to_string();
    let mut include = default_include(&plan);
    include.push(bad.clone());
    let e = s.fx.commit(&plan, include, vec![]).await.unwrap_err();
    assert_eq!(
        (e.code(), e.args().get("key").cloned()),
        ("spec.sync_unknown_item", Some(bad))
    );
    assert_eq!(s.fx.files(), before);
    let bad = format!("con:{}:name", s.create);
    let e =
        s.fx.commit(&plan, vec![], vec![bad.clone()])
            .await
            .unwrap_err();
    assert_eq!(
        (e.code(), e.args().get("key").cloned()),
        ("spec.sync_unknown_item", Some(bad))
    );
    assert_eq!(s.fx.files(), before);
}

// ---------------------------------------------------------------- AC-19

#[tokio::test(flavor = "multi_thread")]
async fn ac19_a_b_c_commit_guards() {
    let fx = fx(PETS_V1).await;
    let before = fx.files();
    // a: spec changed after the preview.
    let plan = fx.preview(None).await;
    fx.put(PETS, &format!("{PETS_V1}# changed\n"));
    let e = fx.commit(&plan, default_include(&plan), vec![]).await;
    assert_eq!(code(e.unwrap_err()), "spec.sync_expired");
    assert_eq!(fx.files(), before);
    // b: a newer preview replaces the older one.
    let old = fx.preview(None).await;
    let new = fx.preview(None).await;
    let e = fx.commit(&old, default_include(&old), vec![]).await;
    assert_eq!(code(e.unwrap_err()), "spec.sync_expired");
    // c: wrong variables revision.
    let wrong = fx.vars().await + 1;
    let e = fx
        .engine
        .spec_sync_commit(new.id, default_include(&new), vec![], wrong)
        .await;
    assert_eq!(code(e.unwrap_err()), "vars.stale_revision");
    // Nothing written by any of the refused commits.
    assert_eq!(fx.files(), before);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac19_d_unusable_specs_are_refused_at_preview() {
    let fx = fx(PETS_V1).await;
    fx.put("specs/broken.yaml", "openapi: 3.0.3\npaths: [\n");
    fx.put("specs/old.json", PETS_SWAGGER2);
    fx.put(
        "specs/next.yaml",
        &PETS_V1.replacen("openapi: 3.0.3", "openapi: 3.2.0", 1),
    );
    fx.put("specs/readme.yaml", "title: x\n");
    let e = |p: &'static str| fx.engine.spec_sync_preview(p, None);
    assert_eq!(
        code(e("specs/broken.yaml").await.unwrap_err()),
        "spec.syntax"
    );
    for (path, version) in [("specs/old.json", "2.0"), ("specs/next.yaml", "3.2.0")] {
        let err = e(path).await.unwrap_err();
        assert_eq!(err.code(), "spec.version_unsupported");
        assert_eq!(err.args().get("version").map(String::as_str), Some(version));
    }
    assert_eq!(
        code(e("specs/readme.yaml").await.unwrap_err()),
        "spec.not_openapi"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac19_e_spec_change_on_disk_never_writes_collections() {
    let fx = fx(PETS_V1).await;
    fx.sync(None).await;
    let before = fx.files();
    fx.put(PETS, PETS_V2);
    // The clause's own window: byte-equal after 2 s.
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert_eq!(fx.files(), before);
}

// ---------------------------------------------------------------- AC-20

#[tokio::test(flavor = "multi_thread")]
async fn ac20_a_undo_restores_v1_and_trashes_the_added_request() {
    let s = scenario_s().await;
    let report = s.commit_default().await;
    let delete = s.fx.id("Delete pet").await;
    let file = s.fx.engine.item_file(delete).unwrap();
    let undone = s.fx.engine.spec_sync_undo(report.undo).await.unwrap();
    assert_eq!(undone.warnings, vec![]);
    assert_eq!(rows(&s.fx.request(s.list).params), [("limit", "", false)]);
    assert_eq!(
        s.fx.base_url(s.collection).as_deref(),
        Some("https://pets.example.test/v1")
    );
    assert!(find_request(&s.fx.model(), delete).is_none());
    assert!(s.fx.bin.got.lock().unwrap().contains(&file), "not trashed");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac20_b_request_edited_after_sync_is_skipped_with_a_warning() {
    let s = scenario_s().await;
    let report = s.commit_default().await;
    let url = "https://mine.example.test/pets";
    let e = &s.fx.engine;
    e.edit_request(s.list, RequestEdit::Url(url.into()))
        .await
        .unwrap();
    e.save_request(s.list).await.unwrap();
    let delete = s.fx.id("Delete pet").await;
    let undone = e.spec_sync_undo(report.undo).await.unwrap();
    let stale: Vec<_> = undone
        .warnings
        .iter()
        .filter(|w| w.code == "spec.sync_undo_stale")
        .map(|w| w.args.get("name").cloned())
        .collect();
    assert_eq!(
        stale,
        [Some("All pets".to_string())],
        "{:?}",
        undone.warnings
    );
    assert_eq!(s.fx.request(s.list).url, url);
    // The rest is still undone: the collection's base URL and the added request.
    assert_eq!(
        s.fx.base_url(s.collection).as_deref(),
        Some("https://pets.example.test/v1")
    );
    assert!(find_request(&s.fx.model(), delete).is_none());
    assert_eq!(rows(&s.fx.request(s.get).headers), [("X-Trace", "1", true)]);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac20_c_d_undo_of_generate_trashes_the_collection_once() {
    let fx = fx(PETS_V1).await;
    let report = fx.sync(None).await;
    let file = fx.engine.item_file(report.collection).unwrap();
    fx.engine.spec_sync_undo(report.undo).await.unwrap();
    assert!(
        fx.model()
            .collections
            .iter()
            .all(|c| c.id != report.collection)
    );
    let got = fx.bin.got.lock().unwrap().clone();
    assert!(got.iter().any(|p| file.starts_with(p)), "{got:?}");
    let e = fx.engine.spec_sync_undo(report.undo).await.unwrap_err();
    assert_eq!(code(e), "engine.undo_expired");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac20_e_commit_and_undo_each_publish_one_workspace_event() {
    let s = scenario_s().await;
    let plan = s.fx.preview(Some(s.collection)).await;
    let mut rx = s.fx.engine.subscribe();
    let report =
        s.fx.commit(&plan, default_include(&plan), vec![])
            .await
            .unwrap();
    let delete = s.fx.id("Delete pet").await;
    let events: Vec<WorkspaceEvent> = collect(&mut rx, QUIET).await;
    assert_eq!(events.len(), 1, "{events:#?}");
    assert!(events[0].changed.contains(&s.list), "{:?}", events[0]);
    assert!(events[0].changed.contains(&delete), "{:?}", events[0]);
    let mut rx = s.fx.engine.subscribe();
    s.fx.engine.spec_sync_undo(report.undo).await.unwrap();
    let events: Vec<WorkspaceEvent> = collect(&mut rx, QUIET).await;
    assert_eq!(events.len(), 1, "{events:#?}");
    // The undo trashes `Delete pet`: it is a removed id of the event.
    assert!(events[0].removed.contains(&delete), "{:?}", events[0]);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac20_f_undo_brings_deleted_requests_back_and_expires_their_restore() {
    let s = scenario_s().await;
    let plan = s.fx.preview(Some(s.collection)).await;
    let mut include = default_include(&plan);
    include.push(format!("del:{}", s.create));
    let report = s.fx.commit(&plan, include, vec![]).await.unwrap();
    let delete_undo = report.delete_undo.expect("delete_undo");
    s.fx.engine.spec_sync_undo(report.undo).await.unwrap();
    assert_eq!(s.fx.request(s.create).scripts.post_response, POST_SCRIPT);
    assert_eq!(rows(&s.fx.request(s.list).params), [("limit", "", false)]);
    let e = s.fx.engine.restore_deleted(delete_undo).await.unwrap_err();
    assert_eq!(code(e), "engine.undo_expired");
}

// ---------------------------------------------------------------- AC-04.j, AC-21

#[tokio::test(flavor = "multi_thread")]
async fn ac04_j_preview_of_the_renamed_spec_is_unchanged() {
    let fx = fx(PETS_V1).await;
    let report = fx.sync(None).await;
    let path = fx.engine.spec_rename(PETS, "Animals").await.unwrap();
    let plan = fx
        .engine
        .spec_sync_preview(&path, Some(report.collection))
        .await
        .unwrap();
    assert_eq!(plan.unchanged, 3);
    assert!(!plan.relink);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac21_b_comment_only_edit_relinks_with_an_empty_commit() {
    let fx = fx(PETS_V1).await;
    let report = fx.sync(None).await;
    fx.put(PETS, &format!("{PETS_V1}# note\n"));
    assert_eq!(fx.stale(PETS).await, [true]);
    let plan = fx.preview(Some(report.collection)).await;
    assert!(
        plan.added.is_empty() && plan.updated.is_empty(),
        "{plan:#?}"
    );
    assert!(
        plan.conflicts.is_empty() && plan.moved.is_empty(),
        "{plan:#?}"
    );
    assert!(plan.orphaned.is_empty(), "{plan:#?}");
    assert!(plan.relink);
    fx.commit(&plan, vec![], vec![]).await.unwrap();
    assert_eq!(fx.stale(PETS).await, [false]);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac21_d_preview_of_a_deleted_spec_is_not_found() {
    let fx = fx(PETS_V1).await;
    let report = fx.sync(None).await;
    fx.engine.spec_delete(PETS).await.unwrap();
    let e = fx
        .engine
        .spec_sync_preview(PETS, Some(report.collection))
        .await;
    assert_eq!(code(e.unwrap_err()), "spec.not_found");
}

// ---------------------------------------------------------------- sync races and leaks

#[tokio::test(flavor = "multi_thread")]
async fn commit_refuses_a_request_edited_after_the_preview() {
    let s = scenario_s().await;
    let plan = s.fx.preview(Some(s.collection)).await;
    let e = &s.fx.engine;
    e.edit_request(s.list, RequestEdit::Params(vec![kv("mine", "1")]))
        .await
        .unwrap();
    e.save_request(s.list).await.unwrap();
    let before = s.fx.files();
    let err = s.fx.commit(&plan, default_include(&plan), vec![]).await;
    assert_eq!(code(err.unwrap_err()), "spec.sync_stale");
    assert_eq!(s.fx.files(), before);
    assert_eq!(rows(&s.fx.request(s.list).params), [("mine", "1", true)]);
    // A fresh preview sees the edit and commits.
    s.commit_default().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn commit_refuses_a_request_moved_after_the_preview() {
    let s = scenario_s().await;
    let plan = s.fx.preview(Some(s.collection)).await;
    s.fx.engine
        .move_items(&[s.list], ParentRef::Collection(s.collection), 0)
        .await
        .unwrap();
    let before = s.fx.files();
    let err = s.fx.commit(&plan, default_include(&plan), vec![]).await;
    assert_eq!(code(err.unwrap_err()), "spec.sync_stale");
    assert_eq!(s.fx.files(), before);
}

#[tokio::test(flavor = "multi_thread")]
async fn sync_warns_of_plaintext_secrets_in_written_requests() {
    let token = format!("ghp_{}", "a1B2".repeat(9));
    let leaky = PETS_V1.replacen(
        "example: {name: Rex}",
        &format!("example: {{name: Rex, token: {token}}}"),
        1,
    );
    let secrets = |r: &SyncReport| -> Vec<Option<String>> {
        r.warnings
            .iter()
            .filter(|w| w.code == "secret.plaintext")
            .map(|w| w.args.get("location").cloned())
            .collect()
    };
    // Created by a generate.
    let generated = fx(&leaky).await;
    let report = generated.sync(None).await;
    assert_eq!(
        secrets(&report),
        [Some("Pets API / pets / Create pet".to_string())],
        "{:?}",
        report.warnings
    );
    // Updated by a sync into an existing collection.
    let fx = fx(PETS_V1).await;
    let report = fx.sync(None).await;
    assert_eq!(secrets(&report), Vec::<Option<String>>::new());
    fx.put(PETS, &leaky);
    let report = fx.sync(Some(report.collection)).await;
    assert_eq!(
        secrets(&report),
        [Some("Pets API / pets / Create pet".to_string())],
        "{:?}",
        report.warnings
    );
}
