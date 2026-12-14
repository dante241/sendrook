//! AC-06: services and calls from `.proto` files in the workspace.

use std::fs;

use sendrook_model::{GrpcServices, GrpcSource, RequestEdit, SendContext, SessionEvent};

use super::grpc_services::assert_greeter;
use super::support::*;

async fn with_files(fx: &Rpc, files: &[&str]) {
    let mut spec = fx
        .engine
        .request(fx.ids.proto)
        .await
        .unwrap()
        .request
        .grpc
        .unwrap();
    spec.source = GrpcSource::Proto {
        files: files.iter().map(|f| f.to_string()).collect(),
        import_paths: vec![],
    };
    fx.edit(fx.ids.proto, RequestEdit::Grpc(Some(spec))).await;
}

async fn services(fx: &Rpc) -> GrpcServices {
    match fx
        .engine
        .grpc_services(fx.ids.proto, &SendContext::default(), false)
        .await
    {
        Ok(s) => s,
        Err(e) => panic!("grpc_services failed: {} {:?}", e.code(), e.args()),
    }
}

async fn services_err(fx: &Rpc) -> (String, std::collections::BTreeMap<String, String>) {
    err_of(
        fx.engine
            .grpc_services(fx.ids.proto, &SendContext::default(), false)
            .await,
    )
}

#[tokio::test(flavor = "multi_thread")]
async fn ac06_a_proto_files_compile_without_reflection() {
    let fx = rpc().await;
    assert_greeter(&services(&fx).await);
    assert_eq!(fx.grpc.reflection_calls(), 0);

    let mut live = fx.live("t", fx.ids.proto).await;
    let events = live
        .until(|e| matches!(e, SessionEvent::Closed { .. }))
        .await;
    let status = events
        .iter()
        .find_map(|e| match e {
            SessionEvent::Status(s) => Some(s.clone()),
            _ => None,
        })
        .expect("a status");
    assert_eq!(status.code, 0);
    assert_eq!(fx.grpc.reflection_calls(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac06_b_files_outside_the_root_refused() {
    let fx = rpc().await;
    fs::write(
        fx.root.parent().unwrap().join("x.proto"),
        "syntax = \"proto3\";",
    )
    .unwrap();
    with_files(&fx, &["../x.proto"]).await;
    assert_eq!(services_err(&fx).await.0, "workspace.path_outside");

    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(
            fx.root.parent().unwrap().join("x.proto"),
            fx.root.join("protos/out.proto"),
        )
        .unwrap();
        with_files(&fx, &["protos/out.proto"]).await;
        assert_eq!(services_err(&fx).await.0, "workspace.path_outside");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac06_c_missing_or_no_file_not_found() {
    let fx = rpc().await;
    with_files(&fx, &["protos/missing.proto"]).await;
    let (code, args) = services_err(&fx).await;
    assert_eq!(code, "grpc.proto_not_found");
    assert_eq!(
        args.get("file").map(String::as_str),
        Some("protos/missing.proto")
    );

    with_files(&fx, &[]).await;
    let (code, args) = services_err(&fx).await;
    assert_eq!(code, "grpc.proto_not_found");
    assert_eq!(args.get("file").map(String::as_str), Some(""));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac06_d_broken_proto_line_7() {
    let fx = rpc().await;
    with_files(&fx, &["protos/broken.proto"]).await;
    let (code, args) = services_err(&fx).await;
    assert_eq!(code, "grpc.proto_invalid");
    assert_eq!(
        args.get("file").map(String::as_str),
        Some("protos/broken.proto")
    );
    assert_eq!(args.get("line").map(String::as_str), Some("7"));
    assert!(args.contains_key("column"), "{args:?}");
    assert!(
        !args.get("message").cloned().unwrap_or_default().is_empty(),
        "{args:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac06_e_edited_file_compiled_again() {
    let fx = rpc().await;
    assert_eq!(services(&fx).await.services[0].methods.len(), 4);
    let file = fx.root.join("protos/greeter.proto");
    let text = fs::read_to_string(&file).unwrap();
    assert!(text.contains("service Greeter {"));
    fs::write(
        &file,
        text.replacen(
            "service Greeter {",
            "service Greeter {\n  rpc Ping (HelloRequest) returns (HelloReply);",
            1,
        ),
    )
    .unwrap();
    let after = services(&fx).await;
    assert_eq!(after.services[0].methods.len(), 5);
    assert!(after.services[0].methods.iter().any(|m| m.name == "Ping"));
}
