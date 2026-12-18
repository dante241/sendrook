//! Tests of the fixture servers.

use std::collections::VecDeque;
use std::sync::Arc;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, ServerName};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::time::timeout;
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::protocol::CloseFrame;
use tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode;

use super::Io;
use super::ai::{FakeFormat, FakeProvider, FakeReply, FakeScript};
use super::graphql_ws::{self, GqlOptions};
use super::sio::{self, SioOptions};

type Client = WebSocketStream<Box<dyn Io>>;

const WAIT: Duration = Duration::from_secs(5);
const SIO_PATH: &str = "/socket.io/?EIO=4&transport=websocket";

async fn ws_connect(
    addr: std::net::SocketAddr,
    path: &str,
    offer: Option<&str>,
) -> Result<(Client, Option<String>), tokio_tungstenite::tungstenite::Error> {
    let mut req = format!("ws://127.0.0.1:{}{path}", addr.port())
        .into_client_request()
        .unwrap();
    if let Some(offer) = offer {
        req.headers_mut()
            .insert("sec-websocket-protocol", offer.parse().unwrap());
    }
    let tcp = TcpStream::connect(addr).await?;
    let io: Box<dyn Io> = Box::new(tcp);
    let (ws, resp) = tokio_tungstenite::client_async(req, io).await?;
    let protocol = resp
        .headers()
        .get("sec-websocket-protocol")
        .map(|v| v.to_str().unwrap().to_owned());
    Ok((ws, protocol))
}

async fn next(ws: &mut Client) -> Option<Message> {
    match timeout(WAIT, ws.next()).await.expect("frame within 5 s") {
        Some(Ok(msg)) => Some(msg),
        _ => None,
    }
}

/// The next text frame, skipping Engine.IO pings.
async fn text(ws: &mut Client) -> String {
    loop {
        match next(ws).await.expect("open connection") {
            Message::Text(t) if t.as_str() == "2" => continue,
            Message::Text(t) => return t.to_string(),
            other => panic!("expected a text frame, got {other:?}"),
        }
    }
}

async fn send(ws: &mut Client, text: &str) {
    ws.send(Message::text(text)).await.unwrap();
}

fn parse(text: &str) -> Value {
    serde_json::from_str(text).unwrap()
}

#[tokio::test]
async fn sio_open_connect_and_events() {
    let fx = sio::spawn(SioOptions::default());
    assert_eq!(
        fx.url("/admin"),
        format!("http://127.0.0.1:{}/admin", fx.addr.port())
    );
    let (mut ws, _) = ws_connect(fx.addr, SIO_PATH, None).await.unwrap();

    let open = text(&mut ws).await;
    assert_eq!(
        parse(open.strip_prefix('0').unwrap()),
        json!({"sid": "e-1", "upgrades": [], "pingInterval": 300, "pingTimeout": 200, "maxPayload": 1_000_000})
    );

    send(&mut ws, r#"40{"token":"bad"}"#).await;
    assert_eq!(text(&mut ws).await, r#"44{"message":"invalid token"}"#);
    send(&mut ws, "40/private,").await;
    assert_eq!(
        text(&mut ws).await,
        r#"44/private,{"message":"not authorized"}"#
    );
    send(&mut ws, r#"40/admin,{"token":"k"}"#).await;
    assert_eq!(text(&mut ws).await, r#"40/admin,{"sid":"s-1"}"#);
    send(&mut ws, "40").await;
    assert_eq!(text(&mut ws).await, r#"40{"sid":"s-2"}"#);

    send(&mut ws, r#"42/admin,1["join","ops"]"#).await;
    assert_eq!(text(&mut ws).await, r#"43/admin,1["ok","ops"]"#);
    let notify = text(&mut ws).await;
    let (head, body) = notify.split_at("42/admin,".len());
    assert_eq!(head, "42/admin,");
    assert_eq!(parse(body), json!(["notify", {"room": "ops", "n": 1}]));
    send(&mut ws, r#"42["join","lobby"]"#).await;
    assert_eq!(
        parse(text(&mut ws).await.strip_prefix("42").unwrap()),
        json!(["notify", {"room": "lobby", "n": 1}])
    );

    send(&mut ws, r#"42/admin,["file"]"#).await;
    let file = text(&mut ws).await;
    let body = file.strip_prefix("451-/admin,").unwrap();
    assert_eq!(
        parse(body),
        json!(["file", {"_placeholder": true, "num": 0}])
    );
    assert_eq!(next(&mut ws).await, Some(Message::binary(vec![1u8, 2, 3])));

    send(&mut ws, r#"42/admin,["ask"]"#).await;
    assert_eq!(text(&mut ws).await, r#"42/admin,7["ask","q"]"#);
    send(&mut ws, r#"42/admin,["garbage"]"#).await;
    assert_eq!(text(&mut ws).await, "4zz");
    send(&mut ws, r#"42/admin,["bye"]"#).await;
    assert_eq!(text(&mut ws).await, "41/admin,");

    // `slow` gets no answer; a ping comes within one interval after it.
    send(&mut ws, r#"42/admin,2["slow"]"#).await;
    assert_eq!(next(&mut ws).await, Some(Message::text("2")));
    send(&mut ws, "3").await;

    ws.close(Some(CloseFrame {
        code: CloseCode::Normal,
        reason: "done".into(),
    }))
    .await
    .unwrap();
    while next(&mut ws).await.is_some() {}

    assert_eq!(fx.closes(), vec![(1000, "done".to_owned())]);
    let frames = fx.frames();
    assert_eq!(
        frames.first().map(String::as_str),
        Some(r#"40{"token":"bad"}"#)
    );
    assert_eq!(frames.last().map(String::as_str), Some("3"));
    let handshakes = fx.handshakes();
    assert_eq!(handshakes.len(), 1);
    assert_eq!(handshakes[0].path_and_query, SIO_PATH);
    assert!(
        handshakes[0]
            .headers
            .iter()
            .any(|(k, _)| k == "sec-websocket-key")
    );
    assert!(handshakes[0].offered.is_empty());
}

#[tokio::test]
async fn sio_bad_open_refused_upgrade_and_silent_ping() {
    let fx = sio::spawn(SioOptions {
        bad_open: true,
        ..SioOptions::default()
    });
    let (mut ws, _) = ws_connect(fx.addr, SIO_PATH, None).await.unwrap();
    assert_eq!(text(&mut ws).await, "0nope");

    let fx = sio::spawn(SioOptions {
        refuse_ws: true,
        ..SioOptions::default()
    });
    match ws_connect(fx.addr, SIO_PATH, None).await {
        Err(tokio_tungstenite::tungstenite::Error::Http(resp)) => {
            assert_eq!(resp.status().as_u16(), 400);
        }
        other => panic!("expected HTTP 400, got {:?}", other.map(|_| ())),
    }

    let fx = sio::spawn(SioOptions {
        ping_interval_ms: 50,
        silent_ping: true,
        ..SioOptions::default()
    });
    let (mut ws, _) = ws_connect(fx.addr, SIO_PATH, None).await.unwrap();
    text(&mut ws).await;
    send(&mut ws, "40").await;
    assert_eq!(text(&mut ws).await, r#"40{"sid":"s-1"}"#);
    assert!(
        timeout(Duration::from_millis(300), ws.next())
            .await
            .is_err()
    );
}

#[tokio::test]
async fn sio_kill_then_restart_on_the_same_port() {
    let fx = sio::spawn(SioOptions::default());
    let (mut ws, _) = ws_connect(fx.addr, SIO_PATH, None).await.unwrap();
    text(&mut ws).await;

    fx.kill();
    assert_eq!(
        timeout(Duration::from_secs(1), async {
            while let Some(Ok(_)) = ws.next().await {}
        })
        .await,
        Ok(())
    );
    assert!(TcpStream::connect(fx.addr).await.is_err());

    fx.restart();
    let (mut ws, _) = ws_connect(fx.addr, SIO_PATH, None).await.unwrap();
    assert!(text(&mut ws).await.starts_with(r#"0{"sid":"e-2""#));
}

fn tls_connector(ca_pem: &str) -> tokio_rustls::TlsConnector {
    let mut roots = rustls::RootCertStore::empty();
    roots
        .add(CertificateDer::from_pem_slice(ca_pem.as_bytes()).unwrap())
        .unwrap();
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let config = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_root_certificates(roots)
        .with_no_client_auth();
    tokio_rustls::TlsConnector::from(Arc::new(config))
}

#[tokio::test]
async fn sio_tls_serves_localhost() {
    let fx = sio::spawn(SioOptions {
        tls: true,
        ..SioOptions::default()
    });
    let port = fx.addr.port();
    assert_eq!(fx.url("/admin"), format!("https://localhost:{port}/admin"));
    let tcp = TcpStream::connect(fx.addr).await.unwrap();
    let tls = tls_connector(fx.ca_pem.as_deref().unwrap())
        .connect(ServerName::try_from("localhost").unwrap(), tcp)
        .await
        .unwrap();
    let io: Box<dyn Io> = Box::new(tls);
    let req = format!("wss://localhost:{port}{SIO_PATH}")
        .into_client_request()
        .unwrap();
    let (mut ws, _) = tokio_tungstenite::client_async(req, io).await.unwrap();
    assert!(text(&mut ws).await.starts_with(r#"0{"sid":"e-1""#));
}

const BOTH: &str = "graphql-transport-ws, graphql-ws";

#[tokio::test]
async fn gql_transport_ws_subscriptions() {
    let fx = graphql_ws::spawn(GqlOptions::default());
    assert_eq!(
        fx.url(),
        format!("http://127.0.0.1:{}/graphql", fx.addr.port())
    );
    let (mut ws, protocol) = ws_connect(fx.addr, "/graphql", Some(BOTH)).await.unwrap();
    assert_eq!(protocol.as_deref(), Some("graphql-transport-ws"));

    send(
        &mut ws,
        r#"{"type":"connection_init","payload":{"token":"k"}}"#,
    )
    .await;
    assert_eq!(
        parse(&text(&mut ws).await),
        json!({"type": "connection_ack"})
    );
    send(&mut ws, r#"{"type":"ping"}"#).await;
    assert_eq!(parse(&text(&mut ws).await), json!({"type": "pong"}));

    let sub = |id: &str, query: &str| {
        json!({"id": id, "type": "subscribe", "payload": {"query": query}}).to_string()
    };
    send(
        &mut ws,
        &sub("1", "subscription OnPrice { price { value at } }"),
    )
    .await;
    for i in 1..=3u64 {
        assert_eq!(
            parse(&text(&mut ws).await),
            json!({"id": "1", "type": "next", "payload": {"data": {"price": {"value": 100 + i, "at": format!("t{i}")}}}})
        );
    }
    send(&mut ws, &sub("2", "subscription Once { price { value } }")).await;
    assert_eq!(
        parse(&text(&mut ws).await),
        json!({"id": "2", "type": "next", "payload": {"data": {"price": {"value": 101, "at": "t1"}}}})
    );
    assert_eq!(
        parse(&text(&mut ws).await),
        json!({"id": "2", "type": "complete"})
    );
    send(&mut ws, &sub("3", "subscription Boom { x }")).await;
    assert_eq!(
        parse(&text(&mut ws).await),
        json!({"id": "3", "type": "error", "payload": [{"message": "boom"}]})
    );

    let handshakes = fx.handshakes();
    assert_eq!(handshakes[0].path_and_query, "/graphql");
    assert_eq!(
        handshakes[0].offered,
        vec!["graphql-transport-ws", "graphql-ws"]
    );
    assert_eq!(
        fx.frames()[0],
        r#"{"type":"connection_init","payload":{"token":"k"}}"#
    );
}

#[tokio::test]
async fn gql_transport_ws_bad_token_server_ping_and_no_ack() {
    let fx = graphql_ws::spawn(GqlOptions::default());
    let (mut ws, _) = ws_connect(fx.addr, "/graphql", Some(BOTH)).await.unwrap();
    send(
        &mut ws,
        r#"{"type":"connection_init","payload":{"token":"bad"}}"#,
    )
    .await;
    match next(&mut ws).await {
        Some(Message::Close(Some(frame))) => {
            assert_eq!(u16::from(frame.code), 4403);
            assert_eq!(frame.reason.as_str(), "Forbidden");
        }
        other => panic!("expected close 4403, got {other:?}"),
    }

    let fx = graphql_ws::spawn(GqlOptions {
        server_ping: true,
        ..GqlOptions::default()
    });
    let (mut ws, _) = ws_connect(fx.addr, "/graphql", Some(BOTH)).await.unwrap();
    send(&mut ws, r#"{"type":"connection_init"}"#).await;
    assert_eq!(
        parse(&text(&mut ws).await),
        json!({"type": "connection_ack"})
    );
    assert_eq!(parse(&text(&mut ws).await), json!({"type": "ping"}));

    let fx = graphql_ws::spawn(GqlOptions {
        no_ack: true,
        ..GqlOptions::default()
    });
    let (mut ws, _) = ws_connect(fx.addr, "/graphql", Some(BOTH)).await.unwrap();
    send(&mut ws, r#"{"type":"connection_init"}"#).await;
    assert!(
        timeout(Duration::from_millis(300), ws.next())
            .await
            .is_err()
    );
}

#[tokio::test]
async fn gql_legacy_graphql_ws() {
    let fx = graphql_ws::spawn(GqlOptions::default());
    let (mut ws, protocol) = ws_connect(fx.addr, "/graphql", Some("graphql-ws"))
        .await
        .unwrap();
    assert_eq!(protocol.as_deref(), Some("graphql-ws"));
    send(&mut ws, r#"{"type":"connection_init","payload":{}}"#).await;
    assert_eq!(
        parse(&text(&mut ws).await),
        json!({"type": "connection_ack"})
    );
    assert_eq!(parse(&text(&mut ws).await), json!({"type": "ka"}));

    let start = |id: &str, query: &str| {
        json!({"id": id, "type": "start", "payload": {"query": query}}).to_string()
    };
    send(
        &mut ws,
        &start("1", "subscription OnPrice { price { value at } }"),
    )
    .await;
    for i in 1..=3u64 {
        assert_eq!(
            parse(&text(&mut ws).await),
            json!({"id": "1", "type": "data", "payload": {"data": {"price": {"value": 100 + i, "at": format!("t{i}")}}}})
        );
    }
    send(
        &mut ws,
        &start("2", "subscription Once { price { value } }"),
    )
    .await;
    assert_eq!(parse(&text(&mut ws).await)["type"], "data");
    assert_eq!(
        parse(&text(&mut ws).await),
        json!({"id": "2", "type": "complete"})
    );
    send(&mut ws, &start("3", "subscription Boom { x }")).await;
    assert_eq!(
        parse(&text(&mut ws).await),
        json!({"id": "3", "type": "error", "payload": {"message": "boom"}})
    );

    let (mut ws, _) = ws_connect(fx.addr, "/graphql", Some("graphql-ws"))
        .await
        .unwrap();
    send(
        &mut ws,
        r#"{"type":"connection_init","payload":{"token":"bad"}}"#,
    )
    .await;
    assert_eq!(
        parse(&text(&mut ws).await),
        json!({"type": "connection_error", "payload": {"message": "Forbidden"}})
    );
}

#[tokio::test]
async fn gql_server_preference_and_empty_accept() {
    let fx = graphql_ws::spawn(GqlOptions {
        accept: vec!["graphql-ws", "graphql-transport-ws"],
        ..GqlOptions::default()
    });
    let (_, protocol) = ws_connect(fx.addr, "/graphql", Some(BOTH)).await.unwrap();
    assert_eq!(protocol.as_deref(), Some("graphql-ws"));

    let fx = graphql_ws::spawn(GqlOptions {
        accept: vec![],
        ..GqlOptions::default()
    });
    let mut tcp = TcpStream::connect(fx.addr).await.unwrap();
    tcp.write_all(
        format!(
            "GET /graphql HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
             Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n\
             Sec-WebSocket-Protocol: {BOTH}\r\n\r\n",
            fx.addr.port()
        )
        .as_bytes(),
    )
    .await
    .unwrap();
    let mut head = Vec::new();
    while !head.ends_with(b"\r\n\r\n") {
        let mut byte = [0u8];
        timeout(WAIT, tcp.read_exact(&mut byte))
            .await
            .unwrap()
            .unwrap();
        head.push(byte[0]);
    }
    let head = String::from_utf8(head).unwrap().to_ascii_lowercase();
    assert!(head.starts_with("http/1.1 101"), "{head}");
    assert!(!head.contains("sec-websocket-protocol"), "{head}");

    // Without a subprotocol the server speaks graphql-transport-ws.
    let (mut ws, _) = ws_connect(fx.addr, "/graphql", None).await.unwrap();
    send(
        &mut ws,
        r#"{"type":"connection_init","payload":{"token":"bad"}}"#,
    )
    .await;
    assert!(
        matches!(next(&mut ws).await, Some(Message::Close(Some(f))) if u16::from(f.code) == 4403)
    );
}

#[tokio::test]
async fn gql_kill_closes_connections() {
    let fx = graphql_ws::spawn(GqlOptions::default());
    let (mut ws, _) = ws_connect(fx.addr, "/graphql", Some(BOTH)).await.unwrap();
    send(&mut ws, r#"{"type":"connection_init"}"#).await;
    text(&mut ws).await;
    fx.kill();
    assert_eq!(
        timeout(Duration::from_secs(1), async {
            while let Some(Ok(_)) = ws.next().await {}
        })
        .await,
        Ok(())
    );
    assert!(TcpStream::connect(fx.addr).await.is_err());
}

// ---- plugin fixtures ----

#[test]
fn plugin_wasm_fills_the_given_values_then_the_defaults() {
    let wasm = super::plugin_wasm(
        "auth_http",
        &[
            ("__URL__", "http://127.0.0.1:9/token"),
            ("__HOSTS__", r#"["localhost"]"#),
        ],
    );
    assert!(wasm.starts_with(b"\0asm"), "not a wasm module");
    let has = |needle: &[u8]| wasm.windows(needle.len()).any(|w| w == needle);
    assert!(has(br#""url":"http://127.0.0.1:9/token""#));
    assert!(has(br#""hosts":["localhost"]"#));
    assert!(
        !has(b"127.0.0.1\"]"),
        "default hosts used over the given ones"
    );
    let defaults = super::plugin_wasm("auth_vars", &[]);
    let has = |needle: &[u8]| defaults.windows(needle.len()).any(|w| w == needle);
    assert!(has(br#"{"key":"demo.token","value":"t-1"}"#));
    assert!(has(br#"{"key":"api_secret"}"#));
}

#[test]
fn plugin_wasm_compiles_every_fixture() {
    for name in [
        "auth_const",
        "auth_http",
        "auth_vars",
        "fn_const",
        "import_const",
        "theme_only",
        "loop",
        "grow",
        "wasi",
        "bad_ptr",
        "bad_json",
        "fail",
        "trap",
        "no_export",
    ] {
        let wasm = super::plugin_wasm(name, &[("__URL__", "http://127.0.0.1:9/echo")]);
        assert!(wasm.starts_with(b"\0asm"), "{name}");
    }
}

#[test]
#[should_panic(expected = "no value for __URL__")]
fn plugin_wasm_panics_on_a_placeholder_without_value() {
    super::plugin_wasm("auth_http", &[]);
}

// ---- scripted AI fake provider ----

/// One raw HTTP/1.1 POST to the fake; the status and the de-chunked body.
async fn chat_exchange(base: &str, path: &str, body: &str) -> (u16, String) {
    let addr = base.trim_start_matches("http://");
    let addr = addr.split('/').next().unwrap();
    let mut tcp = TcpStream::connect(addr).await.unwrap();
    let head = format!(
        "POST {path} HTTP/1.1\r\nhost: {addr}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
        body.len()
    );
    tcp.write_all(head.as_bytes()).await.unwrap();
    let mut out = Vec::new();
    timeout(WAIT, tcp.read_to_end(&mut out))
        .await
        .expect("fake provider answered in time")
        .unwrap();
    let split = out
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .expect("response head");
    let head = String::from_utf8_lossy(&out[..split]).to_ascii_lowercase();
    let status: u16 = head.split(' ').nth(1).unwrap().parse().unwrap();
    let mut rest = &out[split + 4..];
    let body = if head.contains("transfer-encoding: chunked") {
        let mut body = Vec::new();
        loop {
            let eol = rest.windows(2).position(|w| w == b"\r\n").unwrap();
            let size = std::str::from_utf8(&rest[..eol]).unwrap();
            let size = usize::from_str_radix(size.split(';').next().unwrap().trim(), 16).unwrap();
            rest = &rest[eol + 2..];
            if size == 0 {
                break;
            }
            body.extend_from_slice(&rest[..size]);
            rest = &rest[size + 2..];
        }
        body
    } else {
        rest.to_vec()
    };
    (status, String::from_utf8(body).unwrap())
}

/// `(event name, data JSON)` of every SSE frame; `[DONE]` becomes the string `"[DONE]"`.
fn sse_frames(body: &str) -> Vec<(Option<String>, Value)> {
    body.split("\n\n")
        .filter(|frame| !frame.trim().is_empty())
        .map(|frame| {
            let mut event = None;
            let mut data = String::new();
            for line in frame.lines() {
                if let Some(name) = line.strip_prefix("event:") {
                    event = Some(name.trim().to_string());
                } else if let Some(d) = line.strip_prefix("data:") {
                    data.push_str(d.trim_start());
                }
            }
            let data = if data == "[DONE]" {
                Value::String(data)
            } else {
                parse(&data)
            };
            (event, data)
        })
        .collect()
}

fn ndjson_lines(body: &str) -> Vec<Value> {
    body.lines()
        .filter(|line| !line.trim().is_empty())
        .map(parse)
        .collect()
}

fn script(format: FakeFormat, replies: Vec<FakeReply>) -> FakeScript {
    FakeScript {
        format,
        replies: VecDeque::from(replies),
        ..FakeScript::default()
    }
}

fn call(id: &str, name: &str, args: &str) -> (String, String, String) {
    (id.into(), name.into(), args.into())
}

fn anthropic_text_deltas(frames: &[(Option<String>, Value)]) -> Vec<String> {
    frames
        .iter()
        .filter(|(_, d)| d["type"] == "content_block_delta" && d["delta"]["type"] == "text_delta")
        .map(|(_, d)| d["delta"]["text"].as_str().unwrap().to_string())
        .collect()
}

const ANTHROPIC_CHAT: &str = "/v1/messages";
const OPENAI_CHAT: &str = "/v1/chat/completions";
const OLLAMA_CHAT: &str = "/api/chat";

#[tokio::test]
async fn scripted_anthropic_emits_text_tool_use_then_falls_back_to_deltas() {
    let args = r#"{"workspace":"/w","request_id":"r1"}"#;
    let p = FakeProvider::start(script(
        FakeFormat::Anthropic,
        vec![
            FakeReply::Tools {
                text: "Looking.".into(),
                calls: vec![call("toolu_1", "get_request", args)],
            },
            FakeReply::Tools {
                text: String::new(),
                calls: vec![call("toolu_2", "list_workspaces", "")],
            },
            FakeReply::Text(vec!["A".into(), "B".into()]),
        ],
    ))
    .await;

    // First reply: text block, then one tool_use block.
    let (status, body) = chat_exchange(&p.base_url(), ANTHROPIC_CHAT, r#"{"model":"m"}"#).await;
    assert_eq!(status, 200, "{body}");
    let frames = sse_frames(&body);
    let pos = |pred: &dyn Fn(&Value) -> bool| frames.iter().position(|(_, d)| pred(d));
    let text = pos(&|d| d["delta"]["type"] == "text_delta" && d["delta"]["text"] == "Looking.")
        .expect("text delta");
    let start = pos(&|d| {
        d["type"] == "content_block_start"
            && d["content_block"]["type"] == "tool_use"
            && d["content_block"]["id"] == "toolu_1"
            && d["content_block"]["name"] == "get_request"
    })
    .expect("tool_use start");
    assert_eq!(frames[start].0.as_deref(), Some("content_block_start"));
    let index = frames[start].1["index"].clone();
    let parts: Vec<(usize, String)> = frames
        .iter()
        .enumerate()
        .filter(|(_, (_, d))| d["delta"]["type"] == "input_json_delta")
        .map(|(i, (_, d))| {
            assert_eq!(d["index"], index, "{body}");
            (i, d["delta"]["partial_json"].as_str().unwrap().to_string())
        })
        .collect();
    assert_eq!(parts.len(), 2, "args are sent in 2 parts: {body}");
    assert!(parts.iter().all(|(i, _)| *i > start), "{body}");
    let joined: String = parts.iter().map(|(_, s)| s.as_str()).collect();
    assert_eq!(joined, args);
    let stop = pos(&|d| d["type"] == "content_block_stop" && d["index"] == index)
        .expect("tool block stop");
    let delta = pos(&|d| d["type"] == "message_delta" && d["delta"]["stop_reason"] == "tool_use")
        .expect("message_delta tool_use");
    let end = pos(&|d| d["type"] == "message_stop").expect("message_stop");
    assert!(
        text < start && parts[1].0 < stop && stop < delta && delta < end,
        "{body}"
    );
    assert_eq!(end, frames.len() - 1, "{body}");

    // Second reply: no text block; empty args are one empty part.
    let (status, body) = chat_exchange(&p.base_url(), ANTHROPIC_CHAT, r#"{"model":"m"}"#).await;
    assert_eq!(status, 200, "{body}");
    let frames = sse_frames(&body);
    assert!(anthropic_text_deltas(&frames).is_empty(), "{body}");
    assert!(
        !frames
            .iter()
            .any(|(_, d)| d["content_block"]["type"] == "text"),
        "{body}"
    );
    assert!(
        frames
            .iter()
            .any(|(_, d)| d["content_block"]["type"] == "tool_use"
                && d["content_block"]["id"] == "toolu_2"
                && d["content_block"]["name"] == "list_workspaces"),
        "{body}"
    );
    let parts: Vec<&Value> = frames
        .iter()
        .filter(|(_, d)| d["delta"]["type"] == "input_json_delta")
        .map(|(_, d)| &d["delta"]["partial_json"])
        .collect();
    assert_eq!(parts, vec![&json!("")], "{body}");

    // Third reply: scripted text deltas.
    let (_, body) = chat_exchange(&p.base_url(), ANTHROPIC_CHAT, r#"{"model":"m"}"#).await;
    let frames = sse_frames(&body);
    assert_eq!(anthropic_text_deltas(&frames), ["A", "B"], "{body}");
    assert!(
        frames
            .iter()
            .all(|(_, d)| d["content_block"]["type"] != "tool_use")
    );
    assert_eq!(frames.last().unwrap().1["type"], "message_stop");

    // Replies exhausted: the script's deltas, as before.
    let (_, body) = chat_exchange(&p.base_url(), ANTHROPIC_CHAT, r#"{"model":"m"}"#).await;
    assert_eq!(
        anthropic_text_deltas(&sse_frames(&body)),
        ["Hel", "lo"],
        "{body}"
    );

    assert_eq!(p.requests().len(), 4);
}

#[tokio::test]
async fn scripted_openai_emits_tool_calls_in_index_order() {
    let p = FakeProvider::start(script(
        FakeFormat::OpenAi,
        vec![
            FakeReply::Tools {
                text: String::new(),
                calls: vec![
                    call("call_a", "list_workspaces", "{}"),
                    call("call_b", "list_collections", r#"{"workspace":"/w"}"#),
                ],
            },
            FakeReply::Text(vec!["A".into(), "B".into()]),
        ],
    ))
    .await;
    let (status, body) = chat_exchange(&p.base_url(), OPENAI_CHAT, r#"{"model":"m"}"#).await;
    assert_eq!(status, 200, "{body}");
    let frames = sse_frames(&body);
    assert_eq!(frames.last().unwrap().1, json!("[DONE]"), "{body}");
    // (frame position, tool_calls entry)
    let entries: Vec<(usize, &Value)> = frames
        .iter()
        .enumerate()
        .flat_map(|(i, (_, d))| {
            d["choices"][0]["delta"]["tool_calls"]
                .as_array()
                .into_iter()
                .flatten()
                .map(move |e| (i, e))
        })
        .collect();
    let mut first_seen = Vec::new();
    for (index, id, name, args) in [
        (0, "call_a", "list_workspaces", "{}"),
        (1, "call_b", "list_collections", r#"{"workspace":"/w"}"#),
    ] {
        let mine: Vec<&(usize, &Value)> = entries
            .iter()
            .filter(|(_, e)| e["index"] == index)
            .collect();
        let (head_at, head) = *mine.first().expect("tool call entries");
        assert_eq!(head["id"], id, "{body}");
        assert_eq!(head["function"]["name"], name, "{body}");
        assert_eq!(head["function"]["arguments"], "", "{body}");
        let rest = &mine[1..];
        assert_eq!(rest.len(), 2, "args are sent in 2 parts: {body}");
        let joined: String = rest
            .iter()
            .map(|(_, e)| e["function"]["arguments"].as_str().unwrap())
            .collect();
        assert_eq!(joined, args);
        first_seen.push(*head_at);
    }
    assert!(first_seen[0] < first_seen[1], "{body}");
    let finish = frames
        .iter()
        .position(|(_, d)| d["choices"][0]["finish_reason"] == "tool_calls")
        .expect("finish_reason tool_calls");
    assert!(entries.iter().all(|(i, _)| *i < finish), "{body}");

    let (_, body) = chat_exchange(&p.base_url(), OPENAI_CHAT, r#"{"model":"m"}"#).await;
    let frames = sse_frames(&body);
    let text: Vec<&str> = frames
        .iter()
        .filter_map(|(_, d)| d["choices"][0]["delta"]["content"].as_str())
        .collect();
    assert_eq!(text, ["A", "B"], "{body}");
    assert_eq!(frames.last().unwrap().1, json!("[DONE]"));
}

#[tokio::test]
async fn scripted_ollama_emits_one_tool_calls_line_then_done() {
    let p = FakeProvider::start(script(
        FakeFormat::Ollama,
        vec![
            FakeReply::Tools {
                text: String::new(),
                calls: vec![
                    call("x1", "list_workspaces", "{}"),
                    call("x2", "list_collections", r#"{"workspace":"/w"}"#),
                ],
            },
            FakeReply::Text(vec!["A".into(), "B".into()]),
        ],
    ))
    .await;
    let (status, body) = chat_exchange(&p.base_url(), OLLAMA_CHAT, r#"{"model":"m"}"#).await;
    assert_eq!(status, 200, "{body}");
    let lines = ndjson_lines(&body);
    let with_calls: Vec<&Value> = lines
        .iter()
        .filter(|l| l["message"]["tool_calls"].is_array())
        .collect();
    assert_eq!(with_calls.len(), 1, "{body}");
    let calls = with_calls[0]["message"]["tool_calls"].as_array().unwrap();
    assert_eq!(calls.len(), 2, "{body}");
    assert_eq!(calls[0]["function"]["name"], "list_workspaces");
    assert_eq!(calls[0]["function"]["arguments"], json!({}));
    assert_eq!(calls[1]["function"]["name"], "list_collections");
    assert_eq!(
        calls[1]["function"]["arguments"],
        json!({"workspace": "/w"})
    );
    assert!(calls.iter().all(|c| c.get("id").is_none()), "{body}");
    assert_eq!(lines.last().unwrap()["done"], true, "{body}");

    let (_, body) = chat_exchange(&p.base_url(), OLLAMA_CHAT, r#"{"model":"m"}"#).await;
    let lines = ndjson_lines(&body);
    let text: Vec<&str> = lines
        .iter()
        .filter_map(|l| l["message"]["content"].as_str())
        .collect();
    assert_eq!(text, ["A", "B"], "{body}");
    assert_eq!(lines.last().unwrap()["done"], true);
}

/// Sends a plain first request, then `history` as the second; asserts the
/// second is answered `expect`.
async fn second_request(format: FakeFormat, path: &str, history: Value, expect: u16) {
    let p = FakeProvider::start(script(format, Vec::new())).await;
    let first = json!({"model": "m", "messages": [{"role": "user", "content": "Q"}]});
    let (status, body) = chat_exchange(&p.base_url(), path, &first.to_string()).await;
    assert_eq!(status, 200, "{body}");
    let second = json!({
        "model": "m",
        "tools": [{"name": "list_workspaces"}],
        "messages": history,
    });
    let (status, body) = chat_exchange(&p.base_url(), path, &second.to_string()).await;
    assert_eq!(status, expect, "{history} -> {body}");
    if expect == 400 {
        let error = parse(&body);
        let message = error["error"]["message"].as_str().expect("error.message");
        assert!(message.starts_with("invalid tool history: "), "{body}");
    }
    let got = p.requests();
    assert_eq!(got.len(), 2);
    assert_eq!(got[1].body, second.to_string().into_bytes());
}

fn anthropic_assistant(text: &str) -> Value {
    let mut content = Vec::new();
    if text != "-" {
        content.push(json!({"type": "text", "text": text}));
    }
    content
        .push(json!({"type": "tool_use", "id": "toolu_1", "name": "list_workspaces", "input": {}}));
    json!({"role": "assistant", "content": content})
}

fn anthropic_result() -> Value {
    json!({"type": "tool_result", "tool_use_id": "toolu_1", "content": "ok"})
}

#[tokio::test]
async fn scripted_anthropic_history_check() {
    let user = json!({"role": "user", "content": "Q"});
    let q2 = json!({"type": "text", "text": "Q2"});
    let ok = json!([
        user,
        anthropic_assistant("Looking."),
        {"role": "user", "content": [anthropic_result(), q2]},
    ]);
    second_request(FakeFormat::Anthropic, ANTHROPIC_CHAT, ok, 200).await;
    let ok_no_text = json!([
        user,
        anthropic_assistant("-"),
        {"role": "user", "content": [anthropic_result()]},
    ]);
    second_request(FakeFormat::Anthropic, ANTHROPIC_CHAT, ok_no_text, 200).await;

    let missing_result = json!([
        user,
        anthropic_assistant("Looking."),
        {"role": "user", "content": [q2]},
    ]);
    second_request(FakeFormat::Anthropic, ANTHROPIC_CHAT, missing_result, 400).await;
    let result_after_text = json!([
        user,
        anthropic_assistant("Looking."),
        {"role": "user", "content": [q2, anthropic_result()]},
    ]);
    second_request(
        FakeFormat::Anthropic,
        ANTHROPIC_CHAT,
        result_after_text,
        400,
    )
    .await;
    let empty_text = json!([
        user,
        anthropic_assistant(""),
        {"role": "user", "content": [anthropic_result()]},
    ]);
    second_request(FakeFormat::Anthropic, ANTHROPIC_CHAT, empty_text, 400).await;
}

#[tokio::test]
async fn scripted_openai_history_check() {
    let user = json!({"role": "user", "content": "Q"});
    let assistant = |arguments: Value| {
        json!({"role": "assistant", "content": null, "tool_calls": [
            {"id": "call_a", "type": "function", "function": {"name": "list_workspaces", "arguments": arguments}}
        ]})
    };
    let tool = json!({"role": "tool", "tool_call_id": "call_a", "content": "ok"});
    let q2 = json!({"role": "user", "content": "Q2"});
    let ok = json!([user, assistant(json!("{}")), tool, q2]);
    second_request(FakeFormat::OpenAi, OPENAI_CHAT, ok, 200).await;

    let missing_tool = json!([user, assistant(json!("{}")), q2]);
    second_request(FakeFormat::OpenAi, OPENAI_CHAT, missing_tool, 400).await;
    let object_args = json!([user, assistant(json!({})), tool, q2]);
    second_request(FakeFormat::OpenAi, OPENAI_CHAT, object_args, 400).await;
}

#[tokio::test]
async fn scripted_ollama_history_check() {
    let user = json!({"role": "user", "content": "Q"});
    let assistant = json!({"role": "assistant", "content": "", "tool_calls": [
        {"function": {"name": "list_workspaces", "arguments": {}}}
    ]});
    let ok = json!([
        user,
        assistant,
        {"role": "tool", "tool_name": "list_workspaces", "content": "ok"},
    ]);
    second_request(FakeFormat::Ollama, OLLAMA_CHAT, ok, 200).await;

    let missing_name = json!([user, assistant, {"role": "tool", "content": "ok"}]);
    second_request(FakeFormat::Ollama, OLLAMA_CHAT, missing_name, 400).await;
}
