//! Client certificates per hop (host rules, tree cert, PKCS#12), several extra CA PEM
//! files and secret masking in `Debug`. Local servers only; every certificate and
//! PKCS#12 archive is generated at test runtime.

use crate::common;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use rustls::{RootCertStore, ServerConfig};
use sendrook_http::{HttpError, Outcome, ResolvedClientCert, SendOptions, host_matches, send};
use sendrook_model::{ClientCert, ResolvedRequest, Response};
use tokio::io::AsyncWriteExt;
use tokio::net::TcpListener;
use tokio_rustls::TlsAcceptor;
use tokio_util::sync::CancellationToken;

use common::{OK_EMPTY, read_request, redirect, resolved};

fn provider() -> Arc<rustls::crypto::CryptoProvider> {
    Arc::new(rustls::crypto::ring::default_provider())
}

// ---------------------------------------------------------------- PKI

fn ca(name: &str) -> rcgen::CertifiedIssuer<'static, rcgen::KeyPair> {
    let mut params = rcgen::CertificateParams::new(Vec::<String>::new()).unwrap();
    params
        .distinguished_name
        .push(rcgen::DnType::CommonName, name);
    params.is_ca = rcgen::IsCa::Ca(rcgen::BasicConstraints::Unconstrained);
    params.key_usages = vec![
        rcgen::KeyUsagePurpose::KeyCertSign,
        rcgen::KeyUsagePurpose::DigitalSignature,
        rcgen::KeyUsagePurpose::CrlSign,
    ];
    rcgen::CertifiedIssuer::self_signed(params, rcgen::KeyPair::generate().unwrap()).unwrap()
}

/// A certificate + PKCS#8 key issued by some CA.
struct Identity {
    der: CertificateDer<'static>,
    cert_pem: String,
    key_der: Vec<u8>,
    key_pem: String,
}

impl Identity {
    fn key(&self) -> PrivateKeyDer<'static> {
        PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(self.key_der.clone()))
    }
}

fn issue(
    issuer: &rcgen::CertifiedIssuer<'static, rcgen::KeyPair>,
    names: &[&str],
    usage: rcgen::ExtendedKeyUsagePurpose,
) -> Identity {
    let names: Vec<String> = names.iter().map(|n| (*n).to_owned()).collect();
    let mut params = rcgen::CertificateParams::new(names.clone()).unwrap();
    params
        .distinguished_name
        .push(rcgen::DnType::CommonName, names[0].clone());
    params.extended_key_usages = vec![usage];
    params.key_usages = vec![rcgen::KeyUsagePurpose::DigitalSignature];
    let key = rcgen::KeyPair::generate().unwrap();
    let cert = params.signed_by(&key, issuer).unwrap();
    Identity {
        der: cert.der().clone(),
        cert_pem: cert.pem(),
        key_der: key.serialize_der(),
        key_pem: key.serialize_pem(),
    }
}

fn server_identity(issuer: &rcgen::CertifiedIssuer<'static, rcgen::KeyPair>) -> Identity {
    issue(
        issuer,
        &["localhost", "127.0.0.1"],
        rcgen::ExtendedKeyUsagePurpose::ServerAuth,
    )
}

fn client_identity(
    issuer: &rcgen::CertifiedIssuer<'static, rcgen::KeyPair>,
    name: &str,
) -> Identity {
    issue(issuer, &[name], rcgen::ExtendedKeyUsagePurpose::ClientAuth)
}

/// Client CA plus two client identities it issued.
struct Clients {
    ca: CertificateDer<'static>,
    a: Identity,
    b: Identity,
}

fn clients() -> Clients {
    let issuer = ca("Sendrook Client CA");
    Clients {
        ca: issuer.der().clone(),
        a: client_identity(&issuer, "client-a"),
        b: client_identity(&issuer, "client-b"),
    }
}

fn write(dir: &Path, name: &str, contents: impl AsRef<[u8]>) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, contents).unwrap();
    path
}

/// PEM cert + key files for `id` in `dir`.
fn pem_files(dir: &Path, prefix: &str, id: &Identity) -> (PathBuf, PathBuf) {
    (
        write(dir, &format!("{prefix}.crt"), &id.cert_pem),
        write(dir, &format!("{prefix}.key"), &id.key_pem),
    )
}

/// A PKCS#12 archive holding `id`'s key and certificate, protected by `passphrase`.
fn pkcs12(id: &Identity, passphrase: &str) -> Vec<u8> {
    let key = p12_keystore::PrivateKey::from_der(&id.key_der).unwrap();
    let cert = p12_keystore::Certificate::from_der(&id.der).unwrap();
    let chain = p12_keystore::PrivateKeyChain::new(b"client-key".to_vec(), key, [cert]);
    let mut store = p12_keystore::KeyStore::new();
    store.add_entry(
        "client",
        p12_keystore::KeyStoreEntry::PrivateKeyChain(chain),
    );
    store.writer(passphrase).write().unwrap()
}

fn pem_rule(host: &str, cert: &Path, key: &Path) -> ResolvedClientCert {
    ResolvedClientCert {
        host: host.to_owned(),
        cert_path: cert.to_path_buf(),
        key_path: Some(key.to_path_buf()),
        passphrase: None,
    }
}

fn p12_rule(host: &str, archive: &Path, passphrase: &str) -> ResolvedClientCert {
    ResolvedClientCert {
        host: host.to_owned(),
        cert_path: archive.to_path_buf(),
        key_path: None,
        passphrase: Some(passphrase.to_owned()),
    }
}

// ---------------------------------------------------------------- servers

/// What a server saw per request: the path and which known client cert was presented
/// (`"none"` without one, `"unknown"` for anything else).
type Seen = Arc<Mutex<Vec<(String, String)>>>;

fn seen(log: &Seen) -> Vec<(String, String)> {
    log.lock().unwrap().clone()
}

fn pair(path: &str, who: &str) -> (String, String) {
    (path.to_owned(), who.to_owned())
}

/// HTTPS/1.1 server on 127.0.0.1 with a fresh `localhost`/`127.0.0.1` certificate that
/// asks for (but does not require) a client cert issued by `client_ca`, records which
/// one of `known` it got, and answers `respond(port, path)`.
async fn mtls_server<F>(
    client_ca: CertificateDer<'static>,
    known: Vec<(&'static str, CertificateDer<'static>)>,
    respond: F,
) -> (u16, Seen)
where
    F: Fn(u16, &str) -> Vec<u8> + Send + Sync + 'static,
{
    let server = server_identity(&ca("Sendrook Server CA"));
    let mut roots = RootCertStore::empty();
    roots.add(client_ca).unwrap();
    let verifier =
        rustls::server::WebPkiClientVerifier::builder_with_provider(roots.into(), provider())
            .allow_unauthenticated()
            .build()
            .unwrap();
    let mut config = ServerConfig::builder_with_provider(provider())
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_client_cert_verifier(verifier)
        .with_single_cert(vec![server.der.clone()], server.key())
        .unwrap();
    config.alpn_protocols = vec![b"http/1.1".to_vec()];
    let acceptor = TlsAcceptor::from(Arc::new(config));

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let log: Seen = Arc::default();
    let record = log.clone();
    let respond = Arc::new(respond);
    let known = Arc::new(known);
    tokio::spawn(async move {
        loop {
            let Ok((tcp, _)) = listener.accept().await else {
                return;
            };
            let (acceptor, record, respond, known) = (
                acceptor.clone(),
                record.clone(),
                respond.clone(),
                known.clone(),
            );
            tokio::spawn(async move {
                let Ok(mut tls) = acceptor.accept(tcp).await else {
                    return;
                };
                let who = match tls.get_ref().1.peer_certificates() {
                    None | Some([]) => "none".to_owned(),
                    Some([leaf, ..]) => known
                        .iter()
                        .find(|(_, der)| der == leaf)
                        .map_or("unknown", |(name, _)| name)
                        .to_owned(),
                };
                let raw = read_request(&mut tls).await;
                let head = String::from_utf8_lossy(&raw).into_owned();
                let path = head.split(' ').nth(1).unwrap_or("/").to_owned();
                record.lock().unwrap().push((path.clone(), who));
                let _ = tls.write_all(&respond(port, &path)).await;
                let _ = tls.shutdown().await;
            });
        }
    });
    (port, log)
}

async fn known_server(clients: &Clients) -> (u16, Seen) {
    mtls_server(
        clients.ca.clone(),
        vec![("a", clients.a.der.clone()), ("b", clients.b.der.clone())],
        |_, _| OK_EMPTY.to_vec(),
    )
    .await
}

/// HTTPS/1.1 server with a `localhost` leaf issued by `issuer`, no client auth.
async fn plain_server(issuer: &rcgen::CertifiedIssuer<'static, rcgen::KeyPair>) -> u16 {
    let server = server_identity(issuer);
    let mut config = ServerConfig::builder_with_provider(provider())
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(vec![server.der.clone()], server.key())
        .unwrap();
    config.alpn_protocols = vec![b"http/1.1".to_vec()];
    common::tls_server(TlsAcceptor::from(Arc::new(config)), OK_EMPTY)
        .await
        .port()
}

// ---------------------------------------------------------------- client

async fn run(req: ResolvedRequest, opts: &SendOptions) -> Result<Response, HttpError> {
    match send(&req, opts, CancellationToken::new()).await? {
        Outcome::Completed { response, .. } => Ok(response),
        Outcome::Cancelled => panic!("unexpected Cancelled"),
    }
}

/// GET `url` with TLS verification off (these tests are about the client side).
async fn get(url: &str, opts: &SendOptions) -> Result<Response, HttpError> {
    let mut req = resolved("GET", url);
    req.settings.verify_tls = false;
    run(req, opts).await
}

async fn ok(url: &str, opts: &SendOptions) -> Response {
    match get(url, opts).await {
        Ok(response) => response,
        Err(e) => panic!("unexpected error {}: {e}", e.code()),
    }
}

fn with_rules(rules: Vec<ResolvedClientCert>) -> SendOptions {
    SendOptions {
        client_certs: rules,
        ..SendOptions::default()
    }
}

// ---------------------------------------------------------------- AC-18.a extra roots

#[tokio::test(flavor = "multi_thread")]
async fn ac18_a_every_extra_ca_pem_is_trusted() {
    let (ca1, ca2) = (ca("Corp CA One"), ca("Corp CA Two"));
    let dir = tempfile::tempdir().unwrap();
    let ca1_path = write(dir.path(), "one.pem", ca1.pem());
    let ca2_path = write(dir.path(), "two.pem", ca2.pem());
    let (port1, port2) = (plain_server(&ca1).await, plain_server(&ca2).await);
    let url1 = format!("https://localhost:{port1}/");
    let url2 = format!("https://localhost:{port2}/");
    let verified = |url: &str| {
        let mut req = resolved("GET", url);
        req.settings.verify_tls = true;
        req
    };

    let both = SendOptions {
        extra_roots: vec![ca1_path.clone(), ca2_path],
        ..SendOptions::default()
    };
    for url in [&url1, &url2] {
        match run(verified(url), &both).await {
            Ok(response) => assert_eq!(response.status, 200),
            Err(e) => panic!("{url}: unexpected error {}: {e}", e.code()),
        }
    }

    let only_first = SendOptions {
        extra_roots: vec![ca1_path],
        ..SendOptions::default()
    };
    assert_eq!(run(verified(&url1), &only_first).await.unwrap().status, 200);
    let err = run(verified(&url2), &only_first)
        .await
        .expect_err("server signed by an untrusted CA");
    assert_eq!(err.code(), "http.tls");
}

// ---------------------------------------------------------------- AC-18.c host rule

#[tokio::test(flavor = "multi_thread")]
async fn ac18_c_rule_presents_cert_only_to_matching_host() {
    let clients = clients();
    let dir = tempfile::tempdir().unwrap();
    let (cert, key) = pem_files(dir.path(), "a", &clients.a);
    let (port, log) = known_server(&clients).await;
    let opts = with_rules(vec![pem_rule("localhost", &cert, &key)]);

    ok(&format!("https://localhost:{port}/by-name"), &opts).await;
    ok(&format!("https://127.0.0.1:{port}/by-ip"), &opts).await;

    assert_eq!(
        seen(&log),
        vec![pair("/by-name", "a"), pair("/by-ip", "none")]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac18_c_rule_with_port_presents_cert_only_on_that_port() {
    let clients = clients();
    let dir = tempfile::tempdir().unwrap();
    let (cert, key) = pem_files(dir.path(), "a", &clients.a);
    let (port, log) = known_server(&clients).await;
    let (other_port, other_log) = known_server(&clients).await;
    let opts = with_rules(vec![pem_rule(&format!("localhost:{port}"), &cert, &key)]);

    ok(&format!("https://localhost:{port}/"), &opts).await;
    ok(&format!("https://localhost:{other_port}/"), &opts).await;

    assert_eq!(seen(&log), vec![pair("/", "a")]);
    assert_eq!(seen(&other_log), vec![pair("/", "none")]);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac18_c_first_matching_rule_wins() {
    let clients = clients();
    let dir = tempfile::tempdir().unwrap();
    let (cert_a, key_a) = pem_files(dir.path(), "a", &clients.a);
    let (cert_b, key_b) = pem_files(dir.path(), "b", &clients.b);
    let (port, log) = known_server(&clients).await;
    let url = format!("https://localhost:{port}/");

    let a_first = with_rules(vec![
        pem_rule("localhost", &cert_a, &key_a),
        pem_rule(&format!("localhost:{port}"), &cert_b, &key_b),
    ]);
    ok(&url, &a_first).await;
    let b_first = with_rules(vec![
        pem_rule(&format!("LOCALHOST:{port}"), &cert_b, &key_b),
        pem_rule("localhost", &cert_a, &key_a),
    ]);
    ok(&url, &b_first).await;

    assert_eq!(seen(&log), vec![pair("/", "a"), pair("/", "b")]);
}

#[tokio::test(flavor = "multi_thread")]
async fn tree_cert_wins_over_host_rule() {
    let clients = clients();
    let dir = tempfile::tempdir().unwrap();
    let (cert_a, key_a) = pem_files(dir.path(), "a", &clients.a);
    let (cert_b, key_b) = pem_files(dir.path(), "b", &clients.b);
    let (port, log) = known_server(&clients).await;
    let opts = with_rules(vec![pem_rule("localhost", &cert_a, &key_a)]);

    let mut req = resolved("GET", &format!("https://localhost:{port}/"));
    req.settings.verify_tls = false;
    req.settings.client_cert = Some(ClientCert::new(
        cert_b.to_string_lossy(),
        key_b.to_string_lossy(),
    ));
    run(req, &opts).await.unwrap();

    assert_eq!(seen(&log), vec![pair("/", "b")]);
}

// ---------------------------------------------------------------- AC-18.d matcher

#[test]
fn ac18_d_wildcard_matches_subdomains_only() {
    assert!(host_matches("*.corp.com", "a.corp.com", 443));
    assert!(host_matches("*.corp.com", "a.b.corp.com", 443));
    assert!(!host_matches("*.corp.com", "corp.com", 443));
    assert!(!host_matches("*.corp.com", "acorp.com", 443));
    assert!(!host_matches("*.corp.com", "a.corp.com.evil", 443));
}

#[test]
fn ac18_d_exact_host_and_port_rules() {
    assert!(host_matches("api.corp.com", "api.corp.com", 443));
    assert!(host_matches("api.corp.com", "api.corp.com", 8443));
    assert!(!host_matches("api.corp.com", "x.api.corp.com", 443));
    assert!(!host_matches("api.corp.com", "corp.com", 443));
    assert!(host_matches("api.corp.com:8443", "api.corp.com", 8443));
    assert!(!host_matches("api.corp.com:8443", "api.corp.com", 443));
    assert!(host_matches("*.corp.com:8443", "a.corp.com", 8443));
    assert!(!host_matches("*.corp.com:8443", "a.corp.com", 443));
}

#[test]
fn ac18_d_matching_ignores_case() {
    assert!(host_matches("API.Corp.COM", "api.corp.com", 443));
    assert!(host_matches("api.corp.com", "API.CORP.COM", 443));
    assert!(host_matches("*.CORP.com", "A.b.Corp.Com", 443));
}

// ---------------------------------------------------------------- AC-18.e PKCS#12

#[tokio::test(flavor = "multi_thread")]
async fn ac18_e_pkcs12_with_passphrase_is_presented() {
    let clients = clients();
    let dir = tempfile::tempdir().unwrap();
    let p12 = write(dir.path(), "a.p12", pkcs12(&clients.a, "p12-pass-1"));
    let pfx = write(dir.path(), "b.pfx", pkcs12(&clients.b, "pfx-pass-2"));
    let (port, log) = known_server(&clients).await;
    let url = format!("https://localhost:{port}/");

    ok(
        &url,
        &with_rules(vec![p12_rule("localhost", &p12, "p12-pass-1")]),
    )
    .await;
    ok(
        &url,
        &with_rules(vec![p12_rule("localhost", &pfx, "pfx-pass-2")]),
    )
    .await;

    assert_eq!(seen(&log), vec![pair("/", "a"), pair("/", "b")]);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac18_e_pkcs12_wrong_passphrase_is_tls_error_without_passphrase() {
    let clients = clients();
    let dir = tempfile::tempdir().unwrap();
    let p12 = write(dir.path(), "a.p12", pkcs12(&clients.a, "right-pass-7"));
    let (port, log) = known_server(&clients).await;
    let wrong = "wrong-pass-Zq9";

    let err = get(
        &format!("https://localhost:{port}/"),
        &with_rules(vec![p12_rule("localhost", &p12, wrong)]),
    )
    .await
    .expect_err("wrong PKCS#12 passphrase must fail");

    assert_eq!(err.code(), "http.tls");
    let shown = format!("{err} {err:?}");
    assert!(!shown.contains(wrong), "passphrase leaked: {shown}");
    assert!(
        !shown.contains("right-pass-7"),
        "passphrase leaked: {shown}"
    );
    assert!(seen(&log).is_empty(), "no request may be sent");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac18_e_pkcs12_only_for_matching_host() {
    let clients = clients();
    let dir = tempfile::tempdir().unwrap();
    let p12 = write(dir.path(), "a.p12", pkcs12(&clients.a, "pass"));
    let (port, log) = known_server(&clients).await;
    let opts = with_rules(vec![p12_rule("localhost", &p12, "pass")]);

    ok(&format!("https://127.0.0.1:{port}/"), &opts).await;

    assert_eq!(seen(&log), vec![pair("/", "none")]);
}

// ---------------------------------------------------------------- identity cache

#[tokio::test(flavor = "multi_thread")]
async fn rewritten_cert_file_is_reloaded() {
    let clients = clients();
    let dir = tempfile::tempdir().unwrap();
    let (cert, key) = pem_files(dir.path(), "client", &clients.a);
    let (port, log) = known_server(&clients).await;
    let url = format!("https://localhost:{port}/");
    let opts = with_rules(vec![pem_rule("localhost", &cert, &key)]);

    ok(&url, &opts).await;
    std::fs::write(&cert, &clients.b.cert_pem).unwrap();
    std::fs::write(&key, &clients.b.key_pem).unwrap();
    let later = SystemTime::now() + Duration::from_secs(5);
    for path in [&cert, &key] {
        std::fs::File::options()
            .write(true)
            .open(path)
            .unwrap()
            .set_modified(later)
            .unwrap();
    }
    ok(&url, &opts).await;

    assert_eq!(seen(&log), vec![pair("/", "a"), pair("/", "b")]);
}

// ---------------------------------------------------------------- AC-18.g redirect

#[tokio::test(flavor = "multi_thread")]
async fn ac18_g_redirect_to_host_without_rule_drops_cert() {
    let clients = clients();
    let dir = tempfile::tempdir().unwrap();
    let (cert, key) = pem_files(dir.path(), "a", &clients.a);
    let (port, log) = mtls_server(
        clients.ca.clone(),
        vec![("a", clients.a.der.clone())],
        |port, path| match path {
            "/start" => redirect(302, &format!("https://127.0.0.1:{port}/land")),
            _ => OK_EMPTY.to_vec(),
        },
    )
    .await;
    let opts = with_rules(vec![pem_rule("localhost", &cert, &key)]);

    let response = ok(&format!("https://localhost:{port}/start"), &opts).await;

    assert_eq!(response.status, 200);
    assert_eq!(seen(&log), vec![pair("/start", "a"), pair("/land", "none")]);
}

// ---------------------------------------------------------------- AC-18.h Debug

#[test]
fn ac18_h_debug_masks_passphrase() {
    let cert = ResolvedClientCert {
        host: "api.corp.com".to_owned(),
        cert_path: PathBuf::from("/certs/client.p12"),
        key_path: None,
        passphrase: Some("pp1".to_owned()),
    };
    let shown = format!("{cert:?}");
    assert!(!shown.contains("pp1"), "{shown}");
    assert!(shown.contains("***"), "{shown}");

    let opts = with_rules(vec![cert]);
    let shown = format!("{opts:?}");
    assert!(!shown.contains("pp1"), "{shown}");
    assert!(shown.contains("***"), "{shown}");
}
