//! Shared fixtures for the M3 suite: model builders (with the M3 fields),
//! an engine over a temp workspace, injected dynamic-value sources, and a
//! recording localhost HTTP/1.1 server (127.0.0.1:0 only).

#![allow(dead_code)]

use std::collections::BTreeMap;
use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use sendrook_engine::{
    CancellationToken, DynamicSource, Engine, EngineError, EngineShared, ExecutionResult,
    SharedOptions,
};
use sendrook_model::{
    Auth, Body, Collection, Diagnostic, Environment, Extra, Folder, HeaderOrigin, Id, Item,
    KeyValue, Request, RequestSettings, Response, ResponseBody, SendContext, SentHeader,
    SentRequest, Variable, Variables, Workspace,
};
use sendrook_template::DynamicVar;
use sendrook_workspace::FileIndex;
use tempfile::TempDir;

// ---------------------------------------------------------------- model builders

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

pub fn var_off(key: &str, value: &str) -> Variable {
    Variable {
        enabled: false,
        ..var(key, value)
    }
}

/// A `prompt: true` row; `default` is its value (the dialog's prefill).
pub fn var_prompt(key: &str, default: &str) -> Variable {
    Variable {
        prompt: true,
        ..var(key, default)
    }
}

pub fn environment(name: &str, variables: Vec<Variable>) -> Environment {
    Environment {
        id: Id::new(),
        name: name.into(),
        color: None,
        variables,
        extra: Extra::new(),
    }
}

pub fn vars(pairs: &[(&str, &str)]) -> Variables {
    pairs
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

pub fn kv(key: &str, value: &str) -> KeyValue {
    KeyValue::new(key, value)
}

pub fn kv_off(key: &str, value: &str) -> KeyValue {
    let mut row = KeyValue::new(key, value);
    row.enabled = false;
    row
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

pub fn with_headers(mut r: Request, headers: &[(&str, &str)]) -> Request {
    r.headers = headers.iter().map(|(k, v)| kv(k, v)).collect();
    r
}

pub fn raw_body(mut r: Request, text: &str) -> Request {
    r.body = Body::Raw {
        lang: sendrook_model::RawLang::Text,
        text: text.into(),
        extra: Extra::new(),
    };
    r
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

pub fn workspace(collections: Vec<Collection>) -> Workspace {
    workspace_v(sendrook_model::CURRENT_FORMAT_VERSION, collections)
}

pub fn workspace_v(format_version: u32, collections: Vec<Collection>) -> Workspace {
    Workspace {
        default_env: None,
        id: Id::new(),
        name: "W".into(),
        format_version,
        settings: RequestSettings::default(),
        collections,
        examples: Default::default(),
        variables: vec![],
        environments: vec![],
        extra: Extra::new(),
    }
}

pub fn save_workspace(dir: &Path, ws: &Workspace) {
    sendrook_workspace::save(ws, dir, &mut FileIndex::default()).unwrap();
}

/// `(key, value, enabled, prompt, description)` of each row.
pub type Row = (String, String, bool, bool, Option<String>);

pub fn var_rows(list: &[Variable]) -> Vec<Row> {
    list.iter()
        .map(|v| {
            (
                v.key.clone(),
                v.value.clone(),
                v.enabled,
                v.prompt,
                v.description.clone(),
            )
        })
        .collect()
}

pub fn kv_rows(list: &[KeyValue]) -> Vec<(String, String, bool)> {
    list.iter()
        .map(|r| (r.key.clone(), r.value.clone(), r.enabled))
        .collect()
}

// ---------------------------------------------------------------- files

/// Every file under `dir` (relative, `/`-separated) with its bytes; `.sendrook/` excluded.
pub fn files(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    fn walk(root: &Path, dir: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            let rel = path
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            if rel.starts_with(".sendrook") {
                continue;
            }
            if path.is_dir() {
                walk(root, &path, out);
            } else {
                out.insert(rel, fs::read(&path).unwrap());
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(dir, dir, &mut out);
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

pub fn text(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

pub fn yaml(path: &Path) -> serde_json::Value {
    sendrook_model::from_yaml(&text(path)).unwrap()
}

pub fn write_file(path: &Path, bytes: &[u8]) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, bytes).unwrap();
}

/// Byte offset of the first line of `text` that starts with `key` (top level).
pub fn key_pos(text: &str, key: &str) -> usize {
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        if line.starts_with(key) {
            return at;
        }
        at += line.len();
    }
    panic!("no top-level `{key}` in:\n{text}")
}

// ---------------------------------------------------------------- engine

pub fn engine() -> Engine {
    Engine::with_shared(
        EngineShared::new(SharedOptions::new(sendrook_test_support::memory_stores())).unwrap(),
    )
}

pub fn engine_with(source: DynamicSource) -> Engine {
    Engine::with_shared(
        EngineShared::new(SharedOptions {
            dynamic_values: Some(source),
            ..SharedOptions::new(sendrook_test_support::memory_stores())
        })
        .unwrap(),
    )
}

/// Injected dynamic-value source counting its calls; every value is distinct.
pub fn counting_source() -> (DynamicSource, Arc<AtomicUsize>) {
    let calls = Arc::new(AtomicUsize::new(0));
    let c = calls.clone();
    let source: DynamicSource = Arc::new(move |v: DynamicVar| {
        let i = c.fetch_add(1, Ordering::SeqCst) + 1;
        match v {
            DynamicVar::Uuid => format!("00000000-0000-4000-8000-{i:012}"),
            DynamicVar::Timestamp => format!("{}", 1_700_000_000 + i),
            DynamicVar::RandomInt => format!("{i}"),
        }
    });
    (source, calls)
}

/// Injected source returning the same value for every call of a kind.
pub fn fixed_source() -> DynamicSource {
    Arc::new(|v: DynamicVar| match v {
        DynamicVar::Uuid => "11111111-1111-4111-8111-111111111111".to_string(),
        DynamicVar::Timestamp => "1700000000".to_string(),
        DynamicVar::RandomInt => "7".to_string(),
    })
}

/// An open workspace on disk plus the engine holding it.
pub struct Fx {
    pub dir: TempDir,
    pub engine: Engine,
}

impl Fx {
    pub async fn open(ws: &Workspace) -> Fx {
        Fx::open_on(ws, engine()).await
    }

    pub async fn open_on(ws: &Workspace, engine: Engine) -> Fx {
        let dir = tempfile::tempdir().unwrap();
        save_workspace(dir.path(), ws);
        engine.open_workspace(dir.path()).await.unwrap();
        Fx { dir, engine }
    }

    pub fn root(&self) -> &Path {
        self.dir.path()
    }

    pub fn path(&self, rel: &str) -> PathBuf {
        self.dir.path().join(rel)
    }

    pub async fn send(&self, id: Id) -> Result<ExecutionResult, EngineError> {
        self.send_ctx(id, SendContext::default()).await
    }

    pub async fn send_ctx(&self, id: Id, ctx: SendContext) -> Result<ExecutionResult, EngineError> {
        self.engine.execute(id, ctx, CancellationToken::new()).await
    }

    /// Sends and expects a completed exchange.
    pub async fn ok(&self, id: Id) -> (Response, SentRequest, Vec<Diagnostic>) {
        completed(self.send(id).await.unwrap())
    }

    pub async fn ok_ctx(
        &self,
        id: Id,
        ctx: SendContext,
    ) -> (Response, SentRequest, Vec<Diagnostic>) {
        completed(self.send_ctx(id, ctx).await.unwrap())
    }

    pub async fn revision(&self) -> u64 {
        self.engine.environments().await.unwrap().revision
    }

    pub async fn select(&self, env: Id) {
        self.engine.select_environment(Some(env)).await.unwrap();
    }
}

pub fn completed(r: ExecutionResult) -> (Response, SentRequest, Vec<Diagnostic>) {
    match r {
        ExecutionResult::Completed {
            response,
            sent,
            warnings,
            ..
        } => (response, sent, warnings),
        ExecutionResult::Cancelled => panic!("unexpected cancel"),
    }
}

pub fn err_code<T>(r: Result<T, EngineError>) -> String {
    match r {
        Ok(_) => panic!("expected an error"),
        Err(e) => e.code().to_string(),
    }
}

pub fn err_of<T>(r: Result<T, EngineError>) -> EngineError {
    match r {
        Ok(_) => panic!("expected an error"),
        Err(e) => e,
    }
}

pub fn codes(warnings: &[Diagnostic]) -> Vec<String> {
    warnings.iter().map(|d| d.code.clone()).collect()
}

/// The warnings with `code`.
pub fn with_code<'a>(warnings: &'a [Diagnostic], code: &str) -> Vec<&'a Diagnostic> {
    warnings.iter().filter(|d| d.code == code).collect()
}

pub fn body_bytes(r: &Response) -> Vec<u8> {
    match &r.body {
        ResponseBody::Memory(b) => b.clone(),
        ResponseBody::File(p) => fs::read(p).unwrap(),
    }
}

/// Sent header values named `name` (case-insensitive), in wire order.
pub fn sent_values(sent: &SentRequest, name: &str) -> Vec<String> {
    sent.headers
        .iter()
        .filter(|h| h.name.eq_ignore_ascii_case(name))
        .map(|h| h.value.clone())
        .collect()
}

pub fn sent_header<'a>(sent: &'a SentRequest, name: &str) -> &'a SentHeader {
    sent.headers
        .iter()
        .find(|h| h.name.eq_ignore_ascii_case(name))
        .unwrap_or_else(|| panic!("no sent header {name}: {:?}", sent.headers))
}

pub fn auto_origin() -> HeaderOrigin {
    HeaderOrigin::auto()
}

// ---------------------------------------------------------------- recording server

/// One request as the server read it.
#[derive(Debug, Clone)]
pub struct Hit {
    pub method: String,
    /// Path with query, as on the request line.
    pub target: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    pub raw: Vec<u8>,
}

impl Hit {
    pub fn path(&self) -> &str {
        self.target.split('?').next().unwrap_or("")
    }

    pub fn query(&self) -> &str {
        self.target.split_once('?').map(|(_, q)| q).unwrap_or("")
    }

    pub fn header(&self, name: &str) -> Option<String> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.clone())
    }

    pub fn header_all(&self, name: &str) -> Vec<String> {
        self.headers
            .iter()
            .filter(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.clone())
            .collect()
    }

    pub fn body_text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }
}

pub struct Reply {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    pub delay: Duration,
}

impl Reply {
    pub fn new(status: u16, body: impl Into<Vec<u8>>) -> Reply {
        Reply {
            status,
            headers: vec![],
            body: body.into(),
            delay: Duration::ZERO,
        }
    }

    pub fn ok() -> Reply {
        Reply::new(200, "ok")
    }

    pub fn json(status: u16, body: &str) -> Reply {
        Reply::new(status, body).header("Content-Type", "application/json")
    }

    pub fn header(mut self, k: &str, v: &str) -> Reply {
        self.headers.push((k.into(), v.into()));
        self
    }

    pub fn delayed(mut self, d: Duration) -> Reply {
        self.delay = d;
        self
    }

    fn bytes(&self) -> Vec<u8> {
        let mut out = format!("HTTP/1.1 {} {}\r\n", self.status, reason(self.status));
        for (k, v) in &self.headers {
            out.push_str(&format!("{k}: {v}\r\n"));
        }
        out.push_str(&format!(
            "Content-Length: {}\r\nConnection: close\r\n\r\n",
            self.body.len()
        ));
        let mut bytes = out.into_bytes();
        bytes.extend_from_slice(&self.body);
        bytes
    }
}

fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        201 => "Created",
        302 => "Found",
        404 => "Not Found",
        _ => "Status",
    }
}

pub struct Server {
    pub base: String,
    pub port: u16,
    hits: Arc<Mutex<Vec<Hit>>>,
}

impl Server {
    pub fn hits(&self) -> Vec<Hit> {
        self.hits.lock().unwrap().clone()
    }

    pub fn count(&self) -> usize {
        self.hits.lock().unwrap().len()
    }

    pub fn count_path(&self, path: &str) -> usize {
        self.hits().iter().filter(|h| h.path() == path).count()
    }

    pub fn last(&self) -> Hit {
        self.hits()
            .last()
            .cloned()
            .expect("the server received no request")
    }

    /// Request paths in arrival order.
    pub fn paths(&self) -> Vec<String> {
        self.hits().iter().map(|h| h.path().to_string()).collect()
    }
}

/// Local server answering `route(hit)`; every request is recorded before the reply.
pub fn serve(route: impl Fn(&Hit) -> Reply + Send + Sync + 'static) -> Server {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let hits = Arc::new(Mutex::new(Vec::new()));
    let route = Arc::new(route);
    let recorded = hits.clone();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let (hits, route) = (recorded.clone(), route.clone());
            thread::spawn(move || {
                let Some(hit) = read_hit(&mut stream) else {
                    return;
                };
                hits.lock().unwrap().push(hit.clone());
                let reply = route(&hit);
                if !reply.delay.is_zero() {
                    thread::sleep(reply.delay);
                }
                let _ = stream.write_all(&reply.bytes());
                let _ = stream.flush();
            });
        }
    });
    Server {
        base: format!("http://{addr}"),
        port: addr.port(),
        hits,
    }
}

/// Answers every request `200 ok`.
pub fn serve_ok() -> Server {
    serve(|_| Reply::ok())
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

/// Reads one request head plus its body (`Content-Length` or chunked).
fn read_hit(stream: &mut TcpStream) -> Option<Hit> {
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    let mut buf = Vec::new();
    let mut chunk = [0u8; 16384];
    loop {
        if let Some(end) = find(&buf, b"\r\n\r\n") {
            let head = String::from_utf8_lossy(&buf[..end]).to_string();
            let lower = head.to_ascii_lowercase();
            let chunked = lower.contains("transfer-encoding: chunked");
            let len = lower
                .lines()
                .find_map(|l| l.strip_prefix("content-length:"))
                .and_then(|v| v.trim().parse::<usize>().ok())
                .unwrap_or(0);
            let rest = &buf[end + 4..];
            let done = if chunked {
                find(rest, b"0\r\n\r\n").is_some()
            } else {
                rest.len() >= len
            };
            if done {
                let body = if chunked {
                    dechunk(rest)
                } else {
                    rest[..len].to_vec()
                };
                let mut lines = head.lines();
                let line = lines.next().unwrap_or_default();
                let mut parts = line.split(' ');
                let method = parts.next().unwrap_or_default().to_string();
                let target = parts.next().unwrap_or("/").to_string();
                let headers = lines
                    .filter_map(|l| l.split_once(':'))
                    .map(|(k, v)| (k.to_string(), v.trim().to_string()))
                    .collect();
                return Some(Hit {
                    method,
                    target,
                    headers,
                    body,
                    raw: buf.clone(),
                });
            }
        }
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => return None,
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
        }
    }
}

fn dechunk(mut data: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    while let Some(eol) = find(data, b"\r\n") {
        let size =
            usize::from_str_radix(String::from_utf8_lossy(&data[..eol]).trim(), 16).unwrap_or(0);
        if size == 0 {
            break;
        }
        let start = eol + 2;
        out.extend_from_slice(&data[start..start + size]);
        data = &data[start + size + 2..];
    }
    out
}

/// A URL on 127.0.0.1 where nothing listens.
pub fn dead_base() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    drop(listener);
    format!("http://{addr}")
}

pub fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .unwrap()
        .to_path_buf()
}
