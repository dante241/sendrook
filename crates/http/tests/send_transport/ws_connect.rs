//! `connect_upgrade` transport: `wss` TLS with ALPN `http/1.1` only, HTTP proxy `CONNECT`
//! tunnel (also for `ws://`), cookie jar mapping `ws`→`http` and `wss`→`https`.
//! Module of the `send_transport` binary; local servers only.

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use rustls::ServerConfig;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use sendrook_http::{CookieJar, Outcome, SendOptions, send};
use tokio::net::TcpListener;
use tokio_rustls::{LazyConfigAcceptor, TlsAcceptor};
use tokio_util::sync::CancellationToken;
use url::Url;

use crate::common::{OK_EMPTY, Recorded, http_proxy, resolved, split_head, tls_server};
use crate::send_transport::ws_upgrade::{serve_ws, upgrade, upgraded, values, ws_get, ws_server};

/// A test CA (PEM, trusted through `extra_roots`) and a `localhost`/`127.0.0.1` leaf it signed.
pub(crate) struct Pki {
    pub(crate) ca_pem: String,
    pub(crate) leaf: CertificateDer<'static>,
    pub(crate) leaf_key: PrivateKeyDer<'static>,
}

pub(crate) fn pki() -> Pki {
    let mut ca_params = rcgen::CertificateParams::new(Vec::<String>::new()).unwrap();
    ca_params
        .distinguished_name
        .push(rcgen::DnType::CommonName, "Sendrook WS Test CA");
    ca_params.is_ca = rcgen::IsCa::Ca(rcgen::BasicConstraints::Unconstrained);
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
    params.extended_key_usages = vec![rcgen::ExtendedKeyUsagePurpose::ServerAuth];
    let key = rcgen::KeyPair::generate().unwrap();
    let leaf = params.signed_by(&key, &ca).unwrap();
    Pki {
        ca_pem: ca.pem(),
        leaf: leaf.der().clone(),
        leaf_key: PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(key.serialize_der())),
    }
}

pub(crate) fn server_config(pki: &Pki, alpn: &[&[u8]]) -> Arc<ServerConfig> {
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let mut config = ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(vec![pki.leaf.clone()], pki.leaf_key.clone_key())
        .unwrap();
    config.alpn_protocols = alpn.iter().map(|p| p.to_vec()).collect();
    Arc::new(config)
}

pub(crate) fn ca_file(pem: &str) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ca.pem");
    std::fs::write(&path, pem).unwrap();
    (dir, path)
}

/// ALPN protocol lists clients offered, one entry per TLS connection.
type Offers = Arc<Mutex<Vec<Vec<Vec<u8>>>>>;

/// `wss` server: records each ClientHello's ALPN offer, answers TLS with ALPN `http/1.1`,
/// then runs the WebSocket handshake (see `serve_ws`) inside the TLS stream.
async fn wss_server(pki: &Pki) -> (SocketAddr, Recorded, Offers) {
    let config = server_config(pki, &[b"http/1.1"]);
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("local addr");
    let recorded: Recorded = Arc::default();
    let offers: Offers = Arc::default();
    let (log, seen) = (recorded.clone(), offers.clone());
    tokio::spawn(async move {
        loop {
            let Ok((tcp, _)) = listener.accept().await else {
                return;
            };
            let (config, log, seen) = (config.clone(), log.clone(), seen.clone());
            tokio::spawn(async move {
                let acceptor = LazyConfigAcceptor::new(rustls::server::Acceptor::default(), tcp);
                let Ok(start) = acceptor.await else {
                    return;
                };
                let offered = (start.client_hello().alpn())
                    .map(|protocols| protocols.map(<[u8]>::to_vec).collect())
                    .unwrap_or_default();
                seen.lock().unwrap().push(offered);
                let Ok(tls) = start.into_stream(config).await else {
                    return;
                };
                serve_ws(tls, log).await;
            });
        }
    });
    (addr, recorded, offers)
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_e_wss_offers_only_http11_even_after_https_send_with_same_settings() {
    let pki = pki();
    let (_dir, ca) = ca_file(&pki.ca_pem);
    let opts = SendOptions {
        extra_roots: vec![ca],
        ..SendOptions::default()
    };
    let https = tls_server(
        TlsAcceptor::from(server_config(&pki, &[b"http/1.1"])),
        OK_EMPTY,
    )
    .await;
    let req = resolved("GET", &format!("https://localhost:{}/", https.port()));
    match send(&req, &opts, CancellationToken::new()).await {
        Ok(Outcome::Completed { response, .. }) => assert_eq!(response.status, 200),
        Ok(Outcome::Cancelled) => panic!("unexpected Cancelled"),
        Err(e) => panic!("unexpected error {}: {e}", e.code()),
    }

    let (addr, _, offers) = wss_server(&pki).await;
    let req = ws_get(&format!("wss://localhost:{}/ws/chat", addr.port()));
    let up = upgraded(upgrade(&req, &opts).await);
    assert_eq!(up.head.status, 101);
    assert_eq!(
        offers.lock().unwrap().clone(),
        vec![vec![b"http/1.1".to_vec()]]
    );
    let tls = up.tls_info.expect("tls info");
    assert_eq!(tls.alpn.as_deref(), Some("http/1.1"));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_f_http_proxy_tunnels_ws_with_connect() {
    let (proxy, log) = http_proxy().await;
    let (addr, requests) = ws_server().await;
    let mut req = ws_get(&format!("ws://{addr}/ws/chat"));
    req.settings.proxy = Some(format!("http://{proxy}"));
    let up = upgraded(upgrade(&req, &SendOptions::default()).await);
    assert_eq!(up.head.status, 101);
    assert_eq!(
        log.first_lines(),
        vec![format!("CONNECT 127.0.0.1:{} HTTP/1.1", addr.port())]
    );
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 1, "handshakes");
    let (request_line, _) = split_head(&requests[0]);
    assert_eq!(request_line, "GET /ws/chat HTTP/1.1");
}

fn jar_with_cookies() -> Arc<CookieJar> {
    let jar = Arc::new(CookieJar::new());
    jar.store(
        &Url::parse("http://localhost/").unwrap(),
        &["sid=1".to_owned()],
    );
    jar.store(
        &Url::parse("https://localhost/").unwrap(),
        &["sec=2; Secure".to_owned()],
    );
    jar
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_g_jar_cookies_follow_ws_http_and_wss_https_mapping() {
    let pki = pki();
    let (_dir, ca) = ca_file(&pki.ca_pem);
    let opts = SendOptions {
        extra_roots: vec![ca],
        cookies: Some(jar_with_cookies()),
        ..SendOptions::default()
    };

    let (addr, requests) = ws_server().await;
    let req = ws_get(&format!("ws://localhost:{}/ws/chat", addr.port()));
    upgraded(upgrade(&req, &opts).await);
    let raw = requests.lock().unwrap()[0].clone();
    assert_eq!(values(&raw, "Cookie"), ["sid=1"]);

    let (addr, requests, _) = wss_server(&pki).await;
    let req = ws_get(&format!("wss://localhost:{}/ws/chat", addr.port()));
    upgraded(upgrade(&req, &opts).await);
    let raw = requests.lock().unwrap()[0].clone();
    let cookie = values(&raw, "Cookie");
    assert_eq!(cookie.len(), 1, "cookie lines {cookie:?}");
    let mut pairs: Vec<&str> = cookie[0].split("; ").collect();
    pairs.sort_unstable();
    assert_eq!(pairs, ["sec=2", "sid=1"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_g_set_cookie_of_the_101_head_goes_into_the_jar() {
    let jar = Arc::new(CookieJar::new());
    let opts = SendOptions {
        cookies: Some(jar.clone()),
        ..SendOptions::default()
    };
    let (addr, _) = ws_server().await;
    let req = ws_get(&format!("ws://localhost:{}/ws/cookie", addr.port()));
    let up = upgraded(upgrade(&req, &opts).await);
    assert_eq!(up.head.status, 101);
    let stored = jar.header_value(&Url::parse("http://localhost/").unwrap());
    assert_eq!(stored.as_deref(), Some("seen=101"));
}
