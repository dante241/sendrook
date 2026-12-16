//! Byte-vector tests of the state machine.

use std::time::Instant;

use sendrook_model::{CloseBy, MessageDir, MessageKind};

use super::{GQL_ACK_WAIT, GqlState};
use sendrook_model::protocol_api::{DialectEvent, Step, WsOut};

const OPERATION: &str = r#"{"query":"subscription S { a }"}"#;

fn state(legacy: bool, init: Option<&str>) -> GqlState {
    GqlState::new(legacy, init.map(str::to_owned), OPERATION.to_owned())
}

fn texts(step: &Step) -> Vec<&str> {
    (step.out.iter())
        .filter_map(|o| match o {
            WsOut::Text(t) => Some(t.as_str()),
            WsOut::Close(..) | WsOut::Binary(_) => None,
        })
        .collect()
}

/// `(dir, kind, event, op_id, preview)` of a row.
type RowView<'a> = (
    MessageDir,
    MessageKind,
    Option<&'a str>,
    Option<&'a str>,
    &'a str,
);

fn rows(step: &Step) -> Vec<RowView<'_>> {
    (step.rows.iter())
        .map(|r| {
            (
                r.dir,
                r.kind,
                r.event.as_deref(),
                r.op_id.as_deref(),
                r.preview.as_str(),
            )
        })
        .collect()
}

fn error_end(step: &Step) -> (String, Vec<(String, String)>) {
    match &step.event {
        Some(DialectEvent::End {
            by: CloseBy::Error { error },
            reconnect: false,
        }) => (
            error.code.clone(),
            error.detail.clone().into_iter().collect(),
        ),
        other => panic!("{other:?}"),
    }
}

/// A state past `connection_ack`.
fn acked(legacy: bool) -> GqlState {
    let mut s = state(legacy, None);
    let now = Instant::now();
    s.start(now);
    s.on_text(r#"{"type":"connection_ack"}"#, now);
    s
}

#[test]
fn start_sends_connection_init_with_or_without_payload_and_awaits_the_ack() {
    let now = Instant::now();
    let cases = [
        (
            Some(r#"{"token":"k"}"#),
            r#"{"type":"connection_init","payload":{"token":"k"}}"#,
        ),
        (None, r#"{"type":"connection_init"}"#),
    ];
    for (init, frame) in cases {
        let mut s = state(false, init);
        let step = s.start(now);
        assert_eq!(texts(&step), [frame]);
        assert_eq!(
            rows(&step),
            [(
                MessageDir::Sent,
                MessageKind::Text,
                Some("connection_init"),
                None,
                frame
            )]
        );
        assert_eq!(step.event, None);
        assert_eq!(s.deadline(), Some(now + GQL_ACK_WAIT));
    }
}

#[test]
fn ack_sends_the_operation_and_opens() {
    for (legacy, verb) in [(false, "subscribe"), (true, "start")] {
        let mut s = state(legacy, None);
        let now = Instant::now();
        s.start(now);
        let ack = r#"{"type":"connection_ack"}"#;
        let step = s.on_text(ack, now);
        let frame = format!(r#"{{"id":"1","type":"{verb}","payload":{OPERATION}}}"#);
        assert_eq!(texts(&step), [frame.as_str()]);
        assert_eq!(
            rows(&step),
            [
                (
                    MessageDir::Received,
                    MessageKind::Text,
                    Some("connection_ack"),
                    None,
                    ack
                ),
                (
                    MessageDir::Sent,
                    MessageKind::Text,
                    Some(verb),
                    Some("1"),
                    frame.as_str()
                ),
            ]
        );
        assert_eq!(step.event, Some(DialectEvent::Open { sid: None }));
        assert_eq!(s.deadline(), None);
    }
}

#[test]
fn received_frames_map_to_rows() {
    let next = r#"{"id":"1","type":"next","payload":{"data":{"b":1,"a":2}}}"#;
    let data = r#"{"id":"1","type":"data","payload":{"data":{"b":1}}}"#;
    let cases = [
        (
            false,
            next,
            MessageKind::Data,
            "next",
            Some("1"),
            r#"{"data":{"b":1,"a":2}}"#,
        ),
        (
            true,
            data,
            MessageKind::Data,
            "data",
            Some("1"),
            r#"{"data":{"b":1}}"#,
        ),
        (
            true,
            r#"{"type":"ka"}"#,
            MessageKind::Ping,
            "ka",
            None,
            r#"{"type":"ka"}"#,
        ),
        (
            false,
            r#"{"type":"pong"}"#,
            MessageKind::Pong,
            "pong",
            None,
            r#"{"type":"pong"}"#,
        ),
    ];
    for (legacy, frame, kind, event, op_id, preview) in cases {
        let mut s = acked(legacy);
        let step = s.on_text(frame, Instant::now());
        assert_eq!(
            rows(&step),
            [(MessageDir::Received, kind, Some(event), op_id, preview)],
            "{frame}"
        );
        assert_eq!(step.rows[0].raw, frame);
        assert!(step.out.is_empty(), "{frame}");
        assert_eq!(step.event, None, "{frame}");
    }
}

#[test]
fn ping_gets_a_pong_on_graphql_transport_ws() {
    let mut s = acked(false);
    let step = s.on_text(r#"{"type":"ping"}"#, Instant::now());
    assert_eq!(texts(&step), [r#"{"type":"pong"}"#]);
    assert_eq!(
        rows(&step),
        [
            (
                MessageDir::Received,
                MessageKind::Ping,
                Some("ping"),
                None,
                r#"{"type":"ping"}"#
            ),
            (
                MessageDir::Sent,
                MessageKind::Pong,
                Some("pong"),
                None,
                r#"{"type":"pong"}"#
            ),
        ]
    );
}

#[test]
fn server_complete_ends_by_server_without_reconnect() {
    let mut s = acked(false);
    let step = s.on_text(r#"{"id":"1","type":"complete"}"#, Instant::now());
    assert_eq!(step.out, [WsOut::Close(1000, String::new())]);
    assert_eq!(
        step.event,
        Some(DialectEvent::End {
            by: CloseBy::Server,
            reconnect: false
        })
    );
    assert_eq!(rows(&step)[0].2, Some("complete"));
    // Nothing left to stop.
    assert!(s.on_close().out.is_empty());
}

#[test]
fn errors_end_with_subscription_error_and_their_message() {
    let cases = [
        (
            false,
            r#"{"id":"1","type":"error","payload":[{"message":"boom"}]}"#,
            "boom",
        ),
        (
            false,
            r#"{"id":"1","type":"error","payload":[{"message":"a"},{"message":"b"}]}"#,
            "a; b",
        ),
        (
            true,
            r#"{"id":"1","type":"error","payload":{"message":"boom"}}"#,
            "boom",
        ),
        (
            true,
            r#"{"type":"connection_error","payload":{"message":"Forbidden"}}"#,
            "Forbidden",
        ),
        (
            true,
            r#"{"type":"connection_error","payload":"nope"}"#,
            "nope",
        ),
    ];
    for (legacy, frame, message) in cases {
        let mut s = acked(legacy);
        let step = s.on_text(frame, Instant::now());
        assert_eq!(rows(&step)[0].1, MessageKind::Text, "{frame}");
        assert_eq!(step.out, [WsOut::Close(1000, String::new())], "{frame}");
        assert_eq!(
            error_end(&step),
            (
                "graphql.subscription_error".to_owned(),
                vec![("message".to_owned(), message.to_owned())]
            ),
            "{frame}"
        );
    }
}

#[test]
fn missing_ack_times_out_at_the_deadline_only() {
    let mut s = state(false, None);
    let now = Instant::now();
    s.start(now);
    let early = s.on_tick(now + GQL_ACK_WAIT / 2);
    assert!(early.out.is_empty() && early.event.is_none());
    let due = s.deadline().unwrap();
    let step = s.on_tick(due);
    assert_eq!(step.out, [WsOut::Close(1000, String::new())]);
    assert_eq!(
        error_end(&step),
        (
            "graphql.ack_timeout".to_owned(),
            vec![("ms".to_owned(), "10000".to_owned())]
        )
    );
    assert_eq!(s.deadline(), None);
}

#[test]
fn close_stops_the_running_operation() {
    for (legacy, frame) in [
        (false, r#"{"id":"1","type":"complete"}"#),
        (true, r#"{"id":"1","type":"stop"}"#),
    ] {
        let mut s = acked(legacy);
        let step = s.on_close();
        assert_eq!(texts(&step), [frame]);
        assert_eq!(step.rows[0].op_id.as_deref(), Some("1"));
        assert_eq!(step.event, None);
    }
    // Before the ack there is no operation to stop.
    let mut s = state(false, None);
    s.start(Instant::now());
    assert!(s.on_close().out.is_empty());
    assert_eq!(s.deadline(), None);
}

#[test]
fn server_close_4400_to_4999_rejects_the_subscription_with_its_code() {
    let dialect = crate::session::dialect::Dialect::GraphqlWs(acked(false));
    for code in [4400, 4401, 4403, 4429, 4500, 4999] {
        let e = dialect.server_close(Some(code), "No").unwrap();
        assert_eq!(e.code(), "graphql.subscription_rejected");
        let args = e.args();
        assert_eq!(args["code"], code.to_string());
        assert_eq!(args["reason"], "No");
    }
    for code in [None, Some(1000), Some(1001), Some(4000), Some(4399)] {
        assert!(dialect.server_close(code, "").is_none(), "{code:?}");
    }
    let long = "r".repeat(5000);
    let e = dialect.server_close(Some(4500), &long).unwrap();
    assert_eq!(e.args()["reason"].chars().count(), 1024);
}

#[test]
fn error_message_is_cut() {
    let mut s = acked(false);
    let long = "m".repeat(5000);
    let frame = format!(r#"{{"id":"1","type":"error","payload":[{{"message":"{long}"}}]}}"#);
    let (code, args) = error_end(&s.on_text(&frame, Instant::now()));
    assert_eq!(code, "graphql.subscription_error");
    let message = &args.iter().find(|(k, _)| k == "message").unwrap().1;
    assert_eq!(message.chars().count(), 1024);
}

#[test]
fn ws_scheme_maps_http_and_keeps_non_ascii_urls_whole() {
    use crate::session::dialect::ws_scheme;
    assert_eq!(ws_scheme("HTTPS://a/graphql"), "wss://a/graphql");
    assert_eq!(ws_scheme("http://a"), "ws://a");
    for url in ["日本.example/graphql", "ht日本", "h"] {
        assert_eq!(ws_scheme(url), url);
    }
}
