//! The MQTT dialect: CONNECT, publish, subscribe and acks over a raw stream or a
//! WebSocket, without IO.

mod codec;

use std::time::Instant;

use bytes::BytesMut;
use sendrook_model::{CloseBy, MessageDir, MessageKind, MqttSpec};
use serde_json::{Map, Value, json};

use super::dialect::{DialectEvent, Row, Step, WsOut};
use crate::EngineError;
use codec::{Packet, PacketIds, QoS};

/// The keep-alive of a spec that sets none, in seconds.
const DEFAULT_KEEP_ALIVE_S: u16 = 60;

/// The CONNECT of a session: the spec interpolated and checked, and its login.
pub(crate) struct Connect {
    v5: bool,
    client_id: String,
    clean: bool,
    keep_alive: u16,
    login: Option<(String, String)>,
    will: Option<(String, Vec<u8>, QoS, bool)>,
    subscriptions: Vec<(String, QoS)>,
}

impl Connect {
    /// The CONNECT of `spec` (v5 unless it asks for 3.1.1 or `v311` says the broker fell
    /// back): `mqtt.topic_invalid` for a will topic that is not a topic name,
    /// `mqtt.qos_invalid`, `mqtt.client_id_required`.
    pub(crate) fn new(
        spec: MqttSpec,
        v311: bool,
        login: Option<(String, String)>,
    ) -> Result<Connect, EngineError> {
        let will = match spec.will {
            Some(w) => {
                if !topic_name(&w.topic) {
                    return Err(EngineError::MqttTopicInvalid { topic: w.topic });
                }
                Some((w.topic, w.payload.into_bytes(), qos(w.qos)?, w.retain))
            }
            None => None,
        };
        let subscriptions = (spec.subscriptions.into_iter())
            .map(|s| Ok((s.filter, qos(s.qos)?)))
            .collect::<Result<_, EngineError>>()?;
        let connect = Connect {
            v5: spec.version.is_v5() && !v311,
            client_id: spec.client_id,
            clean: spec.clean_start.unwrap_or(true),
            keep_alive: spec.keep_alive_s.unwrap_or(DEFAULT_KEEP_ALIVE_S),
            login,
            will,
            subscriptions,
        };
        connect.check()?;
        Ok(connect)
    }

    /// 3.1.1 has no broker-assigned client id: an empty one needs a clean session.
    fn check(&self) -> Result<(), EngineError> {
        match !self.v5 && self.client_id.is_empty() && !self.clean {
            true => Err(EngineError::MqttClientIdRequired),
            false => Ok(()),
        }
    }

    /// The handshake subprotocol of a raw stream: `mqtt/5` or `mqtt/3.1.1`.
    pub(crate) fn subprotocol(&self) -> &'static str {
        match self.v5 {
            true => "mqtt/5",
            false => "mqtt/3.1.1",
        }
    }

    /// The CONNECT packet on the wire.
    pub(crate) fn bytes(&self) -> Result<Vec<u8>, EngineError> {
        let packet = Packet::Connect {
            v5: self.v5,
            client_id: self.client_id.clone(),
            clean: self.clean,
            keep_alive: self.keep_alive,
            login: self.login.clone(),
            will: self.will.clone(),
        };
        let mut out = BytesMut::new();
        codec::write(&packet, self.v5, &mut out)?;
        Ok(out.to_vec())
    }

    /// The CONNECT row: a JSON summary, never the bytes (they carry the password).
    pub(crate) fn row(&self, size: usize) -> Row {
        let mut summary = Map::new();
        summary.insert("version".into(), version(self.v5).into());
        summary.insert("client_id".into(), self.client_id.clone().into());
        summary.insert("clean_start".into(), self.clean.into());
        summary.insert("keep_alive".into(), self.keep_alive.into());
        if let Some((username, _)) = &self.login {
            summary.insert("username".into(), username.clone().into());
            summary.insert("password".into(), "***".into());
        }
        if let Some((topic, _, qos, retain)) = &self.will {
            let will = json!({"topic": topic, "qos": level(*qos), "retain": retain});
            summary.insert("will".into(), will);
        }
        let text = Value::Object(summary).to_string();
        row(MessageDir::Sent, MessageKind::Event, "CONNECT", text, size)
    }

    /// The broker refused v5: the next CONNECT is 3.1.1, and the row that says so.
    pub(crate) fn fall_back(&mut self) -> Result<Row, EngineError> {
        self.v5 = false;
        self.check()?;
        let text = version(false).to_owned();
        Ok(row(
            MessageDir::Info,
            MessageKind::Text,
            "mqtt.version_fallback",
            text,
            0,
        ))
    }
}

/// How the broker answered a CONNECT.
pub(crate) enum Answer {
    Accepted(Box<Accepted>),
    /// A v5 CONNECT got "unsupported protocol version" (3.1.1 return code 1 or v5
    /// reason 0x84): retry once with 3.1.1.
    Unsupported,
}

/// A successful CONNACK.
pub(crate) struct Accepted {
    pub(crate) state: MqttState,
    /// The CONNACK row.
    pub(crate) row: Row,
    /// The CONNACK reason name.
    pub(crate) reason: &'static str,
    /// The CONNACK properties, as (name, value).
    pub(crate) properties: Vec<(String, String)>,
}

/// The CONNACK at the front of `buf` (`None` until it is complete); what follows it
/// stays for the session. A refusal is `mqtt.connect_refused`.
pub(crate) fn connack(
    connect: &Connect,
    buf: &mut BytesMut,
) -> Result<Option<Answer>, EngineError> {
    let size = buf.len();
    let Some(packet) = codec::read(buf, connect.v5)? else {
        return Ok(None);
    };
    let size = size - buf.len();
    let Packet::ConnAck {
        session_present,
        code,
        v311,
        assigned_client_id,
    } = packet
    else {
        return Err(EngineError::MqttPacketInvalid {
            preview: format!("{packet:?}").chars().take(96).collect(),
        });
    };
    let unsupported = match v311 {
        true => code == 1,
        false => code == 0x84,
    };
    if connect.v5 && unsupported {
        return Ok(Some(Answer::Unsupported));
    }
    let reason = connack_reason(code, v311);
    if code != 0 {
        return Err(EngineError::MqttConnectRefused {
            code,
            reason: reason.to_owned(),
        });
    }
    let mut summary = Map::new();
    summary.insert("version".into(), version(!v311).into());
    summary.insert("session_present".into(), session_present.into());
    summary.insert("reason".into(), reason.into());
    if let Some(id) = &assigned_client_id {
        summary.insert("assigned_client_id".into(), id.clone().into());
    }
    let text = Value::Object(summary).to_string();
    let properties = (assigned_client_id.iter())
        .map(|id| ("assigned_client_identifier".to_owned(), id.clone()))
        .collect();
    let state = MqttState {
        v5: !v311,
        buf: buf.split(),
        ids: PacketIds::default(),
        subscriptions: connect.subscriptions.clone(),
        sid: assigned_client_id,
    };
    Ok(Some(Answer::Accepted(Box::new(Accepted {
        state,
        row: row(
            MessageDir::Received,
            MessageKind::Open,
            "CONNACK",
            text,
            size,
        ),
        reason,
        properties,
    }))))
}

/// The state of an MQTT session after its CONNACK.
pub(crate) struct MqttState {
    v5: bool,
    /// Bytes read but not yet a whole packet.
    buf: BytesMut,
    ids: PacketIds,
    /// The spec's subscriptions, subscribed once the session starts.
    subscriptions: Vec<(String, QoS)>,
    /// The client id the broker assigned.
    sid: Option<String>,
}

impl MqttState {
    /// The session is open: it subscribes to the spec's filters.
    pub(crate) fn start(&mut self, now: Instant) -> Step {
        let mut step = Step {
            event: Some(DialectEvent::Open {
                sid: self.sid.take(),
            }),
            ..Step::default()
        };
        if !self.subscriptions.is_empty() {
            let filters = std::mem::take(&mut self.subscriptions);
            let preview: Vec<Value> = (filters.iter())
                .map(|(filter, qos)| json!({"filter": filter, "qos": level(*qos)}))
                .collect();
            let pkid = self.ids.next();
            let mut out = BytesMut::new();
            if let Err(e) = codec::write(&Packet::Subscribe { pkid, filters }, self.v5, &mut out) {
                return ended(e);
            }
            let text = Value::Array(preview).to_string();
            step.rows.push(Row {
                packet_id: Some(pkid),
                ..row(
                    MessageDir::Sent,
                    MessageKind::Event,
                    "SUBSCRIBE",
                    text,
                    out.len(),
                )
            });
            step.out.push(WsOut::Binary(out.to_vec()));
        }
        let read = self.on_bytes(&[], now);
        step.out.extend(read.out);
        step.rows.extend(read.rows);
        step.event = read.event.or(step.event);
        step
    }

    /// Bytes from the broker, on a raw stream or in WebSocket binary frames.
    pub(crate) fn on_bytes(&mut self, data: &[u8], _now: Instant) -> Step {
        self.buf.extend_from_slice(data);
        loop {
            match codec::read(&mut self.buf, self.v5) {
                Ok(Some(Packet::SubAck { pkid, .. })) => self.ids.release(pkid),
                // Other packets after the CONNACK belong to publish and subscribe.
                Ok(Some(_)) => {}
                Ok(None) => return Step::default(),
                Err(e) => return ended(e),
            }
        }
    }
}

/// The session ends with `e`, without reconnecting.
fn ended(e: EngineError) -> Step {
    Step {
        event: Some(DialectEvent::End {
            by: CloseBy::Error {
                error: super::info(&e),
            },
            reconnect: false,
        }),
        ..Step::default()
    }
}

fn row(dir: MessageDir, kind: MessageKind, event: &str, text: String, size: usize) -> Row {
    Row {
        dir,
        kind,
        preview: text.clone(),
        raw: text,
        size: size as u64,
        event: Some(event.to_owned()),
        ack_id: None,
        op_id: None,
        binary: false,
        topic: None,
        qos: None,
        retain: None,
        packet_id: None,
    }
}

fn version(v5: bool) -> &'static str {
    match v5 {
        true => "5",
        false => "3.1.1",
    }
}

fn qos(level: u8) -> Result<QoS, EngineError> {
    match level {
        0 => Ok(QoS::AtMostOnce),
        1 => Ok(QoS::AtLeastOnce),
        2 => Ok(QoS::ExactlyOnce),
        qos => Err(EngineError::MqttQosInvalid { qos }),
    }
}

fn level(qos: QoS) -> u8 {
    match qos {
        QoS::AtMostOnce => 0,
        QoS::AtLeastOnce => 1,
        QoS::ExactlyOnce => 2,
    }
}

/// A topic a message can be published to: not empty, no wildcard, no NUL.
fn topic_name(topic: &str) -> bool {
    !topic.is_empty() && !topic.contains(['+', '#', '\0']) && topic.len() <= usize::from(u16::MAX)
}

/// The snake_case name of a CONNACK 3.1.1 return code or v5 reason code.
fn connack_reason(code: u8, v311: bool) -> &'static str {
    if v311 {
        return match code {
            0 => "success",
            1 => "unacceptable_protocol_version",
            2 => "identifier_rejected",
            3 => "server_unavailable",
            4 => "bad_user_name_or_password",
            5 => "not_authorized",
            _ => "unspecified_error",
        };
    }
    match code {
        0x00 => "success",
        0x81 => "malformed_packet",
        0x82 => "protocol_error",
        0x83 => "implementation_specific_error",
        0x84 => "unsupported_protocol_version",
        0x85 => "client_identifier_not_valid",
        0x86 => "bad_user_name_or_password",
        0x87 => "not_authorized",
        0x88 => "server_unavailable",
        0x89 => "server_busy",
        0x8a => "banned",
        0x8c => "bad_authentication_method",
        0x90 => "topic_name_invalid",
        0x95 => "packet_too_large",
        0x97 => "quota_exceeded",
        0x99 => "payload_format_invalid",
        0x9a => "retain_not_supported",
        0x9b => "qos_not_supported",
        0x9c => "use_another_server",
        0x9d => "server_moved",
        0x9f => "connection_rate_exceeded",
        _ => "unspecified_error",
    }
}

/// URL userinfo with its `%XX` escapes decoded.
pub(crate) fn userinfo(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let escaped = (bytes[i] == b'%')
            .then(|| text.get(i + 1..i + 3))
            .flatten()
            .and_then(|hex| u8::from_str_radix(hex, 16).ok());
        match escaped {
            Some(byte) => {
                out.push(byte);
                i += 3;
            }
            None => {
                out.push(bytes[i]);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests;
