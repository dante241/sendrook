#![cfg(feature = "fixture")]

use std::convert::Infallible;
use std::sync::{Arc, Mutex};

use http::HeaderMap;
use hyper::body::Incoming;
use hyper::service::service_fn;
use hyper_util::rt::{TokioExecutor, TokioIo};
use sendrook_http::{SendOptions, h2_connect};
use sendrook_model::{GrpcMethodInfo, GrpcMethodKind, GrpcServiceInfo, RequestSettings};
use tokio::net::TcpListener;
use tokio_util::sync::CancellationToken;
use url::Url;

use crate::channel::Channel;
use crate::fixture::{self, FixtureOptions, Reflection};
use crate::reflection::fetch;
use crate::services::services;

async fn channel(url: &str) -> Channel {
    let url = Url::parse(url).unwrap();
    let settings = RequestSettings::default().effective();
    let conn = h2_connect::<tonic::body::Body>(
        &url,
        &settings,
        &SendOptions::default(),
        CancellationToken::new(),
    )
    .await
    .unwrap();
    Channel::new(conn)
}

fn metadata(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    pairs
        .iter()
        .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
        .collect()
}

fn greeter() -> Vec<GrpcServiceInfo> {
    let methods = [
        ("SayHello", GrpcMethodKind::Unary),
        ("SayHelloStream", GrpcMethodKind::Server),
        ("Collect", GrpcMethodKind::Client),
        ("Chat", GrpcMethodKind::Bidi),
    ];
    vec![GrpcServiceInfo {
        name: "helloworld.Greeter".to_owned(),
        methods: methods
            .into_iter()
            .map(|(name, kind)| GrpcMethodInfo {
                name: name.to_owned(),
                path: format!("helloworld.Greeter/{name}"),
                kind,
                input: "helloworld.HelloRequest".to_owned(),
                output: "helloworld.HelloReply".to_owned(),
            })
            .collect(),
    }]
}

/// Services listed through reflection of a fixture serving `reflection`, and the
/// number of reflection requests the fixture received.
async fn listed(reflection: Reflection) -> (Vec<GrpcServiceInfo>, usize) {
    let fixture = fixture::spawn(FixtureOptions {
        reflection,
        ..FixtureOptions::default()
    });
    let channel = channel(&fixture.url()).await;
    let pool = fetch(&channel, &[]).await.unwrap();
    assert!(
        pool.get_message_by_name("common.Meta").is_some(),
        "dependencies of greeter.proto are fetched"
    );
    (services(&pool), fixture.reflection_calls())
}

#[tokio::test]
async fn ac05_a_v1_lists_greeter_with_four_methods() {
    let (found, _) = listed(Reflection::V1).await;
    assert_eq!(found, greeter());
}

#[tokio::test]
async fn ac05_b_v1alpha_after_v1_unimplemented_lists_the_same() {
    let (found, calls) = listed(Reflection::V1Alpha).await;
    assert_eq!(found, greeter());
    assert!(calls >= 2, "v1 then v1alpha, got {calls} reflection calls");
}

#[tokio::test]
async fn ac05_c_no_reflection_is_unavailable_with_status_12() {
    let fixture = fixture::spawn(FixtureOptions {
        reflection: Reflection::None,
        ..FixtureOptions::default()
    });
    let channel = channel(&fixture.url()).await;
    let Err(error) = fetch(&channel, &[]).await else {
        panic!("reflection without a server must fail");
    };
    assert_eq!(error.code(), "grpc.reflection_unavailable");
    let args = error.args();
    assert_eq!(
        args["status"].trim_matches('"').parse::<u32>().ok(),
        Some(12)
    );
}

/// h2c server answering `UNIMPLEMENTED` to every request; records each request's headers.
async fn recording_server() -> (String, Arc<Mutex<Vec<HeaderMap>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("grpc://{}", listener.local_addr().unwrap());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let record = seen.clone();
    tokio::spawn(async move {
        let (tcp, _) = listener.accept().await.unwrap();
        let service = service_fn(move |req: http::Request<Incoming>| {
            record.lock().unwrap().push(req.headers().clone());
            async {
                Ok::<_, Infallible>(
                    tonic::Status::unimplemented("").into_http::<tonic::body::Body>(),
                )
            }
        });
        let _ = hyper::server::conn::http2::Builder::new(TokioExecutor::new())
            .serve_connection(TokioIo::new(tcp), service)
            .await;
    });
    (url, seen)
}

#[tokio::test]
async fn ac05_e_reflection_requests_carry_the_metadata() {
    let (url, seen) = recording_server().await;
    let channel = channel(&url).await;
    let sent = [("authorization", "Bearer k-9f2c"), ("x-team", "core")];
    let _ = fetch(&channel, &metadata(&sent)).await;

    let seen = seen.lock().unwrap().clone();
    assert!(!seen.is_empty(), "a reflection request reached the server");
    for headers in &seen {
        for (name, value) in sent {
            assert_eq!(
                headers.get(name).map(|v| v.as_bytes()),
                Some(value.as_bytes()),
                "{name}"
            );
        }
    }
}

/// A response body of fixed frames.
struct Frames(std::collections::VecDeque<hyper::body::Frame<bytes::Bytes>>);

impl hyper::body::Body for Frames {
    type Data = bytes::Bytes;
    type Error = Infallible;

    fn poll_frame(
        mut self: std::pin::Pin<&mut Self>,
        _: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Option<Result<hyper::body::Frame<bytes::Bytes>, Infallible>>> {
        std::task::Poll::Ready(self.0.pop_front().map(Ok))
    }
}

#[tokio::test]
async fn v1alpha_is_tried_when_v1_refuses_after_its_headers() {
    // Headers first, then `UNIMPLEMENTED` in the trailers, on every path.
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("grpc://{}", listener.local_addr().unwrap());
    let paths = Arc::new(Mutex::new(Vec::new()));
    let record = paths.clone();
    tokio::spawn(async move {
        let (tcp, _) = listener.accept().await.unwrap();
        let service = service_fn(move |req: http::Request<Incoming>| {
            record.lock().unwrap().push(req.uri().path().to_owned());
            let mut trailers = HeaderMap::new();
            trailers.insert("grpc-status", http::HeaderValue::from_static("12"));
            let frames = [hyper::body::Frame::trailers(trailers)];
            let response = http::Response::builder()
                .header("content-type", "application/grpc")
                .body(Frames(frames.into()))
                .unwrap();
            async { Ok::<_, Infallible>(response) }
        });
        let _ = hyper::server::conn::http2::Builder::new(TokioExecutor::new())
            .serve_connection(TokioIo::new(tcp), service)
            .await;
    });
    let channel = channel(&url).await;
    let error = fetch(&channel, &[]).await.unwrap_err();
    assert_eq!(error.code(), "grpc.reflection_unavailable");
    let paths = paths.lock().unwrap().clone();
    assert!(
        paths
            .iter()
            .any(|p| p.starts_with("/grpc.reflection.v1alpha.")),
        "{paths:?}"
    );
}
