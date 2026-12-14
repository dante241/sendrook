use bytes::BytesMut;
use sendrook_model::{MqttSpec, MqttVersion, MqttWill};

use super::{Answer, Connect, MqttState, connack, topic_filter, userinfo};
use crate::EngineError;
use crate::session::dialect::{DialectEvent, WsOut};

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

#[test]
fn userinfo_escapes_are_decoded() {
    assert_eq!(userinfo("p%40ss%3Aw"), "p@ss:w");
    assert_eq!(userinfo("50%"), "50%");
}
