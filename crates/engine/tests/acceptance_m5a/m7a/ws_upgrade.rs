//! AC-07: the WebSocket opening handshake of `sendrook_http::connect_upgrade`.

use std::sync::Arc;
use std::time::{Duration, Instant};

use futures_util::{SinkExt, StreamExt};
use sendrook_engine::CancellationToken;
use sendrook_http::{CookieJar, SendOptions, Upgraded, connect_upgrade};
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::protocol::Role;

use super::support::*;

fn chat(port: u16) -> sendrook_model::ResolvedRequest {
    resolved(
        "GET",
        &format!("ws://127.0.0.1:{port}/ws/chat?room=ops"),
        &[("X-Trace", "t1"), ("Sec-WebSocket-Protocol", "chat.v2")],
    )
}

async fn upgrade(
    req: &sendrook_model::ResolvedRequest,
    opts: &SendOptions,
) -> Result<Upgraded, sendrook_http::HttpError> {
    connect_upgrade(req, opts, CancellationToken::new()).await
}

fn ok(r: Result<Upgraded, sendrook_http::HttpError>) -> Upgraded {
    match r {
        Ok(u) => u,
        Err(e) => panic!("handshake failed: {} {:?}", e.code(), e.args()),
    }
}

async fn client(up: Upgraded) -> WebSocketStream<Box<dyn sendrook_http::Io>> {
    WebSocketStream::from_partially_read(up.io, up.leftover.to_vec(), Role::Client, None).await
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_a_chat_handshake_101_and_sent_request() {
    let srv = ws_server().await;
    let up = ok(upgrade(&chat(srv.port), &SendOptions::default()).await);
    assert_eq!(up.head.status, 101);
    assert_eq!(up.sent.method, "GET");
    assert!(
        up.sent.url.ends_with("/ws/chat?room=ops"),
        "{}",
        up.sent.url
    );
    assert_eq!(sent_values(&up.sent, "X-Trace"), ["t1"]);
    let hit = &srv.on("/ws/chat")[0];
    assert_eq!(
        hit.head.lines().next().unwrap(),
        "GET /ws/chat?room=ops HTTP/1.1"
    );
    let sent_names: Vec<&str> = up.sent.headers.iter().map(|h| h.name.as_str()).collect();
    let wire_names: Vec<&str> = hit.headers.iter().map(|(k, _)| k.as_str()).collect();
    assert_eq!(sent_names, wire_names);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_b_user_headers_in_order_and_rfc6455_headers() {
    let srv = ws_server().await;
    ok(upgrade(&chat(srv.port), &SendOptions::default()).await);
    let hit = &srv.on("/ws/chat")[0];
    let trace = hit.header_pos("X-Trace").expect("X-Trace as typed");
    let proto = hit
        .header_pos("Sec-WebSocket-Protocol")
        .expect("Sec-WebSocket-Protocol as typed");
    assert!(trace < proto, "{:?}", hit.headers);
    assert_eq!(hit.header("Upgrade").as_deref(), Some("websocket"));
    assert_eq!(hit.header("Connection").as_deref(), Some("Upgrade"));
    assert_eq!(hit.header("Sec-WebSocket-Version").as_deref(), Some("13"));
    let key = hit.header("Sec-WebSocket-Key").unwrap();
    assert_eq!(key.len(), 24, "{key}");
    assert!(key.ends_with("=="), "{key}");
    assert!(
        key[..22]
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '+' || c == '/'),
        "{key}"
    );
    assert!(hit.header("Sec-WebSocket-Extensions").is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_c_refused_handshakes() {
    let srv = ws_server().await;
    let at = |path: &str| {
        resolved(
            "GET",
            &format!("ws://127.0.0.1:{}{path}", srv.port),
            &[("Sec-WebSocket-Protocol", "chat.v2")],
        )
    };
    let opts = SendOptions::default();
    for (path, status) in [("/ws/404", "404"), ("/ws/302", "302"), ("/ws/401", "401")] {
        let (code, args) = http_err(upgrade(&at(path), &opts).await);
        assert_eq!(code, "ws.handshake_failed", "{path}");
        assert_eq!(
            args.get("status").map(String::as_str),
            Some(status),
            "{path}"
        );
    }
    assert_eq!(srv.on("/ws/chat").len(), 0, "a redirect was followed");
    assert_eq!(srv.on("/ws/401").len(), 1, "Digest was retried");
    let (code, _) = http_err(upgrade(&at("/ws/bad-accept"), &opts).await);
    assert_eq!(code, "ws.accept_invalid");
    let (code, args) = http_err(upgrade(&at("/ws/bad-proto"), &opts).await);
    assert_eq!(code, "ws.subprotocol_invalid");
    assert_eq!(args.get("protocol").map(String::as_str), Some("x.v9"));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_d_frame_after_the_head_is_in_leftover() {
    let srv = ws_server().await;
    let req = resolved("GET", &format!("ws://127.0.0.1:{}/ws/greet", srv.port), &[]);
    let up = ok(upgrade(&req, &SendOptions::default()).await);
    assert!(
        up.leftover.windows(5).any(|w| w == b"hello"),
        "{:?}",
        up.leftover
    );
    let mut ws = client(up).await;
    let msg = tokio::time::timeout(WAIT, ws.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    assert_eq!(msg, Message::text("hello"));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_e_wss_offers_http11_only_even_after_an_https_send() {
    let tls = tls_material();
    let srv = wss_server(&tls).await;
    let opts = SendOptions {
        extra_roots: vec![tls.ca_file.clone()],
        ..SendOptions::default()
    };
    let https = resolved("GET", &format!("https://localhost:{}/", srv.port), &[]);
    let sent = sendrook_http::send(&https, &opts, CancellationToken::new()).await;
    assert!(sent.is_ok(), "{:?}", sent.err().map(|e| e.code()));

    let req = resolved(
        "GET",
        &format!("wss://localhost:{}/ws/chat", srv.port),
        &[("Sec-WebSocket-Protocol", "chat.v2")],
    );
    let up = ok(upgrade(&req, &opts).await);
    assert_eq!(up.head.status, 101);
    assert!(up.tls_info.is_some());
    assert_eq!(srv.alpn().last().unwrap(), &vec!["http/1.1".to_string()]);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_f_http_proxy_tunnels_ws_with_connect() {
    let srv = ws_server().await;
    let proxy = connect_proxy().await;
    let opts = SendOptions {
        proxy: Some(Arc::new(FixedProxy(url::Url::parse(&proxy.url).unwrap()))),
        ..SendOptions::default()
    };
    let up = ok(upgrade(&chat(srv.port), &opts).await);
    assert_eq!(up.head.status, 101);
    assert_eq!(
        proxy.lines(),
        [format!("CONNECT 127.0.0.1:{} HTTP/1.1", srv.port)]
    );
    assert_eq!(srv.on("/ws/chat").len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_g_cookie_jar_maps_ws_to_http_and_wss_to_https() {
    let tls = tls_material();
    let plain = ws_server().await;
    let secure = wss_server(&tls).await;
    let jar = Arc::new(CookieJar::new());
    jar.store(
        &url::Url::parse("http://127.0.0.1/").unwrap(),
        &["sid=1; Path=/".to_string()],
    );
    jar.store(
        &url::Url::parse("https://127.0.0.1/").unwrap(),
        &["sec=2; Path=/; Secure".to_string()],
    );
    let opts = SendOptions {
        extra_roots: vec![tls.ca_file.clone()],
        cookies: Some(jar.clone()),
        ..SendOptions::default()
    };
    ok(upgrade(
        &resolved(
            "GET",
            &format!("ws://127.0.0.1:{}/ws/chat", plain.port),
            &[],
        ),
        &opts,
    )
    .await);
    let cookie = plain.on("/ws/chat")[0].header("Cookie").unwrap_or_default();
    assert!(cookie.contains("sid=1"), "{cookie}");
    assert!(!cookie.contains("sec=2"), "{cookie}");

    ok(upgrade(
        &resolved(
            "GET",
            &format!("wss://127.0.0.1:{}/ws/chat", secure.port),
            &[],
        ),
        &opts,
    )
    .await);
    let cookie = secure.on("/ws/chat")[0]
        .header("Cookie")
        .unwrap_or_default();
    assert!(cookie.contains("sec=2"), "{cookie}");

    // `Set-Cookie` of the 101 goes into the jar.
    ok(upgrade(
        &resolved(
            "GET",
            &format!("ws://127.0.0.1:{}/ws/cookie", plain.port),
            &[],
        ),
        &opts,
    )
    .await);
    let value = jar
        .header_value(&url::Url::parse(&format!("http://127.0.0.1:{}/", plain.port)).unwrap())
        .unwrap_or_default();
    assert!(value.contains("ws=1"), "{value}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_h_timeout_bounds_only_connect_and_handshake() {
    let srv = ws_server().await;
    let mut req = chat(srv.port);
    req.settings.timeout_ms = 500;
    let up = ok(upgrade(&req, &SendOptions::default()).await);
    tokio::time::sleep(Duration::from_millis(700)).await;
    let mut ws = client(up).await;
    ws.send(Message::text("still here")).await.unwrap();
    let echo = tokio::time::timeout(WAIT, ws.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    assert_eq!(echo, Message::text("still here"));

    let mut hang = resolved("GET", &format!("ws://127.0.0.1:{}/ws/hang", srv.port), &[]);
    hang.settings.timeout_ms = 500;
    let (code, _) = http_err(upgrade(&hang, &SendOptions::default()).await);
    assert_eq!(code, "http.timeout");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_i_cancel_while_waiting_for_the_head() {
    let srv = ws_server().await;
    let req = resolved("GET", &format!("ws://127.0.0.1:{}/ws/hang", srv.port), &[]);
    let cancel = CancellationToken::new();
    let c = cancel.clone();
    let fired = Arc::new(std::sync::Mutex::new(None::<Instant>));
    let f = fired.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(300)).await;
        *f.lock().unwrap() = Some(Instant::now());
        c.cancel();
    });
    let r = tokio::time::timeout(WAIT, connect_upgrade(&req, &SendOptions::default(), cancel))
        .await
        .expect("cancel did not end the handshake");
    let done = Instant::now();
    let (code, _) = http_err(r);
    assert_eq!(code, "http.cancelled");
    let fired = fired.lock().unwrap().unwrap();
    assert!(done.duration_since(fired) <= CANCEL_MAX);
}
