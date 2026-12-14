//! In-process gRPC server for tests: `helloworld.Greeter` of `fixtures/proto/greeter.proto`
//! plus server reflection, over h2c or TLS, on its own thread and runtime. Every call it
//! receives is recorded. Its framing and codec are its own, independent of the client's.

use std::convert::Infallible;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};
use std::thread::JoinHandle;
use std::time::Duration;

use bytes::{BufMut, Bytes, BytesMut};
use http::{HeaderMap, HeaderValue, Request, Response};
use http_body_util::BodyExt;
use hyper::body::{Frame, Incoming};
use hyper_util::rt::{TokioExecutor, TokioIo};
use hyper_util::server::conn::auto;
use prost::Message as _;
use prost_reflect::{DescriptorPool, DynamicMessage, MessageDescriptor};
use serde_json::{Value, json};
use tokio::net::TcpListener;
use tokio::sync::{mpsc, oneshot};
use tokio_rustls::TlsAcceptor;
use tonic::body::Body;
use tonic::{Code, Status};
use tower::ServiceExt;
use tower::util::BoxCloneSyncService;

const GREETER: &str = "/helloworld.Greeter/";
const REFLECTION: &str = "/grpc.reflection.";
const REFLECTION_V1: &str = "/grpc.reflection.v1.ServerReflection/";
const REFLECTION_V1ALPHA: &str = "/grpc.reflection.v1alpha.ServerReflection/";
const AT: &str = "2026-12-14T00:00:00Z";
const FAIL_MESSAGE: &str = "name must not be fail";
const BIG_BYTES: usize = 17 * 1024 * 1024;
const SLOW: Duration = Duration::from_secs(3);
const STREAM_GAP: Duration = Duration::from_millis(100);

/// Which server reflection protocol the fixture answers.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Reflection {
    /// `grpc.reflection.v1`; `v1alpha` answers `UNIMPLEMENTED`.
    #[default]
    V1,
    /// `grpc.reflection.v1alpha`; `v1` answers `UNIMPLEMENTED`.
    V1Alpha,
    /// Both answer `UNIMPLEMENTED`.
    None,
}

/// How a [`Fixture`] serves.
#[derive(Debug, Clone, Copy, Default)]
pub struct FixtureOptions {
    /// Which reflection versions it answers.
    pub reflection: Reflection,
    /// Serve TLS with a `localhost` certificate signed by [`Fixture::ca_pem`].
    pub tls: bool,
    /// The TLS server negotiates no ALPN protocol and speaks HTTP/1.1 only.
    pub h1_only: bool,
}

/// One call to a non-reflection path, as the server received it.
#[derive(Debug, Clone, PartialEq)]
pub struct RecordedCall {
    pub path: String,
    /// Request headers in arrival order; names are lowercase.
    pub metadata: Vec<(String, String)>,
    /// Every request message, as proto3 JSON.
    pub messages: Vec<Value>,
    /// The client reset the stream before the server finished.
    pub cancelled: bool,
}

/// An in-process gRPC server for tests, stopped on drop.
pub struct Fixture {
    /// Where it listens.
    pub addr: SocketAddr,
    /// PEM of the CA that signed the server certificate; `Some` when `tls`.
    pub ca_pem: Option<String>,
    shared: Arc<Shared>,
    stop: Option<oneshot::Sender<()>>,
    thread: Option<JoinHandle<()>>,
}

impl Fixture {
    /// `grpc://127.0.0.1:<port>`, or `grpcs://localhost:<port>` with TLS.
    pub fn url(&self) -> String {
        match self.ca_pem {
            Some(_) => format!("grpcs://localhost:{}", self.addr.port()),
            None => format!("grpc://{}", self.addr),
        }
    }

    /// Every call received, in order.
    pub fn calls(&self) -> Vec<RecordedCall> {
        self.shared.calls.lock().expect("calls lock").clone()
    }

    /// Requests received on any `grpc.reflection.*` path, answered or not.
    pub fn reflection_calls(&self) -> usize {
        self.shared.reflection_calls.load(Ordering::SeqCst)
    }

    /// The directory of the fixture's `.proto` files.
    pub fn proto_dir(&self) -> PathBuf {
        proto_dir()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Directory of `greeter.proto`, `common/meta.proto` and `broken.proto`.
pub fn proto_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("fixtures/proto")
}

/// Starts the server on `127.0.0.1` with a free port; it stops when the `Fixture` drops.
pub fn spawn(options: FixtureOptions) -> Fixture {
    let files = protox::compile(["greeter.proto"], [proto_dir()]).expect("fixture proto compiles");
    let pool = DescriptorPool::from_file_descriptor_set(files.clone()).expect("fixture pool");
    let message = |name: &str| pool.get_message_by_name(name).expect("fixture message");
    let builder =
        tonic_reflection::server::Builder::configure().register_file_descriptor_set(files);
    let reflection: Option<(&'static str, ReflectionService)> = match options.reflection {
        Reflection::V1 => Some((
            REFLECTION_V1,
            BoxCloneSyncService::new(builder.build_v1().expect("reflection v1")),
        )),
        Reflection::V1Alpha => Some((
            REFLECTION_V1ALPHA,
            BoxCloneSyncService::new(builder.build_v1alpha().expect("reflection v1alpha")),
        )),
        Reflection::None => None,
    };
    let shared = Arc::new(Shared {
        calls: Mutex::default(),
        reflection_calls: AtomicUsize::new(0),
        request: message("helloworld.HelloRequest"),
        reply: message("helloworld.HelloReply"),
        reflection,
    });

    let (ca_pem, acceptor) = match options.tls {
        true => {
            let (ca_pem, acceptor) = tls_acceptor(options.h1_only);
            (Some(ca_pem), Some(acceptor))
        }
        false => (None, None),
    };
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("fixture bind");
    listener.set_nonblocking(true).expect("fixture nonblocking");
    let addr = listener.local_addr().expect("fixture addr");
    let (stop, stopped) = oneshot::channel();
    let server = Server {
        shared: shared.clone(),
        acceptor,
        h1_only: options.h1_only,
    };
    let thread = std::thread::Builder::new()
        .name("grpc-fixture".into())
        .spawn(move || {
            let runtime = tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .enable_all()
                .build()
                .expect("fixture runtime");
            runtime.block_on(async move {
                let listener = TcpListener::from_std(listener).expect("fixture listener");
                tokio::select! {
                    _ = stopped => {}
                    () = server.run(listener) => {}
                }
            });
        })
        .expect("fixture thread");

    Fixture {
        addr,
        ca_pem,
        shared,
        stop: Some(stop),
        thread: Some(thread),
    }
}

type ReflectionService = BoxCloneSyncService<Request<Incoming>, Response<Body>, Infallible>;

struct Shared {
    calls: Mutex<Vec<RecordedCall>>,
    reflection_calls: AtomicUsize,
    request: MessageDescriptor,
    reply: MessageDescriptor,
    /// Path prefix of the served reflection protocol and its service.
    reflection: Option<(&'static str, ReflectionService)>,
}

fn tls_acceptor(h1_only: bool) -> (String, TlsAcceptor) {
    let mut ca_params = rcgen::CertificateParams::new(Vec::<String>::new()).expect("CA params");
    ca_params.is_ca = rcgen::IsCa::Ca(rcgen::BasicConstraints::Unconstrained);
    ca_params.key_usages = vec![
        rcgen::KeyUsagePurpose::KeyCertSign,
        rcgen::KeyUsagePurpose::DigitalSignature,
    ];
    let ca = rcgen::CertifiedIssuer::self_signed(ca_params, rcgen::KeyPair::generate().unwrap())
        .expect("CA cert");
    let params =
        rcgen::CertificateParams::new(vec!["localhost".to_owned(), "127.0.0.1".to_owned()])
            .expect("server params");
    let key = rcgen::KeyPair::generate().unwrap();
    let cert = params.signed_by(&key, &ca).expect("server cert");

    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let mut config = rustls::ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .expect("TLS versions")
        .with_no_client_auth()
        .with_single_cert(
            vec![cert.der().clone()],
            rustls::pki_types::PrivatePkcs8KeyDer::from(key.serialize_der()).into(),
        )
        .expect("TLS config");
    // No ALPN at all when HTTP/1.1-only: a rustls server that lists protocols rejects a
    // client offering only `h2` with an alert instead of completing the handshake.
    config.alpn_protocols = match h1_only {
        true => Vec::new(),
        false => vec![b"h2".to_vec(), b"http/1.1".to_vec()],
    };
    (ca.pem(), TlsAcceptor::from(Arc::new(config)))
}

struct Server {
    shared: Arc<Shared>,
    acceptor: Option<TlsAcceptor>,
    h1_only: bool,
}

impl Server {
    async fn run(self, listener: TcpListener) {
        loop {
            let Ok((tcp, _)) = listener.accept().await else {
                continue;
            };
            let shared = self.shared.clone();
            let acceptor = self.acceptor.clone();
            let h1_only = self.h1_only;
            tokio::spawn(async move {
                let service = hyper::service::service_fn(move |req| handle(shared.clone(), req));
                let mut builder = auto::Builder::new(TokioExecutor::new());
                if h1_only {
                    builder = builder.http1_only();
                }
                let _ = match acceptor {
                    Some(acceptor) => match acceptor.accept(tcp).await {
                        Ok(tls) => builder.serve_connection(TokioIo::new(tls), service).await,
                        Err(_) => return,
                    },
                    None => builder.serve_connection(TokioIo::new(tcp), service).await,
                };
            });
        }
    }
}

#[derive(Clone, Copy)]
enum Method {
    SayHello,
    SayHelloStream,
    Collect,
    Chat,
}

async fn handle(shared: Arc<Shared>, req: Request<Incoming>) -> Result<Response<Body>, Infallible> {
    let path = req.uri().path().to_owned();
    if path.starts_with(REFLECTION) {
        shared.reflection_calls.fetch_add(1, Ordering::SeqCst);
        return match &shared.reflection {
            Some((prefix, service)) if path.starts_with(prefix) => {
                service.clone().oneshot(req).await
            }
            _ => Ok(unimplemented(&path)),
        };
    }

    let method = match path.strip_prefix(GREETER) {
        Some("SayHello") => Some(Method::SayHello),
        Some("SayHelloStream") => Some(Method::SayHelloStream),
        Some("Collect") => Some(Method::Collect),
        Some("Chat") => Some(Method::Chat),
        _ => None,
    };
    let metadata = req
        .headers()
        .iter()
        .map(|(name, value)| {
            let value = String::from_utf8_lossy(value.as_bytes()).into_owned();
            (name.as_str().to_owned(), value)
        })
        .collect();
    let index = {
        let mut calls = shared.calls.lock().expect("calls lock");
        calls.push(RecordedCall {
            path: path.clone(),
            metadata,
            messages: Vec::new(),
            cancelled: false,
        });
        calls.len() - 1
    };
    let Some(method) = method else {
        return Ok(unimplemented(&path));
    };

    let mut headers = HeaderMap::new();
    headers.insert(
        http::header::CONTENT_TYPE,
        HeaderValue::from_static("application/grpc"),
    );
    if let Some(trace) = req.headers().get("x-trace") {
        headers.insert("x-echo-trace", trace.clone());
    }
    let compress = req.headers().get("x-compress").is_some_and(|v| v == "1");
    if compress {
        headers.insert("grpc-encoding", HeaderValue::from_static("gzip"));
    }
    let (tx, rx) = mpsc::channel(4);
    let call = Call {
        shared,
        index,
        body: req.into_body(),
        buf: BytesMut::new(),
        tx,
        compress,
    };
    tokio::spawn(call.run(method));
    let mut response = Response::new(Body::new(FrameBody(rx)));
    *response.headers_mut() = headers;
    Ok(response)
}

fn unimplemented(path: &str) -> Response<Body> {
    Status::unimplemented(format!("unknown method {path}")).into_http()
}

/// Response body fed frame by frame by a [`Call`]; dropped by hyper when the client resets.
struct FrameBody(mpsc::Receiver<Frame<Bytes>>);

impl hyper::body::Body for FrameBody {
    type Data = Bytes;
    type Error = Infallible;

    fn poll_frame(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Bytes>, Infallible>>> {
        self.0.poll_recv(cx).map(|frame| frame.map(Ok))
    }
}

/// Why a call stops before its OK status.
enum Stop {
    Cancelled,
    Status(Status),
}

/// `google.rpc.Status`, sent in `grpc-status-details-bin`.
#[derive(Clone, PartialEq, prost::Message)]
struct RpcStatus {
    #[prost(int32, tag = "1")]
    code: i32,
    #[prost(string, tag = "2")]
    message: String,
}

struct Call {
    shared: Arc<Shared>,
    index: usize,
    body: Incoming,
    buf: BytesMut,
    tx: mpsc::Sender<Frame<Bytes>>,
    compress: bool,
}

impl Call {
    async fn run(mut self, method: Method) {
        let result = match method {
            Method::SayHello => self.say_hello().await,
            Method::SayHelloStream => self.say_hello_stream().await,
            Method::Collect => self.collect().await,
            Method::Chat => self.chat().await,
        };
        let cancelled = match result {
            Ok(()) => self.finish(Status::ok("")).await.is_err(),
            Err(Stop::Status(status)) => self.finish(status).await.is_err(),
            Err(Stop::Cancelled) => true,
        };
        self.shared.calls.lock().expect("calls lock")[self.index].cancelled = cancelled;
    }

    async fn say_hello(&mut self) -> Result<(), Stop> {
        let name = self.all().await?.first().map(name_of).unwrap_or_default();
        let message = match name.as_str() {
            "fail" => {
                let details = RpcStatus {
                    code: Code::InvalidArgument as i32,
                    message: FAIL_MESSAGE.to_owned(),
                };
                let details = Bytes::from(details.encode_to_vec());
                return Err(Stop::Status(Status::with_details(
                    Code::InvalidArgument,
                    FAIL_MESSAGE,
                    details,
                )));
            }
            "slow" => {
                self.pause(SLOW).await?;
                format!("Hello {name}")
            }
            "big" => "x".repeat(BIG_BYTES),
            _ => format!("Hello {name}"),
        };
        self.send_reply(json!({"message": message, "at": AT, "count": "1"}))
            .await
    }

    async fn say_hello_stream(&mut self) -> Result<(), Stop> {
        let Some(request) = self.next().await? else {
            return Ok(());
        };
        let name = name_of(&request);
        let times = request
            .get_field_by_name("times")
            .and_then(|v| v.as_i32())
            .unwrap_or(0);
        for i in 1..=times {
            if i > 1 {
                self.pause(STREAM_GAP).await?;
            }
            self.send_reply(json!({"message": format!("Hello {name} ({i})")}))
                .await?;
        }
        Ok(())
    }

    async fn collect(&mut self) -> Result<(), Stop> {
        let requests = self.all().await?;
        let names: Vec<String> = requests.iter().map(name_of).collect();
        let reply = json!({
            "message": format!("Hello {}", names.join(", ")),
            "count": requests.len().to_string(),
        });
        self.send_reply(reply).await
    }

    async fn chat(&mut self) -> Result<(), Stop> {
        while let Some(request) = self.next().await? {
            let message = format!("Hello {}", name_of(&request));
            self.send_reply(json!({"message": message})).await?;
        }
        Ok(())
    }

    /// Every request message until the client half-closes.
    async fn all(&mut self) -> Result<Vec<DynamicMessage>, Stop> {
        let mut requests = Vec::new();
        while let Some(request) = self.next().await? {
            requests.push(request);
        }
        Ok(requests)
    }

    /// The next request message, recorded; `None` once the client half-closed.
    async fn next(&mut self) -> Result<Option<DynamicMessage>, Stop> {
        loop {
            if self.buf.len() >= 5 {
                if self.buf[0] != 0 {
                    return Err(Stop::Status(Status::unimplemented("compressed requests")));
                }
                let len = u32::from_be_bytes([self.buf[1], self.buf[2], self.buf[3], self.buf[4]]);
                let end = 5 + len as usize;
                if self.buf.len() >= end {
                    let frame = self.buf.split_to(end);
                    let request = DynamicMessage::decode(self.shared.request.clone(), &frame[5..])
                        .map_err(|e| Stop::Status(Status::invalid_argument(e.to_string())))?;
                    let json = serde_json::to_value(&request).expect("request as JSON");
                    let mut calls = self.shared.calls.lock().expect("calls lock");
                    calls[self.index].messages.push(json);
                    return Ok(Some(request));
                }
            }
            match self.body.frame().await {
                Some(Ok(frame)) => {
                    if let Ok(data) = frame.into_data() {
                        self.buf.extend_from_slice(&data);
                    }
                }
                Some(Err(_)) => return Err(Stop::Cancelled),
                None if self.buf.is_empty() => return Ok(None),
                None => return Err(Stop::Status(Status::internal("truncated request message"))),
            }
        }
    }

    async fn pause(&self, duration: Duration) -> Result<(), Stop> {
        tokio::select! {
            () = tokio::time::sleep(duration) => Ok(()),
            () = self.tx.closed() => Err(Stop::Cancelled),
        }
    }

    async fn send_reply(&self, reply: Value) -> Result<(), Stop> {
        let reply = DynamicMessage::deserialize(self.shared.reply.clone(), reply)
            .expect("fixture reply is a HelloReply");
        let mut payload = reply.encode_to_vec();
        if self.compress {
            payload = gzip(&payload);
        }
        let mut frame = BytesMut::with_capacity(5 + payload.len());
        frame.put_u8(u8::from(self.compress));
        frame.put_u32(u32::try_from(payload.len()).expect("reply under 4 GiB"));
        frame.extend_from_slice(&payload);
        self.tx
            .send(Frame::data(frame.freeze()))
            .await
            .map_err(|_| Stop::Cancelled)
    }

    async fn finish(&self, status: Status) -> Result<(), Stop> {
        let mut trailers = HeaderMap::new();
        status.add_header(&mut trailers).expect("status headers");
        trailers.insert("x-served-by", HeaderValue::from_static("fixture"));
        self.tx
            .send(Frame::trailers(trailers))
            .await
            .map_err(|_| Stop::Cancelled)
    }
}

fn name_of(request: &DynamicMessage) -> String {
    request
        .get_field_by_name("name")
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_default()
}

/// gzip member made of stored (uncompressed) deflate blocks.
fn gzip(data: &[u8]) -> Vec<u8> {
    let mut out = vec![0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 0xff];
    if data.is_empty() {
        out.extend([1, 0, 0, 0xff, 0xff]);
    }
    let mut chunks = data.chunks(usize::from(u16::MAX)).peekable();
    while let Some(chunk) = chunks.next() {
        let len = u16::try_from(chunk.len()).expect("stored block length");
        out.push(u8::from(chunks.peek().is_none()));
        out.extend(len.to_le_bytes());
        out.extend((!len).to_le_bytes());
        out.extend(chunk);
    }
    out.extend(crc32(data).to_le_bytes());
    out.extend((data.len() as u32).to_le_bytes());
    out
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = !0u32;
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = if crc & 1 == 1 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

#[cfg(test)]
#[path = "fixture/tests.rs"]
mod tests;
