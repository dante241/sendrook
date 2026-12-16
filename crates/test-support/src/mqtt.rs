//! MQTT broker for tests: v3.1.1 and v5 over TCP, TLS or WebSocket.
//!
//! Like [`super::Server`] it runs on its own thread and runtime and listens on
//! `127.0.0.1`. It records every decoded client packet, keeps a retained store and
//! the subscriptions of every client id it has seen, routes publishes, and publishes
//! a client's will when its connection ends without DISCONNECT. `kill` closes every
//! connection and refuses new ones; `restart` listens again on the same port with
//! both stores kept.

use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, mpsc};

use futures_util::{SinkExt, StreamExt};
use rumqttc::mqttbytes::{matches, v4};
use rumqttc::v5::mqttbytes::v5;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::runtime::Handle;
use tokio::sync::{mpsc as channel, oneshot};
use tokio::task::JoinHandle;
use tokio_rustls::TlsAcceptor;
use tokio_rustls::rustls;
use tokio_rustls::rustls::pki_types::{CertificateDer, UnixTime};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::handshake::server::{ErrorResponse, Request, Response};
use tokio_tungstenite::tungstenite::http::{HeaderValue, StatusCode};
use tokio_util::bytes::{Buf, Bytes, BytesMut};

use super::{Io, RecordedHandshake, Ws, recorded, tls_acceptor};

#[cfg(test)]
mod tests;

/// Topic whose client publishes get no PUBACK / PUBREC.
const SLOW: &str = "sensors/slow";
const MAX_PACKET: usize = 16 * 1024 * 1024;

#[derive(Debug, Clone, Copy, Default)]
pub struct MqttOptions {
    /// TLS with a certificate for `localhost`; client certificates are optional.
    pub tls: bool,
    /// WebSocket on path `/mqtt` with subprotocol `mqtt` instead of raw TCP.
    pub ws: bool,
    /// Answers a v5 CONNECT with `20 02 00 01` and closes.
    pub v311_only: bool,
    /// Answers a v5 CONNECT with `20 03 00 84 00` and closes.
    pub unsupported_v5: bool,
    /// Never answers CONNECT.
    pub no_connack: bool,
    /// Never answers PINGREQ.
    pub no_ping_resp: bool,
    /// v5: the first delivery of a topic carries topic alias 1, later ones only the alias.
    pub alias: bool,
}

/// One decoded client packet, or a will the broker published.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MqttRecord {
    /// 4 (v3.1.1) or 5.
    pub version: u8,
    /// `CONNECT`, `PUBLISH`, `PUBACK`, `PUBREC`, `PUBREL`, `PUBCOMP`, `SUBSCRIBE`,
    /// `UNSUBSCRIBE`, `PINGREQ` or `DISCONNECT`.
    pub packet: String,
    pub client_id: Option<String>,
    pub clean: Option<bool>,
    pub keep_alive: Option<u16>,
    pub username: Option<String>,
    pub password: Option<String>,
    /// Topic, payload, QoS, retain.
    pub will: Option<(String, Vec<u8>, u8, bool)>,
    /// v5 CONNECT: the Session Expiry Interval, in seconds.
    pub session_expiry: Option<u32>,
    pub topic: Option<String>,
    pub payload: Vec<u8>,
    pub qos: Option<u8>,
    pub retain: bool,
    pub dup: bool,
    pub packet_id: Option<u16>,
    /// SUBSCRIBE: filter and requested QoS; UNSUBSCRIBE: filter and 0.
    pub filters: Vec<(String, u8)>,
}

/// What the broker writes to one connection on behalf of someone else.
enum Out {
    Publish {
        topic: String,
        payload: Vec<u8>,
        qos: u8,
        retain: bool,
    },
    Raw(Vec<u8>),
    Disconnect,
}

struct Conn {
    tx: channel::UnboundedSender<Out>,
    version: u8,
    /// Set once CONNACK accepted the client.
    client_id: Option<String>,
    will: Option<MqttRecord>,
    /// v5 with session expiry 0: the session ends with the connection.
    expires: bool,
}

#[derive(Default)]
struct State {
    packets: Vec<MqttRecord>,
    wills: Vec<MqttRecord>,
    handshakes: Vec<RecordedHandshake>,
    client_certs: Vec<String>,
    /// Topic → payload and QoS.
    retained: HashMap<String, (Vec<u8>, u8)>,
    /// Client id → filters and granted QoS.
    sessions: HashMap<String, Vec<(String, u8)>>,
    conns: HashMap<u64, Conn>,
    next_conn: u64,
    assigned: u32,
}

impl State {
    fn retain(&mut self, topic: &str, payload: &[u8], qos: u8) {
        match payload.is_empty() {
            true => self.retained.remove(topic),
            false => self
                .retained
                .insert(topic.to_owned(), (payload.to_vec(), qos)),
        };
    }

    /// Sends a publish to every connection with a matching subscription, once,
    /// at the lower of `qos` and the highest granted QoS.
    fn route(&self, topic: &str, payload: &[u8], qos: u8, retain: bool) {
        for conn in self.conns.values() {
            let Some(id) = &conn.client_id else { continue };
            let granted = self
                .sessions
                .get(id)
                .into_iter()
                .flatten()
                .filter(|(f, _)| matches(topic, f))
                .map(|(_, q)| *q)
                .max();
            if let Some(granted) = granted {
                let _ = conn.tx.send(Out::Publish {
                    topic: topic.to_owned(),
                    payload: payload.to_vec(),
                    qos: qos.min(granted),
                    retain,
                });
            }
        }
    }
}

struct Broker {
    opts: MqttOptions,
    acceptor: Option<TlsAcceptor>,
    state: Mutex<State>,
    text_frames: AtomicUsize,
}

impl Broker {
    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap()
    }
}

/// A running broker. Dropping it stops the runtime.
pub struct MqttFixture {
    pub addr: SocketAddr,
    /// The CA of the server certificate when `tls` is on.
    pub ca_pem: Option<String>,
    broker: Arc<Broker>,
    runtime: Handle,
    accept: Mutex<Option<JoinHandle<()>>>,
    conns: Arc<Mutex<Vec<JoinHandle<()>>>>,
    stop: Option<oneshot::Sender<()>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

/// Starts a broker whose retained store holds `sensors/temp` = `21.5` (QoS 1).
pub fn spawn(opts: MqttOptions) -> MqttFixture {
    let (ca_pem, acceptor) = match opts.tls {
        true => {
            let (pem, base) = tls_acceptor();
            (Some(pem), Some(optional_client_cert(&base)))
        }
        false => (None, None),
    };
    let mut state = State::default();
    state.retain("sensors/temp", b"21.5", 1);
    let (handle_tx, handle_rx) = mpsc::channel();
    let (stop, stopped) = oneshot::channel::<()>();
    let thread = std::thread::Builder::new()
        .name("mqtt-fixture".to_owned())
        .spawn(move || {
            let runtime = tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .enable_all()
                .build()
                .expect("fixture runtime");
            handle_tx.send(runtime.handle().clone()).unwrap();
            runtime.block_on(async move {
                let _ = stopped.await;
            });
        })
        .expect("fixture thread");
    let mut fixture = MqttFixture {
        addr: SocketAddr::from(([127, 0, 0, 1], 0)),
        ca_pem,
        broker: Arc::new(Broker {
            opts,
            acceptor,
            state: Mutex::new(state),
            text_frames: AtomicUsize::new(0),
        }),
        runtime: handle_rx.recv().expect("fixture runtime handle"),
        accept: Mutex::default(),
        conns: Arc::default(),
        stop: Some(stop),
        thread: Some(thread),
    };
    fixture.addr = fixture.listen(fixture.addr);
    fixture
}

impl MqttFixture {
    /// `mqtt://127.0.0.1:<p>`, `mqtts://localhost:<p>`, `ws://127.0.0.1:<p>/mqtt`
    /// or `wss://localhost:<p>/mqtt`: TLS certificates name `localhost`.
    pub fn url(&self) -> String {
        let port = self.addr.port();
        match (self.broker.opts.ws, self.ca_pem.is_some()) {
            (false, false) => format!("mqtt://127.0.0.1:{port}"),
            (false, true) => format!("mqtts://localhost:{port}"),
            (true, false) => format!("ws://127.0.0.1:{port}/mqtt"),
            (true, true) => format!("wss://localhost:{port}/mqtt"),
        }
    }

    /// Every decoded client packet, in order.
    pub fn packets(&self) -> Vec<MqttRecord> {
        self.broker.state().packets.clone()
    }

    /// WebSocket upgrade requests.
    pub fn handshakes(&self) -> Vec<RecordedHandshake> {
        self.broker.state().handshakes.clone()
    }

    /// Common names of the client certificates presented over TLS.
    pub fn client_certs(&self) -> Vec<String> {
        self.broker.state().client_certs.clone()
    }

    /// Wills published because a connection ended without DISCONNECT.
    pub fn wills(&self) -> Vec<MqttRecord> {
        self.broker.state().wills.clone()
    }

    pub fn retained(&self, topic: &str) -> Option<Vec<u8>> {
        self.broker
            .state()
            .retained
            .get(topic)
            .map(|(payload, _)| payload.clone())
    }

    /// Publishes to every matching subscription, as if another client had.
    pub fn publish(&self, topic: &str, payload: &[u8], qos: u8, retain: bool) {
        let mut state = self.broker.state();
        if retain {
            state.retain(topic, payload, qos);
        }
        state.route(topic, payload, qos, retain);
    }

    /// Sends DISCONNECT `e0 00` to every v5 connection and closes every connection.
    pub fn server_disconnect(&self) {
        self.to_all(|| Out::Disconnect);
    }

    /// Writes `bytes` unchanged to every connection.
    pub fn send_raw(&self, bytes: &[u8]) {
        self.to_all(|| Out::Raw(bytes.to_vec()));
    }

    /// WebSocket text frames received (MQTT goes in binary frames).
    pub fn text_frames(&self) -> usize {
        self.broker.text_frames.load(Ordering::SeqCst)
    }

    /// Closes every connection and stops listening, so new connections are refused.
    pub fn kill(&self) {
        let accept = self.accept.lock().unwrap().take();
        let conns = std::mem::take(&mut *self.conns.lock().unwrap());
        self.on_runtime(async move {
            if let Some(accept) = accept {
                accept.abort();
                let _ = accept.await;
            }
            for conn in conns {
                conn.abort();
                let _ = conn.await;
            }
        });
    }

    /// Listens again on the same port after [`MqttFixture::kill`].
    pub fn restart(&self) {
        if self.accept.lock().unwrap().is_none() {
            self.listen(self.addr);
        }
    }

    fn to_all(&self, out: impl Fn() -> Out) {
        for conn in self.broker.state().conns.values() {
            let _ = conn.tx.send(out());
        }
    }

    /// Runs `work` on the fixture runtime and waits for it.
    fn on_runtime<T: Send + 'static>(&self, work: impl Future<Output = T> + Send + 'static) -> T {
        let (tx, rx) = mpsc::channel();
        self.runtime.spawn(async move {
            let _ = tx.send(work.await);
        });
        rx.recv().expect("fixture task")
    }

    /// Binds `addr` and starts accepting; returns the bound address.
    fn listen(&self, addr: SocketAddr) -> SocketAddr {
        let (tx, rx) = oneshot::channel();
        let broker = self.broker.clone();
        let conns = self.conns.clone();
        let task = self.runtime.spawn(async move {
            let listener = TcpListener::bind(addr).await.expect("fixture bind");
            tx.send(listener.local_addr().expect("fixture addr"))
                .unwrap();
            loop {
                let Ok((tcp, _)) = listener.accept().await else {
                    continue;
                };
                let conn = tokio::spawn(serve(broker.clone(), tcp));
                let mut conns = conns.lock().unwrap();
                conns.retain(|c| !c.is_finished());
                conns.push(conn);
            }
        });
        let bound = self.on_runtime(async move { rx.await.expect("fixture listening") });
        *self.accept.lock().unwrap() = Some(task);
        bound
    }
}

impl Drop for MqttFixture {
    fn drop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

async fn serve(broker: Arc<Broker>, tcp: TcpStream) {
    let io: Box<dyn Io> = match &broker.acceptor {
        Some(acceptor) => match acceptor.accept(tcp).await {
            Ok(tls) => {
                let cn = tls
                    .get_ref()
                    .1
                    .peer_certificates()
                    .and_then(|certs| certs.first())
                    .and_then(|cert| common_name(cert));
                if let Some(cn) = cn {
                    broker.state().client_certs.push(cn);
                }
                Box::new(tls)
            }
            Err(_) => return,
        },
        None => Box::new(tcp),
    };
    let link = match broker.opts.ws {
        true => match accept_ws(&broker, io).await {
            Some(ws) => Link::Ws(Box::new(ws)),
            None => return,
        },
        false => Link::Raw(io),
    };
    let (tx, rx) = channel::unbounded_channel();
    let id = {
        let mut state = broker.state();
        state.next_conn += 1;
        let id = state.next_conn;
        state.conns.insert(
            id,
            Conn {
                tx,
                version: 0,
                client_id: None,
                will: None,
                expires: false,
            },
        );
        id
    };
    Session {
        broker,
        id,
        link,
        rx,
        buf: BytesMut::new(),
        version: 0,
        next_pkid: 0,
        alias: None,
        qos2_in: HashSet::new(),
        graceful: false,
    }
    .run()
    .await;
}

async fn accept_ws(broker: &Broker, io: Box<dyn Io>) -> Option<Ws> {
    let callback = |req: &Request, mut resp: Response| {
        let handshake = recorded(req);
        let offered = handshake.offered.iter().any(|p| p == "mqtt");
        broker.state().handshakes.push(handshake);
        if req.uri().path() != "/mqtt" {
            let mut refused = ErrorResponse::new(None);
            *refused.status_mut() = StatusCode::NOT_FOUND;
            return Err(refused);
        }
        if offered {
            resp.headers_mut()
                .insert("sec-websocket-protocol", HeaderValue::from_static("mqtt"));
        }
        Ok(resp)
    };
    tokio_tungstenite::accept_hdr_async(io, callback).await.ok()
}

/// The byte stream under MQTT: raw (TCP or TLS) or WebSocket binary frames.
enum Link {
    Raw(Box<dyn Io>),
    Ws(Box<Ws>),
}

impl Link {
    /// Appends the next bytes from the peer to `buf`; `false` once the connection is gone.
    async fn read(&mut self, buf: &mut BytesMut, text_frames: &AtomicUsize) -> bool {
        match self {
            Link::Raw(io) => matches!(io.read_buf(buf).await, Ok(n) if n > 0),
            Link::Ws(ws) => loop {
                match ws.next().await {
                    Some(Ok(Message::Binary(bytes))) => {
                        buf.extend_from_slice(&bytes);
                        return true;
                    }
                    Some(Ok(Message::Text(_))) => {
                        text_frames.fetch_add(1, Ordering::SeqCst);
                    }
                    Some(Ok(Message::Close(_)) | Err(_)) | None => return false,
                    Some(Ok(_)) => {}
                }
            },
        }
    }

    async fn write(&mut self, bytes: &[u8]) -> bool {
        match self {
            Link::Raw(io) => io.write_all(bytes).await.is_ok() && io.flush().await.is_ok(),
            Link::Ws(ws) => ws.send(Message::binary(bytes.to_vec())).await.is_ok(),
        }
    }

    async fn close(&mut self) {
        match self {
            Link::Raw(io) => {
                let _ = io.shutdown().await;
            }
            Link::Ws(ws) => {
                let _ = ws.as_mut().close(None).await;
            }
        }
    }
}

/// One client connection. Dropping it (end of connection, `kill`, runtime stop)
/// unregisters it and publishes the will unless the client sent DISCONNECT.
struct Session {
    broker: Arc<Broker>,
    id: u64,
    link: Link,
    rx: channel::UnboundedReceiver<Out>,
    buf: BytesMut,
    /// 0 until CONNECT.
    version: u8,
    next_pkid: u16,
    /// v5 with `alias`: the topic bound to alias 1.
    alias: Option<String>,
    /// QoS 2 packet ids received and not yet released.
    qos2_in: HashSet<u16>,
    graceful: bool,
}

enum Event {
    Read(bool),
    Out(Option<Out>),
}

impl Session {
    async fn run(&mut self) {
        loop {
            let event = tokio::select! {
                more = self.link.read(&mut self.buf, &self.broker.text_frames) => Event::Read(more),
                out = self.rx.recv() => Event::Out(out),
            };
            let open = match event {
                Event::Read(false) | Event::Out(None) => false,
                Event::Read(true) => self.drain().await,
                Event::Out(Some(out)) => self.send(out).await,
            };
            if !open {
                // Before the close, so a client that saw it reconnects to the expired state.
                self.expire(&mut self.broker.state());
                self.link.close().await;
                return;
            }
        }
    }

    /// Handles every complete packet in the buffer; `false` closes the connection.
    async fn drain(&mut self) -> bool {
        loop {
            let Ok(next) = decode(&mut self.buf, self.version) else {
                return false;
            };
            let Some(rec) = next else { return true };
            self.broker.state().packets.push(rec.clone());
            if !self.handle(rec).await {
                return false;
            }
        }
    }

    async fn handle(&mut self, rec: MqttRecord) -> bool {
        let pkid = rec.packet_id.unwrap_or(0);
        match rec.packet.as_str() {
            "CONNECT" => self.connect(rec).await,
            "PUBLISH" => self.publish(rec).await,
            "PUBREC" => self.reply(Reply::PubRel(pkid)).await,
            "PUBREL" => {
                self.qos2_in.remove(&pkid);
                self.reply(Reply::PubComp(pkid)).await
            }
            "SUBSCRIBE" => self.subscribe(rec).await,
            "UNSUBSCRIBE" => {
                if let Some(id) = self.client_id() {
                    let mut state = self.broker.state();
                    let subs = state.sessions.entry(id).or_default();
                    subs.retain(|(f, _)| !rec.filters.iter().any(|(u, _)| u == f));
                }
                self.reply(Reply::UnsubAck(pkid, rec.filters.len())).await
            }
            "PINGREQ" => self.broker.opts.no_ping_resp || self.reply(Reply::PingResp).await,
            "DISCONNECT" => {
                self.graceful = true;
                false
            }
            _ => true,
        }
    }

    async fn connect(&mut self, rec: MqttRecord) -> bool {
        let opts = self.broker.opts;
        if rec.version == 5 && opts.v311_only {
            // The codec cannot write a v3.1.1 CONNACK to a v5 client.
            self.link.write(&[0x20, 0x02, 0x00, 0x01]).await;
            return false;
        }
        if rec.version == 5 && opts.unsupported_v5 {
            self.link.write(&[0x20, 0x03, 0x00, 0x84, 0x00]).await;
            return false;
        }
        self.version = rec.version;
        if opts.no_connack {
            return true;
        }
        if rec.username.as_deref() == Some("bad") {
            self.reply(Reply::ConnAck {
                present: false,
                refused: true,
                assigned: None,
            })
            .await;
            return false;
        }
        let (present, assigned) = {
            let mut state = self.broker.state();
            let mut id = rec.client_id.unwrap_or_default();
            let mut assigned = None;
            if id.is_empty() && rec.version == 5 {
                state.assigned += 1;
                id = format!("auto-{}", state.assigned);
                assigned = Some(id.clone());
            }
            let present = rec.clean == Some(false) && state.sessions.contains_key(&id);
            if !present {
                state.sessions.insert(id.clone(), Vec::new());
            }
            let will = rec.will.map(|(topic, payload, qos, retain)| MqttRecord {
                version: rec.version,
                packet: "PUBLISH".to_owned(),
                client_id: Some(id.clone()),
                topic: Some(topic),
                payload,
                qos: Some(qos),
                retain,
                ..MqttRecord::default()
            });
            let conn = state
                .conns
                .get_mut(&self.id)
                .expect("registered connection");
            conn.version = rec.version;
            conn.client_id = Some(id);
            conn.will = will;
            conn.expires = rec.version == 5 && rec.session_expiry.unwrap_or(0) == 0;
            (present, assigned)
        };
        self.reply(Reply::ConnAck {
            present,
            refused: false,
            assigned,
        })
        .await
    }

    async fn publish(&mut self, rec: MqttRecord) -> bool {
        let topic = rec.topic.unwrap_or_default();
        let qos = rec.qos.unwrap_or(0);
        let pkid = rec.packet_id.unwrap_or(0);
        // A resent QoS 2 publish is delivered once.
        if qos < 2 || self.qos2_in.insert(pkid) {
            let mut state = self.broker.state();
            if rec.retain {
                state.retain(&topic, &rec.payload, qos);
            }
            state.route(&topic, &rec.payload, qos, false);
        }
        match qos {
            _ if topic == SLOW => true,
            1 => self.reply(Reply::PubAck(pkid)).await,
            2 => self.reply(Reply::PubRec(pkid)).await,
            _ => true,
        }
    }

    async fn subscribe(&mut self, rec: MqttRecord) -> bool {
        let Some(id) = self.client_id() else {
            return false;
        };
        let (codes, retained) = {
            let mut state = self.broker.state();
            let mut codes = Vec::new();
            let mut granted = Vec::new();
            for (filter, qos) in rec.filters {
                // `$share/<group>/<filter>` subscribes to `<filter>`.
                let filter = match filter
                    .strip_prefix("$share/")
                    .and_then(|r| r.split_once('/'))
                {
                    Some((_, f)) => f.to_owned(),
                    None => filter,
                };
                if filter == "forbidden" || filter.starts_with("forbidden/") {
                    codes.push(None);
                    continue;
                }
                let subs = state.sessions.entry(id.clone()).or_default();
                subs.retain(|(f, _)| *f != filter);
                subs.push((filter.clone(), qos));
                codes.push(Some(qos));
                granted.push((filter, qos));
            }
            let retained: Vec<Out> = state
                .retained
                .iter()
                .filter_map(|(topic, (payload, stored))| {
                    let max = granted
                        .iter()
                        .filter(|(f, _)| matches(topic, f))
                        .map(|(_, q)| *q)
                        .max()?;
                    Some(Out::Publish {
                        topic: topic.clone(),
                        payload: payload.clone(),
                        qos: max.min(*stored),
                        retain: true,
                    })
                })
                .collect();
            (codes, retained)
        };
        let pkid = rec.packet_id.unwrap_or(0);
        if !self.reply(Reply::SubAck(pkid, codes)).await {
            return false;
        }
        for out in retained {
            if !self.send(out).await {
                return false;
            }
        }
        true
    }

    async fn send(&mut self, out: Out) -> bool {
        match out {
            Out::Raw(bytes) => self.link.write(&bytes).await,
            Out::Disconnect => {
                if self.version == 5 {
                    // The codec writes no DISCONNECT without a reason code.
                    self.link.write(&[0xE0, 0x00]).await;
                }
                false
            }
            Out::Publish {
                topic,
                payload,
                qos,
                retain,
            } => {
                let pkid = match qos {
                    0 => 0,
                    _ => {
                        self.next_pkid = self.next_pkid % u16::MAX + 1;
                        self.next_pkid
                    }
                };
                let (topic, alias) = match &self.alias {
                    _ if !(self.broker.opts.alias && self.version == 5) => (topic, None),
                    None => {
                        self.alias = Some(topic.clone());
                        (topic, Some(1))
                    }
                    Some(bound) if *bound == topic => (String::new(), Some(1)),
                    Some(_) => (topic, None),
                };
                self.reply(Reply::Publish {
                    topic,
                    payload,
                    qos,
                    retain,
                    pkid,
                    alias,
                })
                .await
            }
        }
    }

    async fn reply(&mut self, reply: Reply) -> bool {
        let bytes = encode(self.version == 5, reply);
        self.link.write(&bytes).await
    }

    fn client_id(&self) -> Option<String> {
        self.broker.state().conns.get(&self.id)?.client_id.clone()
    }

    /// Ends the client's session when it expires with this connection and no other
    /// connection holds it.
    fn expire(&self, state: &mut State) {
        let Some(conn) = state.conns.get(&self.id).filter(|c| c.expires) else {
            return;
        };
        let Some(id) = conn.client_id.clone() else {
            return;
        };
        let held = (state.conns.iter())
            .any(|(k, c)| *k != self.id && c.client_id.as_deref() == Some(id.as_str()));
        if !held {
            state.sessions.remove(&id);
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let mut state = self.broker.state();
        self.expire(&mut state);
        let Some(conn) = state.conns.remove(&self.id) else {
            return;
        };
        let Some(will) = conn.will.filter(|_| !self.graceful) else {
            return;
        };
        let topic = will.topic.clone().unwrap_or_default();
        let qos = will.qos.unwrap_or(0);
        if will.retain {
            state.retain(&topic, &will.payload, qos);
        }
        state.route(&topic, &will.payload, qos, false);
        state.wills.push(will);
    }
}

/// A packet the broker writes.
enum Reply {
    ConnAck {
        present: bool,
        refused: bool,
        assigned: Option<String>,
    },
    Publish {
        topic: String,
        payload: Vec<u8>,
        qos: u8,
        retain: bool,
        pkid: u16,
        alias: Option<u16>,
    },
    PubAck(u16),
    PubRec(u16),
    PubRel(u16),
    PubComp(u16),
    /// Granted QoS per filter; `None` = refused.
    SubAck(u16, Vec<Option<u8>>),
    /// Packet id and filter count.
    UnsubAck(u16, usize),
    PingResp,
}

fn encode(v5: bool, reply: Reply) -> BytesMut {
    let mut buf = BytesMut::new();
    let written = match v5 {
        true => encode5(reply).write(&mut buf, None).map(drop).is_ok(),
        false => encode4(reply).write(&mut buf, MAX_PACKET).map(drop).is_ok(),
    };
    assert!(written, "fixture packet encodes");
    buf
}

fn encode4(reply: Reply) -> v4::Packet {
    let qos = |q: u8| rumqttc::mqttbytes::qos(q).expect("QoS 0..=2");
    match reply {
        Reply::ConnAck {
            present, refused, ..
        } => v4::Packet::ConnAck(v4::ConnAck::new(
            match refused {
                true => v4::ConnectReturnCode::BadUserNamePassword,
                false => v4::ConnectReturnCode::Success,
            },
            present,
        )),
        Reply::Publish {
            topic,
            payload,
            qos: q,
            retain,
            pkid,
            ..
        } => v4::Packet::Publish(v4::Publish {
            dup: false,
            qos: qos(q),
            retain,
            topic,
            pkid,
            payload: Bytes::from(payload),
        }),
        Reply::PubAck(pkid) => v4::Packet::PubAck(v4::PubAck::new(pkid)),
        Reply::PubRec(pkid) => v4::Packet::PubRec(v4::PubRec::new(pkid)),
        Reply::PubRel(pkid) => v4::Packet::PubRel(v4::PubRel::new(pkid)),
        Reply::PubComp(pkid) => v4::Packet::PubComp(v4::PubComp::new(pkid)),
        Reply::SubAck(pkid, codes) => v4::Packet::SubAck(v4::SubAck::new(
            pkid,
            codes
                .into_iter()
                .map(|c| match c {
                    Some(q) => v4::SubscribeReasonCode::Success(qos(q)),
                    None => v4::SubscribeReasonCode::Failure,
                })
                .collect(),
        )),
        Reply::UnsubAck(pkid, _) => v4::Packet::UnsubAck(v4::UnsubAck::new(pkid)),
        Reply::PingResp => v4::Packet::PingResp,
    }
}

fn encode5(reply: Reply) -> v5::Packet {
    let qos = |q: u8| rumqttc::v5::mqttbytes::qos(q).expect("QoS 0..=2");
    match reply {
        Reply::ConnAck {
            present,
            refused,
            assigned,
        } => v5::Packet::ConnAck(v5::ConnAck {
            session_present: present,
            code: match refused {
                true => v5::ConnectReturnCode::BadUserNamePassword,
                false => v5::ConnectReturnCode::Success,
            },
            properties: assigned.map(|id| v5::ConnAckProperties {
                session_expiry_interval: None,
                receive_max: None,
                max_qos: None,
                retain_available: None,
                max_packet_size: None,
                assigned_client_identifier: Some(id),
                topic_alias_max: None,
                reason_string: None,
                user_properties: Vec::new(),
                wildcard_subscription_available: None,
                subscription_identifiers_available: None,
                shared_subscription_available: None,
                server_keep_alive: None,
                response_information: None,
                server_reference: None,
                authentication_method: None,
                authentication_data: None,
            }),
        }),
        Reply::Publish {
            topic,
            payload,
            qos: q,
            retain,
            pkid,
            alias,
        } => v5::Packet::Publish(v5::Publish {
            dup: false,
            qos: qos(q),
            retain,
            topic: Bytes::from(topic),
            pkid,
            payload: Bytes::from(payload),
            properties: alias.map(|a| v5::PublishProperties {
                topic_alias: Some(a),
                ..v5::PublishProperties::default()
            }),
        }),
        Reply::PubAck(pkid) => v5::Packet::PubAck(v5::PubAck::new(pkid, None)),
        Reply::PubRec(pkid) => v5::Packet::PubRec(v5::PubRec::new(pkid, None)),
        Reply::PubRel(pkid) => v5::Packet::PubRel(v5::PubRel::new(pkid, None)),
        Reply::PubComp(pkid) => v5::Packet::PubComp(v5::PubComp::new(pkid, None)),
        Reply::SubAck(pkid, codes) => v5::Packet::SubAck(v5::SubAck {
            pkid,
            return_codes: codes
                .into_iter()
                .map(|c| match c {
                    Some(q) => v5::SubscribeReasonCode::Success(qos(q)),
                    None => v5::SubscribeReasonCode::NotAuthorized,
                })
                .collect(),
            properties: None,
        }),
        Reply::UnsubAck(pkid, n) => v5::Packet::UnsubAck(v5::UnsubAck {
            pkid,
            reasons: vec![v5::UnsubAckReason::Success; n],
            properties: None,
        }),
        Reply::PingResp => v5::Packet::PingResp(v5::PingResp),
    }
}

/// Fixed-header length and remaining length of the packet at the start of `buf`,
/// once the header is complete.
fn header(buf: &[u8]) -> Result<Option<(usize, usize)>, ()> {
    let mut len = 0;
    for (i, byte) in buf.iter().skip(1).take(4).enumerate() {
        len |= usize::from(byte & 0x7f) << (7 * i);
        if byte & 0x80 == 0 {
            return Ok(Some((i + 2, len)));
        }
    }
    match buf.len() >= 5 {
        true => Err(()),
        false => Ok(None),
    }
}

/// The next complete client packet; `version` 0 means CONNECT, whose protocol
/// level picks the codec. `Err` = malformed or not a client packet.
fn decode(buf: &mut BytesMut, version: u8) -> Result<Option<MqttRecord>, ()> {
    let Some((head, len)) = header(buf)? else {
        return Ok(None);
    };
    if buf.len() < head + len {
        return Ok(None);
    }
    // CONNECT: protocol name `00 04 MQTT`, then the level.
    let version = match version {
        0 => *buf.get(head + 6).ok_or(())?,
        v => v,
    };
    let rec = match version {
        // The v5 codec refuses a DISCONNECT without a reason code.
        5 if buf[0] == 0xE0 && len == 0 => {
            buf.advance(2);
            record(5, "DISCONNECT")
        }
        5 => from5(v5::Packet::read(buf, None).map_err(drop)?)?,
        4 => from4(v4::Packet::read(buf, MAX_PACKET).map_err(drop)?)?,
        _ => return Err(()),
    };
    Ok(Some(rec))
}

fn record(version: u8, packet: &str) -> MqttRecord {
    MqttRecord {
        version,
        packet: packet.to_owned(),
        ..MqttRecord::default()
    }
}

fn acked(version: u8, packet: &str, pkid: u16) -> MqttRecord {
    MqttRecord {
        packet_id: Some(pkid),
        ..record(version, packet)
    }
}

fn from4(packet: v4::Packet) -> Result<MqttRecord, ()> {
    Ok(match packet {
        v4::Packet::Connect(c) => MqttRecord {
            client_id: Some(c.client_id),
            clean: Some(c.clean_session),
            keep_alive: Some(c.keep_alive),
            username: c.login.as_ref().map(|l| l.username.clone()),
            password: c.login.map(|l| l.password),
            will: c
                .last_will
                .map(|w| (w.topic, w.message.to_vec(), w.qos as u8, w.retain)),
            ..record(4, "CONNECT")
        },
        v4::Packet::Publish(p) => MqttRecord {
            topic: Some(p.topic),
            payload: p.payload.to_vec(),
            qos: Some(p.qos as u8),
            retain: p.retain,
            dup: p.dup,
            packet_id: (p.qos as u8 > 0).then_some(p.pkid),
            ..record(4, "PUBLISH")
        },
        v4::Packet::PubAck(a) => acked(4, "PUBACK", a.pkid),
        v4::Packet::PubRec(a) => acked(4, "PUBREC", a.pkid),
        v4::Packet::PubRel(a) => acked(4, "PUBREL", a.pkid),
        v4::Packet::PubComp(a) => acked(4, "PUBCOMP", a.pkid),
        v4::Packet::Subscribe(s) => MqttRecord {
            filters: s
                .filters
                .into_iter()
                .map(|f| (f.path, f.qos as u8))
                .collect(),
            ..acked(4, "SUBSCRIBE", s.pkid)
        },
        v4::Packet::Unsubscribe(u) => MqttRecord {
            filters: u.topics.into_iter().map(|f| (f, 0)).collect(),
            ..acked(4, "UNSUBSCRIBE", u.pkid)
        },
        v4::Packet::PingReq => record(4, "PINGREQ"),
        v4::Packet::Disconnect => record(4, "DISCONNECT"),
        _ => return Err(()),
    })
}

fn from5(packet: v5::Packet) -> Result<MqttRecord, ()> {
    let text = |b: &Bytes| String::from_utf8_lossy(b).into_owned();
    Ok(match packet {
        v5::Packet::Connect(c, will, login) => MqttRecord {
            client_id: Some(c.client_id),
            clean: Some(c.clean_start),
            keep_alive: Some(c.keep_alive),
            username: login.as_ref().map(|l| l.username.clone()),
            password: login.map(|l| l.password),
            will: will.map(|w| (text(&w.topic), w.message.to_vec(), w.qos as u8, w.retain)),
            session_expiry: c.properties.and_then(|p| p.session_expiry_interval),
            ..record(5, "CONNECT")
        },
        v5::Packet::Publish(p) => MqttRecord {
            topic: Some(text(&p.topic)),
            payload: p.payload.to_vec(),
            qos: Some(p.qos as u8),
            retain: p.retain,
            dup: p.dup,
            packet_id: (p.qos as u8 > 0).then_some(p.pkid),
            ..record(5, "PUBLISH")
        },
        v5::Packet::PubAck(a) => acked(5, "PUBACK", a.pkid),
        v5::Packet::PubRec(a) => acked(5, "PUBREC", a.pkid),
        v5::Packet::PubRel(a) => acked(5, "PUBREL", a.pkid),
        v5::Packet::PubComp(a) => acked(5, "PUBCOMP", a.pkid),
        v5::Packet::Subscribe(s) => MqttRecord {
            filters: s
                .filters
                .into_iter()
                .map(|f| (f.path, f.qos as u8))
                .collect(),
            ..acked(5, "SUBSCRIBE", s.pkid)
        },
        v5::Packet::Unsubscribe(u) => MqttRecord {
            filters: u.filters.into_iter().map(|f| (f, 0)).collect(),
            ..acked(5, "UNSUBSCRIBE", u.pkid)
        },
        v5::Packet::PingReq(_) => record(5, "PINGREQ"),
        v5::Packet::Disconnect(_) => record(5, "DISCONNECT"),
        _ => return Err(()),
    })
}

/// `tls_acceptor`'s server certificate behind a verifier that asks for a client
/// certificate and accepts any or none.
fn optional_client_cert(base: &TlsAcceptor) -> TlsAcceptor {
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let config = rustls::ServerConfig::builder_with_provider(provider.clone())
        .with_safe_default_protocol_versions()
        .expect("TLS versions")
        .with_client_cert_verifier(Arc::new(AnyClientCert(provider)))
        .with_cert_resolver(base.config().cert_resolver.clone());
    TlsAcceptor::from(Arc::new(config))
}

#[derive(Debug)]
struct AnyClientCert(Arc<rustls::crypto::CryptoProvider>);

impl rustls::server::danger::ClientCertVerifier for AnyClientCert {
    fn offer_client_auth(&self) -> bool {
        true
    }

    fn client_auth_mandatory(&self) -> bool {
        false
    }

    fn root_hint_subjects(&self) -> &[rustls::DistinguishedName] {
        &[]
    }

    fn verify_client_cert(
        &self,
        _end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _now: UnixTime,
    ) -> Result<rustls::server::danger::ClientCertVerified, rustls::Error> {
        Ok(rustls::server::danger::ClientCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &rustls::DigitallySignedStruct,
    ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(
            message,
            cert,
            dss,
            &self.0.signature_verification_algorithms,
        )
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &rustls::DigitallySignedStruct,
    ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(
            message,
            cert,
            dss,
            &self.0.signature_verification_algorithms,
        )
    }

    fn supported_verify_schemes(&self) -> Vec<rustls::SignatureScheme> {
        self.0.signature_verification_algorithms.supported_schemes()
    }
}

/// The subject common name of a DER certificate: the last `2.5.4.3` attribute
/// (the issuer's comes first).
fn common_name(der: &[u8]) -> Option<String> {
    const CN: [u8; 5] = [0x06, 0x03, 0x55, 0x04, 0x03];
    let at = der.windows(CN.len()).rposition(|w| w == CN)? + CN.len();
    let len = usize::from(*der.get(at + 1)?);
    let value = der.get(at + 2..at + 2 + len)?;
    Some(String::from_utf8_lossy(value).into_owned())
}
