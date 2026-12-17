//! MQTT 3.1.1 and 5 as a registry protocol: the CONNECT/CONNACK handshake, publish,
//! subscribe and acks over a raw stream (`mqtt`/`mqtts`) or a WebSocket (`ws`/`wss`),
//! without IO. The engine drives it through [`LiveProtocol`].

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod codec;
mod error;
mod state;

use std::time::{Duration, Instant};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use bytes::BytesMut;
use sendrook_model::protocol_api::{
    HandshakeAnswer, LiveProtocol, Protocol, ProtocolError, Row, SetupCx, Step, Transport,
};
use sendrook_model::{
    Auth, Diagnostic, HeaderOrigin, HeaderOriginKind, Request, RequestKind, ResolvedHeader,
    SessionCmd, WireAuth,
};

use error::Error;
use state::{Answer, Connect, MqttMemory, MqttState};

/// How long a CONNECT waits for its CONNACK when the request sets no timeout.
const DEFAULT_CONNACK_WAIT: Duration = Duration::from_secs(20);

/// The MQTT protocol of [`RequestKind::Mqtt`] requests, built with `default()`.
#[derive(Debug, Default)]
pub struct MqttProtocol {}

impl Protocol for MqttProtocol {
    fn kind(&self) -> RequestKind {
        RequestKind::Mqtt
    }

    /// Reconnects unless the request turns it off.
    fn reconnect(&self, request: &Request) -> bool {
        (request.mqtt.as_ref())
            .and_then(|s| s.reconnect)
            .unwrap_or(true)
    }

    fn validate(&self, _request: &Request) -> Result<(), ProtocolError> {
        Ok(())
    }

    fn session(&self, _spec: &Request) -> Box<dyn LiveProtocol> {
        Box::new(MqttSession::default())
    }
}

/// One MQTT session, across its connections.
#[derive(Default)]
struct MqttSession {
    memory: MqttMemory,
    /// The CONNECT of the current connection.
    connect: Option<Connect>,
    /// The CONNACK wait: the request timeout, or 20 s when it sets none.
    wait: Duration,
    /// The connection past its CONNACK.
    state: Option<MqttState>,
}

/// `session.cmd_unsupported` for `cmd`.
fn cmd_unsupported(cmd: &'static str) -> ProtocolError {
    ProtocolError {
        code: "session.cmd_unsupported",
        args: vec![("cmd", cmd.to_owned())],
        message: format!("this session does not support {cmd}"),
        user_fixable: false,
    }
}

impl MqttSession {
    fn connect(&mut self) -> &mut Connect {
        match &mut self.connect {
            Some(connect) => connect,
            None => unreachable!("the engine sets a session up before its handshake"),
        }
    }
}

impl LiveProtocol for MqttSession {
    /// The login: Basic auth as interpolated, else the URL's userinfo. Neither goes out
    /// as HTTP auth, not even in a WebSocket handshake. `ws`/`wss` offer the `mqtt`
    /// subprotocol over a WebSocket, other schemes are a raw stream.
    fn setup(&mut self, cx: SetupCx<'_>) -> Result<Transport, ProtocolError> {
        let SetupCx {
            request,
            auth,
            secrets,
            warnings,
            spec,
        } = cx;
        let is_auth = |h: &ResolvedHeader| h.origin.kind == HeaderOriginKind::Auth;
        let basic = match auth {
            Auth::Basic(_) => (request.headers.iter())
                .filter(|h| is_auth(h) && h.name.eq_ignore_ascii_case("authorization"))
                .find_map(|h| h.value.strip_prefix("Basic "))
                .and_then(|c| STANDARD.decode(c).ok())
                .and_then(|b| String::from_utf8(b).ok())
                .and_then(|s| s.split_once(':').map(|(u, p)| (u.to_owned(), p.to_owned()))),
            _ => None,
        };
        if let Some((_, password)) = &basic {
            secrets.push(password.clone());
        }
        if !matches!(auth, Auth::Inherit | Auth::None | Auth::Basic(_)) {
            let name = serde_json::to_value(auth)
                .ok()
                .and_then(|v| v["type"].as_str().map(str::to_owned))
                .unwrap_or_default();
            warnings.push(
                Diagnostic::new(
                    "mqtt.auth_unsupported",
                    "MQTT logs in with Basic auth only; this auth is not sent",
                )
                .arg("auth", name),
            );
        }
        let mut userinfo = None;
        if let Ok(mut url) = url::Url::parse(&request.url)
            && !url.username().is_empty()
        {
            let password = state::userinfo(url.password().unwrap_or_default());
            userinfo = Some((state::userinfo(url.username()), password.clone()));
            secrets.push(password);
            let _ = url.set_username("");
            let _ = url.set_password(None);
            request.url = url.to_string();
        }
        request.headers.retain(|h| !is_auth(h));
        request.auth = WireAuth::None;
        let mqtt = spec.mqtt.clone().unwrap_or_default();
        let connect = Connect::new(mqtt, self.memory.v311, basic.or(userinfo))?;
        self.connect = Some(connect);
        self.wait = match request.settings.timeout_ms {
            0 => DEFAULT_CONNACK_WAIT,
            ms => Duration::from_millis(ms),
        };
        let ws = ["ws:", "wss:"]
            .iter()
            .any(|s| (request.url.get(..s.len())).is_some_and(|u| u.eq_ignore_ascii_case(s)));
        if !ws {
            return Ok(Transport::Stream);
        }
        let protocol = |h: &ResolvedHeader| h.name.eq_ignore_ascii_case("sec-websocket-protocol");
        request.headers.retain(|h| !protocol(h));
        request.headers.push(ResolvedHeader {
            name: "Sec-WebSocket-Protocol".into(),
            value: "mqtt".into(),
            origin: HeaderOrigin::auto(),
        });
        Ok(Transport::WebSocket)
    }

    /// The CONNECT and its row: a JSON summary, never the bytes (they carry the
    /// password).
    fn handshake(&mut self) -> Result<(Vec<u8>, Row), ProtocolError> {
        let connect = self.connect();
        let bytes = connect.bytes()?;
        let row = connect.row(bytes.len());
        Ok((bytes, row))
    }

    /// The CONNACK: a v5 CONNECT the broker does not support is retried once as 3.1.1,
    /// which the session keeps for later connects; a refusal of the session's first
    /// CONNECT still records its history entry.
    fn on_handshake_bytes(&mut self, buf: &mut Vec<u8>) -> Result<HandshakeAnswer, ProtocolError> {
        let mut read = BytesMut::from(&buf[..]);
        let answer = match state::connack(self.connect(), &mut read) {
            Ok(None) => return Ok(HandshakeAnswer::Pending),
            Ok(Some(answer)) => answer,
            Err(error @ Error::ConnectRefused { .. }) => {
                return Ok(HandshakeAnswer::Refused {
                    error: error.into(),
                    first_keeps_entry: !self.memory.opened,
                });
            }
            Err(e) => return Err(e.into()),
        };
        buf.clear();
        match answer {
            Answer::Unsupported => {
                self.memory.v311 = true;
                let row = self.connect().fall_back()?;
                Ok(HandshakeAnswer::Retry(row))
            }
            Answer::Accepted(accepted) => {
                let accepted = *accepted;
                let mut state = accepted.state;
                state.resume(&mut self.memory);
                self.state = Some(state);
                self.memory.opened = true;
                Ok(HandshakeAnswer::Accepted {
                    sent_body: None,
                    reason: accepted.reason.to_owned(),
                    headers: accepted.properties,
                    subprotocol: Some(self.connect().subprotocol().to_owned()),
                    row: Some(accepted.row),
                })
            }
        }
    }

    fn handshake_wait(&self) -> Option<Duration> {
        Some(self.wait)
    }

    fn handshake_timeout_error(&self, waited: Duration) -> ProtocolError {
        let ms = waited.as_millis() as u64;
        Error::ConnackTimeout { ms }.into()
    }

    fn start(&mut self, now: Instant) -> Step {
        match &mut self.state {
            Some(state) => state.start(now),
            None => Step::default(),
        }
    }

    fn on_bytes(&mut self, data: &[u8], now: Instant) -> Step {
        match &mut self.state {
            Some(state) => state.on_bytes(data, now),
            None => Step::default(),
        }
    }

    fn on_cmd(&mut self, cmd: &SessionCmd, now: Instant) -> Result<Step, ProtocolError> {
        let Some(state) = &mut self.state else {
            return Err(cmd_unsupported(cmd_name(cmd)));
        };
        let step = match cmd {
            SessionCmd::Publish(publish) => state.on_publish(publish, now),
            SessionCmd::Subscribe(subscribe) => state.on_subscribe(subscribe, now),
            SessionCmd::Unsubscribe { filter } => state.on_unsubscribe(filter, now),
            cmd => return Err(cmd_unsupported(cmd_name(cmd))),
        };
        step.map_err(ProtocolError::from)
    }

    /// DISCONNECT, so the broker drops the will.
    fn on_close(&mut self) -> Step {
        match &mut self.state {
            Some(state) => state.on_close(),
            None => Step::default(),
        }
    }

    fn on_tick(&mut self, now: Instant) -> Step {
        match &mut self.state {
            Some(state) => state.on_tick(now),
            None => Step::default(),
        }
    }

    fn deadline(&self) -> Option<Instant> {
        self.state.as_ref().and_then(MqttState::deadline)
    }

    /// The subscriptions, pending publishes and packet ids wait for the next connection.
    fn on_lost(&mut self) -> Vec<Row> {
        if let Some(mut state) = self.state.take() {
            state.keep(&mut self.memory);
        }
        Vec::new()
    }

    /// Publish, subscribe and unsubscribe wait for the session to open again.
    fn refused_while_reconnecting(&self) -> bool {
        true
    }
}

/// The name of `cmd` in `session.cmd_unsupported`.
fn cmd_name(cmd: &SessionCmd) -> &'static str {
    match cmd {
        SessionCmd::Send(_) => "send",
        SessionCmd::Close { .. } => "close",
        SessionCmd::EndStream => "end_stream",
        SessionCmd::Emit(_) => "emit",
        SessionCmd::Publish(_) => "publish",
        SessionCmd::Subscribe(_) => "subscribe",
        SessionCmd::Unsubscribe { .. } => "unsubscribe",
    }
}
