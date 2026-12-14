//! AC-07: a unary call (`Greeter.SayHello`) through a live session.

use base64::Engine as _;
use sendrook_engine::CancellationToken;
use sendrook_model::{
    Auth, CloseBy, DigestAuth, Extra, MessageDir, MessageKind, RequestEdit, SendContext,
    SessionEvent,
};
use serde_json::{Value, json};

use super::support::*;

/// Every event of a call of `id` until `Closed`.
async fn call(fx: &Rpc, id: sendrook_model::Id) -> Vec<SessionEvent> {
    let mut live = fx.live("t", id).await;
    live.until(|e| matches!(e, SessionEvent::Closed { .. }))
        .await
}

async fn set_headers(fx: &Rpc, headers: &[(&str, &str)]) {
    fx.edit(
        fx.ids.say_hello,
        RequestEdit::Headers(headers.iter().map(|(k, v)| kv(k, v)).collect()),
    )
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_a_one_interpolated_message_on_the_path() {
    let fx = rpc().await;
    call(&fx, fx.ids.say_hello).await;
    let calls = fx.grpc.calls();
    assert_eq!(calls.len(), 1, "{calls:?}");
    assert_eq!(calls[0].path, "/helloworld.Greeter/SayHello");
    assert_eq!(calls[0].messages, [json!({"name": "Sendrook"})]);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_b_metadata_received() {
    let fx = rpc().await;
    call(&fx, fx.ids.say_hello).await;
    let md = &fx.grpc.calls()[0].metadata;
    assert_eq!(values(md, "x-trace"), ["t1"]);
    assert_eq!(values(md, "authorization"), [format!("Bearer {API_KEY}")]);
    assert_eq!(values(md, "content-type"), ["application/grpc"]);
    assert_eq!(values(md, "te"), ["trailers"]);
    let ua = values(md, "user-agent");
    assert_eq!(ua.len(), 1, "{md:?}");
    assert!(ua[0].starts_with("sendrook/"), "{ua:?}");
}

fn tag(e: &SessionEvent) -> &'static str {
    match e {
        SessionEvent::Open { .. } => "open",
        SessionEvent::Message(_) => "message",
        SessionEvent::Status(_) => "status",
        SessionEvent::Closed { .. } => "closed",
        SessionEvent::Ready { .. } => "ready",
        SessionEvent::Reconnecting { .. } => "reconnecting",
    }
}

fn data_messages(events: &[SessionEvent]) -> Vec<sendrook_model::SessionMessage> {
    events
        .iter()
        .filter_map(|e| match e {
            SessionEvent::Message(m) if m.kind == MessageKind::Data => Some(m.clone()),
            _ => None,
        })
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_c_event_order_and_handshake() {
    let fx = rpc().await;
    let events = call(&fx, fx.ids.say_hello).await;
    let tags: Vec<&str> = events
        .iter()
        .filter(|e| match e {
            SessionEvent::Message(m) => m.kind == MessageKind::Data,
            _ => true,
        })
        .map(tag)
        .collect();
    assert_eq!(tags, ["open", "message", "status", "closed"]);
    let handshake = events
        .iter()
        .find_map(|e| match e {
            SessionEvent::Open { handshake } => Some(handshake.clone()),
            _ => None,
        })
        .unwrap();
    assert_eq!(handshake.sent.method, "POST");
    assert_eq!(
        handshake.sent.url,
        format!("{}/helloworld.Greeter/SayHello", fx.grpc.url())
    );
    assert_eq!(sent_values(&handshake.sent, "x-trace"), ["t1"]);
    assert_eq!(handshake.status, 200);
    assert_eq!(values(&handshake.headers, "x-echo-trace"), ["t1"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_d_reply_preview_is_proto3_json() {
    let fx = rpc().await;
    let events = call(&fx, fx.ids.say_hello).await;
    let data = data_messages(&events);
    assert_eq!(data.len(), 1);
    assert_eq!(data[0].dir, MessageDir::Received);
    let v: Value = serde_json::from_str(&data[0].preview).unwrap();
    assert_eq!(
        v,
        json!({"message": "Hello Sendrook", "at": "2026-12-14T00:00:00Z", "count": "1"})
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_e_status_ok_with_trailers_then_closed_by_server() {
    let fx = rpc().await;
    let events = call(&fx, fx.ids.say_hello).await;
    let status = events
        .iter()
        .find_map(|e| match e {
            SessionEvent::Status(s) => Some(s.clone()),
            _ => None,
        })
        .unwrap();
    assert_eq!((status.code, status.name.as_str()), (0, "OK"));
    assert_eq!(status.message, "");
    assert_eq!(values(&status.trailers, "x-served-by"), ["fixture"]);
    match events.last().unwrap() {
        SessionEvent::Closed { code, by, .. } => {
            assert_eq!(*code, Some(0));
            assert_eq!(*by, CloseBy::Server);
        }
        other => panic!("last event {other:?}"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_f_invalid_message_before_any_call() {
    let fx = rpc().await;
    fx.set_message(fx.ids.say_hello, r#"{"name": "#).await;
    let (code, args) = failure(&fx.engine, "t", fx.ids.say_hello, SendContext::default()).await;
    assert_eq!(code, "grpc.message_invalid");
    assert_eq!(args.get("line").map(String::as_str), Some("1"));
    assert!(args.contains_key("column"), "{args:?}");

    fx.set_message(fx.ids.say_hello, r#"{"nam": "x"}"#).await;
    let (code, _) = failure(&fx.engine, "t2", fx.ids.say_hello, SendContext::default()).await;
    assert_eq!(code, "grpc.message_invalid");
    assert!(fx.grpc.calls().is_empty(), "{:?}", fx.grpc.calls());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_g_unknown_method_not_found() {
    let fx = rpc().await;
    let mut spec = fx
        .engine
        .request(fx.ids.say_hello)
        .await
        .unwrap()
        .request
        .grpc
        .unwrap();
    spec.method = "helloworld.Greeter/Nope".into();
    fx.edit(fx.ids.say_hello, RequestEdit::Grpc(Some(spec)))
        .await;
    let (code, args) = failure(&fx.engine, "t", fx.ids.say_hello, SendContext::default()).await;
    assert_eq!(code, "grpc.method_not_found");
    assert_eq!(
        args.get("method").map(String::as_str),
        Some("helloworld.Greeter/Nope")
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_h_reserved_headers_dropped_with_warnings() {
    let fx = rpc().await;
    set_headers(
        &fx,
        &[
            ("X-Trace", "t1"),
            ("Content-Type", "text/plain"),
            ("TE", "x"),
            ("grpc-timeout", "1S"),
        ],
    )
    .await;
    let events = call(&fx, fx.ids.say_hello).await;
    let md = &fx.grpc.calls()[0].metadata;
    assert_eq!(values(md, "content-type"), ["application/grpc"]);
    assert_eq!(values(md, "te"), ["trailers"]);
    assert!(values(md, "grpc-timeout").is_empty(), "{md:?}");
    let handshake = events
        .iter()
        .find_map(|e| match e {
            SessionEvent::Open { handshake } => Some(handshake.clone()),
            _ => None,
        })
        .unwrap();
    let mut names: Vec<String> = with_code(&handshake.warnings, "grpc.header_reserved")
        .iter()
        .map(|d| {
            d.args
                .get("name")
                .cloned()
                .unwrap_or_default()
                .to_lowercase()
        })
        .collect();
    names.sort();
    assert_eq!(names, ["content-type", "grpc-timeout", "te"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_i_binary_metadata() {
    let fx = rpc().await;
    set_headers(&fx, &[("x-bin-bin", "!!")]).await;
    let (code, args) = failure(&fx.engine, "t", fx.ids.say_hello, SendContext::default()).await;
    assert_eq!(code, "grpc.metadata_invalid");
    assert_eq!(args.get("name").map(String::as_str), Some("x-bin-bin"));

    set_headers(&fx, &[("x-raw-bin", "AQI=")]).await;
    call(&fx, fx.ids.say_hello).await;
    let calls = fx.grpc.calls();
    let raw = values(&calls.last().unwrap().metadata, "x-raw-bin");
    assert_eq!(raw.len(), 1);
    let bytes = base64::engine::general_purpose::STANDARD_NO_PAD
        .decode(raw[0].trim_end_matches('='))
        .unwrap();
    assert_eq!(bytes, [1, 2]);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_j_digest_auth_warned_and_call_runs() {
    let fx = rpc().await;
    fx.edit(
        fx.ids.say_hello,
        RequestEdit::Auth(Auth::Digest(DigestAuth {
            username: "u".into(),
            password: "p".into(),
            algorithm: None,
            qop: None,
            extra: Extra::new(),
        })),
    )
    .await;
    let events = call(&fx, fx.ids.say_hello).await;
    let handshake = events
        .iter()
        .find_map(|e| match e {
            SessionEvent::Open { handshake } => Some(handshake.clone()),
            _ => None,
        })
        .unwrap();
    let warned = with_code(&handshake.warnings, "grpc.auth_unsupported");
    assert_eq!(warned.len(), 1, "{:?}", handshake.warnings);
    assert_eq!(
        warned[0].args.get("type").map(String::as_str),
        Some("digest")
    );
    assert!(
        events
            .iter()
            .any(|e| matches!(e, SessionEvent::Status(s) if s.code == 0))
    );
    let md = &fx.grpc.calls()[0].metadata;
    assert!(values(md, "authorization").is_empty(), "{md:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_k_plain_send_refuses_grpc_and_mcp() {
    let probe = probe();
    let fx =
        rpc_with(|ws, ids| set_command(ws, ids.local_tools, &probe.command("--era legacy"))).await;
    for (id, kind) in [(fx.ids.say_hello, "grpc"), (fx.ids.local_tools, "mcp")] {
        let (code, args) = err_of(
            fx.engine
                .execute(id, SendContext::default(), CancellationToken::new())
                .await,
        );
        assert_eq!(code, "send.kind_unsupported");
        assert_eq!(args.get("kind").map(String::as_str), Some(kind));
    }
    assert!(fx.grpc.calls().is_empty());
    assert_eq!(fx.grpc.reflection_calls(), 0);
    assert!(!probe.ran(), "a process was started");
}
