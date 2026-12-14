//! AC-03: changing a request to and from gRPC / MCP, and creating one of each kind.

use sendrook_model::{
    Body, Extra, GrpcSpec, McpSpec, McpTransport, ParentRef, RawLang, Request, RequestEdit,
    RequestKind, TreeNode,
};

use super::support::*;

fn ping() -> Request {
    let mut r = request("Ping", RequestKind::Http, "GET", "https://api.test/ping");
    r.body = Body::Raw {
        lang: RawLang::Json,
        text: r#"{"k":1}"#.into(),
        extra: Extra::new(),
    };
    r
}

#[test]
fn ac03_a_http_to_grpc_gives_default_spec() {
    let mut r = ping();
    let (method, body) = (r.method.clone(), r.body.clone());
    r.apply(RequestEdit::Kind(RequestKind::Grpc));
    assert_eq!(r.kind, RequestKind::Grpc);
    assert_eq!(r.grpc, Some(GrpcSpec::default()));
    assert_eq!(r.method, method);
    assert_eq!(r.body, body);
}

#[test]
fn ac03_b_mcp_transport_follows_the_url() {
    let mut r = ping();
    r.apply(RequestEdit::Kind(RequestKind::Mcp));
    assert_eq!(r.kind, RequestKind::Mcp);
    assert!(
        matches!(r.mcp.as_ref().unwrap().transport, McpTransport::Http { .. }),
        "{:?}",
        r.mcp
    );

    let mut ws = request("Feed", RequestKind::Http, "GET", "wss://x");
    ws.apply(RequestEdit::Kind(RequestKind::Mcp));
    match &ws.mcp.as_ref().unwrap().transport {
        McpTransport::Stdio { command, .. } => assert_eq!(command, ""),
        other => panic!("not stdio: {other:?}"),
    }
}

#[test]
fn ac03_c_blocks_kept_across_kind_changes() {
    let mut r = ping();
    r.apply(RequestEdit::Kind(RequestKind::Grpc));
    r.grpc.as_mut().unwrap().method = "helloworld.Greeter/SayHello".into();
    r.apply(RequestEdit::Kind(RequestKind::Http));
    assert_eq!(r.kind, RequestKind::Http);
    r.apply(RequestEdit::Kind(RequestKind::Grpc));
    assert_eq!(
        r.grpc.as_ref().unwrap().method,
        "helloworld.Greeter/SayHello"
    );

    let mut m = ping();
    m.apply(RequestEdit::Kind(RequestKind::Mcp));
    let spec = McpSpec {
        transport: McpTransport::stdio("node x.mjs"),
        call: Some(search_call()),
        extra: Extra::new(),
    };
    m.mcp = Some(spec.clone());
    m.apply(RequestEdit::Kind(RequestKind::Http));
    m.apply(RequestEdit::Kind(RequestKind::Mcp));
    assert_eq!(m.mcp, Some(spec));
}

#[test]
fn ac03_d_grpc_and_mcp_edits_replace_or_drop_the_block() {
    let mut r = ping();
    let spec = GrpcSpec {
        method: "helloworld.Greeter/Chat".into(),
        ..GrpcSpec::default()
    };
    r.apply(RequestEdit::Grpc(Some(spec.clone())));
    assert_eq!(r.grpc, Some(spec));
    r.apply(RequestEdit::Grpc(None));
    assert_eq!(r.grpc, None);

    let spec = McpSpec {
        transport: McpTransport::http(),
        call: None,
        extra: Extra::new(),
    };
    r.apply(RequestEdit::Mcp(Some(spec.clone())));
    assert_eq!(r.mcp, Some(spec));
    r.apply(RequestEdit::Mcp(None));
    assert_eq!(r.mcp, None);
}

fn find(nodes: &[TreeNode], id: sendrook_model::Id) -> Option<&TreeNode> {
    nodes.iter().find_map(|n| {
        if n.id == id {
            Some(n)
        } else {
            find(&n.children, id)
        }
    })
}

#[tokio::test(flavor = "multi_thread")]
async fn ac03_e_create_request_of_kind_grpc_and_mcp() {
    let fx = rpc().await;
    let parent = ParentRef::Collection(fx.ids.rpc);
    let (id, tree) = fx
        .engine
        .create_request(parent, "G", None, RequestKind::Grpc)
        .await
        .unwrap();
    assert_eq!(
        find(&tree.nodes, id).unwrap().request_kind,
        Some(RequestKind::Grpc)
    );
    let r = fx.engine.request(id).await.unwrap().request;
    assert_eq!(r.kind, RequestKind::Grpc);
    assert_eq!(r.method, "POST");
    assert_eq!(r.grpc, Some(GrpcSpec::default()));

    let (id, tree) = fx
        .engine
        .create_request(parent, "M", None, RequestKind::Mcp)
        .await
        .unwrap();
    assert_eq!(
        find(&tree.nodes, id).unwrap().request_kind,
        Some(RequestKind::Mcp)
    );
    let r = fx.engine.request(id).await.unwrap().request;
    assert_eq!(r.kind, RequestKind::Mcp);
    assert_eq!(r.method, "POST");
    match &r.mcp.as_ref().unwrap().transport {
        McpTransport::Stdio { command, .. } => assert_eq!(command, ""),
        other => panic!("not stdio: {other:?}"),
    }
}
