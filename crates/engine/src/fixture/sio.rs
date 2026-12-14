//! A Socket.IO (Engine.IO 4) test server.

use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::handshake::server::ErrorResponse;
use tokio_tungstenite::tungstenite::http::StatusCode;

use super::{Record, RecordedHandshake, Server, Ws};

#[derive(Debug, Clone)]
pub struct SioOptions {
    pub tls: bool,
    pub ping_interval_ms: u64,
    pub ping_timeout_ms: u64,
    pub max_payload: u64,
    /// Never sends ping packets.
    pub silent_ping: bool,
    /// Answers the upgrade with HTTP 400.
    pub refuse_ws: bool,
    /// Sends `0nope` as the open packet.
    pub bad_open: bool,
}

impl Default for SioOptions {
    fn default() -> Self {
        SioOptions {
            tls: false,
            ping_interval_ms: 300,
            ping_timeout_ms: 200,
            max_payload: 1_000_000,
            silent_ping: false,
            refuse_ws: false,
            bad_open: false,
        }
    }
}

pub struct SioFixture {
    pub addr: SocketAddr,
    /// The CA of the server certificate when `tls` is on.
    pub ca_pem: Option<String>,
    server: Server,
}

impl SioFixture {
    /// `http(s)://127.0.0.1|localhost:<port><ns>`.
    pub fn url(&self, ns: &str) -> String {
        format!("{}{ns}", self.server.origin())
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

    /// Accepts connections again on the same port.
    pub fn restart(&self) {
        self.server.restart();
    }
}

struct State {
    options: SioOptions,
    record: Arc<Record>,
    /// Engine.IO sessions opened.
    engines: AtomicU64,
    /// Successful namespace CONNECTs over every connection.
    connects: AtomicU64,
}

pub fn spawn(options: SioOptions) -> SioFixture {
    let refuse = options.refuse_ws;
    let tls = options.tls;
    let record = Arc::new(Record::default());
    let state = Arc::new(State {
        options,
        record: record.clone(),
        engines: AtomicU64::new(0),
        connects: AtomicU64::new(0),
    });
    let server = Server::spawn(
        "sio-fixture",
        tls,
        record,
        Box::new(move |_, resp| match refuse {
            true => {
                let mut err = ErrorResponse::new(Some("websocket refused".to_owned()));
                *err.status_mut() = StatusCode::BAD_REQUEST;
                Err(err)
            }
            false => Ok(resp),
        }),
        Box::new(move |ws, _| Box::pin(connection(state.clone(), ws))),
    );
    SioFixture {
        addr: server.addr,
        ca_pem: server.ca_pem.clone(),
        server,
    }
}

/// `""` for the main namespace, `"/<ns>,"` otherwise.
fn prefix(ns: &str) -> String {
    match ns {
        "/" => String::new(),
        ns => format!("{ns},"),
    }
}

/// Splits `[/<ns>,]<rest>` after the packet type.
fn split_ns(packet: &str) -> (&str, &str) {
    match packet.strip_prefix('/') {
        Some(_) => match packet.find(',') {
            Some(i) => (&packet[..i], &packet[i + 1..]),
            None => (packet, ""),
        },
        None => ("/", packet),
    }
}

async fn connection(state: Arc<State>, mut ws: Ws) {
    let o = &state.options;
    let n = state.engines.fetch_add(1, Ordering::SeqCst) + 1;
    let open = match o.bad_open {
        true => "0nope".to_owned(),
        false => format!(
            "0{}",
            json!({
                "sid": format!("e-{n}"),
                "upgrades": [],
                "pingInterval": o.ping_interval_ms,
                "pingTimeout": o.ping_timeout_ms,
                "maxPayload": o.max_payload,
            })
        ),
    };
    if ws.send(Message::text(open)).await.is_err() {
        return;
    }
    let mut ping = tokio::time::interval(Duration::from_millis(o.ping_interval_ms.max(1)));
    let mut pinging = false;
    loop {
        let msg = tokio::select! {
            msg = ws.next() => msg,
            _ = ping.tick(), if pinging => {
                if ws.send(Message::text("2")).await.is_err() {
                    return;
                }
                continue;
            }
        };
        let text = match msg {
            Some(Ok(Message::Text(text))) => text,
            Some(Ok(Message::Close(frame))) => {
                state.record.close(frame.as_ref());
                return;
            }
            Some(Ok(_)) => continue,
            Some(Err(_)) | None => return,
        };
        state.record.frame(&text);
        let mut out = Vec::new();
        if let Some(packet) = text.strip_prefix("40") {
            if connect(&state, packet, &mut out) && !o.silent_ping && !pinging {
                pinging = true;
                ping.reset();
            }
        } else if let Some(packet) = text.strip_prefix("42") {
            event(packet, &mut out);
        }
        for msg in out {
            if ws.send(msg).await.is_err() {
                return;
            }
        }
    }
}

/// Answers a CONNECT packet; true when the namespace is joined.
fn connect(state: &State, packet: &str, out: &mut Vec<Message>) -> bool {
    let (ns, auth) = split_ns(packet);
    let p = prefix(ns);
    let auth: Value = serde_json::from_str(auth).unwrap_or(Value::Null);
    let refused = if auth["token"] == "bad" {
        Some("invalid token")
    } else if ns == "/private" {
        Some("not authorized")
    } else {
        None
    };
    match refused {
        Some(message) => {
            out.push(Message::text(format!(
                "44{p}{}",
                json!({ "message": message })
            )));
            false
        }
        None => {
            let k = state.connects.fetch_add(1, Ordering::SeqCst) + 1;
            out.push(Message::text(format!(
                "40{p}{}",
                json!({ "sid": format!("s-{k}") })
            )));
            true
        }
    }
}

/// Answers an EVENT packet `[/<ns>,][<ack id>]["name", ...args]`.
fn event(packet: &str, out: &mut Vec<Message>) {
    let (ns, rest) = split_ns(packet);
    let p = prefix(ns);
    let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
    let (ack, data) = rest.split_at(digits);
    let Ok(Value::Array(args)) = serde_json::from_str::<Value>(data) else {
        return;
    };
    match args.first().and_then(Value::as_str) {
        Some("join") => {
            let room = args.get(1).cloned().unwrap_or(Value::Null);
            if !ack.is_empty() {
                out.push(Message::text(format!("43{p}{ack}{}", json!(["ok", room]))));
            }
            out.push(Message::text(format!(
                "42{p}{}",
                json!(["notify", { "room": room, "n": 1 }])
            )));
        }
        Some("file") => {
            out.push(Message::text(format!(
                "451-{p}{}",
                json!(["file", { "_placeholder": true, "num": 0 }])
            )));
            out.push(Message::binary(vec![1u8, 2, 3]));
        }
        Some("ask") => out.push(Message::text(format!("42{p}7{}", json!(["ask", "q"])))),
        Some("bye") => out.push(Message::text(format!("41{p}"))),
        Some("garbage") => out.push(Message::text("4zz")),
        _ => {}
    }
}
