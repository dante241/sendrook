//! MQTT 3.1.1 and 5 packets on the engine side, framed from and to bytes.

use std::collections::HashSet;
use std::fmt::Write as _;

use bytes::{Bytes, BytesMut};
use rumqttc::mqttbytes::{self as b4, v4};
use rumqttc::v5::mqttbytes::{self as b5, v5};

use crate::EngineError;

/// The largest remaining length read or written, in bytes.
pub(crate) const MQTT_MAX_PACKET: usize = 16 * 1024 * 1024;

/// Bytes of an invalid frame shown in `mqtt.packet_invalid`.
const PREVIEW_BYTES: usize = 32;

#[derive(Debug, Clone, Copy, PartialEq)]
#[expect(clippy::enum_variant_names, reason = "the names of the MQTT spec")]
pub(crate) enum QoS {
    AtMostOnce,
    AtLeastOnce,
    ExactlyOnce,
}

/// One MQTT packet, the same shape for 3.1.1 and 5. Reason codes are the wire byte
/// (0 on 3.1.1, which has none).
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Packet {
    Connect {
        v5: bool,
        client_id: String,
        clean: bool,
        keep_alive: u16,
        login: Option<(String, String)>,
        will: Option<(String, Vec<u8>, QoS, bool)>,
        /// v5 Session Expiry Interval in seconds (3.1.1 has none).
        session_expiry: Option<u32>,
    },
    ConnAck {
        session_present: bool,
        /// The 3.1.1 return code or the 5 reason code.
        code: u8,
        /// Read with the 3.1.1 codec (also a 3.1.1 answer to a 5 CONNECT).
        v311: bool,
        assigned_client_id: Option<String>,
        /// v5 Server Keep Alive: the keep-alive the client must use instead of its own.
        server_keep_alive: Option<u16>,
    },
    Publish {
        topic: String,
        payload: Bytes,
        qos: QoS,
        retain: bool,
        dup: bool,
        pkid: u16,
        alias: Option<u16>,
    },
    PubAck {
        pkid: u16,
        reason: u8,
    },
    PubRec {
        pkid: u16,
        reason: u8,
    },
    PubRel {
        pkid: u16,
        reason: u8,
    },
    PubComp {
        pkid: u16,
        reason: u8,
    },
    Subscribe {
        pkid: u16,
        filters: Vec<(String, QoS)>,
    },
    SubAck {
        pkid: u16,
        codes: Vec<u8>,
    },
    Unsubscribe {
        pkid: u16,
        filters: Vec<String>,
    },
    UnsubAck {
        pkid: u16,
        reasons: Vec<u8>,
    },
    PingReq,
    PingResp,
    Disconnect {
        reason: u8,
    },
}

impl Packet {
    /// The packet type as the MQTT spec names it, e.g. `CONNECT`.
    pub(crate) fn name(&self) -> &'static str {
        match self {
            Packet::Connect { .. } => "CONNECT",
            Packet::ConnAck { .. } => "CONNACK",
            Packet::Publish { .. } => "PUBLISH",
            Packet::PubAck { .. } => "PUBACK",
            Packet::PubRec { .. } => "PUBREC",
            Packet::PubRel { .. } => "PUBREL",
            Packet::PubComp { .. } => "PUBCOMP",
            Packet::Subscribe { .. } => "SUBSCRIBE",
            Packet::SubAck { .. } => "SUBACK",
            Packet::Unsubscribe { .. } => "UNSUBSCRIBE",
            Packet::UnsubAck { .. } => "UNSUBACK",
            Packet::PingReq => "PINGREQ",
            Packet::PingResp => "PINGRESP",
            Packet::Disconnect { .. } => "DISCONNECT",
        }
    }
}

/// Reads one packet from the front of `buf`. A frame that is not complete yet leaves
/// `buf` untouched and gives `Ok(None)`; a complete frame is consumed even when it
/// does not decode.
pub(crate) fn read(buf: &mut BytesMut, v5: bool) -> Result<Option<Packet>, EngineError> {
    let frame_length = if v5 {
        match v5::check(buf.iter(), Some(MQTT_MAX_PACKET as u32)) {
            Ok(header) => header.frame_length(),
            Err(b5::Error::InsufficientBytes(_)) => return Ok(None),
            Err(b5::Error::PayloadSizeLimitExceeded { pkt_size, .. }) => {
                return Err(too_large(pkt_size));
            }
            Err(_) => return Err(invalid(buf)),
        }
    } else {
        match b4::check(buf.iter(), MQTT_MAX_PACKET) {
            Ok(header) => header.frame_length(),
            Err(b4::Error::InsufficientBytes(_)) => return Ok(None),
            Err(b4::Error::PayloadSizeLimitExceeded(bytes)) => return Err(too_large(bytes)),
            Err(_) => return Err(invalid(buf)),
        }
    };
    let mut frame = buf.split_to(frame_length);
    let mut head = [0; PREVIEW_BYTES];
    let shown = frame.len().min(PREVIEW_BYTES);
    head[..shown].copy_from_slice(&frame[..shown]);
    let packet = if v5 {
        read5(frame)
    } else {
        v4::Packet::read(&mut frame, MQTT_MAX_PACKET)
            .ok()
            .and_then(from4)
    };
    packet.map(Some).ok_or_else(|| invalid(&head[..shown]))
}

/// Decodes one complete v5 frame, working around three codec gaps: a DISCONNECT
/// without a body (normal) or without properties, and a 3.1.1 CONNACK answering a
/// v5 CONNECT (always 4 bytes, where a v5 CONNACK has at least 5).
fn read5(mut frame: BytesMut) -> Option<Packet> {
    match frame[0] >> 4 {
        14 => {
            // Type byte, then the remaining length: bytes with the high bit set and a last one.
            let header = 2 + frame[1..].iter().take_while(|b| *b & 0x80 != 0).count();
            Some(Packet::Disconnect {
                reason: frame.get(header).copied().unwrap_or(0),
            })
        }
        2 if frame.len() == 4 => v4::Packet::read(&mut frame, MQTT_MAX_PACKET)
            .ok()
            .and_then(from4),
        _ => v5::Packet::read(&mut frame, None).ok().and_then(from5),
    }
}

fn from4(p: v4::Packet) -> Option<Packet> {
    Some(match p {
        v4::Packet::Connect(c) => Packet::Connect {
            v5: false,
            client_id: c.client_id,
            clean: c.clean_session,
            keep_alive: c.keep_alive,
            login: c.login.map(|l| (l.username, l.password)),
            will: c
                .last_will
                .map(|w| (w.topic, w.message.to_vec(), qos4(w.qos), w.retain)),
            session_expiry: None,
        },
        v4::Packet::ConnAck(c) => Packet::ConnAck {
            session_present: c.session_present,
            code: c.code as u8,
            v311: true,
            assigned_client_id: None,
            server_keep_alive: None,
        },
        v4::Packet::Publish(p) => Packet::Publish {
            topic: p.topic,
            payload: p.payload,
            qos: qos4(p.qos),
            retain: p.retain,
            dup: p.dup,
            pkid: p.pkid,
            alias: None,
        },
        v4::Packet::PubAck(a) => Packet::PubAck {
            pkid: a.pkid,
            reason: 0,
        },
        v4::Packet::PubRec(a) => Packet::PubRec {
            pkid: a.pkid,
            reason: 0,
        },
        v4::Packet::PubRel(a) => Packet::PubRel {
            pkid: a.pkid,
            reason: 0,
        },
        v4::Packet::PubComp(a) => Packet::PubComp {
            pkid: a.pkid,
            reason: 0,
        },
        v4::Packet::Subscribe(s) => Packet::Subscribe {
            pkid: s.pkid,
            filters: (s.filters.into_iter())
                .map(|f| (f.path, qos4(f.qos)))
                .collect(),
        },
        v4::Packet::SubAck(s) => Packet::SubAck {
            pkid: s.pkid,
            codes: (s.return_codes.iter())
                .map(|c| match c {
                    v4::SubscribeReasonCode::Success(q) => *q as u8,
                    v4::SubscribeReasonCode::Failure => 0x80,
                })
                .collect(),
        },
        v4::Packet::Unsubscribe(u) => Packet::Unsubscribe {
            pkid: u.pkid,
            filters: u.topics,
        },
        v4::Packet::UnsubAck(u) => Packet::UnsubAck {
            pkid: u.pkid,
            reasons: Vec::new(),
        },
        v4::Packet::PingReq => Packet::PingReq,
        v4::Packet::PingResp => Packet::PingResp,
        v4::Packet::Disconnect => Packet::Disconnect { reason: 0 },
    })
}

fn from5(p: v5::Packet) -> Option<Packet> {
    Some(match p {
        v5::Packet::Connect(c, will, login) => Packet::Connect {
            v5: true,
            client_id: c.client_id,
            clean: c.clean_start,
            keep_alive: c.keep_alive,
            login: login.map(|l| (l.username, l.password)),
            will: match will {
                Some(w) => Some((
                    String::from_utf8(w.topic.to_vec()).ok()?,
                    w.message.to_vec(),
                    qos5(w.qos),
                    w.retain,
                )),
                None => None,
            },
            session_expiry: c.properties.and_then(|p| p.session_expiry_interval),
        },
        v5::Packet::ConnAck(c) => {
            let (assigned_client_id, server_keep_alive) = match c.properties {
                Some(p) => (p.assigned_client_identifier, p.server_keep_alive),
                None => (None, None),
            };
            Packet::ConnAck {
                session_present: c.session_present,
                code: code_of(&CONNACK, c.code)?,
                v311: false,
                assigned_client_id,
                server_keep_alive,
            }
        }
        v5::Packet::Publish(p) => Packet::Publish {
            topic: String::from_utf8(p.topic.to_vec()).ok()?,
            payload: p.payload,
            qos: qos5(p.qos),
            retain: p.retain,
            dup: p.dup,
            pkid: p.pkid,
            alias: p.properties.and_then(|p| p.topic_alias),
        },
        v5::Packet::PubAck(a) => Packet::PubAck {
            pkid: a.pkid,
            reason: code_of(&PUBACK, a.reason)?,
        },
        v5::Packet::PubRec(a) => Packet::PubRec {
            pkid: a.pkid,
            reason: code_of(&PUBREC, a.reason)?,
        },
        v5::Packet::PubRel(a) => Packet::PubRel {
            pkid: a.pkid,
            reason: code_of(&PUBREL, a.reason)?,
        },
        v5::Packet::PubComp(a) => Packet::PubComp {
            pkid: a.pkid,
            reason: code_of(&PUBCOMP, a.reason)?,
        },
        v5::Packet::Subscribe(s) => Packet::Subscribe {
            pkid: s.pkid,
            filters: (s.filters.into_iter())
                .map(|f| (f.path, qos5(f.qos)))
                .collect(),
        },
        v5::Packet::SubAck(s) => Packet::SubAck {
            pkid: s.pkid,
            codes: (s.return_codes.into_iter())
                .map(|c| code_of(&SUBACK, c))
                .collect::<Option<_>>()?,
        },
        v5::Packet::Unsubscribe(u) => Packet::Unsubscribe {
            pkid: u.pkid,
            filters: u.filters,
        },
        v5::Packet::UnsubAck(u) => Packet::UnsubAck {
            pkid: u.pkid,
            reasons: (u.reasons.into_iter())
                .map(|r| code_of(&UNSUBACK, r))
                .collect::<Option<_>>()?,
        },
        v5::Packet::PingReq(_) => Packet::PingReq,
        v5::Packet::PingResp(_) => Packet::PingResp,
        v5::Packet::Disconnect(d) => Packet::Disconnect {
            reason: d.reason_code as u8,
        },
        v5::Packet::Auth(_) => return None,
    })
}

/// Appends `p` to `out`. A v5 DISCONNECT with a reason other than normal always carries
/// a property block, a v5 CONNECT announces `topic_alias_max: 0`, and a PUBLISH never
/// carries a topic alias.
pub(crate) fn write(p: &Packet, v5: bool, out: &mut BytesMut) -> Result<(), EngineError> {
    // A whole frame: the remaining length plus at most 5 header bytes.
    let max = MQTT_MAX_PACKET + 5;
    let written = match (v5, p) {
        // The codec writes a reason without properties as a broken frame, and a reason
        // with empty properties as a normal disconnect, so DISCONNECT is written here.
        (true, Packet::Disconnect { reason }) => {
            v5::DisconnectReasonCode::try_from(*reason).map_err(|e| unwritable(p, &e))?;
            match reason {
                0 => out.extend_from_slice(&[0xe0, 0x00]),
                _ => out.extend_from_slice(&[0xe0, 0x02, *reason, 0x00]),
            }
            return Ok(());
        }
        (true, _) => match to5(p) {
            Some(p5) if p5.size() > max => Err(too_large(p5.size())),
            Some(p5) => p5.write(out, None).map_err(|e| unwritable(p, &e)),
            None => Err(unwritable(p, &"reason code")),
        },
        (false, _) => {
            let p4 = to4(p);
            if p4.size() > max {
                Err(too_large(p4.size()))
            } else {
                p4.write(out, max).map_err(|e| unwritable(p, &e))
            }
        }
    };
    written.map(drop)
}

fn to4(p: &Packet) -> v4::Packet {
    match p {
        Packet::Connect {
            client_id,
            clean,
            keep_alive,
            login,
            will,
            ..
        } => v4::Packet::Connect(v4::Connect {
            protocol: b4::Protocol::V4,
            keep_alive: *keep_alive,
            client_id: client_id.clone(),
            clean_session: *clean,
            last_will: will.as_ref().map(|(topic, message, qos, retain)| {
                v4::LastWill::new(topic, message.clone(), qos_to4(*qos), *retain)
            }),
            login: login.as_ref().map(|(u, p)| v4::Login::new(u, p)),
        }),
        Packet::ConnAck {
            session_present,
            code,
            ..
        } => v4::Packet::ConnAck(v4::ConnAck::new(connack4(*code), *session_present)),
        Packet::Publish {
            topic,
            payload,
            qos,
            retain,
            dup,
            pkid,
            ..
        } => v4::Packet::Publish(v4::Publish {
            dup: *dup,
            qos: qos_to4(*qos),
            retain: *retain,
            topic: topic.clone(),
            pkid: *pkid,
            payload: payload.clone(),
        }),
        Packet::PubAck { pkid, .. } => v4::Packet::PubAck(v4::PubAck::new(*pkid)),
        Packet::PubRec { pkid, .. } => v4::Packet::PubRec(v4::PubRec::new(*pkid)),
        Packet::PubRel { pkid, .. } => v4::Packet::PubRel(v4::PubRel::new(*pkid)),
        Packet::PubComp { pkid, .. } => v4::Packet::PubComp(v4::PubComp::new(*pkid)),
        Packet::Subscribe { pkid, filters } => v4::Packet::Subscribe(v4::Subscribe {
            pkid: *pkid,
            filters: (filters.iter())
                .map(|(path, qos)| v4::SubscribeFilter::new(path.clone(), qos_to4(*qos)))
                .collect(),
        }),
        Packet::SubAck { pkid, codes } => v4::Packet::SubAck(v4::SubAck::new(
            *pkid,
            (codes.iter())
                .map(|c| match b4::qos(*c) {
                    Ok(q) => v4::SubscribeReasonCode::Success(q),
                    Err(_) => v4::SubscribeReasonCode::Failure,
                })
                .collect(),
        )),
        Packet::Unsubscribe { pkid, filters } => v4::Packet::Unsubscribe(v4::Unsubscribe {
            pkid: *pkid,
            topics: filters.clone(),
        }),
        Packet::UnsubAck { pkid, .. } => v4::Packet::UnsubAck(v4::UnsubAck::new(*pkid)),
        Packet::PingReq => v4::Packet::PingReq,
        Packet::PingResp => v4::Packet::PingResp,
        Packet::Disconnect { .. } => v4::Packet::Disconnect,
    }
}

/// `None` when a reason code has no v5 meaning.
fn to5(p: &Packet) -> Option<v5::Packet> {
    Some(match p {
        Packet::Connect {
            client_id,
            clean,
            keep_alive,
            login,
            will,
            session_expiry,
            ..
        } => v5::Packet::Connect(
            v5::Connect {
                keep_alive: *keep_alive,
                client_id: client_id.clone(),
                clean_start: *clean,
                properties: Some(v5::ConnectProperties {
                    topic_alias_max: Some(0),
                    session_expiry_interval: *session_expiry,
                    ..v5::ConnectProperties::new()
                }),
            },
            will.as_ref().map(|(topic, message, qos, retain)| {
                v5::LastWill::new(topic, message.clone(), qos_to5(*qos), *retain, None)
            }),
            login.as_ref().map(|(u, p)| v5::Login::new(u, p)),
        ),
        Packet::ConnAck {
            session_present,
            code,
            assigned_client_id,
            server_keep_alive,
            ..
        } => v5::Packet::ConnAck(v5::ConnAck {
            session_present: *session_present,
            code: value_of(&CONNACK, *code)?,
            properties: (assigned_client_id.is_some() || server_keep_alive.is_some()).then(|| {
                v5::ConnAckProperties {
                    session_expiry_interval: None,
                    receive_max: None,
                    max_qos: None,
                    retain_available: None,
                    max_packet_size: None,
                    assigned_client_identifier: assigned_client_id.clone(),
                    topic_alias_max: None,
                    reason_string: None,
                    user_properties: Vec::new(),
                    wildcard_subscription_available: None,
                    subscription_identifiers_available: None,
                    shared_subscription_available: None,
                    server_keep_alive: *server_keep_alive,
                    response_information: None,
                    server_reference: None,
                    authentication_method: None,
                    authentication_data: None,
                }
            }),
        }),
        Packet::Publish {
            topic,
            payload,
            qos,
            retain,
            dup,
            pkid,
            ..
        } => v5::Packet::Publish(v5::Publish {
            dup: *dup,
            qos: qos_to5(*qos),
            retain: *retain,
            topic: Bytes::copy_from_slice(topic.as_bytes()),
            pkid: *pkid,
            payload: payload.clone(),
            properties: None,
        }),
        Packet::PubAck { pkid, reason } => v5::Packet::PubAck(v5::PubAck {
            pkid: *pkid,
            reason: value_of(&PUBACK, *reason)?,
            properties: None,
        }),
        Packet::PubRec { pkid, reason } => v5::Packet::PubRec(v5::PubRec {
            pkid: *pkid,
            reason: value_of(&PUBREC, *reason)?,
            properties: None,
        }),
        Packet::PubRel { pkid, reason } => v5::Packet::PubRel(v5::PubRel {
            pkid: *pkid,
            reason: value_of(&PUBREL, *reason)?,
            properties: None,
        }),
        Packet::PubComp { pkid, reason } => v5::Packet::PubComp(v5::PubComp {
            pkid: *pkid,
            reason: value_of(&PUBCOMP, *reason)?,
            properties: None,
        }),
        Packet::Subscribe { pkid, filters } => v5::Packet::Subscribe(v5::Subscribe {
            pkid: *pkid,
            filters: (filters.iter())
                .map(|(path, qos)| v5::Filter::new(path.clone(), qos_to5(*qos)))
                .collect(),
            properties: None,
        }),
        Packet::SubAck { pkid, codes } => v5::Packet::SubAck(v5::SubAck {
            pkid: *pkid,
            return_codes: (codes.iter())
                .map(|c| value_of(&SUBACK, *c))
                .collect::<Option<_>>()?,
            properties: None,
        }),
        Packet::Unsubscribe { pkid, filters } => v5::Packet::Unsubscribe(v5::Unsubscribe {
            pkid: *pkid,
            filters: filters.clone(),
            properties: None,
        }),
        Packet::UnsubAck { pkid, reasons } => v5::Packet::UnsubAck(v5::UnsubAck {
            pkid: *pkid,
            reasons: (reasons.iter())
                .map(|r| value_of(&UNSUBACK, *r))
                .collect::<Option<_>>()?,
            properties: None,
        }),
        Packet::PingReq => v5::Packet::PingReq(v5::PingReq),
        Packet::PingResp => v5::Packet::PingResp(v5::PingResp),
        // Written by hand in `write`.
        Packet::Disconnect { .. } => return None,
    })
}

fn code_of<T: PartialEq>(table: &[(u8, T)], value: T) -> Option<u8> {
    table.iter().find(|(_, v)| *v == value).map(|(c, _)| *c)
}

fn value_of<T: Copy>(table: &[(u8, T)], code: u8) -> Option<T> {
    table.iter().find(|(c, _)| *c == code).map(|(_, v)| *v)
}

/// v5 CONNACK reason codes (MQTT 5 §3.2.2.2).
const CONNACK: [(u8, v5::ConnectReturnCode); 22] = {
    use v5::ConnectReturnCode as C;
    [
        (0x00, C::Success),
        (0x80, C::UnspecifiedError),
        (0x81, C::MalformedPacket),
        (0x82, C::ProtocolError),
        (0x83, C::ImplementationSpecificError),
        (0x84, C::UnsupportedProtocolVersion),
        (0x85, C::ClientIdentifierNotValid),
        (0x86, C::BadUserNamePassword),
        (0x87, C::NotAuthorized),
        (0x88, C::ServerUnavailable),
        (0x89, C::ServerBusy),
        (0x8a, C::Banned),
        (0x8c, C::BadAuthenticationMethod),
        (0x90, C::TopicNameInvalid),
        (0x95, C::PacketTooLarge),
        (0x97, C::QuotaExceeded),
        (0x99, C::PayloadFormatInvalid),
        (0x9a, C::RetainNotSupported),
        (0x9b, C::QoSNotSupported),
        (0x9c, C::UseAnotherServer),
        (0x9d, C::ServerMoved),
        (0x9f, C::ConnectionRateExceeded),
    ]
};

const PUBACK: [(u8, v5::PubAckReason); 9] = {
    use v5::PubAckReason as R;
    [
        (0x00, R::Success),
        (0x10, R::NoMatchingSubscribers),
        (0x80, R::UnspecifiedError),
        (0x83, R::ImplementationSpecificError),
        (0x87, R::NotAuthorized),
        (0x90, R::TopicNameInvalid),
        (0x91, R::PacketIdentifierInUse),
        (0x97, R::QuotaExceeded),
        (0x99, R::PayloadFormatInvalid),
    ]
};

const PUBREC: [(u8, v5::PubRecReason); 9] = {
    use v5::PubRecReason as R;
    [
        (0x00, R::Success),
        (0x10, R::NoMatchingSubscribers),
        (0x80, R::UnspecifiedError),
        (0x83, R::ImplementationSpecificError),
        (0x87, R::NotAuthorized),
        (0x90, R::TopicNameInvalid),
        (0x91, R::PacketIdentifierInUse),
        (0x97, R::QuotaExceeded),
        (0x99, R::PayloadFormatInvalid),
    ]
};

const PUBREL: [(u8, v5::PubRelReason); 2] = [
    (0x00, v5::PubRelReason::Success),
    (0x92, v5::PubRelReason::PacketIdentifierNotFound),
];

const PUBCOMP: [(u8, v5::PubCompReason); 2] = [
    (0x00, v5::PubCompReason::Success),
    (0x92, v5::PubCompReason::PacketIdentifierNotFound),
];

const SUBACK: [(u8, v5::SubscribeReasonCode); 12] = {
    use v5::SubscribeReasonCode as S;
    [
        (0x00, S::Success(b5::QoS::AtMostOnce)),
        (0x01, S::Success(b5::QoS::AtLeastOnce)),
        (0x02, S::Success(b5::QoS::ExactlyOnce)),
        (0x80, S::Unspecified),
        (0x83, S::ImplementationSpecific),
        (0x87, S::NotAuthorized),
        (0x8f, S::TopicFilterInvalid),
        (0x91, S::PkidInUse),
        (0x97, S::QuotaExceeded),
        (0x9e, S::SharedSubscriptionsNotSupported),
        (0xa1, S::SubscriptionIdNotSupported),
        (0xa2, S::WildcardSubscriptionsNotSupported),
    ]
};

const UNSUBACK: [(u8, v5::UnsubAckReason); 7] = {
    use v5::UnsubAckReason as U;
    [
        (0x00, U::Success),
        (0x11, U::NoSubscriptionExisted),
        (0x80, U::UnspecifiedError),
        (0x83, U::ImplementationSpecificError),
        (0x87, U::NotAuthorized),
        (0x8f, U::TopicFilterInvalid),
        (0x91, U::PacketIdentifierInUse),
    ]
};

fn connack4(code: u8) -> v4::ConnectReturnCode {
    use v4::ConnectReturnCode as C;
    match code {
        0 => C::Success,
        1 => C::RefusedProtocolVersion,
        2 => C::BadClientId,
        3 => C::ServiceUnavailable,
        4 => C::BadUserNamePassword,
        _ => C::NotAuthorized,
    }
}

fn qos4(q: b4::QoS) -> QoS {
    match q {
        b4::QoS::AtMostOnce => QoS::AtMostOnce,
        b4::QoS::AtLeastOnce => QoS::AtLeastOnce,
        b4::QoS::ExactlyOnce => QoS::ExactlyOnce,
    }
}

fn qos5(q: b5::QoS) -> QoS {
    match q {
        b5::QoS::AtMostOnce => QoS::AtMostOnce,
        b5::QoS::AtLeastOnce => QoS::AtLeastOnce,
        b5::QoS::ExactlyOnce => QoS::ExactlyOnce,
    }
}

fn qos_to4(q: QoS) -> b4::QoS {
    match q {
        QoS::AtMostOnce => b4::QoS::AtMostOnce,
        QoS::AtLeastOnce => b4::QoS::AtLeastOnce,
        QoS::ExactlyOnce => b4::QoS::ExactlyOnce,
    }
}

fn qos_to5(q: QoS) -> b5::QoS {
    match q {
        QoS::AtMostOnce => b5::QoS::AtMostOnce,
        QoS::AtLeastOnce => b5::QoS::AtLeastOnce,
        QoS::ExactlyOnce => b5::QoS::ExactlyOnce,
    }
}

fn too_large(bytes: usize) -> EngineError {
    EngineError::MqttPayloadTooLarge {
        bytes: bytes as u64,
        max: MQTT_MAX_PACKET as u64,
    }
}

/// The first bytes of `frame` in hex.
fn invalid(frame: &[u8]) -> EngineError {
    let mut preview = String::new();
    for b in frame.iter().take(PREVIEW_BYTES) {
        let sep = if preview.is_empty() { "" } else { " " };
        let _ = write!(preview, "{sep}{b:02x}");
    }
    EngineError::MqttPacketInvalid { preview }
}

/// A packet the codec refuses to write: its type only, as a CONNECT carries the password.
fn unwritable(p: &Packet, e: &dyn std::fmt::Debug) -> EngineError {
    EngineError::MqttPacketInvalid {
        preview: format!("{}: {e:?}", p.name())
            .chars()
            .take(PREVIEW_BYTES * 3)
            .collect(),
    }
}

/// Packet identifiers for QoS 1/2 publishes, subscribes and unsubscribes: 1, 2, 3…,
/// skipping ids still in flight, wrapping from 65 535 to 1, never 0.
#[derive(Debug, Default)]
pub(crate) struct PacketIds {
    last: u16,
    in_flight: HashSet<u16>,
}

impl PacketIds {
    /// The next free id, now in flight. With all 65 535 ids in flight the next one in
    /// order is reused.
    pub(crate) fn next(&mut self) -> u16 {
        for _ in 0..u16::MAX {
            self.last = self.last.checked_add(1).unwrap_or(1);
            if self.in_flight.insert(self.last) {
                return self.last;
            }
        }
        self.last = self.last.checked_add(1).unwrap_or(1);
        self.last
    }

    /// Frees `id` once its exchange completed.
    pub(crate) fn release(&mut self, id: u16) {
        self.in_flight.remove(&id);
    }
}

#[cfg(test)]
mod tests;
