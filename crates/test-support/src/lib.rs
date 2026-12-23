#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! Test fixtures: Socket.IO and graphql-ws servers, and the fixture modules below.
//!
//! Both servers share [`Server`]: a thread with its own runtime, a listener on
//! `127.0.0.1`, optional TLS for `localhost`, and a record of every handshake,
//! client text frame and client close frame. `kill` drops the listener and every
//! connection; `restart` listens again on the same port.

// Test-only servers: a setup failure is a test failure, so they panic. The upgrade
// callback's error type is tungstenite's `ErrorResponse`, a full `http::Response`.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::result_large_err
)]

pub mod ai;
pub mod graphql_ws;
pub mod mqtt;
pub mod plugins;
pub mod sio;
pub mod soap;
pub mod trace;
pub mod update;

pub use plugins::plugin_wasm;

#[cfg(test)]
mod tests;

use std::future::Future;
use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::{Arc, Mutex, mpsc};

use sendrook_storage::{MemoryStore, OneStore, SecretStores};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::TcpListener;
use tokio::runtime::Handle;
use tokio::sync::oneshot;
use tokio::task::{AbortHandle, JoinHandle};
use tokio_rustls::TlsAcceptor;
use tokio_rustls::rustls;
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::handshake::server::{ErrorResponse, Request, Response};
use tokio_tungstenite::tungstenite::protocol::CloseFrame;

/// Raises this process's soft open-file limit to `min(hard, 10240)`, the way cargo-nextest
/// does on macOS. A GUI login session starts processes at 256, and a test binary that
/// builds a couple of hundred apps holds more: each keeps its engine runtime's kqueues
/// while tauri keeps the app's state until the process exits. Idempotent; never lowers it.
pub fn raise_open_file_limit() {
    #[cfg(unix)]
    {
        const WANT: libc::rlim_t = 10240;
        let mut lim = libc::rlimit {
            rlim_cur: 0,
            rlim_max: 0,
        };
        // SAFETY: `lim` is a valid, writable `rlimit`.
        if unsafe { libc::getrlimit(libc::RLIMIT_NOFILE, &mut lim) } != 0 {
            return;
        }
        let want = WANT.min(lim.rlim_max);
        if lim.rlim_cur >= want {
            return;
        }
        lim.rlim_cur = want;
        // SAFETY: `lim` is a valid `rlimit` whose soft value is within its hard value.
        unsafe { libc::setrlimit(libc::RLIMIT_NOFILE, &lim) };
    }
}

/// Secret stores for tests: one fresh in-memory store shared by every workspace root.
/// Every app or engine a test builds takes these, so this is also where the process's
/// open-file limit is lifted ([`raise_open_file_limit`]).
pub fn memory_stores() -> Arc<dyn SecretStores> {
    raise_open_file_limit();
    Arc::new(OneStore(Arc::new(MemoryStore::default())))
}

/// The HTTP upgrade request a client sent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordedHandshake {
    pub path_and_query: String,
    /// Header names in lowercase, in request order.
    pub headers: Vec<(String, String)>,
    /// `Sec-WebSocket-Protocol` values split at commas.
    pub offered: Vec<String>,
}

/// What the clients of one fixture sent.
#[derive(Default)]
pub(crate) struct Record {
    handshakes: Mutex<Vec<RecordedHandshake>>,
    frames: Mutex<Vec<String>>,
    closes: Mutex<Vec<(u16, String)>>,
}

impl Record {
    pub(crate) fn frame(&self, text: &str) {
        self.frames.lock().unwrap().push(text.to_owned());
    }

    pub(crate) fn close(&self, frame: Option<&CloseFrame>) {
        let close = match frame {
            Some(f) => (u16::from(f.code), f.reason.to_string()),
            // RFC 6455 §7.1.5: no status code present.
            None => (1005, String::new()),
        };
        self.closes.lock().unwrap().push(close);
    }
}

pub(crate) trait Io: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> Io for T {}

pub(crate) type Ws = WebSocketStream<Box<dyn Io>>;
type BoxFuture = Pin<Box<dyn Future<Output = ()> + Send>>;

/// Answers the upgrade request: the 101 response (to amend) or an HTTP error.
pub(crate) type Respond =
    dyn Fn(&RecordedHandshake, Response) -> Result<Response, ErrorResponse> + Send + Sync;
/// Runs one accepted WebSocket connection; gets the chosen subprotocol, if any.
pub(crate) type Session = dyn Fn(Ws, Option<String>) -> BoxFuture + Send + Sync;

struct Handler {
    record: Arc<Record>,
    acceptor: Option<TlsAcceptor>,
    respond: Box<Respond>,
    session: Box<Session>,
}

/// A running fixture server. Dropping it stops the runtime.
pub(crate) struct Server {
    pub(crate) addr: SocketAddr,
    pub(crate) ca_pem: Option<String>,
    pub(crate) record: Arc<Record>,
    handler: Arc<Handler>,
    runtime: Handle,
    accept: Mutex<Option<JoinHandle<()>>>,
    conns: Arc<Mutex<Vec<AbortHandle>>>,
    stop: Option<oneshot::Sender<()>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Server {
    pub(crate) fn spawn(
        name: &str,
        tls: bool,
        record: Arc<Record>,
        respond: Box<Respond>,
        session: Box<Session>,
    ) -> Server {
        let (ca_pem, acceptor) = match tls {
            true => {
                let (pem, acceptor) = tls_acceptor();
                (Some(pem), Some(acceptor))
            }
            false => (None, None),
        };
        let (handle_tx, handle_rx) = mpsc::channel();
        let (stop, stopped) = oneshot::channel::<()>();
        let thread = std::thread::Builder::new()
            .name(name.to_owned())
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
        let runtime = handle_rx.recv().expect("fixture runtime handle");
        let mut server = Server {
            addr: SocketAddr::from(([127, 0, 0, 1], 0)),
            ca_pem,
            record: record.clone(),
            handler: Arc::new(Handler {
                record,
                acceptor,
                respond,
                session,
            }),
            runtime,
            accept: Mutex::default(),
            conns: Arc::default(),
            stop: Some(stop),
            thread: Some(thread),
        };
        server.addr = server.listen(server.addr);
        server
    }

    /// Binds `addr` on the fixture runtime and starts accepting; returns the bound address.
    fn listen(&self, addr: SocketAddr) -> SocketAddr {
        let (tx, rx) = mpsc::channel();
        let handler = self.handler.clone();
        let conns = self.conns.clone();
        let task = self.runtime.spawn(async move {
            let listener = TcpListener::bind(addr).await.expect("fixture bind");
            tx.send(listener.local_addr().expect("fixture addr"))
                .unwrap();
            loop {
                let Ok((tcp, _)) = listener.accept().await else {
                    continue;
                };
                let conn = tokio::spawn(serve(handler.clone(), tcp));
                let mut conns = conns.lock().unwrap();
                conns.retain(|c| !c.is_finished());
                conns.push(conn.abort_handle());
            }
        });
        let bound = rx.recv().expect("fixture listening");
        *self.accept.lock().unwrap() = Some(task);
        bound
    }

    /// Closes every connection and stops listening, so new connections are refused.
    pub(crate) fn kill(&self) {
        let accept = self.accept.lock().unwrap().take();
        let conns = std::mem::take(&mut *self.conns.lock().unwrap());
        let (tx, rx) = mpsc::channel();
        self.runtime.spawn(async move {
            if let Some(accept) = accept {
                accept.abort();
                let _ = accept.await;
            }
            for conn in conns {
                conn.abort();
            }
            tx.send(()).unwrap();
        });
        rx.recv().expect("fixture killed");
    }

    /// Listens again on the same port after [`Server::kill`].
    pub(crate) fn restart(&self) {
        if self.accept.lock().unwrap().is_none() {
            self.listen(self.addr);
        }
    }

    pub(crate) fn handshakes(&self) -> Vec<RecordedHandshake> {
        self.record.handshakes.lock().unwrap().clone()
    }

    pub(crate) fn frames(&self) -> Vec<String> {
        self.record.frames.lock().unwrap().clone()
    }

    pub(crate) fn closes(&self) -> Vec<(u16, String)> {
        self.record.closes.lock().unwrap().clone()
    }

    /// `http(s)://127.0.0.1|localhost:<port>`: TLS certificates name `localhost`.
    pub(crate) fn origin(&self) -> String {
        match self.ca_pem {
            Some(_) => format!("https://localhost:{}", self.addr.port()),
            None => format!("http://127.0.0.1:{}", self.addr.port()),
        }
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

async fn serve(handler: Arc<Handler>, tcp: tokio::net::TcpStream) {
    let io: Box<dyn Io> = match &handler.acceptor {
        Some(acceptor) => match acceptor.accept(tcp).await {
            Ok(tls) => Box::new(tls),
            Err(_) => return,
        },
        None => Box::new(tcp),
    };
    let mut protocol = None;
    let callback = |req: &Request, resp: Response| {
        let handshake = recorded(req);
        let resp = (handler.respond)(&handshake, resp)?;
        protocol = resp
            .headers()
            .get("sec-websocket-protocol")
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned);
        handler.record.handshakes.lock().unwrap().push(handshake);
        Ok(resp)
    };
    let Ok(ws) = tokio_tungstenite::accept_hdr_async(io, callback).await else {
        return;
    };
    (handler.session)(ws, protocol).await;
}

fn recorded(req: &Request) -> RecordedHandshake {
    let headers: Vec<(String, String)> = req
        .headers()
        .iter()
        .map(|(k, v)| {
            (
                k.as_str().to_owned(),
                String::from_utf8_lossy(v.as_bytes()).into_owned(),
            )
        })
        .collect();
    let offered = headers
        .iter()
        .filter(|(k, _)| k == "sec-websocket-protocol")
        .flat_map(|(_, v)| v.split(','))
        .map(|p| p.trim().to_owned())
        .filter(|p| !p.is_empty())
        .collect();
    RecordedHandshake {
        path_and_query: req
            .uri()
            .path_and_query()
            .map_or_else(|| req.uri().path().to_owned(), |p| p.as_str().to_owned()),
        headers,
        offered,
    }
}

/// A fresh CA and a server certificate for `localhost` / `127.0.0.1` signed by it.
///
/// The two subjects differ: rcgen names every certificate "rcgen self signed cert" and
/// adds no authority key identifier, and Windows takes a certificate whose issuer equals
/// its subject for a self-signed one, checks its signature with its own key and fails.
/// Each CA also gets its own name and the server certificate names its key: Windows
/// finds an issuer by name, so with many fixture CAs of one name in a process it can
/// pick another fixture's CA and report a bad signature.
fn tls_acceptor() -> (String, TlsAcceptor) {
    let key = rcgen::KeyPair::generate().unwrap();
    // The public key is unique to this CA, so a few of its bytes make a unique name.
    let tag: String = key.public_key_raw()[1..9]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let mut ca_params = rcgen::CertificateParams::new(Vec::<String>::new()).expect("CA params");
    ca_params.distinguished_name = rcgen::DistinguishedName::new();
    ca_params.distinguished_name.push(
        rcgen::DnType::CommonName,
        format!("Sendrook fixture CA {tag}"),
    );
    ca_params.is_ca = rcgen::IsCa::Ca(rcgen::BasicConstraints::Unconstrained);
    ca_params.key_usages = vec![
        rcgen::KeyUsagePurpose::KeyCertSign,
        rcgen::KeyUsagePurpose::DigitalSignature,
    ];
    let ca = rcgen::CertifiedIssuer::self_signed(ca_params, key).expect("CA cert");
    let mut params =
        rcgen::CertificateParams::new(vec!["localhost".to_owned(), "127.0.0.1".to_owned()])
            .expect("server params");
    params.distinguished_name = rcgen::DistinguishedName::new();
    params
        .distinguished_name
        .push(rcgen::DnType::CommonName, "localhost");
    params.use_authority_key_identifier_extension = true;
    let key = rcgen::KeyPair::generate().unwrap();
    let cert = params.signed_by(&key, &ca).expect("server cert");
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let config = rustls::ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .expect("TLS versions")
        .with_no_client_auth()
        .with_single_cert(
            vec![cert.der().clone()],
            rustls::pki_types::PrivatePkcs8KeyDer::from(key.serialize_der()).into(),
        )
        .expect("TLS config");
    (ca.pem(), TlsAcceptor::from(Arc::new(config)))
}
