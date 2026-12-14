//! Dialect sessions at their edges: reconnect back-off, a Socket.IO close frame, legacy
//! graphql-ws without a subprotocol, an empty operation name, the `graphql_ws.url`
//! override with query rows, URLs that are not ASCII and plaintext secrets in the
//! dialect specs. The workspace and session helpers are `sio_session`'s.

use sendrook_engine::fixture::graphql_ws::{self, GqlOptions};
use sendrook_engine::fixture::sio::SioOptions;
use sendrook_engine::{CancellationToken, EngineError};
use sendrook_model::{
    ApiKeyAuth, Auth, AuthPlacement, Body, CloseBy, Extra, GraphqlWsProtocol, GraphqlWsSpec,
    KeyValue, MessageDir, MessageKind, Request, RequestKind, SendContext, SessionEvent,
    TemplateField,
};
use tokio::sync::mpsc;
use tokio_tungstenite::tungstenite::Message as WsMessage;
use tokio_tungstenite::tungstenite::protocol::CloseFrame;
use tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode;

use crate::sio_session::{OPEN, eventually, lab, notifications, root, scripted, server, spec};
use crate::support::request;

const ON_PRICE: &str = "subscription OnPrice { price(symbol: \"BTC\") { value at } }";

/// A GraphQL subscription `ON_PRICE` at `url` named `operation_name`.
fn subscription(url: &str, operation_name: Option<&str>) -> Request {
    let mut r = request("Prices", "POST", url);
    r.kind = RequestKind::Graphql;
    r.body = Body::Graphql {
        query: ON_PRICE.into(),
        variables: String::new(),
        operation_name: operation_name.map(Into::into),
        extra: Extra::new(),
    };
    r.graphql_ws = Some(GraphqlWsSpec::default());
    r
}

fn gql_ws(r: &mut Request) -> &mut GraphqlWsSpec {
    r.graphql_ws.get_or_insert_with(GraphqlWsSpec::default)
}

// ---------------------------------------------------------------- reconnect

#[tokio::test(flavor = "multi_thread")]
async fn sio_backoff_grows_while_connect_never_succeeds() {
    // The server upgrades but never sends the open packet: every connect times out.
    let origin = scripted(None, vec![]).await;
    let mut r = notifications(&format!("{origin}/admin"));
    r.settings.timeout_ms = Some(300);
    let lab = lab(vec![r]).await;
    let mut live = lab.open("a", 0).await;
    for _ in 0..3 {
        live.until(|e| matches!(e, SessionEvent::Reconnecting { .. }))
            .await;
    }
    assert_eq!(live.reconnects(), [(1, 1000), (2, 2000), (3, 4000)]);
    assert_eq!(live.opens(), 0, "{:?}", live.seen);
}

#[tokio::test(flavor = "multi_thread")]
async fn sio_backoff_starts_over_once_the_session_opened() {
    let server = server(SioOptions::default());
    let lab = lab(vec![notifications(&server.url("/admin"))]).await;
    let mut live = lab.open("a", 0).await;
    live.opened().await;
    for _ in 0..2 {
        server.kill();
        server.restart();
        live.until(|e| matches!(e, SessionEvent::Reconnecting { .. }))
            .await;
        live.opened().await;
    }
    assert_eq!(live.reconnects(), [(1, 1000), (1, 1000)]);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_a_server_close_frame_reconnects() {
    let going_away = WsMessage::Close(Some(CloseFrame {
        code: CloseCode::Away,
        reason: "restart".into(),
    }));
    let origin = scripted(Some(OPEN), vec![going_away]).await;
    let mut once = root(&origin);
    spec(&mut once).reconnect = Some(false);
    let lab = lab(vec![root(&origin), once]).await;

    let mut live = lab.open("a", 0).await;
    live.opened().await;
    live.until(|e| matches!(e, SessionEvent::Reconnecting { .. }))
        .await;
    // The close frame, not a ping timeout, ended the connection.
    let close = (live.rows().into_iter())
        .find(|m| (m.dir, m.kind) == (MessageDir::Received, MessageKind::Close))
        .unwrap_or_else(|| panic!("no close row: {:?}", live.seen));
    assert_eq!(close.preview, "restart");
    assert_eq!(live.reconnects(), [(1, 1000)]);
    live.opened().await;
    assert!(
        !live
            .seen
            .iter()
            .any(|e| matches!(e, SessionEvent::Closed { .. })),
        "{:?}",
        live.seen
    );

    // Without reconnect the close frame closes the session by the server.
    let mut live = lab.open("b", 1).await;
    live.opened().await;
    assert_eq!(live.closed().await, CloseBy::Server);
    assert!(live.reconnects().is_empty(), "{:?}", live.seen);
}

// ---------------------------------------------------------------- graphql-ws

#[tokio::test(flavor = "multi_thread")]
async fn ac06_e_legacy_without_a_subprotocol_in_the_101_sends_start() {
    let server = graphql_ws::spawn(GqlOptions {
        accept: vec![],
        ..GqlOptions::default()
    });
    let mut r = subscription(&server.url(), Some("OnPrice"));
    gql_ws(&mut r).protocol = GraphqlWsProtocol::Legacy;
    let lab = lab(vec![r]).await;
    let _live = lab.open("a", 0).await;
    eventually("two frames", || server.frames().len() >= 2).await;
    let types: Vec<String> = (server.frames().iter())
        .map(|f| serde_json::from_str::<serde_json::Value>(f).unwrap()["type"].to_string())
        .collect();
    assert_eq!(types[..2], [r#""connection_init""#, r#""start""#]);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac16_c_empty_operation_name_is_a_subscription_everywhere() {
    let server = graphql_ws::spawn(GqlOptions::default());
    let r = subscription(&server.url(), Some(""));
    let id = r.id;
    let lab = lab(vec![r]).await;
    let send = (lab.fx.engine)
        .execute(id, SendContext::default(), CancellationToken::new())
        .await;
    let Err(e) = send else {
        panic!("sent: {send:?}");
    };
    assert_eq!(e.code(), "send.kind_unsupported");
    assert_eq!(
        e.args().get("kind").map(String::as_str),
        Some("graphql_subscription")
    );
    assert!(server.handshakes().is_empty());
    let mut live = lab.open("a", 0).await;
    live.opened().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn ac08_a_graphql_ws_url_keeps_params_and_query_auth() {
    let server = graphql_ws::spawn(GqlOptions::default());
    let mut r = subscription("http://127.0.0.1:9/http-only", Some("OnPrice"));
    r.params = vec![KeyValue::new("tenant", "t1")];
    r.auth = Auth::ApiKey(ApiKeyAuth {
        key: "api_key".into(),
        value: "{{token}}".into(),
        add_to: AuthPlacement::Query,
        extra: Extra::new(),
    });
    gql_ws(&mut r).url = format!("{}?v=2", server.url());
    let lab = lab(vec![r]).await;
    let mut live = lab.open("a", 0).await;
    live.opened().await;
    let path = &server.handshakes()[0].path_and_query;
    assert_eq!(path, "/graphql?v=2&tenant=t1&api_key=k-7d1e");
}

// ---------------------------------------------------------------- urls and secrets

/// The code `open_session` fails with for request `r`.
async fn open_error(r: Request) -> EngineError {
    let id = r.id;
    let lab = lab(vec![r]).await;
    let (tx, _rx) = mpsc::channel(16);
    let opened = (lab.fx.engine)
        .open_session(
            "a",
            id,
            SendContext::default(),
            tx,
            CancellationToken::new(),
        )
        .await;
    match opened {
        Ok(_) => panic!("opened"),
        Err(e) => e,
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn dialect_url_without_scheme_and_not_ascii_is_a_transport_error() {
    let ascii = open_error(subscription("nope.example/graphql", Some("OnPrice"))).await;
    let wide = open_error(subscription("日本.example/graphql", Some("OnPrice"))).await;
    assert_ne!(wide.code(), "internal", "{wide:?}");
    assert_eq!(wide.code(), ascii.code(), "{wide:?} {ascii:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn dialect_plaintext_secret_in_auth_or_init_payload_is_reported() {
    const AWS: &str = "AKIAIOSFODNN7EXAMPLE";
    let mut sio = root("http://127.0.0.1:9/");
    spec(&mut sio).auth = format!(r#"{{"key":"{AWS}"}}"#);
    let mut gql = subscription("http://127.0.0.1:9/graphql", Some("OnPrice"));
    gql_ws(&mut gql).init_payload = format!(r#"{{"key":"{AWS}"}}"#);
    let ids = [
        (sio.id, TemplateField::SocketioAuth),
        (gql.id, TemplateField::GraphqlInitPayload),
    ];
    let lab = lab(vec![sio, gql]).await;
    for (id, field) in ids {
        let ctx = lab.fx.engine.variable_context(id).await.unwrap();
        assert!(
            (ctx.issues.iter())
                .any(|i| i.diagnostic.code == "secret.plaintext" && i.field == field),
            "{field:?}: {:?}",
            ctx.issues
        );
    }
}
