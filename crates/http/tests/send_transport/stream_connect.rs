//! `stream_connect` raw byte-stream transport for `mqtt`/`mqtts`: default ports 1883/8883,
//! origin without userinfo, HTTP proxy `CONNECT` tunnel (settings, Manual, PAC, NO_PROXY),
//! TLS without ALPN, extra CA roots, client certificates, timeout, cancel, bad schemes.
//! Module of the `send_transport` binary; local servers only.

use std::future::Future;
use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use rustls::ServerConfig;
use rustls::pki_types::CertificateDer;
use sendrook_http::{
    HttpError, ProxyConfig, ProxyResolver, ProxyRoute, ResolvedClientCert, SendOptions, StreamConn,
    resolver, stream_connect,
};
use sendrook_model::{EffectiveSettings, ProxyMode};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio_rustls::LazyConfigAcceptor;
use tokio_util::sync::CancellationToken;
use url::{Host, Url};

use crate::common::{client_auth, http_proxy, read_request, split_head};
use crate::send_transport::ws_connect::{Pki, ca_file, pki, server_config};

// ---------------------------------------------------------------- helpers

async fn try_open(
    url: &str,
    settings: &EffectiveSettings,
    opts: &SendOptions,
) -> Result<StreamConn, HttpError> {
    let url = Url::parse(url).unwrap();
    stream_connect(&url, settings, opts, CancellationToken::new()).await
}

async fn opened(url: &str, settings: &EffectiveSettings, opts: &SendOptions) -> StreamConn {
    try_open(url, settings, opts)
        .await
        .unwrap_or_else(|e| panic!("unexpected error {}: {e}", e.code()))
}

async fn failed(url: &str, settings: &EffectiveSettings, opts: &SendOptions) -> HttpError {
    match try_open(url, settings, opts).await {
        Err(e) => e,
        Ok(conn) => panic!("expected an error, got a connection to {}", conn.origin),
    }
}

/// Writes `ping` and expects the echo servers below to send it back.
async fn roundtrip(conn: &mut StreamConn) {
    conn.io.write_all(b"ping").await.unwrap();
    conn.io.flush().await.unwrap();
    let mut buf = [0u8; 4];
    conn.io.read_exact(&mut buf).await.unwrap();
    assert_eq!(&buf, b"ping");
}

fn with_proxy(proxy: SocketAddr) -> EffectiveSettings {
    EffectiveSettings {
        proxy: Some(format!("http://{proxy}")),
        ..EffectiveSettings::default()
    }
}

fn with_ca(ca: &std::path::Path) -> SendOptions {
    SendOptions {
        extra_roots: vec![ca.to_path_buf()],
        ..SendOptions::default()
    }
}

/// TCP echo server; counts accepted connections.
async fn echo_server(bind: &str) -> (SocketAddr, Arc<AtomicUsize>) {
    let listener = TcpListener::bind(bind).await.expect("bind");
    let addr = listener.local_addr().expect("local addr");
    let accepted = Arc::new(AtomicUsize::new(0));
    let count = accepted.clone();
    tokio::spawn(async move {
        loop {
            let Ok((tcp, _)) = listener.accept().await else {
                return;
            };
            count.fetch_add(1, Ordering::SeqCst);
            tokio::spawn(async move {
                let (mut read, mut write) = tcp.into_split();
                let _ = tokio::io::copy(&mut read, &mut write).await;
            });
        }
    });
    (addr, accepted)
}

/// What a TLS echo server saw: each ClientHello's ALPN offer and, per finished
/// handshake, whether the client presented a certificate.
#[derive(Clone, Default)]
struct TlsSeen {
    offers: Arc<Mutex<Vec<Vec<Vec<u8>>>>>,
    client_cert: Arc<Mutex<Vec<bool>>>,
}

async fn tls_echo_server(config: Arc<ServerConfig>) -> (SocketAddr, TlsSeen) {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("local addr");
    let seen = TlsSeen::default();
    let log = seen.clone();
    tokio::spawn(async move {
        loop {
            let Ok((tcp, _)) = listener.accept().await else {
                return;
            };
            let (config, log) = (config.clone(), log.clone());
            tokio::spawn(async move {
                let acceptor = LazyConfigAcceptor::new(rustls::server::Acceptor::default(), tcp);
                let Ok(start) = acceptor.await else {
                    return;
                };
                let offered = (start.client_hello().alpn())
                    .map(|protocols| protocols.map(<[u8]>::to_vec).collect())
                    .unwrap_or_default();
                log.offers.lock().unwrap().push(offered);
                let Ok(tls) = start.into_stream(config).await else {
                    return;
                };
                let has_cert = tls.get_ref().1.peer_certificates().is_some();
                log.client_cert.lock().unwrap().push(has_cert);
                let (mut read, mut write) = tokio::io::split(tls);
                let _ = tokio::io::copy(&mut read, &mut write).await;
            });
        }
    });
    (addr, seen)
}

/// Server cert of `pki`, client certificates mandatory and signed by `client_ca`.
fn client_auth_config(pki: &Pki, client_ca: CertificateDer<'static>) -> Arc<ServerConfig> {
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let mut roots = rustls::RootCertStore::empty();
    roots.add(client_ca).unwrap();
    let verifier =
        rustls::server::WebPkiClientVerifier::builder_with_provider(roots.into(), provider.clone())
            .build()
            .unwrap();
    let config = ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_client_cert_verifier(verifier)
        .with_single_cert(vec![pki.leaf.clone()], pki.leaf_key.clone_key())
        .unwrap();
    Arc::new(config)
}

/// Accepts connections and never answers.
async fn silent_server() -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("local addr");
    tokio::spawn(async move {
        let mut held = Vec::new();
        while let Ok((tcp, _)) = listener.accept().await {
            held.push(tcp);
        }
    });
    addr
}

async fn closed_port() -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    listener.local_addr().expect("local addr")
}

/// HTTP proxy answering every `CONNECT` (whatever its target) with a tunnel to `upstream`;
/// records each request line. Lets default ports and unresolvable hosts reach a local server.
async fn forwarding_proxy(upstream: SocketAddr) -> (SocketAddr, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("local addr");
    let lines: Arc<Mutex<Vec<String>>> = Arc::default();
    let log = lines.clone();
    tokio::spawn(async move {
        loop {
            let Ok((mut client, _)) = listener.accept().await else {
                return;
            };
            let log = log.clone();
            tokio::spawn(async move {
                let raw = read_request(&mut client).await;
                let (request_line, _) = split_head(&raw);
                log.lock().unwrap().push(request_line);
                let mut upstream = TcpStream::connect(upstream).await.expect("upstream");
                client
                    .write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n")
                    .await
                    .unwrap();
                let _ = tokio::io::copy_bidirectional(&mut client, &mut upstream).await;
            });
        }
    });
    (addr, lines)
}

fn manual(proxy_url: &str, no_proxy: &str) -> ProxyConfig {
    ProxyConfig {
        mode: ProxyMode::Manual,
        proxy_url: Some(proxy_url.to_owned()),
        no_proxy: no_proxy.to_owned(),
        ..ProxyConfig::default()
    }
}

fn pac(pac_url: &str) -> ProxyConfig {
    ProxyConfig {
        mode: ProxyMode::Pac,
        pac_url: Some(pac_url.to_owned()),
        ..ProxyConfig::default()
    }
}

fn pac_file(body: &str) -> (tempfile::TempDir, Url) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("proxy.pac");
    std::fs::write(&path, body).unwrap();
    let url = Url::from_file_path(&path).unwrap();
    (dir, url)
}

/// A resolver that records every URL it is asked about, then delegates.
#[derive(Debug)]
struct Recording {
    inner: Arc<dyn ProxyResolver>,
    urls: Mutex<Vec<String>>,
}

impl Recording {
    fn new(cfg: ProxyConfig) -> Arc<Self> {
        Arc::new(Recording {
            inner: resolver(cfg),
            urls: Mutex::default(),
        })
    }
    fn urls(&self) -> Vec<String> {
        std::mem::take(&mut *self.urls.lock().unwrap())
    }
}

impl ProxyResolver for Recording {
    fn route<'a>(
        &'a self,
        url: &'a Url,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<ProxyRoute>, HttpError>> + Send + 'a>> {
        self.urls.lock().unwrap().push(url.to_string());
        self.inner.route(url)
    }
}

// ---------------------------------------------------------------- AC-05.a / b / c

#[tokio::test(flavor = "multi_thread")]
async fn ac05_a_mqtt_opens_tcp_to_the_port_and_origin_keeps_scheme_and_port() {
    let (addr, accepted) = echo_server("127.0.0.1:0").await;
    let url = format!("mqtt://127.0.0.1:{}", addr.port());
    let mut conn = opened(&url, &EffectiveSettings::default(), &SendOptions::default()).await;
    roundtrip(&mut conn).await;
    assert_eq!(accepted.load(Ordering::SeqCst), 1);
    assert_eq!(conn.origin, Url::parse(&url).unwrap());
    assert!(conn.tls_info.is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05_a_default_ports_are_1883_and_8883() {
    let (echo, _) = echo_server("127.0.0.1:0").await;
    let (proxy, lines) = forwarding_proxy(echo).await;
    let mut conn = opened(
        "mqtt://localhost",
        &with_proxy(proxy),
        &SendOptions::default(),
    )
    .await;
    roundtrip(&mut conn).await;
    assert_eq!(conn.origin, Url::parse("mqtt://localhost:1883").unwrap());
    assert_eq!(
        lines.lock().unwrap().clone(),
        ["CONNECT localhost:1883 HTTP/1.1"]
    );

    let pki = pki();
    let (_dir, ca) = ca_file(&pki.ca_pem);
    let (tls, _) = tls_echo_server(server_config(&pki, &[])).await;
    let (proxy, lines) = forwarding_proxy(tls).await;
    let mut conn = opened("mqtts://localhost", &with_proxy(proxy), &with_ca(&ca)).await;
    roundtrip(&mut conn).await;
    assert_eq!(conn.origin, Url::parse("mqtts://localhost:8883").unwrap());
    assert_eq!(
        lines.lock().unwrap().clone(),
        ["CONNECT localhost:8883 HTTP/1.1"]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05_b_idn_host_becomes_punycode_in_origin() {
    let (echo, _) = echo_server("127.0.0.1:0").await;
    let (proxy, _) = forwarding_proxy(echo).await;
    let conn = opened(
        "mqtt://bücher.example",
        &with_proxy(proxy),
        &SendOptions::default(),
    )
    .await;
    assert_eq!(conn.origin.host_str(), Some("xn--bcher-kva.example"));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05_b_ipv6_literal_connects_over_ipv6() {
    let (addr, accepted) = echo_server("[::1]:0").await;
    let url = format!("mqtt://[::1]:{}", addr.port());
    let mut conn = opened(&url, &EffectiveSettings::default(), &SendOptions::default()).await;
    roundtrip(&mut conn).await;
    assert_eq!(accepted.load(Ordering::SeqCst), 1);
    assert_eq!(
        conn.origin.host(),
        Some(Host::Ipv6(std::net::Ipv6Addr::LOCALHOST))
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05_c_userinfo_is_dropped_from_origin_and_errors() {
    let (addr, _) = echo_server("127.0.0.1:0").await;
    let conn = opened(
        &format!("mqtt://u:pw@127.0.0.1:{}", addr.port()),
        &EffectiveSettings::default(),
        &SendOptions::default(),
    )
    .await;
    assert_eq!(
        conn.origin,
        Url::parse(&format!("mqtt://127.0.0.1:{}", addr.port())).unwrap()
    );
    assert!(!conn.origin.as_str().contains("u:pw"), "{}", conn.origin);

    let closed = closed_port().await;
    let err = failed(
        &format!("mqtt://u:pw@127.0.0.1:{}", closed.port()),
        &EffectiveSettings::default(),
        &SendOptions::default(),
    )
    .await;
    assert!(!err.to_string().contains("pw"), "{err}");
}

// ---------------------------------------------------------------- AC-05.d / e / j

#[tokio::test(flavor = "multi_thread")]
async fn ac05_d_http_proxy_tunnels_mqtt_and_mqtts_with_connect() {
    let (proxy, log) = http_proxy().await;
    let (echo, _) = echo_server("127.0.0.1:0").await;
    let mut conn = opened(
        &format!("mqtt://127.0.0.1:{}", echo.port()),
        &with_proxy(proxy),
        &SendOptions::default(),
    )
    .await;
    roundtrip(&mut conn).await;
    assert_eq!(
        log.first_lines(),
        [format!("CONNECT 127.0.0.1:{} HTTP/1.1", echo.port())]
    );

    let (proxy, log) = http_proxy().await;
    let pki = pki();
    let (_dir, ca) = ca_file(&pki.ca_pem);
    let (tls, _) = tls_echo_server(server_config(&pki, &[])).await;
    let mut conn = opened(
        &format!("mqtts://127.0.0.1:{}", tls.port()),
        &with_proxy(proxy),
        &with_ca(&ca),
    )
    .await;
    roundtrip(&mut conn).await;
    assert!(conn.tls_info.is_some());
    assert_eq!(
        log.first_lines(),
        [format!("CONNECT 127.0.0.1:{} HTTP/1.1", tls.port())]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05_e_no_proxy_match_connects_directly() {
    let (proxy, log) = http_proxy().await;
    let (echo, accepted) = echo_server("127.0.0.1:0").await;
    let opts = SendOptions {
        proxy: Some(resolver(manual(&format!("http://{proxy}"), "localhost"))),
        ..SendOptions::default()
    };
    let mut conn = opened(
        &format!("mqtt://localhost:{}", echo.port()),
        &EffectiveSettings::default(),
        &opts,
    )
    .await;
    roundtrip(&mut conn).await;
    assert_eq!(accepted.load(Ordering::SeqCst), 1);
    assert_eq!(log.connections(), 0);
    assert!(log.first_lines().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05_j_manual_proxy_resolver_tunnels_and_sees_http_urls() {
    let (proxy, log) = http_proxy().await;
    let recording = Recording::new(manual(&format!("http://{proxy}"), ""));
    let opts = SendOptions {
        proxy: Some(recording.clone()),
        ..SendOptions::default()
    };
    let (echo, _) = echo_server("127.0.0.1:0").await;
    let mut conn = opened(
        &format!("mqtt://127.0.0.1:{}", echo.port()),
        &EffectiveSettings::default(),
        &opts,
    )
    .await;
    roundtrip(&mut conn).await;
    assert_eq!(
        recording.urls(),
        [format!("http://127.0.0.1:{}/", echo.port())]
    );

    let pki = pki();
    let (_dir, ca) = ca_file(&pki.ca_pem);
    let (tls, _) = tls_echo_server(server_config(&pki, &[])).await;
    let opts = SendOptions {
        extra_roots: vec![ca],
        ..opts
    };
    let mut conn = opened(
        &format!("mqtts://127.0.0.1:{}", tls.port()),
        &EffectiveSettings::default(),
        &opts,
    )
    .await;
    roundtrip(&mut conn).await;
    assert_eq!(
        recording.urls(),
        [format!("https://127.0.0.1:{}/", tls.port())]
    );
    assert_eq!(
        log.first_lines(),
        [
            format!("CONNECT 127.0.0.1:{} HTTP/1.1", echo.port()),
            format!("CONNECT 127.0.0.1:{} HTTP/1.1", tls.port()),
        ]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05_j_pac_proxy_tunnels_and_pac_sees_http_urls_never_mqtt() {
    let (proxy, log) = http_proxy().await;
    let (_pac_dir, pac_url) = pac_file(&format!(
        "function FindProxyForURL(u, h) {{ return \"PROXY 127.0.0.1:{}\"; }}",
        proxy.port()
    ));
    let recording = Recording::new(pac(pac_url.as_str()));
    let opts = SendOptions {
        proxy: Some(recording.clone()),
        ..SendOptions::default()
    };
    let (echo, _) = echo_server("127.0.0.1:0").await;
    let mut conn = opened(
        &format!("mqtt://127.0.0.1:{}", echo.port()),
        &EffectiveSettings::default(),
        &opts,
    )
    .await;
    roundtrip(&mut conn).await;

    let pki = pki();
    let (_dir, ca) = ca_file(&pki.ca_pem);
    let (tls, _) = tls_echo_server(server_config(&pki, &[])).await;
    let opts = SendOptions {
        extra_roots: vec![ca],
        ..opts
    };
    let mut conn = opened(
        &format!("mqtts://127.0.0.1:{}", tls.port()),
        &EffectiveSettings::default(),
        &opts,
    )
    .await;
    roundtrip(&mut conn).await;

    let urls = recording.urls();
    assert_eq!(
        urls,
        [
            format!("http://127.0.0.1:{}/", echo.port()),
            format!("https://127.0.0.1:{}/", tls.port()),
        ]
    );
    assert!(urls.iter().all(|u| !u.starts_with("mqtt")), "{urls:?}");
    assert_eq!(
        log.first_lines(),
        [
            format!("CONNECT 127.0.0.1:{} HTTP/1.1", echo.port()),
            format!("CONNECT 127.0.0.1:{} HTTP/1.1", tls.port()),
        ]
    );
}

// ---------------------------------------------------------------- AC-05.f / g

#[tokio::test(flavor = "multi_thread")]
async fn ac05_f_mqtts_with_extra_ca_completes_tls_without_alpn() {
    let pki = pki();
    let (_dir, ca) = ca_file(&pki.ca_pem);
    let (tls, seen) = tls_echo_server(server_config(&pki, &[])).await;
    let mut conn = opened(
        &format!("mqtts://localhost:{}", tls.port()),
        &EffectiveSettings::default(),
        &with_ca(&ca),
    )
    .await;
    roundtrip(&mut conn).await;
    assert!(conn.tls_info.is_some());
    assert_eq!(
        seen.offers.lock().unwrap().clone(),
        vec![Vec::<Vec<u8>>::new()]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05_f_missing_ca_with_verify_on_is_a_tls_error() {
    let pki = pki();
    let (tls, _) = tls_echo_server(server_config(&pki, &[])).await;
    let err = failed(
        &format!("mqtts://localhost:{}", tls.port()),
        &EffectiveSettings::default(),
        &SendOptions::default(),
    )
    .await;
    assert_eq!(err.code(), "http.tls");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05_f_verify_off_connects_without_ca() {
    let pki = pki();
    let (tls, _) = tls_echo_server(server_config(&pki, &[])).await;
    let settings = EffectiveSettings {
        verify_tls: false,
        ..EffectiveSettings::default()
    };
    let mut conn = opened(
        &format!("mqtts://localhost:{}", tls.port()),
        &settings,
        &SendOptions::default(),
    )
    .await;
    roundtrip(&mut conn).await;
    assert!(conn.tls_info.is_some());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05_g_client_cert_for_host_is_presented_to_the_server() {
    let pki = pki();
    let auth = client_auth();
    let (_dir, ca) = ca_file(&pki.ca_pem);
    let dir = tempfile::tempdir().unwrap();
    let cert_path = dir.path().join("client.pem");
    let key_path = dir.path().join("client.key");
    std::fs::write(&cert_path, &auth.cert_pem).unwrap();
    std::fs::write(&key_path, &auth.key_pem).unwrap();
    let (tls, seen) = tls_echo_server(client_auth_config(&pki, auth.ca.clone())).await;
    let opts = SendOptions {
        extra_roots: vec![ca],
        client_certs: vec![ResolvedClientCert {
            host: "localhost".to_owned(),
            cert_path,
            key_path: Some(key_path),
            passphrase: None,
        }],
        ..SendOptions::default()
    };
    let mut conn = opened(
        &format!("mqtts://localhost:{}", tls.port()),
        &EffectiveSettings::default(),
        &opts,
    )
    .await;
    roundtrip(&mut conn).await;
    assert_eq!(seen.client_cert.lock().unwrap().clone(), [true]);
}

// ---------------------------------------------------------------- AC-05.h / i

#[tokio::test(flavor = "multi_thread")]
async fn ac05_h_timeout_against_a_silent_tls_server() {
    let addr = silent_server().await;
    let settings = EffectiveSettings {
        timeout_ms: 300,
        ..EffectiveSettings::default()
    };
    let err = failed(
        &format!("mqtts://127.0.0.1:{}", addr.port()),
        &settings,
        &SendOptions::default(),
    )
    .await;
    assert_eq!(err.code(), "http.timeout");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05_h_cancel_returns_cancelled_within_a_second() {
    let addr = silent_server().await;
    let url = Url::parse(&format!("mqtts://127.0.0.1:{}", addr.port())).unwrap();
    let cancel = CancellationToken::new();
    let trigger = cancel.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(100)).await;
        trigger.cancel();
    });
    let started = Instant::now();
    let result = stream_connect(
        &url,
        &EffectiveSettings::default(),
        &SendOptions::default(),
        cancel,
    )
    .await;
    let elapsed = started.elapsed();
    match result {
        Err(e) => assert_eq!(e.code(), "http.cancelled"),
        Ok(conn) => panic!("expected cancel, got a connection to {}", conn.origin),
    }
    assert!(elapsed < Duration::from_secs(1), "took {elapsed:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05_i_other_schemes_are_invalid_urls() {
    let err = failed(
        "ftp://h",
        &EffectiveSettings::default(),
        &SendOptions::default(),
    )
    .await;
    assert_eq!(err.code(), "http.invalid_url");
}
