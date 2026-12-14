//! AC-04: `sendrook_http::h2_connect`, the HTTP/2 connection of gRPC calls.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use sendrook_engine::CancellationToken;
use sendrook_grpc::fixture::{Fixture, FixtureOptions};
use sendrook_http::{H2Conn, HttpError, SendOptions};
use sendrook_model::EffectiveSettings;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use url::Url;

use super::support::*;

fn settings() -> EffectiveSettings {
    EffectiveSettings {
        verify_tls: true,
        ..EffectiveSettings::default()
    }
}

/// Options trusting `fixture`'s CA (when it has one); the file lives in `dir`.
fn opts_for(fixture: &Fixture, dir: &tempfile::TempDir) -> SendOptions {
    let mut opts = SendOptions::default();
    if let Some(pem) = &fixture.ca_pem {
        let file = dir.path().join("ca.pem");
        std::fs::write(&file, pem).unwrap();
        opts.extra_roots = vec![file];
    }
    opts
}

async fn connect(
    url: &str,
    settings: &EffectiveSettings,
    opts: &SendOptions,
) -> Result<H2Conn<String>, HttpError> {
    let url = Url::parse(url).unwrap();
    sendrook_http::h2_connect::<String>(&url, settings, opts, CancellationToken::new()).await
}

fn http_err<T>(r: Result<T, HttpError>) -> (String, BTreeMap<String, String>) {
    match r {
        Ok(_) => panic!("expected an error"),
        Err(e) => (e.code().to_string(), e.args()),
    }
}

fn tls_fixture() -> Fixture {
    sendrook_grpc::fixture::spawn(FixtureOptions {
        tls: true,
        ..FixtureOptions::default()
    })
}

/// Records the first line of each request, answers `CONNECT` with a tunnel.
struct Proxy {
    url: String,
    lines: Arc<Mutex<Vec<String>>>,
}

impl Proxy {
    fn lines(&self) -> Vec<String> {
        self.lines.lock().unwrap().clone()
    }
}

async fn proxy() -> Proxy {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let lines: Arc<Mutex<Vec<String>>> = Arc::default();
    let rec = lines.clone();
    tokio::spawn(async move {
        while let Ok((mut tcp, _)) = listener.accept().await {
            let rec = rec.clone();
            tokio::spawn(async move {
                let mut head = Vec::new();
                let mut byte = [0u8; 1];
                while !head.ends_with(b"\r\n\r\n") {
                    if tcp.read(&mut byte).await.unwrap_or(0) == 0 {
                        return;
                    }
                    head.push(byte[0]);
                }
                let text = String::from_utf8_lossy(&head).into_owned();
                let first = text.lines().next().unwrap_or("").to_string();
                rec.lock().unwrap().push(first.clone());
                let target = first.split_whitespace().nth(1).unwrap_or("").to_string();
                let Ok(mut upstream) = TcpStream::connect(&target).await else {
                    let _ = tcp.write_all(b"HTTP/1.1 502 Bad Gateway\r\n\r\n").await;
                    return;
                };
                let _ = tcp
                    .write_all(b"HTTP/1.1 200 Connection established\r\n\r\n")
                    .await;
                let _ = tokio::io::copy_bidirectional(&mut tcp, &mut upstream).await;
            });
        }
    });
    Proxy { url, lines }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac04_a_cleartext_is_h2_prior_knowledge() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let first: Arc<Mutex<Option<Vec<u8>>>> = Arc::default();
    let rec = first.clone();
    let server = tokio::spawn(async move {
        let (mut tcp, _) = listener.accept().await.unwrap();
        let mut buf = vec![0u8; 24];
        tcp.read_exact(&mut buf).await.unwrap();
        *rec.lock().unwrap() = Some(buf);
        tcp
    });
    let client = tokio::spawn(async move {
        let _ = connect(
            &format!("grpc://127.0.0.1:{port}"),
            &settings(),
            &SendOptions::default(),
        )
        .await;
    });
    let _held = tokio::time::timeout(WAIT, server).await.unwrap().unwrap();
    client.abort();
    let bytes = first.lock().unwrap().clone().unwrap();
    assert_eq!(&bytes, b"PRI * HTTP/2.0\r\n\r\nSM\r\n\r\n");
    assert!(!String::from_utf8_lossy(&bytes).contains("Upgrade"));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac04_b_tls_offers_only_h2_and_verifies() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = tokio::spawn(async move {
        let (tcp, _) = listener.accept().await.unwrap();
        let start = tokio_rustls::LazyConfigAcceptor::new(rustls::server::Acceptor::default(), tcp)
            .await
            .unwrap();
        let offered: Vec<String> = start
            .client_hello()
            .alpn()
            .map(|l| l.map(|p| String::from_utf8_lossy(p).into_owned()).collect())
            .unwrap_or_default();
        offered
    });
    let client = tokio::spawn(async move {
        let _ = connect(
            &format!("grpcs://localhost:{port}"),
            &settings(),
            &SendOptions::default(),
        )
        .await;
    });
    let offered = tokio::time::timeout(WAIT, server).await.unwrap().unwrap();
    client.abort();
    assert_eq!(offered, ["h2"]);

    let fixture = tls_fixture();
    let dir = tempfile::tempdir().unwrap();
    let conn = connect(&fixture.url(), &settings(), &opts_for(&fixture, &dir))
        .await
        .unwrap();
    let tls = conn.tls_info.expect("tls_info");
    assert_eq!(tls.alpn.as_deref(), Some("h2"));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac04_c_http_schemes_and_default_ports() {
    let plain = sendrook_grpc::fixture::spawn(FixtureOptions::default());
    let conn = connect(
        &format!("http://{}", plain.addr),
        &settings(),
        &SendOptions::default(),
    )
    .await
    .unwrap();
    assert!(conn.tls_info.is_none());

    let tls = tls_fixture();
    let dir = tempfile::tempdir().unwrap();
    let conn = connect(
        &format!("https://localhost:{}", tls.addr.port()),
        &settings(),
        &opts_for(&tls, &dir),
    )
    .await
    .unwrap();
    assert_eq!(conn.tls_info.unwrap().alpn.as_deref(), Some("h2"));

    let proxy = proxy().await;
    let via = EffectiveSettings {
        proxy: Some(proxy.url.clone()),
        ..settings()
    };
    let _ = connect("grpc://127.0.0.1", &via, &SendOptions::default()).await;
    let _ = connect("grpcs://localhost", &via, &SendOptions::default()).await;
    let lines = proxy.lines();
    assert!(
        lines.iter().any(|l| l.starts_with("CONNECT 127.0.0.1:80 ")),
        "{lines:?}"
    );
    assert!(
        lines
            .iter()
            .any(|l| l.starts_with("CONNECT localhost:443 ")),
        "{lines:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac04_d_http_proxy_gets_connect_for_every_scheme() {
    let plain = sendrook_grpc::fixture::spawn(FixtureOptions::default());
    let tls = tls_fixture();
    let proxy = proxy().await;
    let via = EffectiveSettings {
        proxy: Some(proxy.url.clone()),
        ..settings()
    };
    let p = plain.addr.port();
    connect(
        &format!("grpc://127.0.0.1:{p}"),
        &via,
        &SendOptions::default(),
    )
    .await
    .unwrap();
    connect(
        &format!("http://127.0.0.1:{p}"),
        &via,
        &SendOptions::default(),
    )
    .await
    .unwrap();
    let t = tls.addr.port();
    let _ = connect(
        &format!("grpcs://127.0.0.1:{t}"),
        &via,
        &SendOptions::default(),
    )
    .await;
    let lines = proxy.lines();
    let want_plain = format!("CONNECT 127.0.0.1:{p} HTTP/1.1");
    let want_tls = format!("CONNECT 127.0.0.1:{t} HTTP/1.1");
    assert_eq!(
        lines.iter().filter(|l| **l == want_plain).count(),
        2,
        "{lines:?}"
    );
    assert!(lines.contains(&want_tls), "{lines:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac04_e_server_without_h2_is_h2_required() {
    let fixture = sendrook_grpc::fixture::spawn(FixtureOptions {
        tls: true,
        h1_only: true,
        ..FixtureOptions::default()
    });
    let dir = tempfile::tempdir().unwrap();
    let (code, _) = http_err(connect(&fixture.url(), &settings(), &opts_for(&fixture, &dir)).await);
    assert_eq!(code, "grpc.h2_required");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac04_f_unknown_ca_is_http_tls() {
    let fixture = tls_fixture();
    let (code, _) = http_err(connect(&fixture.url(), &settings(), &SendOptions::default()).await);
    assert_eq!(code, "http.tls");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac04_g_timing_of_the_connection() {
    let plain = sendrook_grpc::fixture::spawn(FixtureOptions::default());
    let conn = connect(&plain.url(), &settings(), &SendOptions::default())
        .await
        .unwrap();
    assert!(conn.timing.connect > 0, "{:?}", conn.timing);
    assert_eq!(conn.timing.tls, 0, "{:?}", conn.timing);

    let tls = tls_fixture();
    let dir = tempfile::tempdir().unwrap();
    let conn = connect(&tls.url(), &settings(), &opts_for(&tls, &dir))
        .await
        .unwrap();
    assert!(conn.timing.connect > 0, "{:?}", conn.timing);
    assert!(conn.timing.tls > 0, "{:?}", conn.timing);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac04_h_cancel_while_connecting() {
    // Accepted by the kernel, never by the server: the TLS handshake never completes.
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let cancel = CancellationToken::new();
    let token = cancel.clone();
    let task = tokio::spawn(async move {
        let url = Url::parse(&format!("grpcs://localhost:{port}")).unwrap();
        sendrook_http::h2_connect::<String>(&url, &settings(), &SendOptions::default(), token).await
    });
    tokio::time::sleep(Duration::from_millis(200)).await;
    let at = Instant::now();
    cancel.cancel();
    let r = tokio::time::timeout(CANCEL_MAX, task)
        .await
        .expect("not cancelled within 1 s")
        .unwrap();
    assert!(at.elapsed() <= CANCEL_MAX);
    assert_eq!(http_err(r).0, "http.cancelled");
    drop(listener);
}
