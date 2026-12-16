//! Fixture of the themes and templates suite: machine `M` (settings file and theme store
//! in a temp folder, a recording trash bin; "restart" = a new engine over the same
//! options), the theme files F1-F8, workspace `W` (`Shop` built through the engine API
//! with `List orders`, `Login` and hand-written files under `templates/`, opened with its
//! watcher), settings helpers, bounded event waits and diagnostic lookups.

#![allow(dead_code)]

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use sendrook_engine::{Engine, EngineError, EngineShared, SharedOptions, TrashBin};
use sendrook_model::{
    Auth, BasicAuth, BearerAuth, Diagnostic, Example, ExampleBody, ExampleResponse, HttpVersion,
    Id, KeyValue, NewItem, ParentRef, Request, RequestEdit, RequestKind, SettingsSnapshot,
    SnippetDef, TreeNode, UserSettings, WorkspaceTemplate, to_yaml,
};
use sendrook_storage::{MemoryStore, SecretStore};
use tempfile::TempDir;
use tokio::sync::broadcast::Receiver;
use tokio::sync::broadcast::error::{RecvError, TryRecvError};
use tokio::time::{Instant, sleep, timeout};

/// Upper bound of every awaited event.
pub const WAIT: Duration = Duration::from_secs(5);
/// A change written outside the app shows within this long.
pub const BUDGET: Duration = Duration::from_secs(2);
/// Window in which "no event" is checked.
pub const QUIET: Duration = Duration::from_millis(2500);

// ---------------------------------------------------------------- machine M

/// A trash bin moving every path into `<tmp>/trash/` and recording the paths.
pub struct RecordingBin {
    pub dir: PathBuf,
    pub got: Mutex<Vec<PathBuf>>,
}

impl RecordingBin {
    pub fn paths(&self) -> Vec<PathBuf> {
        self.got.lock().unwrap().clone()
    }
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
        for dir in ["cfg", "in", "trash", "out"] {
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

    /// The theme store folder `<tmp>/cfg/themes`.
    pub fn themes_dir(&self) -> PathBuf {
        self.base.join("cfg/themes")
    }

    /// `<tmp>/cfg/themes/<file>`.
    pub fn stored(&self, file: &str) -> PathBuf {
        self.themes_dir().join(file)
    }

    /// Sorted file names in the theme store (empty when it does not exist).
    pub fn store_files(&self) -> Vec<String> {
        let Ok(entries) = fs::read_dir(self.themes_dir()) else {
            return vec![];
        };
        let mut names: Vec<String> = entries
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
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

    /// `<tmp>/out/<name>` (not created).
    pub fn out(&self, name: &str) -> PathBuf {
        self.base.join("out").join(name)
    }
}

fn engine(options: &SharedOptions, bin: &Arc<RecordingBin>) -> Engine {
    Engine::with_shared(EngineShared::new(options.clone()).unwrap())
        .with_trash(Arc::clone(bin) as Arc<dyn TrashBin>)
}

/// An engine with no settings file (no theme store).
pub fn storeless() -> Engine {
    let options = SharedOptions {
        settings_path: None,
        secret_store: Some(Arc::new(MemoryStore::default()) as Arc<dyn SecretStore>),
        ..SharedOptions::default()
    };
    Engine::with_shared(EngineShared::new(options).unwrap())
}

/// Replaces the user settings of `engine` with `edit` applied to the current ones.
pub fn update(engine: &Engine, edit: impl FnOnce(&mut UserSettings)) -> SettingsSnapshot {
    let snap = engine.user_settings_snapshot();
    let mut settings = snap.settings.clone();
    edit(&mut settings);
    engine
        .set_user_settings_checked(settings, snap.revision)
        .unwrap_or_else(|e| panic!("settings: {} {:?}", e.code(), e.args()))
}

/// Chooses colour theme `id` (`None` = Sendrook Default).
pub fn choose(engine: &Engine, id: Option<&str>) -> SettingsSnapshot {
    update(engine, |s| s.color_theme = id.map(str::to_owned))
}

// ---------------------------------------------------------------- theme files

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
/// A dark-only theme file named `Nord` (clashes with the built-in name).
pub const NORD_FILE: &str = r##"{"schema":"sendrook.theme/1","name":"Nord","dark":{"colors":{"bg":"#000000","fg":"#ffffff"}}}"##;

/// F1 padded with spaces to `len` bytes.
pub fn padded_f1(len: usize) -> String {
    let mut text = F1.to_owned();
    text.push_str(&" ".repeat(len - F1.len()));
    text
}

/// F8: F1 padded to 65 537 bytes.
pub fn f8() -> String {
    padded_f1(65_537)
}

/// F2 renamed `name`.
pub fn f2_named(name: &str) -> String {
    F2.replace("\"Midnight\"", &format!("{name:?}"))
}

// ---------------------------------------------------------------- workspace W

/// Workspace W on machine M, opened (watching) in `m.engine`.
pub struct W {
    pub m: M,
    pub root: PathBuf,
    pub shop: Id,
    pub admin: Id,
    pub list_orders: Id,
    pub login: Id,
}

pub const PAGINATED_GET: &str = "templates/paginated-get.req.yaml";
pub const TENANT_HEADERS: &str = "templates/tenant-headers.snippet.yaml";
pub const JSON_BODY: &str = "templates/json-body.snippet.yaml";
pub const BROKEN: &str = "templates/broken.req.yaml";
pub const LIST_ORDERS_FILE: &str = "collections/shop/list-orders.req.yaml";

impl W {
    pub fn engine(&self) -> &Engine {
        &self.m.engine
    }

    pub fn file(&self, rel: &str) -> PathBuf {
        self.root.join(rel)
    }

    pub fn bytes(&self, rel: &str) -> Vec<u8> {
        fs::read(self.file(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
    }

    pub fn text(&self, rel: &str) -> String {
        String::from_utf8(self.bytes(rel)).unwrap()
    }

    /// Every file under `templates/` with its bytes.
    pub fn template_files(&self) -> BTreeMap<String, Vec<u8>> {
        let mut out = BTreeMap::new();
        for e in fs::read_dir(self.file("templates")).unwrap() {
            let p = e.unwrap().path();
            if p.is_file() {
                let name = p.file_name().unwrap().to_string_lossy().into_owned();
                out.insert(name, fs::read(&p).unwrap());
            }
        }
        out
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

/// Builds workspace W at `<tmp>/w` on a new machine M and opens it in `m.engine`.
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
    assert!(root.join(LIST_ORDERS_FILE).is_file());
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

/// The hand-written `Paginated GET` request template.
pub fn paginated_get() -> Request {
    let mut r = Request::new_of_kind("Paginated GET", RequestKind::Http);
    r.method = "GET".into();
    r.url = "{{baseUrl}}/items".into();
    r.params = vec![
        KeyValue::new("page", "{{page}}"),
        KeyValue::new("per_page", "50"),
    ];
    r.headers = vec![KeyValue::new("Accept", "application/json")];
    r
}

/// The hand-written `Tenant headers` snippet.
pub fn tenant_headers() -> SnippetDef {
    SnippetDef {
        name: "Tenant headers".into(),
        description: Some("Headers every tenant call needs".into()),
        headers: vec![
            KeyValue::new("X-Tenant", "{{tenant}}"),
            KeyValue::new("x-request-source", "sendrook"),
        ],
        body: None,
    }
}

/// The hand-written files of `templates/`.
fn write_templates(root: &Path) {
    fs::create_dir_all(root.join("templates")).unwrap();
    let json_body = SnippetDef {
        name: "JSON body".into(),
        description: None,
        headers: vec![],
        body: Some("{\n  \"page\": 1\n}\n".into()),
    };
    for (path, text) in [
        (PAGINATED_GET, to_yaml(&paginated_get()).unwrap()),
        (TENANT_HEADERS, to_yaml(&tenant_headers()).unwrap()),
        (JSON_BODY, to_yaml(&json_body).unwrap()),
        (BROKEN, "::: not yaml\n".to_owned()),
    ] {
        fs::write(root.join(path), text).unwrap();
    }
}

// ---------------------------------------------------------------- lookups

/// `(code, args)` of an engine error.
pub fn err(e: EngineError) -> (String, BTreeMap<String, String>) {
    (e.code().to_string(), e.args())
}

/// `(code, args)` of the error of `r`; panics when `r` is `Ok`.
pub fn fail<T: std::fmt::Debug>(r: Result<T, EngineError>) -> (String, BTreeMap<String, String>) {
    match r {
        Ok(v) => panic!("unexpectedly succeeded with {v:?}"),
        Err(e) => err(e),
    }
}

pub fn args(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect()
}

/// `(code, args)` of every diagnostic.
pub fn coded(diags: &[Diagnostic]) -> Vec<(String, BTreeMap<String, String>)> {
    diags
        .iter()
        .map(|d| (d.code.clone(), d.args.clone()))
        .collect()
}

/// Whether `diags` holds a diagnostic `code` with exactly `pairs` as args.
pub fn has(diags: &[Diagnostic], code: &str, pairs: &[(&str, &str)]) -> bool {
    let want = args(pairs);
    diags.iter().any(|d| d.code == code && d.args == want)
}

/// The tree node `id` anywhere below `nodes`.
pub fn node(nodes: &[TreeNode], id: Id) -> Option<&TreeNode> {
    nodes.iter().find_map(|n| {
        if n.id == id {
            Some(n)
        } else {
            node(&n.children, id)
        }
    })
}

/// `(key, value, enabled)` of each row.
pub fn rows(kv: &[KeyValue]) -> Vec<(String, String, bool)> {
    kv.iter()
        .map(|k| (k.key.clone(), k.value.clone(), k.enabled))
        .collect()
}

pub fn row(key: &str, value: &str, enabled: bool) -> (String, String, bool) {
    (key.to_owned(), value.to_owned(), enabled)
}

// ---------------------------------------------------------------- events

/// The next value on `rx` matching `pred` within `budget`; `None` when none came.
pub async fn recv_where<T: Clone>(
    rx: &mut Receiver<T>,
    budget: Duration,
    mut pred: impl FnMut(&T) -> bool,
) -> Option<T> {
    let deadline = Instant::now() + budget;
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        match timeout(left, rx.recv()).await {
            Ok(Ok(v)) if pred(&v) => return Some(v),
            Ok(Ok(_)) | Ok(Err(RecvError::Lagged(_))) => {}
            Ok(Err(RecvError::Closed)) | Err(_) => return None,
        }
    }
}

/// Drops whatever is queued on `rx` after things settle for 500 ms.
pub async fn settle<T: Clone>(rx: &mut Receiver<T>) {
    sleep(Duration::from_millis(500)).await;
    drain(rx);
}

/// Every value queued on `rx` now.
pub fn drain<T: Clone>(rx: &mut Receiver<T>) -> Vec<T> {
    let mut out = Vec::new();
    loop {
        match rx.try_recv() {
            Ok(v) => out.push(v),
            Err(TryRecvError::Lagged(_)) => {}
            Err(TryRecvError::Empty) | Err(TryRecvError::Closed) => return out,
        }
    }
}
