use std::time::Instant;

use http_body_util::Full;
use hyper::client::conn::http2::{self, SendRequest};
use prost_reflect::Kind;
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, ServerName};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::TcpStream;
use tonic_reflection::pb::v1;

use super::*;

const SAY_HELLO: &str = "/helloworld.Greeter/SayHello";

fn pool() -> DescriptorPool {
    let files = protox::compile(["greeter.proto"], [proto_dir()]).unwrap();
    DescriptorPool::from_file_descriptor_set(files).unwrap()
}

fn grpc_frame(flag: u8, payload: &[u8]) -> Bytes {
    let mut out = BytesMut::new();
    out.put_u8(flag);
    out.put_u32(payload.len() as u32);
    out.extend_from_slice(payload);
    out.freeze()
}

fn hello_requests(requests: &[Value]) -> Bytes {
    let desc = pool()
        .get_message_by_name("helloworld.HelloRequest")
        .unwrap();
    let mut out = BytesMut::new();
    for request in requests {
        let message = DynamicMessage::deserialize(desc.clone(), request.clone()).unwrap();
        out.extend_from_slice(&grpc_frame(0, &message.encode_to_vec()));
    }
    out.freeze()
}

fn hello_reply(payload: &[u8]) -> Value {
    let desc = pool().get_message_by_name("helloworld.HelloReply").unwrap();
    serde_json::to_value(DynamicMessage::decode(desc, payload).unwrap()).unwrap()
}

struct Reply {
    headers: HeaderMap,
    /// `(compressed flag, payload)` of each response message.
    frames: Vec<(u8, Bytes)>,
    trailers: HeaderMap,
}

impl Reply {
    /// `grpc-status` from the trailers, or from the headers of a trailers-only response.
    fn status(&self) -> &str {
        let value = self
            .trailers
            .get("grpc-status")
            .or(self.headers.get("grpc-status"));
        value.expect("grpc-status").to_str().unwrap()
    }

    fn replies(&self) -> Vec<Value> {
        self.frames
            .iter()
            .map(|(_, payload)| hello_reply(payload))
            .collect()
    }
}

async fn handshake<T>(io: T) -> SendRequest<Full<Bytes>>
where
    T: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let (sender, conn) = http2::handshake(TokioExecutor::new(), TokioIo::new(io))
        .await
        .unwrap();
    tokio::spawn(conn);
    sender
}

async fn h2c(fixture: &Fixture) -> SendRequest<Full<Bytes>> {
    handshake(TcpStream::connect(fixture.addr).await.unwrap()).await
}

fn tls_client(fixture: &Fixture) -> (tokio_rustls::TlsConnector, ServerName<'static>) {
    let mut roots = rustls::RootCertStore::empty();
    let pem = fixture.ca_pem.as_ref().expect("ca_pem with tls");
    roots
        .add(CertificateDer::from_pem_slice(pem.as_bytes()).unwrap())
        .unwrap();
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let mut config = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_root_certificates(roots)
        .with_no_client_auth();
    config.alpn_protocols = vec![b"h2".to_vec()];
    let name = ServerName::try_from("localhost").unwrap();
    (tokio_rustls::TlsConnector::from(Arc::new(config)), name)
}

fn request(path: &str, metadata: &[(&str, &str)], body: Bytes) -> Request<Full<Bytes>> {
    let mut builder = Request::post(format!("http://localhost{path}"))
        .header("content-type", "application/grpc")
        .header("te", "trailers");
    for (name, value) in metadata {
        builder = builder.header(*name, *value);
    }
    builder.body(Full::new(body)).unwrap()
}

async fn call(
    sender: &mut SendRequest<Full<Bytes>>,
    path: &str,
    metadata: &[(&str, &str)],
    body: Bytes,
) -> Reply {
    let response = sender
        .send_request(request(path, metadata, body))
        .await
        .unwrap();
    let (parts, body) = response.into_parts();
    let collected = body.collect().await.unwrap();
    let trailers = collected.trailers().cloned().unwrap_or_default();
    let mut data = collected.to_bytes();
    let mut frames = Vec::new();
    while !data.is_empty() {
        let len = u32::from_be_bytes([data[1], data[2], data[3], data[4]]) as usize;
        let frame = data.split_to(5 + len);
        frames.push((frame[0], frame.slice(5..)));
    }
    Reply {
        headers: parts.headers,
        frames,
        trailers,
    }
}

async fn say_hello(fixture: &Fixture, metadata: &[(&str, &str)], name: &str) -> Reply {
    let mut sender = h2c(fixture).await;
    let body = hello_requests(&[json!({"name": name})]);
    call(&mut sender, SAY_HELLO, metadata, body).await
}

/// v1 and v1alpha messages share field numbers, so one encoding serves both paths.
fn list_services() -> Bytes {
    let request = v1::ServerReflectionRequest {
        host: String::new(),
        message_request: Some(v1::server_reflection_request::MessageRequest::ListServices(
            String::new(),
        )),
    };
    grpc_frame(0, &request.encode_to_vec())
}

fn service_names(reply: &Reply) -> Vec<String> {
    let (_, payload) = &reply.frames[0];
    let response = v1::ServerReflectionResponse::decode(payload.clone()).unwrap();
    match response.message_response {
        Some(v1::server_reflection_response::MessageResponse::ListServicesResponse(list)) => {
            list.service.into_iter().map(|s| s.name).collect()
        }
        other => panic!("unexpected reflection response {other:?}"),
    }
}

const V1_INFO: &str = "/grpc.reflection.v1.ServerReflection/ServerReflectionInfo";
const V1ALPHA_INFO: &str = "/grpc.reflection.v1alpha.ServerReflection/ServerReflectionInfo";

#[tokio::test]
async fn say_hello_replies_echoes_trace_and_records_call() {
    let fixture = spawn(FixtureOptions::default());
    assert_eq!(
        fixture.url(),
        format!("grpc://127.0.0.1:{}", fixture.addr.port())
    );
    assert_eq!(fixture.ca_pem, None);

    let reply = say_hello(&fixture, &[("x-trace", "t1")], "Sendrook").await;

    assert_eq!(reply.headers["x-echo-trace"], "t1");
    assert_eq!(reply.headers.get("grpc-encoding"), None);
    assert_eq!(
        reply.replies(),
        [json!({"message": "Hello Sendrook", "at": "2026-12-14T00:00:00Z", "count": "1"})]
    );
    assert_eq!(reply.status(), "0");
    assert_eq!(reply.trailers["x-served-by"], "fixture");

    let calls = fixture.calls();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].path, SAY_HELLO);
    assert!(
        calls[0]
            .metadata
            .contains(&("x-trace".to_owned(), "t1".to_owned()))
    );
    assert_eq!(calls[0].messages, [json!({"name": "Sendrook"})]);
    assert!(!calls[0].cancelled);
    assert_eq!(fixture.reflection_calls(), 0);
}

#[tokio::test]
async fn fail_returns_invalid_argument_with_status_details() {
    let fixture = spawn(FixtureOptions::default());
    let reply = say_hello(&fixture, &[], "fail").await;

    assert!(reply.frames.is_empty());
    assert_eq!(reply.trailers["x-served-by"], "fixture");
    let status = Status::from_header_map(&reply.trailers).expect("status in trailers");
    assert_eq!(status.code(), Code::InvalidArgument);
    assert_eq!(status.message(), "name must not be fail");
    let details = RpcStatus::decode(status.details()).unwrap();
    assert_eq!(
        details,
        RpcStatus {
            code: 3,
            message: "name must not be fail".to_owned()
        }
    );
}

#[tokio::test]
async fn slow_waits_and_reset_marks_call_cancelled() {
    let fixture = spawn(FixtureOptions::default());
    let mut sender = h2c(&fixture).await;
    let body = hello_requests(&[json!({"name": "slow"})]);
    let response = sender
        .send_request(request(SAY_HELLO, &[], body))
        .await
        .unwrap();
    let started = Instant::now();
    drop(response);

    while !fixture.calls()[0].cancelled {
        assert!(
            started.elapsed() < Duration::from_secs(1),
            "reset not seen within 1 s"
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }

    let started = Instant::now();
    let reply = say_hello(&fixture, &[], "slow").await;
    assert!(started.elapsed() >= Duration::from_secs(3));
    assert_eq!(reply.replies()[0]["message"], "Hello slow");
    assert!(!fixture.calls()[1].cancelled);
}

#[tokio::test]
async fn big_replies_with_a_17_mib_message() {
    let fixture = spawn(FixtureOptions::default());
    let reply = say_hello(&fixture, &[], "big").await;
    let message = reply.replies()[0]["message"].as_str().unwrap().len();
    assert_eq!(message, 17 * 1024 * 1024);
    assert_eq!(reply.status(), "0");
}

#[test]
fn crc32_matches_the_standard_check_value() {
    assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
}

/// Inflates a gzip member made of stored blocks and checks its CRC and size.
fn gunzip_stored(gz: &[u8]) -> Vec<u8> {
    assert_eq!(gz[..3], [0x1f, 0x8b, 8]);
    let mut at = 10;
    let mut out = Vec::new();
    loop {
        let last = gz[at] & 1 == 1;
        let len = usize::from(u16::from_le_bytes([gz[at + 1], gz[at + 2]]));
        at += 5;
        out.extend_from_slice(&gz[at..at + len]);
        at += len;
        if last {
            break;
        }
    }
    assert_eq!(gz[at..at + 4], crc32(&out).to_le_bytes());
    assert_eq!(gz[at + 4..], (out.len() as u32).to_le_bytes());
    out
}

#[test]
fn gzip_spans_several_stored_blocks() {
    let data: Vec<u8> = (0..200_000u32).map(|i| i as u8).collect();
    assert_eq!(gunzip_stored(&gzip(&data)), data);
    assert!(gunzip_stored(&gzip(b"")).is_empty());
}

#[tokio::test]
async fn x_compress_replies_gzip_encoded() {
    let fixture = spawn(FixtureOptions::default());
    let reply = say_hello(&fixture, &[("x-compress", "1")], "z").await;

    assert_eq!(reply.headers["grpc-encoding"], "gzip");
    let (flag, payload) = &reply.frames[0];
    assert_eq!(*flag, 1);
    assert_eq!(hello_reply(&gunzip_stored(payload))["message"], "Hello z");
}

#[tokio::test]
async fn say_hello_stream_sends_times_replies_100_ms_apart() {
    let fixture = spawn(FixtureOptions::default());
    let mut sender = h2c(&fixture).await;
    let body = hello_requests(&[json!({"name": "Sendrook", "times": 3})]);
    let started = Instant::now();
    let reply = call(&mut sender, "/helloworld.Greeter/SayHelloStream", &[], body).await;

    assert!(started.elapsed() >= Duration::from_millis(200));
    assert_eq!(
        reply.replies(),
        [
            json!({"message": "Hello Sendrook (1)"}),
            json!({"message": "Hello Sendrook (2)"}),
            json!({"message": "Hello Sendrook (3)"}),
        ]
    );
    assert_eq!(reply.status(), "0");
}

#[tokio::test]
async fn collect_joins_names_after_half_close() {
    let fixture = spawn(FixtureOptions::default());
    let mut sender = h2c(&fixture).await;
    let body = hello_requests(&[json!({"name": "a"}), json!({"name": "b"})]);
    let reply = call(&mut sender, "/helloworld.Greeter/Collect", &[], body).await;

    assert_eq!(
        reply.replies(),
        [json!({"message": "Hello a, b", "count": "2"})]
    );
    assert_eq!(
        fixture.calls()[0].messages,
        [json!({"name": "a"}), json!({"name": "b"})]
    );
}

#[tokio::test]
async fn chat_answers_each_message() {
    let fixture = spawn(FixtureOptions::default());
    let mut sender = h2c(&fixture).await;
    let body = hello_requests(&[json!({"name": "a"}), json!({"name": "b"})]);
    let reply = call(&mut sender, "/helloworld.Greeter/Chat", &[], body).await;

    assert_eq!(
        reply.replies(),
        [json!({"message": "Hello a"}), json!({"message": "Hello b"})]
    );
    assert_eq!(reply.status(), "0");
}

#[tokio::test]
async fn unknown_method_is_unimplemented_and_recorded() {
    let fixture = spawn(FixtureOptions::default());
    let mut sender = h2c(&fixture).await;
    let reply = call(&mut sender, "/helloworld.Greeter/Nope", &[], Bytes::new()).await;

    assert_eq!(reply.status(), "12");
    assert_eq!(fixture.calls()[0].path, "/helloworld.Greeter/Nope");
}

#[tokio::test]
async fn reflection_v1_lists_greeter() {
    let fixture = spawn(FixtureOptions::default());
    let mut sender = h2c(&fixture).await;

    let reply = call(&mut sender, V1_INFO, &[], list_services()).await;
    assert!(service_names(&reply).contains(&"helloworld.Greeter".to_owned()));
    let alpha = call(&mut sender, V1ALPHA_INFO, &[], list_services()).await;
    assert_eq!(alpha.status(), "12");

    assert_eq!(fixture.reflection_calls(), 2);
    assert!(fixture.calls().is_empty());
}

#[tokio::test]
async fn reflection_v1alpha_answers_after_v1_unimplemented() {
    let fixture = spawn(FixtureOptions {
        reflection: Reflection::V1Alpha,
        ..FixtureOptions::default()
    });
    let mut sender = h2c(&fixture).await;

    let v1 = call(&mut sender, V1_INFO, &[], list_services()).await;
    assert_eq!(v1.status(), "12");
    let alpha = call(&mut sender, V1ALPHA_INFO, &[], list_services()).await;
    assert!(service_names(&alpha).contains(&"helloworld.Greeter".to_owned()));
}

#[tokio::test]
async fn reflection_none_answers_unimplemented() {
    let fixture = spawn(FixtureOptions {
        reflection: Reflection::None,
        ..FixtureOptions::default()
    });
    let mut sender = h2c(&fixture).await;

    for path in [V1_INFO, V1ALPHA_INFO] {
        assert_eq!(
            call(&mut sender, path, &[], list_services()).await.status(),
            "12"
        );
    }
    assert_eq!(fixture.reflection_calls(), 2);
}

#[tokio::test]
async fn tls_serves_h2_with_a_localhost_certificate() {
    let fixture = spawn(FixtureOptions {
        tls: true,
        ..FixtureOptions::default()
    });
    assert_eq!(
        fixture.url(),
        format!("grpcs://localhost:{}", fixture.addr.port())
    );

    let (connector, name) = tls_client(&fixture);
    let tcp = TcpStream::connect(fixture.addr).await.unwrap();
    let tls = connector.connect(name, tcp).await.unwrap();
    assert_eq!(tls.get_ref().1.alpn_protocol(), Some(&b"h2"[..]));

    let mut sender = handshake(tls).await;
    let body = hello_requests(&[json!({"name": "tls"})]);
    let reply = call(&mut sender, SAY_HELLO, &[], body).await;
    assert_eq!(reply.replies()[0]["message"], "Hello tls");
}

#[tokio::test]
async fn h1_only_negotiates_no_h2() {
    let fixture = spawn(FixtureOptions {
        tls: true,
        h1_only: true,
        ..FixtureOptions::default()
    });
    let (connector, name) = tls_client(&fixture);
    let tcp = TcpStream::connect(fixture.addr).await.unwrap();
    let tls = connector.connect(name, tcp).await.unwrap();
    assert_eq!(tls.get_ref().1.alpn_protocol(), None);
}

#[test]
fn proto_files_compile_and_broken_fails_to_parse() {
    let pool = pool();
    let greeter = pool.get_service_by_name("helloworld.Greeter").unwrap();
    let kinds: Vec<(String, bool, bool)> = greeter
        .methods()
        .map(|m| {
            (
                m.name().to_owned(),
                m.is_client_streaming(),
                m.is_server_streaming(),
            )
        })
        .collect();
    assert_eq!(
        kinds,
        [
            ("SayHello".to_owned(), false, false),
            ("SayHelloStream".to_owned(), false, true),
            ("Collect".to_owned(), true, false),
            ("Chat".to_owned(), true, true),
        ]
    );
    let request = pool.get_message_by_name("helloworld.HelloRequest").unwrap();
    let meta = request.get_field_by_name("meta").unwrap();
    assert!(matches!(meta.kind(), Kind::Message(m) if m.full_name() == "common.Meta"));
    assert!(pool.get_enum_by_name("common.Level").is_some());

    let error = protox::compile(["broken.proto"], [proto_dir()]).unwrap_err();
    assert!(error.is_parse(), "{error}");
    assert_eq!(error.file(), Some("broken.proto"));
}
