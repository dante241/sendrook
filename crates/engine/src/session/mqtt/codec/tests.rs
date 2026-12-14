//! Byte-vector tests of the MQTT framer, writer and packet ids.

use bytes::{Bytes, BytesMut};

use super::*;

fn buf(bytes: &[u8]) -> BytesMut {
    BytesMut::from(bytes)
}

fn written(p: &Packet, v5: bool) -> Vec<u8> {
    let mut out = BytesMut::new();
    write(p, v5, &mut out).unwrap();
    out.to_vec()
}

/// Writes `p`, reads the bytes back and expects the same packet and an empty buffer.
fn round_trip(p: &Packet, v5: bool) {
    let mut out = BytesMut::new();
    write(p, v5, &mut out).unwrap();
    assert_eq!(read(&mut out, v5).unwrap().as_ref(), Some(p), "v5 = {v5}");
    assert!(out.is_empty(), "v5 = {v5}");
}

fn publish(topic: &str, payload: &[u8], qos: QoS, pkid: u16, alias: Option<u16>) -> Packet {
    Packet::Publish {
        topic: topic.into(),
        payload: Bytes::copy_from_slice(payload),
        qos,
        retain: false,
        dup: false,
        pkid,
        alias,
    }
}

#[test]
fn ac06_a_v5_disconnect_without_body_is_a_normal_disconnect() {
    let mut b = buf(&[0xe0, 0x00]);
    assert_eq!(
        read(&mut b, true).unwrap(),
        Some(Packet::Disconnect { reason: 0 })
    );
    assert!(b.is_empty());
}

#[test]
fn ac06_b_v311_connack_read_in_v5_mode_signals_the_fallback() {
    let mut b = buf(&[0x20, 0x02, 0x00, 0x01]);
    assert!(matches!(
        read(&mut b, true),
        Ok(Some(Packet::ConnAck {
            v311: true,
            code: 1,
            ..
        }))
    ));
}

#[test]
fn ac06_c_partial_frame_consumes_nothing_until_complete() {
    for v5 in [false, true] {
        let mut b = BytesMut::new();
        assert_eq!(read(&mut b, v5).unwrap(), None);

        let p = publish("a/b", b"hello", QoS::AtMostOnce, 0, None);
        let bytes = written(&p, v5);
        let mut b = buf(&bytes[..3]);
        assert_eq!(read(&mut b, v5).unwrap(), None);
        assert_eq!(&b[..], &bytes[..3]);

        b.extend_from_slice(&bytes[3..]);
        assert_eq!(read(&mut b, v5).unwrap(), Some(p));
        assert!(b.is_empty());
        assert_eq!(read(&mut b, v5).unwrap(), None);
    }
}

#[test]
fn ac06_d_two_packets_in_one_buffer_decode_in_order() {
    for v5 in [false, true] {
        let mut b = buf(&[0x40, 0x02, 0x00, 0x07, 0xd0, 0x00]);
        assert_eq!(
            read(&mut b, v5).unwrap(),
            Some(Packet::PubAck { pkid: 7, reason: 0 })
        );
        assert_eq!(read(&mut b, v5).unwrap(), Some(Packet::PingResp));
        assert!(b.is_empty());
    }
}

#[test]
fn ac06_e_complete_but_malformed_frame_is_packet_invalid() {
    for v5 in [false, true] {
        // A SUBACK with remaining length 1: the whole frame is there but it cannot hold a packet id.
        let err = read(&mut buf(&[0x90, 0x01, 0x00]), v5).unwrap_err();
        assert_eq!(err.code(), "mqtt.packet_invalid", "v5 = {v5}");
        assert!(!err.args()["preview"].is_empty());
    }
}

#[test]
fn ac06_f_remaining_length_above_the_limit_is_payload_too_large() {
    assert_eq!(MQTT_MAX_PACKET, 16 * 1024 * 1024);
    for v5 in [false, true] {
        // PUBLISH header with remaining length 16 777 217 = MQTT_MAX_PACKET + 1, no body yet.
        let err = read(&mut buf(&[0x30, 0x81, 0x80, 0x80, 0x08]), v5).unwrap_err();
        assert_eq!(err.code(), "mqtt.payload_too_large", "v5 = {v5}");
        let args = err.args();
        assert_eq!(args["max"], "16777216");
        assert!(args["bytes"].parse::<u64>().unwrap() > 16_777_216);
    }
}

#[test]
fn ac06_g_v5_disconnect_with_a_reason_carries_properties() {
    assert_eq!(
        written(&Packet::Disconnect { reason: 0x04 }, true),
        [0xe0, 0x02, 0x04, 0x00]
    );
    assert_eq!(
        written(&Packet::Disconnect { reason: 0 }, true),
        [0xe0, 0x00]
    );
}

#[test]
fn ac06_h_client_packets_round_trip_in_v4_and_v5() {
    for v5 in [false, true] {
        let packets = [
            Packet::Connect {
                v5,
                client_id: "sendrook-1".into(),
                clean: true,
                keep_alive: 60,
                login: Some(("ann".into(), "s3cret".into())),
                will: Some((
                    "status/ann".into(),
                    b"gone".to_vec(),
                    QoS::AtLeastOnce,
                    true,
                )),
                session_expiry: None,
            },
            // 3.1.1 has no session expiry.
            Packet::Connect {
                v5,
                client_id: String::new(),
                clean: false,
                keep_alive: 0,
                login: None,
                will: None,
                session_expiry: v5.then_some(3600),
            },
            publish("sensors/hum", b"55", QoS::AtMostOnce, 0, None),
            publish("sensors/hum", &[0xff, 0xfe], QoS::AtLeastOnce, 3, None),
            Packet::Publish {
                topic: "sensors/temp".into(),
                payload: Bytes::from_static(b"21"),
                qos: QoS::ExactlyOnce,
                retain: true,
                dup: true,
                pkid: 65_535,
                alias: None,
            },
            Packet::Subscribe {
                pkid: 4,
                filters: vec![
                    ("sensors/#".into(), QoS::AtLeastOnce),
                    ("$share/g/+/x".into(), QoS::ExactlyOnce),
                ],
            },
            Packet::Unsubscribe {
                pkid: 5,
                filters: vec!["sensors/#".into(), "a/+".into()],
            },
            Packet::PubAck { pkid: 6, reason: 0 },
            Packet::PubRec { pkid: 7, reason: 0 },
            Packet::PubRel { pkid: 8, reason: 0 },
            Packet::PubComp { pkid: 9, reason: 0 },
            Packet::PingReq,
        ];
        for p in &packets {
            round_trip(p, v5);
        }
    }
}

#[test]
fn v5_connect_announces_topic_alias_maximum_zero() {
    let bytes = written(
        &Packet::Connect {
            v5: true,
            client_id: "c".into(),
            clean: true,
            keep_alive: 60,
            login: None,
            will: None,
            session_expiry: None,
        },
        true,
    );
    // 10 <len> | 00 04 "MQTT" | level 5 | flags | keep alive (2) | property length | properties
    assert_eq!(&bytes[2..9], &[0x00, 0x04, b'M', b'Q', b'T', b'T', 0x05]);
    let props_len = usize::from(bytes[12]);
    let props = &bytes[13..13 + props_len];
    // Property 0x22 Topic Alias Maximum, a two-byte integer 0.
    assert!(
        props.windows(3).any(|w| w == [0x22, 0x00, 0x00]),
        "{props:02x?}"
    );
}

#[test]
fn ac12_f_client_publish_never_carries_a_topic_alias() {
    let bytes = written(&publish("a/b", b"x", QoS::AtMostOnce, 0, Some(1)), true);
    // Fixed header, topic "a/b", an empty property block, payload "x".
    assert_eq!(
        bytes,
        [0x30, 0x07, 0x00, 0x03, b'a', b'/', b'b', 0x00, b'x']
    );
    assert_eq!(
        read(&mut buf(&bytes), true).unwrap(),
        Some(publish("a/b", b"x", QoS::AtMostOnce, 0, None))
    );
}

#[test]
fn ac06_i_packet_ids_start_at_one_skip_in_flight_and_wrap() {
    // The allocator is `#[derive(Default)]` and starts empty.
    let mut ids = PacketIds::default();
    assert_eq!([ids.next(), ids.next(), ids.next()], [1, 2, 3]);
    ids.release(2);
    ids.release(3);
    // 1 is still in flight: after 65 535 the counter wraps past 0 and 1 to 2.
    for want in 4..=65_535 {
        let id = ids.next();
        assert_eq!(id, want);
        ids.release(id);
    }
    assert_eq!(ids.next(), 2);
    ids.release(1);
    ids.release(2);
    for _ in 0..200_000 {
        let id = ids.next();
        assert_ne!(id, 0);
        ids.release(id);
    }
}
