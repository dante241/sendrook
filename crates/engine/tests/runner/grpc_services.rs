//! `Engine::grpc_services` (server reflection or `.proto` files in the workspace, cached per
//! request) and `Engine::grpc_skeleton`, against the `rpc-api` workspace.

use std::convert::Infallible;
use std::fs;
use std::sync::{Arc, Mutex};

use hyper::body::Incoming;
use sendrook_grpc::fixture::{FixtureOptions, Reflection};
use sendrook_model::{GrpcMethodKind, GrpcServices, GrpcSource, Id, KeyValue, RequestEdit};
use sendrook_model::{SendContext, TrustDecision};
use tokio::net::TcpListener;

/// The `rpc-api` workspace of the shared gRPC / MCP fixture, shared with the acceptance
/// suite; the other `grpc_*` modules of this binary use it from here.
#[path = "../acceptance_m5a/m7b/support.rs"]
pub mod rpc_fx;

use rpc_fx::*;

async fn services(fx: &Rpc, id: Id, refresh: bool) -> GrpcServices {
    match fx
        .engine
        .grpc_services(id, &SendContext::default(), refresh)
        .await
    {
        Ok(s) => s,
        Err(e) => panic!("grpc_services: {} {:?}", e.code(), e.args()),
    }
}

/// `helloworld.Greeter` alone, with its four methods (compared by name, in any order).
fn assert_greeter(s: &GrpcServices) {
    let names: Vec<&str> = s.services.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["helloworld.Greeter"]);
    let mut got: Vec<(&str, &str, GrpcMethodKind, &str, &str)> = s.services[0]
        .methods
        .iter()
        .map(|m| (&*m.name, &*m.path, m.kind, &*m.input, &*m.output))
        .collect();
    got.sort_by_key(|m| m.0);
    let (i, o) = ("helloworld.HelloRequest", "helloworld.HelloReply");
    let p = "helloworld.Greeter/";
    assert_eq!(
        got,
        [
            ("Chat", &*format!("{p}Chat"), GrpcMethodKind::Bidi, i, o),
            (
                "Collect",
                &*format!("{p}Collect"),
                GrpcMethodKind::Client,
                i,
                o
            ),
            (
                "SayHello",
                &*format!("{p}SayHello"),
                GrpcMethodKind::Unary,
                i,
                o
            ),
            (
                "SayHelloStream",
                &*format!("{p}SayHelloStream"),
                GrpcMethodKind::Server,
                i,
                o
            ),
        ]
    );
}

async fn rpc_reflecting(reflection: Reflection) -> Rpc {
    let options = FixtureOptions {
        reflection,
        ..FixtureOptions::default()
    };
    rpc_full(options, |_| {}, |_, _| {}).await
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05_a_reflection_v1_lists_the_greeter() {
    let fx = rpc().await;
    assert_greeter(&services(&fx, fx.ids.say_hello, false).await);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05_b_reflection_v1alpha_after_v1_unimplemented() {
    let fx = rpc_reflecting(Reflection::V1Alpha).await;
    assert_greeter(&services(&fx, fx.ids.say_hello, false).await);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05_c_no_reflection_is_unavailable_with_status_12() {
    let fx = rpc_reflecting(Reflection::None).await;
    let got = fx
        .engine
        .grpc_services(fx.ids.say_hello, &SendContext::default(), false)
        .await;
    let (code, args) = err_of(got);
    assert_eq!(code, "grpc.reflection_unavailable");
    assert_eq!(args.get("status").map(String::as_str), Some("12"));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05_d_cached_until_refresh_or_another_workspace() {
    let fx = rpc().await;
    let first = services(&fx, fx.ids.say_hello, false).await;
    let calls = fx.grpc.reflection_calls();
    assert!(calls > 0);

    let second = services(&fx, fx.ids.say_hello, false).await;
    assert_eq!(fx.grpc.reflection_calls(), calls, "cached: no new call");
    assert_eq!(second.fetched_unix_ms, first.fetched_unix_ms);

    services(&fx, fx.ids.say_hello, true).await;
    let refreshed = fx.grpc.reflection_calls();
    assert!(refreshed > calls, "refresh calls the server again");

    // Another workspace (a copy of `rpc-api` in another folder) empties the cache.
    let other = tempfile::tempdir().unwrap();
    let dir = other.path().join("rpc-other");
    fs::create_dir_all(&dir).unwrap();
    save_workspace(&dir, &fx.model);
    copy_protos(&dir);
    fx.engine.open_workspace(&dir).await.unwrap();
    fx.engine
        .set_workspace_trust(TrustDecision::Trust)
        .await
        .unwrap();
    fx.engine
        .select_environment(Some(fx.ids.local))
        .await
        .unwrap();
    services(&fx, fx.ids.say_hello, false).await;
    assert!(fx.grpc.reflection_calls() > refreshed);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac05_e_reflection_carries_auth_and_inherited_headers() {
    // An h2c server that records every request and answers `UNIMPLEMENTED`.
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let host = listener.local_addr().unwrap().to_string();
    type Seen = Arc<Mutex<Vec<(String, Vec<(String, String)>)>>>;
    let seen: Seen = Arc::default();
    let rec = seen.clone();
    tokio::spawn(async move {
        while let Ok((tcp, _)) = listener.accept().await {
            let rec = rec.clone();
            let service = hyper::service::service_fn(move |req: hyper::Request<Incoming>| {
                let headers = (req.headers().iter())
                    .map(|(k, v)| (k.to_string(), String::from_utf8_lossy(v.as_bytes()).into()))
                    .collect();
                rec.lock()
                    .unwrap()
                    .push((req.uri().path().to_string(), headers));
                let reply = hyper::Response::builder()
                    .header("content-type", "application/grpc")
                    .header("grpc-status", "12")
                    .body(String::new())
                    .unwrap();
                async { Ok::<_, Infallible>(reply) }
            });
            tokio::spawn(
                hyper::server::conn::http2::Builder::new(hyper_util::rt::TokioExecutor::new())
                    .serve_connection(hyper_util::rt::TokioIo::new(tcp), service),
            );
        }
    });
    let fx = rpc_with(|ws, _| {
        ws.collections[0].headers = vec![KeyValue::new("X-Team", "core")];
        let mut vars = ws.environments[0].variables.iter_mut();
        let host_var = vars.find(|v| v.key == "grpcHost").unwrap();
        host_var.value = host.clone();
    })
    .await;
    let _ = fx
        .engine
        .grpc_services(fx.ids.say_hello, &SendContext::default(), false)
        .await;

    let seen = seen.lock().unwrap().clone();
    let reflection: Vec<_> = (seen.iter())
        .filter(|(path, _)| path.starts_with("/grpc.reflection."))
        .collect();
    assert!(!reflection.is_empty(), "{seen:?}");
    for (_, headers) in reflection {
        let auth = values(headers, "authorization");
        assert_eq!(auth, [format!("Bearer {API_KEY}")]);
        assert_eq!(values(headers, "x-team"), ["core"]);
    }
}

// ---------------------------------------------------------------- `.proto` files

/// Points `Greeter proto` at `files` (draft).
async fn with_files(fx: &Rpc, files: &[&str]) {
    let request = fx.engine.request(fx.ids.proto).await.unwrap().request;
    let mut spec = request.grpc.unwrap();
    spec.source = GrpcSource::Proto {
        files: files.iter().map(|f| f.to_string()).collect(),
        import_paths: vec![],
    };
    fx.edit(fx.ids.proto, RequestEdit::Grpc(Some(spec))).await;
}

async fn proto_err(fx: &Rpc) -> (String, std::collections::BTreeMap<String, String>) {
    let got = fx
        .engine
        .grpc_services(fx.ids.proto, &SendContext::default(), false)
        .await;
    err_of(got)
}

#[tokio::test(flavor = "multi_thread")]
async fn ac06_a_proto_files_need_no_reflection() {
    let fx = rpc().await;
    assert_greeter(&services(&fx, fx.ids.proto, false).await);
    assert_eq!(fx.grpc.reflection_calls(), 0);

    // Invoking the request compiles the same files: still no reflection call.
    let mut live = fx.live("t", fx.ids.proto).await;
    let status = live.status().await;
    assert_eq!(status.code, 0);
    live.closed().await;
    assert_eq!(fx.grpc.reflection_calls(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac06_b_files_outside_the_root_are_refused() {
    let fx = rpc().await;
    let outside = fx.root.parent().unwrap().join("x.proto");
    fs::write(&outside, "syntax = \"proto3\";\n").unwrap();
    with_files(&fx, &["../x.proto"]).await;
    assert_eq!(proto_err(&fx).await.0, "workspace.path_outside");

    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&outside, fx.root.join("protos/out.proto")).unwrap();
        with_files(&fx, &["protos/out.proto"]).await;
        assert_eq!(proto_err(&fx).await.0, "workspace.path_outside");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac06_c_missing_file_or_no_file_not_found() {
    let fx = rpc().await;
    for (files, file) in [
        (&["protos/missing.proto"][..], "protos/missing.proto"),
        (&[][..], ""),
    ] {
        with_files(&fx, files).await;
        let (code, args) = proto_err(&fx).await;
        assert_eq!(code, "grpc.proto_not_found", "{files:?}");
        assert_eq!(args.get("file").map(String::as_str), Some(file));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac06_d_broken_proto_reports_line_7() {
    let fx = rpc().await;
    with_files(&fx, &["protos/broken.proto"]).await;
    let (code, args) = proto_err(&fx).await;
    assert_eq!(code, "grpc.proto_invalid");
    let file = args.get("file").map(String::as_str);
    assert_eq!(file, Some("protos/broken.proto"));
    assert_eq!(args.get("line").map(String::as_str), Some("7"));
    assert!(args.contains_key("column"), "{args:?}");
    assert!(
        args.get("message").is_some_and(|m| !m.is_empty()),
        "{args:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac06_e_file_edited_on_disk_is_compiled_again() {
    let fx = rpc().await;
    let before = services(&fx, fx.ids.proto, false).await;
    assert_eq!(before.services[0].methods.len(), 4);

    let file = fx.root.join("protos/greeter.proto");
    let text = fs::read_to_string(&file).unwrap();
    assert!(text.contains("service Greeter {"));
    let ping = "service Greeter {\n  rpc Ping (HelloRequest) returns (HelloReply);";
    fs::write(&file, text.replacen("service Greeter {", ping, 1)).unwrap();

    let after = services(&fx, fx.ids.proto, false).await;
    assert_eq!(after.services[0].methods.len(), 5);
    assert!(after.services[0].methods.iter().any(|m| m.name == "Ping"));
}

// ---------------------------------------------------------------- skeleton
// AC-10.b and AC-10.c (type rules, recursion depth) are measured in the grpc crate's tests.

#[tokio::test(flavor = "multi_thread")]
async fn ac10_a_say_hello_skeleton() {
    let fx = rpc().await;
    let got = fx
        .engine
        .grpc_skeleton(
            fx.ids.say_hello,
            &SendContext::default(),
            "helloworld.Greeter/SayHello",
        )
        .await;
    let text = got.unwrap_or_else(|e| panic!("grpc_skeleton: {} {:?}", e.code(), e.args()));
    assert_eq!(
        text,
        "{\n  \"name\": \"\",\n  \"times\": 0,\n  \"meta\": {\n    \"trace\": \"\",\n    \"tags\": [\n      \"\"\n    ],\n    \"level\": \"LEVEL_UNSPECIFIED\"\n  }\n}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac10_d_skeleton_of_unknown_method_not_found() {
    let fx = rpc().await;
    let got = fx
        .engine
        .grpc_skeleton(
            fx.ids.say_hello,
            &SendContext::default(),
            "helloworld.Greeter/Nope",
        )
        .await;
    let (code, args) = err_of(got);
    assert_eq!(code, "grpc.method_not_found");
    let method = args.get("method").map(String::as_str);
    assert_eq!(method, Some("helloworld.Greeter/Nope"));
}
