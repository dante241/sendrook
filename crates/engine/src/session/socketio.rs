//! The Socket.IO (Engine.IO 4, Socket.IO protocol 5) client state machine: pure, no IO.

use std::time::{Duration, Instant};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use sendrook_model::{CloseBy, MessageDir, MessageKind, SioEmit};
use serde_json::Value;
use tokio_util::bytes::Bytes;

use super::dialect::error_text;
use crate::EngineError;
use sendrook_model::protocol_api::{DialectEvent, PREVIEW_BYTES, Row, Step, WsOut};

#[cfg(test)]
mod tests;

/// How long an emit waits for its ack before the timeout row.
const SIO_ACK_WAIT: Duration = Duration::from_secs(10);
/// Binary attachments one packet may announce.
const SIO_MAX_ATTACHMENTS: usize = 64;
/// The bytes of all attachments of one packet.
const SIO_MAX_ATTACHMENT_BYTES: u64 = 16 * 1024 * 1024;
/// The emit limit when the open packet names none.
const SIO_DEFAULT_MAX_PAYLOAD: u64 = 1_000_000;
/// The longest `preview` of `sio.packet_invalid`, in characters.
const INVALID_PREVIEW_CHARS: usize = 64;
/// Event names Socket.IO keeps for itself.
const RESERVED: [&str; 6] = [
    "connect",
    "connect_error",
    "disconnect",
    "disconnecting",
    "newListener",
    "removeListener",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    /// Waiting for the open packet `0{…}`.
    Opening,
    /// CONNECT sent, waiting for its answer.
    Connecting,
    Open,
}

/// A binary event or ack waiting for its attachments.
#[derive(Debug)]
struct Binary {
    /// The text packet as received.
    raw: String,
    ack: bool,
    id: Option<u64>,
    data: Value,
    count: usize,
    attachments: Vec<Bytes>,
    bytes: u64,
}

/// The state of one session.
#[derive(Debug)]
pub(crate) struct SioState {
    /// The namespace to CONNECT: `/` or `/<name>`.
    namespace: String,
    /// The interpolated auth payload, a JSON object; `None` when empty.
    auth: Option<String>,
    /// How long to wait for the open packet and the CONNECT answer.
    connect_wait: Duration,
    phase: Phase,
    /// When the open packet or the CONNECT answer is overdue.
    connect_due: Option<Instant>,
    /// `pingInterval + pingTimeout` of the open packet.
    ping_wait: Duration,
    /// When the server's next ping is overdue.
    ping_due: Option<Instant>,
    max_payload: u64,
    /// The id of the next emit asking for an ack.
    next_ack: u64,
    /// Acks awaited: id and when the wait ends.
    acks: Vec<(u64, Instant)>,
    binary: Option<Binary>,
}

impl SioState {
    /// A session about to start; the arguments are the fields of the same name.
    pub(crate) fn new(namespace: String, auth: Option<String>, connect_wait: Duration) -> Self {
        SioState {
            namespace,
            auth,
            connect_wait,
            phase: Phase::Opening,
            connect_due: None,
            ping_wait: Duration::ZERO,
            ping_due: None,
            max_payload: SIO_DEFAULT_MAX_PAYLOAD,
            next_ack: 1,
            acks: Vec::new(),
            binary: None,
        }
    }

    /// After the WebSocket opened.
    pub(crate) fn start(&mut self, now: Instant) -> Step {
        self.connect_due = Some(now + self.connect_wait);
        Step::default()
    }

    pub(crate) fn on_text(&mut self, text: &str, now: Instant) -> Step {
        if self.phase == Phase::Opening {
            return self.on_open(text, now);
        }
        if self.binary.is_some() {
            return invalid(text);
        }
        match text.as_bytes().first() {
            Some(b'2') if text.len() == 1 => {
                self.ping_due = now.checked_add(self.ping_wait);
                let mut step = Step {
                    out: vec![WsOut::Text("3".into())],
                    ..Step::default()
                };
                if self.phase == Phase::Open {
                    step.rows = vec![
                        row(MessageDir::Received, MessageKind::Ping, "2", "2"),
                        row(MessageDir::Sent, MessageKind::Pong, "3", "3"),
                    ];
                }
                step
            }
            Some(b'3' | b'6') if text.len() == 1 => Step::default(),
            Some(b'1') if text.len() == 1 => Step {
                rows: vec![text_row(MessageDir::Received, text)],
                event: Some(DialectEvent::End {
                    by: CloseBy::Server,
                    reconnect: true,
                }),
                ..Step::default()
            },
            Some(b'4') => self.on_packet(text),
            _ => invalid(text),
        }
    }

    /// The open packet `0{sid, pingInterval, pingTimeout, maxPayload?}`; CONNECT follows.
    fn on_open(&mut self, text: &str, now: Instant) -> Step {
        let open = (text.strip_prefix('0'))
            .and_then(|json| serde_json::from_str::<Value>(json).ok())
            .filter(|v| v["sid"].is_string());
        let Some((open, interval, timeout)) = open.and_then(|v| {
            let interval = v["pingInterval"].as_u64()?;
            let timeout = v["pingTimeout"].as_u64()?;
            Some((v, interval, timeout))
        }) else {
            return end(EngineError::SioOpenInvalid, false);
        };
        self.max_payload = open["maxPayload"]
            .as_u64()
            .unwrap_or(SIO_DEFAULT_MAX_PAYLOAD);
        self.ping_wait = Duration::from_millis(interval.saturating_add(timeout));
        // Beyond the clock's range: never overdue.
        self.ping_due = now.checked_add(self.ping_wait);
        self.phase = Phase::Connecting;
        let connect = format!("40{}{}", self.prefix(), self.auth.as_deref().unwrap_or(""));
        Step {
            rows: vec![
                text_row(MessageDir::Received, text),
                text_row(MessageDir::Sent, &connect),
            ],
            out: vec![WsOut::Text(connect)],
            event: None,
        }
    }

    /// An Engine.IO message: one Socket.IO packet.
    fn on_packet(&mut self, text: &str) -> Step {
        let Some(packet) = parse(&text[1..]) else {
            return invalid(text);
        };
        if packet.namespace != self.namespace {
            return Step::default();
        }
        match (packet.kind, self.phase) {
            (b'0', Phase::Connecting) => {
                let Some(sid) = (packet.data.as_ref())
                    .and_then(|d| d["sid"].as_str())
                    .map(str::to_owned)
                else {
                    return invalid(text);
                };
                self.phase = Phase::Open;
                self.connect_due = None;
                let open = Row {
                    event: Some(self.namespace.clone()),
                    ..row(MessageDir::Info, MessageKind::Open, &sid, &sid)
                };
                Step {
                    rows: vec![text_row(MessageDir::Received, text), open],
                    event: Some(DialectEvent::Open { sid: Some(sid) }),
                    ..Step::default()
                }
            }
            (b'4', Phase::Connecting) => {
                let data = packet.data.unwrap_or(Value::Null);
                let message = match &data {
                    Value::String(s) => error_text(s),
                    _ => error_text(data["message"].as_str().unwrap_or_default()),
                };
                Step {
                    rows: vec![text_row(MessageDir::Received, text)],
                    ..end(EngineError::SioConnectError { message }, false)
                }
            }
            (b'1', Phase::Open) => Step {
                rows: vec![text_row(MessageDir::Received, text)],
                event: Some(DialectEvent::End {
                    by: CloseBy::Server,
                    reconnect: false,
                }),
                ..Step::default()
            },
            (b'2' | b'3', Phase::Open) => {
                let ack = packet.kind == b'3';
                match packet.data {
                    Some(data @ Value::Array(_)) => {
                        self.received(text.to_owned(), ack, packet.id, data, 0)
                    }
                    _ => invalid(text),
                }
            }
            (b'5' | b'6', Phase::Open) => {
                let (Some(count), Some(data @ Value::Array(_))) = (packet.attachments, packet.data)
                else {
                    return invalid(text);
                };
                if count > SIO_MAX_ATTACHMENTS {
                    return invalid(text);
                }
                let binary = Binary {
                    raw: text.to_owned(),
                    ack: packet.kind == b'6',
                    id: packet.id,
                    data,
                    count,
                    attachments: Vec::new(),
                    bytes: 0,
                };
                self.attached(binary)
            }
            _ => invalid(text),
        }
    }

    pub(crate) fn on_binary(&mut self, data: &Bytes, _now: Instant) -> Step {
        let Some(mut binary) = self.binary.take() else {
            return invalid("");
        };
        binary.bytes += data.len() as u64;
        if binary.bytes > SIO_MAX_ATTACHMENT_BYTES {
            let e = EngineError::WsMessageTooLarge {
                bytes: binary.bytes,
                max: SIO_MAX_ATTACHMENT_BYTES,
            };
            return end(e, false);
        }
        binary.attachments.push(data.clone());
        self.attached(binary)
    }

    /// A binary packet: logged once every attachment arrived, else kept.
    fn attached(&mut self, mut binary: Binary) -> Step {
        if binary.attachments.len() < binary.count {
            self.binary = Some(binary);
            return Step::default();
        }
        if !inline(&mut binary.data, &binary.attachments) {
            return invalid(&binary.raw);
        }
        let (raw, ack, id) = (binary.raw, binary.ack, binary.id);
        self.received(raw, ack, id, binary.data, binary.bytes)
    }

    /// The row of an event or ack with its args `data` (a JSON array) and `attached`
    /// bytes of binary attachments.
    fn received(
        &mut self,
        raw: String,
        ack: bool,
        id: Option<u64>,
        data: Value,
        attached: u64,
    ) -> Step {
        let Value::Array(mut args) = data else {
            return invalid(&raw);
        };
        let (kind, event) = match ack {
            true => {
                let Some(id) = id else {
                    return invalid(&raw);
                };
                self.acks.retain(|(a, _)| *a != id);
                (MessageKind::Ack, None)
            }
            false => match args.first() {
                Some(Value::String(name)) => {
                    let name = name.clone();
                    args.remove(0);
                    (MessageKind::Event, Some(name))
                }
                _ => return invalid(&raw),
            },
        };
        let preview = Value::Array(args).to_string();
        let row = Row {
            event,
            ack_id: id,
            size: raw.len() as u64 + attached,
            ..row(MessageDir::Received, kind, &preview, &raw)
        };
        Step {
            rows: vec![row],
            ..Step::default()
        }
    }

    pub(crate) fn on_emit(&mut self, emit: &SioEmit, now: Instant) -> Result<Step, EngineError> {
        if self.phase != Phase::Open {
            return Err(EngineError::SessionNotOpen);
        }
        let reason = match emit.event.as_str() {
            "" => Some("empty"),
            e if RESERVED.contains(&e) => Some("reserved"),
            _ => None,
        };
        if let Some(reason) = reason {
            return Err(EngineError::SioEmitInvalid { reason });
        }
        let args = match emit.args.trim() {
            "" => "[]",
            a => a,
        };
        if !matches!(serde_json::from_str(args), Ok(Value::Array(_))) {
            return Err(EngineError::SioEmitInvalid {
                reason: "not_array",
            });
        }
        let name = Value::from(emit.event.as_str()).to_string();
        // The args as typed, after the name.
        let inner = args[1..args.len() - 1].trim();
        let array = match inner {
            "" => format!("[{name}]"),
            inner => format!("[{name},{inner}]"),
        };
        let id = emit.ack.then_some(self.next_ack);
        let id_text = id.map(|i| i.to_string()).unwrap_or_default();
        let frame = format!("42{}{id_text}{array}", self.prefix());
        let bytes = frame.len() as u64;
        if bytes > self.max_payload {
            let max = self.max_payload;
            return Err(EngineError::SioPayloadTooLarge { bytes, max });
        }
        if let Some(id) = id {
            self.next_ack += 1;
            self.acks.push((id, now + SIO_ACK_WAIT));
        }
        let row = Row {
            event: Some(emit.event.clone()),
            ack_id: id,
            ..row(MessageDir::Sent, MessageKind::Event, args, &frame)
        };
        Ok(Step {
            out: vec![WsOut::Text(frame)],
            rows: vec![row],
            event: None,
        })
    }

    /// The user closes: DISCONNECT the namespace when it was joined.
    pub(crate) fn on_close(&mut self) -> Step {
        if self.phase != Phase::Open {
            return Step::default();
        }
        let disconnect = format!("41{}", self.prefix());
        Step {
            rows: vec![text_row(MessageDir::Sent, &disconnect)],
            out: vec![WsOut::Text(disconnect)],
            event: None,
        }
    }

    /// At [`Self::deadline`].
    pub(crate) fn on_tick(&mut self, now: Instant) -> Step {
        if self.connect_due.is_some_and(|at| at <= now) {
            let ms = self.connect_wait.as_millis() as u64;
            return end(EngineError::SioConnectTimeout { ms }, true);
        }
        if self.ping_due.is_some_and(|at| at <= now) {
            let ms = self.ping_wait.as_millis() as u64;
            return end(EngineError::SioPingTimeout { ms }, true);
        }
        let mut step = Step::default();
        self.acks.retain(|&(id, at)| {
            if at > now {
                return true;
            }
            step.rows.push(ack_timeout(id));
            false
        });
        step
    }

    /// The connection was lost: a timeout row for each ack still awaited.
    pub(crate) fn on_lost(&mut self) -> Vec<Row> {
        self.acks.drain(..).map(|(id, _)| ack_timeout(id)).collect()
    }

    /// When `on_tick` is next due.
    pub(crate) fn deadline(&self) -> Option<Instant> {
        let acks = self.acks.iter().map(|(_, at)| *at);
        (self.connect_due.into_iter())
            .chain(self.ping_due)
            .chain(acks)
            .min()
    }

    /// `""` for the main namespace, `"/<name>,"` otherwise.
    fn prefix(&self) -> String {
        match self.namespace.as_str() {
            "/" => String::new(),
            ns => format!("{ns},"),
        }
    }
}

/// One Socket.IO packet: `<type>[<attachments>-][/<ns>,][<id>][<json>]`.
#[derive(Debug, PartialEq)]
struct Packet {
    kind: u8,
    attachments: Option<usize>,
    namespace: String,
    id: Option<u64>,
    data: Option<Value>,
}

fn parse(packet: &str) -> Option<Packet> {
    let kind = *packet
        .as_bytes()
        .first()
        .filter(|k| (b'0'..=b'6').contains(k))?;
    let mut rest = &packet[1..];
    let mut attachments = None;
    if matches!(kind, b'5' | b'6') {
        let dash = rest.find('-')?;
        attachments = Some(rest[..dash].parse().ok()?);
        rest = &rest[dash + 1..];
    }
    let mut namespace = "/".to_owned();
    if rest.starts_with('/') {
        let end = rest.find(',').unwrap_or(rest.len());
        namespace = rest[..end].to_owned();
        rest = rest.get(end + 1..).unwrap_or("");
    }
    let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
    let id = match digits {
        0 => None,
        _ => Some(rest[..digits].parse().ok()?),
    };
    rest = &rest[digits..];
    let data = match rest {
        "" => None,
        json => Some(serde_json::from_str(json).ok()?),
    };
    Some(Packet {
        kind,
        attachments,
        namespace,
        id,
        data,
    })
}

/// Replaces each `{"_placeholder": true, "num": n}` with attachment `n` as
/// `{"_binary": {"size", "base64"}}`, the base64 of no more leading bytes than a
/// preview shows; false when `n` names no attachment.
fn inline(value: &mut Value, attachments: &[Bytes]) -> bool {
    match value {
        Value::Array(items) => items.iter_mut().all(|v| inline(v, attachments)),
        Value::Object(map) if map.get("_placeholder") == Some(&Value::Bool(true)) => {
            let Some(data) = (map.get("num"))
                .and_then(Value::as_u64)
                .and_then(|n| attachments.get(n as usize))
            else {
                return false;
            };
            let shown = &data[..data.len().min(PREVIEW_BYTES / 4 * 3)];
            *value = serde_json::json!({
                "_binary": { "size": data.len(), "base64": STANDARD.encode(shown) }
            });
            true
        }
        Value::Object(map) => map.values_mut().all(|v| inline(v, attachments)),
        _ => true,
    }
}

fn row(dir: MessageDir, kind: MessageKind, preview: &str, raw: &str) -> Row {
    Row {
        dir,
        kind,
        preview: preview.to_owned(),
        raw: raw.to_owned(),
        size: raw.len() as u64,
        event: None,
        ack_id: None,
        op_id: None,
        binary: false,
        topic: None,
        qos: None,
        retain: None,
        packet_id: None,
    }
}

/// A protocol frame logged as it is.
fn text_row(dir: MessageDir, frame: &str) -> Row {
    row(dir, MessageKind::Text, frame, frame)
}

/// The info row of an ack that will not come.
fn ack_timeout(id: u64) -> Row {
    Row {
        event: Some("sio.ack_timeout".into()),
        ack_id: Some(id),
        ..row(MessageDir::Info, MessageKind::Ack, "", "")
    }
}

/// The session ends with `e`.
fn end(e: EngineError, reconnect: bool) -> Step {
    Step {
        event: Some(DialectEvent::End {
            by: CloseBy::Error {
                error: super::info(&e),
            },
            reconnect,
        }),
        ..Step::default()
    }
}

/// A packet that does not parse: the session ends without reconnecting.
fn invalid(text: &str) -> Step {
    let preview = text.chars().take(INVALID_PREVIEW_CHARS).collect();
    end(EngineError::SioPacketInvalid { preview }, false)
}
