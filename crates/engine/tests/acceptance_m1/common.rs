//! Shared fixtures: model builders, on-disk snapshots, raw local servers
//! (127.0.0.1:0 only) and a TLS server whose certificate chains to a test CA.

#![allow(dead_code)]

use std::collections::BTreeMap;
use std::fs;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use rustls::pki_types::{PrivateKeyDer, PrivatePkcs8KeyDer};
use sendrook_engine::{CancellationToken, Engine, EngineError, ExecutionResult};
use sendrook_model::{
    Auth, Body, Collection, Diagnostic, Extra, Folder, Id, Item, KeyValue, Request,
    RequestSettings, Response, SentRequest, Workspace,
};
use sendrook_workspace::FileIndex;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

// ---------------------------------------------------------------- model builders

pub fn engine() -> Engine {
    Engine::new(sendrook_engine::SharedOptions::new(
        sendrook_test_support::memory_stores(),
    ))
    .unwrap()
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

pub fn collection(name: &str, items: Vec<Item>) -> Collection {
    Collection {
        variables: vec![],
        headers: vec![],
        id: Id::new(),
        name: name.into(),
        auth: Auth::Inherit,
        settings: RequestSettings::default(),
        items,
        description: String::new(),
        extra: Extra::new(),
        scripts: Default::default(),
    }
}

pub fn folder(name: &str, items: Vec<Item>) -> Folder {
    Folder {
        variables: vec![],
        headers: vec![],
        id: Id::new(),
        name: name.into(),
        auth: Auth::Inherit,
        settings: RequestSettings::default(),
        items,
        description: String::new(),
        extra: Extra::new(),
        scripts: Default::default(),
    }
}

pub fn workspace(name: &str, collections: Vec<Collection>) -> Workspace {
    Workspace {
        default_env: None,
        variables: vec![],
        environments: vec![],
        id: Id::new(),
        name: name.into(),
        format_version: sendrook_model::CURRENT_FORMAT_VERSION,
        settings: RequestSettings::default(),
        collections,
        examples: Default::default(),
        extra: Extra::new(),
    }
}

/// A request header row to send (origin `auto`).
pub fn header(name: &str, value: &str) -> sendrook_model::ResolvedHeader {
    sendrook_model::ResolvedHeader {
        name: name.into(),
        value: value.into(),
        origin: sendrook_model::HeaderOrigin::auto(),
    }
}

pub fn kv(key: &str, value: &str) -> KeyValue {
    KeyValue::new(key, value)
}

pub fn kv_off(key: &str, value: &str) -> KeyValue {
    let mut row = KeyValue::new(key, value);
    row.enabled = false;
    row
}

/// `(key, value, enabled)` of each row, for comparisons that ignore descriptions/extras.
pub fn rows(list: &[KeyValue]) -> Vec<(String, String, bool)> {
    list.iter()
        .map(|r| (r.key.clone(), r.value.clone(), r.enabled))
        .collect()
}

pub fn pairs(list: &[(&str, &str)]) -> Vec<(String, String, bool)> {
    list.iter()
        .map(|(k, v)| (k.to_string(), v.to_string(), true))
        .collect()
}

/// Writes `ws` as a workspace directory at `dir`.
pub fn save_workspace(dir: &Path, ws: &Workspace) {
    sendrook_workspace::save(ws, dir, &mut FileIndex::default()).unwrap();
}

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
            if rel == ".sendrook" {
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

/// Paths whose bytes differ, appeared or disappeared between two snapshots.
pub fn changed(
    before: &BTreeMap<String, Vec<u8>>,
    after: &BTreeMap<String, Vec<u8>>,
) -> Vec<String> {
    let mut keys: Vec<&String> = before.keys().chain(after.keys()).collect();
    keys.sort();
    keys.dedup();
    keys.into_iter()
        .filter(|k| before.get(*k) != after.get(*k))
        .cloned()
        .collect()
}

/// `order:` list of a `_folder.yaml` / `_collection.yaml` / `sendrook.yaml`.
pub fn order(meta: &Path) -> Vec<String> {
    let text = fs::read_to_string(meta).unwrap();
    let value: serde_json::Value = sendrook_model::from_yaml(&text).unwrap();
    value["order"]
        .as_array()
        .map(|a| a.iter().map(|v| v.as_str().unwrap().to_string()).collect())
        .unwrap_or_default()
}

pub fn file_id(path: &Path) -> Id {
    sendrook_workspace::read_request_file(path).unwrap().id
}

pub fn err_code<T>(r: Result<T, EngineError>) -> String {
    match r {
        Ok(_) => panic!("expected an error"),
        Err(e) => e.code().to_string(),
    }
}

pub fn err_args<T>(r: Result<T, EngineError>) -> (String, BTreeMap<String, String>) {
    match r {
        Ok(_) => panic!("expected an error"),
        Err(e) => (e.code().to_string(), e.args()),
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

pub async fn send(engine: &Engine, id: Id) -> Result<ExecutionResult, EngineError> {
    engine
        .execute(id, Default::default(), CancellationToken::new())
        .await
}

// ---------------------------------------------------------------- raw HTTP servers

pub const OK: &[u8] = b"HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: 2\r\n\r\nok";

/// Local HTTP/1.1 server: one request per connection, answered by `respond`.
pub struct Server {
    pub addr: SocketAddr,
    pub base: String,
    pub requests: Arc<Mutex<Vec<Vec<u8>>>>,
    pub connections: Arc<AtomicUsize>,
}

impl Server {
    pub fn connections(&self) -> usize {
        self.connections.load(Ordering::SeqCst)
    }

    pub fn last(&self) -> Vec<u8> {
        self.requests.lock().unwrap().last().cloned().unwrap()
    }
}

pub fn serve<F>(respond: F) -> Server
where
    F: Fn(&[u8]) -> Vec<u8> + Send + Sync + 'static,
{
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let requests = Arc::new(Mutex::new(Vec::new()));
    let connections = Arc::new(AtomicUsize::new(0));
    let respond = Arc::new(respond);
    let (reqs, conns) = (requests.clone(), connections.clone());
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            conns.fetch_add(1, Ordering::SeqCst);
            let (reqs, respond) = (reqs.clone(), respond.clone());
            thread::spawn(move || {
                let raw = read_request(&mut stream);
                let reply = respond(&raw);
                reqs.lock().unwrap().push(raw);
                let _ = stream.write_all(&reply);
                let _ = stream.flush();
            });
        }
    });
    Server {
        addr,
        base: format!("http://{addr}"),
        requests,
        connections,
    }
}

pub fn serve_static(reply: &'static [u8]) -> Server {
    serve(move |_| reply.to_vec())
}

/// Reads one request head plus a `Content-Length` body.
pub fn read_request(stream: &mut TcpStream) -> Vec<u8> {
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    let mut buf = Vec::new();
    let mut chunk = [0u8; 8192];
    loop {
        if let Some(end) = find(&buf, b"\r\n\r\n") {
            let head = String::from_utf8_lossy(&buf[..end]).to_ascii_lowercase();
            let len = head
                .lines()
                .find_map(|l| l.strip_prefix("content-length:"))
                .and_then(|v| v.trim().parse::<usize>().ok())
                .unwrap_or(0);
            if buf.len() >= end + 4 + len {
                return buf;
            }
        }
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => return buf,
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
        }
    }
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

pub fn request_line(raw: &[u8]) -> String {
    String::from_utf8_lossy(raw)
        .lines()
        .next()
        .unwrap_or_default()
        .to_string()
}

/// Header lines exactly as written on the wire, in order.
pub fn wire_headers(raw: &[u8]) -> Vec<(String, String)> {
    let end = find(raw, b"\r\n\r\n").unwrap_or(raw.len());
    String::from_utf8_lossy(&raw[..end])
        .lines()
        .skip(1)
        .filter_map(|l| l.split_once(':'))
        .map(|(k, v)| (k.to_string(), v.trim().to_string()))
        .collect()
}

/// A URL on 127.0.0.1 where nothing listens.
pub fn dead_url() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    drop(listener);
    format!("http://{addr}/")
}

pub fn write_file(path: &Path, bytes: &[u8]) -> PathBuf {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, bytes).unwrap();
    path.to_path_buf()
}

// ---------------------------------------------------------------- TLS

/// A test CA and a `CN=localhost` leaf signed by it.
pub struct Tls {
    pub ca_pem: String,
    pub acceptor: tokio_rustls::TlsAcceptor,
}

pub fn tls(alpn: &[&[u8]]) -> Tls {
    let mut ca_params = rcgen::CertificateParams::new(Vec::<String>::new()).unwrap();
    ca_params.is_ca = rcgen::IsCa::Ca(rcgen::BasicConstraints::Unconstrained);
    ca_params
        .distinguished_name
        .push(rcgen::DnType::CommonName, "Sendrook Test CA");
    ca_params.key_usages = vec![
        rcgen::KeyUsagePurpose::KeyCertSign,
        rcgen::KeyUsagePurpose::DigitalSignature,
        rcgen::KeyUsagePurpose::CrlSign,
    ];
    let ca = rcgen::CertifiedIssuer::self_signed(ca_params, rcgen::KeyPair::generate().unwrap())
        .unwrap();
    let mut params =
        rcgen::CertificateParams::new(vec!["localhost".to_owned(), "127.0.0.1".to_owned()])
            .unwrap();
    params
        .distinguished_name
        .push(rcgen::DnType::CommonName, "localhost");
    let key = rcgen::KeyPair::generate().unwrap();
    let cert = params.signed_by(&key, &ca).unwrap();
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let mut config = rustls::ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(
            vec![cert.der().clone(), ca.der().clone()],
            PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(key.serialize_der())),
        )
        .unwrap();
    config.alpn_protocols = alpn.iter().map(|p| p.to_vec()).collect();
    Tls {
        ca_pem: ca.pem(),
        acceptor: tokio_rustls::TlsAcceptor::from(Arc::new(config)),
    }
}

/// HTTPS/1.1: per connection, handshake, read one request head, reply `respond(path)`, close.
pub async fn tls_server<F>(acceptor: tokio_rustls::TlsAcceptor, respond: F) -> SocketAddr
where
    F: Fn(&str) -> Vec<u8> + Send + Sync + 'static,
{
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let respond = Arc::new(respond);
    tokio::spawn(async move {
        loop {
            let Ok((tcp, _)) = listener.accept().await else {
                return;
            };
            let (acceptor, respond) = (acceptor.clone(), respond.clone());
            tokio::spawn(async move {
                let Ok(mut tls) = acceptor.accept(tcp).await else {
                    return;
                };
                let mut buf = Vec::new();
                let mut chunk = [0u8; 4096];
                while find(&buf, b"\r\n\r\n").is_none() {
                    match tls.read(&mut chunk).await {
                        Ok(0) | Err(_) => return,
                        Ok(n) => buf.extend_from_slice(&chunk[..n]),
                    }
                }
                let line = request_line(&buf);
                let path = line.split(' ').nth(1).unwrap_or("/").to_string();
                let _ = tls.write_all(&respond(&path)).await;
                let _ = tls.shutdown().await;
            });
        }
    });
    addr
}

/// HTTPS server speaking HTTP/2 only, answering `200 "h2 ok"`.
pub async fn h2_server(acceptor: tokio_rustls::TlsAcceptor) -> SocketAddr {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        loop {
            let Ok((tcp, _)) = listener.accept().await else {
                return;
            };
            let acceptor = acceptor.clone();
            tokio::spawn(async move {
                let Ok(tls) = acceptor.accept(tcp).await else {
                    return;
                };
                let service = hyper::service::service_fn(|_req| async {
                    Ok::<_, std::convert::Infallible>(hyper::Response::new(String::from("h2 ok")))
                });
                let _ =
                    hyper::server::conn::http2::Builder::new(hyper_util::rt::TokioExecutor::new())
                        .serve_connection(hyper_util::rt::TokioIo::new(tls), service)
                        .await;
            });
        }
    });
    addr
}
