//! AC-05: services through server reflection; AC-10: the example message of a method.

use std::convert::Infallible;
use std::fs;
use std::sync::{Arc, Mutex};

use sendrook_grpc::fixture::{FixtureOptions, Reflection};
use sendrook_model::{
    GrpcMethodKind, GrpcServices, GrpcSource, GrpcSpec, KeyValue, RequestEdit, SendContext,
};
use serde_json::{Value, json};
use tokio::net::TcpListener;

use super::support::*;

async fn services(fx: &Rpc, refresh: bool) -> GrpcServices {
    match fx
        .engine
        .grpc_services(fx.ids.say_hello, &SendContext::default(), refresh)
        .await
    {
        Ok(s) => s,
        Err(e) => panic!("grpc_services failed: {} {:?}", e.code(), e.args()),
    }
}

/// The four Greeter methods as `(name, path, kind, input, output)`.
pub fn assert_greeter(s: &GrpcServices) {
    let names: Vec<&str> = s.services.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["helloworld.Greeter"]);
    let got: Vec<(&str, &str, GrpcMethodKind, &str, &str)> = s.services[0]
        .methods
        .iter()
        .map(|m| {
            (
                m.name.as_str(),
                m.path.as_str(),
                m.kind,
                m.input.as_str(),
                m.output.as_str(),
            )
        })
        .collect();
    let (i, o) = ("helloworld.HelloRequest", "helloworld.HelloReply");
    assert_eq!(
        got,
        [
            (
                "SayHello",
                "helloworld.Greeter/SayHello",
                GrpcMethodKind::Unary,
                i,
                o
            ),
            (
                "SayHelloStream",
                "helloworld.Greeter/SayHelloStream",
                GrpcMethodKind::Server,
                i,
                o
            ),
            (
                "Collect",
                "helloworld.Greeter/Collect",
                GrpcMethodKind::Client,
                i,
                o
            ),
            (
                "Chat",
                "helloworld.Greeter/Chat",
                GrpcMethodKind::Bidi,
                i,
                o
            ),
        ]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05_a_reflection_v1_lists_greeter() {
    let fx = rpc().await;
    assert_greeter(&services(&fx, false).await);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05_b_reflection_v1alpha_after_v1_unimplemented() {
    let fx = rpc_full(
        FixtureOptions {
            reflection: Reflection::V1Alpha,
            ..FixtureOptions::default()
        },
        |_| {},
        |_, _| {},
    )
    .await;
    assert_greeter(&services(&fx, false).await);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05_c_no_reflection_is_unavailable_12() {
    let fx = rpc_full(
        FixtureOptions {
            reflection: Reflection::None,
            ..FixtureOptions::default()
        },
        |_| {},
        |_, _| {},
    )
    .await;
    let (code, args) = err_of(
        fx.engine
            .grpc_services(fx.ids.say_hello, &SendContext::default(), false)
            .await,
    );
    assert_eq!(code, "grpc.reflection_unavailable");
    assert_eq!(args.get("status").map(String::as_str), Some("12"));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05_d_cached_until_refresh_or_workspace_change() {
    let fx = rpc().await;
    let first = services(&fx, false).await;
    let calls = fx.grpc.reflection_calls();
    assert!(calls > 0);
    let second = services(&fx, false).await;
    assert_eq!(fx.grpc.reflection_calls(), calls);
    assert_eq!(second.fetched_unix_ms, first.fetched_unix_ms);

    services(&fx, true).await;
    let refreshed = fx.grpc.reflection_calls();
    assert!(refreshed > calls);

    fx.engine.open_workspace(&fx.root).await.unwrap();
    fx.engine
        .select_environment(Some(fx.ids.local))
        .await
        .unwrap();
    services(&fx, false).await;
    assert!(fx.grpc.reflection_calls() > refreshed);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05_e_reflection_carries_auth_and_inherited_headers() {
    // An h2 server answering every call with `UNIMPLEMENTED`, recording the headers.
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let host = listener.local_addr().unwrap().to_string();
    type Seen = Vec<(String, Vec<(String, String)>)>;
    let seen: Arc<Mutex<Seen>> = Arc::default();
    let rec = seen.clone();
    tokio::spawn(async move {
        while let Ok((tcp, _)) = listener.accept().await {
            let rec = rec.clone();
            tokio::spawn(async move {
                let service = hyper::service::service_fn(
                    move |req: hyper::Request<hyper::body::Incoming>| {
                        let headers = req
                            .headers()
                            .iter()
                            .map(|(k, v)| {
                                (k.to_string(), String::from_utf8_lossy(v.as_bytes()).into())
                            })
                            .collect();
                        rec.lock()
                            .unwrap()
                            .push((req.uri().path().to_string(), headers));
                        async {
                            Ok::<_, Infallible>(
                                hyper::Response::builder()
                                    .status(200)
                                    .header("content-type", "application/grpc")
                                    .header("grpc-status", "12")
                                    .body(String::new())
                                    .unwrap(),
                            )
                        }
                    },
                );
                let _ =
                    hyper::server::conn::http2::Builder::new(hyper_util::rt::TokioExecutor::new())
                        .serve_connection(hyper_util::rt::TokioIo::new(tcp), service)
                        .await;
            });
        }
    });
    let fx = rpc_with(|ws, _| {
        ws.collections[0].headers = vec![KeyValue::new("X-Team", "core")];
        ws.environments[0].variables[0].value = host.clone();
    })
    .await;
    let _ = fx
        .engine
        .grpc_services(fx.ids.say_hello, &SendContext::default(), false)
        .await;
    let seen = seen.lock().unwrap().clone();
    let reflection: Vec<_> = seen
        .iter()
        .filter(|(p, _)| p.starts_with("/grpc.reflection."))
        .collect();
    assert!(!reflection.is_empty(), "{seen:?}");
    for (_, headers) in reflection {
        assert_eq!(
            values(headers, "authorization"),
            [format!("Bearer {API_KEY}")]
        );
        assert_eq!(values(headers, "x-team"), ["core"]);
    }
}

// ---------------------------------------------------------------- AC-10

const TYPES_PROTO: &str = r#"syntax = "proto3";
package types;
import "google/protobuf/timestamp.proto";
enum Kind { KIND_A = 0; KIND_B = 1; }
message All {
  bool flag = 1;
  double ratio = 2;
  int64 big = 3;
  bytes raw = 4;
  Kind kind = 5;
  google.protobuf.Timestamp at = 6;
  oneof pick { string first = 7; int32 second = 8; }
}
message Node { Node child = 1; }
service Types { rpc Every (All) returns (All); rpc Walk (Node) returns (Node); }
"#;

/// `rpc-api` with `protos/types.proto` and a request `Types` reading it.
async fn types_fx() -> (Rpc, sendrook_model::Id) {
    let fx = rpc().await;
    fs::write(fx.root.join("protos/types.proto"), TYPES_PROTO).unwrap();
    let id = fx.ids.proto;
    fx.edit(
        id,
        RequestEdit::Grpc(Some(GrpcSpec {
            source: GrpcSource::Proto {
                files: vec!["protos/types.proto".into()],
                import_paths: vec![],
            },
            method: "types.Types/Every".into(),
            message: String::new(),
            extra: Default::default(),
        })),
    )
    .await;
    (fx, id)
}

async fn skeleton(fx: &Rpc, id: sendrook_model::Id, method: &str) -> String {
    match fx
        .engine
        .grpc_skeleton(id, &SendContext::default(), method)
        .await
    {
        Ok(s) => s,
        Err(e) => panic!("grpc_skeleton failed: {} {:?}", e.code(), e.args()),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac10_a_say_hello_skeleton_text() {
    let fx = rpc().await;
    let text = skeleton(&fx, fx.ids.say_hello, "helloworld.Greeter/SayHello").await;
    assert_eq!(
        text,
        "{\n  \"name\": \"\",\n  \"times\": 0,\n  \"meta\": {\n    \"trace\": \"\",\n    \"tags\": [\n      \"\"\n    ],\n    \"level\": \"LEVEL_UNSPECIFIED\"\n  }\n}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac10_b_scalar_enum_timestamp_oneof_rules() {
    let (fx, id) = types_fx().await;
    let v: Value = serde_json::from_str(&skeleton(&fx, id, "types.Types/Every").await).unwrap();
    assert_eq!(v["flag"], json!(false));
    assert_eq!(v["ratio"], json!(0));
    assert_eq!(v["big"], json!("0"));
    assert_eq!(v["raw"], json!(""));
    assert_eq!(v["kind"], json!("KIND_A"));
    assert_eq!(v["at"], json!("1970-01-01T00:00:00Z"));
    assert_eq!(v["first"], json!(""));
    assert!(v.get("second").is_none(), "{v}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac10_c_self_reference_stops_at_depth_3() {
    let (fx, id) = types_fx().await;
    let v: Value = serde_json::from_str(&skeleton(&fx, id, "types.Types/Walk").await).unwrap();
    assert!(v["child"]["child"].is_object(), "{v}");
    assert_eq!(v["child"]["child"]["child"], json!({}), "{v}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac10_d_unknown_method_not_found() {
    let fx = rpc().await;
    let (code, args) = err_of(
        fx.engine
            .grpc_skeleton(
                fx.ids.say_hello,
                &SendContext::default(),
                "helloworld.Greeter/Nope",
            )
            .await,
    );
    assert_eq!(code, "grpc.method_not_found");
    assert_eq!(
        args.get("method").map(String::as_str),
        Some("helloworld.Greeter/Nope")
    );
}
