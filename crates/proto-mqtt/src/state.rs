//! The MQTT dialect: CONNECT, publish, subscribe and acks over a raw stream or a
//! WebSocket, without IO.

use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use bytes::{Bytes, BytesMut};
use sendrook_model::{
    CloseBy, MessageDir, MessageFormat, MessageKind, MqttPublish, MqttSpec, MqttSubscribe,
    OutgoingMessage,
};
use serde_json::{Map, Value, json};

use crate::codec::{self, Packet, PacketIds, QoS};
use crate::error::Error;
use sendrook_model::protocol_api::{DialectEvent, PREVIEW_BYTES, Row, Step, WsOut, shown};

/// The keep-alive of a spec that sets none, in seconds.
const DEFAULT_KEEP_ALIVE_S: u16 = 60;

/// The v5 session expiry of a spec with `clean_start: false` that sets none: the session
/// never expires, as a 3.1.1 session without clean session.
const KEPT_SESSION_EXPIRY_S: u32 = u32::MAX;

/// What an MQTT session remembers across its connections.
#[derive(Default)]
pub(crate) struct MqttMemory {
    /// The broker refused v5 once: every later CONNECT is 3.1.1.
    pub(crate) v311: bool,
    /// A connection opened: the session's history entry exists, a refused reconnect
    /// writes none.
    pub(crate) opened: bool,
    /// A connection was lost: the next one resumes the session.
    pub(crate) lost: bool,
    /// The filters subscribed to, while no connection holds them.
    pub(crate) subs: Vec<MqttSubscribe>,
    /// Publishes with QoS 1 or 2 not completed, by packet id, and whether their PUBREL
    /// was sent, while no connection holds them.
    pub(crate) unacked: Vec<(u16, MqttPublish, bool)>,
    /// The packet ids in flight, so a resent publish keeps its id.
    pub(crate) ids: PacketIds,
}

/// The CONNECT of a session: the spec interpolated and checked, and its login.
pub(crate) struct Connect {
    v5: bool,
    client_id: String,
    clean: bool,
    keep_alive: u16,
    login: Option<(String, String)>,
    will: Option<(String, Vec<u8>, QoS, bool)>,
    /// v5 only; written on 3.1.1 it is dropped.
    session_expiry: Option<u32>,
    subscriptions: Vec<(String, QoS)>,
}

impl Connect {
    /// The CONNECT of `spec` (v5 unless it asks for 3.1.1 or `v311` says the broker fell
    /// back): `mqtt.topic_invalid` for a will topic that is not a topic name,
    /// `mqtt.filter_invalid` for a subscription that is not a topic filter,
    /// `mqtt.qos_invalid`, `mqtt.client_id_required`.
    pub(crate) fn new(
        spec: MqttSpec,
        v311: bool,
        login: Option<(String, String)>,
    ) -> Result<Connect, Error> {
        let will = match spec.will {
            Some(w) => {
                if !topic_name(&w.topic) {
                    return Err(Error::TopicInvalid { topic: w.topic });
                }
                Some((w.topic, w.payload.into_bytes(), qos(w.qos)?, w.retain))
            }
            None => None,
        };
        let subscriptions = (spec.subscriptions.into_iter())
            .map(|s| match topic_filter(&s.filter) {
                true => Ok((s.filter, qos(s.qos)?)),
                false => Err(Error::FilterInvalid { filter: s.filter }),
            })
            .collect::<Result<_, Error>>()?;
        let clean = spec.clean_start.unwrap_or(true);
        let session_expiry = match (spec.session_expiry_s, clean) {
            (None, false) => Some(KEPT_SESSION_EXPIRY_S),
            (expiry, _) => expiry,
        };
        let connect = Connect {
            v5: spec.version.is_v5() && !v311,
            client_id: spec.client_id,
            clean,
            keep_alive: spec.keep_alive_s.unwrap_or(DEFAULT_KEEP_ALIVE_S),
            login,
            will,
            session_expiry,
            subscriptions,
        };
        connect.check()?;
        Ok(connect)
    }

    /// 3.1.1 has no broker-assigned client id: an empty one needs a clean session.
    fn check(&self) -> Result<(), Error> {
        match !self.v5 && self.client_id.is_empty() && !self.clean {
            true => Err(Error::ClientIdRequired),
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
    pub(crate) fn bytes(&self) -> Result<Vec<u8>, Error> {
        let packet = Packet::Connect {
            v5: self.v5,
            client_id: self.client_id.clone(),
            clean: self.clean,
            keep_alive: self.keep_alive,
            login: self.login.clone(),
            will: self.will.clone(),
            session_expiry: self.session_expiry,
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
    pub(crate) fn fall_back(&mut self) -> Result<Row, Error> {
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
pub(crate) fn connack(connect: &Connect, buf: &mut BytesMut) -> Result<Option<Answer>, Error> {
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
        server_keep_alive,
    } = packet
    else {
        // The type only: a CONNECT echoed back carries the password.
        return Err(Error::PacketInvalid {
            preview: format!("{} instead of CONNACK", packet.name()),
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
        return Err(Error::ConnectRefused {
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
    if let Some(s) = server_keep_alive {
        summary.insert("server_keep_alive".into(), s.into());
    }
    let text = Value::Object(summary).to_string();
    let mut properties: Vec<(String, String)> = (assigned_client_id.iter())
        .map(|id| ("assigned_client_identifier".to_owned(), id.clone()))
        .collect();
    if let Some(s) = server_keep_alive {
        properties.push(("server_keep_alive".to_owned(), s.to_string()));
    }
    let state = MqttState {
        v5: !v311,
        buf: buf.split(),
        ids: PacketIds::default(),
        subscriptions: connect.subscriptions.clone(),
        sid: assigned_client_id,
        subs: Vec::new(),
        unacked: Vec::new(),
        aliases: HashMap::new(),
        incoming: HashSet::new(),
        session_present,
        resumed: false,
        // A v5 broker's Server Keep Alive replaces the client's.
        keep_alive: Duration::from_secs(server_keep_alive.unwrap_or(connect.keep_alive).into()),
        last_sent: Instant::now(),
        ping_sent: None,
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
    /// The filters subscribed to, kept across connections in [`MqttMemory`].
    subs: Vec<MqttSubscribe>,
    /// Publishes with QoS 1 or 2 the broker has not completed, by packet id, and whether
    /// their PUBREL was sent (QoS 2 after PUBREC); kept across connections in
    /// [`MqttMemory`].
    unacked: Vec<(u16, MqttPublish, bool)>,
    /// The topics the broker bound to topic aliases.
    aliases: HashMap<u16, String>,
    /// QoS 2 publishes received and not yet released by the broker's PUBREL.
    incoming: HashSet<u16>,
    /// The broker kept the session of an earlier connection.
    session_present: bool,
    /// An earlier connection of this run was lost: this one resumes it.
    resumed: bool,
    /// PINGREQ after this long without a packet sent; zero turns keep-alive off.
    keep_alive: Duration,
    /// When the client last wrote a packet.
    last_sent: Instant,
    /// The PINGREQ waiting for its PINGRESP.
    ping_sent: Option<Instant>,
}

impl MqttState {
    /// The session is open. Without a kept session, or on the run's first connection, it
    /// subscribes to the spec's filters and those of earlier connections, and drops the
    /// publishes the broker never completed (an `mqtt.publish_lost` row each); a lost
    /// connection whose session the broker kept resends them instead.
    pub(crate) fn start(&mut self, now: Instant) -> Step {
        self.last_sent = now;
        let mut step = Step {
            event: Some(DialectEvent::Open {
                sid: self.sid.take(),
            }),
            ..Step::default()
        };
        let filters = std::mem::take(&mut self.subscriptions);
        let started = match self.session_present && self.resumed {
            true => self.resend(&mut step),
            false => self.restart(filters, &mut step),
        };
        if let Err(e) = started {
            return ended(e);
        }
        let read = self.on_bytes(&[], now);
        step.out.extend(read.out);
        step.rows.extend(read.rows);
        step.event = read.event.or(step.event);
        step
    }

    /// A fresh broker session: the publishes in flight are lost, `filters` and the
    /// earlier subscriptions are subscribed in one SUBSCRIBE.
    fn restart(&mut self, mut filters: Vec<(String, QoS)>, step: &mut Step) -> Result<(), Error> {
        for (pkid, _, _) in std::mem::take(&mut self.unacked) {
            self.ids.release(pkid);
            step.rows.push(Row {
                packet_id: Some(pkid),
                ..row(
                    MessageDir::Info,
                    MessageKind::Ack,
                    "mqtt.publish_lost",
                    String::new(),
                    0,
                )
            });
        }
        for s in &self.subs {
            if !filters.iter().any(|(f, _)| *f == s.filter) {
                filters.push((s.filter.clone(), qos(s.qos)?));
            }
        }
        if !filters.is_empty() {
            let (out, row) = self.subscribe(filters)?;
            step.out.push(out);
            step.rows.push(row);
        }
        Ok(())
    }

    /// The broker kept the session: every publish in flight goes again, `dup` set, and a
    /// QoS 2 publish whose PUBREL was sent gets its PUBREL again instead.
    fn resend(&self, step: &mut Step) -> Result<(), Error> {
        for (pkid, p, released) in &self.unacked {
            if *released {
                self.answer(
                    Packet::PubRel {
                        pkid: *pkid,
                        reason: 0,
                    },
                    step,
                )?;
                continue;
            }
            let (payload, binary) = payload(&p.payload)?;
            let packet = Packet::Publish {
                topic: p.topic.clone(),
                payload: payload.clone(),
                qos: qos(p.qos)?,
                retain: p.retain,
                dup: true,
                pkid: *pkid,
                alias: None,
            };
            let mut out = BytesMut::new();
            codec::write(&packet, self.v5, &mut out)?;
            let message = Message {
                topic: &p.topic,
                payload: &payload,
                qos: p.qos,
                retain: p.retain,
                packet_id: Some(*pkid),
            };
            step.rows
                .push(message.row(MessageDir::Sent, binary, out.len()));
            step.out.push(WsOut::Binary(out.to_vec()));
        }
        Ok(())
    }

    /// Takes the subscriptions, pending publishes and packet ids of the previous
    /// connection.
    pub(crate) fn resume(&mut self, memory: &mut MqttMemory) {
        self.resumed = memory.lost;
        self.subs = std::mem::take(&mut memory.subs);
        self.unacked = std::mem::take(&mut memory.unacked);
        self.ids = std::mem::take(&mut memory.ids);
    }

    /// The connection is lost: its subscriptions, pending publishes and packet ids go to
    /// `memory`.
    pub(crate) fn keep(&mut self, memory: &mut MqttMemory) {
        memory.lost = true;
        memory.subs = std::mem::take(&mut self.subs);
        memory.unacked = std::mem::take(&mut self.unacked);
        memory.ids = std::mem::take(&mut self.ids);
    }

    /// When keep-alive acts next: the PINGREQ after a quiet `keep_alive`, or the end of
    /// the half keep-alive a PINGRESP may take.
    pub(crate) fn deadline(&self) -> Option<Instant> {
        if self.keep_alive.is_zero() {
            return None;
        }
        Some(match self.ping_sent {
            Some(at) => at + self.keep_alive / 2,
            None => self.last_sent + self.keep_alive,
        })
    }

    /// At [`Self::deadline`]: a PINGREQ, or `mqtt.ping_timeout` (1.5 × keep-alive since
    /// the last packet) and a reconnect when the PINGRESP did not come.
    pub(crate) fn on_tick(&mut self, now: Instant) -> Step {
        let Some(due) = self.deadline().filter(|due| now >= *due) else {
            return Step::default();
        };
        if self.ping_sent.is_some() {
            let ms = (self.keep_alive * 3 / 2).as_millis() as u64;
            let e = Error::PingTimeout { ms };
            return Step {
                event: Some(DialectEvent::End {
                    by: CloseBy::Error { error: e.info() },
                    reconnect: true,
                }),
                ..Step::default()
            };
        }
        let mut out = BytesMut::new();
        if let Err(e) = codec::write(&Packet::PingReq, self.v5, &mut out) {
            return ended(e);
        }
        self.ping_sent = Some(due);
        self.last_sent = now;
        let ping = row(
            MessageDir::Sent,
            MessageKind::Ping,
            "PINGREQ",
            String::new(),
            out.len(),
        );
        Step {
            out: vec![WsOut::Binary(out.to_vec())],
            rows: vec![ping],
            event: None,
        }
    }

    /// The user closes the session: DISCONNECT, so the broker drops the will.
    pub(crate) fn on_close(&mut self) -> Step {
        let mut out = BytesMut::new();
        if let Err(e) = codec::write(&Packet::Disconnect { reason: 0 }, self.v5, &mut out) {
            return ended(e);
        }
        let text = disconnect_reason(0).to_owned();
        let goodbye = row(
            MessageDir::Sent,
            MessageKind::Event,
            "DISCONNECT",
            text,
            out.len(),
        );
        Step {
            out: vec![WsOut::Binary(out.to_vec())],
            rows: vec![goodbye],
            event: None,
        }
    }

    /// A PUBLISH of the user: `mqtt.topic_invalid`, `mqtt.qos_invalid`, or the payload
    /// errors of a WebSocket message; written with the next packet id when QoS > 0.
    pub(crate) fn on_publish(&mut self, p: &MqttPublish, now: Instant) -> Result<Step, Error> {
        if !topic_name(&p.topic) {
            return Err(Error::TopicInvalid {
                topic: p.topic.clone(),
            });
        }
        let level = qos(p.qos)?;
        let (payload, binary) = payload(&p.payload)?;
        let pkid = match level {
            QoS::AtMostOnce => 0,
            _ => self.ids.next(),
        };
        let packet = Packet::Publish {
            topic: p.topic.clone(),
            payload: payload.clone(),
            qos: level,
            retain: p.retain,
            dup: false,
            pkid,
            alias: None,
        };
        let mut out = BytesMut::new();
        if let Err(e) = codec::write(&packet, self.v5, &mut out) {
            self.ids.release(pkid);
            return Err(e);
        }
        self.last_sent = now;
        let packet_id = (pkid != 0).then_some(pkid);
        if let Some(id) = packet_id {
            self.unacked.push((id, p.clone(), false));
        }
        let message = Message {
            topic: &p.topic,
            payload: &payload,
            qos: p.qos,
            retain: p.retain,
            packet_id,
        };
        Ok(Step {
            rows: vec![message.row(MessageDir::Sent, binary, out.len())],
            out: vec![WsOut::Binary(out.to_vec())],
            event: None,
        })
    }

    /// A SUBSCRIBE of the user: `mqtt.filter_invalid`, `mqtt.qos_invalid`.
    pub(crate) fn on_subscribe(&mut self, s: &MqttSubscribe, now: Instant) -> Result<Step, Error> {
        if !topic_filter(&s.filter) {
            return Err(Error::FilterInvalid {
                filter: s.filter.clone(),
            });
        }
        let (out, row) = self.subscribe(vec![(s.filter.clone(), qos(s.qos)?)])?;
        self.last_sent = now;
        Ok(Step {
            out: vec![out],
            rows: vec![row],
            event: None,
        })
    }

    /// An UNSUBSCRIBE of the user: `mqtt.filter_invalid`.
    pub(crate) fn on_unsubscribe(&mut self, filter: &str, now: Instant) -> Result<Step, Error> {
        if !topic_filter(filter) {
            return Err(Error::FilterInvalid {
                filter: filter.to_owned(),
            });
        }
        let pkid = self.ids.next();
        let packet = Packet::Unsubscribe {
            pkid,
            filters: vec![filter.to_owned()],
        };
        let mut out = BytesMut::new();
        if let Err(e) = codec::write(&packet, self.v5, &mut out) {
            self.ids.release(pkid);
            return Err(e);
        }
        self.last_sent = now;
        self.subs.retain(|s| s.filter != filter);
        let text = json!([filter]).to_string();
        let row = Row {
            packet_id: Some(pkid),
            ..row(
                MessageDir::Sent,
                MessageKind::Event,
                "UNSUBSCRIBE",
                text,
                out.len(),
            )
        };
        Ok(Step {
            out: vec![WsOut::Binary(out.to_vec())],
            rows: vec![row],
            event: None,
        })
    }

    /// The SUBSCRIBE of `filters` with the next packet id, and its row.
    fn subscribe(&mut self, filters: Vec<(String, QoS)>) -> Result<(WsOut, Row), Error> {
        let pkid = self.ids.next();
        let preview: Vec<Value> = (filters.iter())
            .map(|(filter, qos)| json!({"filter": filter, "qos": level(*qos)}))
            .collect();
        let subs: Vec<MqttSubscribe> = (filters.iter())
            .map(|(filter, qos)| MqttSubscribe {
                filter: filter.clone(),
                qos: level(*qos),
            })
            .collect();
        let mut out = BytesMut::new();
        if let Err(e) = codec::write(&Packet::Subscribe { pkid, filters }, self.v5, &mut out) {
            self.ids.release(pkid);
            return Err(e);
        }
        for sub in subs {
            self.subs.retain(|s| s.filter != sub.filter);
            self.subs.push(sub);
        }
        let text = Value::Array(preview).to_string();
        let row = Row {
            packet_id: Some(pkid),
            ..row(
                MessageDir::Sent,
                MessageKind::Event,
                "SUBSCRIBE",
                text,
                out.len(),
            )
        };
        Ok((WsOut::Binary(out.to_vec()), row))
    }

    /// Bytes from the broker, on a raw stream or in WebSocket binary frames.
    pub(crate) fn on_bytes(&mut self, data: &[u8], now: Instant) -> Step {
        self.buf.extend_from_slice(data);
        let mut step = Step::default();
        loop {
            if step.event.is_some() {
                return step;
            }
            let before = self.buf.len();
            let packet = match codec::read(&mut self.buf, self.v5) {
                Ok(Some(packet)) => packet,
                Ok(None) => {
                    if !step.out.is_empty() {
                        self.last_sent = now;
                    }
                    return step;
                }
                Err(e) => {
                    step.event = ended(e).event;
                    return step;
                }
            };
            let size = before - self.buf.len();
            if let Err(e) = self.on_packet(packet, size, &mut step) {
                step.event = ended(e).event;
                return step;
            }
        }
    }

    /// One packet from the broker, `size` bytes on the wire: its rows and answers.
    fn on_packet(&mut self, packet: Packet, size: usize, step: &mut Step) -> Result<(), Error> {
        let v5 = self.v5;
        match packet {
            Packet::Publish {
                topic,
                payload,
                qos,
                retain,
                pkid,
                alias,
                ..
            } => {
                let topic = self.topic(topic, alias)?;
                // A QoS 2 publish the broker resends before its PUBREL is logged once.
                let fresh = qos != QoS::ExactlyOnce || self.incoming.insert(pkid);
                if fresh {
                    let binary = std::str::from_utf8(&payload).is_err();
                    let message = Message {
                        topic: &topic,
                        payload: &payload,
                        qos: level(qos),
                        retain,
                        packet_id: (qos != QoS::AtMostOnce).then_some(pkid),
                    };
                    step.rows
                        .push(message.row(MessageDir::Received, binary, size));
                }
                match qos {
                    QoS::AtMostOnce => {}
                    QoS::AtLeastOnce => self.answer(Packet::PubAck { pkid, reason: 0 }, step)?,
                    QoS::ExactlyOnce => self.answer(Packet::PubRec { pkid, reason: 0 }, step)?,
                }
            }
            Packet::PubAck { pkid, reason } => {
                self.done(pkid);
                step.rows.push(ack_row(
                    MessageDir::Received,
                    "PUBACK",
                    pkid,
                    reason,
                    v5,
                    size,
                ));
            }
            Packet::PubRec { pkid, reason } => {
                step.rows.push(ack_row(
                    MessageDir::Received,
                    "PUBREC",
                    pkid,
                    reason,
                    v5,
                    size,
                ));
                match reason < 0x80 {
                    true => {
                        self.answer(Packet::PubRel { pkid, reason: 0 }, step)?;
                        // Resent as PUBREL, never as PUBLISH again.
                        for (id, _, released) in &mut self.unacked {
                            *released |= *id == pkid;
                        }
                    }
                    // A refused QoS 2 publish ends with its PUBREC.
                    false => self.done(pkid),
                }
            }
            Packet::PubComp { pkid, reason } => {
                self.done(pkid);
                step.rows.push(ack_row(
                    MessageDir::Received,
                    "PUBCOMP",
                    pkid,
                    reason,
                    v5,
                    size,
                ));
            }
            Packet::PubRel { pkid, reason } => {
                self.incoming.remove(&pkid);
                step.rows.push(ack_row(
                    MessageDir::Received,
                    "PUBREL",
                    pkid,
                    reason,
                    v5,
                    size,
                ));
                self.answer(Packet::PubComp { pkid, reason: 0 }, step)?;
            }
            Packet::SubAck { pkid, codes } => {
                self.ids.release(pkid);
                let granted: Vec<Value> = (codes.iter())
                    .map(|&code| match code {
                        0..=2 => code.into(),
                        _ => ack_reason(code, v5).into(),
                    })
                    .collect();
                let text = Value::Array(granted).to_string();
                step.rows.push(Row {
                    packet_id: Some(pkid),
                    ..row(MessageDir::Received, MessageKind::Ack, "SUBACK", text, size)
                });
            }
            Packet::PingResp => {
                self.ping_sent = None;
                let pong = row(
                    MessageDir::Received,
                    MessageKind::Pong,
                    "PINGRESP",
                    String::new(),
                    size,
                );
                step.rows.push(pong);
            }
            Packet::Disconnect { reason } => {
                let text = disconnect_reason(reason).to_owned();
                step.rows.push(row(
                    MessageDir::Received,
                    MessageKind::Event,
                    "DISCONNECT",
                    text,
                    size,
                ));
                step.event = Some(DialectEvent::End {
                    by: CloseBy::Server,
                    reconnect: false,
                });
            }
            Packet::UnsubAck { pkid, reasons } => {
                self.ids.release(pkid);
                let names: Vec<&str> = reasons.iter().map(|&r| ack_reason(r, v5)).collect();
                let text = json!(names).to_string();
                step.rows.push(Row {
                    packet_id: Some(pkid),
                    ..row(
                        MessageDir::Received,
                        MessageKind::Ack,
                        "UNSUBACK",
                        text,
                        size,
                    )
                });
            }
            // A broker never sends CONNECT, CONNACK (after the first), SUBSCRIBE,
            // UNSUBSCRIBE or PINGREQ to a client.
            _ => {}
        }
        Ok(())
    }

    /// The topic of a received PUBLISH: a topic with an alias binds it, an empty topic
    /// takes the topic its alias is bound to (`mqtt.packet_invalid` when none is).
    fn topic(&mut self, topic: String, alias: Option<u16>) -> Result<String, Error> {
        match alias {
            Some(alias) if topic.is_empty() => {
                (self.aliases.get(&alias).cloned()).ok_or_else(|| Error::PacketInvalid {
                    preview: format!("PUBLISH with unknown topic alias {alias}"),
                })
            }
            Some(alias) => {
                self.aliases.insert(alias, topic.clone());
                Ok(topic)
            }
            None if topic.is_empty() => Err(Error::PacketInvalid {
                preview: "PUBLISH without a topic".to_owned(),
            }),
            None => Ok(topic),
        }
    }

    /// Writes the ack `packet` of the client and logs it.
    fn answer(&self, packet: Packet, step: &mut Step) -> Result<(), Error> {
        let (event, pkid) = match &packet {
            Packet::PubAck { pkid, .. } => ("PUBACK", *pkid),
            Packet::PubRec { pkid, .. } => ("PUBREC", *pkid),
            Packet::PubRel { pkid, .. } => ("PUBREL", *pkid),
            Packet::PubComp { pkid, .. } => ("PUBCOMP", *pkid),
            _ => unreachable!("only acks answer a packet"),
        };
        let mut out = BytesMut::new();
        codec::write(&packet, self.v5, &mut out)?;
        let size = out.len();
        step.rows
            .push(ack_row(MessageDir::Sent, event, pkid, 0, self.v5, size));
        step.out.push(WsOut::Binary(out.to_vec()));
        Ok(())
    }

    /// The exchange of the client's publish `pkid` completed.
    fn done(&mut self, pkid: u16) {
        self.ids.release(pkid);
        self.unacked.retain(|(id, _, _)| *id != pkid);
    }
}

/// A PUBLISH as a log row.
struct Message<'a> {
    topic: &'a str,
    payload: &'a [u8],
    qos: u8,
    retain: bool,
    packet_id: Option<u16>,
}

impl Message<'_> {
    /// The row of the PUBLISH, `size` bytes on the wire: text when the payload is UTF-8
    /// and not `binary`, else binary with `raw` as base64.
    fn row(&self, dir: MessageDir, binary: bool, size: usize) -> Row {
        let (kind, raw) = match binary {
            true => (MessageKind::Binary, STANDARD.encode(self.payload)),
            false => (
                MessageKind::Text,
                String::from_utf8_lossy(self.payload).into_owned(),
            ),
        };
        Row {
            dir,
            kind,
            preview: shown(binary, self.payload, PREVIEW_BYTES).0,
            raw,
            size: size as u64,
            event: Some("PUBLISH".to_owned()),
            ack_id: None,
            op_id: None,
            binary,
            topic: Some(self.topic.to_owned()),
            qos: Some(self.qos),
            retain: Some(self.retain),
            packet_id: self.packet_id,
        }
    }
}

/// The bytes of a publish payload and whether they are binary: JSON is checked and sent
/// as written, binary is decoded from base64.
fn payload(m: &OutgoingMessage) -> Result<(Bytes, bool), Error> {
    match m.format {
        MessageFormat::Text => Ok((Bytes::copy_from_slice(m.text.as_bytes()), false)),
        MessageFormat::Json => {
            serde_json::from_str::<Value>(&m.text).map_err(|e| Error::JsonInvalid {
                line: e.line(),
                column: e.column(),
            })?;
            Ok((Bytes::copy_from_slice(m.text.as_bytes()), false))
        }
        MessageFormat::Binary => {
            let bytes = (STANDARD.decode(m.text.trim())).map_err(|_| Error::BinaryInvalid)?;
            Ok((Bytes::from(bytes), true))
        }
    }
}

/// The row of a PUBACK, PUBREC, PUBREL or PUBCOMP.
fn ack_row(dir: MessageDir, event: &str, pkid: u16, reason: u8, v5: bool, size: usize) -> Row {
    let text = ack_reason(reason, v5).to_owned();
    Row {
        packet_id: Some(pkid),
        ..row(dir, MessageKind::Ack, event, text, size)
    }
}

/// The snake_case name of an ack reason code: v5 reason codes of PUBACK … UNSUBACK and
/// SUBACK failures; 3.1.1 has only `success` and the SUBACK `failure` (0x80).
fn ack_reason(code: u8, v5: bool) -> &'static str {
    if !v5 {
        return match code {
            0x80 => "failure",
            _ => "success",
        };
    }
    match code {
        0x00 => "success",
        0x10 => "no_matching_subscribers",
        0x11 => "no_subscription_existed",
        0x83 => "implementation_specific_error",
        0x87 => "not_authorized",
        0x8f => "topic_filter_invalid",
        0x90 => "topic_name_invalid",
        0x91 => "packet_identifier_in_use",
        0x92 => "packet_identifier_not_found",
        0x97 => "quota_exceeded",
        0x99 => "payload_format_invalid",
        0x9e => "shared_subscriptions_not_supported",
        0xa1 => "subscription_identifiers_not_supported",
        0xa2 => "wildcard_subscriptions_not_supported",
        _ => "unspecified_error",
    }
}

/// The snake_case name of a DISCONNECT reason code (0 on 3.1.1).
fn disconnect_reason(code: u8) -> &'static str {
    match code {
        0x00 => "normal_disconnection",
        0x04 => "disconnect_with_will_message",
        0x81 => "malformed_packet",
        0x82 => "protocol_error",
        0x83 => "implementation_specific_error",
        0x87 => "not_authorized",
        0x89 => "server_busy",
        0x8b => "server_shutting_down",
        0x8d => "keep_alive_timeout",
        0x8e => "session_taken_over",
        0x8f => "topic_filter_invalid",
        0x90 => "topic_name_invalid",
        0x93 => "receive_maximum_exceeded",
        0x94 => "topic_alias_invalid",
        0x95 => "packet_too_large",
        0x96 => "message_rate_too_high",
        0x97 => "quota_exceeded",
        0x98 => "administrative_action",
        0x99 => "payload_format_invalid",
        0x9a => "retain_not_supported",
        0x9b => "qos_not_supported",
        0x9c => "use_another_server",
        0x9d => "server_moved",
        0x9e => "shared_subscriptions_not_supported",
        0x9f => "connection_rate_exceeded",
        0xa0 => "maximum_connect_time",
        0xa1 => "subscription_identifiers_not_supported",
        0xa2 => "wildcard_subscriptions_not_supported",
        _ => "unspecified_error",
    }
}

/// The session ends with `e`, without reconnecting.
fn ended(e: Error) -> Step {
    Step {
        event: Some(DialectEvent::End {
            by: CloseBy::Error { error: e.info() },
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

fn qos(level: u8) -> Result<QoS, Error> {
    match level {
        0 => Ok(QoS::AtMostOnce),
        1 => Ok(QoS::AtLeastOnce),
        2 => Ok(QoS::ExactlyOnce),
        qos => Err(Error::QosInvalid { qos }),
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

/// A topic filter: `+` only as a whole level, `#` only as the whole last level, and a
/// `$share/<group>/` prefix with a group without wildcards before a valid filter.
fn topic_filter(filter: &str) -> bool {
    let filter = match filter.strip_prefix("$share/") {
        Some(rest) => match rest.split_once('/') {
            Some((group, f)) if !group.is_empty() && !group.contains(['+', '#']) => f,
            _ => return false,
        },
        None => filter,
    };
    if filter.is_empty() || filter.contains('\0') || filter.len() > usize::from(u16::MAX) {
        return false;
    }
    let mut levels = filter.split('/').peekable();
    while let Some(level) = levels.next() {
        let ok = match level {
            "#" => levels.peek().is_none(),
            "+" => true,
            _ => !level.contains(['+', '#']),
        };
        if !ok {
            return false;
        }
    }
    true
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
