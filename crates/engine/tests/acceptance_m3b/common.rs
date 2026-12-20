//! Shared fixtures of the M3B suite. Re-exports the M3 builders/recording server and adds:
//! secret rows + injected `MemoryStore`, auth builders, injected auth clock/entropy,
//! console helpers, a recording forward/CONNECT proxy, an async (tokio-time aware)
//! server, rcgen TLS servers (optionally mTLS) and a tiny PKCS#12 writer. Everything
//! listens on 127.0.0.1 only (AR-101); no OS keychain is touched.

#![allow(dead_code)]

#[path = "../acceptance_m3/common.rs"]
pub mod m3;
pub use m3::*;

use std::fs;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::Path;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use sendrook_engine::{
    AuthClock, AuthEntropy, CancellationToken, Engine, EngineShared, SharedOptions,
};
use sendrook_model::{
    ApiKeyAuth, Auth, AuthPlacement, BasicAuth, BearerAuth, ConsoleEntry, ConsoleFilter,
    Environment, Extra, Id, SentRequest, Variable, Workspace,
};
use sendrook_storage::{MemoryStore, SecretStore};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

// ---------------------------------------------------------------- secrets

/// A `secret: true` row (value never stored in the model: `""`).
pub fn secret_var(key: &str) -> Variable {
    Variable {
        secret: true,
        ..var(key, "")
    }
}

pub fn store() -> Arc<MemoryStore> {
    Arc::new(MemoryStore::default())
}

/// `sendrook/<ws>/<scope_id>/<key>` as the contract spells it.
pub fn store_key(ws: Id, scope_id: &str, key: &str) -> String {
    format!("sendrook/{ws}/{scope_id}/{key}")
}

pub fn put(store: &MemoryStore, key: &str, value: &str) {
    store.set(key, value).unwrap();
}

pub fn got(store: &MemoryStore, key: &str) -> Option<String> {
    store.get(key).unwrap()
}

// ---------------------------------------------------------------- clock / entropy

/// Settable injected auth clock (Unix seconds).
#[derive(Clone)]
pub struct Clock(pub Arc<AtomicU64>);

impl Clock {
    pub fn at(secs: u64) -> Clock {
        Clock(Arc::new(AtomicU64::new(secs)))
    }

    pub fn set(&self, secs: u64) {
        self.0.store(secs, Ordering::SeqCst);
    }

    pub fn now(&self) -> SystemTime {
        UNIX_EPOCH + Duration::from_secs(self.0.load(Ordering::SeqCst))
    }

    pub fn auth(&self) -> AuthClock {
        let c = self.0.clone();
        Arc::new(move || UNIX_EPOCH + Duration::from_secs(c.load(Ordering::SeqCst)))
    }
}

pub const T0: u64 = 1_700_000_000;

/// Deterministic entropy: byte `i` of every draw is `i * 7 + 3`.
pub fn fixed_entropy() -> AuthEntropy {
    Arc::new(|n: usize| {
        (0..n)
            .map(|i| (i as u8).wrapping_mul(7).wrapping_add(3))
            .collect()
    })
}

/// What the contract derives from [`fixed_entropy`] for a Digest cnonce: hex of 16 bytes.
pub fn fixed_cnonce() -> String {
    hex(&fixed_entropy()(16))
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

// ---------------------------------------------------------------- engine

/// Options with the injected store, a fixed clock at [`T0`] and fixed entropy.
pub fn opts(store: &Arc<MemoryStore>) -> SharedOptions {
    SharedOptions {
        secret_store: std::sync::Arc::new(sendrook_storage::OneStore(
            store.clone() as Arc<dyn SecretStore>
        )),
        auth_clock: Some(Clock::at(T0).auth()),
        auth_entropy: Some(fixed_entropy()),
        ..SharedOptions::new(sendrook_test_support::memory_stores())
    }
}

pub fn engine_opts(options: SharedOptions) -> Engine {
    Engine::with_shared(EngineShared::new(options).unwrap())
}

/// Saves `ws` into a temp dir and opens it with `options`; selects the first environment.
pub async fn open(ws: &Workspace, options: SharedOptions) -> Fx {
    let fx = Fx::open_on(ws, engine_opts(options)).await;
    if let Some(env) = ws.environments.first() {
        fx.select(env.id).await;
    }
    fx
}

/// Workspace with `env` (selected by [`open`]) and one collection.
pub fn ws_env(collections: Vec<sendrook_model::Collection>, env: Environment) -> Workspace {
    let mut ws = workspace(collections);
    ws.environments.push(env);
    ws
}

// ---------------------------------------------------------------- auth builders

pub fn basic(u: &str, p: &str) -> Auth {
    Auth::Basic(BasicAuth {
        username: u.into(),
        password: p.into(),
        extra: Extra::new(),
    })
}

pub fn bearer(token: &str) -> Auth {
    Auth::Bearer(BearerAuth {
        token: token.into(),
        prefix: None,
        extra: Extra::new(),
    })
}

pub fn api_key(key: &str, value: &str, add_to: AuthPlacement) -> Auth {
    Auth::ApiKey(ApiKeyAuth {
        key: key.into(),
        value: value.into(),
        add_to,
        extra: Extra::new(),
    })
}

// ---------------------------------------------------------------- console

/// Every console entry (full detail), oldest first.
pub fn console(engine: &Engine) -> Vec<ConsoleEntry> {
    let mut list: Vec<ConsoleEntry> = engine
        .console_list(ConsoleFilter::default())
        .entries
        .iter()
        .map(|s| engine.console_get(s.id).unwrap())
        .collect();
    list.sort_by_key(|e| e.started_unix_ms);
    list
}

/// The newest entry of `request`.
pub fn console_of(engine: &Engine, request: Id) -> ConsoleEntry {
    console(engine)
        .into_iter()
        .rev()
        .find(|e| e.request_id == request)
        .expect("no console entry for the request")
}

/// Debug dump of a value, for "contains / does not contain" checks.
pub fn dump<T: std::fmt::Debug>(value: &T) -> String {
    format!("{value:?}")
}

pub fn console_header(entry: &ConsoleEntry, name: &str) -> String {
    let sent = entry.sent.as_ref().expect("entry without sent request");
    sent_header(sent, name).value.clone()
}

/// Header of `sent` named `name` must exist and have that origin kind.
pub fn origin_kind(sent: &SentRequest, name: &str) -> sendrook_model::HeaderOriginKind {
    sent_header(sent, name).origin.kind
}

// ---------------------------------------------------------------- files

/// Relative paths of every file under `dir` (including dot dirs) whose bytes contain `needle`.
pub fn grep_tree(dir: &Path, needle: &str) -> Vec<String> {
    fn walk(root: &Path, dir: &Path, needle: &[u8], out: &mut Vec<String>) {
        let Ok(rd) = fs::read_dir(dir) else { return };
        for entry in rd {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(root, &path, needle, out);
            } else if let Ok(bytes) = fs::read(&path)
                && bytes.windows(needle.len()).any(|w| w == needle)
            {
                out.push(path.strip_prefix(root).unwrap().display().to_string());
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, dir, needle.as_bytes(), &mut out);
    out
}

// ---------------------------------------------------------------- base64 / sha256

pub fn b64(bytes: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for c in bytes.chunks(3) {
        let n = (c[0] as u32) << 16
            | (*c.get(1).unwrap_or(&0) as u32) << 8
            | *c.get(2).unwrap_or(&0) as u32;
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        out.push(if c.len() > 1 {
            T[(n >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if c.len() > 2 {
            T[n as usize & 63] as char
        } else {
            '='
        });
    }
    out
}

pub fn b64_decode(text: &str) -> Vec<u8> {
    let val = |c: u8| -> u32 {
        match c {
            b'A'..=b'Z' => (c - b'A') as u32,
            b'a'..=b'z' => (c - b'a' + 26) as u32,
            b'0'..=b'9' => (c - b'0' + 52) as u32,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => panic!("bad base64 {c}"),
        }
    };
    let clean: Vec<u8> = text
        .bytes()
        .filter(|c| *c != b'=' && !c.is_ascii_whitespace())
        .collect();
    let mut out = Vec::new();
    for c in clean.chunks(4) {
        let mut n = 0u32;
        for (i, b) in c.iter().enumerate() {
            n |= val(*b) << (18 - 6 * i);
        }
        out.push((n >> 16) as u8);
        if c.len() > 2 {
            out.push((n >> 8) as u8);
        }
        if c.len() > 3 {
            out.push(n as u8);
        }
    }
    out
}

pub fn sha256(data: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let mut msg = data.to_vec();
    let bits = (data.len() as u64) * 8;
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bits.to_be_bytes());
    for chunk in msg.chunks(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes(chunk[i * 4..i * 4 + 4].try_into().unwrap());
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ (!e & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        for (x, y) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) {
            *x = x.wrapping_add(y);
        }
    }
    let mut out = [0u8; 32];
    for (i, v) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&v.to_be_bytes());
    }
    out
}

pub fn sha256_hex(data: &[u8]) -> String {
    hex(&sha256(data))
}

pub fn hmac_sha256(key: &[u8], data: &[u8]) -> [u8; 32] {
    let mut k = [0u8; 64];
    if key.len() > 64 {
        k[..32].copy_from_slice(&sha256(key));
    } else {
        k[..key.len()].copy_from_slice(key);
    }
    let mut inner: Vec<u8> = k.iter().map(|b| b ^ 0x36).collect();
    inner.extend_from_slice(data);
    let mut outer: Vec<u8> = k.iter().map(|b| b ^ 0x5c).collect();
    outer.extend_from_slice(&sha256(&inner));
    sha256(&outer)
}

/// Percent-decodes `+`-free URL components.
pub fn pct_decode(text: &str) -> String {
    let b = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            out.push(u8::from_str_radix(&text[i + 1..i + 3], 16).unwrap());
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Query pairs of a request target (`/p?a=1&b=2`), decoded.
pub fn query_pairs(target: &str) -> Vec<(String, String)> {
    let q = target.split_once('?').map(|(_, q)| q).unwrap_or("");
    q.split('&')
        .filter(|p| !p.is_empty())
        .map(|p| {
            let (k, v) = p.split_once('=').unwrap_or((p, ""));
            (
                pct_decode(&k.replace('+', " ")),
                pct_decode(&v.replace('+', " ")),
            )
        })
        .collect()
}

/// `k="v"` / `k=v` parameters of an auth header value (scheme stripped).
pub fn auth_params(value: &str) -> Vec<(String, String)> {
    let rest = value.split_once(' ').map(|(_, r)| r).unwrap_or(value);
    rest.split(',')
        .filter_map(|p| p.trim().split_once('='))
        .map(|(k, v)| (k.trim().to_string(), v.trim().trim_matches('"').to_string()))
        .collect()
}

pub fn pick<'a>(pairs: &'a [(String, String)], key: &str) -> Option<&'a str> {
    pairs
        .iter()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.as_str())
}

// ---------------------------------------------------------------- reply bytes

pub fn reply_bytes(reply: &Reply) -> Vec<u8> {
    let mut out = format!("HTTP/1.1 {} Status\r\n", reply.status);
    for (k, v) in &reply.headers {
        out.push_str(&format!("{k}: {v}\r\n"));
    }
    out.push_str(&format!(
        "Content-Length: {}\r\nConnection: close\r\n\r\n",
        reply.body.len()
    ));
    let mut bytes = out.into_bytes();
    bytes.extend_from_slice(&reply.body);
    bytes
}

fn find(h: &[u8], n: &[u8]) -> Option<usize> {
    h.windows(n.len()).position(|w| w == n)
}

fn parse_hit(buf: &[u8]) -> Option<(Hit, usize)> {
    let end = find(buf, b"\r\n\r\n")?;
    let head = String::from_utf8_lossy(&buf[..end]).to_string();
    let len = head
        .to_ascii_lowercase()
        .lines()
        .find_map(|l| {
            l.strip_prefix("content-length:")
                .map(|v| v.trim().to_string())
        })
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(0);
    if buf.len() < end + 4 + len {
        return None;
    }
    let mut lines = head.lines();
    let line = lines.next().unwrap_or_default();
    let mut parts = line.split(' ');
    let method = parts.next().unwrap_or_default().to_string();
    let target = parts.next().unwrap_or("/").to_string();
    let headers = lines
        .filter_map(|l| l.split_once(':'))
        .map(|(k, v)| (k.to_string(), v.trim().to_string()))
        .collect();
    Some((
        Hit {
            method,
            target,
            headers,
            body: buf[end + 4..end + 4 + len].to_vec(),
            raw: buf.to_vec(),
        },
        end + 4 + len,
    ))
}

// ---------------------------------------------------------------- async server (tokio time)

/// Recording server running on the test's tokio runtime; each hit is stamped with
/// `tokio::time::Instant` so paused-time intervals can be measured.
pub struct AsyncServer {
    pub base: String,
    pub port: u16,
    hits: Arc<Mutex<Vec<(tokio::time::Instant, Hit)>>>,
}

impl AsyncServer {
    pub fn hits(&self) -> Vec<Hit> {
        self.hits
            .lock()
            .unwrap()
            .iter()
            .map(|(_, h)| h.clone())
            .collect()
    }

    pub fn stamps(&self) -> Vec<tokio::time::Instant> {
        self.hits.lock().unwrap().iter().map(|(t, _)| *t).collect()
    }

    pub fn count(&self) -> usize {
        self.hits.lock().unwrap().len()
    }
}

pub async fn serve_async(route: impl Fn(&Hit) -> Reply + Send + Sync + 'static) -> AsyncServer {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let hits = Arc::new(Mutex::new(Vec::new()));
    let (rec, route) = (hits.clone(), Arc::new(route));
    tokio::spawn(async move {
        loop {
            let Ok((mut tcp, _)) = listener.accept().await else {
                return;
            };
            let (rec, route) = (rec.clone(), route.clone());
            tokio::spawn(async move {
                let mut buf = Vec::new();
                let mut chunk = [0u8; 8192];
                let hit = loop {
                    if let Some((hit, _)) = parse_hit(&buf) {
                        break hit;
                    }
                    match tcp.read(&mut chunk).await {
                        Ok(0) | Err(_) => return,
                        Ok(n) => buf.extend_from_slice(&chunk[..n]),
                    }
                };
                rec.lock()
                    .unwrap()
                    .push((tokio::time::Instant::now(), hit.clone()));
                let reply = route(&hit);
                let _ = tcp.write_all(&reply_bytes(&reply)).await;
                let _ = tcp.shutdown().await;
            });
        }
    });
    AsyncServer {
        base: format!("http://{addr}"),
        port: addr.port(),
        hits,
    }
}

/// One plain HTTP/1.1 GET from the test (e.g. the OAuth2 loopback callback); returns the status.
pub async fn http_get(url: &str) -> u16 {
    let rest = url.strip_prefix("http://").expect("http url");
    let (authority, path) = rest
        .split_once('/')
        .map(|(a, p)| (a, format!("/{p}")))
        .unwrap();
    let mut tcp = tokio::net::TcpStream::connect(authority).await.unwrap();
    tcp.write_all(
        format!("GET {path} HTTP/1.1\r\nHost: {authority}\r\nConnection: close\r\n\r\n").as_bytes(),
    )
    .await
    .unwrap();
    let mut out = Vec::new();
    let _ = tcp.read_to_end(&mut out).await;
    String::from_utf8_lossy(&out)
        .split(' ')
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(0)
}

// ---------------------------------------------------------------- proxy

#[derive(Debug, Clone)]
pub struct ProxyHit {
    pub method: String,
    pub target: String,
    pub proxy_authorization: Option<String>,
}

/// Recording HTTP proxy: absolute-form forwarding and CONNECT tunnels; with `require`,
/// answers 407 unless `Proxy-Authorization` equals it.
pub struct Proxy {
    pub port: u16,
    pub url: String,
    log: Arc<Mutex<Vec<ProxyHit>>>,
}

impl Proxy {
    pub fn log(&self) -> Vec<ProxyHit> {
        self.log.lock().unwrap().clone()
    }

    pub fn count(&self) -> usize {
        self.log.lock().unwrap().len()
    }
}

fn pipe(a: TcpStream, b: TcpStream) {
    let (mut a2, mut b2) = (a.try_clone().unwrap(), b.try_clone().unwrap());
    let (mut a, mut b) = (a, b);
    let t = thread::spawn(move || {
        let _ = std::io::copy(&mut a2, &mut b2);
        let _ = b2.shutdown(std::net::Shutdown::Write);
    });
    let _ = std::io::copy(&mut b, &mut a);
    let _ = a.shutdown(std::net::Shutdown::Write);
    let _ = t.join();
}

pub fn proxy(require: Option<&str>) -> Proxy {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let log = Arc::new(Mutex::new(Vec::new()));
    let (rec, require) = (log.clone(), require.map(str::to_string));
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut client) = stream else { return };
            let (rec, require) = (rec.clone(), require.clone());
            thread::spawn(move || {
                client
                    .set_read_timeout(Some(Duration::from_secs(10)))
                    .unwrap();
                let mut buf = Vec::new();
                let mut chunk = [0u8; 8192];
                let end = loop {
                    if let Some(e) = find(&buf, b"\r\n\r\n") {
                        break e;
                    }
                    match client.read(&mut chunk) {
                        Ok(0) | Err(_) => return,
                        Ok(n) => buf.extend_from_slice(&chunk[..n]),
                    }
                };
                let head = String::from_utf8_lossy(&buf[..end]).to_string();
                let mut lines = head.lines();
                let line = lines.next().unwrap_or_default().to_string();
                let mut parts = line.split(' ');
                let method = parts.next().unwrap_or_default().to_string();
                let target = parts.next().unwrap_or_default().to_string();
                let version = parts.next().unwrap_or("HTTP/1.1").to_string();
                let headers: Vec<(String, String)> = lines
                    .filter_map(|l| l.split_once(':'))
                    .map(|(k, v)| (k.to_string(), v.trim().to_string()))
                    .collect();
                let pa = headers
                    .iter()
                    .find(|(k, _)| k.eq_ignore_ascii_case("proxy-authorization"))
                    .map(|(_, v)| v.clone());
                rec.lock().unwrap().push(ProxyHit {
                    method: method.clone(),
                    target: target.clone(),
                    proxy_authorization: pa.clone(),
                });
                if let Some(want) = &require
                    && pa.as_deref() != Some(want.as_str())
                {
                    let _ = client.write_all(
                        b"HTTP/1.1 407 Proxy Authentication Required\r\nProxy-Authenticate: Basic realm=\"p\"\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                    );
                    return;
                }
                client.set_read_timeout(None).unwrap();
                if method == "CONNECT" {
                    let Ok(upstream) = TcpStream::connect(&target) else {
                        let _ = client.write_all(b"HTTP/1.1 502 Bad Gateway\r\n\r\n");
                        return;
                    };
                    let _ = client.write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n");
                    let mut upstream = upstream;
                    let _ = upstream.write_all(&buf[end + 4..]);
                    pipe(client, upstream);
                } else {
                    let rest = target.strip_prefix("http://").unwrap_or(&target);
                    let (authority, path) = match rest.split_once('/') {
                        Some((a, p)) => (a.to_string(), format!("/{p}")),
                        None => (rest.to_string(), "/".to_string()),
                    };
                    let Ok(mut upstream) = TcpStream::connect(&authority) else {
                        let _ = client.write_all(b"HTTP/1.1 502 Bad Gateway\r\n\r\n");
                        return;
                    };
                    let mut out = format!("{method} {path} {version}\r\n");
                    for (k, v) in &headers {
                        if !k.eq_ignore_ascii_case("proxy-authorization") {
                            out.push_str(&format!("{k}: {v}\r\n"));
                        }
                    }
                    out.push_str("\r\n");
                    let _ = upstream.write_all(out.as_bytes());
                    let _ = upstream.write_all(&buf[end + 4..]);
                    pipe(client, upstream);
                }
            });
        }
    });
    Proxy {
        port,
        url: format!("http://127.0.0.1:{port}"),
        log,
    }
}

// ---------------------------------------------------------------- TLS

pub struct Ca {
    pub issuer: rcgen::CertifiedIssuer<'static, rcgen::KeyPair>,
    pub pem: String,
}

pub fn ca(name: &str) -> Ca {
    let mut p = rcgen::CertificateParams::new(Vec::<String>::new()).unwrap();
    p.is_ca = rcgen::IsCa::Ca(rcgen::BasicConstraints::Unconstrained);
    p.distinguished_name.push(rcgen::DnType::CommonName, name);
    p.key_usages = vec![
        rcgen::KeyUsagePurpose::KeyCertSign,
        rcgen::KeyUsagePurpose::DigitalSignature,
        rcgen::KeyUsagePurpose::CrlSign,
    ];
    let issuer =
        rcgen::CertifiedIssuer::self_signed(p, rcgen::KeyPair::generate().unwrap()).unwrap();
    let pem = issuer.pem();
    Ca { issuer, pem }
}

/// A leaf signed by `ca`: `(cert DER, PKCS#8 key DER, cert PEM, key PEM)`.
pub struct Leaf {
    pub der: CertificateDer<'static>,
    pub key_der: Vec<u8>,
    pub cert_pem: String,
    pub key_pem: String,
}

pub fn leaf(ca: &Ca, names: &[&str], client: bool) -> Leaf {
    let mut p =
        rcgen::CertificateParams::new(names.iter().map(|s| s.to_string()).collect::<Vec<_>>())
            .unwrap();
    p.distinguished_name
        .push(rcgen::DnType::CommonName, names[0]);
    if client {
        p.extended_key_usages = vec![rcgen::ExtendedKeyUsagePurpose::ClientAuth];
    }
    let key = rcgen::KeyPair::generate().unwrap();
    let cert = p.signed_by(&key, &ca.issuer).unwrap();
    Leaf {
        der: cert.der().clone(),
        key_der: key.serialize_der(),
        cert_pem: cert.pem(),
        key_pem: key.serialize_pem(),
    }
}

/// HTTPS/1.1 server for `localhost`/`127.0.0.1` signed by `ca`; with `client_ca`, asks for
/// (but does not require) a client certificate and records per connection whether one
/// was presented.
pub struct TlsServer {
    pub addr: SocketAddr,
    pub port: u16,
    presented: Arc<Mutex<Vec<bool>>>,
}

impl TlsServer {
    pub fn presented(&self) -> Vec<bool> {
        self.presented.lock().unwrap().clone()
    }
}

pub async fn tls_server(ca: &Ca, client_ca: Option<&Ca>) -> TlsServer {
    tls_server_reply(ca, client_ca, Reply::ok()).await
}

/// [`tls_server`] answering every request with `reply`.
pub async fn tls_server_reply(ca: &Ca, client_ca: Option<&Ca>, reply: Reply) -> TlsServer {
    let reply = Arc::new(reply_bytes(&reply));
    let srv = leaf(ca, &["localhost", "127.0.0.1"], false);
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let builder = rustls::ServerConfig::builder_with_provider(provider.clone())
        .with_safe_default_protocol_versions()
        .unwrap();
    let builder = match client_ca {
        Some(cca) => {
            let mut roots = rustls::RootCertStore::empty();
            roots.add(cca.issuer.der().clone()).unwrap();
            let verifier = rustls::server::WebPkiClientVerifier::builder_with_provider(
                Arc::new(roots),
                provider,
            )
            .allow_unauthenticated()
            .build()
            .unwrap();
            builder.with_client_cert_verifier(verifier)
        }
        None => builder.with_no_client_auth(),
    };
    let config = builder
        .with_single_cert(
            vec![srv.der.clone(), ca.issuer.der().clone()],
            PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(srv.key_der.clone())),
        )
        .unwrap();
    let acceptor = tokio_rustls::TlsAcceptor::from(Arc::new(config));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let presented = Arc::new(Mutex::new(Vec::new()));
    let rec = presented.clone();
    tokio::spawn(async move {
        loop {
            let Ok((tcp, _)) = listener.accept().await else {
                return;
            };
            let (acceptor, rec, reply) = (acceptor.clone(), rec.clone(), reply.clone());
            tokio::spawn(async move {
                let Ok(mut tls) = acceptor.accept(tcp).await else {
                    return;
                };
                rec.lock()
                    .unwrap()
                    .push(tls.get_ref().1.peer_certificates().is_some());
                let mut buf = Vec::new();
                let mut chunk = [0u8; 4096];
                while find(&buf, b"\r\n\r\n").is_none() {
                    match tls.read(&mut chunk).await {
                        Ok(0) | Err(_) => return,
                        Ok(n) => buf.extend_from_slice(&chunk[..n]),
                    }
                }
                let _ = tls.write_all(&reply).await;
                let _ = tls.shutdown().await;
            });
        }
    });
    TlsServer {
        addr,
        port: addr.port(),
        presented,
    }
}

// ---------------------------------------------------------------- PKCS#12

fn der_len(n: usize) -> Vec<u8> {
    if n < 0x80 {
        vec![n as u8]
    } else {
        let bytes: Vec<u8> = n
            .to_be_bytes()
            .into_iter()
            .skip_while(|b| *b == 0)
            .collect();
        let mut out = vec![0x80 | bytes.len() as u8];
        out.extend(bytes);
        out
    }
}

fn tlv(tag: u8, content: &[u8]) -> Vec<u8> {
    let mut out = vec![tag];
    out.extend(der_len(content.len()));
    out.extend_from_slice(content);
    out
}

fn seq(parts: &[Vec<u8>]) -> Vec<u8> {
    tlv(0x30, &parts.concat())
}

fn set(parts: &[Vec<u8>]) -> Vec<u8> {
    tlv(0x31, &parts.concat())
}

fn octets(b: &[u8]) -> Vec<u8> {
    tlv(0x04, b)
}

fn explicit0(inner: Vec<u8>) -> Vec<u8> {
    tlv(0xA0, &inner)
}

const OID_DATA: &[u8] = &[
    0x06, 0x09, 0x2A, 0x86, 0x48, 0x86, 0xF7, 0x0D, 0x01, 0x07, 0x01,
];
const OID_KEY_BAG: &[u8] = &[
    0x06, 0x0B, 0x2A, 0x86, 0x48, 0x86, 0xF7, 0x0D, 0x01, 0x0C, 0x0A, 0x01, 0x01,
];
const OID_CERT_BAG: &[u8] = &[
    0x06, 0x0B, 0x2A, 0x86, 0x48, 0x86, 0xF7, 0x0D, 0x01, 0x0C, 0x0A, 0x01, 0x03,
];
const OID_X509: &[u8] = &[
    0x06, 0x0A, 0x2A, 0x86, 0x48, 0x86, 0xF7, 0x0D, 0x01, 0x09, 0x16, 0x01,
];
const OID_LOCAL_KEY_ID: &[u8] = &[
    0x06, 0x09, 0x2A, 0x86, 0x48, 0x86, 0xF7, 0x0D, 0x01, 0x09, 0x15,
];
const OID_SHA256: &[u8] = &[
    0x06, 0x09, 0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02, 0x01,
];

/// RFC 7292 B.2 key derivation (SHA-256, ID 3 = MAC key, 32 bytes).
fn pkcs12_mac_key(password: &str, salt: &[u8], iterations: u32) -> [u8; 32] {
    const V: usize = 64;
    let mut pw: Vec<u8> = password
        .encode_utf16()
        .flat_map(|u| u.to_be_bytes())
        .collect();
    pw.extend([0, 0]);
    let fill = |src: &[u8]| -> Vec<u8> {
        if src.is_empty() {
            return vec![];
        }
        let len = src.len().div_ceil(V) * V;
        (0..len).map(|i| src[i % src.len()]).collect()
    };
    let mut input = vec![3u8; V];
    input.extend(fill(salt));
    input.extend(fill(&pw));
    let mut a = sha256(&input);
    for _ in 1..iterations {
        a = sha256(&a);
    }
    a
}

/// Unencrypted-key PKCS#12 (key bag + cert bag, shared localKeyId) protected by an
/// HMAC-SHA256 MAC keyed from `password`.
pub fn pkcs12(leaf: &Leaf, password: &str) -> Vec<u8> {
    assert_eq!(
        sha256_hex(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    let attrs = set(&[seq(&[
        OID_LOCAL_KEY_ID.to_vec(),
        set(&[octets(&[1, 2, 3, 4])]),
    ])]);
    let key_bag = seq(&[
        OID_KEY_BAG.to_vec(),
        explicit0(leaf.key_der.clone()),
        attrs.clone(),
    ]);
    let cert_bag = seq(&[
        OID_CERT_BAG.to_vec(),
        explicit0(seq(&[
            OID_X509.to_vec(),
            explicit0(octets(leaf.der.as_ref())),
        ])),
        attrs,
    ]);
    let safe_contents = seq(&[key_bag, cert_bag]);
    let auth_safe = seq(&[seq(&[OID_DATA.to_vec(), explicit0(octets(&safe_contents))])]);
    let salt = [9u8, 8, 7, 6, 5, 4, 3, 2];
    let iterations = 2048u32;
    let mac = hmac_sha256(&pkcs12_mac_key(password, &salt, iterations), &auth_safe);
    let mac_data = seq(&[
        seq(&[seq(&[OID_SHA256.to_vec(), vec![0x05, 0x00]]), octets(&mac)]),
        octets(&salt),
        vec![0x02, 0x02, 0x08, 0x00],
    ]);
    seq(&[
        vec![0x02, 0x01, 0x03],
        seq(&[OID_DATA.to_vec(), explicit0(octets(&auth_safe))]),
        mac_data,
    ])
}

/// Cancellation token that is never cancelled.
pub fn never() -> CancellationToken {
    CancellationToken::new()
}

/// Counter shared with a server closure.
pub fn counter() -> Arc<AtomicUsize> {
    Arc::new(AtomicUsize::new(0))
}
