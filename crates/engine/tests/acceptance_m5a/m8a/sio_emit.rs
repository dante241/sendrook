//! AC-11.a–h: `SessionHandle::emit` and received Socket.IO events.

use std::time::Duration;

use sendrook_engine::fixture::sio::SioOptions;
use sendrook_model::{
    Extra, GrpcSource, GrpcSpec, McpCall, McpCallKind, McpSpec, McpTransport, MessageDir,
    MessageFormat, MessageKind, OutgoingMessage, Request, RequestKind, SessionEvent,
};

use super::support::*;

#[tokio::test(flavor = "multi_thread")]
async fn ac11_a_emit_without_ack() {
    let fx = dialects().await;
    let (mut live, _) = fx.open("t", fx.ids.sio).await;
    live.handle
        .emit(emit("join", r#"["ops"]"#, false))
        .await
        .unwrap();
    let sent = live
        .message(row(MessageDir::Sent, MessageKind::Event, "join"))
        .await;
    assert_eq!(sent.preview, r#"["ops"]"#);
    assert_eq!(sent.ack_id, None);
    eventually(
        || {
            fx.sio
                .frames()
                .iter()
                .any(|f| f == r#"42/admin,["join","ops"]"#)
        },
        "the join frame",
    )
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_b_received_event_row() {
    let fx = dialects().await;
    let (mut live, _) = fx.open("t", fx.ids.sio).await;
    live.handle
        .emit(emit("join", r#"["ops"]"#, false))
        .await
        .unwrap();
    let got = live
        .message(row(MessageDir::Received, MessageKind::Event, "notify"))
        .await;
    assert_eq!(got.preview, r#"[{"room":"ops","n":1}]"#);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_c_event_outside_listeners_still_logged() {
    let fx = dialects().await;
    let (mut live, _) = fx.open("t", fx.ids.sio).await;
    live.handle.emit(emit("ask", "[]", false)).await.unwrap();
    live.message(row(MessageDir::Received, MessageKind::Event, "ask"))
        .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_d_root_namespace_and_empty_args() {
    let fx = dialects().await;
    let (live, _) = fx.open("t", fx.ids.sio_root).await;
    live.handle
        .emit(emit("join", r#"["ops"]"#, false))
        .await
        .unwrap();
    eventually(
        || fx.sio.frames().iter().any(|f| f == r#"42["join","ops"]"#),
        "the root join frame",
    )
    .await;

    let (live, _) = fx.open("u", fx.ids.sio).await;
    live.handle.emit(emit("join", "[]", false)).await.unwrap();
    eventually(
        || fx.sio.frames().iter().any(|f| f == r#"42/admin,["join"]"#),
        "the join frame without args",
    )
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_e_invalid_emits_send_nothing() {
    let fx = dialects().await;
    let (mut live, _) = fx.open("t", fx.ids.sio).await;
    let before = fx.sio.frames().len();
    for event in [
        "connect",
        "connect_error",
        "disconnect",
        "disconnecting",
        "newListener",
        "removeListener",
    ] {
        let (code, args) = err_of(live.handle.emit(emit(event, "[]", false)).await);
        assert_eq!(code, "sio.emit_invalid", "{event}");
        assert_eq!(arg(&args, "reason"), Some("reserved"), "{event}");
    }
    for args in [r#"{"a":1}"#, "[bad"] {
        let (code, a) = err_of(live.handle.emit(emit("join", args, false)).await);
        assert_eq!(code, "sio.emit_invalid", "{args}");
        assert_eq!(arg(&a, "reason"), Some("not_array"), "{args}");
    }
    let (code, args) = err_of(live.handle.emit(emit("", "[]", false)).await);
    assert_eq!(code, "sio.emit_invalid");
    assert_eq!(arg(&args, "reason"), Some("empty"));
    live.drain_for(Duration::from_millis(200)).await;
    let sent: Vec<String> = fx.sio.frames()[before..]
        .iter()
        .filter(|f| f.starts_with("42"))
        .cloned()
        .collect();
    assert!(sent.is_empty(), "{sent:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_f_emit_over_max_payload_refused() {
    let fx = with_sio(SioOptions {
        max_payload: 100,
        ..SioOptions::default()
    })
    .await;
    let (mut live, _) = fx.open("t", fx.ids.sio).await;
    let args = format!(r#"["{}"]"#, "x".repeat(190));
    let (code, a) = err_of(live.handle.emit(emit("join", &args, false)).await);
    assert_eq!(code, "sio.payload_too_large");
    assert_eq!(arg(&a, "max"), Some("100"));
    let bytes: u64 = arg(&a, "bytes").unwrap().parse().unwrap();
    assert!(bytes > 100, "{bytes}");
    live.drain_for(Duration::from_millis(200)).await;
    assert!(!fx.sio.frames().iter().any(|f| f.starts_with("42")));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_g_send_on_sio_and_emit_on_plain_ws_unsupported() {
    let fx = dialects().await;
    let (live, _) = fx.open("t", fx.ids.sio).await;
    let (code, args) = err_of(live.handle.send(text_msg("hi")).await);
    assert_eq!(code, "session.cmd_unsupported");
    assert_eq!(arg(&args, "cmd"), Some("send"));

    let mut ws = Request::new_of_kind("Plain", RequestKind::Websocket);
    ws.url = format!("ws://127.0.0.1:{}/graphql", fx.gql.addr.port());
    let fx = dialects_with(|w, _| {
        add(w, ws.clone());
    })
    .await;
    let (live, _) = fx.open("w", ws.id).await;
    let (code, args) = err_of(live.handle.emit(emit("join", "[]", false)).await);
    assert_eq!(code, "session.cmd_unsupported");
    assert_eq!(arg(&args, "cmd"), Some("emit"));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_h_emit_on_grpc_and_mcp_unsupported_session_stays_open() {
    let grpc = sendrook_grpc::fixture::spawn(sendrook_grpc::fixture::FixtureOptions::default());
    let mcp = sendrook_mcp::fixture::http();
    let mut chat = request(
        "Greeter.Chat",
        RequestKind::Grpc,
        "POST",
        &format!("grpc://{}", grpc.addr),
    );
    chat.grpc = Some(GrpcSpec {
        source: GrpcSource::Reflection,
        method: "helloworld.Greeter/Chat".into(),
        message: String::new(),
        extra: Extra::new(),
    });
    let mut tools = request(
        "Remote tools",
        RequestKind::Mcp,
        "POST",
        &format!("{}/mcp", mcp.base_url),
    );
    tools.mcp = Some(McpSpec {
        transport: McpTransport::http(),
        call: Some(McpCall {
            kind: McpCallKind::Tool,
            name: "search_files".into(),
            arguments: "{}".into(),
        }),
        extra: Extra::new(),
    });
    let (chat_id, tools_id) = (chat.id, tools.id);
    let fx = dialects_with(|w, _| {
        add(w, chat);
        add(w, tools);
    })
    .await;

    let mut live = fx.live("g", chat_id).await;
    let (code, args) = err_of(live.handle.emit(emit("join", "[]", false)).await);
    assert_eq!(code, "session.cmd_unsupported");
    assert_eq!(arg(&args, "cmd"), Some("emit"));
    live.handle
        .send(OutgoingMessage {
            format: MessageFormat::Json,
            text: r#"{"name":"x"}"#.into(),
        })
        .await
        .unwrap();
    live.message(|m| m.dir == MessageDir::Received && m.kind == MessageKind::Data)
        .await;

    let mut live = fx.live("m", tools_id).await;
    loop {
        match live.next().await {
            SessionEvent::Ready { .. } => break,
            SessionEvent::Closed { by, .. } => panic!("closed before ready: {by:?}"),
            _ => {}
        }
    }
    let (code, args) = err_of(live.handle.emit(emit("join", "[]", false)).await);
    assert_eq!(code, "session.cmd_unsupported");
    assert_eq!(arg(&args, "cmd"), Some("emit"));
    live.drain_for(Duration::from_millis(300)).await;
    assert!(
        !live
            .seen
            .iter()
            .any(|e| matches!(e, SessionEvent::Closed { .. })),
        "{:?}",
        live.seen
    );
}
