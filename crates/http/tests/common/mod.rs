//! Shared helpers for sendrook-http integration tests: raw local TCP servers
//! (127.0.0.1:0 only) and `ResolvedRequest` builders.
#![allow(dead_code)]

use std::convert::Infallible;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bytes::Bytes;
use http_body_util::Full;
use hyper_util::rt::{TokioExecutor, TokioIo};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use rustls::{RootCertStore, ServerConfig};
use sendrook_model::{
    HeaderOrigin, RequestSettings, ResolvedBody, ResolvedHeader, ResolvedRequest, SentRequest,
};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::oneshot;
use tokio_rustls::TlsAcceptor;

/// Plain `200 OK` with an empty body; valid for every method including HEAD.
pub const OK_EMPTY: &[u8] = b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n";

/// A `ResolvedRequest` with no params/headers/body and the default effective settings.
pub fn resolved(method: &str, url: &str) -> ResolvedRequest {
    ResolvedRequest {
        method: method.into(),
        url: url.into(),
        params: Vec::new(),
        headers: Vec::new(),
        disabled_auto_headers: Vec::new(),
        body: ResolvedBody::None,
        settings: RequestSettings::default().effective(),
        auth: Default::default(),
    }
}

/// `(key, value)` pairs from string slices.
pub fn pairs(items: &[(&str, &str)]) -> Vec<(String, String)> {
    items
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect()
}

/// Request header rows (origin `auto`) from string slices.
pub fn headers(items: &[(&str, &str)]) -> Vec<ResolvedHeader> {
    items
        .iter()
        .map(|(k, v)| ResolvedHeader {
            name: (*k).to_owned(),
            value: (*v).to_owned(),
            origin: HeaderOrigin::auto(),
        })
        .collect()
}

/// `(name, value)` pairs of the headers `sent` wrote.
pub fn sent_pairs(sent: &SentRequest) -> Vec<(String, String)> {
    (sent.headers.iter())
        .map(|h| (h.name.clone(), h.value.clone()))
        .collect()
}

/// Reads one HTTP/1.1 request: the head up to CRLFCRLF plus a `Content-Length` body.
/// Returns the exact bytes received.
pub async fn read_request<S: AsyncRead + Unpin>(stream: &mut S) -> Vec<u8> {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    let head_end = loop {
        if let Some(pos) = find(&buf, b"\r\n\r\n") {
            break pos + 4;
        }
        let n = stream.read(&mut chunk).await.expect("read request head");
        if n == 0 {
            return buf;
        }
        buf.extend_from_slice(&chunk[..n]);
    };
    let head = String::from_utf8_lossy(&buf[..head_end]).into_owned();
    let content_length = header_lines(&head)
        .into_iter()
        .find(|(name, _)| name.eq_ignore_ascii_case("content-length"))
        .map(|(_, value)| {
            value
                .trim()
                .parse::<usize>()
                .expect("numeric content-length")
        })
        .unwrap_or(0);
    while buf.len() < head_end + content_length {
        let n = stream.read(&mut chunk).await.expect("read request body");
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&chunk[..n]);
    }
    buf
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

/// Raw capture server: accepts one connection, reads one request, sends its exact
/// bytes through the returned channel, then replies with `response` and closes.
pub async fn capture_server(response: &[u8]) -> (SocketAddr, oneshot::Receiver<Vec<u8>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("local addr");
    let response = response.to_vec();
    let (tx, rx) = oneshot::channel();
    tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.expect("accept");
        let raw = read_request(&mut stream).await;
        let _ = tx.send(raw);
        let _ = stream.write_all(&response).await;
        let _ = stream.shutdown().await;
    });
    (addr, rx)
}

/// Scripted responder: serves one connection — reads the request, waits `delay`,
/// writes `response`, then closes the connection (which also terminates a
/// close-delimited body).
pub async fn scripted_server(response: &[u8], delay: Duration) -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("local addr");
    let response = response.to_vec();
    tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.expect("accept");
        let _ = read_request(&mut stream).await;
        tokio::time::sleep(delay).await;
        let _ = stream.write_all(&response).await;
        let _ = stream.flush().await;
        let _ = stream.shutdown().await;
    });
    addr
}

/// Keep-alive responder: serves one connection — reads the request, writes `response`
/// and then keeps the connection open (the client must not wait for the close).
pub async fn keep_alive_server(response: &[u8]) -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("local addr");
    let response = response.to_vec();
    tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.expect("accept");
        let _ = read_request(&mut stream).await;
        let _ = stream.write_all(&response).await;
        let _ = stream.flush().await;
        // Hold the connection open until the client goes away.
        let mut sink = [0u8; 1024];
        while matches!(stream.read(&mut sink).await, Ok(n) if n > 0) {}
    });
    addr
}

/// Splits captured request bytes into the request line and the raw header lines
/// (exact text, no trailing CRLF).
pub fn split_head(raw: &[u8]) -> (String, Vec<String>) {
    let end = find(raw, b"\r\n\r\n").expect("complete request head");
    let head = String::from_utf8(raw[..end].to_vec()).expect("utf-8 head");
    let mut lines = head.split("\r\n").map(str::to_owned);
    let request_line = lines.next().expect("request line");
    (request_line, lines.collect())
}

/// `(name, value)` pairs of a head (request line skipped), value with leading
/// whitespace trimmed, names kept in their exact casing.
pub fn header_lines(head: &str) -> Vec<(String, String)> {
    head.split("\r\n")
        .skip(1)
        .take_while(|line| !line.is_empty())
        .map(|line| {
            let (name, value) = line.split_once(':').expect("header line has ':'");
            (name.to_owned(), value.trim_start().to_owned())
        })
        .collect()
}

/// Header pairs of captured request bytes.
pub fn captured_headers(raw: &[u8]) -> Vec<(String, String)> {
    let end = find(raw, b"\r\n\r\n").expect("complete request head");
    header_lines(&String::from_utf8_lossy(&raw[..end + 2]))
}

// ------------------------------------------------------------ multi-request servers

/// Requests a `route_server` received, one entry per connection, in arrival order.
pub type Recorded = Arc<Mutex<Vec<Vec<u8>>>>;

/// Serves any number of connections, one request each: records the request bytes and
/// replies with `respond(own_addr, request_path)`, then closes.
pub async fn route_server<F>(respond: F) -> (SocketAddr, Recorded)
where
    F: Fn(SocketAddr, &str) -> Vec<u8> + Send + Sync + 'static,
{
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("local addr");
    let recorded: Recorded = Arc::default();
    let log = recorded.clone();
    let respond = Arc::new(respond);
    tokio::spawn(async move {
        loop {
            let Ok((mut stream, _)) = listener.accept().await else {
                return;
            };
            let raw = read_request(&mut stream).await;
            let (request_line, _) = split_head(&raw);
            let path = request_line.split(' ').nth(1).unwrap_or("/").to_owned();
            log.lock().unwrap().push(raw);
            let response = respond(addr, &path);
            let _ = stream.write_all(&response).await;
            let _ = stream.shutdown().await;
        }
    });
    (addr, recorded)
}

/// A redirect response with an empty body.
pub fn redirect(status: u16, location: &str) -> Vec<u8> {
    format!("HTTP/1.1 {status} Redirect\r\nLocation: {location}\r\nContent-Length: 0\r\n\r\n")
        .into_bytes()
}

/// A `200 OK` response carrying `body`.
pub fn ok_with(body: &str) -> Vec<u8> {
    format!(
        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    )
    .into_bytes()
}

// ------------------------------------------------------------ TLS

fn provider() -> Arc<rustls::crypto::CryptoProvider> {
    Arc::new(rustls::crypto::ring::default_provider())
}

/// Server config with a fresh self-signed cert for `localhost`/`127.0.0.1`, the given ALPN
/// protocols and, when `client_ca` is set, mandatory client certificates signed by it.
pub fn tls_acceptor(alpn: &[&[u8]], client_ca: Option<CertificateDer<'static>>) -> TlsAcceptor {
    let rcgen::CertifiedKey { cert, signing_key } =
        rcgen::generate_simple_self_signed(vec!["localhost".into(), "127.0.0.1".into()])
            .expect("self-signed cert");
    let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(signing_key.serialize_der()));
    let builder = ServerConfig::builder_with_provider(provider())
        .with_safe_default_protocol_versions()
        .expect("protocol versions");
    let builder = match client_ca {
        Some(ca) => {
            let mut roots = RootCertStore::empty();
            roots.add(ca).expect("add CA");
            let verifier = rustls::server::WebPkiClientVerifier::builder_with_provider(
                roots.into(),
                provider(),
            )
            .build()
            .expect("client verifier");
            builder.with_client_cert_verifier(verifier)
        }
        None => builder.with_no_client_auth(),
    };
    let mut config = builder
        .with_single_cert(vec![cert.der().clone()], key)
        .expect("server cert");
    config.alpn_protocols = alpn.iter().map(|p| p.to_vec()).collect();
    TlsAcceptor::from(Arc::new(config))
}

/// HTTPS/1.1 server: per connection, handshake, read one request, reply `response`, close.
/// Failed handshakes are ignored (they are what some tests expect).
pub async fn tls_server(acceptor: TlsAcceptor, response: &[u8]) -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("local addr");
    let response = response.to_vec();
    tokio::spawn(async move {
        loop {
            let Ok((tcp, _)) = listener.accept().await else {
                return;
            };
            let acceptor = acceptor.clone();
            let response = response.clone();
            tokio::spawn(async move {
                let Ok(mut tls) = acceptor.accept(tcp).await else {
                    return;
                };
                let _ = read_request(&mut tls).await;
                let _ = tls.write_all(&response).await;
                let _ = tls.shutdown().await;
            });
        }
    });
    addr
}

/// HTTPS server speaking HTTP/2 only (hyper), answering every request `200 "h2 ok"`.
pub async fn h2_server() -> SocketAddr {
    let acceptor = tls_acceptor(&[b"h2"], None);
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("local addr");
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
                    Ok::<_, Infallible>(hyper::Response::new(Full::new(Bytes::from_static(
                        b"h2 ok",
                    ))))
                });
                let _ = hyper::server::conn::http2::Builder::new(TokioExecutor::new())
                    .serve_connection(TokioIo::new(tls), service)
                    .await;
            });
        }
    });
    addr
}

/// Client-auth material: a CA certificate (for the server) plus a client certificate
/// signed by it and its key, both PEM (for the client).
pub struct ClientAuth {
    pub ca: CertificateDer<'static>,
    pub cert_pem: String,
    pub key_pem: String,
}

pub fn client_auth() -> ClientAuth {
    let mut ca_params = rcgen::CertificateParams::new(Vec::<String>::new()).expect("CA params");
    ca_params.is_ca = rcgen::IsCa::Ca(rcgen::BasicConstraints::Unconstrained);
    ca_params.key_usages = vec![
        rcgen::KeyUsagePurpose::KeyCertSign,
        rcgen::KeyUsagePurpose::DigitalSignature,
        rcgen::KeyUsagePurpose::CrlSign,
    ];
    let ca = rcgen::CertifiedIssuer::self_signed(ca_params, rcgen::KeyPair::generate().unwrap())
        .expect("CA cert");

    let mut params = rcgen::CertificateParams::new(vec!["client".to_owned()]).expect("params");
    params.extended_key_usages = vec![rcgen::ExtendedKeyUsagePurpose::ClientAuth];
    let key = rcgen::KeyPair::generate().unwrap();
    let cert = params.signed_by(&key, &ca).expect("client cert");
    ClientAuth {
        ca: ca.der().clone(),
        cert_pem: cert.pem(),
        key_pem: key.serialize_pem(),
    }
}

// ------------------------------------------------------------ proxies

/// What a test proxy observed: accepted connections and the first line of each.
#[derive(Clone, Default)]
pub struct ProxyLog {
    pub connections: Arc<AtomicUsize>,
    pub first_lines: Arc<Mutex<Vec<String>>>,
}

impl ProxyLog {
    pub fn connections(&self) -> usize {
        self.connections.load(Ordering::SeqCst)
    }
    pub fn first_lines(&self) -> Vec<String> {
        self.first_lines.lock().unwrap().clone()
    }
}

/// Minimal HTTP proxy: `CONNECT host:port` → tunnel; absolute-form request → forwards the
/// request bytes unchanged to the origin and pipes the reply back.
pub async fn http_proxy() -> (SocketAddr, ProxyLog) {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("local addr");
    let log = ProxyLog::default();
    let seen = log.clone();
    tokio::spawn(async move {
        loop {
            let Ok((mut client, _)) = listener.accept().await else {
                return;
            };
            seen.connections.fetch_add(1, Ordering::SeqCst);
            let seen = seen.clone();
            tokio::spawn(async move {
                let raw = read_request(&mut client).await;
                let (request_line, _) = split_head(&raw);
                seen.first_lines.lock().unwrap().push(request_line.clone());
                let mut parts = request_line.split(' ');
                let method = parts.next().unwrap_or_default();
                let target = parts.next().unwrap_or_default();
                if method == "CONNECT" {
                    let mut upstream = TcpStream::connect(target).await.expect("tunnel target");
                    client
                        .write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n")
                        .await
                        .unwrap();
                    let _ = tokio::io::copy_bidirectional(&mut client, &mut upstream).await;
                } else {
                    let url = url::Url::parse(target).expect("absolute-form target");
                    let origin = format!(
                        "{}:{}",
                        url.host_str().unwrap(),
                        url.port_or_known_default().unwrap()
                    );
                    let mut upstream = TcpStream::connect(origin).await.expect("origin");
                    upstream.write_all(&raw).await.unwrap();
                    let _ = tokio::io::copy_bidirectional(&mut client, &mut upstream).await;
                }
            });
        }
    });
    (addr, log)
}

/// Minimal SOCKS5 server: no-auth method, CONNECT command (IPv4, domain, IPv6 targets).
pub async fn socks5_proxy() -> (SocketAddr, ProxyLog) {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("local addr");
    let log = ProxyLog::default();
    let seen = log.clone();
    tokio::spawn(async move {
        loop {
            let Ok((mut client, _)) = listener.accept().await else {
                return;
            };
            seen.connections.fetch_add(1, Ordering::SeqCst);
            tokio::spawn(async move {
                let mut greeting = [0u8; 2];
                client.read_exact(&mut greeting).await.unwrap();
                assert_eq!(greeting[0], 5, "SOCKS version");
                let mut methods = vec![0u8; usize::from(greeting[1])];
                client.read_exact(&mut methods).await.unwrap();
                assert!(methods.contains(&0), "client offers no-auth");
                client.write_all(&[5, 0]).await.unwrap();

                let mut request = [0u8; 4];
                client.read_exact(&mut request).await.unwrap();
                assert_eq!(request[..2], [5, 1], "SOCKS5 CONNECT");
                let host = match request[3] {
                    1 => {
                        let mut ip = [0u8; 4];
                        client.read_exact(&mut ip).await.unwrap();
                        std::net::Ipv4Addr::from(ip).to_string()
                    }
                    3 => {
                        let len = client.read_u8().await.unwrap();
                        let mut name = vec![0u8; usize::from(len)];
                        client.read_exact(&mut name).await.unwrap();
                        String::from_utf8(name).unwrap()
                    }
                    4 => {
                        let mut ip = [0u8; 16];
                        client.read_exact(&mut ip).await.unwrap();
                        format!("[{}]", std::net::Ipv6Addr::from(ip))
                    }
                    other => panic!("unknown address type {other}"),
                };
                let port = client.read_u16().await.unwrap();
                let mut upstream = TcpStream::connect(format!("{host}:{port}"))
                    .await
                    .expect("socks target");
                client
                    .write_all(&[5, 0, 0, 1, 0, 0, 0, 0, 0, 0])
                    .await
                    .unwrap();
                let _ = tokio::io::copy_bidirectional(&mut client, &mut upstream).await;
            });
        }
    });
    (addr, log)
}
