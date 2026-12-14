//! How a session reaches its dialect: the URL and subprotocol it dials, the checks it
//! makes before the network, and the commands a dialect session refuses.
//!
//! Servers are the engine's `fixture` servers (graphql-ws and Socket.IO), which record
//! every upgrade request (`RecordedHandshake {path_and_query, headers, offered}`). The
//! HTTP proxy is a minimal CONNECT tunnel written here that records request lines.
//! `open_session` returns once the WebSocket upgrade is done (D19), so these tests read
//! the handshake from the server's record, not from `SessionEvent::Open`.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use sendrook_engine::fixture::RecordedHandshake;
use sendrook_engine::fixture::graphql_ws::{self, GqlFixture, GqlOptions};
use sendrook_engine::fixture::sio::{self, SioFixture, SioOptions};
use sendrook_engine::{CancellationToken, EngineError, EngineShared, SessionHandle};
use sendrook_model::{
    Body, GraphqlWsProtocol, GraphqlWsSpec, Id, Item, McpCallKind, MessageFormat, NetworkSettings,
    OutgoingMessage, ProxyMode, Request, RequestKind, SendContext, SessionEvent, SioEmit,
    SocketioSpec, TrustDecision, Variable,
};
use sendrook_script::Limits;
use tempfile::TempDir;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;

use crate::support::{
    Fx, bearer, both, collection, dump, environment, err_of, request, store, team_options, var,
    workspace,
};

const TOKEN: &str = "k-7d1e";
const PRICES_QUERY: &str = "subscription OnPrice { price(symbol: \"BTC\") { value at } }";

// ---------------------------------------------------------------- model

/// `Prices`: a GraphQL subscription at `url`, bearer `k-7d1e`, init payload with the token.
fn prices(url: &str) -> Request {
    let mut r = request("Prices", "POST", url);
    r.kind = RequestKind::Graphql;
    r.auth = bearer(TOKEN);
    r.body = Body::Graphql {
        query: PRICES_QUERY.into(),
        variables: String::new(),
        operation_name: Some("OnPrice".into()),
        extra: Default::default(),
    };
    r.graphql_ws = Some(GraphqlWsSpec {
        init_payload: r#"{"token":"{{token}}"}"#.into(),
        ..GraphqlWsSpec::default()
    });
    r
}

/// `SIO Notifications`: Socket.IO at `url`, auth `{"token":"k-7d1e"}`.
fn notifications(url: &str) -> Request {
    let mut r = request("SIO Notifications", "GET", url);
    r.kind = RequestKind::Socketio;
    r.socketio = Some(SocketioSpec {
        auth: r#"{"token":"{{token}}"}"#.into(),
        ..SocketioSpec::default()
    });
    r
}

fn gql_body(r: &mut Request, query: &str, variables: &str, operation_name: Option<&str>) {
    r.body = Body::Graphql {
        query: query.into(),
        variables: variables.into(),
        operation_name: operation_name.map(str::to_owned),
        extra: Default::default(),
    };
}

fn gql_ws(r: &mut Request) -> &mut GraphqlWsSpec {
    r.graphql_ws.get_or_insert_with(GraphqlWsSpec::default)
}

fn sio_spec(r: &mut Request) -> &mut SocketioSpec {
    r.socketio.get_or_insert_with(SocketioSpec::default)
}

struct Lab {
    fx: Fx,
    _data: TempDir,
    /// The request ids, in the order given.
    ids: Vec<Id>,
}

/// A workspace with `requests` and environment `Local` (`token` = `k-7d1e` plus `vars`),
/// selected; `network` as the engine's network settings.
async fn lab(requests: Vec<Request>, vars: Vec<Variable>, network: Option<NetworkSettings>) -> Lab {
    let ids = requests.iter().map(|r| r.id).collect();
    let items = requests.into_iter().map(Item::Request).collect();
    let mut ws = workspace(vec![collection("Dialects", items)]);
    let mut all = vec![var("token", TOKEN)];
    all.extend(vars);
    let env = environment("Local", all);
    let local = env.id;
    ws.environments = vec![env];
    let store = store();
    let data = tempfile::tempdir().unwrap();
    let mut options = team_options(&store, data.path(), Limits::default());
    options.network = network;
    let engine = sendrook_engine::Engine::with_shared(EngineShared::new(options).unwrap());
    let fx = Fx::open_on(&ws, engine).await;
    fx.select(local).await;
    Lab {
        fx,
        _data: data,
        ids,
    }
}

type Opened = (
    Result<SessionHandle, EngineError>,
    mpsc::Receiver<SessionEvent>,
    CancellationToken,
);

impl Lab {
    async fn open(&self, tab: &str, index: usize) -> Opened {
        let (tx, rx) = mpsc::channel(256);
        let cancel = CancellationToken::new();
        let r = (self.fx.engine)
            .open_session(
                tab,
                self.ids[index],
                SendContext::default(),
                tx,
                cancel.clone(),
            )
            .await;
        (r, rx, cancel)
    }

    /// Opens request `index`, panicking on an error.
    async fn opened(&self, tab: &str, index: usize) -> Opened {
        let (r, rx, cancel) = self.open(tab, index).await;
        if let Err(e) = &r {
            panic!("open failed: {} {:?}", e.code(), e.args());
        }
        (r, rx, cancel)
    }
}

fn arg(e: &EngineError, key: &str) -> Option<String> {
    e.args().get(key).cloned()
}

fn header(h: &RecordedHandshake, name: &str) -> Vec<String> {
    (h.headers.iter())
        .filter(|(k, _)| k == name)
        .map(|(_, v)| v.clone())
        .collect()
}

fn gql() -> GqlFixture {
    graphql_ws::spawn(GqlOptions::default())
}

fn sio_server() -> SioFixture {
    sio::spawn(SioOptions::default())
}

/// The single handshake a server recorded.
fn only(handshakes: Vec<RecordedHandshake>) -> RecordedHandshake {
    assert_eq!(handshakes.len(), 1, "{handshakes:?}");
    handshakes.into_iter().next().unwrap()
}

/// After a short wait, the server still saw no handshake.
async fn no_handshake(handshakes: impl Fn() -> Vec<RecordedHandshake>) {
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(handshakes().is_empty(), "{:?}", handshakes());
}

fn ca_file(dir: &TempDir, pem: &str) -> String {
    let path = dir.path().join("ca.pem");
    std::fs::write(&path, pem).unwrap();
    path.to_string_lossy().into_owned()
}

// ---------------------------------------------------------------- CONNECT proxy

/// A minimal HTTP proxy: records each request line and tunnels `CONNECT host:port`.
struct ConnectProxy {
    url: String,
    lines: Arc<Mutex<Vec<String>>>,
}

impl ConnectProxy {
    fn lines(&self) -> Vec<String> {
        self.lines.lock().unwrap().clone()
    }
}

async fn connect_proxy() -> ConnectProxy {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let lines = Arc::new(Mutex::new(Vec::new()));
    let record = lines.clone();
    tokio::spawn(async move {
        while let Ok((client, _)) = listener.accept().await {
            tokio::spawn(tunnel(client, record.clone()));
        }
    });
    ConnectProxy { url, lines }
}

async fn tunnel(mut client: TcpStream, record: Arc<Mutex<Vec<String>>>) {
    // Byte by byte, so nothing after the head is consumed.
    let mut head = Vec::new();
    let mut byte = [0u8; 1];
    while !head.ends_with(b"\r\n\r\n") {
        match client.read(&mut byte).await {
            Ok(1) => head.push(byte[0]),
            _ => return,
        }
    }
    let head = String::from_utf8_lossy(&head).into_owned();
    let line = head.lines().next().unwrap_or_default().to_owned();
    record.lock().unwrap().push(line.clone());
    let Some(target) = (line.strip_prefix("CONNECT ")).and_then(|r| r.split(' ').next()) else {
        return;
    };
    let Ok(mut upstream) = TcpStream::connect(target).await else {
        return;
    };
    let established = b"HTTP/1.1 200 Connection Established\r\n\r\n";
    if client.write_all(established).await.is_err() {
        return;
    }
    let _ = tokio::io::copy_bidirectional(&mut client, &mut upstream).await;
}

fn proxied(url: &str) -> NetworkSettings {
    NetworkSettings {
        proxy_mode: ProxyMode::Manual,
        proxy_url: Some(url.to_owned()),
        no_proxy: String::new(),
        ..Default::default()
    }
}

// ---------------------------------------------------------------- GraphQL

#[tokio::test(flavor = "multi_thread")]
async fn ac05_a_subscription_handshake_dials_ws_with_both_subprotocols_and_auth() {
    let server = gql();
    let lab = lab(vec![prices(&server.url())], vec![], None).await;
    let (r, _rx, _cancel) = lab.opened("t", 0).await;
    let _handle = r.unwrap();
    let h = only(server.handshakes());
    assert_eq!(h.path_and_query, "/graphql");
    assert_eq!(h.offered, ["graphql-transport-ws", "graphql-ws"]);
    assert_eq!(header(&h, "authorization"), [format!("Bearer {TOKEN}")]);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac06_a_protocol_choice_sets_the_offered_subprotocols() {
    let cases = [
        (
            GraphqlWsProtocol::Auto,
            vec!["graphql-transport-ws", "graphql-ws"],
        ),
        (GraphqlWsProtocol::TransportWs, vec!["graphql-transport-ws"]),
        (GraphqlWsProtocol::Legacy, vec!["graphql-ws"]),
    ];
    for (protocol, offered) in cases {
        let server = gql();
        let mut r = prices(&server.url());
        gql_ws(&mut r).protocol = protocol;
        let lab = lab(vec![r], vec![], None).await;
        let (r, _rx, _cancel) = lab.opened("t", 0).await;
        let _handle = r.unwrap();
        assert_eq!(only(server.handshakes()).offered, offered, "{protocol:?}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac04_g_graphql_query_operation_is_still_unsupported_as_a_session() {
    let server = gql();
    let mut r = prices(&server.url());
    gql_body(&mut r, "query Q { a }", "", None);
    let lab = lab(vec![r], vec![], None).await;
    let (r, _rx, _cancel) = lab.open("t", 0).await;
    let e = err_of(r);
    assert_eq!(e.code(), "send.kind_unsupported");
    assert_eq!(arg(&e, "kind").as_deref(), Some("graphql"));
    no_handshake(|| server.handshakes()).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_d_invalid_variables_fail_before_the_network() {
    let server = gql();
    let mut r = prices(&server.url());
    gql_body(&mut r, PRICES_QUERY, "{bad", Some("OnPrice"));
    let lab = lab(vec![r], vec![], None).await;
    let (r, _rx, _cancel) = lab.open("t", 0).await;
    assert_eq!(err_of(r).code(), "graphql.variables_invalid");
    no_handshake(|| server.handshakes()).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_e_init_payload_not_a_json_object_fails_before_the_network() {
    let server = gql();
    let mut array = prices(&server.url());
    gql_ws(&mut array).init_payload = "[1]".into();
    let mut broken = prices(&server.url());
    gql_ws(&mut broken).init_payload = "{bad".into();
    let lab = lab(vec![array, broken], vec![], None).await;

    let (r, _rx, _cancel) = lab.open("a", 0).await;
    let e = err_of(r);
    assert_eq!(e.code(), "graphql.init_payload_invalid");
    assert_eq!(arg(&e, "line").as_deref(), Some("1"));
    assert_eq!(arg(&e, "column").as_deref(), Some("1"));

    let (r, _rx, _cancel) = lab.open("b", 1).await;
    let e = err_of(r);
    assert_eq!(e.code(), "graphql.init_payload_invalid");
    assert!(arg(&e, "line").is_some(), "{:?}", e.args());
    assert!(arg(&e, "column").is_some(), "{:?}", e.args());
    no_handshake(|| server.handshakes()).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_f_unknown_operation_name_fails_before_the_network() {
    let server = gql();
    let mut r = prices(&server.url());
    gql_body(&mut r, PRICES_QUERY, "", Some("Nope"));
    let lab = lab(vec![r], vec![], None).await;
    let (r, _rx, _cancel) = lab.open("t", 0).await;
    let e = err_of(r);
    assert_eq!(e.code(), "graphql.operation_not_found");
    assert_eq!(arg(&e, "name").as_deref(), Some("Nope"));
    no_handshake(|| server.handshakes()).await;
}

// ---------------------------------------------------------------- URL, TLS, proxy, scripts

#[tokio::test(flavor = "multi_thread")]
async fn ac08_a_graphql_ws_url_replaces_the_derived_one() {
    let server = gql();
    let mut r = prices(&server.url());
    gql_ws(&mut r).url = "ws://{{gqlHost}}/custom".into();
    let host = server.addr.to_string();
    let lab = lab(vec![r], vec![var("gqlHost", &host)], None).await;
    let (r, _rx, _cancel) = lab.opened("t", 0).await;
    let _handle = r.unwrap();
    assert_eq!(only(server.handshakes()).path_and_query, "/custom");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac08_a_empty_graphql_ws_url_keeps_host_port_path_and_query() {
    let server = gql();
    let url = format!("{}?tenant=acme", server.url());
    let lab = lab(vec![prices(&url)], vec![], None).await;
    let (r, _rx, _cancel) = lab.opened("t", 0).await;
    let _handle = r.unwrap();
    assert_eq!(
        only(server.handshakes()).path_and_query,
        "/graphql?tenant=acme"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac08_b_https_dials_wss_with_the_added_root_for_both_dialects() {
    let dir = tempfile::tempdir().unwrap();
    let gql_tls = graphql_ws::spawn(GqlOptions {
        tls: true,
        ..GqlOptions::default()
    });
    let sio_tls = sio::spawn(SioOptions {
        tls: true,
        ..SioOptions::default()
    });
    assert!(
        gql_tls.url().starts_with("https://localhost:"),
        "{}",
        gql_tls.url()
    );
    let gql_ca = ca_file(&dir, gql_tls.ca_pem.as_deref().unwrap());
    let sio_dir = tempfile::tempdir().unwrap();
    let sio_ca = ca_file(&sio_dir, sio_tls.ca_pem.as_deref().unwrap());
    let network = NetworkSettings {
        ca_cert_paths: vec![gql_ca, sio_ca],
        ..Default::default()
    };
    let requests = vec![
        prices(&gql_tls.url()),
        notifications(&sio_tls.url("/admin")),
    ];
    let lab = lab(requests, vec![], Some(network)).await;

    let (r, _rx, _cancel) = lab.opened("g", 0).await;
    let _gql = r.unwrap();
    assert_eq!(only(gql_tls.handshakes()).path_and_query, "/graphql");

    let (r, _rx2, _cancel2) = lab.opened("s", 1).await;
    let _sio = r.unwrap();
    let h = only(sio_tls.handshakes());
    assert_eq!(h.path_and_query, "/socket.io/?EIO=4&transport=websocket");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac08_c_proxy_gets_connect_for_both_dialects() {
    let px = connect_proxy().await;
    let gql_server = gql();
    let sio_fx = sio_server();
    let requests = vec![
        prices(&gql_server.url()),
        notifications(&sio_fx.url("/admin")),
    ];
    let lab = lab(requests, vec![], Some(proxied(&px.url))).await;

    let (r, _rx, _cancel) = lab.opened("g", 0).await;
    let _gql = r.unwrap();
    let (r, _rx2, _cancel2) = lab.opened("s", 1).await;
    let _sio = r.unwrap();

    let lines = px.lines();
    assert_eq!(
        lines,
        [
            format!("CONNECT {} HTTP/1.1", gql_server.addr),
            format!("CONNECT {} HTTP/1.1", sio_fx.addr),
        ]
    );
    assert!(gql_server.addr.to_string().starts_with("127.0.0.1:"));
    assert_eq!(gql_server.handshakes().len(), 1);
    assert_eq!(sio_fx.handshakes().len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac08_d_e_pre_request_header_reaches_both_dialect_handshakes_post_response_never_runs() {
    let pre =
        "pm.request.headers.add({key:'x-pre', value:'1'}); pm.environment.set('pre_ran', '1');";
    let post = "pm.environment.set('post_ran', '1');";
    let gql_server = gql();
    let sio_fx = sio_server();
    let mut p = prices(&gql_server.url());
    p.scripts = both(pre, post);
    let mut n = notifications(&sio_fx.url("/admin"));
    n.scripts = both(pre, post);
    let lab = lab(vec![p, n], vec![], None).await;
    (lab.fx.engine)
        .set_workspace_trust(TrustDecision::Trust)
        .await
        .unwrap();

    let (r, _rx, _cancel) = lab.opened("g", 0).await;
    let _gql = r.unwrap();
    let (r, _rx2, _cancel2) = lab.opened("s", 1).await;
    let _sio = r.unwrap();

    assert_eq!(header(&only(gql_server.handshakes()), "x-pre"), ["1"]);
    assert_eq!(header(&only(sio_fx.handshakes()), "x-pre"), ["1"]);
    // The variables the scripts wrote: the pre-request one (control), never the
    // post-response one, on either dialect.
    tokio::time::sleep(Duration::from_millis(200)).await;
    let local = dump(&lab.fx.engine.local_state().await.unwrap());
    assert!(local.contains("pre_ran"), "{local}");
    assert!(!local.contains("post_ran"), "{local}");
}

// ---------------------------------------------------------------- Socket.IO

#[tokio::test(flavor = "multi_thread")]
async fn ac09_a_sio_handshake_keeps_the_user_query_first_and_offers_no_subprotocol() {
    let server = sio_server();
    let url = format!("{}?token=1", server.url("/admin"));
    let lab = lab(vec![notifications(&url)], vec![], None).await;
    let (r, _rx, _cancel) = lab.opened("t", 0).await;
    let _handle = r.unwrap();
    let h = only(server.handshakes());
    assert_eq!(
        h.path_and_query,
        "/socket.io/?token=1&EIO=4&transport=websocket"
    );
    assert!(h.offered.is_empty(), "{h:?}");
    assert!(header(&h, "sec-websocket-protocol").is_empty(), "{h:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac09_b_sio_path_is_used_verbatim() {
    let server = sio_server();
    let mut r = notifications(&server.url("/admin"));
    sio_spec(&mut r).path = "/rt/".into();
    let lab = lab(vec![r], vec![], None).await;
    let (r, _rx, _cancel) = lab.opened("t", 0).await;
    let _handle = r.unwrap();
    assert_eq!(
        only(server.handshakes()).path_and_query,
        "/rt/?EIO=4&transport=websocket"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac09_f_refused_upgrade_is_sio_handshake_failed_with_the_status() {
    let server = sio::spawn(SioOptions {
        refuse_ws: true,
        ..SioOptions::default()
    });
    let lab = lab(vec![notifications(&server.url("/admin"))], vec![], None).await;
    let (r, _rx, _cancel) = lab.open("t", 0).await;
    let e = err_of(r);
    assert_eq!(e.code(), "sio.handshake_failed");
    assert_eq!(arg(&e, "status").as_deref(), Some("400"));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac09_h_auth_not_a_json_object_fails_before_the_network() {
    let server = sio_server();
    let mut r = notifications(&server.url("/admin"));
    sio_spec(&mut r).auth = "[1]".into();
    let lab = lab(vec![r], vec![], None).await;
    let (r, _rx, _cancel) = lab.open("t", 0).await;
    let e = err_of(r);
    assert_eq!(e.code(), "sio.auth_invalid");
    assert_eq!(arg(&e, "line").as_deref(), Some("1"));
    assert_eq!(arg(&e, "column").as_deref(), Some("1"));
    no_handshake(|| server.handshakes()).await;
}

// ---------------------------------------------------------------- commands

fn text(t: &str) -> OutgoingMessage {
    OutgoingMessage {
        format: MessageFormat::Text,
        text: t.into(),
    }
}

fn join() -> SioEmit {
    SioEmit {
        event: "join".into(),
        args: r#"["ops"]"#.into(),
        ack: false,
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_g_send_on_sio_and_emit_on_plain_websocket_are_unsupported() {
    let sio_fx = sio_server();
    let gql_server = gql();
    let mut plain = request("Echo", "GET", &gql_server.url().replacen("http", "ws", 1));
    plain.kind = RequestKind::Websocket;
    let requests = vec![notifications(&sio_fx.url("/admin")), plain];
    let lab = lab(requests, vec![], None).await;

    let (r, _rx, _cancel) = lab.opened("s", 0).await;
    let e = r.unwrap().send(text("hi")).await.unwrap_err();
    assert_eq!(e.code(), "session.cmd_unsupported");
    assert_eq!(arg(&e, "cmd").as_deref(), Some("send"));

    let (r, _rx2, _cancel2) = lab.opened("w", 1).await;
    let e = r.unwrap().emit(join()).await.unwrap_err();
    assert_eq!(e.code(), "session.cmd_unsupported");
    assert_eq!(arg(&e, "cmd").as_deref(), Some("emit"));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_h_emit_on_grpc_or_mcp_is_unsupported_and_the_session_stays_open() {
    use crate::grpc_services::rpc_fx::rpc;
    let fx = rpc().await;

    let live = fx.live("g", fx.ids.chat).await;
    let e = live.handle.emit(join()).await.unwrap_err();
    assert_eq!(e.code(), "session.cmd_unsupported");
    assert_eq!(arg(&e, "cmd").as_deref(), Some("emit"));
    let hello = OutgoingMessage {
        format: MessageFormat::Json,
        text: r#"{"name":"x"}"#.into(),
    };
    live.handle.send(hello).await.unwrap();

    let mut mcp = fx.live("m", fx.ids.modern_tools).await;
    mcp.ready().await;
    let e = mcp.handle.emit(join()).await.unwrap_err();
    assert_eq!(e.code(), "session.cmd_unsupported");
    assert_eq!(arg(&e, "cmd").as_deref(), Some("emit"));
    fx.engine.mcp_list("m", McpCallKind::Tool).await.unwrap();
}
