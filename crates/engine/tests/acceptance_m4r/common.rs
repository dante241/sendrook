//! Shared fixtures of the M4R engine suite: model builders for the "Fixture chung"
//! workspace (`Shop` → `Auth` → `Login`, `Đăng nhập`; `Users` → `List users`,
//! `Get user`, `Delete user`; environments `Dev` and `Production` (`color: red`, secret
//! `token`)), a fake `TrashBin` that records each call and moves the files into its own
//! temp dir (or fails on demand), an in-memory secret store, a temporary settings file
//! and a one-shot localhost JSON server for examples.

#![allow(dead_code)]

use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use sendrook_engine::{CancellationToken, Engine, EngineError, EngineShared, SharedOptions};
use sendrook_model::{
    Auth, Body, Collection, EnvColor, Environment, Extra, Folder, Id, Item, KeyValue, RawLang,
    Request, RequestSettings, ResponseRef, Variable, Workspace,
};
use sendrook_storage::{MemoryStore, SecretStore};
use sendrook_workspace::{FileIndex, TrashBin};
use tempfile::TempDir;

// ---------------------------------------------------------------- builders

pub fn var(key: &str, value: &str) -> Variable {
    Variable {
        key: key.into(),
        value: value.into(),
        enabled: true,
        prompt: false,
        secret: false,
        description: None,
        extra: Extra::new(),
    }
}

/// A `secret: true` row: the file never holds its value.
pub fn secret_var(key: &str) -> Variable {
    Variable {
        secret: true,
        ..var(key, "")
    }
}

pub fn kv(key: &str, value: &str) -> KeyValue {
    KeyValue::new(key, value)
}

pub fn request(name: &str, method: &str, url: &str) -> Request {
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
        method: method.into(),
        url: url.into(),
        params: vec![],
        path_params: vec![],
        headers: vec![],
        disabled_auto_headers: vec![],
        body: Body::None,
        auth: Auth::Inherit,
        settings: RequestSettings::default(),
        description: String::new(),
        extra: Extra::new(),
        scripts: Default::default(),
        assertions: vec![],
    }
}

pub fn folder(name: &str, items: Vec<Item>) -> Folder {
    Folder {
        id: Id::new(),
        name: name.into(),
        auth: Auth::Inherit,
        settings: RequestSettings::default(),
        items,
        description: String::new(),
        variables: vec![],
        headers: vec![],
        extra: Extra::new(),
        scripts: Default::default(),
    }
}

pub fn collection(name: &str, items: Vec<Item>) -> Collection {
    Collection {
        id: Id::new(),
        name: name.into(),
        auth: Auth::Inherit,
        settings: RequestSettings::default(),
        items,
        description: String::new(),
        variables: vec![],
        headers: vec![],
        extra: Extra::new(),
        scripts: Default::default(),
    }
}

pub fn environment(name: &str, variables: Vec<Variable>, color: Option<EnvColor>) -> Environment {
    Environment {
        id: Id::new(),
        name: name.into(),
        variables,
        color,
        extra: Extra::new(),
    }
}

pub fn workspace(name: &str, collections: Vec<Collection>) -> Workspace {
    Workspace {
        id: Id::new(),
        name: name.into(),
        format_version: sendrook_model::CURRENT_FORMAT_VERSION,
        settings: RequestSettings::default(),
        default_env: None,
        collections,
        examples: Default::default(),
        variables: vec![],
        environments: vec![],
        extra: Extra::new(),
    }
}

/// Ids of the "Fixture chung" workspace.
#[derive(Clone, Copy)]
pub struct Shop {
    pub workspace: Id,
    pub shop: Id,
    pub auth: Id,
    pub users: Id,
    pub login: Id,
    pub dang_nhap: Id,
    pub list: Id,
    pub get_user: Id,
    pub delete_user: Id,
    pub dev: Id,
    pub prod: Id,
}

/// The shared fixture: `Shop` (variable `baseUrl` = `base`, header `X-Tenant: acme`),
/// `Auth` → `Login` (POST JSON), `Đăng nhập`; `Users` → `List users` (`page` param,
/// `Accept` header), `Get user`, `Delete user`; `Dev` (no colour), `Production`
/// (`red`, secret `token`).
pub fn shop_with(name: &str, base: &str) -> (Workspace, Shop) {
    let mut login = request("Login", "POST", "{{baseUrl}}/login");
    login.body = Body::Raw {
        lang: RawLang::Json,
        text: r#"{"user":"a"}"#.into(),
        extra: Extra::new(),
    };
    let dang_nhap = request("Đăng nhập", "POST", "{{baseUrl}}/dang-nhap");
    let mut list = request("List users", "GET", "{{baseUrl}}/users?page=1");
    list.params = vec![kv("page", "1")];
    list.headers = vec![kv("Accept", "application/json")];
    let get_user = request("Get user", "GET", "{{baseUrl}}/users/:id");
    let delete_user = request("Delete user", "DELETE", "{{baseUrl}}/users/:id");
    let ids = (login.id, dang_nhap.id, list.id, get_user.id, delete_user.id);
    let auth = folder("Auth", vec![Item::Request(login), Item::Request(dang_nhap)]);
    let users = folder(
        "Users",
        vec![
            Item::Request(list),
            Item::Request(get_user),
            Item::Request(delete_user),
        ],
    );
    let (auth_id, users_id) = (auth.id, users.id);
    let mut shop = collection("Shop", vec![Item::Folder(auth), Item::Folder(users)]);
    shop.variables = vec![var("baseUrl", base)];
    shop.headers = vec![kv("X-Tenant", "acme")];
    let shop_id = shop.id;
    let mut ws = workspace(name, vec![shop]);
    let dev = environment("Dev", vec![var("token", "dev-token")], None);
    let prod = environment("Production", vec![secret_var("token")], Some(EnvColor::Red));
    let (dev_id, prod_id) = (dev.id, prod.id);
    ws.environments = vec![dev, prod];
    let ids = Shop {
        workspace: ws.id,
        shop: shop_id,
        auth: auth_id,
        users: users_id,
        login: ids.0,
        dang_nhap: ids.1,
        list: ids.2,
        get_user: ids.3,
        delete_user: ids.4,
        dev: dev_id,
        prod: prod_id,
    };
    (ws, ids)
}

pub fn shop() -> (Workspace, Shop) {
    shop_with("storefront-api", "http://127.0.0.1:9")
}

pub fn save_workspace(dir: &Path, ws: &Workspace) {
    sendrook_workspace::save(ws, dir, &mut FileIndex::default()).unwrap();
}

// ---------------------------------------------------------------- fake trash

/// A `TrashBin` double: records every call (absolute paths as given), moves the paths
/// into its own temp dir like a real Trash would, or fails with an IO error when
/// `fail` is set (touching nothing). `probe`, when set, is read at call time so a test
/// can see what was on disk when the bin ran.
pub struct FakeBin {
    pub calls: Mutex<Vec<Vec<PathBuf>>>,
    pub fail: AtomicBool,
    pub probe: Mutex<Option<PathBuf>>,
    pub probed: Mutex<Vec<Option<String>>>,
    store: TempDir,
}

impl FakeBin {
    pub fn new() -> Arc<FakeBin> {
        Arc::new(FakeBin {
            calls: Mutex::default(),
            fail: AtomicBool::new(false),
            probe: Mutex::default(),
            probed: Mutex::default(),
            store: tempfile::tempdir().unwrap(),
        })
    }

    pub fn failing() -> Arc<FakeBin> {
        let bin = FakeBin::new();
        bin.fail.store(true, Ordering::SeqCst);
        bin
    }

    pub fn calls(&self) -> Vec<Vec<PathBuf>> {
        self.calls.lock().unwrap().clone()
    }

    /// Every path the bin received, in order.
    pub fn received(&self) -> Vec<PathBuf> {
        self.calls().into_iter().flatten().collect()
    }

    /// Bytes the bin holds for the original path `path` (`None` if never trashed).
    pub fn held(&self, path: &Path) -> Option<Vec<u8>> {
        let at = self.slot(path);
        fs::read(at).ok()
    }

    fn slot(&self, path: &Path) -> PathBuf {
        // No separator and no character Windows refuses in a file name (a canonical
        // path there starts with `\\?\`).
        let name = path
            .to_string_lossy()
            .replace(['/', '\\', ':', '?', '*', '"', '<', '>', '|'], "_");
        self.store.path().join(name)
    }
}

impl TrashBin for FakeBin {
    fn trash(&self, paths: &[PathBuf]) -> io::Result<()> {
        let probe = self.probe.lock().unwrap().clone();
        self.probed
            .lock()
            .unwrap()
            .push(probe.map(|p| dir_text(&p)));
        self.calls.lock().unwrap().push(paths.to_vec());
        if self.fail.load(Ordering::SeqCst) {
            return Err(io::Error::other("trash unavailable"));
        }
        for p in paths {
            fs::rename(p, self.slot(p))?;
        }
        Ok(())
    }
}

/// Text of every file under `p` (or of `p` itself), concatenated in path order.
pub fn dir_text(p: &Path) -> String {
    if p.is_file() {
        return fs::read_to_string(p).unwrap_or_default();
    }
    files_abs(p)
        .into_values()
        .map(|b| String::from_utf8_lossy(&b).into_owned())
        .collect::<Vec<_>>()
        .join("\n")
}

// ---------------------------------------------------------------- engines

pub fn store() -> Arc<MemoryStore> {
    Arc::new(MemoryStore::default())
}

/// Options with the in-memory `store`, a temp settings file and data dir under `data`.
pub fn opts(store: &Arc<MemoryStore>, data: &Path) -> SharedOptions {
    SharedOptions {
        secret_store: std::sync::Arc::new(sendrook_storage::OneStore(
            store.clone() as Arc<dyn SecretStore>
        )),
        settings_path: Some(data.join("settings.json")),
        data_dir: Some(data.to_path_buf()),
        ..SharedOptions::new(sendrook_test_support::memory_stores())
    }
}

pub fn shared(options: SharedOptions) -> Arc<EngineShared> {
    EngineShared::new(options).unwrap()
}

/// An open workspace on disk plus the engine holding it (with or without a bin).
pub struct Fx {
    pub dir: TempDir,
    pub data: TempDir,
    pub store: Arc<MemoryStore>,
    pub engine: Engine,
}

impl Fx {
    pub async fn open(ws: &Workspace, bin: Option<Arc<FakeBin>>) -> Fx {
        let dir = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let store = store();
        save_workspace(dir.path(), ws);
        let mut engine = Engine::with_shared(shared(opts(&store, data.path())));
        if let Some(bin) = bin {
            engine = engine.with_trash(bin as Arc<dyn TrashBin>);
        }
        engine.open_workspace(dir.path()).await.unwrap();
        Fx {
            dir,
            data,
            store,
            engine,
        }
    }

    pub fn root(&self) -> &Path {
        self.dir.path()
    }

    pub fn path(&self, rel: &str) -> PathBuf {
        self.dir.path().join(rel)
    }

    pub async fn revision(&self) -> u64 {
        self.engine.environments().await.unwrap().revision
    }

    /// Sends `request` to `base` once (a fresh tab) and saves the response as example `name`.
    pub async fn save_example(&self, request: Id, name: &str) -> Id {
        let tab = Id::new().to_string();
        let view = self
            .engine
            .send_for_tab(&tab, request, Default::default(), CancellationToken::new())
            .await
            .unwrap_or_else(|e| panic!("send: {}", e.code()))
            .expect("unexpected cancel");
        self.engine
            .example_save(
                request,
                ResponseRef::Snapshot {
                    id: view.snapshot_id,
                },
                name.into(),
                false,
            )
            .await
            .unwrap()
            .summary
            .id
    }
}

// ---------------------------------------------------------------- files

/// Every file under `dir` (relative, `/`-separated) with its bytes; `.sendrook/` excluded.
pub fn files(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    files_abs(dir)
        .into_iter()
        .map(|(p, b)| {
            let rel = p
                .strip_prefix(dir)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            (rel, b)
        })
        .filter(|(rel, _)| !rel.starts_with(".sendrook"))
        .collect()
}

fn files_abs(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    fn walk(dir: &Path, out: &mut BTreeMap<PathBuf, Vec<u8>>) {
        let Ok(rd) = fs::read_dir(dir) else { return };
        for entry in rd {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(&path, out);
            } else {
                out.insert(path.clone(), fs::read(&path).unwrap());
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(dir, &mut out);
    out
}

/// The single file under `dir` whose relative path ends with `suffix`.
pub fn find_file(dir: &Path, suffix: &str) -> PathBuf {
    let hits: Vec<String> = files(dir)
        .into_keys()
        .filter(|k| k.ends_with(suffix))
        .collect();
    assert_eq!(hits.len(), 1, "files ending with {suffix}: {hits:?}");
    dir.join(&hits[0])
}

/// Relative paths under `dir` ending with `suffix`.
pub fn files_ending(dir: &Path, suffix: &str) -> Vec<String> {
    files(dir)
        .into_keys()
        .filter(|k| k.ends_with(suffix))
        .collect()
}

pub fn text(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

pub fn write_file(path: &Path, bytes: &[u8]) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, bytes).unwrap();
}

/// Same file whatever symlinks / `/private` prefixes the two spellings take.
pub fn same_path(a: &Path, b: &Path) -> bool {
    // Canonicalise the nearest ancestor still on disk (a trashed folder takes its
    // own directory with it), then re-append the missing tail.
    let canon = |p: &Path| {
        let mut tail = vec![];
        let mut cur = p;
        loop {
            if let Ok(base) = dunce::canonicalize(cur) {
                return tail.iter().rev().fold(base, |acc, n| acc.join(n));
            }
            match (cur.parent(), cur.file_name()) {
                (Some(d), Some(n)) => {
                    tail.push(n);
                    cur = d;
                }
                _ => return p.to_path_buf(),
            }
        }
    };
    canon(a) == canon(b)
}

/// Whether `list` holds `path` (compared with [`same_path`]).
pub fn contains_path(list: &[PathBuf], path: &Path) -> bool {
    list.iter().any(|p| same_path(p, path))
}

// ---------------------------------------------------------------- errors / warnings

pub fn err_code<T>(r: Result<T, EngineError>) -> String {
    match r {
        Ok(_) => panic!("expected an error"),
        Err(e) => e.code().to_string(),
    }
}

pub fn codes(warnings: &[sendrook_model::Diagnostic]) -> Vec<String> {
    warnings.iter().map(|d| d.code.clone()).collect()
}

// ---------------------------------------------------------------- local server

/// Serves a `200 OK` JSON body to every connection (127.0.0.1:0 only); returns the base URL.
pub fn serve_json(body: &'static str) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            stream
                .set_read_timeout(Some(Duration::from_secs(10)))
                .unwrap();
            let mut buf = Vec::new();
            let mut chunk = [0u8; 4096];
            while !buf.windows(4).any(|w| w == b"\r\n\r\n") {
                match stream.read(&mut chunk) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => buf.extend_from_slice(&chunk[..n]),
                }
            }
            let head = format!(
                "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n",
                body.len()
            );
            let _ = stream.write_all(head.as_bytes());
            let _ = stream.write_all(body.as_bytes());
            let _ = stream.flush();
        }
    });
    base
}
