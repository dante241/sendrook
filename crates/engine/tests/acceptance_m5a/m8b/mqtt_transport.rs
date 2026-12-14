//! AC-05.a–j: `sendrook_http::stream_connect` (TCP / TLS byte stream through proxies,
//! CA roots, client certificates, timeout, cancel). AC-09.a–i, k: `Sensors` over TLS,
//! proxies, client certificates and WebSocket.

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use sendrook_engine::CancellationToken;
use sendrook_engine::fixture::mqtt::MqttOptions;
use sendrook_http::{ProxyConfig, ResolvedClientCert, SendOptions, StreamConn, resolver};
use sendrook_model::{EffectiveSettings, HostClientCert, NetworkSettings, ProxyMode};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use url::Url;

use super::support::*;
use crate::support::{Ca, Reply, ca, leaf, proxy, serve, tls_server};

// ---------------------------------------------------------------- stream_connect

fn settings() -> EffectiveSettings {
    EffectiveSettings {
        timeout_ms: 5_000,
        ..EffectiveSettings::default()
    }
}

async fn connect(
    url: &str,
    settings: &EffectiveSettings,
    opts: &SendOptions,
) -> Result<StreamConn, sendrook_http::HttpError> {
    sendrook_http::stream_connect(
        &Url::parse(url).unwrap(),
        settings,
        opts,
        CancellationToken::new(),
    )
    .await
}

/// A TCP listener counting accepted connections and echoing the first bytes back.
struct Plain {
    port: u16,
    accepted: Arc<Mutex<usize>>,
}

async fn plain_on(addr: &str) -> Plain {
    let listener = TcpListener::bind(addr).await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let accepted: Arc<Mutex<usize>> = Arc::default();
    let count = accepted.clone();
    tokio::spawn(async move {
        while let Ok((mut tcp, _)) = listener.accept().await {
            *count.lock().unwrap() += 1;
            tokio::spawn(async move {
                let mut buf = [0u8; 64];
                if let Ok(n) = tcp.read(&mut buf).await {
                    let _ = tcp.write_all(&buf[..n]).await;
                }
                tokio::time::sleep(Duration::from_secs(5)).await;
            });
        }
    });
    Plain { port, accepted }
}

async fn plain() -> Plain {
    plain_on("127.0.0.1:0").await
}

/// Waits until `p` accepted `n` connections, then checks it accepted no more.
async fn accepted(p: &Plain, n: usize) {
    let count = || *p.accepted.lock().unwrap();
    eventually(|| count() >= n, "accepted connections").await;
    assert_eq!(count(), n);
}

/// A CONNECT proxy that records each request line and tunnels every target to `to`.
struct Tunnel {
    url: String,
    lines: Arc<Mutex<Vec<String>>>,
}

async fn tunnel(to: SocketAddr) -> Tunnel {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let lines: Arc<Mutex<Vec<String>>> = Arc::default();
    let rec = lines.clone();
    tokio::spawn(async move {
        while let Ok((mut tcp, _)) = listener.accept().await {
            let rec = rec.clone();
            tokio::spawn(async move {
                let mut head = Vec::new();
                let mut byte = [0u8; 1];
                while !head.ends_with(b"\r\n\r\n") {
                    if tcp.read_exact(&mut byte).await.is_err() {
                        return;
                    }
                    head.push(byte[0]);
                }
                let text = String::from_utf8_lossy(&head).into_owned();
                rec.lock()
                    .unwrap()
                    .push(text.lines().next().unwrap_or("").to_string());
                let Ok(mut up) = tokio::net::TcpStream::connect(to).await else {
                    return;
                };
                if tcp
                    .write_all(b"HTTP/1.1 200 Connection established\r\n\r\n")
                    .await
                    .is_ok()
                {
                    let _ = tokio::io::copy_bidirectional(&mut tcp, &mut up).await;
                }
            });
        }
    });
    Tunnel {
        url: format!("http://127.0.0.1:{port}"),
        lines,
    }
}

/// A TLS listener (`localhost` / `127.0.0.1` leaf of `ca`) recording the ALPN list of
/// every ClientHello.
async fn alpn_server(ca: &Ca) -> (u16, Arc<Mutex<Vec<Vec<String>>>>) {
    let l = leaf(ca, &["localhost", "127.0.0.1"], false);
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let config = Arc::new(
        rustls::ServerConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(
                vec![l.der.clone()],
                rustls::pki_types::PrivateKeyDer::Pkcs8(l.key_der.clone().into()),
            )
            .unwrap(),
    );
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let seen: Arc<Mutex<Vec<Vec<String>>>> = Arc::default();
    let rec = seen.clone();
    tokio::spawn(async move {
        while let Ok((tcp, _)) = listener.accept().await {
            let (rec, config) = (rec.clone(), config.clone());
            tokio::spawn(async move {
                let acceptor =
                    tokio_rustls::LazyConfigAcceptor::new(rustls::server::Acceptor::default(), tcp);
                let Ok(start) = acceptor.await else { return };
                let offered = start
                    .client_hello()
                    .alpn()
                    .map(|l| l.map(|p| String::from_utf8_lossy(p).into_owned()).collect())
                    .unwrap_or_default();
                rec.lock().unwrap().push(offered);
                if let Ok(_stream) = start.into_stream(config).await {
                    tokio::time::sleep(Duration::from_secs(5)).await;
                }
            });
        }
    });
    (port, seen)
}

fn pem_file(dir: &tempfile::TempDir, name: &str, pem: &str) -> PathBuf {
    let p = dir.path().join(name);
    std::fs::write(&p, pem).unwrap();
    p
}

fn manual(proxy_url: &str, no_proxy: &str) -> Option<Arc<dyn sendrook_http::ProxyResolver>> {
    Some(resolver(ProxyConfig {
        mode: ProxyMode::Manual,
        proxy_url: Some(proxy_url.into()),
        no_proxy: no_proxy.into(),
        ..ProxyConfig::default()
    }))
}

fn connect_targets(p: &crate::support::Proxy) -> Vec<String> {
    p.log()
        .iter()
        .filter(|h| h.method == "CONNECT")
        .map(|h| h.target.clone())
        .collect()
}

fn code(e: &sendrook_http::HttpError) -> &'static str {
    e.code()
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05_a_tcp_origin_and_default_ports() {
    let srv = plain().await;
    let conn = connect(
        &format!("mqtt://127.0.0.1:{}", srv.port),
        &settings(),
        &SendOptions::default(),
    )
    .await
    .unwrap();
    accepted(&srv, 1).await;
    assert_eq!(conn.origin.scheme(), "mqtt");
    assert_eq!(conn.origin.host_str(), Some("127.0.0.1"));
    assert_eq!(conn.origin.port(), Some(srv.port));

    // Default ports seen through a tunnel that leads to a local listener.
    let t = tunnel(SocketAddr::from(([127, 0, 0, 1], srv.port))).await;
    let mut s = settings();
    s.proxy = Some(t.url.clone());
    let conn = connect("mqtt://localhost", &s, &SendOptions::default())
        .await
        .unwrap();
    assert_eq!(conn.origin.port(), Some(1883));
    assert_eq!(conn.origin.host_str(), Some("localhost"));

    let c = ca("ac05a CA");
    let (tls_port, _) = alpn_server(&c).await;
    let dir = tempfile::tempdir().unwrap();
    let opts = SendOptions {
        extra_roots: vec![pem_file(&dir, "ca.pem", &c.pem)],
        ..SendOptions::default()
    };
    let t = tunnel(SocketAddr::from(([127, 0, 0, 1], tls_port))).await;
    s.proxy = Some(t.url.clone());
    let conn = connect("mqtts://localhost", &s, &opts).await.unwrap();
    assert_eq!(conn.origin.scheme(), "mqtts");
    assert_eq!(conn.origin.port(), Some(8883));
    let lines = t.lines.lock().unwrap().clone();
    assert_eq!(lines, ["CONNECT localhost:8883 HTTP/1.1"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05_b_idn_host_and_ipv6() {
    let srv = plain().await;
    let t = tunnel(SocketAddr::from(([127, 0, 0, 1], srv.port))).await;
    let mut s = settings();
    s.proxy = Some(t.url.clone());
    let conn = connect("mqtt://bücher.example:1999", &s, &SendOptions::default())
        .await
        .unwrap();
    assert_eq!(conn.origin.host_str(), Some("xn--bcher-kva.example"));

    let v6 = plain_on("[::1]:0").await;
    let conn = connect(
        &format!("mqtt://[::1]:{}", v6.port),
        &settings(),
        &SendOptions::default(),
    )
    .await
    .unwrap();
    accepted(&v6, 1).await;
    assert_eq!(conn.origin.port(), Some(v6.port));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05_c_userinfo_dropped_from_origin_and_errors() {
    let srv = plain().await;
    let conn = connect(
        &format!("mqtt://u:pw@127.0.0.1:{}", srv.port),
        &settings(),
        &SendOptions::default(),
    )
    .await
    .unwrap();
    assert!(!conn.origin.as_str().contains("u:pw"), "{}", conn.origin);
    assert_eq!(conn.origin.username(), "");
    assert_eq!(conn.origin.password(), None);

    let dead = {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        l.local_addr().unwrap().port()
    };
    let err = connect(
        &format!("mqtt://u:pw@127.0.0.1:{dead}"),
        &settings(),
        &SendOptions::default(),
    )
    .await
    .err()
    .expect("refused connection");
    let text = format!("{err} {err:?}");
    assert!(!text.contains("pw"), "{text}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05_d_request_proxy_gets_connect_for_mqtt_and_mqtts() {
    let srv = plain().await;
    let px = proxy(None);
    let mut s = settings();
    s.proxy = Some(px.url.clone());
    let mut conn = connect(
        &format!("mqtt://127.0.0.1:{}", srv.port),
        &s,
        &SendOptions::default(),
    )
    .await
    .unwrap();
    conn.io.write_all(b"ping").await.unwrap();
    let mut buf = [0u8; 4];
    conn.io.read_exact(&mut buf).await.unwrap();
    assert_eq!(&buf, b"ping");

    let c = ca("ac05d CA");
    let tls = tls_server(&c, None).await;
    let dir = tempfile::tempdir().unwrap();
    let opts = SendOptions {
        extra_roots: vec![pem_file(&dir, "ca.pem", &c.pem)],
        ..SendOptions::default()
    };
    connect(&format!("mqtts://127.0.0.1:{}", tls.port), &s, &opts)
        .await
        .unwrap();
    assert_eq!(
        connect_targets(&px),
        [
            format!("127.0.0.1:{}", srv.port),
            format!("127.0.0.1:{}", tls.port)
        ]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05_e_no_proxy_connects_directly() {
    let srv = plain().await;
    let px = proxy(None);
    let opts = SendOptions {
        proxy: manual(&px.url, "127.0.0.1"),
        ..SendOptions::default()
    };
    connect(
        &format!("mqtt://127.0.0.1:{}", srv.port),
        &settings(),
        &opts,
    )
    .await
    .unwrap();
    assert_eq!(px.count(), 0);
    accepted(&srv, 1).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05_f_tls_without_alpn_needs_the_ca_unless_verify_off() {
    let c = ca("ac05f CA");
    let (port, alpn) = alpn_server(&c).await;
    let url = format!("mqtts://localhost:{port}");
    let dir = tempfile::tempdir().unwrap();
    let trusted = SendOptions {
        extra_roots: vec![pem_file(&dir, "ca.pem", &c.pem)],
        ..SendOptions::default()
    };
    let conn = connect(&url, &settings(), &trusted).await.unwrap();
    assert!(conn.tls_info.is_some());
    assert_eq!(alpn.lock().unwrap().clone(), [Vec::<String>::new()]);

    let err = connect(&url, &settings(), &SendOptions::default())
        .await
        .err()
        .expect("unknown CA");
    assert_eq!(code(&err), "http.tls");

    let mut off = settings();
    off.verify_tls = false;
    connect(&url, &off, &SendOptions::default()).await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05_g_client_cert_for_localhost_presented() {
    let server_ca = ca("ac05g server CA");
    let client_ca = ca("ac05g client CA");
    let srv = tls_server(&server_ca, Some(&client_ca)).await;
    let dir = tempfile::tempdir().unwrap();
    let l = leaf(&client_ca, &["mqtt-client"], true);
    let opts = SendOptions {
        extra_roots: vec![pem_file(&dir, "ca.pem", &server_ca.pem)],
        client_certs: vec![ResolvedClientCert {
            host: "localhost".into(),
            cert_path: pem_file(&dir, "c.crt", &l.cert_pem),
            key_path: Some(pem_file(&dir, "c.key", &l.key_pem)),
            passphrase: None,
        }],
        ..SendOptions::default()
    };
    connect(
        &format!("mqtts://localhost:{}", srv.port),
        &settings(),
        &opts,
    )
    .await
    .unwrap();
    eventually(|| !srv.presented().is_empty(), "handshake recorded").await;
    assert_eq!(srv.presented(), [true]);
}

/// A listener that accepts and never answers.
async fn silent() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        let mut held = vec![];
        while let Ok((tcp, _)) = listener.accept().await {
            held.push(tcp);
        }
    });
    port
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05_h_timeout_and_cancel() {
    let port = silent().await;
    let url = Url::parse(&format!("mqtts://localhost:{port}")).unwrap();
    let mut s = settings();
    s.timeout_ms = 300;
    let started = Instant::now();
    let err =
        sendrook_http::stream_connect(&url, &s, &SendOptions::default(), CancellationToken::new())
            .await
            .err()
            .expect("timeout");
    assert_eq!(code(&err), "http.timeout");
    assert!(started.elapsed() < Duration::from_secs(3));

    let cancel = CancellationToken::new();
    let c2 = cancel.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(100)).await;
        c2.cancel();
    });
    let started = Instant::now();
    let err = sendrook_http::stream_connect(&url, &settings(), &SendOptions::default(), cancel)
        .await
        .err()
        .expect("cancelled");
    assert_eq!(code(&err), "http.cancelled");
    assert!(started.elapsed() <= Duration::from_millis(100) + CANCEL_MAX);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05_i_other_scheme_is_invalid_url() {
    let err = connect("ftp://h", &settings(), &SendOptions::default())
        .await
        .err()
        .expect("ftp");
    assert_eq!(code(&err), "http.invalid_url");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05_j_manual_and_pac_resolvers_get_connect() {
    let srv = plain().await;
    let c = ca("ac05j CA");
    let tls = tls_server(&c, None).await;
    let dir = tempfile::tempdir().unwrap();
    let roots = vec![pem_file(&dir, "ca.pem", &c.pem)];
    let plain_url = format!("mqtt://127.0.0.1:{}", srv.port);
    let tls_url = format!("mqtts://127.0.0.1:{}", tls.port);
    let want = [
        format!("127.0.0.1:{}", srv.port),
        format!("127.0.0.1:{}", tls.port),
    ];

    let px = proxy(None);
    let opts = SendOptions {
        proxy: manual(&px.url, ""),
        extra_roots: roots.clone(),
        ..SendOptions::default()
    };
    connect(&plain_url, &settings(), &opts).await.unwrap();
    connect(&tls_url, &settings(), &opts).await.unwrap();
    assert_eq!(connect_targets(&px), want);

    // The PAC proxies only the http(s) form of the URL; anything else goes direct.
    let px = proxy(None);
    let pac = format!(
        r#"function FindProxyForURL(u, h) {{ if (u == "http://127.0.0.1:{}/" || u == "https://127.0.0.1:{}/") return "PROXY 127.0.0.1:{}"; return "DIRECT"; }}"#,
        srv.port, tls.port, px.port
    );
    let pac_srv = serve(move |_| {
        Reply::new(200, pac.clone()).header("Content-Type", "application/x-ns-proxy-autoconfig")
    });
    let opts = SendOptions {
        proxy: Some(resolver(ProxyConfig {
            mode: ProxyMode::Pac,
            pac_url: Some(format!("{}/proxy.pac", pac_srv.base)),
            ..ProxyConfig::default()
        })),
        extra_roots: roots,
        ..SendOptions::default()
    };
    connect(&plain_url, &settings(), &opts).await.unwrap();
    connect(&tls_url, &settings(), &opts).await.unwrap();
    assert_eq!(connect_targets(&px), want);
}

// ---------------------------------------------------------------- Sensors

fn tls() -> MqttOptions {
    MqttOptions {
        tls: true,
        ..MqttOptions::default()
    }
}

fn ws() -> MqttOptions {
    MqttOptions {
        ws: true,
        ..MqttOptions::default()
    }
}

async fn set_proxy(fx: &Fx, id: sendrook_model::Id, url: &str) {
    fx.settings(id, |s| s.proxy = Some(url.into())).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn ac09_a_mqtts_with_the_ca_opens() {
    let fx = with_broker(tls()).await;
    assert!(fx.mqtt.url().starts_with("mqtts://localhost:"));
    let (_live, hs) = fx.open("t", fx.ids.sensors).await;
    assert!(hs.tls.is_some());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac09_b_unknown_ca_is_http_tls() {
    let fx = fx_full(
        Setup {
            trust_ca: false,
            ..Setup::broker(tls())
        },
        |_, _| {},
    )
    .await;
    let (code, _) = err_of(open_live(&fx.engine, "t", fx.ids.sensors).await);
    assert_eq!(code, "http.tls");
    assert!(fx.packets("CONNECT").is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac09_c_request_proxy_gets_connect() {
    let fx = with_broker(tls()).await;
    let px = proxy(None);
    set_proxy(&fx, fx.ids.sensors, &px.url).await;
    let _ = fx.open("t", fx.ids.sensors).await;
    assert_eq!(
        connect_targets(&px),
        [format!("localhost:{}", fx.mqtt.addr.port())]
    );

    let fx = super::support::fx().await;
    let px = proxy(None);
    set_proxy(&fx, fx.ids.sensors, &px.url).await;
    let _ = fx.open("t", fx.ids.sensors).await;
    assert_eq!(
        connect_targets(&px),
        [format!("127.0.0.1:{}", fx.mqtt.addr.port())]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac09_d_no_proxy_localhost_goes_direct() {
    let px = proxy(None);
    let fx = fx_full(
        Setup {
            network: Some(NetworkSettings {
                proxy_mode: ProxyMode::Manual,
                proxy_url: Some(px.url.clone()),
                no_proxy: "localhost".into(),
                ..NetworkSettings::default()
            }),
            ..Setup::broker(tls())
        },
        |_, _| {},
    )
    .await;
    let _ = fx.open("t", fx.ids.sensors).await;
    assert_eq!(px.count(), 0, "{:?}", px.log());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac09_e_client_cert_for_localhost_reaches_the_broker() {
    let client_ca = ca("ac09e client CA");
    let l = leaf(&client_ca, &["mqtt-client"], true);
    let dir = tempfile::tempdir().unwrap();
    let cert = pem_file(&dir, "c.crt", &l.cert_pem);
    let key = pem_file(&dir, "c.key", &l.key_pem);
    let fx = fx_full(
        Setup {
            network: Some(NetworkSettings {
                client_certs: vec![HostClientCert {
                    host: "localhost".into(),
                    cert_path: cert.display().to_string(),
                    key_path: Some(key.display().to_string()),
                    extra: Default::default(),
                }],
                ..NetworkSettings::default()
            }),
            ..Setup::broker(tls())
        },
        |_, _| {},
    )
    .await;
    let _ = fx.open("t", fx.ids.sensors).await;
    assert_eq!(fx.mqtt.client_certs(), ["mqtt-client"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac09_f_websocket_handshake_offers_mqtt() {
    let fx = with_broker(ws()).await;
    let (_live, hs) = fx.open("t", fx.ids.sensors_ws).await;
    let shakes = fx.mqtt.handshakes();
    assert_eq!(shakes[0].path_and_query, "/mqtt");
    assert_eq!(shakes[0].offered, ["mqtt"]);
    assert_eq!(hs.status, 101);
    assert_eq!(hs.subprotocol.as_deref(), Some("mqtt"));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac09_g_websocket_carries_binary_frames_only() {
    let fx = with_broker(ws()).await;
    let (mut live, _) = fx.open("t", fx.ids.sensors_ws).await;
    live.handle
        .publish(publish("sensors/led", "on", 1, false))
        .await
        .unwrap();
    live.message(row(
        sendrook_model::MessageDir::Received,
        sendrook_model::MessageKind::Ack,
        "PUBACK",
    ))
    .await;
    assert!(!fx.packets("PUBLISH").is_empty());
    assert_eq!(fx.mqtt.text_frames(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac09_h_websocket_login_in_connect_not_in_headers() {
    let fx = with_broker(ws()).await;
    let _ = fx.open("t", fx.ids.sensors_ws).await;
    let c = &fx.packets("CONNECT")[0];
    assert_eq!(c.username.as_deref(), Some("sensor"));
    assert_eq!(c.password.as_deref(), Some(BROKER_PASS));
    assert!(values(&fx.mqtt.handshakes()[0].headers, "authorization").is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac09_i_wss_through_the_proxy() {
    let fx = with_broker(MqttOptions {
        tls: true,
        ws: true,
        ..MqttOptions::default()
    })
    .await;
    assert!(fx.mqtt.url().starts_with("wss://localhost:"));
    let px = proxy(None);
    set_proxy(&fx, fx.ids.sensors_ws, &px.url).await;
    let _ = fx.open("t", fx.ids.sensors_ws).await;
    assert_eq!(
        connect_targets(&px),
        [format!("localhost:{}", fx.mqtt.addr.port())]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac09_k_manual_proxy_of_the_settings() {
    let px = proxy(None);
    let fx = fx_full(
        Setup {
            network: Some(NetworkSettings {
                proxy_mode: ProxyMode::Manual,
                proxy_url: Some(px.url.clone()),
                ..NetworkSettings::default()
            }),
            ..Setup::default()
        },
        |_, _| {},
    )
    .await;
    let _ = fx.open("t", fx.ids.sensors).await;
    assert_eq!(
        connect_targets(&px),
        [format!("127.0.0.1:{}", fx.mqtt.addr.port())]
    );
}
