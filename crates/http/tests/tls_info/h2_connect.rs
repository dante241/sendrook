//! `h2_connect`: h2c prior knowledge for `grpc`/`http`, TLS offering only `h2` for
//! `grpcs`/`https`, proxy `CONNECT` for every scheme, default ports, cancellation.

use std::convert::Infallible;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};

use bytes::Bytes;
use http_body_util::Full;
use hyper_util::rt::{TokioExecutor, TokioIo};
use rustls::ServerConfig;
use sendrook_http::{H2Conn, HttpError, SendOptions, h2_connect};
use sendrook_model::{EffectiveSettings, RequestSettings};
use tokio::net::TcpListener;
use tokio::sync::oneshot;
use tokio_util::sync::CancellationToken;
use url::Url;

use super::{acceptor, ca_file, pki};
use crate::common::{OK_EMPTY, http_proxy, tls_acceptor, tls_server};

const PREFACE: &[u8] = b"PRI * HTTP/2.0\r\n\r\nSM\r\n\r\n";

fn settings(proxy: Option<SocketAddr>) -> EffectiveSettings {
    let mut settings = RequestSettings::default().effective();
    settings.proxy = proxy.map(|addr| format!("http://{addr}"));
    settings
}

async fn connect(
    url: &str,
    settings: &EffectiveSettings,
    opts: &SendOptions,
) -> Result<H2Conn<Full<Bytes>>, HttpError> {
    let url = Url::parse(url).unwrap();
    h2_connect::<Full<Bytes>>(&url, settings, opts, CancellationToken::new()).await
}

/// Sends `GET url` over the connection and returns the status.
async fn get_status(conn: &mut H2Conn<Full<Bytes>>, url: &str) -> u16 {
    let request = hyper::Request::get(url)
        .body(Full::new(Bytes::new()))
        .unwrap();
    let response = conn.sender.send_request(request).await.expect("h2 request");
    response.status().as_u16()
}

async fn ok(
    _req: hyper::Request<hyper::body::Incoming>,
) -> Result<hyper::Response<Full<Bytes>>, Infallible> {
    Ok(hyper::Response::new(Full::new(Bytes::from_static(b"ok"))))
}

/// Cleartext HTTP/2 server (one connection); reports the first 24 bytes it received.
async fn h2c_server() -> (SocketAddr, oneshot::Receiver<Vec<u8>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let (tx, rx) = oneshot::channel();
    tokio::spawn(async move {
        let (tcp, _) = listener.accept().await.unwrap();
        let mut buf = vec![0; PREFACE.len()];
        let mut seen = 0;
        loop {
            let n = tcp.peek(&mut buf).await.unwrap();
            if n == buf.len() || n == seen {
                break;
            }
            seen = n;
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        let _ = tx.send(buf);
        let _ = hyper::server::conn::http2::Builder::new(TokioExecutor::new())
            .serve_connection(TokioIo::new(tcp), hyper::service::service_fn(ok))
            .await;
    });
    (addr, rx)
}

/// HTTPS/2 server (one connection); reports the ALPN protocols the client offered.
async fn tls_h2_server(config: Arc<ServerConfig>) -> (SocketAddr, oneshot::Receiver<Vec<Vec<u8>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let (tx, rx) = oneshot::channel();
    tokio::spawn(async move {
        let (tcp, _) = listener.accept().await.unwrap();
        let start = tokio_rustls::LazyConfigAcceptor::new(rustls::server::Acceptor::default(), tcp)
            .await
            .unwrap();
        let offered = (start.client_hello().alpn())
            .map(|protocols| protocols.map(<[u8]>::to_vec).collect())
            .unwrap_or_default();
        let _ = tx.send(offered);
        let Ok(tls) = start.into_stream(config).await else {
            return;
        };
        let _ = hyper::server::conn::http2::Builder::new(TokioExecutor::new())
            .serve_connection(TokioIo::new(tls), hyper::service::service_fn(ok))
            .await;
    });
    (addr, rx)
}

fn trusting(ca_path: std::path::PathBuf) -> SendOptions {
    SendOptions {
        extra_roots: vec![ca_path],
        ..SendOptions::default()
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac04_a_c_g_cleartext_schemes_send_h2_preface_without_tls() {
    for scheme in ["grpc", "http"] {
        let (addr, first_bytes) = h2c_server().await;
        let url = format!("{scheme}://{addr}/");
        let mut conn = connect(&url, &settings(None), &SendOptions::default())
            .await
            .unwrap_or_else(|e| panic!("{scheme}: {}", e.code()));
        assert_eq!(first_bytes.await.unwrap(), PREFACE, "{scheme}");
        assert_eq!(conn.tls_info, None, "{scheme}");
        assert_eq!(conn.timing.tls, 0, "{scheme}");
        assert!(conn.timing.connect > 0, "{scheme}");
        assert_eq!(get_status(&mut conn, &format!("http://{addr}/")).await, 200);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac04_b_c_g_tls_schemes_offer_only_h2_with_verification() {
    let pki = pki();
    let (_dir, ca) = ca_file(&pki.ca_pem);
    let config = acceptor(&pki, &[b"h2"]).config().clone();
    for scheme in ["grpcs", "https"] {
        let (addr, offered) = tls_h2_server(config.clone()).await;
        let url = format!("{scheme}://localhost:{}/", addr.port());
        let mut conn = connect(&url, &settings(None), &trusting(ca.clone()))
            .await
            .unwrap_or_else(|e| panic!("{scheme}: {}", e.code()));
        assert_eq!(offered.await.unwrap(), vec![b"h2".to_vec()], "{scheme}");
        let tls = conn.tls_info.clone().expect("tls info");
        assert_eq!(tls.alpn.as_deref(), Some("h2"), "{scheme}");
        assert!(conn.timing.connect > 0, "{scheme}");
        assert!(conn.timing.tls > 0, "{scheme}");
        let status = get_status(&mut conn, &format!("https://localhost:{}/", addr.port())).await;
        assert_eq!(status, 200);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac04_c_url_without_port_uses_80_or_443() {
    let (proxy, log) = http_proxy().await;
    for url in ["grpc://127.0.0.1/", "grpcs://127.0.0.1/"] {
        let (settings, opts) = (settings(Some(proxy)), SendOptions::default());
        let attempt = connect(url, &settings, &opts);
        let _ = tokio::time::timeout(Duration::from_secs(5), attempt).await;
    }
    assert_eq!(
        log.first_lines(),
        vec![
            "CONNECT 127.0.0.1:80 HTTP/1.1".to_owned(),
            "CONNECT 127.0.0.1:443 HTTP/1.1".to_owned(),
        ]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac04_d_http_proxy_tunnels_every_scheme_with_connect() {
    let pki = pki();
    let (_dir, ca) = ca_file(&pki.ca_pem);
    let config = acceptor(&pki, &[b"h2"]).config().clone();
    for scheme in ["grpc", "grpcs", "http"] {
        let (proxy, log) = http_proxy().await;
        let addr = if scheme == "grpcs" {
            tls_h2_server(config.clone()).await.0
        } else {
            h2c_server().await.0
        };
        let url = format!("{scheme}://{addr}/");
        connect(&url, &settings(Some(proxy)), &trusting(ca.clone()))
            .await
            .unwrap_or_else(|e| panic!("{scheme}: {}", e.code()));
        assert_eq!(
            log.first_lines(),
            vec![format!("CONNECT {addr} HTTP/1.1")],
            "{scheme}"
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac04_e_tls_server_without_h2_is_h2_required() {
    let pki = pki();
    let (_dir, ca) = ca_file(&pki.ca_pem);
    let addr = tls_server(acceptor(&pki, &[b"http/1.1"]), OK_EMPTY).await;
    let url = format!("grpcs://localhost:{}/", addr.port());
    let err = connect(&url, &settings(None), &trusting(ca))
        .await
        .err()
        .expect("http/1.1-only server must fail");
    assert_eq!(err.code(), "grpc.h2_required");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac04_f_untrusted_self_signed_cert_is_a_tls_error() {
    let addr = tls_server(tls_acceptor(&[b"h2"], None), OK_EMPTY).await;
    let url = format!("grpcs://localhost:{}/", addr.port());
    let err = connect(&url, &settings(None), &SendOptions::default())
        .await
        .err()
        .expect("untrusted cert must fail");
    assert_eq!(err.code(), "http.tls");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac04_h_cancel_while_connecting_is_cancelled_within_a_second() {
    // Accepted by the kernel backlog, never by the server: the TLS handshake hangs.
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = Url::parse(&format!("grpcs://{}/", listener.local_addr().unwrap())).unwrap();
    let cancel = CancellationToken::new();
    let trigger = cancel.clone();
    let cancelled_at = tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(200)).await;
        trigger.cancel();
        Instant::now()
    });
    let settings = settings(None);
    let opts = SendOptions::default();
    let result = h2_connect::<Full<Bytes>>(&url, &settings, &opts, cancel).await;
    let returned_at = Instant::now();
    let err = result.err().expect("cancelled connect must fail");
    assert_eq!(err.code(), "http.cancelled");
    let cancelled_at = cancelled_at.await.unwrap();
    assert!(returned_at.duration_since(cancelled_at) <= Duration::from_secs(1));
    drop(listener);
}
