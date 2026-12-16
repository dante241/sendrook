use std::time::{Duration, Instant};

use bytes::BytesMut;
use sendrook_model::{
    MessageFormat, MqttPublish, MqttSpec, MqttSubscription, MqttVersion, MqttWill, OutgoingMessage,
};

use super::codec::{self, Packet};
use super::{Answer, Connect, MqttState, connack, topic_filter, userinfo};
use crate::EngineError;
use crate::session::MqttMemory;
use sendrook_model::protocol_api::{DialectEvent, WsOut};

/// A v5 session right after its CONNACK.
fn open() -> MqttState {
    let mut buf = BytesMut::from(&[0x20, 0x03, 0x00, 0x00, 0x00][..]);
    match connack(&v5(), &mut buf).unwrap() {
        Some(Answer::Accepted(a)) => a.state,
        _ => panic!("not accepted"),
    }
}

#[test]
fn keep_alive_pings_after_quiet_then_times_out_at_one_and_a_half() {
    // The default keep-alive is 60 s.
    let mut state = open();
    let start = std::time::Instant::now();
    let _ = state.start(start);
    let due = state.deadline().unwrap();
    assert_eq!(due - start, std::time::Duration::from_secs(60));
    assert!(
        state
            .on_tick(due - std::time::Duration::from_millis(1))
            .out
            .is_empty()
    );
    let ping = state.on_tick(due);
    assert_eq!(ping.out, [WsOut::Binary(vec![0xc0, 0x00])]);
    assert_eq!(ping.rows[0].event.as_deref(), Some("PINGREQ"));
    let wait = state.deadline().unwrap();
    assert_eq!(wait - due, std::time::Duration::from_secs(30));
    let Some(DialectEvent::End { by, reconnect }) = state.on_tick(wait).event else {
        panic!("no timeout");
    };
    assert!(reconnect);
    assert!(format!("{by:?}").contains("90000"), "{by:?}");
}

#[test]
fn a_pingresp_ends_the_wait_and_a_server_disconnect_ends_the_session() {
    let mut state = open();
    let now = std::time::Instant::now();
    let _ = state.start(now);
    let due = state.deadline().unwrap();
    let _ = state.on_tick(due);
    let pong = state.on_bytes(&[0xd0, 0x00], due);
    assert_eq!(pong.rows[0].event.as_deref(), Some("PINGRESP"));
    assert_eq!(
        state.deadline(),
        Some(due + std::time::Duration::from_secs(60))
    );
    let bye = state.on_bytes(&[0xe0, 0x00], due);
    assert_eq!(
        bye.event,
        Some(DialectEvent::End {
            by: sendrook_model::CloseBy::Server,
            reconnect: false
        })
    );
}

#[test]
fn filters_take_wildcards_only_as_whole_levels() {
    for ok in ["#", "+", "a/+/b", "a/#", "+/+", "$share/g1/sensors/#", "/a"] {
        assert!(topic_filter(ok), "{ok:?}");
    }
    for bad in [
        "",
        "a/#/b",
        "a#",
        "sens+ors",
        "$share/g1",
        "$share//a",
        "$share/g+/a",
        "a\0",
    ] {
        assert!(!topic_filter(bad), "{bad:?}");
    }
}

#[test]
fn a_resent_qos2_publish_is_logged_once_and_released_by_pubrel() {
    let mut state = open();
    let now = std::time::Instant::now();
    // PUBLISH QoS 2 id 7 on `t`, empty properties, payload "x".
    let publish = [0x34, 0x07, 0x00, 0x01, b't', 0x00, 0x07, 0x00, b'x'];
    let first = state.on_bytes(&publish, now);
    assert_eq!(first.rows.len(), 2, "{:?}", first.rows);
    assert_eq!(first.rows[1].event.as_deref(), Some("PUBREC"));
    let again = state.on_bytes(&publish, now);
    assert_eq!(again.rows.len(), 1, "{:?}", again.rows);
    assert_eq!(again.out.len(), 1);
    // PUBREL id 7 → PUBCOMP id 7.
    let rel = state.on_bytes(&[0x62, 0x02, 0x00, 0x07], now);
    assert_eq!(rel.out, [WsOut::Binary(vec![0x70, 0x02, 0x00, 0x07])]);
}

#[test]
fn an_empty_topic_without_alias_ends_the_session() {
    let mut state = open();
    // PUBLISH QoS 0, empty topic, empty properties, payload "x".
    let step = state.on_bytes(
        &[0x30, 0x04, 0x00, 0x00, 0x00, b'x'],
        std::time::Instant::now(),
    );
    let Some(DialectEvent::End { by, reconnect }) = step.event else {
        panic!("{:?}", step.event);
    };
    assert!(!reconnect);
    assert!(format!("{by:?}").contains("mqtt.packet_invalid"), "{by:?}");
}

#[test]
fn keep_alive_zero_has_no_deadline() {
    let spec = MqttSpec {
        keep_alive_s: Some(0),
        ..MqttSpec::default()
    };
    let connect = Connect::new(spec, false, None).unwrap();
    let mut buf = BytesMut::from(&[0x20, 0x03, 0x00, 0x00, 0x00][..]);
    let Some(Answer::Accepted(a)) = connack(&connect, &mut buf).unwrap() else {
        panic!("not accepted");
    };
    assert_eq!(a.state.deadline(), None);
}

fn v5() -> Connect {
    Connect::new(MqttSpec::default(), false, Some(("u".into(), "pw".into()))).unwrap()
}

fn answer(connect: &Connect, bytes: &[u8]) -> Result<Option<Answer>, EngineError> {
    connack(connect, &mut BytesMut::from(bytes))
}

#[test]
fn a_v311_answer_or_reason_0x84_to_v5_asks_for_the_fallback() {
    for bytes in [
        &[0x20, 0x02, 0x00, 0x01][..],
        &[0x20, 0x03, 0x00, 0x84, 0x00],
    ] {
        assert!(matches!(
            answer(&v5(), bytes),
            Ok(Some(Answer::Unsupported))
        ));
    }
}

#[test]
fn refusals_carry_the_code_and_its_reason_name() {
    let e = answer(&v5(), &[0x20, 0x03, 0x00, 0x86, 0x00])
        .err()
        .unwrap();
    assert_eq!(e.code(), "mqtt.connect_refused");
    assert_eq!(e.args()["code"], "134");
    assert_eq!(e.args()["reason"], "bad_user_name_or_password");
    let mut v4 = v5();
    v4.fall_back().unwrap();
    let e = answer(&v4, &[0x20, 0x02, 0x00, 0x04]).err().unwrap();
    assert_eq!(e.args()["code"], "4");
    assert_eq!(e.args()["reason"], "bad_user_name_or_password");
}

#[test]
fn a_partial_connack_waits_and_bytes_after_it_stay_for_the_session() {
    assert!(matches!(answer(&v5(), &[0x20, 0x03, 0x00]), Ok(None)));
    let mut buf = BytesMut::from(&[0x20, 0x03, 0x00, 0x00, 0x00, 0xd0, 0x00][..]);
    let Some(Answer::Accepted(a)) = connack(&v5(), &mut buf).unwrap() else {
        panic!("not accepted");
    };
    assert_eq!(a.reason, "success");
    assert_eq!(&a.state.buf[..], [0xd0, 0x00]);
}

#[test]
fn the_connect_row_masks_the_password_and_leaves_out_the_will_payload() {
    let spec = MqttSpec {
        will: Some(MqttWill {
            topic: "t".into(),
            payload: "secret-will".into(),
            qos: 1,
            retain: true,
        }),
        ..MqttSpec::default()
    };
    let c = Connect::new(spec, false, Some(("u".into(), "pw".into()))).unwrap();
    let row = c.row(10);
    let summary: serde_json::Value = serde_json::from_str(&row.preview).unwrap();
    assert_eq!(summary["password"], "***");
    assert_eq!(summary["will"]["topic"], "t");
    assert!(
        !row.raw.contains("pw\"") && !row.raw.contains("secret-will"),
        "{}",
        row.raw
    );
}

#[test]
fn falling_back_with_an_empty_client_id_and_no_clean_start_is_refused() {
    let spec = MqttSpec {
        clean_start: Some(false),
        ..MqttSpec::default()
    };
    let mut c = Connect::new(spec.clone(), false, None).unwrap();
    assert!(matches!(
        c.fall_back(),
        Err(EngineError::MqttClientIdRequired)
    ));
    let v311 = MqttSpec {
        version: MqttVersion::V311,
        ..spec
    };
    assert!(matches!(
        Connect::new(v311, false, None),
        Err(EngineError::MqttClientIdRequired)
    ));
}

/// The state after `connect` got the CONNACK `bytes`.
fn accepted(connect: &Connect, bytes: &[u8]) -> MqttState {
    match connack(connect, &mut BytesMut::from(bytes)).unwrap() {
        Some(Answer::Accepted(a)) => a.state,
        _ => panic!("not accepted"),
    }
}

/// v5 CONNACK, success, session present, no properties.
const KEPT: [u8; 5] = [0x20, 0x03, 0x01, 0x00, 0x00];

fn events(step: &super::Step) -> Vec<&str> {
    (step.rows.iter())
        .filter_map(|r| r.event.as_deref())
        .collect()
}

#[test]
fn a_released_qos2_publish_goes_again_as_pubrel_and_never_as_publish() {
    let now = Instant::now();
    let mut state = open();
    let _ = state.start(now);
    let publish = |topic: &str| MqttPublish {
        topic: topic.into(),
        payload: OutgoingMessage {
            format: MessageFormat::Text,
            text: "x".into(),
        },
        qos: 2,
        retain: false,
    };
    let _ = state.on_publish(&publish("a/released"), now).unwrap();
    let _ = state.on_publish(&publish("a/pending"), now).unwrap();
    // PUBREC id 1 → PUBREL id 1.
    let rec = state.on_bytes(&[0x50, 0x02, 0x00, 0x01], now);
    assert_eq!(rec.out, [WsOut::Binary(vec![0x62, 0x02, 0x00, 0x01])]);
    let mut memory = MqttMemory::default();
    state.keep(&mut memory);

    let mut again = accepted(&v5(), &KEPT);
    again.resume(&mut memory);
    let step = again.start(now);
    assert_eq!(events(&step), ["PUBREL", "PUBLISH"], "{:?}", step.rows);
    assert_eq!(step.out[0], WsOut::Binary(vec![0x62, 0x02, 0x00, 0x01]));
    assert_eq!(step.rows[1].packet_id, Some(2));
    // PUBLISH QoS 2 with dup set.
    let WsOut::Binary(resent) = &step.out[1] else {
        panic!("{:?}", step.out);
    };
    assert_eq!(resent[0], 0x30 | 0x08 | 0x04);
}

#[test]
fn v5_connect_carries_the_session_expiry_and_keeps_a_session_without_clean_start() {
    let expiry = |clean_start: Option<bool>, session_expiry_s: Option<u32>| {
        let spec = MqttSpec {
            client_id: "c".into(),
            clean_start,
            session_expiry_s,
            ..MqttSpec::default()
        };
        let bytes = Connect::new(spec, false, None).unwrap().bytes().unwrap();
        match codec::read(&mut BytesMut::from(&bytes[..]), true).unwrap() {
            Some(Packet::Connect { session_expiry, .. }) => session_expiry,
            other => panic!("{other:?}"),
        }
    };
    assert_eq!(expiry(None, None), None);
    assert_eq!(expiry(Some(true), Some(30)), Some(30));
    assert_eq!(expiry(Some(false), Some(0)), Some(0));
    assert_eq!(expiry(Some(false), None), Some(u32::MAX));
}

#[test]
fn the_server_keep_alive_replaces_the_client_keep_alive() {
    // CONNACK with property 0x13 Server Keep Alive = 5.
    let bytes = [0x20, 0x06, 0x00, 0x00, 0x03, 0x13, 0x00, 0x05];
    let Some(Answer::Accepted(a)) = connack(&v5(), &mut BytesMut::from(&bytes[..])).unwrap() else {
        panic!("not accepted");
    };
    assert!(
        a.properties
            .contains(&("server_keep_alive".to_owned(), "5".to_owned())),
        "{:?}",
        a.properties
    );
    let summary: serde_json::Value = serde_json::from_str(&a.row.preview).unwrap();
    assert_eq!(summary["server_keep_alive"], 5);
    let mut state = a.state;
    let start = Instant::now();
    let _ = state.start(start);
    assert_eq!(state.deadline().unwrap() - start, Duration::from_secs(5));
}

#[test]
fn a_saved_subscription_that_is_not_a_filter_is_refused_before_the_network() {
    for filter in ["sens+ors", "sensors/#/x", ""] {
        let spec = MqttSpec {
            subscriptions: vec![MqttSubscription {
                filter: filter.into(),
                qos: 1,
            }],
            ..MqttSpec::default()
        };
        match Connect::new(spec, false, None) {
            Err(EngineError::MqttFilterInvalid { filter: f }) => assert_eq!(f, filter),
            Err(e) => panic!("{filter:?}: {}", e.code()),
            Ok(_) => panic!("{filter:?} accepted"),
        }
    }
}

#[test]
fn the_first_connection_subscribes_the_spec_filters_even_to_a_kept_session() {
    let spec = MqttSpec {
        client_id: "c".into(),
        clean_start: Some(false),
        subscriptions: vec![MqttSubscription {
            filter: "sensors/#".into(),
            qos: 1,
        }],
        ..MqttSpec::default()
    };
    let connect = Connect::new(spec, false, None).unwrap();
    let mut memory = MqttMemory::default();
    let mut first = accepted(&connect, &KEPT);
    first.resume(&mut memory);
    let step = first.start(Instant::now());
    assert_eq!(events(&step), ["SUBSCRIBE"], "{:?}", step.rows);
    assert_eq!(step.rows[0].preview, r#"[{"filter":"sensors/#","qos":1}]"#);

    // A reconnect to the session the broker kept subscribes nothing again.
    first.keep(&mut memory);
    let mut again = accepted(&connect, &KEPT);
    again.resume(&mut memory);
    let step = again.start(Instant::now());
    assert!(step.out.is_empty(), "{:?}", step.rows);
}

#[test]
fn a_connect_echoed_instead_of_the_connack_never_shows_the_password() {
    let c = Connect::new(
        MqttSpec::default(),
        false,
        Some(("u".into(), "s3cret-pw".into())),
    )
    .unwrap();
    let e = answer(&c, &c.bytes().unwrap()).err().unwrap();
    assert_eq!(e.code(), "mqtt.packet_invalid");
    let preview = &e.args()["preview"];
    assert_eq!(preview, "CONNECT instead of CONNACK");
}

#[test]
fn userinfo_escapes_are_decoded() {
    assert_eq!(userinfo("p%40ss%3Aw"), "p@ss:w");
    assert_eq!(userinfo("50%"), "50%");
}
