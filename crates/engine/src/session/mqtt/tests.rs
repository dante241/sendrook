use bytes::BytesMut;
use sendrook_model::{MqttSpec, MqttVersion, MqttWill};

use super::{Answer, Connect, connack, userinfo};
use crate::EngineError;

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
