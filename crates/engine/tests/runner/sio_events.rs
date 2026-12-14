//! Socket.IO emits, acks, listeners and binary events against the fixture server.
//!
//! The fixture (`fixture::sio`) answers EVENT packets by name: `join` → `43[/ns,]<id>["ok",
//! room]` when an ack was asked, then `42[/ns,]["notify",{"room": room,"n":1}]`; `file` →
//! `451-[/ns,]["file",{"_placeholder":true,"num":0}]` plus the binary frame `[1,2,3]`;
//! `ask` → `42[/ns,]7["ask","q"]`; `garbage` → `4zz`; anything else (`slow`) → nothing.

use std::time::{Duration, Instant};

use sendrook_engine::fixture::sio::SioOptions;
use sendrook_engine::{EngineError, SessionHandle};
use sendrook_model::{MessageDir, MessageKind, SessionEvent, SessionMessage, SioEmit};
use serde_json::{Value, json};
use tokio_tungstenite::tungstenite::Message as WsMessage;

use crate::sio_session::{
    Live, OPEN, detail, error_of, eventually, frames_with, lab, notifications, root, scripted,
    server, spec,
};

fn emit(event: &str, args: &str, ack: bool) -> SioEmit {
    SioEmit {
        event: event.into(),
        args: args.into(),
        ack,
    }
}

async fn emitted(handle: &SessionHandle, event: &str, args: &str, ack: bool) {
    handle.emit(emit(event, args, ack)).await.unwrap();
}

fn parsed(preview: &str) -> Value {
    serde_json::from_str(preview).unwrap_or_else(|e| panic!("{preview:?}: {e}"))
}

fn is(m: &SessionMessage, dir: MessageDir, kind: MessageKind, event: &str) -> bool {
    (m.dir, m.kind) == (dir, kind) && m.event.as_deref() == Some(event)
}

fn arg(e: &EngineError, key: &str) -> Option<String> {
    e.args().get(key).cloned()
}

// ---------------------------------------------------------------- emit and receive

#[tokio::test(flavor = "multi_thread")]
async fn ac11_a_b_emit_sends_an_event_packet_and_the_reply_is_logged() {
    let server = server(SioOptions::default());
    let lab = lab(vec![notifications(&server.url("/admin"))]).await;
    let mut live = lab.open("a", 0).await;
    live.opened().await;
    emitted(&live.handle, "join", "[\"ops\"]", false).await;

    let sent = live
        .row(|m| is(m, MessageDir::Sent, MessageKind::Event, "join"))
        .await;
    assert_eq!(parsed(&sent.preview), json!(["ops"]));
    assert_eq!(sent.ack_id, None);
    let notify = live
        .row(|m| is(m, MessageDir::Received, MessageKind::Event, "notify"))
        .await;
    assert_eq!(parsed(&notify.preview), json!([{"room": "ops", "n": 1}]));
    assert_eq!(frames_with(&server, "42"), [r#"42/admin,["join","ops"]"#]);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_c_ac12_d_unlistened_event_with_server_ack_id_is_logged_never_answered() {
    let server = server(SioOptions::default());
    let mut r = notifications(&server.url("/admin"));
    spec(&mut r).listeners = vec!["notify".into()];
    let lab = lab(vec![r]).await;
    let mut live = lab.open("a", 0).await;
    live.opened().await;
    emitted(&live.handle, "ask", "[]", false).await;

    let ask = live
        .row(|m| is(m, MessageDir::Received, MessageKind::Event, "ask"))
        .await;
    assert_eq!(ask.ack_id, Some(7));
    live.drain(Duration::from_millis(500)).await;
    assert!(
        frames_with(&server, "43").is_empty(),
        "{:?}",
        server.frames()
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_d_main_namespace_has_no_prefix_and_empty_args_send_the_name_only() {
    let server = server(SioOptions::default());
    let lab = lab(vec![
        root(&server.url("/")),
        notifications(&server.url("/admin")),
    ])
    .await;

    let mut main = lab.open("r", 0).await;
    main.opened().await;
    emitted(&main.handle, "join", "[\"ops\"]", false).await;
    eventually("the root emit", || !frames_with(&server, "42").is_empty()).await;
    assert_eq!(frames_with(&server, "42"), [r#"42["join","ops"]"#]);

    let mut admin = lab.open("a", 1).await;
    admin.opened().await;
    emitted(&admin.handle, "join", "[]", false).await;
    eventually("the admin emit", || frames_with(&server, "42").len() == 2).await;
    assert_eq!(frames_with(&server, "42")[1], r#"42/admin,["join"]"#);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_e_reserved_names_non_arrays_and_empty_names_are_refused_unsent() {
    let server = server(SioOptions::default());
    let lab = lab(vec![notifications(&server.url("/admin"))]).await;
    let mut live = lab.open("a", 0).await;
    live.opened().await;

    let reserved = [
        "connect",
        "connect_error",
        "disconnect",
        "disconnecting",
        "newListener",
        "removeListener",
    ];
    let cases = (reserved.iter().map(|name| (*name, "[\"ops\"]", "reserved"))).chain([
        ("join", r#"{"a":1}"#, "not_array"),
        ("join", "[bad", "not_array"),
        ("", "[\"ops\"]", "empty"),
    ]);
    for (event, args, reason) in cases {
        let e = (live.handle)
            .emit(emit(event, args, false))
            .await
            .expect_err(event);
        assert_eq!(e.code(), "sio.emit_invalid", "{event} {args}");
        assert_eq!(arg(&e, "reason").as_deref(), Some(reason), "{event} {args}");
    }
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(
        frames_with(&server, "42").is_empty(),
        "{:?}",
        server.frames()
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_f_emit_over_the_server_max_payload_is_refused_unsent() {
    let server = server(SioOptions {
        max_payload: 100,
        ..SioOptions::default()
    });
    let lab = lab(vec![notifications(&server.url("/admin"))]).await;
    let mut live = lab.open("a", 0).await;
    live.opened().await;

    let args = json!(["x".repeat(195)]).to_string();
    assert!(args.len() >= 199, "{}", args.len());
    let e = (live.handle)
        .emit(emit("join", &args, false))
        .await
        .expect_err("over max payload");
    assert_eq!(e.code(), "sio.payload_too_large");
    assert_eq!(arg(&e, "max").as_deref(), Some("100"));
    let bytes: u64 = arg(&e, "bytes").unwrap().parse().unwrap();
    assert!(bytes > 100, "{bytes}");
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(
        frames_with(&server, "42").is_empty(),
        "{:?}",
        server.frames()
    );
}

// ---------------------------------------------------------------- acks

#[tokio::test(flavor = "multi_thread")]
async fn ac12_a_b_ack_ids_count_from_one_and_the_server_ack_is_logged() {
    let server = server(SioOptions::default());
    let lab = lab(vec![notifications(&server.url("/admin"))]).await;
    let mut live = lab.open("a", 0).await;
    live.opened().await;

    emitted(&live.handle, "join", "[\"ops\"]", true).await;
    let sent = live
        .row(|m| is(m, MessageDir::Sent, MessageKind::Event, "join"))
        .await;
    assert_eq!(sent.ack_id, Some(1));
    let ack = live
        .row(|m| (m.dir, m.kind) == (MessageDir::Received, MessageKind::Ack))
        .await;
    assert_eq!(ack.ack_id, Some(1));
    assert_eq!(parsed(&ack.preview), json!(["ok", "ops"]));

    emitted(&live.handle, "join", "[\"ops\"]", false).await;
    emitted(&live.handle, "join", "[\"ops\"]", true).await;
    eventually("three emits", || frames_with(&server, "42").len() == 3).await;
    assert_eq!(
        frames_with(&server, "42"),
        [
            r#"42/admin,1["join","ops"]"#,
            r#"42/admin,["join","ops"]"#,
            r#"42/admin,2["join","ops"]"#,
        ]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac12_c_unanswered_ack_logs_a_timeout_row_after_ten_seconds_and_stays_open() {
    let server = server(SioOptions::default());
    let lab = lab(vec![notifications(&server.url("/admin"))]).await;
    let mut live = lab.open("a", 0).await;
    live.opened().await;

    let start = Instant::now();
    emitted(&live.handle, "slow", "[]", true).await;
    let sent = live
        .row(|m| is(m, MessageDir::Sent, MessageKind::Event, "slow"))
        .await;
    let id = sent.ack_id.expect("an ack id");
    let timeout = timeout_row(&mut live).await;
    let after = start.elapsed();
    assert!(
        (Duration::from_millis(9_900)..=Duration::from_millis(11_000)).contains(&after),
        "{after:?}"
    );
    assert_eq!(timeout.ack_id, Some(id));
    assert!(
        !live
            .seen
            .iter()
            .any(|e| matches!(e, SessionEvent::Closed { .. }))
    );

    emitted(&live.handle, "join", "[\"ops\"]", false).await;
    eventually("the emit after the timeout", || {
        frames_with(&server, "42").contains(&r#"42/admin,["join","ops"]"#.to_owned())
    })
    .await;
}

/// The `info`/`ack` row of an ack timeout; waits past the shared 5 s event wait.
async fn timeout_row(live: &mut Live) -> SessionMessage {
    let deadline = Instant::now() + Duration::from_secs(12);
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        let e = tokio::time::timeout(left, live.rx.recv())
            .await
            .unwrap_or_else(|_| panic!("no ack timeout row; seen {:?}", live.seen))
            .expect("events channel closed");
        live.seen.push(e.clone());
        if let SessionEvent::Message(m) = e
            && is(&m, MessageDir::Info, MessageKind::Ack, "sio.ack_timeout")
        {
            return m;
        }
    }
}

// ---------------------------------------------------------------- binary and bad packets

#[tokio::test(flavor = "multi_thread")]
async fn ac13_a_b_binary_event_is_one_row_with_inlined_attachment_and_its_text_packet() {
    let server = server(SioOptions::default());
    let lab = lab(vec![notifications(&server.url("/admin"))]).await;
    let mut live = lab.open("a", 0).await;
    live.opened().await;
    emitted(&live.handle, "file", "[]", false).await;

    let file = live
        .row(|m| is(m, MessageDir::Received, MessageKind::Event, "file"))
        .await;
    assert_eq!(
        parsed(&file.preview),
        json!([{"_binary": {"size": 3, "base64": "AQID"}}])
    );
    live.drain(Duration::from_millis(500)).await;
    let received: Vec<_> = (live.rows().into_iter())
        .filter(|m| m.dir == MessageDir::Received)
        .filter(|m| m.event.as_deref() == Some("file") || m.kind == MessageKind::Binary)
        .collect();
    assert_eq!(received.len(), 1, "{received:?}");

    let body = lab.fx.engine.session_message("a", file.seq).unwrap();
    assert_eq!(
        body.data,
        r#"451-/admin,["file",{"_placeholder":true,"num":0}]"#
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_c_placeholder_without_its_attachment_is_packet_invalid() {
    // The placeholder names attachment 1 but the packet carries one attachment (0).
    let packet = r#"451-/admin,["file",{"_placeholder":true,"num":1}]"#;
    let origin = scripted(
        Some(OPEN),
        vec![WsMessage::text(packet), WsMessage::binary(vec![1u8])],
    )
    .await;
    let lab = lab(vec![notifications(&format!("{origin}/admin"))]).await;
    let mut live = lab.open("a", 0).await;
    let by = live.closed().await;
    assert_eq!(error_of(&by).code, "sio.packet_invalid");
    assert!(live.reconnects().is_empty(), "{:?}", live.seen);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_c_unparsable_packet_closes_by_error_packet_invalid_without_reconnect() {
    let server = server(SioOptions::default());
    let lab = lab(vec![notifications(&server.url("/admin"))]).await;
    let mut live = lab.open("a", 0).await;
    live.opened().await;
    emitted(&live.handle, "garbage", "[]", false).await;

    let by = live.closed().await;
    let e = error_of(&by);
    assert_eq!(e.code, "sio.packet_invalid");
    assert_eq!(detail(e, "preview").as_deref(), Some("4zz"));
    live.drain(Duration::from_millis(500)).await;
    assert!(live.reconnects().is_empty(), "{:?}", live.seen);
}
