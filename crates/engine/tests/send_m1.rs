//! The send pipeline from the editor's point of view: drafts and the user settings
//! layer are resolved, path params substituted, auto headers listed and disabled,
//! cURL commands imported into / exported from a request, extra trusted roots.
//! Local servers only.

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use rustls::ServerConfig;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use sendrook_engine::{CancellationToken, Engine, ExecutionResult};
use sendrook_model::{
    Auth, Body, CURRENT_FORMAT_VERSION, Collection, Diagnostic, EnvironmentSelection, Extra, Id,
    Item, KeyValue, RawLang, Request, RequestEdit, RequestSettings, Response, SnippetLang,
    UserSettings, Workspace,
};
use tokio_rustls::TlsAcceptor;

const OK: &[u8] = b"HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: 2\r\n\r\nok";

const SAMPLE_CURL: &str =
    r#"curl 'https://h/p?x=1' -X POST -H 'Content-Type: application/json' --data-raw '{"a":1}' -k"#;

// ---------- local servers ----------

/// Answers every connection with `OK`, forwarding the exact request bytes.
fn serve() -> (String, mpsc::Receiver<Vec<u8>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let raw = read_request(&mut stream);
            let _ = tx.send(raw);
            let _ = stream.write_all(OK);
            let _ = stream.flush();
        }
    });
    (base, rx)
}

/// Head up to CRLFCRLF plus a `Content-Length` body; exact bytes received.
fn read_request(stream: &mut TcpStream) -> Vec<u8> {
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    let head_end = loop {
        if let Some(pos) = find(&buf, b"\r\n\r\n") {
            break pos + 4;
        }
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => return buf,
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
        }
    };
    let len = String::from_utf8_lossy(&buf[..head_end])
        .split("\r\n")
        .filter_map(|l| l.split_once(':'))
        .find(|(k, _)| k.eq_ignore_ascii_case("content-length"))
        .map(|(_, v)| v.trim().parse::<usize>().unwrap())
        .unwrap_or(0);
    while buf.len() < head_end + len {
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
        }
    }
    buf
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

fn recv(rx: &mpsc::Receiver<Vec<u8>>) -> Vec<u8> {
    rx.recv_timeout(Duration::from_secs(10)).unwrap()
}

/// Request line of `raw`.
fn request_line(raw: &[u8]) -> String {
    let head = String::from_utf8_lossy(raw).into_owned();
    head.split("\r\n").next().unwrap().to_owned()
}

/// Header names of `raw`, in wire order.
fn header_names(raw: &[u8]) -> Vec<String> {
    let head = String::from_utf8_lossy(&raw[..find(raw, b"\r\n\r\n").unwrap()]).into_owned();
    head.split("\r\n")
        .skip(1)
        .filter_map(|l| l.split_once(':'))
        .map(|(k, _)| k.to_owned())
        .collect()
}

// ---------- model builders ----------

fn request(method: &str, url: &str) -> Request {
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
        name: "req".into(),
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

fn disabled(key: &str, value: &str) -> KeyValue {
    KeyValue {
        enabled: false,
        ..KeyValue::new(key, value)
    }
}

/// Engine with a workspace at `dir` holding `req` in one collection, opened.
async fn open_with(dir: &Path, req: &Request) -> Engine {
    let ws = Workspace {
        default_env: None,
        variables: vec![],
        environments: vec![],
        id: Id::new(),
        name: "ws".into(),
        format_version: CURRENT_FORMAT_VERSION,
        settings: RequestSettings::default(),
        collections: vec![Collection {
            variables: vec![],
            headers: vec![],
            id: Id::new(),
            name: "col".into(),
            auth: Auth::Inherit,
            settings: RequestSettings::default(),
            items: vec![Item::Request(req.clone())],
            description: String::new(),
            extra: Extra::new(),
            scripts: Default::default(),
        }],
        examples: Default::default(),
        extra: Extra::new(),
    };
    let mut index = sendrook_workspace::FileIndex::default();
    sendrook_workspace::save(&ws, dir, &mut index).unwrap();
    let engine = Engine::new(sendrook_engine::SharedOptions::new(
        sendrook_test_support::memory_stores(),
    ))
    .unwrap();
    engine.open_workspace(dir).await.unwrap();
    engine
}

async fn execute(engine: &Engine, id: Id) -> (Response, Vec<Diagnostic>) {
    match engine
        .execute(id, Default::default(), CancellationToken::new())
        .await
    {
        Ok(ExecutionResult::Completed {
            response, warnings, ..
        }) => (response, warnings),
        Ok(ExecutionResult::Cancelled) => panic!("unexpected Cancelled"),
        Err(e) => panic!("unexpected error {}: {e}", e.code()),
    }
}

// ---------- path params, disabled params ----------

#[tokio::test(flavor = "multi_thread")]
async fn ac04c_path_param_value_is_substituted_on_the_wire() {
    let (base, rx) = serve();
    let dir = tempfile::tempdir().unwrap();
    let req = request("GET", &format!("{base}/users"));
    let engine = open_with(dir.path(), &req).await;
    engine
        .edit_request(
            req.id,
            RequestEdit::Url(format!("{base}/users/:id?page=2&q=a%20b")),
        )
        .await
        .unwrap();
    engine
        .edit_request(
            req.id,
            RequestEdit::Params(vec![KeyValue::new("page", "3")]),
        )
        .await
        .unwrap();
    engine
        .edit_request(
            req.id,
            RequestEdit::PathParams(vec![KeyValue::new("id", "42")]),
        )
        .await
        .unwrap();

    // Unsaved draft is what gets sent.
    let (response, warnings) = execute(&engine, req.id).await;
    assert_eq!(response.status, 200);
    assert_eq!(request_line(&recv(&rx)), "GET /users/42?page=3 HTTP/1.1");
    assert!(
        warnings
            .iter()
            .all(|w| w.code != "request.path_param_empty")
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn path_param_value_is_percent_encoded() {
    let (base, rx) = serve();
    let dir = tempfile::tempdir().unwrap();
    let mut req = request("GET", &format!("{base}/users/:id"));
    req.path_params = vec![KeyValue::new("id", "a b")];
    let engine = open_with(dir.path(), &req).await;

    execute(&engine, req.id).await;
    assert_eq!(request_line(&recv(&rx)), "GET /users/a%20b HTTP/1.1");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac04e_disabled_param_is_not_sent() {
    let (base, rx) = serve();
    let dir = tempfile::tempdir().unwrap();
    let mut req = request("GET", &format!("{base}/users"));
    req.params = vec![KeyValue::new("page", "3"), disabled("q", "a b")];
    let engine = open_with(dir.path(), &req).await;

    execute(&engine, req.id).await;
    assert_eq!(request_line(&recv(&rx)), "GET /users?page=3 HTTP/1.1");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac04g_empty_path_param_is_sent_verbatim_with_warning() {
    let (base, rx) = serve();
    let dir = tempfile::tempdir().unwrap();
    let mut req = request("GET", &format!("{base}/users/:id"));
    req.path_params = vec![KeyValue::new("id", "")];
    let engine = open_with(dir.path(), &req).await;

    let (_, warnings) = execute(&engine, req.id).await;
    assert_eq!(request_line(&recv(&rx)), "GET /users/:id HTTP/1.1");
    let warning = warnings
        .iter()
        .find(|w| w.code == "request.path_param_empty")
        .expect("path_param_empty warning");
    assert_eq!(warning.args.get("name").map(String::as_str), Some("id"));
}

// ---------- auto headers ----------

#[tokio::test(flavor = "multi_thread")]
async fn ac06e_disabled_auto_accept_is_not_sent() {
    let (base, rx) = serve();
    let dir = tempfile::tempdir().unwrap();
    let req = request("GET", &format!("{base}/a"));
    let engine = open_with(dir.path(), &req).await;

    execute(&engine, req.id).await;
    let names = header_names(&recv(&rx));
    assert!(names.iter().any(|n| n.eq_ignore_ascii_case("accept")));

    engine
        .edit_request(
            req.id,
            RequestEdit::DisabledAutoHeaders(vec!["Accept".into()]),
        )
        .await
        .unwrap();
    let auto = engine.auto_headers(req.id).await.unwrap();
    let accept = auto
        .iter()
        .find(|h| h.name.eq_ignore_ascii_case("accept"))
        .expect("Accept auto header listed");
    assert!(accept.disabled);

    execute(&engine, req.id).await;
    let names = header_names(&recv(&rx));
    assert!(!names.iter().any(|n| n.eq_ignore_ascii_case("accept")));
}

// ---------- cURL import / export ----------

#[tokio::test(flavor = "multi_thread")]
async fn ac05a_ac05b_import_curl_fills_the_draft_keeping_id_and_name() {
    let dir = tempfile::tempdir().unwrap();
    let mut req = request("GET", "http://old/x");
    req.name = "my request".into();
    let engine = open_with(dir.path(), &req).await;

    let (draft, _) = engine.import_curl(req.id, SAMPLE_CURL).await.unwrap();
    let r = &draft.request;
    assert_eq!(r.id, req.id);
    assert_eq!(r.name, "my request");
    assert_eq!(r.method, "POST");
    assert_eq!(r.url, "https://h/p");
    assert_eq!(r.params, vec![KeyValue::new("x", "1")]);
    assert!(
        r.headers
            .iter()
            .any(|h| h.key == "Content-Type" && h.value == "application/json" && h.enabled)
    );
    match &r.body {
        Body::Raw { lang, text, .. } => {
            assert_eq!(*lang, RawLang::Json);
            assert_eq!(text, r#"{"a":1}"#);
        }
        other => panic!("expected raw JSON body, got {other:?}"),
    }
    assert_eq!(r.settings.verify_tls, Some(false));
    assert_eq!(engine.request(req.id).await.unwrap().request, *r);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05c_export_curl_round_trips_and_parse_gives_one_request() {
    let dir = tempfile::tempdir().unwrap();
    let req = request("GET", "http://old/x");
    let engine = open_with(dir.path(), &req).await;
    let (draft, _) = engine.import_curl(req.id, SAMPLE_CURL).await.unwrap();
    let imported = draft.request;

    let exported = engine
        .export_snippet(req.id, SnippetLang::Curl, EnvironmentSelection::Active)
        .await
        .unwrap()
        .text;
    let (back, _) = sendrook_import::curl::parse_request(&exported).unwrap();
    assert_eq!(back.method, imported.method);
    assert_eq!(back.url, imported.url);
    assert_eq!(back.params, imported.params);
    assert_eq!(back.headers, imported.headers);
    assert_eq!(back.body, imported.body);

    let (collection, _) = sendrook_import::curl::parse(SAMPLE_CURL).unwrap();
    assert_eq!(collection.items.len(), 1);
    let Item::Request(only) = &collection.items[0] else {
        panic!("expected a request");
    };
    assert_eq!(only.method, imported.method);
    assert_eq!(only.url, imported.url);
    assert_eq!(only.params, imported.params);
    assert_eq!(only.headers, imported.headers);
    assert_eq!(only.body, imported.body);
}

// ---------- user settings layer ----------

#[tokio::test(flavor = "multi_thread")]
async fn ac20c_request_without_proxy_uses_user_default_proxy() {
    let (proxy, rx) = serve();
    let dir = tempfile::tempdir().unwrap();
    let req = request("GET", "http://sendrook.invalid/via-proxy");
    let engine = open_with(dir.path(), &req).await;
    let mut user = UserSettings::default();
    user.defaults.proxy = Some(proxy);
    engine
        .set_user_settings_checked(user, engine.user_settings_snapshot().revision)
        .unwrap();

    let (response, _) = execute(&engine, req.id).await;
    assert_eq!(response.status, 200);
    assert_eq!(
        request_line(&recv(&rx)),
        "GET http://sendrook.invalid/via-proxy HTTP/1.1"
    );
}

/// A CA (PEM) and a server certificate for `127.0.0.1` it signed.
fn pki() -> (String, CertificateDer<'static>, PrivateKeyDer<'static>) {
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
    let ca = rcgen::CertifiedIssuer::self_signed(ca_params, rcgen::KeyPair::generate().unwrap())
        .unwrap();
    let mut params =
        rcgen::CertificateParams::new(vec!["localhost".to_owned(), "127.0.0.1".to_owned()])
            .unwrap();
    params
        .distinguished_name
        .push(rcgen::DnType::CommonName, "localhost");
    params.extended_key_usages = vec![rcgen::ExtendedKeyUsagePurpose::ServerAuth];
    params.key_usages = vec![rcgen::KeyUsagePurpose::DigitalSignature];
    let key = rcgen::KeyPair::generate().unwrap();
    let leaf = params.signed_by(&key, &ca).unwrap();
    (
        ca.pem(),
        leaf.der().clone(),
        PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(key.serialize_der())),
    )
}

/// HTTPS (HTTP/1.1) server answering every request `OK`.
async fn tls_server(cert: CertificateDer<'static>, key: PrivateKeyDer<'static>) -> SocketAddr {
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let mut config = ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(vec![cert], key)
        .unwrap();
    config.alpn_protocols = vec![b"http/1.1".to_vec()];
    let acceptor = TlsAcceptor::from(Arc::new(config));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        loop {
            let Ok((tcp, _)) = listener.accept().await else {
                return;
            };
            let acceptor = acceptor.clone();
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
                let _ = tls.write_all(OK).await;
                let _ = tls.shutdown().await;
            });
        }
    });
    addr
}

#[tokio::test(flavor = "multi_thread")]
async fn ac20d_user_ca_file_verifies_self_signed_server() {
    let (ca_pem, cert, key) = pki();
    let addr = tls_server(cert, key).await;
    let dir = tempfile::tempdir().unwrap();
    let ca_dir = tempfile::tempdir().unwrap();
    let ca_path = ca_dir.path().join("ca.pem");
    std::fs::write(&ca_path, ca_pem).unwrap();
    let req = request("GET", &format!("https://{addr}/"));
    let engine = open_with(dir.path(), &req).await;

    let untrusted = engine
        .execute(req.id, Default::default(), CancellationToken::new())
        .await;
    assert!(untrusted.is_err(), "unknown CA must not verify");

    engine
        .set_user_settings_checked(
            UserSettings {
                ca_cert_path: Some(ca_path.to_string_lossy().into_owned()),
                ..UserSettings::default()
            },
            engine.user_settings_snapshot().revision,
        )
        .unwrap();
    let (response, _) = execute(&engine, req.id).await;
    assert_eq!(response.status, 200);
}
