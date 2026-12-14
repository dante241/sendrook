//! A unary gRPC call (`Greeter.SayHello`): the live session driver (`open_session`) and the
//! one-shot `Engine::grpc_call`; metadata, warnings, error status, deadline and limits.

use std::time::{Duration, Instant};

use base64::Engine as _;
use sendrook_engine::CancellationToken;
use sendrook_model::{Auth, CloseBy, DigestAuth, Extra, Id, MessageDir, MessageKind};
use sendrook_model::{RequestEdit, SendContext, SessionEvent, SessionHandshake, SessionMessage};
use serde_json::{Value, json};

use crate::grpc_services::rpc_fx::*;

/// Every event of a session of `id` up to and including `Closed`.
async fn call(fx: &Rpc, id: Id) -> Vec<SessionEvent> {
    let mut live = fx.live("t", id).await;
    live.until(|e| matches!(e, SessionEvent::Closed { .. }))
        .await
}

fn handshake(events: &[SessionEvent]) -> SessionHandshake {
    let open = events.iter().find_map(|e| match e {
        SessionEvent::Open { handshake } => Some(handshake.clone()),
        _ => None,
    });
    open.expect("an Open event")
}

fn messages(events: &[SessionEvent]) -> Vec<SessionMessage> {
    (events.iter())
        .filter_map(|e| match e {
            SessionEvent::Message(m) => Some(m.clone()),
            _ => None,
        })
        .collect()
}

async fn set_headers(fx: &Rpc, headers: &[(&str, &str)]) {
    let list = headers.iter().map(|(k, v)| kv(k, v)).collect();
    fx.edit(fx.ids.say_hello, RequestEdit::Headers(list)).await;
}

fn json(text: &str) -> Value {
    serde_json::from_str(text).unwrap_or_else(|e| panic!("{e}: {text}"))
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_a_one_interpolated_message_on_the_method_path() {
    let fx = rpc().await;
    call(&fx, fx.ids.say_hello).await;
    let calls = fx.grpc.calls();
    assert_eq!(calls.len(), 1, "{calls:?}");
    assert_eq!(calls[0].path, "/helloworld.Greeter/SayHello");
    assert_eq!(calls[0].messages, [json!({"name": "Sendrook"})]);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_b_metadata_from_headers_auth_and_protocol() {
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

#[tokio::test(flavor = "multi_thread")]
async fn ac07_c_open_message_status_closed_with_handshake() {
    let fx = rpc().await;
    let events = call(&fx, fx.ids.say_hello).await;
    let order: Vec<&str> = (events.iter())
        .map(|e| match e {
            SessionEvent::Open { .. } => "open",
            SessionEvent::Message(_) => "message",
            SessionEvent::Status(_) => "status",
            SessionEvent::Closed { .. } => "closed",
            _ => "other",
        })
        .collect();
    assert_eq!(order, ["open", "message", "status", "closed"], "{events:?}");

    let h = handshake(&events);
    assert_eq!(h.sent.method, "POST");
    let url = format!("{}/helloworld.Greeter/SayHello", fx.grpc.url());
    assert_eq!(h.sent.url, url);
    assert_eq!(sent_values(&h.sent, "x-trace"), ["t1"]);
    // The metadata as sent (AC-07.b): the handshake is the wire request, not history.
    let auth = sent_values(&h.sent, "authorization");
    assert_eq!(auth, [format!("Bearer {API_KEY}")]);
    assert_eq!(h.status, 200);
    assert_eq!(values(&h.headers, "x-echo-trace"), ["t1"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_d_received_data_message_is_proto3_json() {
    let fx = rpc().await;
    let events = call(&fx, fx.ids.say_hello).await;
    let got = messages(&events);
    assert_eq!(got.len(), 1, "{got:?}");
    assert_eq!(got[0].dir, MessageDir::Received);
    assert_eq!(got[0].kind, MessageKind::Data);
    assert_eq!(
        json(&got[0].preview),
        json!({"message": "Hello Sendrook", "at": "2026-12-14T00:00:00Z", "count": "1"})
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_e_status_ok_with_trailers_then_closed_by_server() {
    let fx = rpc().await;
    let mut live = fx.live("t", fx.ids.say_hello).await;
    let status = live.status().await;
    assert_eq!(
        (status.code, &*status.name, &*status.message),
        (0, "OK", "")
    );
    assert_eq!(values(&status.trailers, "x-served-by"), ["fixture"]);
    let (code, _, by) = live.closed().await;
    assert_eq!(code, Some(0));
    assert_eq!(by, CloseBy::Server);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_f_invalid_message_fails_before_any_call() {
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
    let mut spec = (fx.engine.request(fx.ids.say_hello).await.unwrap())
        .request
        .grpc
        .unwrap();
    spec.method = "helloworld.Greeter/Nope".into();
    fx.edit(fx.ids.say_hello, RequestEdit::Grpc(Some(spec)))
        .await;
    let (code, args) = failure(&fx.engine, "t", fx.ids.say_hello, SendContext::default()).await;
    assert_eq!(code, "grpc.method_not_found");
    let method = args.get("method").map(String::as_str);
    assert_eq!(method, Some("helloworld.Greeter/Nope"));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_h_reserved_headers_not_sent_and_warned() {
    let fx = rpc().await;
    let user = [
        ("Content-Type", "text/plain"),
        ("TE", "x"),
        ("grpc-timeout", "1S"),
    ];
    set_headers(&fx, &user).await;
    let events = call(&fx, fx.ids.say_hello).await;
    let md = &fx.grpc.calls()[0].metadata;
    assert_eq!(values(md, "content-type"), ["application/grpc"]);
    assert_eq!(values(md, "te"), ["trailers"]);
    assert!(values(md, "grpc-timeout").is_empty(), "{md:?}");

    let warnings = handshake(&events).warnings;
    let mut names: Vec<String> = with_code(&warnings, "grpc.header_reserved")
        .iter()
        .map(|d| d.args.get("name").cloned().unwrap_or_default())
        .map(|n| n.to_ascii_lowercase())
        .collect();
    names.sort();
    assert_eq!(
        names,
        ["content-type", "grpc-timeout", "te"],
        "{warnings:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_i_binary_metadata_is_base64() {
    let fx = rpc().await;
    set_headers(&fx, &[("x-bin-bin", "!!")]).await;
    let (code, args) = failure(&fx.engine, "t", fx.ids.say_hello, SendContext::default()).await;
    assert_eq!(code, "grpc.metadata_invalid");
    assert_eq!(args.get("name").map(String::as_str), Some("x-bin-bin"));

    set_headers(&fx, &[("x-raw-bin", "AQI=")]).await;
    call(&fx, fx.ids.say_hello).await;
    let calls = fx.grpc.calls();
    let raw = values(&calls.last().unwrap().metadata, "x-raw-bin");
    assert_eq!(raw.len(), 1, "{calls:?}");
    let bytes = base64::engine::general_purpose::STANDARD_NO_PAD
        .decode(raw[0].trim_end_matches('='))
        .unwrap();
    assert_eq!(bytes, [1, 2]);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_j_digest_auth_is_warned_and_the_call_runs() {
    let fx = rpc().await;
    let digest = Auth::Digest(DigestAuth {
        username: "u".into(),
        password: "p".into(),
        algorithm: None,
        qop: None,
        extra: Extra::new(),
    });
    fx.edit(fx.ids.say_hello, RequestEdit::Auth(digest)).await;
    let events = call(&fx, fx.ids.say_hello).await;
    let warnings = handshake(&events).warnings;
    let warned = with_code(&warnings, "grpc.auth_unsupported");
    assert_eq!(warned.len(), 1, "{warnings:?}");
    let kind = warned[0].args.get("type").map(String::as_str);
    assert_eq!(kind, Some("digest"));
    let ok = |e: &SessionEvent| matches!(e, SessionEvent::Status(s) if s.code == 0);
    assert!(events.iter().any(ok), "{events:?}");
    let md = &fx.grpc.calls()[0].metadata;
    assert!(values(md, "authorization").is_empty(), "{md:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_k_plain_send_refuses_grpc_and_mcp() {
    // A stdio command that records its own start: it must never run.
    let probe = probe();
    let command = probe.command("--era legacy");
    let fx = rpc_with(|ws, ids| set_command(ws, ids.local_tools, &command)).await;
    let ids = &fx.ids;
    let cases = [
        (ids.say_hello, "grpc"),
        (ids.remote_tools, "mcp"),
        (ids.local_tools, "mcp"),
    ];
    for (id, kind) in cases {
        let sent = fx
            .engine
            .execute(id, SendContext::default(), CancellationToken::new())
            .await;
        let (code, args) = err_of(sent);
        assert_eq!(code, "send.kind_unsupported", "{kind}");
        assert_eq!(args.get("kind").map(String::as_str), Some(kind));
    }
    assert!(fx.grpc.calls().is_empty(), "{:?}", fx.grpc.calls());
    assert_eq!(fx.grpc.reflection_calls(), 0);
    assert!(fx.mcp.requests().is_empty(), "{:?}", fx.mcp.requests());
    assert!(!probe.ran(), "a process was started");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac07_d_one_shot_call_returns_handshake_messages_and_status() {
    let fx = rpc().await;
    let reply = fx
        .engine
        .grpc_call(
            fx.ids.say_hello,
            SendContext::default(),
            CancellationToken::new(),
        )
        .await
        .unwrap_or_else(|e| panic!("grpc_call: {} {:?}", e.code(), e.args()));
    let url = format!("{}/helloworld.Greeter/SayHello", fx.grpc.url());
    assert_eq!(reply.handshake.sent.url, url);
    assert_eq!(reply.handshake.status, 200);
    let got: Vec<Value> = reply.messages.iter().map(|m| json(m)).collect();
    assert_eq!(
        got,
        [json!({"message": "Hello Sendrook", "at": "2026-12-14T00:00:00Z", "count": "1"})]
    );
    assert_eq!((reply.status.code, &*reply.status.name), (0, "OK"));
    assert_eq!(fx.grpc.calls()[0].messages, [json!({"name": "Sendrook"})]);
}

// ---------------------------------------------------------------- status and limits

#[tokio::test(flavor = "multi_thread")]
async fn ac09_a_error_status_is_an_event_not_an_open_error() {
    let fx = rpc().await;
    fx.set_message(fx.ids.say_hello, r#"{"name": "fail"}"#)
        .await;
    let mut live = fx.live("t", fx.ids.say_hello).await;
    let status = live.status().await;
    assert_eq!(status.code, 3);
    assert_eq!(status.name, "INVALID_ARGUMENT");
    assert_eq!(status.message, "name must not be fail");
    let details = json(status.details_json.as_deref().expect("details_json"));
    assert_eq!(details["code"], 3, "{details}");
    let (code, _, by) = live.closed().await;
    assert_eq!(code, Some(3));
    assert_eq!(by, CloseBy::Server);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac09_b_deadline_is_sent_and_exceeded() {
    let fx = rpc().await;
    fx.set_message(fx.ids.say_hello, r#"{"name": "slow"}"#)
        .await;
    fx.set_timeout(fx.ids.say_hello, 500).await;
    let started = Instant::now();
    let mut live = fx.live("t", fx.ids.say_hello).await;
    let status = live.status().await;
    let took = started.elapsed();
    assert!(took <= Duration::from_millis(1500), "{took:?}");
    assert_eq!((status.code, &*status.name), (4, "DEADLINE_EXCEEDED"));
    let md = &fx.grpc.calls()[0].metadata;
    assert_eq!(values(md, "grpc-timeout"), ["500m"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac09_c_timeout_0_sends_no_deadline() {
    let fx = rpc().await;
    fx.set_timeout(fx.ids.say_hello, 0).await;
    call(&fx, fx.ids.say_hello).await;
    let md = &fx.grpc.calls()[0].metadata;
    assert!(values(md, "grpc-timeout").is_empty(), "{md:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac09_d_reply_over_16_mib_closes_with_too_large() {
    let fx = rpc().await;
    fx.set_message(fx.ids.say_hello, r#"{"name": "big"}"#).await;
    let mut live = fx.live("t", fx.ids.say_hello).await;
    let (code, detail) = live.closed_by_error().await;
    assert_eq!(code, "grpc.message_too_large");
    assert_eq!(detail.get("max").map(String::as_str), Some("16777216"));
    assert!(detail.contains_key("bytes"), "{detail:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac09_e_compressed_reply_closes_unsupported() {
    let fx = rpc().await;
    set_headers(&fx, &[("x-compress", "1")]).await;
    let mut live = fx.live("t", fx.ids.say_hello).await;
    let (code, detail) = live.closed_by_error().await;
    assert_eq!(code, "grpc.compression_unsupported");
    assert_eq!(detail.get("encoding").map(String::as_str), Some("gzip"));
}
