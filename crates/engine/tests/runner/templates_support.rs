//! Shared fixtures of the theme and template tests: machine `M` (settings file and
//! theme store in a temp folder, a recording trash bin), the theme files F1-F8 and
//! workspace `W` (`Shop` with `List orders`, `Login` and hand-written templates).
// Helpers shared by several test modules; not each module uses each one.
#![allow(dead_code)]

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use sendrook_engine::{Engine, EngineShared, SharedOptions, TrashBin};
use sendrook_model::{
    Auth, BasicAuth, BearerAuth, Example, ExampleBody, ExampleResponse, HttpVersion, Id, KeyValue,
    NewItem, ParentRef, Request, RequestEdit, RequestKind, SnippetDef, WorkspaceTemplate, to_yaml,
};
use sendrook_storage::{MemoryStore, SecretStore};
use tempfile::TempDir;

/// A trash bin moving every path into `<tmp>/trash/`, recording the paths.
pub struct RecordingBin {
    pub dir: PathBuf,
    pub got: Mutex<Vec<PathBuf>>,
}

impl TrashBin for RecordingBin {
    fn trash(&self, paths: &[PathBuf]) -> io::Result<()> {
        for p in paths {
            let mut got = self.got.lock().unwrap();
            let name = p.file_name().unwrap().to_string_lossy().into_owned();
            fs::rename(p, self.dir.join(format!("{}-{name}", got.len())))?;
            got.push(p.clone());
        }
        Ok(())
    }
}

/// Machine M: settings at `<tmp>/cfg/settings.json` (theme store `<tmp>/cfg/themes/`),
/// theme files to install in `<tmp>/in/`, removed files in `<tmp>/trash/`.
pub struct M {
    pub tmp: TempDir,
    pub base: PathBuf,
    pub options: SharedOptions,
    pub bin: Arc<RecordingBin>,
    pub engine: Engine,
}

impl M {
    pub fn new() -> M {
        let tmp = tempfile::tempdir().unwrap();
        let base = tmp.path().canonicalize().unwrap();
        for dir in ["cfg", "in", "trash"] {
            fs::create_dir_all(base.join(dir)).unwrap();
        }
        let options = SharedOptions {
            settings_path: Some(base.join("cfg/settings.json")),
            secret_store: Some(Arc::new(MemoryStore::default()) as Arc<dyn SecretStore>),
            ..SharedOptions::default()
        };
        let bin = Arc::new(RecordingBin {
            dir: base.join("trash"),
            got: Mutex::default(),
        });
        let engine = engine(&options, &bin);
        M {
            tmp,
            base,
            options,
            bin,
            engine,
        }
    }

    /// The theme store folder.
    pub fn themes(&self) -> PathBuf {
        self.base.join("cfg/themes")
    }

    /// A new engine over the same options and bin, as after a restart of the app.
    pub fn restart(&self) -> Engine {
        engine(&self.options, &self.bin)
    }

    /// Writes `bytes` as `<tmp>/in/<name>` and returns its path.
    pub fn input(&self, name: &str, bytes: impl AsRef<[u8]>) -> PathBuf {
        let path = self.base.join("in").join(name);
        fs::write(&path, bytes).unwrap();
        path
    }
}

fn engine(options: &SharedOptions, bin: &Arc<RecordingBin>) -> Engine {
    Engine::with_shared(EngineShared::new(options.clone()).unwrap())
        .with_trash(Arc::clone(bin) as Arc<dyn TrashBin>)
}

/// F1 `Frost`: light and dark, author `Ada`, fonts on light.
pub const F1: &str = r##"{"schema":"sendrook.theme/1","name":"Frost","author":"Ada","light":{"colors":{"bg":"#F8FAFC","fg":"#0f172a","accent":"#0369a1","bg-sidebar":"#e2e8f0"},"fonts":{"ui":["Inter","Helvetica Neue"],"mono":["JetBrains Mono"]}},"dark":{"colors":{"bg":"#0f172a","fg":"#e2e8f0","accent":"#38bdf8"}}}"##;
/// F2 `Midnight`: dark only.
pub const F2: &str = r##"{"schema":"sendrook.theme/1","name":"Midnight","dark":{"colors":{"bg":"#101010","fg":"#f0f0f0"}}}"##;
/// F3: F1 with invalid and low-contrast light colours and invalid fonts.
pub const F3: &str = r##"{"schema":"sendrook.theme/1","name":"Frost","author":"Ada","light":{"colors":{"bg":"#888888","fg":"#777777","accent":"var(--x)","bg-2":"url(https://e.test/a.png)","bg-3":"red;}","sep":"expression(1)","row-tree":"#000","fg-2":"rgb(10, 20, 30)","fg-3":"rgba(10,20,30,0.5)"},"fonts":{"ui":["Inter;x"],"mono":["A","B","C","D","E"]}},"dark":{"colors":{"bg":"#0f172a","fg":"#e2e8f0","accent":"#38bdf8"}}}"##;
/// F4: not JSON (line 1, column 11).
pub const F4: &str = r#"{"schema":"#;
/// F5: unsupported schema.
pub const F5: &str = r#"{"schema":"sendrook.theme/2","name":"X","dark":{}}"#;
/// F6: no name.
pub const F6: &str = r#"{"schema":"sendrook.theme/1","dark":{"colors":{}}}"#;
/// F7: no variant.
pub const F7: &str = r#"{"schema":"sendrook.theme/1","name":"X"}"#;

/// F8: F1 padded with spaces to 65 537 bytes.
pub fn f8() -> String {
    let mut text = F1.to_owned();
    text.push_str(&" ".repeat(65_537 - F1.len()));
    text
}

/// Workspace W on machine M, opened (watching) in `m.engine`.
pub struct W {
    pub m: M,
    pub root: PathBuf,
    pub shop: Id,
    pub admin: Id,
    pub list_orders: Id,
    pub login: Id,
}

impl W {
    pub const PAGINATED_GET: &'static str = "templates/paginated-get.req.yaml";
    pub const TENANT_HEADERS: &'static str = "templates/tenant-headers.snippet.yaml";
    pub const JSON_BODY: &'static str = "templates/json-body.snippet.yaml";
    pub const BROKEN: &'static str = "templates/broken.req.yaml";

    pub fn engine(&self) -> &Engine {
        &self.m.engine
    }
}

async fn edit(engine: &Engine, id: Id, edits: Vec<RequestEdit>) {
    for e in edits {
        engine.edit_request(id, e).await.unwrap();
    }
    engine.save_request(id).await.unwrap();
}

async fn request(engine: &Engine, parent: ParentRef, name: &str) -> Id {
    engine
        .create_item(parent, NewItem::Request, name, None)
        .await
        .unwrap()
        .0
}

/// Builds workspace W at `<tmp>/w` on a new machine M.
pub async fn workspace_w() -> W {
    let m = M::new();
    let root = m.base.join("w");
    let engine = &m.engine;
    engine
        .create_workspace(&root, "Shop", WorkspaceTemplate::Empty)
        .await
        .unwrap();
    let (shop, _) = engine
        .create_item(ParentRef::Workspace, NewItem::Collection, "Shop", None)
        .await
        .unwrap();
    let (admin, _) = engine
        .create_item(ParentRef::Collection(shop), NewItem::Folder, "Admin", None)
        .await
        .unwrap();
    let list_orders = request(engine, ParentRef::Collection(shop), "List orders").await;
    edit(
        engine,
        list_orders,
        vec![
            RequestEdit::Method("GET".into()),
            RequestEdit::Url("{{baseUrl}}/orders".into()),
            RequestEdit::Params(vec![
                KeyValue::new("page", "{{page}}"),
                KeyValue::new("api_key", "k-1"),
            ]),
            RequestEdit::Headers(vec![
                KeyValue::new("Accept", "application/json"),
                KeyValue::new("Authorization", "Bearer live-123"),
            ]),
            RequestEdit::Auth(Auth::Bearer(BearerAuth {
                token: "{{token}}".into(),
                prefix: None,
                extra: Default::default(),
            })),
        ],
    )
    .await;
    let login = request(engine, ParentRef::Collection(shop), "Login").await;
    edit(
        engine,
        login,
        vec![
            RequestEdit::Method("POST".into()),
            RequestEdit::Url("{{baseUrl}}/login".into()),
            RequestEdit::Auth(Auth::Basic(BasicAuth {
                username: "ada".into(),
                password: "pw-1".into(),
                extra: Default::default(),
            })),
        ],
    )
    .await;
    write_example(&root, list_orders);
    write_templates(&root);
    engine.open_workspace(&root).await.unwrap();
    W {
        m,
        root,
        shop,
        admin,
        list_orders,
        login,
    }
}

/// Example `ok` of `List orders`, written beside its request file.
fn write_example(root: &Path, list_orders: Id) {
    let yaml = "collections/shop/list-orders.ok.example.yaml";
    let body = "collections/shop/list-orders.ok.example.body";
    assert!(root.join("collections/shop/list-orders.req.yaml").is_file());
    fs::write(root.join(body), "[]").unwrap();
    let example = Example {
        id: Id::new(),
        request_id: list_orders,
        name: "ok".into(),
        response: ExampleResponse {
            status: 200,
            reason: "OK".into(),
            version: HttpVersion::Http11,
            headers: vec![],
            body: ExampleBody::File { path: body.into() },
            extra: Default::default(),
        },
        extra: Default::default(),
    };
    fs::write(root.join(yaml), to_yaml(&example).unwrap()).unwrap();
}

/// The hand-written files of `templates/`.
fn write_templates(root: &Path) {
    fs::create_dir_all(root.join("templates")).unwrap();
    let mut paginated = Request::new_of_kind("Paginated GET", RequestKind::Http);
    paginated.method = "GET".into();
    paginated.url = "{{baseUrl}}/items".into();
    paginated.params = vec![
        KeyValue::new("page", "{{page}}"),
        KeyValue::new("per_page", "50"),
    ];
    paginated.headers = vec![KeyValue::new("Accept", "application/json")];
    let tenant = SnippetDef {
        name: "Tenant headers".into(),
        description: Some("Headers every tenant call needs".into()),
        headers: vec![
            KeyValue::new("X-Tenant", "{{tenant}}"),
            KeyValue::new("x-request-source", "sendrook"),
        ],
        body: None,
    };
    let json_body = SnippetDef {
        name: "JSON body".into(),
        description: None,
        headers: vec![],
        body: Some("{\n  \"page\": 1\n}\n".into()),
    };
    for (path, text) in [
        (W::PAGINATED_GET, to_yaml(&paginated).unwrap()),
        (W::TENANT_HEADERS, to_yaml(&tenant).unwrap()),
        (W::JSON_BODY, to_yaml(&json_body).unwrap()),
        (W::BROKEN, "::: not yaml\n".to_owned()),
    ] {
        fs::write(root.join(path), text).unwrap();
    }
}
