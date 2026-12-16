//! Markdown descriptions and collection docs through the engine (AC-15, AC-17.e):
//! request descriptions go through the draft; folder and collection descriptions
//! are written at once, the last write winning; external description edits reach
//! the watcher; `collection_docs` pages a collection's nodes in tree order.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use sendrook_engine::{Engine, EngineError};
use sendrook_model::{
    Auth, Body, CURRENT_FORMAT_VERSION, Collection, DescriptionView, DocsEntry, Example,
    ExampleBody, ExampleResponse, Extra, Folder, HttpVersion, Id, Item, NewItem, NodeKind,
    ParentRef, Request, RequestEdit, RequestSettings, Workspace, WorkspaceTemplate,
};
use tempfile::TempDir;
use tokio::time::{Instant, sleep, timeout};

const MIB: usize = 1024 * 1024;
/// External changes must be reported within this long.
const BUDGET: Duration = Duration::from_secs(10);

// ---------- helpers ----------

/// A workspace with collection "Users" holding folder "Admin" and request "List users".
struct Ws {
    dir: TempDir,
    engine: Engine,
    collection: Id,
    folder: Id,
    request: Id,
}

impl Ws {
    async fn new() -> Ws {
        let dir = tempfile::tempdir().unwrap();
        let engine = Engine::new(sendrook_engine::SharedOptions::new(
            sendrook_test_support::memory_stores(),
        ))
        .unwrap();
        engine
            .create_workspace(dir.path(), "ws", WorkspaceTemplate::Empty)
            .await
            .unwrap();
        let (collection, _) = engine
            .create_item(ParentRef::Workspace, NewItem::Collection, "Users", None)
            .await
            .unwrap();
        let (folder, _) = engine
            .create_item(
                ParentRef::Collection(collection),
                NewItem::Folder,
                "Admin",
                None,
            )
            .await
            .unwrap();
        let (request, _) = engine
            .create_item(
                ParentRef::Collection(collection),
                NewItem::Request,
                "List users",
                None,
            )
            .await
            .unwrap();
        Ws {
            dir,
            engine,
            collection,
            folder,
            request,
        }
    }

    fn root(&self) -> &Path {
        self.dir.path()
    }

    fn text(&self, id: Id) -> String {
        fs::read_to_string(self.engine.item_file(id).unwrap()).unwrap()
    }
}

fn err<T>(r: Result<T, EngineError>) -> EngineError {
    match r {
        Ok(_) => panic!("expected an error"),
        Err(e) => e,
    }
}

/// Every file under `root` (relative path → bytes).
fn files(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    fn walk(root: &Path, dir: &Path, out: &mut BTreeMap<PathBuf, Vec<u8>>) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(root, &path, out);
            } else {
                let rel = path.strip_prefix(root).unwrap().to_path_buf();
                out.insert(rel, fs::read(&path).unwrap());
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(root, root, &mut out);
    out
}

fn request(name: &str, description: &str) -> Request {
    Request {
        kind: Default::default(),
        realtime: None,
        grpc: None,
        mcp: None,
        graphql_ws: None,
        socketio: None,
        mqtt: None,
        soap: None,
        id: Id::new(),
        name: name.into(),
        method: "POST".into(),
        url: format!("https://example.test/{name}"),
        params: vec![],
        path_params: vec![],
        headers: vec![],
        disabled_auto_headers: vec![],
        body: Body::None,
        auth: Auth::Inherit,
        settings: RequestSettings::default(),
        description: description.into(),
        extra: Extra::new(),
        scripts: Default::default(),
        assertions: vec![],
    }
}

fn folder(name: &str, description: &str, items: Vec<Item>) -> Folder {
    Folder {
        variables: vec![],
        headers: vec![],
        id: Id::new(),
        name: name.into(),
        auth: Auth::Inherit,
        settings: RequestSettings::default(),
        description: description.into(),
        items,
        extra: Extra::new(),
        scripts: Default::default(),
    }
}

fn collection(name: &str, description: &str, items: Vec<Item>) -> Collection {
    Collection {
        variables: vec![],
        headers: vec![],
        id: Id::new(),
        name: name.into(),
        auth: Auth::Inherit,
        settings: RequestSettings::default(),
        description: description.into(),
        items,
        extra: Extra::new(),
        scripts: Default::default(),
    }
}

/// Writes `collections` (and `examples`, with their bodies) as a workspace under
/// `dir` and opens it in a fresh engine.
async fn open(dir: &Path, collections: Vec<Collection>, examples: Vec<Example>) -> Engine {
    let ws = Workspace {
        default_env: None,
        variables: vec![],
        environments: vec![],
        id: Id::new(),
        name: "ws".into(),
        format_version: CURRENT_FORMAT_VERSION,
        settings: RequestSettings::default(),
        collections,
        examples: examples.iter().map(|e| (e.id, e.clone())).collect(),
        extra: Extra::new(),
    };
    let mut index = sendrook_workspace::FileIndex::default();
    sendrook_workspace::save(&ws, dir, &mut index).unwrap();
    for e in &examples {
        let yaml = dir.join(index.path(e.id).unwrap());
        let saved: Example = sendrook_model::from_yaml(&fs::read_to_string(yaml).unwrap()).unwrap();
        let ExampleBody::File { path } = &saved.response.body;
        fs::write(dir.join(path), b"{}").unwrap();
    }
    let engine = Engine::new(sendrook_engine::SharedOptions::new(
        sendrook_test_support::memory_stores(),
    ))
    .unwrap();
    engine.open_workspace(dir).await.unwrap();
    engine
}

fn example(request: Id, name: &str) -> Example {
    Example {
        id: Id::new(),
        request_id: request,
        name: name.into(),
        response: ExampleResponse {
            status: 201,
            reason: "Created".into(),
            version: HttpVersion::Http11,
            headers: vec![("Content-Type".into(), "application/json".into())],
            body: ExampleBody::File {
                path: String::new(),
            },
            extra: Extra::new(),
        },
        extra: Extra::new(),
    }
}

/// Every entry of collection `id`, page by page with `count`; also the page sizes.
async fn all_pages(engine: &Engine, id: Id, count: u32) -> (Vec<DocsEntry>, Vec<usize>) {
    let (mut entries, mut sizes, mut cursor) = (vec![], vec![], None);
    loop {
        let page = engine.collection_docs(id, cursor, count).await.unwrap();
        assert_eq!(page.collection_id, id);
        assert!(
            serde_json::to_vec(&page).unwrap().len() <= MIB,
            "page over 1 MiB"
        );
        assert!(page.entries.len() <= count as usize);
        sizes.push(page.entries.len());
        entries.extend(page.entries);
        match page.next {
            Some(next) => cursor = Some(next),
            None => break,
        }
        assert!(sizes.len() < 10_000, "paging does not end");
    }
    (entries, sizes)
}

// ---------- AC-15.c ----------

#[tokio::test]
async fn ac_15_c_request_description_goes_through_the_draft() {
    let ws = Ws::new().await;
    let file = ws.engine.item_file(ws.request).unwrap();

    let draft = ws
        .engine
        .edit_request(ws.request, RequestEdit::Description("x".into()))
        .await
        .unwrap();
    assert!(draft.dirty);
    assert_eq!(draft.request.description, "x");
    assert!(
        !fs::read_to_string(&file)
            .unwrap()
            .contains("description: x"),
        "not written before save"
    );

    ws.engine.save_request(ws.request).await.unwrap();
    assert!(
        fs::read_to_string(&file)
            .unwrap()
            .contains("description: x")
    );

    ws.engine
        .edit_request(ws.request, RequestEdit::Description("y".into()))
        .await
        .unwrap();
    let back = ws.engine.discard_draft(ws.request).await.unwrap();
    assert_eq!(back.request.description, "x");
    assert!(!back.dirty);
    assert_eq!(
        ws.engine.item_description(ws.request).await.unwrap(),
        DescriptionView {
            id: ws.request,
            description: "x".into()
        }
    );
}

// ---------- AC-15.d ----------

#[tokio::test]
async fn ac_15_d_folder_description_is_written_to_folder_file() {
    let ws = Ws::new().await;
    let set = ws
        .engine
        .item_set_description(ws.folder, "Docs".into())
        .await
        .unwrap();
    let expected = DescriptionView {
        id: ws.folder,
        description: "Docs".into(),
    };
    assert_eq!(set, expected);
    let file = ws.engine.item_file(ws.folder).unwrap();
    assert!(file.ends_with("_folder.yaml"), "{}", file.display());
    assert!(ws.text(ws.folder).contains("description: Docs"));
    assert_eq!(
        ws.engine.item_description(ws.folder).await.unwrap(),
        expected
    );
}

#[tokio::test]
async fn ac_15_d_collection_description_keeps_vietnamese() {
    let ws = Ws::new().await;
    let text = "Bộ sưu tập người dùng";
    let set = ws
        .engine
        .item_set_description(ws.collection, text.into())
        .await
        .unwrap();
    assert_eq!(set.description, text);
    let file = ws.engine.item_file(ws.collection).unwrap();
    assert!(file.ends_with("_collection.yaml"), "{}", file.display());
    assert!(
        ws.text(ws.collection)
            .contains(&format!("description: {text}")),
        "{}",
        ws.text(ws.collection)
    );
    assert_eq!(
        ws.engine.item_description(ws.collection).await.unwrap(),
        DescriptionView {
            id: ws.collection,
            description: text.into()
        }
    );
}

// ---------- AC-15.e ----------

#[tokio::test]
async fn ac_15_e_last_description_write_wins() {
    let ws = Ws::new().await;
    ws.engine
        .item_set_description(ws.folder, "A".into())
        .await
        .unwrap();
    ws.engine
        .item_set_description(ws.folder, "B".into())
        .await
        .unwrap();
    let text = ws.text(ws.folder);
    assert!(
        text.contains("description: B") && !text.contains("description: A"),
        "{text}"
    );

    // No compare-and-set: a write after someone else's edit still wins (D17).
    let file = ws.engine.item_file(ws.folder).unwrap();
    fs::write(
        &file,
        text.replace("description: B", "description: Outside"),
    )
    .unwrap();
    ws.engine
        .item_set_description(ws.folder, "C".into())
        .await
        .unwrap();
    let text = ws.text(ws.folder);
    assert!(
        text.contains("description: C") && !text.contains("Outside"),
        "{text}"
    );
}

#[tokio::test]
async fn ac_15_e_unknown_id_is_not_found_and_changes_nothing() {
    let ws = Ws::new().await;
    let before = files(ws.root());
    let e = err(ws.engine.item_set_description(Id::new(), "C".into()).await);
    assert_eq!(e.code(), "engine.not_found");
    assert_eq!(files(ws.root()), before);
}

// ---------- AC-15.f ----------

#[tokio::test]
async fn ac_15_f_external_container_description_edit_reaches_watcher() {
    let ws = Ws::new().await;
    ws.engine
        .item_set_description(ws.folder, "Before".into())
        .await
        .unwrap();
    let mut rx = ws.engine.subscribe();
    // Let the platform watcher settle before touching files.
    sleep(Duration::from_millis(300)).await;

    let file = ws.engine.item_file(ws.folder).unwrap();
    let text = fs::read_to_string(&file).unwrap();
    fs::write(
        &file,
        text.replace("description: Before", "description: After"),
    )
    .unwrap();

    let deadline = Instant::now() + BUDGET;
    let mut seen = false;
    while let Ok(Ok(event)) = timeout(
        deadline.saturating_duration_since(Instant::now()),
        rx.recv(),
    )
    .await
    {
        if event.changed.contains(&ws.folder) {
            seen = true;
            break;
        }
    }
    assert!(seen, "an event names the folder as changed");
    assert_eq!(
        ws.engine.item_description(ws.folder).await.unwrap(),
        DescriptionView {
            id: ws.folder,
            description: "After".into()
        }
    );
}

// ---------- AC-17.e ----------

#[tokio::test]
async fn ac_17_e_docs_page_by_count_with_null_next_on_last_page() {
    let dir = tempfile::tempdir().unwrap();
    let items = (0..1199)
        .map(|i| Item::Request(request(&format!("r-{i:04}"), "")))
        .collect();
    let col = collection("Big", "", items);
    let id = col.id;
    let engine = open(dir.path(), vec![col], vec![]).await;

    let (entries, sizes) = all_pages(&engine, id, 500).await;
    assert_eq!(sizes, vec![500, 500, 200]);
    assert_eq!(entries.len(), 1200);
    assert_eq!(entries[0].id, id);
    assert_eq!(entries[0].kind, NodeKind::Collection);
}

#[tokio::test]
async fn ac_17_e_docs_entries_in_tree_order_depth_first() {
    let dir = tempfile::tempdir().unwrap();
    let r1 = request("one", "First **request**");
    let r2 = request("two", "");
    let r3 = request("three", "");
    let inner = folder("Inner", "", vec![Item::Request(r2.clone())]);
    let outer = folder(
        "Outer",
        "Outer docs",
        vec![Item::Request(r1.clone()), Item::Folder(inner.clone())],
    );
    let col = collection(
        "Users",
        "Bộ sưu tập",
        vec![Item::Folder(outer.clone()), Item::Request(r3.clone())],
    );
    let other = collection("Other", "", vec![Item::Request(request("x", ""))]);
    let saved = example(r1.id, "Created");
    let engine = open(dir.path(), vec![col.clone(), other], vec![saved.clone()]).await;

    let (entries, _) = all_pages(&engine, col.id, 2).await;
    let ids: Vec<Id> = entries.iter().map(|e| e.id).collect();
    assert_eq!(ids, vec![col.id, outer.id, r1.id, inner.id, r2.id, r3.id]);
    let parents: Vec<Option<Id>> = entries.iter().map(|e| e.parent).collect();
    assert_eq!(
        parents,
        vec![
            None,
            Some(col.id),
            Some(outer.id),
            Some(outer.id),
            Some(inner.id),
            Some(col.id)
        ]
    );
    let kinds: Vec<NodeKind> = entries.iter().map(|e| e.kind).collect();
    assert_eq!(
        kinds,
        vec![
            NodeKind::Collection,
            NodeKind::Folder,
            NodeKind::Request,
            NodeKind::Folder,
            NodeKind::Request,
            NodeKind::Request
        ]
    );

    assert_eq!(entries[0].name, "Users");
    assert_eq!(entries[0].description, "Bộ sưu tập");
    assert_eq!(entries[1].description, "Outer docs");
    assert_eq!(entries[2].description, "First **request**");
    assert_eq!(entries[2].method.as_deref(), Some("POST"));
    assert_eq!(entries[2].url.as_deref(), Some(r1.url.as_str()));
    assert_eq!(entries[1].method, None);
    assert_eq!(entries[1].url, None);
    assert_eq!(entries[2].examples.len(), 1);
    assert_eq!(entries[2].examples[0].id, saved.id);
    assert_eq!(entries[2].examples[0].name, "Created");
    assert_eq!(entries[2].examples[0].status, 201);
    // The docs card of an example: status line, start of the body, its file and when it was saved.
    assert_eq!(entries[2].examples[0].reason, "Created");
    assert_eq!(entries[2].examples[0].preview, "{}");
    let file = &entries[2].examples[0].file;
    assert!(file.ends_with(".example.yaml"), "{file}");
    assert!(dir.path().join(file).is_file(), "{file}");
    assert!(entries[2].examples[0].saved_unix_ms.is_some());
    assert!(entries[4].examples.is_empty());
}

#[tokio::test]
async fn ac_17_e_docs_page_stays_under_one_mib() {
    let dir = tempfile::tempdir().unwrap();
    // 30 requests of ~100 KiB description each: far more than 1 MiB for 500 entries.
    let big = "d".repeat(100 * 1024);
    let items: Vec<Item> = (0..30)
        .map(|i| Item::Request(request(&format!("r-{i:02}"), &big)))
        .collect();
    let col = collection("Big", "", items);
    let id = col.id;
    let engine = open(dir.path(), vec![col], vec![]).await;

    let (entries, sizes) = all_pages(&engine, id, 500).await;
    assert_eq!(entries.len(), 31, "every entry once, in order");
    assert!(sizes.len() > 1, "split by size: {sizes:?}");
    assert!(sizes.iter().all(|n| *n > 0), "no empty page: {sizes:?}");
    assert_eq!(entries[0].id, id);
}
