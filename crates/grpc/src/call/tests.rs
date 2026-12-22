#![cfg(feature = "fixture")]

use std::collections::VecDeque;
use std::convert::Infallible;
use std::path::PathBuf;
use std::pin::Pin;
use std::task::{Context, Poll};
use std::time::{Duration, Instant};

use bytes::Bytes;
use http::{HeaderMap, HeaderValue};
use http_body_util::BodyExt;
use hyper::body::{Frame, Incoming};
use hyper::service::service_fn;
use hyper_util::rt::{TokioExecutor, TokioIo};
use prost::Message as _;
use prost_reflect::{DynamicMessage, MethodDescriptor};
use sendrook_http::{SendOptions, h2_connect};
use sendrook_model::{GrpcStatus, RequestSettings};
use serde_json::{Value, json};
use tokio::net::TcpListener;
use tokio::sync::mpsc;
use tokio::time::timeout;
use tokio_util::sync::CancellationToken;
use tonic::metadata::MetadataMap;
use url::Url;

use crate::call::{self, CallEvent, CallHandle, MAX_MESSAGE_BYTES};
use crate::channel::Channel;
use crate::error::GrpcError;
use crate::fixture::{self, Fixture, FixtureOptions, RecordedCall};
use crate::{json, proto};

fn method(name: &str) -> MethodDescriptor {
    let pool = proto::compile(
        &fixture::proto_dir(),
        &[PathBuf::from("greeter.proto")],
        &[],
        None,
    )
    .unwrap();
    let service = pool.get_service_by_name("helloworld.Greeter").unwrap();
    service.methods().find(|m| m.name() == name).unwrap()
}

fn request(method: &MethodDescriptor, text: &str) -> DynamicMessage {
    json::to_message(method.input(), text).unwrap()
}

/// Starts `helloworld.Greeter/<name>` on a fresh connection to `fixture`.
async fn start(
    fixture: &Fixture,
    name: &str,
    metadata: &[(&str, &str)],
    first: Option<&str>,
    deadline: Option<Duration>,
    cancel: CancellationToken,
) -> Result<CallHandle, GrpcError> {
    let url = Url::parse(&fixture.url()).unwrap();
    let settings = RequestSettings::default().effective();
    let conn = h2_connect::<tonic::body::Body>(
        &url,
        &settings,
        &SendOptions::default(),
        CancellationToken::new(),
    )
    .await
    .unwrap();
    let method = method(name);
    let first = first.map(|text| request(&method, text));
    let metadata = metadata
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect();
    call::start(
        Channel::new(conn),
        method,
        metadata,
        first,
        deadline,
        cancel,
    )
}

/// The next event after the response headers.
async fn next(events: &mut mpsc::Receiver<CallEvent>) -> CallEvent {
    loop {
        let event = timeout(Duration::from_secs(5), events.recv())
            .await
            .expect("an event within 5 s")
            .expect("the call ends with a status or a failure");
        if !matches!(event, CallEvent::Headers { .. }) {
            return event;
        }
    }
}

/// Events up to and including the final `Status` or `Failed`.
async fn until_end(events: &mut mpsc::Receiver<CallEvent>) -> Vec<CallEvent> {
    let mut seen = Vec::new();
    loop {
        let event = next(events).await;
        let end = matches!(event, CallEvent::Status(_) | CallEvent::Failed(_));
        seen.push(event);
        if end {
            return seen;
        }
    }
}

fn messages(events: &[CallEvent]) -> Vec<Value> {
    events
        .iter()
        .filter_map(|event| match event {
            CallEvent::Message { json, .. } => Some(serde_json::from_str(json).unwrap()),
            _ => None,
        })
        .collect()
}

fn status(events: &[CallEvent]) -> &GrpcStatus {
    match events.last() {
        Some(CallEvent::Status(status)) => status,
        _ => panic!("the call ended without a status"),
    }
}

/// The error of a call refused by `start` or ended by `Failed`.
async fn failure(started: Result<CallHandle, GrpcError>) -> GrpcError {
    match started {
        Err(error) => error,
        Ok(mut call) => match until_end(&mut call.events).await.pop() {
            Some(CallEvent::Failed(error)) => error,
            _ => panic!("the call ended without a failure"),
        },
    }
}

async fn unary(fixture: &Fixture, metadata: &[(&str, &str)], first: &str) -> Vec<CallEvent> {
    let mut call = start(
        fixture,
        "SayHello",
        metadata,
        Some(first),
        None,
        CancellationToken::new(),
    )
    .await
    .unwrap();
    until_end(&mut call.events).await
}

fn only_call(fixture: &Fixture) -> RecordedCall {
    let calls = fixture.calls();
    assert_eq!(calls.len(), 1);
    calls.into_iter().next().unwrap()
}

/// Numeric argument of `error`, whether rendered as `12` or `"12"`.
fn number(error: &GrpcError, key: &str) -> u64 {
    let args = error.args();
    let value = args.get(key).unwrap_or_else(|| panic!("argument {key}"));
    value.trim_matches('"').parse().unwrap()
}

fn header<'a>(call: &'a RecordedCall, name: &str) -> Option<&'a str> {
    call.metadata
        .iter()
        .find(|(k, _)| k == name)
        .map(|(_, v)| v.as_str())
}

#[tokio::test]
async fn ac07_b_server_receives_metadata_and_grpc_headers() {
    let fixture = fixture::spawn(FixtureOptions::default());
    let sent = [("x-trace", "t1"), ("authorization", "Bearer k-9f2c")];
    unary(&fixture, &sent, r#"{"name":"Sendrook"}"#).await;

    let call = only_call(&fixture);
    assert_eq!(call.path, "/helloworld.Greeter/SayHello");
    let expected = [
        ("x-trace", "t1"),
        ("authorization", "Bearer k-9f2c"),
        ("content-type", "application/grpc"),
        ("te", "trailers"),
    ];
    for (name, value) in expected {
        assert_eq!(header(&call, name), Some(value), "{name}");
    }
    let agent = header(&call, "user-agent").unwrap_or_default();
    assert!(agent.starts_with("sendrook/"), "user-agent {agent}");
}

#[tokio::test]
async fn ac07_d_unary_reply_is_one_proto3_json_message() {
    let fixture = fixture::spawn(FixtureOptions::default());
    let events = unary(&fixture, &[], r#"{"name":"Sendrook"}"#).await;
    assert_eq!(
        messages(&events),
        [json!({"message": "Hello Sendrook", "at": "2026-12-14T00:00:00Z", "count": "1"})]
    );
    // A received data message: the first event, its JSON preview on one line.
    match &events[0] {
        CallEvent::Message { json, .. } => assert!(!json.contains('\n'), "{json}"),
        _ => panic!("the reply arrives as a message event"),
    }
}

#[tokio::test]
async fn ac07_e_ok_status_with_trailers_ends_the_call() {
    let fixture = fixture::spawn(FixtureOptions::default());
    let events = unary(&fixture, &[], r#"{"name":"Sendrook"}"#).await;
    let status = status(&events);
    assert_eq!(
        (status.code, status.name.as_str(), status.message.as_str()),
        (0, "OK", "")
    );
    assert!(
        status
            .trailers
            .contains(&("x-served-by".to_owned(), "fixture".to_owned()))
    );
}

#[tokio::test]
async fn ac07_i_binary_metadata_is_base64_checked_and_decoded() {
    let fixture = fixture::spawn(FixtureOptions::default());
    let started = start(
        &fixture,
        "SayHello",
        &[("x-bin-bin", "!!")],
        Some(r#"{"name":"Sendrook"}"#),
        None,
        CancellationToken::new(),
    )
    .await;
    let error = failure(started).await;
    assert_eq!(error.code(), "grpc.metadata_invalid");
    assert_eq!(error.args()["name"], "x-bin-bin");

    let fixture = fixture::spawn(FixtureOptions::default());
    unary(&fixture, &[("x-raw-bin", "AQI=")], r#"{"name":"Sendrook"}"#).await;
    let call = only_call(&fixture);
    let mut headers = HeaderMap::new();
    let wire = header(&call, "x-raw-bin").expect("x-raw-bin sent");
    headers.insert("x-raw-bin", HeaderValue::from_str(wire).unwrap());
    let bytes = MetadataMap::from_headers(headers)
        .get_bin("x-raw-bin")
        .unwrap()
        .to_bytes()
        .unwrap();
    assert_eq!(&bytes[..], [1, 2]);
}

#[tokio::test]
async fn ac08_a_server_stream_yields_replies_in_order_then_ok() {
    let fixture = fixture::spawn(FixtureOptions::default());
    let mut call = start(
        &fixture,
        "SayHelloStream",
        &[],
        Some(r#"{"name":"Sendrook","times":3}"#),
        None,
        CancellationToken::new(),
    )
    .await
    .unwrap();
    let mut events = Vec::new();
    let mut at = Vec::new();
    loop {
        let event = next(&mut call.events).await;
        if matches!(event, CallEvent::Message { .. }) {
            at.push(Instant::now());
        }
        let end = matches!(event, CallEvent::Status(_) | CallEvent::Failed(_));
        events.push(event);
        if end {
            break;
        }
    }
    let replies: Vec<Value> = messages(&events)
        .into_iter()
        .map(|reply| reply["message"].clone())
        .collect();
    assert_eq!(
        replies,
        [
            "Hello Sendrook (1)",
            "Hello Sendrook (2)",
            "Hello Sendrook (3)"
        ]
    );
    assert!(at.windows(2).all(|pair| pair[0] <= pair[1]));
    // The fixture sends 100 ms apart; a busy runner may receive one reply late, which
    // shrinks one gap, but a batched delivery would put all three at the same instant.
    assert!(at[2] - at[0] >= Duration::from_millis(100), "{at:?}");
    assert_eq!(status(&events).code, 0);
}

#[tokio::test]
async fn ac08_b_client_stream_replies_once_after_half_close() {
    let fixture = fixture::spawn(FixtureOptions::default());
    let collect = method("Collect");
    let mut call = start(
        &fixture,
        "Collect",
        &[],
        Some(r#"{"name":"a"}"#),
        None,
        CancellationToken::new(),
    )
    .await
    .unwrap();
    let input = call.input.take().expect("client stream takes input");
    for text in [r#"{"name":"b"}"#, r#"{"name":"c"}"#] {
        input.send(request(&collect, text)).await.unwrap();
    }
    drop(input);

    let events = until_end(&mut call.events).await;
    let replies = messages(&events);
    assert_eq!(replies.len(), 1);
    assert_eq!(replies[0]["message"], "Hello a, b, c");
    assert_eq!(replies[0]["count"], "3");
    assert_eq!(status(&events).code, 0);
}

#[tokio::test]
async fn ac08_c_bidi_answers_each_send_before_the_next() {
    let fixture = fixture::spawn(FixtureOptions::default());
    let chat = method("Chat");
    let mut call = start(&fixture, "Chat", &[], None, None, CancellationToken::new())
        .await
        .unwrap();
    let input = call.input.take().expect("bidi takes input");
    for name in ["x", "y"] {
        let text = json!({ "name": name }).to_string();
        input.send(request(&chat, &text)).await.unwrap();
        let event = next(&mut call.events).await;
        assert_eq!(
            messages(std::slice::from_ref(&event)),
            [json!({ "message": format!("Hello {name}") })]
        );
    }
    drop(input);

    let events = until_end(&mut call.events).await;
    assert!(messages(&events).is_empty());
    assert_eq!(status(&events).code, 0);
}

#[tokio::test]
async fn ac08_e_cancel_mid_stream_resets_it_within_1_s() {
    let fixture = fixture::spawn(FixtureOptions::default());
    let cancel = CancellationToken::new();
    let mut call = start(
        &fixture,
        "SayHelloStream",
        &[],
        Some(r#"{"name":"Sendrook","times":3}"#),
        None,
        cancel.clone(),
    )
    .await
    .unwrap();
    assert!(matches!(
        next(&mut call.events).await,
        CallEvent::Message { .. }
    ));

    cancel.cancel();
    let cancelled_at = Instant::now();
    while !only_call(&fixture).cancelled {
        assert!(
            cancelled_at.elapsed() <= Duration::from_secs(1),
            "server saw no reset within 1 s"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    drop(call);
}

#[tokio::test]
async fn ac09_a_error_status_carries_message_and_details() {
    let fixture = fixture::spawn(FixtureOptions::default());
    let events = unary(&fixture, &[], r#"{"name":"fail"}"#).await;
    let status = status(&events);
    assert_eq!(
        (status.code, status.name.as_str(), status.message.as_str()),
        (3, "INVALID_ARGUMENT", "name must not be fail")
    );
    let details: Value =
        serde_json::from_str(status.details_json.as_deref().expect("details_json")).unwrap();
    assert_eq!(details["code"], 3);
}

#[tokio::test]
async fn ac09_b_deadline_is_sent_and_enforced() {
    let fixture = fixture::spawn(FixtureOptions::default());
    let opened = Instant::now();
    let mut call = start(
        &fixture,
        "SayHello",
        &[],
        Some(r#"{"name":"slow"}"#),
        Some(Duration::from_millis(500)),
        CancellationToken::new(),
    )
    .await
    .unwrap();
    let events = until_end(&mut call.events).await;
    let status = status(&events);
    assert_eq!(
        (status.code, status.name.as_str()),
        (4, "DEADLINE_EXCEEDED")
    );
    assert!(opened.elapsed() <= Duration::from_millis(1500));
    assert_eq!(header(&only_call(&fixture), "grpc-timeout"), Some("500m"));
}

#[tokio::test]
async fn ac09_c_no_deadline_sends_no_grpc_timeout() {
    let fixture = fixture::spawn(FixtureOptions::default());
    unary(&fixture, &[], r#"{"name":"Sendrook"}"#).await;
    assert_eq!(header(&only_call(&fixture), "grpc-timeout"), None);
}

#[tokio::test]
async fn ac09_d_reply_above_16_mib_fails_too_large() {
    assert_eq!(MAX_MESSAGE_BYTES, 16 * 1024 * 1024);
    let fixture = fixture::spawn(FixtureOptions::default());
    let started = start(
        &fixture,
        "SayHello",
        &[],
        Some(r#"{"name":"big"}"#),
        None,
        CancellationToken::new(),
    )
    .await;
    let error = failure(started).await;
    assert_eq!(error.code(), "grpc.message_too_large");
    let max = number(&error, "max");
    assert_eq!(max, 16_777_216);
    assert!(number(&error, "bytes") > max);
}

#[tokio::test]
async fn ac09_e_compressed_reply_is_unsupported() {
    let fixture = fixture::spawn(FixtureOptions::default());
    let started = start(
        &fixture,
        "SayHello",
        &[("x-compress", "1")],
        Some(r#"{"name":"Sendrook"}"#),
        None,
        CancellationToken::new(),
    )
    .await;
    let error = failure(started).await;
    assert_eq!(error.code(), "grpc.compression_unsupported");
    assert_eq!(error.args()["encoding"], "gzip");
}

/// A response body of fixed frames.
struct Frames(VecDeque<Frame<Bytes>>);

impl hyper::body::Body for Frames {
    type Data = Bytes;
    type Error = Infallible;

    fn poll_frame(
        mut self: Pin<&mut Self>,
        _: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Bytes>, Infallible>>> {
        Poll::Ready(self.0.pop_front().map(Ok))
    }
}

/// An h2c server whose `Collect` reads every request message before it sends any
/// response header (as grpc-go does), then answers `Hello <names>` with status 0.
async fn headers_after_half_close() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("grpc://{}", listener.local_addr().unwrap());
    tokio::spawn(async move {
        let (tcp, _) = listener.accept().await.unwrap();
        let service = service_fn(|req: http::Request<Incoming>| async move {
            let collect = method("Collect");
            let mut body = req.into_body().collect().await.unwrap().to_bytes();
            let mut names = Vec::new();
            while body.len() >= 5 {
                let len = u32::from_be_bytes(body[1..5].try_into().unwrap()) as usize;
                let message = DynamicMessage::decode(collect.input(), &body[5..5 + len]).unwrap();
                let value: Value = serde_json::from_str(&json::to_json(&message)).unwrap();
                names.push(value["name"].as_str().unwrap().to_owned());
                body = body.slice(5 + len..);
            }
            let text = json!({"message": format!("Hello {}", names.join(", "))}).to_string();
            let reply = json::to_message(collect.output(), &text)
                .unwrap()
                .encode_to_vec();
            let mut frame = vec![0u8];
            frame.extend_from_slice(&(reply.len() as u32).to_be_bytes());
            frame.extend_from_slice(&reply);
            let mut trailers = HeaderMap::new();
            trailers.insert("grpc-status", HeaderValue::from_static("0"));
            let frames = [Frame::data(Bytes::from(frame)), Frame::trailers(trailers)];
            let response = http::Response::builder()
                .header("content-type", "application/grpc")
                .body(Frames(frames.into()))
                .unwrap();
            Ok::<_, Infallible>(response)
        });
        let _ = hyper::server::conn::http2::Builder::new(TokioExecutor::new())
            .serve_connection(TokioIo::new(tcp), service)
            .await;
    });
    url
}

#[tokio::test]
async fn ac08_b_client_stream_sends_before_the_server_sends_headers() {
    let url = Url::parse(&headers_after_half_close().await).unwrap();
    let settings = RequestSettings::default().effective();
    let conn = h2_connect::<tonic::body::Body>(
        &url,
        &settings,
        &SendOptions::default(),
        CancellationToken::new(),
    )
    .await
    .unwrap();
    let collect = method("Collect");
    let first = Some(request(&collect, r#"{"name":"a"}"#));
    let cancel = CancellationToken::new();
    let mut call = call::start(
        Channel::new(conn),
        collect.clone(),
        vec![],
        first,
        None,
        cancel,
    )
    .unwrap();
    let input = call.input.take().expect("client stream takes input");
    for text in [r#"{"name":"b"}"#, r#"{"name":"c"}"#] {
        let sent = timeout(Duration::from_secs(1), input.send(request(&collect, text)));
        sent.await
            .expect("sent before any response header")
            .unwrap();
    }
    drop(input);

    let events = until_end(&mut call.events).await;
    assert_eq!(messages(&events), [json!({"message": "Hello a, b, c"})]);
    assert_eq!(status(&events).code, 0);
}

/// An h2c server answering every request with HTTP `status` and no gRPC status.
async fn http_status_server(status: u16) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("grpc://{}", listener.local_addr().unwrap());
    tokio::spawn(async move {
        let (tcp, _) = listener.accept().await.unwrap();
        let service = service_fn(move |_: http::Request<Incoming>| async move {
            let response = http::Response::builder()
                .status(status)
                .body(Frames(VecDeque::new()))
                .unwrap();
            Ok::<_, Infallible>(response)
        });
        let _ = hyper::server::conn::http2::Builder::new(TokioExecutor::new())
            .serve_connection(TokioIo::new(tcp), service)
            .await;
    });
    url
}

#[tokio::test]
async fn the_response_head_carries_the_real_http_status() {
    let url = Url::parse(&http_status_server(404).await).unwrap();
    let settings = RequestSettings::default().effective();
    let conn = h2_connect::<tonic::body::Body>(
        &url,
        &settings,
        &SendOptions::default(),
        CancellationToken::new(),
    )
    .await
    .unwrap();
    let say_hello = method("SayHello");
    let first = Some(request(&say_hello, r#"{"name":"a"}"#));
    let cancel = CancellationToken::new();
    let mut call = call::start(Channel::new(conn), say_hello, vec![], first, None, cancel).unwrap();
    let head = timeout(Duration::from_secs(5), call.events.recv())
        .await
        .unwrap()
        .unwrap();
    match head {
        CallEvent::Headers { status, reason, .. } => {
            assert_eq!(status, 404);
            assert_eq!(reason, "Not Found");
        }
        other => panic!("{other:?}"),
    }
}
