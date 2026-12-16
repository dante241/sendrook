//! Shared fixture of the GraphQL / realtime suite, self-contained (nothing from outside
//! `m7a`): the GraphQL server (hyper), the WebSocket server (plain and TLS, handshake
//! read by hand then `tokio-tungstenite`), the CONNECT proxy, the hand-written SSE
//! server, and the `proto-api` workspace (env `Local`, collection `Protocols` with
//! Bearer `{{token}}` and the secret `token` = `tok-7f3a`) open and trusted on an engine
//! over an in-memory secret store and a temp data dir. Everything listens on 127.0.0.1.

#![allow(dead_code)]

use std::collections::BTreeMap;
use std::convert::Infallible;
use std::fs;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use futures_util::{SinkExt, StreamExt};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use sendrook_engine::{
    CancellationToken, Engine, EngineError, EngineShared, ExecutionResult, SessionHandle,
    SharedOptions,
};
use sendrook_model::{
    Auth, BearerAuth, Body, CloseBy, Collection, ConsoleEntry, ConsoleFilter, Diagnostic,
    EffectiveSettings, Environment, Extra, HeaderOrigin, HeaderOriginKind, HistoryQuery, Id, Item,
    KeyValue, MessageFormat, RealtimeSpec, Request, RequestKind, RequestSettings, ResolvedBody,
    ResolvedHeader, ResolvedRequest, Response, ResponseBody, ResponseView, SavedMessage,
    SecretScope, SendContext, SentRequest, SessionEvent, SessionMessage, TrustDecision, Variable,
    WireAuth, Workspace,
};
use sendrook_storage::{MemoryStore, SecretStore};
use serde_json::{Value, json};
use tempfile::TempDir;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode;
use tokio_tungstenite::tungstenite::protocol::{CloseFrame, Role};

/// Upper bound of every event wait.
pub const WAIT: Duration = Duration::from_secs(5);
/// Upper bound of a cancel.
pub const CANCEL_MAX: Duration = Duration::from_secs(1);
/// Value of the secret `token` of `Local`.
pub const TOKEN: &str = "tok-7f3a";
pub const MIB: usize = 1024 * 1024;

/// The artboard document of `Countries` (12 lines).
pub const COUNTRIES_QUERY: &str = "query Countries($continent: ID!) {\n  continent(code: $continent) {\n    name\n    countries {\n      code\n      name\n      cap\n    }\n  }\n}\n\nsubscription OnPrice { price(symbol: \"BTC\") { value at } }";
pub const COUNTRIES_VARIABLES: &str = "{\"continent\": \"{{continent}}\"}";
pub const CONTINENT_REPLY: &str = r#"{"data":{"continent":{"name":"Asia","countries":[{"code":"VN","name":"Vietnam"},{"code":"JP","name":"Japan"}]}}}"#;

// ---------------------------------------------------------------- recording

/// One request as a fixture server read it (header names as written on the wire when
/// the server reads raw bytes, lower-cased by hyper otherwise).
#[derive(Debug, Clone)]
pub struct Hit {
    pub method: String,
    pub target: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    /// The raw request head (raw servers only).
    pub head: String,
}

impl Hit {
    pub fn path(&self) -> &str {
        self.target.split('?').next().unwrap_or("")
    }

    pub fn header(&self, name: &str) -> Option<String> {
        self.header_all(name).into_iter().next()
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

    /// Position of the first header named exactly `name` (case-sensitive).
    pub fn header_pos(&self, name: &str) -> Option<usize> {
        self.headers.iter().position(|(k, _)| k == name)
    }
}

type Hits = Arc<Mutex<Vec<Hit>>>;

fn hits_on(hits: &Hits, path: &str) -> Vec<Hit> {
    hits.lock()
        .unwrap()
        .iter()
        .filter(|h| h.path() == path)
        .cloned()
        .collect()
}

/// Reads a request head (up to the blank line) and, with `Content-Length`, its body.
async fn read_request<S: AsyncRead + Unpin>(s: &mut S) -> Option<Hit> {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 1];
    loop {
        if buf.ends_with(b"\r\n\r\n") {
            break;
        }
        match s.read(&mut chunk).await {
            Ok(0) | Err(_) => return None,
            Ok(_) => buf.push(chunk[0]),
        }
    }
    let head = String::from_utf8_lossy(&buf).into_owned();
    let mut lines = head.split("\r\n");
    let mut first = lines.next().unwrap_or("").split_whitespace();
    let method = first.next().unwrap_or("").to_string();
    let target = first.next().unwrap_or("").to_string();
    let headers: Vec<(String, String)> = lines
        .filter_map(|l| l.split_once(':'))
        .map(|(k, v)| (k.to_string(), v.trim().to_string()))
        .collect();
    let length = headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("content-length"))
        .and_then(|(_, v)| v.parse::<usize>().ok())
        .unwrap_or(0);
    let mut body = vec![0u8; length];
    if length > 0 && s.read_exact(&mut body).await.is_err() {
        return None;
    }
    Some(Hit {
        method,
        target,
        headers,
        body,
        head,
    })
}

// ---------------------------------------------------------------- GraphQL server

fn named(name: &str) -> Value {
    let kind = match name {
        "ID" | "String" | "Boolean" | "Int" | "Float" => "SCALAR",
        _ => "OBJECT",
    };
    json!({ "kind": kind, "name": name, "ofType": null })
}

fn non_null(t: Value) -> Value {
    json!({ "kind": "NON_NULL", "name": null, "ofType": t })
}

fn list_of(t: Value) -> Value {
    json!({ "kind": "LIST", "name": null, "ofType": t })
}

fn arg(name: &str, ty: Value) -> Value {
    json!({ "name": name, "description": null, "type": ty, "defaultValue": null })
}

fn field(name: &str, ty: Value, args: Vec<Value>, description: Option<&str>) -> Value {
    json!({
        "name": name, "description": description, "args": args, "type": ty,
        "isDeprecated": false, "deprecationReason": null
    })
}

fn object(name: &str, description: Option<&str>, fields: Vec<Value>) -> Value {
    json!({
        "kind": "OBJECT", "name": name, "description": description, "fields": fields,
        "inputFields": null, "interfaces": [], "enumValues": null, "possibleTypes": null
    })
}

fn scalar(name: &str) -> Value {
    json!({
        "kind": "SCALAR", "name": name, "description": null, "fields": null,
        "inputFields": null, "interfaces": null, "enumValues": null, "possibleTypes": null
    })
}

fn enumeration(name: &str, values: &[&str]) -> Value {
    let values: Vec<Value> = values
        .iter()
        .map(|v| json!({ "name": v, "description": null, "isDeprecated": false, "deprecationReason": null }))
        .collect();
    json!({
        "kind": "ENUM", "name": name, "description": null, "fields": null,
        "inputFields": null, "interfaces": null, "enumValues": values, "possibleTypes": null
    })
}

/// The schema fixture (`__schema`, exactly 18 types); `pad` bytes of description on
/// `Country` make it as large as needed.
pub fn schema_fixture(pad: usize) -> Value {
    let id = || non_null(named("ID"));
    let country_list = || non_null(list_of(non_null(named("Country"))));
    let pad_text = "x".repeat(pad);
    let types = vec![
        object(
            "Query",
            None,
            vec![
                field(
                    "continent",
                    named("Continent"),
                    vec![arg("code", id())],
                    None,
                ),
                field("countries", country_list(), vec![], None),
                field("country", named("Country"), vec![arg("code", id())], None),
            ],
        ),
        object(
            "Mutation",
            None,
            vec![field(
                "addCountry",
                named("Country"),
                vec![arg("code", id()), arg("name", non_null(named("String")))],
                None,
            )],
        ),
        object(
            "Continent",
            None,
            vec![
                field("code", id(), vec![], None),
                field("name", non_null(named("String")), vec![], None),
                field("countries", country_list(), vec![], None),
            ],
        ),
        object(
            "Country",
            (pad > 0).then_some(pad_text.as_str()),
            vec![
                field("code", id(), vec![], None),
                field("name", non_null(named("String")), vec![], None),
                field(
                    "capital",
                    named("String"),
                    vec![],
                    Some("Capital city, **if any**"),
                ),
                field("currency", named("String"), vec![], None),
                field(
                    "languages",
                    non_null(list_of(non_null(named("Language")))),
                    vec![],
                    None,
                ),
            ],
        ),
        object(
            "Language",
            None,
            vec![
                field("code", id(), vec![], None),
                field("name", named("String"), vec![], None),
            ],
        ),
        scalar("ID"),
        scalar("String"),
        scalar("Boolean"),
        scalar("Int"),
        scalar("Float"),
        object(
            "__Schema",
            None,
            vec![field("description", named("String"), vec![], None)],
        ),
        object(
            "__Type",
            None,
            vec![field("name", named("String"), vec![], None)],
        ),
        enumeration(
            "__TypeKind",
            &[
                "SCALAR",
                "OBJECT",
                "INTERFACE",
                "UNION",
                "ENUM",
                "INPUT_OBJECT",
                "LIST",
                "NON_NULL",
            ],
        ),
        object(
            "__Field",
            None,
            vec![field("name", non_null(named("String")), vec![], None)],
        ),
        object(
            "__InputValue",
            None,
            vec![field("name", non_null(named("String")), vec![], None)],
        ),
        object(
            "__EnumValue",
            None,
            vec![field("name", non_null(named("String")), vec![], None)],
        ),
        object(
            "__Directive",
            None,
            vec![field("name", non_null(named("String")), vec![], None)],
        ),
        enumeration("__DirectiveLocation", &["QUERY", "MUTATION", "FIELD"]),
    ];
    json!({
        "queryType": { "name": "Query" },
        "mutationType": { "name": "Mutation" },
        "subscriptionType": null,
        "types": types,
        "directives": []
    })
}

/// The GraphQL server: `POST /graphql` (introspection or the continent reply),
/// `/graphql-500`, `/graphql-errors`, `/graphql-html`, `/graphql-big`; records every request.
pub struct GqlServer {
    pub base: String,
    pub port: u16,
    hits: Hits,
}

impl GqlServer {
    pub fn hits(&self) -> Vec<Hit> {
        self.hits.lock().unwrap().clone()
    }

    pub fn on(&self, path: &str) -> Vec<Hit> {
        hits_on(&self.hits, path)
    }

    pub fn count(&self, path: &str) -> usize {
        self.on(path).len()
    }
}

async fn read_body(mut body: hyper::body::Incoming) -> Vec<u8> {
    use hyper::body::Body as _;
    let mut out = Vec::new();
    while let Some(frame) = std::future::poll_fn(|cx| Pin::new(&mut body).poll_frame(cx)).await {
        let Ok(frame) = frame else { break };
        if let Ok(data) = frame.into_data() {
            out.extend_from_slice(&data);
        }
    }
    out
}

fn reply(status: u16, content_type: &str, body: String) -> hyper::Response<String> {
    hyper::Response::builder()
        .status(status)
        .header("content-type", content_type)
        .body(body)
        .unwrap()
}

pub async fn graphql_server() -> GqlServer {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let hits: Hits = Arc::default();
    let rec = hits.clone();
    let schema = Arc::new(json!({ "data": { "__schema": schema_fixture(0) } }).to_string());
    let big = Arc::new(json!({ "data": { "__schema": schema_fixture(9 * MIB) } }).to_string());
    tokio::spawn(async move {
        loop {
            let Ok((tcp, _)) = listener.accept().await else {
                return;
            };
            let (rec, schema, big) = (rec.clone(), schema.clone(), big.clone());
            tokio::spawn(async move {
                let service =
                    hyper::service::service_fn(
                        move |req: hyper::Request<hyper::body::Incoming>| {
                            let (rec, schema, big) = (rec.clone(), schema.clone(), big.clone());
                            async move {
                                let method = req.method().to_string();
                                let target = req
                                    .uri()
                                    .path_and_query()
                                    .map(|p| p.to_string())
                                    .unwrap_or_default();
                                let headers: Vec<(String, String)> = req
                                    .headers()
                                    .iter()
                                    .map(|(k, v)| {
                                        (
                                            k.to_string(),
                                            String::from_utf8_lossy(v.as_bytes()).into_owned(),
                                        )
                                    })
                                    .collect();
                                let body = read_body(req.into_body()).await;
                                let hit = Hit {
                                    method,
                                    target,
                                    headers,
                                    body,
                                    head: String::new(),
                                };
                                let path = hit.path().to_string();
                                let text = hit.body_text();
                                rec.lock().unwrap().push(hit);
                                let res = match path.as_str() {
                            "/graphql" if text.contains("__schema") => {
                                reply(200, "application/json", (*schema).clone())
                            }
                            "/graphql" => reply(200, "application/json", CONTINENT_REPLY.into()),
                            "/graphql-500" => reply(500, "text/plain", "oops".into()),
                            "/graphql-errors" => reply(
                                200,
                                "application/json",
                                r#"{"errors":[{"message":"Cannot query field \"__schema\""}]}"#
                                    .into(),
                            ),
                            "/graphql-html" => reply(200, "text/html", "<p>no</p>".into()),
                            "/graphql-big" => reply(200, "application/json", (*big).clone()),
                            _ => reply(404, "text/plain", String::new()),
                        };
                                Ok::<_, Infallible>(res)
                            }
                        },
                    );
                let _ = hyper::server::conn::http1::Builder::new()
                    .serve_connection(hyper_util::rt::TokioIo::new(tcp), service)
                    .await;
            });
        }
    });
    GqlServer {
        base: format!("http://127.0.0.1:{}", addr.port()),
        port: addr.port(),
        hits,
    }
}

// ---------------------------------------------------------------- WebSocket server

#[derive(Default)]
struct WsState {
    hits: Mutex<Vec<Hit>>,
    /// Close codes the server received, in order (`None` = close frame without code).
    closes: Mutex<Vec<Option<u16>>>,
    /// ALPN protocols each TLS client offered.
    alpn: Mutex<Vec<Vec<String>>>,
    accepted: AtomicUsize,
}

/// The WebSocket server of the fixture (`/ws/chat`, `/ws/bad-proto`, `/ws/404`,
/// `/ws/bad-accept`, `/ws/big`, `/ws/drop`, `/ws/302`, `/ws/401`) plus, for single
/// clauses: `/ws/greet` (a text frame `hello` in the same packet as the 101),
/// `/ws/hang` (never answers the head), `/ws/flood?n=<n>` (`n` text messages `x`),
/// `/ws/heavy` (9 text messages of 4 MiB), `/ws/cookie` (101 with `Set-Cookie: ws=1`).
pub struct WsServer {
    pub addr: SocketAddr,
    pub port: u16,
    state: Arc<WsState>,
}

impl WsServer {
    /// Handshake requests received, in order.
    pub fn hits(&self) -> Vec<Hit> {
        self.state.hits.lock().unwrap().clone()
    }

    pub fn on(&self, path: &str) -> Vec<Hit> {
        self.hits()
            .into_iter()
            .filter(|h| h.path() == path)
            .collect()
    }

    /// TCP connections accepted.
    pub fn connections(&self) -> usize {
        self.state.accepted.load(Ordering::SeqCst)
    }

    pub fn closes(&self) -> Vec<Option<u16>> {
        self.state.closes.lock().unwrap().clone()
    }

    pub fn alpn(&self) -> Vec<Vec<String>> {
        self.state.alpn.lock().unwrap().clone()
    }

    /// Waits (≤ 5 s) until the server received a close frame.
    pub async fn wait_close(&self) -> Option<u16> {
        let until = Instant::now() + WAIT;
        loop {
            if let Some(code) = self.closes().last() {
                return *code;
            }
            assert!(Instant::now() < until, "server got no close frame");
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    }
}

fn status_head(line: &str, extra: &str) -> String {
    format!("HTTP/1.1 {line}\r\n{extra}Content-Length: 0\r\nConnection: close\r\n\r\n")
}

async fn ws_conn<S: AsyncRead + AsyncWrite + Unpin + Send + 'static>(
    mut s: S,
    state: Arc<WsState>,
) {
    let Some(hit) = read_request(&mut s).await else {
        return;
    };
    let path = hit.path().to_string();
    let query = hit
        .target
        .split_once('?')
        .map(|(_, q)| q.to_string())
        .unwrap_or_default();
    let upgrade = hit
        .header("Upgrade")
        .is_some_and(|v| v.eq_ignore_ascii_case("websocket"));
    let key = hit.header("Sec-WebSocket-Key").unwrap_or_default();
    let offered: Vec<String> = hit
        .header_all("Sec-WebSocket-Protocol")
        .iter()
        .flat_map(|v| v.split(','))
        .map(|p| p.trim().to_string())
        .collect();
    state.hits.lock().unwrap().push(hit);
    if !upgrade {
        let _ = s
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok")
            .await;
        return;
    }
    let refuse = match path.as_str() {
        "/ws/404" => Some(status_head("404 Not Found", "")),
        "/ws/302" => Some(status_head("302 Found", "Location: /ws/chat\r\n")),
        "/ws/401" => Some(status_head(
            "401 Unauthorized",
            "WWW-Authenticate: Digest realm=\"x\", nonce=\"n\"\r\n",
        )),
        _ => None,
    };
    if let Some(head) = refuse {
        let _ = s.write_all(head.as_bytes()).await;
        return;
    }
    if path == "/ws/hang" {
        tokio::time::sleep(Duration::from_secs(10)).await;
        return;
    }
    let accept = if path == "/ws/bad-accept" {
        "AAAAAAAAAAAAAAAAAAAAAAAAAAA=".to_string()
    } else {
        tokio_tungstenite::tungstenite::handshake::derive_accept_key(key.as_bytes())
    };
    let protocol = if path == "/ws/bad-proto" {
        Some("x.v9")
    } else if offered.iter().any(|p| p == "chat.v2") {
        Some("chat.v2")
    } else {
        None
    };
    let mut head = format!(
        "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {accept}\r\n"
    );
    if let Some(p) = protocol {
        head.push_str(&format!("Sec-WebSocket-Protocol: {p}\r\n"));
    }
    if path == "/ws/cookie" {
        head.push_str("Set-Cookie: ws=1; Path=/\r\n");
    }
    head.push_str("\r\n");
    let mut bytes = head.into_bytes();
    if path == "/ws/greet" {
        // One unmasked text frame `hello`, in the same write as the head.
        bytes.extend_from_slice(&[0x81, 5]);
        bytes.extend_from_slice(b"hello");
    }
    if s.write_all(&bytes).await.is_err() {
        return;
    }
    let _ = s.flush().await;
    if path == "/ws/bad-accept" {
        tokio::time::sleep(Duration::from_secs(2)).await;
        return;
    }
    let mut ws = WebSocketStream::from_raw_socket(s, Role::Server, None).await;
    match path.as_str() {
        "/ws/drop" => {
            tokio::time::sleep(Duration::from_millis(200)).await;
            return;
        }
        "/ws/big" => {
            let _ = ws.send(Message::binary(vec![7u8; 17 * MIB])).await;
        }
        "/ws/flood" => {
            let n: usize = query
                .split('&')
                .find_map(|kv| kv.strip_prefix("n="))
                .and_then(|n| n.parse().ok())
                .unwrap_or(0);
            for _ in 0..n {
                if ws.send(Message::text("x")).await.is_err() {
                    return;
                }
            }
        }
        "/ws/heavy" => {
            for _ in 0..9 {
                if ws.send(Message::text("h".repeat(4 * MIB))).await.is_err() {
                    return;
                }
            }
        }
        _ => {}
    }
    while let Some(Ok(msg)) = ws.next().await {
        match msg {
            Message::Text(t) => {
                let t = t.as_str().to_string();
                if t == r#"{"type":"close-4000"}"# {
                    let _ = ws
                        .close(Some(CloseFrame {
                            code: CloseCode::from(4000),
                            reason: "bye".into(),
                        }))
                        .await;
                } else if t == r#"{"type":"burst"}"# {
                    for m in ["m1", "m2", "m3"] {
                        let _ = ws.feed(Message::text(m)).await;
                    }
                    let _ = ws.flush().await;
                } else if ws.send(Message::text(t)).await.is_err() {
                    return;
                }
            }
            Message::Binary(b) => {
                if ws.send(Message::binary(b)).await.is_err() {
                    return;
                }
            }
            Message::Close(frame) => {
                state
                    .closes
                    .lock()
                    .unwrap()
                    .push(frame.map(|f| u16::from(f.code)));
            }
            _ => {}
        }
    }
}

pub async fn ws_server() -> WsServer {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let state = Arc::new(WsState::default());
    let st = state.clone();
    tokio::spawn(async move {
        loop {
            let Ok((tcp, _)) = listener.accept().await else {
                return;
            };
            st.accepted.fetch_add(1, Ordering::SeqCst);
            tokio::spawn(ws_conn(tcp, st.clone()));
        }
    });
    WsServer {
        addr,
        port: addr.port(),
        state,
    }
}

/// A CA and a `localhost` leaf it signed; `ca_file` holds the CA PEM (an extra root).
pub struct Tls {
    pub dir: TempDir,
    pub ca_file: PathBuf,
    pub config: Arc<rustls::ServerConfig>,
}

pub fn tls_material() -> Tls {
    let mut p = rcgen::CertificateParams::new(Vec::<String>::new()).unwrap();
    p.is_ca = rcgen::IsCa::Ca(rcgen::BasicConstraints::Unconstrained);
    p.distinguished_name
        .push(rcgen::DnType::CommonName, "m7a test CA");
    p.key_usages = vec![
        rcgen::KeyUsagePurpose::KeyCertSign,
        rcgen::KeyUsagePurpose::DigitalSignature,
        rcgen::KeyUsagePurpose::CrlSign,
    ];
    let issuer =
        rcgen::CertifiedIssuer::self_signed(p, rcgen::KeyPair::generate().unwrap()).unwrap();
    let mut lp =
        rcgen::CertificateParams::new(vec!["localhost".to_string(), "127.0.0.1".to_string()])
            .unwrap();
    lp.distinguished_name
        .push(rcgen::DnType::CommonName, "localhost");
    let key = rcgen::KeyPair::generate().unwrap();
    let leaf = lp.signed_by(&key, &issuer).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let ca_file = dir.path().join("ca.pem");
    fs::write(&ca_file, issuer.pem()).unwrap();
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let mut config = rustls::ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(
            vec![
                CertificateDer::from(leaf.der().to_vec()),
                CertificateDer::from(issuer.der().to_vec()),
            ],
            PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(key.serialize_der())),
        )
        .unwrap();
    config.alpn_protocols = vec![b"http/1.1".to_vec()];
    Tls {
        dir,
        ca_file,
        config: Arc::new(config),
    }
}

/// The TLS variant (`wss://localhost:<port>`, also answering plain HTTPS GETs `200 ok`);
/// records the ALPN list each client offered.
pub async fn wss_server(tls: &Tls) -> WsServer {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let state = Arc::new(WsState::default());
    let st = state.clone();
    let config = tls.config.clone();
    tokio::spawn(async move {
        loop {
            let Ok((tcp, _)) = listener.accept().await else {
                return;
            };
            st.accepted.fetch_add(1, Ordering::SeqCst);
            let (st, config) = (st.clone(), config.clone());
            tokio::spawn(async move {
                let acceptor =
                    tokio_rustls::LazyConfigAcceptor::new(rustls::server::Acceptor::default(), tcp);
                let Ok(start) = acceptor.await else { return };
                let offered: Vec<String> = start
                    .client_hello()
                    .alpn()
                    .map(|list| {
                        list.map(|p| String::from_utf8_lossy(p).into_owned())
                            .collect()
                    })
                    .unwrap_or_default();
                st.alpn.lock().unwrap().push(offered);
                let Ok(stream) = start.into_stream(config).await else {
                    return;
                };
                ws_conn(stream, st).await;
            });
        }
    });
    WsServer {
        addr,
        port: addr.port(),
        state,
    }
}

// ---------------------------------------------------------------- CONNECT proxy

/// Records each `CONNECT host:port` line, then relays bytes both ways.
pub struct ConnectProxy {
    pub url: String,
    lines: Arc<Mutex<Vec<String>>>,
}

impl ConnectProxy {
    pub fn lines(&self) -> Vec<String> {
        self.lines.lock().unwrap().clone()
    }
}

pub async fn connect_proxy() -> ConnectProxy {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let lines: Arc<Mutex<Vec<String>>> = Arc::default();
    let rec = lines.clone();
    tokio::spawn(async move {
        loop {
            let Ok((mut tcp, _)) = listener.accept().await else {
                return;
            };
            let rec = rec.clone();
            tokio::spawn(async move {
                let Some(hit) = read_request(&mut tcp).await else {
                    return;
                };
                let first = hit.head.lines().next().unwrap_or("").to_string();
                rec.lock().unwrap().push(first);
                if hit.method != "CONNECT" {
                    let _ = tcp
                        .write_all(status_head("405 Method Not Allowed", "").as_bytes())
                        .await;
                    return;
                }
                let Ok(mut upstream) = TcpStream::connect(&hit.target).await else {
                    let _ = tcp
                        .write_all(status_head("502 Bad Gateway", "").as_bytes())
                        .await;
                    return;
                };
                if tcp
                    .write_all(b"HTTP/1.1 200 Connection established\r\n\r\n")
                    .await
                    .is_err()
                {
                    return;
                }
                let _ = tokio::io::copy_bidirectional(&mut tcp, &mut upstream).await;
            });
        }
    });
    ConnectProxy {
        url: format!("http://127.0.0.1:{}", addr.port()),
        lines,
    }
}

/// A proxy resolver sending every URL through `url`.
#[derive(Debug)]
pub struct FixedProxy(pub url::Url);

impl sendrook_http::ProxyResolver for FixedProxy {
    fn route<'a>(
        &'a self,
        _url: &'a url::Url,
    ) -> Pin<
        Box<
            dyn std::future::Future<
                    Output = Result<Vec<sendrook_http::ProxyRoute>, sendrook_http::HttpError>,
                > + Send
                + 'a,
        >,
    > {
        let route = sendrook_http::ProxyRoute::Http(self.0.clone());
        Box::pin(async move { Ok(vec![route]) })
    }
}

// ---------------------------------------------------------------- SSE server

#[derive(Default)]
struct SseState {
    hits: Mutex<Vec<Hit>>,
    prices: AtomicUsize,
    /// `/sse/prices` (first connection) has finished its 300 ms wait.
    waited: AtomicBool,
    /// When the server saw the client close `/sse/hold`.
    hold_closed: Mutex<Option<Instant>>,
    accepted: AtomicUsize,
}

/// The hand-written SSE server: `/sse/prices` (three connections as the fixture says),
/// `/sse/html`, `/sse/500`, `/sse/204`, `/sse/once`, `/sse/slow-head`, `/sse/quiet`,
/// `/sse/gzip`; plus `/sse/302` (→ `/sse/prices` with `Set-Cookie: hop=1`) and
/// `/sse/hold` (one event, then waits for the client to close).
pub struct SseServer {
    pub base: String,
    pub port: u16,
    state: Arc<SseState>,
}

impl SseServer {
    pub fn hits(&self) -> Vec<Hit> {
        self.state.hits.lock().unwrap().clone()
    }

    pub fn on(&self, path: &str) -> Vec<Hit> {
        self.hits()
            .into_iter()
            .filter(|h| h.path() == path)
            .collect()
    }

    pub fn waited(&self) -> bool {
        self.state.waited.load(Ordering::SeqCst)
    }

    pub fn hold_closed(&self) -> Option<Instant> {
        *self.state.hold_closed.lock().unwrap()
    }

    pub fn connections(&self) -> usize {
        self.state.accepted.load(Ordering::SeqCst)
    }
}

const STREAM_HEAD: &str = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-cache\r\nConnection: close\r\n\r\n";

async fn w(s: &mut TcpStream, b: &[u8]) {
    let _ = s.write_all(b).await;
}

async fn sse_conn(mut s: TcpStream, state: Arc<SseState>) {
    let Some(hit) = read_request(&mut s).await else {
        return;
    };
    let path = hit.path().to_string();
    state.hits.lock().unwrap().push(hit);
    match path.as_str() {
        "/sse/prices" => {
            let n = state.prices.fetch_add(1, Ordering::SeqCst) + 1;
            match n {
                1 => {
                    w(&mut s, STREAM_HEAD.as_bytes()).await;
                    w(&mut s, "\u{FEFF}: keep-alive\r\n".as_bytes()).await;
                    w(
                        &mut s,
                        b"event: price\nid: 1\ndata: {\"symbol\":\"BTC\",\"value\":1}\n\n",
                    )
                    .await;
                    let _ = s.flush().await;
                    tokio::time::sleep(Duration::from_millis(300)).await;
                    state.waited.store(true, Ordering::SeqCst);
                    w(&mut s, b"retry: 200\r\n\r\n").await;
                    w(&mut s, b"id: 2\rdata: a\rdata: b\r\r").await;
                    w(&mut s, b"data: tail").await;
                }
                2 => {
                    w(&mut s, STREAM_HEAD.as_bytes()).await;
                    w(&mut s, b"data: resumed\n\n").await;
                }
                _ => w(&mut s, b"HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n").await,
            }
        }
        "/sse/html" => {
            w(
                &mut s,
                b"HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: 9\r\nConnection: close\r\n\r\n<p>no</p>",
            )
            .await
        }
        "/sse/500" => {
            w(
                &mut s,
                b"HTTP/1.1 500 Internal Server Error\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
            )
            .await
        }
        "/sse/204" => w(&mut s, b"HTTP/1.1 204 No Content\r\nConnection: close\r\n\r\n").await,
        "/sse/once" => {
            w(&mut s, STREAM_HEAD.as_bytes()).await;
            w(&mut s, b"data: one\n\n").await;
        }
        "/sse/slow-head" => {
            tokio::time::sleep(Duration::from_secs(1)).await;
            w(&mut s, STREAM_HEAD.as_bytes()).await;
            w(&mut s, b"data: slow\n\n").await;
        }
        "/sse/quiet" => {
            w(&mut s, STREAM_HEAD.as_bytes()).await;
            let _ = s.flush().await;
            tokio::time::sleep(Duration::from_secs(1)).await;
            w(&mut s, b"data: late\n\n").await;
        }
        "/sse/gzip" => {
            w(&mut s, STREAM_HEAD.as_bytes()).await;
            w(&mut s, b"data: g\n\n").await;
        }
        "/sse/302" => {
            w(
                &mut s,
                b"HTTP/1.1 302 Found\r\nLocation: /sse/prices\r\nSet-Cookie: hop=1; Path=/\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
            )
            .await
        }
        "/sse/hold" => {
            w(&mut s, STREAM_HEAD.as_bytes()).await;
            w(&mut s, b"data: x\n\n").await;
            let _ = s.flush().await;
            let mut buf = [0u8; 64];
            loop {
                match s.read(&mut buf).await {
                    Ok(0) | Err(_) => break,
                    Ok(_) => {}
                }
            }
            *state.hold_closed.lock().unwrap() = Some(Instant::now());
        }
        _ => {
            w(
                &mut s,
                b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
            )
            .await
        }
    }
    let _ = s.flush().await;
    let _ = s.shutdown().await;
}

pub async fn sse_server() -> SseServer {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let state = Arc::new(SseState::default());
    let st = state.clone();
    tokio::spawn(async move {
        loop {
            let Ok((tcp, _)) = listener.accept().await else {
                return;
            };
            st.accepted.fetch_add(1, Ordering::SeqCst);
            tokio::spawn(sse_conn(tcp, st.clone()));
        }
    });
    SseServer {
        base: format!("http://127.0.0.1:{}", addr.port()),
        port: addr.port(),
        state,
    }
}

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

pub fn kv(key: &str, value: &str) -> KeyValue {
    KeyValue::new(key, value)
}

pub fn bearer(token: &str) -> Auth {
    Auth::Bearer(BearerAuth {
        token: token.into(),
        prefix: None,
        extra: Extra::new(),
    })
}

pub fn request(name: &str, kind: RequestKind, method: &str, url: &str) -> Request {
    Request {
        kind,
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

pub fn graphql_body(query: &str, variables: &str, operation_name: Option<&str>) -> Body {
    Body::Graphql {
        query: query.into(),
        variables: variables.into(),
        operation_name: operation_name.map(str::to_owned),
        extra: Extra::new(),
    }
}

/// A `kind: graphql` request posting to `{{countriesApi}}<path>`.
pub fn gql_request(name: &str, path: &str, variables: &str) -> Request {
    let mut r = request(
        name,
        RequestKind::Graphql,
        "POST",
        &format!("{{{{countriesApi}}}}{path}"),
    );
    r.body = graphql_body("{ continent(code: \"AS\") { name } }", variables, None);
    r
}

/// A `kind: websocket` request to `ws://{{chatHost}}<path>`.
pub fn ws_request(name: &str, path: &str) -> Request {
    let mut r = request(
        name,
        RequestKind::Websocket,
        "GET",
        &format!("ws://{{{{chatHost}}}}{path}"),
    );
    r.realtime = Some(RealtimeSpec::default());
    r
}

/// A `kind: sse` request to `http://{{sseHost}}<path>`.
pub fn sse_request(name: &str, path: &str) -> Request {
    let mut r = request(
        name,
        RequestKind::Sse,
        "GET",
        &format!("http://{{{{sseHost}}}}{path}"),
    );
    r.realtime = Some(RealtimeSpec::default());
    r
}

pub fn countries() -> Request {
    let mut r = request(
        "Countries",
        RequestKind::Graphql,
        "POST",
        "{{countriesApi}}/graphql",
    );
    r.body = graphql_body(COUNTRIES_QUERY, COUNTRIES_VARIABLES, Some("Countries"));
    r
}

pub fn chat_stream() -> Request {
    let mut r = request(
        "Chat stream",
        RequestKind::Websocket,
        "GET",
        "ws://{{chatHost}}/ws/chat?room=ops",
    );
    r.headers = vec![kv("X-Trace", "t1"), kv("Sec-WebSocket-Protocol", "chat.v2")];
    r.realtime = Some(RealtimeSpec {
        messages: vec![SavedMessage {
            name: "ping".into(),
            format: MessageFormat::Json,
            text: r#"{"type":"ping"}"#.into(),
        }],
        ping_interval_s: None,
        reconnect: None,
        extra: Extra::new(),
    });
    r
}

pub fn live_prices() -> Request {
    request(
        "Live prices",
        RequestKind::Sse,
        "GET",
        "http://{{sseHost}}/sse/prices",
    )
}

pub fn get_json() -> Request {
    request(
        "Get JSON",
        RequestKind::Http,
        "GET",
        "{{countriesApi}}/graphql-html",
    )
}

#[derive(Clone, Copy, Debug)]
pub struct ProtoIds {
    pub local: Id,
    pub protocols: Id,
    pub countries: Id,
    pub chat: Id,
    pub prices: Id,
    pub get_json: Id,
}

/// The `proto-api` model for the given servers (`format_version` 6 as written).
pub fn proto_model(gql: &str, chat_host: &str, sse_host: &str) -> (Workspace, ProtoIds) {
    let (c, w, s, g) = (countries(), chat_stream(), live_prices(), get_json());
    let mut token = var("token", "");
    token.secret = true;
    let local = Environment {
        id: Id::new(),
        name: "Local".into(),
        color: None,
        variables: vec![
            var("countriesApi", gql),
            var("chatHost", chat_host),
            var("sseHost", sse_host),
            var("continent", "AS"),
            token,
        ],
        extra: Extra::new(),
    };
    let protocols = Collection {
        id: Id::new(),
        name: "Protocols".into(),
        auth: bearer("{{token}}"),
        settings: RequestSettings::default(),
        items: vec![
            Item::Request(c.clone()),
            Item::Request(w.clone()),
            Item::Request(s.clone()),
            Item::Request(g.clone()),
        ],
        description: String::new(),
        variables: vec![],
        headers: vec![],
        extra: Extra::new(),
        scripts: Default::default(),
    };
    let ids = ProtoIds {
        local: local.id,
        protocols: protocols.id,
        countries: c.id,
        chat: w.id,
        prices: s.id,
        get_json: g.id,
    };
    let ws = Workspace {
        default_env: None,
        id: Id::new(),
        name: "proto-api".into(),
        format_version: 6,
        settings: RequestSettings::default(),
        collections: vec![protocols],
        examples: Default::default(),
        variables: vec![],
        environments: vec![local],
        extra: Extra::new(),
    };
    (ws, ids)
}

/// Request `id` of `ws`, mutably.
pub fn req_mut(ws: &mut Workspace, id: Id) -> &mut Request {
    fn find(items: &mut [Item], id: Id) -> Option<&mut Request> {
        items.iter_mut().find_map(|i| match i {
            Item::Request(r) if r.id == id => Some(r),
            Item::Request(_) => None,
            Item::Folder(f) => find(&mut f.items, id),
        })
    }
    ws.collections
        .iter_mut()
        .find_map(|c| find(&mut c.items, id))
        .expect("no such request")
}

/// Collection `Protocols` of `ws`, mutably.
pub fn protocols_mut(ws: &mut Workspace) -> &mut Collection {
    ws.collections
        .iter_mut()
        .find(|c| c.name == "Protocols")
        .unwrap()
}

/// Adds `r` to `Protocols` and returns its id.
pub fn add(ws: &mut Workspace, r: Request) -> Id {
    let id = r.id;
    protocols_mut(ws).items.push(Item::Request(r));
    id
}

// ---------------------------------------------------------------- engine fixture

pub fn save_workspace(dir: &Path, ws: &Workspace) {
    sendrook_workspace::save(ws, dir, &mut sendrook_workspace::FileIndex::default()).unwrap();
}

pub fn options(store: &Arc<MemoryStore>, data: &Path) -> SharedOptions {
    SharedOptions {
        secret_store: std::sync::Arc::new(sendrook_storage::OneStore(
            store.clone() as Arc<dyn SecretStore>
        )),
        settings_path: Some(data.join("settings.json")),
        data_dir: Some(data.to_path_buf()),
        ..SharedOptions::new(sendrook_test_support::memory_stores())
    }
}

/// `proto-api` open on an engine: trusted, `Local` selected, `token` = `tok-7f3a`.
pub struct Proto {
    pub tmp: TempDir,
    pub root: PathBuf,
    pub data: TempDir,
    pub store: Arc<MemoryStore>,
    pub shared: Arc<EngineShared>,
    pub engine: Engine,
    pub gql: GqlServer,
    pub ws: WsServer,
    pub sse: SseServer,
    pub ids: ProtoIds,
    pub model: Workspace,
}

pub async fn proto() -> Proto {
    proto_with(|_, _| {}).await
}

/// `proto-api` with `edit` applied to the model before it is written.
pub async fn proto_with(edit: impl FnOnce(&mut Workspace, &ProtoIds)) -> Proto {
    let gql = graphql_server().await;
    let ws_srv = ws_server().await;
    let sse = sse_server().await;
    let (mut model, ids) = proto_model(
        &gql.base,
        &format!("127.0.0.1:{}", ws_srv.port),
        &format!("127.0.0.1:{}", sse.port),
    );
    edit(&mut model, &ids);
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("proto-api");
    fs::create_dir_all(&root).unwrap();
    let root = root.canonicalize().unwrap();
    save_workspace(&root, &model);
    let data = tempfile::tempdir().unwrap();
    let store = Arc::new(MemoryStore::default());
    let shared = EngineShared::new(options(&store, data.path())).unwrap();
    let engine = Engine::with_shared(shared.clone());
    engine.open_workspace(&root).await.unwrap();
    engine
        .set_workspace_trust(TrustDecision::Trust)
        .await
        .unwrap();
    engine.select_environment(Some(ids.local)).await.unwrap();
    engine
        .secret_set(
            SecretScope::Environment { id: ids.local },
            "token".into(),
            TOKEN.into(),
        )
        .await
        .unwrap();
    Proto {
        tmp,
        root,
        data,
        store,
        shared,
        engine,
        gql,
        ws: ws_srv,
        sse,
        ids,
        model,
    }
}

impl Proto {
    pub async fn exec(&self, id: Id) -> Result<ExecutionResult, EngineError> {
        self.engine
            .execute(id, SendContext::default(), CancellationToken::new())
            .await
    }

    /// Sends `id` and expects a completed exchange.
    pub async fn ok(&self, id: Id) -> (Response, SentRequest, Vec<Diagnostic>) {
        completed(self.exec(id).await.unwrap())
    }

    /// Sends `id` the way a tab does (`request_send`): the send is recorded in history.
    pub async fn send_tab(&self, id: Id) -> ResponseView {
        let view = self
            .engine
            .send_for_tab(
                "tab-m7a",
                id,
                SendContext::default(),
                CancellationToken::new(),
            )
            .await
            .unwrap()
            .expect("a response view");
        self.engine.history_idle().await;
        view
    }

    /// The file of request `id`.
    pub fn file(&self, id: Id) -> PathBuf {
        self.engine.item_file(id).unwrap()
    }

    /// Number of history entries (after pending writes land).
    pub async fn history_count(&self) -> usize {
        self.engine.history_idle().await;
        self.engine
            .history_list(history_query())
            .await
            .unwrap()
            .entries
            .len()
    }

    pub fn console(&self) -> Vec<ConsoleEntry> {
        console(&self.engine)
    }

    /// Another engine over the same shared state with `dir` open (not trusted).
    pub async fn untrusted_copy(&self, edit: impl FnOnce(&mut Workspace)) -> (TempDir, Engine) {
        let mut ws = self.model.clone();
        edit(&mut ws);
        let other = tempfile::tempdir().unwrap();
        let dir = other.path().join("proto-copy");
        fs::create_dir_all(&dir).unwrap();
        save_workspace(&dir, &ws);
        let engine = Engine::with_shared(self.shared.clone());
        engine.open_workspace(&dir).await.unwrap();
        engine
            .select_environment(Some(self.ids.local))
            .await
            .unwrap();
        (other, engine)
    }
}

pub fn history_query() -> HistoryQuery {
    HistoryQuery {
        text: None,
        request_id: None,
        before: None,
        limit: 200,
    }
}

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

pub fn body_bytes(r: &Response) -> Vec<u8> {
    match &r.body {
        ResponseBody::Memory(b) => b.clone(),
        ResponseBody::File(p) => fs::read(p).unwrap(),
    }
}

/// `(code, args)` of an engine error.
pub fn err_parts(e: &EngineError) -> (String, BTreeMap<String, String>) {
    (e.code().to_string(), e.args())
}

/// `(code, args)` of the error of `r`.
pub fn err_of<T>(r: Result<T, EngineError>) -> (String, BTreeMap<String, String>) {
    match r {
        Ok(_) => panic!("expected an error"),
        Err(e) => err_parts(&e),
    }
}

/// `(code, args)` of an HTTP-layer error.
pub fn http_err<T>(r: Result<T, sendrook_http::HttpError>) -> (String, BTreeMap<String, String>) {
    match r {
        Ok(_) => panic!("expected an error"),
        Err(e) => (e.code().to_string(), e.args()),
    }
}

pub fn codes(warnings: &[Diagnostic]) -> Vec<String> {
    warnings.iter().map(|d| d.code.clone()).collect()
}

pub fn with_code<'a>(warnings: &'a [Diagnostic], code: &str) -> Vec<&'a Diagnostic> {
    warnings.iter().filter(|d| d.code == code).collect()
}

pub fn sent_values(sent: &SentRequest, name: &str) -> Vec<String> {
    sent.headers
        .iter()
        .filter(|h| h.name.eq_ignore_ascii_case(name))
        .map(|h| h.value.clone())
        .collect()
}

/// The keys of a JSON object text, in the order written.
pub fn key_order(text: &str) -> Vec<String> {
    let v: Value = serde_json::from_str(text).unwrap();
    let keys: Vec<String> = v.as_object().unwrap().keys().cloned().collect();
    let mut found: Vec<(usize, String)> = keys
        .into_iter()
        .map(|k| {
            let needle = format!("\"{k}\":");
            (text.find(&needle).unwrap(), k)
        })
        .collect();
    found.sort();
    found.into_iter().map(|(_, k)| k).collect()
}

// ---------------------------------------------------------------- HTTP-level requests

/// A resolved request with user headers (in order) and no body.
pub fn resolved(method: &str, url: &str, headers: &[(&str, &str)]) -> ResolvedRequest {
    ResolvedRequest {
        method: method.into(),
        url: url.into(),
        params: vec![],
        headers: headers
            .iter()
            .map(|(k, v)| ResolvedHeader {
                name: k.to_string(),
                value: v.to_string(),
                origin: HeaderOrigin {
                    kind: HeaderOriginKind::Request,
                    id: None,
                    name: None,
                },
            })
            .collect(),
        disabled_auto_headers: vec![],
        body: ResolvedBody::None,
        settings: EffectiveSettings::default(),
        auth: WireAuth::None,
    }
}

// ---------------------------------------------------------------- sessions

/// A live session: its handle and every event, forwarded from the bounded channel the
/// engine writes so that the engine never waits on the test.
pub struct Live {
    pub tab: String,
    pub handle: SessionHandle,
    pub cancel: CancellationToken,
    pub rx: mpsc::UnboundedReceiver<SessionEvent>,
}

/// Opens a session of `id` in tab `tab`; events are forwarded to [`Live::rx`].
pub async fn open_live(
    engine: &Engine,
    tab: &str,
    id: Id,
    ctx: SendContext,
) -> Result<Live, EngineError> {
    let (live, _) = open_live_counted(engine, tab, id, ctx).await;
    live
}

/// [`open_live`], also returning a counter of events received so far.
pub async fn open_live_counted(
    engine: &Engine,
    tab: &str,
    id: Id,
    ctx: SendContext,
) -> (Result<Live, EngineError>, Arc<AtomicUsize>) {
    let (tx, mut bounded) = mpsc::channel(256);
    let (fwd, rx) = mpsc::unbounded_channel();
    let count = Arc::new(AtomicUsize::new(0));
    let c = count.clone();
    tokio::spawn(async move {
        while let Some(e) = bounded.recv().await {
            c.fetch_add(1, Ordering::SeqCst);
            if fwd.send(e).is_err() {
                return;
            }
        }
    });
    let cancel = CancellationToken::new();
    let opened = engine
        .open_session(tab, id, ctx, tx, cancel.clone())
        .await
        .map(|handle| Live {
            tab: tab.to_string(),
            handle,
            cancel,
            rx,
        });
    (opened, count)
}

impl Live {
    /// The next event (≤ 5 s).
    pub async fn next(&mut self) -> SessionEvent {
        tokio::time::timeout(WAIT, self.rx.recv())
            .await
            .expect("no session event within 5 s")
            .expect("event channel closed")
    }

    /// Events up to and including the first one matching `pred`.
    pub async fn until(&mut self, pred: impl Fn(&SessionEvent) -> bool) -> Vec<SessionEvent> {
        let mut seen = Vec::new();
        loop {
            let e = self.next().await;
            let hit = pred(&e);
            seen.push(e);
            if hit {
                return seen;
            }
        }
    }

    /// The first message matching `pred` (other events skipped).
    pub async fn message(&mut self, pred: impl Fn(&SessionMessage) -> bool) -> SessionMessage {
        loop {
            if let SessionEvent::Message(m) = self.next().await
                && pred(&m)
            {
                return m;
            }
        }
    }

    /// The `Closed` event (other events skipped).
    pub async fn closed(&mut self) -> (Option<u16>, Option<String>, CloseBy) {
        loop {
            if let SessionEvent::Closed { code, reason, by } = self.next().await {
                return (code, reason, by);
            }
        }
    }

    /// The `Open` handshake (other events skipped).
    pub async fn opened(&mut self) -> sendrook_model::SessionHandshake {
        loop {
            if let SessionEvent::Open { handshake } = self.next().await {
                return handshake;
            }
        }
    }
}

pub fn text_msg(text: &str) -> sendrook_model::OutgoingMessage {
    sendrook_model::OutgoingMessage {
        format: MessageFormat::Text,
        text: text.into(),
    }
}

pub fn json_msg(text: &str) -> sendrook_model::OutgoingMessage {
    sendrook_model::OutgoingMessage {
        format: MessageFormat::Json,
        text: text.into(),
    }
}

pub fn binary_msg(base64: &str) -> sendrook_model::OutgoingMessage {
    sendrook_model::OutgoingMessage {
        format: MessageFormat::Binary,
        text: base64.into(),
    }
}

/// The repository root.
pub fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}
