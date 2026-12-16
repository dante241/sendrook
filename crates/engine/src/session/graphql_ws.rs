//! The graphql-ws (graphql-transport-ws and legacy graphql-ws) client state machine: pure, no IO.

use std::time::{Duration, Instant};

use sendrook_model::{CloseBy, MessageDir, MessageKind};
use serde_json::Value;

use super::dialect::error_text;
use super::info;
use crate::EngineError;
use sendrook_model::protocol_api::{DialectEvent, Row, Step, WsOut};

#[cfg(test)]
mod tests;

/// How long the server has to answer `connection_init` with `connection_ack`.
pub(crate) const GQL_ACK_WAIT: Duration = Duration::from_secs(10);

/// The id of the session's one operation.
const OP_ID: &str = "1";

/// The state of one session.
#[derive(Debug, Default)]
pub(crate) struct GqlState {
    /// The server agreed to `graphql-ws` (subscriptions-transport-ws).
    legacy: bool,
    /// The interpolated init payload, a JSON object; `None` when empty.
    init_payload: Option<String>,
    /// The operation: JSON `{query, variables?, operationName?}`.
    payload: String,
    /// When `connection_ack` is due, while it is awaited.
    ack_due: Option<Instant>,
    /// The operation was sent and not yet stopped.
    subscribed: bool,
}

impl GqlState {
    /// A session about to start; the arguments are the fields of the same name.
    pub(crate) fn new(legacy: bool, init_payload: Option<String>, payload: String) -> Self {
        GqlState {
            legacy,
            init_payload,
            payload,
            ..GqlState::default()
        }
    }

    /// After the WebSocket opened: `connection_init`, then the wait for its ack.
    pub(crate) fn start(&mut self, now: Instant) -> Step {
        let frame = match &self.init_payload {
            // Checked to be a JSON object before the network.
            Some(payload) => format!(r#"{{"type":"connection_init","payload":{payload}}}"#),
            None => r#"{"type":"connection_init"}"#.to_owned(),
        };
        self.ack_due = Some(now + GQL_ACK_WAIT);
        let mut step = Step::default();
        send(&mut step, frame, MessageKind::Text, "connection_init", None);
        step
    }

    pub(crate) fn on_text(&mut self, text: &str, now: Instant) -> Step {
        let _ = now;
        let mut step = Step::default();
        let frame: Value = serde_json::from_str(text).unwrap_or_default();
        let kind = frame["type"].as_str().unwrap_or_default();
        let op_id = frame["id"].as_str().map(str::to_owned);
        let mut row = Row {
            dir: MessageDir::Received,
            kind: MessageKind::Text,
            preview: text.to_owned(),
            raw: text.to_owned(),
            size: text.len() as u64,
            event: Some(kind.to_owned()).filter(|k| !k.is_empty()),
            ack_id: None,
            op_id,
            binary: false,
            topic: None,
            qos: None,
            retain: None,
            packet_id: None,
        };
        match kind {
            "next" | "data" => {
                row.kind = MessageKind::Data;
                row.preview = frame["payload"].to_string();
            }
            "ping" | "ka" => row.kind = MessageKind::Ping,
            "pong" => row.kind = MessageKind::Pong,
            _ => {}
        }
        step.rows.push(row);
        match kind {
            "connection_ack" if self.ack_due.take().is_some() => {
                let verb = if self.legacy { "start" } else { "subscribe" };
                let frame = format!(
                    r#"{{"id":"{OP_ID}","type":"{verb}","payload":{}}}"#,
                    self.payload
                );
                send(&mut step, frame, MessageKind::Text, verb, Some(OP_ID));
                self.subscribed = true;
                step.event = Some(DialectEvent::Open { sid: None });
            }
            "ping" if !self.legacy => {
                let pong = r#"{"type":"pong"}"#.to_owned();
                send(&mut step, pong, MessageKind::Pong, "pong", None);
            }
            "complete" => self.end(&mut step, CloseBy::Server),
            "error" | "connection_error" => {
                let error = EngineError::GraphqlSubscriptionError {
                    message: error_text(&message(&frame["payload"])),
                };
                self.end(
                    &mut step,
                    CloseBy::Error {
                        error: info(&error),
                    },
                );
            }
            _ => {}
        }
        step
    }

    /// graphql-ws speaks text only: binary frames are ignored.
    pub(crate) fn on_binary(&mut self, data: &[u8], now: Instant) -> Step {
        let _ = (data, now);
        Step::default()
    }

    /// The user closes the session: `complete` (legacy: `stop`) for a running
    /// operation; the session writes the close frame (1000 by default).
    pub(crate) fn on_close(&mut self) -> Step {
        self.ack_due = None;
        let mut step = Step::default();
        if std::mem::take(&mut self.subscribed) {
            let verb = if self.legacy { "stop" } else { "complete" };
            let frame = format!(r#"{{"id":"{OP_ID}","type":"{verb}"}}"#);
            send(&mut step, frame, MessageKind::Text, verb, Some(OP_ID));
        }
        step
    }

    /// At [`Self::deadline`]: no `connection_ack` in time.
    pub(crate) fn on_tick(&mut self, now: Instant) -> Step {
        let mut step = Step::default();
        if self.ack_due.is_some_and(|due| due <= now) {
            self.ack_due = None;
            let error = EngineError::GraphqlAckTimeout {
                ms: GQL_ACK_WAIT.as_millis() as u64,
            };
            self.end(
                &mut step,
                CloseBy::Error {
                    error: info(&error),
                },
            );
        }
        step
    }

    /// When `on_tick` is next due.
    pub(crate) fn deadline(&self) -> Option<Instant> {
        self.ack_due
    }

    /// The protocol ended the session: close 1000, never reconnect.
    fn end(&mut self, step: &mut Step, by: CloseBy) {
        self.subscribed = false;
        step.out.push(WsOut::Close(1000, String::new()));
        step.event = Some(DialectEvent::End {
            by,
            reconnect: false,
        });
    }
}

/// Writes `frame` and logs it as a sent `kind` row of type `event`.
fn send(step: &mut Step, frame: String, kind: MessageKind, event: &str, op_id: Option<&str>) {
    step.rows.push(Row {
        dir: MessageDir::Sent,
        kind,
        preview: frame.clone(),
        raw: frame.clone(),
        size: frame.len() as u64,
        event: Some(event.to_owned()),
        ack_id: None,
        op_id: op_id.map(str::to_owned),
        binary: false,
        topic: None,
        qos: None,
        retain: None,
        packet_id: None,
    });
    step.out.push(WsOut::Text(frame));
}

/// The message of an error payload: `{message}` (legacy), `[{message}, …]` (modern,
/// joined by `; `), a string, or else the payload as JSON.
fn message(payload: &Value) -> String {
    match payload {
        Value::String(s) => s.clone(),
        Value::Object(o) => match o.get("message") {
            Some(Value::String(m)) => m.clone(),
            _ => payload.to_string(),
        },
        Value::Array(errors) if !errors.is_empty() => {
            (errors.iter()).map(message).collect::<Vec<_>>().join("; ")
        }
        _ => payload.to_string(),
    }
}
