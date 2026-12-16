//! A graphql-ws (graphql-transport-ws and legacy graphql-ws) test server.

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio::sync::mpsc;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::http::HeaderValue;
use tokio_tungstenite::tungstenite::protocol::CloseFrame;
use tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode;

use super::{Record, RecordedHandshake, Server, Ws};

const LEGACY: &str = "graphql-ws";

#[derive(Debug, Clone)]
pub struct GqlOptions {
    pub tls: bool,
    /// Subprotocols the server accepts, in its order of preference.
    pub accept: Vec<&'static str>,
    /// Never sends `connection_ack`.
    pub no_ack: bool,
    /// Sends `{"type":"ping"}` right after `connection_ack`.
    pub server_ping: bool,
}

impl Default for GqlOptions {
    fn default() -> Self {
        GqlOptions {
            tls: false,
            accept: vec!["graphql-transport-ws", LEGACY],
            no_ack: false,
            server_ping: false,
        }
    }
}

pub struct GqlFixture {
    pub addr: SocketAddr,
    /// The CA of the server certificate when `tls` is on.
    pub ca_pem: Option<String>,
    server: Server,
}

impl GqlFixture {
    /// `http(s)://127.0.0.1|localhost:<port>/graphql`.
    pub fn url(&self) -> String {
        format!("{}/graphql", self.server.origin())
    }

    pub fn handshakes(&self) -> Vec<RecordedHandshake> {
        self.server.handshakes()
    }

    /// Text frames the clients sent, in order.
    pub fn frames(&self) -> Vec<String> {
        self.server.frames()
    }

    /// Close frames the clients sent: code and reason.
    pub fn closes(&self) -> Vec<(u16, String)> {
        self.server.closes()
    }

    /// Closes every connection and refuses new ones.
    pub fn kill(&self) {
        self.server.kill();
    }
}

pub fn spawn(options: GqlOptions) -> GqlFixture {
    let record = Arc::new(Record::default());
    let options = Arc::new(options);
    let accept = options.clone();
    let session = options.clone();
    let session_record = record.clone();
    let server = Server::spawn(
        "graphql-ws-fixture",
        options.tls,
        record,
        Box::new(move |handshake, mut resp| {
            let chosen = accept
                .accept
                .iter()
                .find(|p| handshake.offered.iter().any(|o| o == *p));
            if let Some(p) = chosen {
                resp.headers_mut()
                    .insert("sec-websocket-protocol", HeaderValue::from_static(p));
            }
            Ok(resp)
        }),
        Box::new(move |ws, protocol| {
            let legacy = protocol.as_deref() == Some(LEGACY);
            Box::pin(connection(
                session.clone(),
                session_record.clone(),
                ws,
                legacy,
            ))
        }),
    );
    GqlFixture {
        addr: server.addr,
        ca_pem: server.ca_pem.clone(),
        server,
    }
}

async fn connection(options: Arc<GqlOptions>, record: Arc<Record>, mut ws: Ws, legacy: bool) {
    let (tx, mut rx) = mpsc::unbounded_channel::<Message>();
    loop {
        let msg = tokio::select! {
            msg = ws.next() => msg,
            Some(out) = rx.recv() => {
                if ws.send(out).await.is_err() {
                    return;
                }
                continue;
            }
        };
        let text = match msg {
            Some(Ok(Message::Text(text))) => text,
            Some(Ok(Message::Close(frame))) => {
                record.close(frame.as_ref());
                return;
            }
            Some(Ok(_)) => continue,
            Some(Err(_)) | None => return,
        };
        record.frame(&text);
        let Ok(frame) = serde_json::from_str::<Value>(&text) else {
            continue;
        };
        let send = |v: Value| {
            let _ = tx.send(Message::text(v.to_string()));
        };
        match (frame["type"].as_str(), legacy) {
            (Some("connection_init"), false) => {
                if frame["payload"]["token"] == "bad" {
                    let _ = tx.send(Message::Close(Some(CloseFrame {
                        code: CloseCode::Library(4403),
                        reason: "Forbidden".into(),
                    })));
                } else if !options.no_ack {
                    send(json!({ "type": "connection_ack" }));
                    if options.server_ping {
                        send(json!({ "type": "ping" }));
                    }
                }
            }
            (Some("connection_init"), true) => {
                if frame["payload"]["token"] == "bad" {
                    send(
                        json!({ "type": "connection_error", "payload": { "message": "Forbidden" } }),
                    );
                } else if !options.no_ack {
                    send(json!({ "type": "connection_ack" }));
                    send(json!({ "type": "ka" }));
                }
            }
            (Some("ping"), false) => send(json!({ "type": "pong" })),
            (Some("subscribe"), false) | (Some("start"), true) => {
                operation(&frame, legacy, tx.clone());
            }
            _ => {}
        }
    }
}

/// Answers `subscribe` / `start` by the operation named in the query.
fn operation(frame: &Value, legacy: bool, tx: mpsc::UnboundedSender<Message>) {
    let id = frame["id"].clone();
    let query = frame["payload"]["query"].as_str().unwrap_or_default();
    let data = if legacy { "data" } else { "next" };
    let price = |i: u64| {
        json!({
            "id": id,
            "type": data,
            "payload": { "data": { "price": { "value": 100 + i, "at": format!("t{i}") } } },
        })
    };
    let send = move |v: Value| {
        let _ = tx.send(Message::text(v.to_string()));
    };
    if query.contains("OnPrice") {
        let frames: Vec<Value> = (1..=3).map(price).collect();
        tokio::spawn(async move {
            for (i, frame) in frames.into_iter().enumerate() {
                if i > 0 {
                    tokio::time::sleep(Duration::from_millis(50)).await;
                }
                send(frame);
            }
        });
    } else if query.contains("Once") {
        send(price(1));
        send(json!({ "id": id, "type": "complete" }));
    } else if query.contains("Boom") {
        let payload = match legacy {
            true => json!({ "message": "boom" }),
            false => json!([{ "message": "boom" }]),
        };
        send(json!({ "id": id, "type": "error", "payload": payload }));
    }
}
