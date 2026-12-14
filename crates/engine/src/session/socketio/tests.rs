//! Byte-vector tests of the state machine.

use std::time::{Duration, Instant};

use sendrook_model::{CloseBy, MessageKind, SioEmit};

use super::*;

const OPEN: &str =
    r#"0{"sid":"e-1","upgrades":[],"pingInterval":300,"pingTimeout":200,"maxPayload":100}"#;

fn texts(step: &Step) -> Vec<String> {
    (step.out.iter())
        .map(|o| match o {
            WsOut::Text(t) => t.clone(),
            WsOut::Close(code, _) => format!("close {code}"),
            WsOut::Binary(b) => format!("binary {}", b.len()),
        })
        .collect()
}

fn code(step: &Step) -> (String, bool) {
    match &step.event {
        Some(DialectEvent::End {
            by: CloseBy::Error { error },
            reconnect,
        }) => (error.code.clone(), *reconnect),
        other => panic!("no error end: {other:?}"),
    }
}

/// A state joined to `/admin` at `now`.
fn joined(now: Instant) -> SioState {
    let mut s = SioState::new(
        "/admin".into(),
        Some(r#"{"t":1}"#.into()),
        Duration::from_secs(5),
    );
    s.start(now);
    assert_eq!(texts(&s.on_text(OPEN, now)), [r#"40/admin,{"t":1}"#]);
    let step = s.on_text(r#"40/admin,{"sid":"s-1"}"#, now);
    assert_eq!(
        step.event,
        Some(DialectEvent::Open {
            sid: Some("s-1".into())
        })
    );
    s
}

fn emit(event: &str, args: &str, ack: bool) -> SioEmit {
    SioEmit {
        event: event.into(),
        args: args.into(),
        ack,
    }
}

#[test]
fn packets_parse_type_attachments_namespace_id_and_data() {
    let p = parse(r#"51-/admin,7["file",{"_placeholder":true,"num":0}]"#).unwrap();
    assert_eq!(
        (p.kind, p.attachments, p.namespace.as_str(), p.id),
        (b'5', Some(1), "/admin", Some(7))
    );
    let p = parse("1/admin,").unwrap();
    assert_eq!(
        (p.kind, p.namespace.as_str(), p.data),
        (b'1', "/admin", None)
    );
    let p = parse(r#"3[1]"#).unwrap();
    assert_eq!((p.namespace.as_str(), p.id), ("/", None));
    assert!(parse("zz").is_none());
    assert!(parse("2[bad").is_none());
    assert!(parse(r#"5["x"]"#).is_none());
}

#[test]
fn connect_follows_the_open_packet_with_or_without_namespace_and_auth() {
    let now = Instant::now();
    let mut root = SioState::new("/".into(), None, Duration::from_secs(5));
    root.start(now);
    assert_eq!(texts(&root.on_text(OPEN, now)), ["40"]);
    let mut bad = SioState::new("/".into(), None, Duration::from_secs(5));
    bad.start(now);
    assert_eq!(
        code(&bad.on_text("0nope", now)),
        ("sio.open_invalid".into(), false)
    );
}

#[test]
fn ping_is_answered_before_connect_but_logged_only_after() {
    let now = Instant::now();
    let mut s = SioState::new("/".into(), None, Duration::from_secs(5));
    s.start(now);
    s.on_text(OPEN, now);
    let step = s.on_text("2", now);
    assert_eq!((texts(&step), step.rows.len()), (vec!["3".to_owned()], 0));
    let mut s = joined(now);
    let step = s.on_text("2", now);
    let kinds: Vec<_> = step
        .rows
        .iter()
        .map(|r| (r.kind, r.preview.as_str()))
        .collect();
    assert_eq!(kinds, [(MessageKind::Ping, "2"), (MessageKind::Pong, "3")]);
}

#[test]
fn ping_timer_resets_on_each_ping_and_expires_after_interval_plus_timeout() {
    let now = Instant::now();
    let mut s = joined(now);
    assert_eq!(s.deadline(), Some(now + Duration::from_millis(500)));
    let later = now + Duration::from_millis(300);
    s.on_text("2", later);
    assert_eq!(s.deadline(), Some(later + Duration::from_millis(500)));
    let step = s.on_tick(later + Duration::from_millis(500));
    assert_eq!(code(&step), ("sio.ping_timeout".into(), true));
}

#[test]
fn connect_wait_expires_into_a_reconnecting_timeout() {
    let now = Instant::now();
    let mut s = SioState::new("/".into(), None, Duration::from_millis(700));
    s.start(now);
    assert_eq!(s.deadline(), Some(now + Duration::from_millis(700)));
    let step = s.on_tick(now + Duration::from_millis(700));
    assert_eq!(code(&step), ("sio.connect_timeout".into(), true));
}

#[test]
fn connect_error_ends_without_reconnect() {
    let now = Instant::now();
    let mut s = SioState::new("/private".into(), None, Duration::from_secs(5));
    s.start(now);
    s.on_text(OPEN, now);
    let step = s.on_text(r#"44/private,{"message":"not authorized"}"#, now);
    assert_eq!(code(&step), ("sio.connect_error".into(), false));
}

#[test]
fn emits_number_acks_from_one_and_check_names_args_and_payload() {
    let now = Instant::now();
    let mut s = joined(now);
    let frame = |s: &mut SioState, e: SioEmit| texts(&s.on_emit(&e, now).unwrap());
    assert_eq!(
        frame(&mut s, emit("join", r#"["ops"]"#, true)),
        [r#"42/admin,1["join","ops"]"#]
    );
    assert_eq!(
        frame(&mut s, emit("join", "", false)),
        [r#"42/admin,["join"]"#]
    );
    assert_eq!(
        frame(&mut s, emit("join", "[]", true)),
        [r#"42/admin,2["join"]"#]
    );
    for (event, args, reason) in [
        ("disconnect", "[]", "reserved"),
        ("join", r#"{"a":1}"#, "not_array"),
        ("", "[]", "empty"),
    ] {
        let e = s.on_emit(&emit(event, args, false), now).unwrap_err();
        assert_eq!(e.args()["reason"], reason);
    }
    let big = format!(r#"["{}"]"#, "x".repeat(100));
    let e = s.on_emit(&emit("join", &big, true), now).unwrap_err();
    assert_eq!(e.code(), "sio.payload_too_large");
    // A refused emit takes no ack id.
    assert_eq!(
        frame(&mut s, emit("join", "[]", true)),
        [r#"42/admin,3["join"]"#]
    );
}

#[test]
fn unanswered_ack_logs_a_timeout_row_and_an_answered_one_does_not() {
    let now = Instant::now();
    let mut s = joined(now);
    s.on_emit(&emit("slow", "[]", true), now).unwrap();
    s.on_emit(&emit("join", "[]", true), now).unwrap();
    let ack = s.on_text(r#"43/admin,2["ok"]"#, now);
    assert_eq!(
        (ack.rows[0].kind, ack.rows[0].ack_id),
        (MessageKind::Ack, Some(2))
    );
    s.on_text("2", now + Duration::from_millis(9_600));
    let step = s.on_tick(now + SIO_ACK_WAIT);
    let rows: Vec<_> = (step.rows.iter())
        .map(|r| (r.kind, r.ack_id, r.event.as_deref()))
        .collect();
    assert_eq!(rows, [(MessageKind::Ack, Some(1), Some("sio.ack_timeout"))]);
    assert!(step.event.is_none());
}

#[test]
fn binary_event_inlines_its_attachments_into_one_row() {
    let now = Instant::now();
    let mut s = joined(now);
    let packet = r#"451-/admin,["file",{"_placeholder":true,"num":0}]"#;
    assert!(s.on_text(packet, now).rows.is_empty());
    let step = s.on_binary(&Bytes::from_static(&[1, 2, 3]), now);
    assert_eq!(step.rows.len(), 1);
    assert_eq!(
        step.rows[0].preview,
        r#"[{"_binary":{"size":3,"base64":"AQID"}}]"#
    );
    assert_eq!(step.rows[0].raw, packet);
    // The wire size: the text packet and its attachment.
    assert_eq!(step.rows[0].size, 3 + packet.len() as u64);
    let step = s.on_text(r#"451-/admin,["file",{"_placeholder":true,"num":1}]"#, now);
    assert!(step.event.is_none());
    assert_eq!(
        code(&s.on_binary(&Bytes::from_static(&[1]), now)),
        ("sio.packet_invalid".into(), false)
    );
}

#[test]
fn binary_ack_answers_its_emit_with_one_ack_row() {
    let now = Instant::now();
    let mut s = joined(now);
    s.on_emit(&emit("upload", "[]", true), now).unwrap();
    let packet = r#"461-/admin,1[{"_placeholder":true,"num":0}]"#;
    assert!(s.on_text(packet, now).rows.is_empty());
    let step = s.on_binary(&Bytes::from_static(&[9, 9]), now);
    let r = &step.rows[0];
    assert_eq!((r.kind, r.ack_id), (MessageKind::Ack, Some(1)));
    assert_eq!(r.preview, r#"[{"_binary":{"size":2,"base64":"CQk="}}]"#);
    assert_eq!(r.size, 2 + packet.len() as u64);
    // Answered: no timeout row later.
    assert!(s.on_tick(now + SIO_ACK_WAIT).rows.is_empty());
}

#[test]
fn attachment_count_and_bytes_are_limited() {
    let now = Instant::now();
    let mut s = joined(now);
    let at_limit = format!(r#"45{SIO_MAX_ATTACHMENTS}-/admin,["file"]"#);
    assert!(s.on_text(&at_limit, now).event.is_none());
    let mut s = joined(now);
    let over = format!(r#"45{}-/admin,["file"]"#, SIO_MAX_ATTACHMENTS + 1);
    assert_eq!(
        code(&s.on_text(&over, now)),
        ("sio.packet_invalid".into(), false)
    );

    let mut s = joined(now);
    s.on_text(r#"452-/admin,["file"]"#, now);
    let half = SIO_MAX_ATTACHMENT_BYTES as usize / 2;
    assert!(
        s.on_binary(&Bytes::from(vec![0; half]), now)
            .event
            .is_none()
    );
    let step = s.on_binary(&Bytes::from(vec![0; half + 1]), now);
    let Some(DialectEvent::End {
        by: CloseBy::Error { error },
        reconnect: false,
    }) = step.event
    else {
        panic!("{step:?}");
    };
    assert_eq!(error.code, "ws.message_too_large");
    let bytes = (SIO_MAX_ATTACHMENT_BYTES + 1).to_string();
    assert_eq!(error.detail["bytes"], bytes);
    assert_eq!(error.detail["max"], SIO_MAX_ATTACHMENT_BYTES.to_string());
}

#[test]
fn large_attachment_previews_only_its_leading_bytes() {
    let now = Instant::now();
    let mut s = joined(now);
    s.on_text(r#"451-/admin,["file",{"_placeholder":true,"num":0}]"#, now);
    let step = s.on_binary(&Bytes::from(vec![7; 1_000_000]), now);
    let preview: Value = serde_json::from_str(&step.rows[0].preview).unwrap();
    let binary = &preview[0]["_binary"];
    assert_eq!(binary["size"], 1_000_000);
    assert_eq!(binary["base64"].as_str().unwrap().len(), PREVIEW_BYTES);
}

#[test]
fn ping_interval_plus_timeout_overflow_does_not_panic() {
    let now = Instant::now();
    let mut s = SioState::new("/".into(), None, Duration::from_secs(5));
    s.start(now);
    let open = format!(
        r#"0{{"sid":"e-1","pingInterval":{},"pingTimeout":1}}"#,
        u64::MAX
    );
    assert_eq!(texts(&s.on_text(&open, now)), ["40"]);
    s.on_text(r#"40{"sid":"s-1"}"#, now);
    assert_eq!(texts(&s.on_text("2", now)), ["3"]);
    // Saturated: no ping timeout within any real wait.
    assert!(
        s.deadline()
            .is_none_or(|at| at > now + Duration::from_secs(3600))
    );
    assert!(s.on_tick(now + Duration::from_secs(3600)).event.is_none());
}

#[test]
fn lost_connection_times_out_the_awaited_acks() {
    let now = Instant::now();
    let mut s = joined(now);
    s.on_emit(&emit("slow", "[]", true), now).unwrap();
    let rows: Vec<_> = (s.on_lost().iter())
        .map(|r| (r.kind, r.ack_id, r.event.clone()))
        .collect();
    assert_eq!(
        rows,
        [(MessageKind::Ack, Some(1), Some("sio.ack_timeout".into()))]
    );
    assert!(s.on_lost().is_empty());
}

#[test]
fn connect_error_message_is_cut() {
    let now = Instant::now();
    let mut s = SioState::new("/".into(), None, Duration::from_secs(5));
    s.start(now);
    s.on_text(OPEN, now);
    let long = "x".repeat(5000);
    let step = s.on_text(&format!(r#"44{{"message":"{long}"}}"#), now);
    let Some(DialectEvent::End {
        by: CloseBy::Error { error },
        ..
    }) = step.event
    else {
        panic!("{step:?}");
    };
    assert_eq!(error.detail["message"].chars().count(), 1024);
}

#[test]
fn bad_packet_ends_with_its_preview_and_server_disconnect_ends_by_server() {
    let now = Instant::now();
    let mut s = joined(now);
    let step = s.on_text("4zz", now);
    let Some(DialectEvent::End {
        by: CloseBy::Error { error },
        reconnect: false,
    }) = step.event
    else {
        panic!("{step:?}");
    };
    assert_eq!(error.detail["preview"], "4zz");
    let mut s = joined(now);
    let step = s.on_text("41/admin,", now);
    assert_eq!(
        step.event,
        Some(DialectEvent::End {
            by: CloseBy::Server,
            reconnect: false
        })
    );
    let mut s = joined(now);
    assert_eq!(texts(&s.on_close()), ["41/admin,"]);
}
