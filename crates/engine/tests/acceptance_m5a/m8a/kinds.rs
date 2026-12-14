//! AC-03.a–e: changing a request to and from Socket.IO, and creating one.

use sendrook_model::{
    GraphqlWsProtocol, GraphqlWsSpec, Id, ParentRef, Request, RequestEdit, RequestKind,
    SocketioSpec, TreeNode,
};

use super::support::*;

fn ping() -> Request {
    request("Ping", RequestKind::Http, "GET", "https://api.test/ping")
}

#[test]
fn ac03_a_http_to_socketio_gives_default_spec() {
    let mut r = ping();
    r.apply(RequestEdit::Kind(RequestKind::Socketio));
    assert_eq!(r.kind, RequestKind::Socketio);
    assert_eq!(r.socketio, Some(SocketioSpec::default()));
    assert_eq!(r.method, "GET");
    assert_eq!(r.url, "https://api.test/ping");
}

#[test]
fn ac03_b_blocks_kept_across_kind_changes() {
    let mut r = ping();
    r.apply(RequestEdit::Kind(RequestKind::Socketio));
    r.socketio.as_mut().unwrap().path = "/rt/".into();
    r.apply(RequestEdit::Kind(RequestKind::Http));
    assert_eq!(r.kind, RequestKind::Http);
    r.apply(RequestEdit::Kind(RequestKind::Socketio));
    assert_eq!(r.socketio.as_ref().unwrap().path, "/rt/");

    let mut g = prices();
    let spec = g.graphql_ws.clone();
    assert!(spec.is_some());
    g.apply(RequestEdit::Kind(RequestKind::Http));
    g.apply(RequestEdit::Kind(RequestKind::Graphql));
    assert_eq!(g.kind, RequestKind::Graphql);
    assert_eq!(g.graphql_ws, spec);
}

#[test]
fn ac03_c_dialect_edits_replace_or_drop_the_block() {
    let mut r = ping();
    let sio = SocketioSpec {
        path: "/rt/".into(),
        reconnect: Some(false),
        ..SocketioSpec::default()
    };
    r.apply(RequestEdit::Socketio(Some(sio.clone())));
    assert_eq!(r.socketio, Some(sio));
    r.apply(RequestEdit::Socketio(None));
    assert_eq!(r.socketio, None);

    let gql = GraphqlWsSpec {
        protocol: GraphqlWsProtocol::Legacy,
        ..GraphqlWsSpec::default()
    };
    r.apply(RequestEdit::GraphqlWs(Some(gql.clone())));
    assert_eq!(r.graphql_ws, Some(gql));
    r.apply(RequestEdit::GraphqlWs(None));
    assert_eq!(r.graphql_ws, None);
}

#[test]
fn ac03_d_new_of_kind_socketio() {
    let r = Request::new_of_kind("S", RequestKind::Socketio);
    assert_eq!(r.kind, RequestKind::Socketio);
    assert_eq!(r.method, "GET");
    assert_eq!(r.socketio, Some(SocketioSpec::default()));
}

fn find(nodes: &[TreeNode], id: Id) -> Option<&TreeNode> {
    nodes.iter().find_map(|n| {
        if n.id == id {
            Some(n)
        } else {
            find(&n.children, id)
        }
    })
}

#[tokio::test(flavor = "multi_thread")]
async fn ac03_e_create_request_of_kind_socketio() {
    let fx = dialects().await;
    let (id, tree) = fx
        .engine
        .create_request(
            ParentRef::Collection(fx.ids.realtime),
            "S",
            None,
            RequestKind::Socketio,
        )
        .await
        .unwrap();
    assert_eq!(
        find(&tree.nodes, id).unwrap().request_kind,
        Some(RequestKind::Socketio)
    );
    let r = fx.request(id).await;
    assert_eq!(r.kind, RequestKind::Socketio);
    assert_eq!(r.method, "GET");
    assert_eq!(r.socketio, Some(SocketioSpec::default()));
}
