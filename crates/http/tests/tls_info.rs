//! TLS details captured after the handshake (also with verification off) and extra
//! trusted roots. Local servers only.

use crate::common;
#[path = "tls_info/h2_connect.rs"]
mod h2_connect;

use std::convert::Infallible;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use bytes::Bytes;
use http_body_util::Full;
use hyper_util::rt::{TokioExecutor, TokioIo};
use rustls::ServerConfig;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use sendrook_http::{HttpError, Outcome, SendOptions, send};
use sendrook_model::Response;
use tokio::net::TcpListener;
use tokio_rustls::TlsAcceptor;
use tokio_util::sync::CancellationToken;

use common::{OK_EMPTY, capture_server, resolved, tls_server};

fn now_secs() -> i64 {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();
    i64::try_from(secs).unwrap()
}

/// A CA (PEM) and a `CN=localhost` server certificate it signed, valid around today.
struct Pki {
    ca_pem: String,
    leaf: CertificateDer<'static>,
    leaf_key: PrivateKeyDer<'static>,
    /// The leaf's `notAfter`, unix seconds.
    leaf_not_after: i64,
}

fn pki() -> Pki {
    let year = 1970 + i32::try_from(now_secs() / 31_556_952).unwrap();
    let validity = |params: &mut rcgen::CertificateParams| {
        params.not_before = rcgen::date_time_ymd(year - 1, 1, 1);
        params.not_after = rcgen::date_time_ymd(year + 1, 1, 1);
    };

    let mut ca_params = rcgen::CertificateParams::new(Vec::<String>::new()).unwrap();
    ca_params
        .distinguished_name
        .push(rcgen::DnType::CommonName, "Sendrook Test CA");
    ca_params.is_ca = rcgen::IsCa::Ca(rcgen::BasicConstraints::Unconstrained);
    ca_params.key_usages = vec![
        rcgen::KeyUsagePurpose::KeyCertSign,
        rcgen::KeyUsagePurpose::DigitalSignature,
        rcgen::KeyUsagePurpose::CrlSign,
    ];
    validity(&mut ca_params);
    let ca = rcgen::CertifiedIssuer::self_signed(ca_params, rcgen::KeyPair::generate().unwrap())
        .unwrap();

    let mut params =
        rcgen::CertificateParams::new(vec!["localhost".to_owned(), "127.0.0.1".to_owned()])
            .unwrap();
    params.distinguished_name = rcgen::DistinguishedName::new();
    params
        .distinguished_name
        .push(rcgen::DnType::CommonName, "localhost");
    params.extended_key_usages = vec![rcgen::ExtendedKeyUsagePurpose::ServerAuth];
    params.key_usages = vec![rcgen::KeyUsagePurpose::DigitalSignature];
    validity(&mut params);
    let key = rcgen::KeyPair::generate().unwrap();
    let leaf = params.signed_by(&key, &ca).unwrap();
    Pki {
        ca_pem: ca.pem(),
        leaf: leaf.der().clone(),
        leaf_key: PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(key.serialize_der())),
        leaf_not_after: params.not_after.unix_timestamp(),
    }
}

fn acceptor(pki: &Pki, alpn: &[&[u8]]) -> TlsAcceptor {
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let mut config = ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(vec![pki.leaf.clone()], pki.leaf_key.clone_key())
        .unwrap();
    config.alpn_protocols = alpn.iter().map(|p| p.to_vec()).collect();
    TlsAcceptor::from(Arc::new(config))
}

/// HTTPS server speaking HTTP/2 only, answering every request `200`.
async fn h2_server(acceptor: TlsAcceptor) -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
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
                    Ok::<_, Infallible>(hyper::Response::new(Full::new(Bytes::from_static(b"ok"))))
                });
                let _ = hyper::server::conn::http2::Builder::new(TokioExecutor::new())
                    .serve_connection(TokioIo::new(tls), service)
                    .await;
            });
        }
    });
    addr
}

async fn get(url: &str, verify_tls: bool, opts: &SendOptions) -> Result<Response, HttpError> {
    let mut req = resolved("GET", url);
    req.settings.verify_tls = verify_tls;
    match send(&req, opts, CancellationToken::new()).await? {
        Outcome::Completed { response, .. } => Ok(response),
        Outcome::Cancelled => panic!("unexpected Cancelled"),
    }
}

async fn completed(url: &str, verify_tls: bool, opts: &SendOptions) -> Response {
    match get(url, verify_tls, opts).await {
        Ok(response) => response,
        Err(e) => panic!("unexpected error {}: {e}", e.code()),
    }
}

fn ca_file(pem: &str) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ca.pem");
    std::fs::write(&path, pem).unwrap();
    (dir, path)
}

// ---------------------------------------------------------------- captured TLS info

#[tokio::test(flavor = "multi_thread")]
async fn ac22a_tls13_h2_reports_version_cipher_and_alpn() {
    let pki = pki();
    let addr = h2_server(acceptor(&pki, &[b"h2"])).await;
    let response = completed(&format!("https://{addr}/"), false, &SendOptions::default()).await;
    let tls = response.tls.expect("tls info");
    assert_eq!(tls.version, "TLSv1.3");
    assert!(tls.cipher.starts_with("TLS13_"), "cipher {:?}", tls.cipher);
    assert_eq!(tls.alpn.as_deref(), Some("h2"));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac22b_ac11c_peer_cert_subject_issuer_and_expiry() {
    let pki = pki();
    let addr = tls_server(acceptor(&pki, &[b"http/1.1"]), OK_EMPTY).await;
    let response = completed(&format!("https://{addr}/"), false, &SendOptions::default()).await;
    let tls = response.tls.expect("tls info");
    assert_eq!(tls.version, "TLSv1.3");
    assert!(!tls.cipher.is_empty());
    let leaf = tls.peer_certs.first().expect("peer certificate");
    assert!(
        leaf.subject.contains("CN=localhost"),
        "subject {:?}",
        leaf.subject
    );
    assert!(
        leaf.issuer.contains("Sendrook Test CA"),
        "issuer {:?}",
        leaf.issuer
    );
    assert!(leaf.not_after > now_secs(), "not_after {}", leaf.not_after);
    assert_eq!(leaf.not_after, pki.leaf_not_after);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac22c_tls_info_only_over_tls_even_with_verification_off() {
    let (addr, _rx) = capture_server(OK_EMPTY).await;
    let response = completed(&format!("http://{addr}/"), true, &SendOptions::default()).await;
    assert_eq!(response.tls, None);

    let pki = pki();
    let addr = tls_server(acceptor(&pki, &[b"http/1.1"]), OK_EMPTY).await;
    let response = completed(&format!("https://{addr}/"), false, &SendOptions::default()).await;
    assert!(response.tls.is_some());
}

// ---------------------------------------------------------------- extra roots

#[tokio::test(flavor = "multi_thread")]
async fn ac20d_extra_root_ca_file_verifies_server_cert() {
    let pki = pki();
    let (_dir, path) = ca_file(&pki.ca_pem);
    let addr = tls_server(acceptor(&pki, &[b"http/1.1"]), OK_EMPTY).await;
    let opts = SendOptions {
        extra_roots: vec![path],
        ..SendOptions::default()
    };
    let response = completed(&format!("https://{addr}/"), true, &opts).await;
    assert_eq!(response.status, 200);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac20i_extra_root_that_is_not_pem_is_a_tls_error() {
    let pki = pki();
    let (_ca_dir, ca) = ca_file(&pki.ca_pem);
    let (_junk_dir, junk) = ca_file("this is not a certificate\n");
    let addr = tls_server(acceptor(&pki, &[b"http/1.1"]), OK_EMPTY).await;
    let url = format!("https://{addr}/");
    let trusted = SendOptions {
        extra_roots: vec![ca.clone()],
        ..SendOptions::default()
    };
    completed(&url, true, &trusted).await;
    let opts = SendOptions {
        extra_roots: vec![ca, junk],
        ..SendOptions::default()
    };
    let err = get(&url, true, &opts)
        .await
        .expect_err("non-PEM CA file must fail");
    assert_eq!(err.code(), "http.tls");
}

#[tokio::test(flavor = "multi_thread")]
async fn extra_root_that_cannot_be_read_is_a_read_file_error() {
    let pki = pki();
    let dir = tempfile::tempdir().unwrap();
    let addr = tls_server(acceptor(&pki, &[b"http/1.1"]), OK_EMPTY).await;
    let opts = SendOptions {
        extra_roots: vec![dir.path().join("missing.pem")],
        ..SendOptions::default()
    };
    let err = get(&format!("https://{addr}/"), true, &opts)
        .await
        .expect_err("missing CA file must fail");
    assert_eq!(err.code(), "http.read_file");
}
