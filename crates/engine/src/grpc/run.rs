//! A started gRPC call: the live session driver and the one-shot call.

use std::time::Instant;

use prost_reflect::MethodDescriptor;
use sendrook_grpc::call::{self, CallEvent, CallHandle};
use sendrook_grpc::json;
use sendrook_http::HttpError;
use sendrook_model::{
    CloseBy, Diagnostic, ErrorInfo, GrpcStatus, HttpVersion, MessageDir, MessageKind, Response,
    ResponseBody, SentRequest, SessionCmd, SessionEvent, SessionHandshake, SessionMessage, Size,
    Timing, TlsInfo,
};
use tokio::sync::mpsc;
use tokio_util::bytes::Bytes;
use tokio_util::sync::CancellationToken;

use super::{GrpcReply, Ready};
use crate::console::Finish;
use crate::console_redact::{self, Secrets};
use crate::history::Seen;
use crate::send::Prepared;
use crate::session::Cmd;
use crate::session::history::{Entry, Head};
use crate::{Engine, EngineError};
use sendrook_model::protocol_api::PREVIEW_BYTES;

fn info(e: &EngineError) -> ErrorInfo {
    ErrorInfo {
        code: e.code().into(),
        message: e.to_string(),
        detail: e.args(),
    }
}

/// `text` cut to at most `max` bytes on a character boundary.
fn cut(text: &str, max: usize) -> &str {
    let mut end = text.len().min(max);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

/// The history line of the final status, sensitive trailers masked as response
/// headers are.
fn status_line(s: &GrpcStatus) -> String {
    let (trailers, _) = console_redact::headers(&s.trailers, &mut Secrets::default());
    let mut line = serde_json::json!({
        "status": s.code,
        "name": s.name,
        "trailers": trailers,
    });
    if !s.message.is_empty() {
        line["message"] = s.message.clone().into();
    }
    line.to_string()
}

/// A started call until its response headers arrive: what its handshake, console entry
/// and history entry are made of then.
struct Opening {
    p: Prepared,
    sent: SentRequest,
    warnings: Vec<Diagnostic>,
    timing: Timing,
    tls: Option<TlsInfo>,
}

impl Opening {
    /// The response head (HTTP status and reason, `headers`) arrived: ends the console
    /// entry, makes the handshake and the history entry (when the call records one).
    fn open(
        self,
        engine: &Engine,
        (status, reason): (u16, String),
        headers: Vec<(String, String)>,
    ) -> (SessionHandshake, Option<Entry>) {
        let Opening {
            mut p,
            sent,
            warnings,
            timing,
            tls,
        } = self;
        let response = Response {
            status,
            reason: reason.clone(),
            version: HttpVersion::Http2,
            url: sent.url.clone(),
            headers,
            body: ResponseBody::Memory(Vec::new()),
            encoding: None,
            size: Size::default(),
            timing: timing.clone(),
            redirects: Vec::new(),
            tls: tls.clone(),
            wire_body: None,
        };
        let sending = p.take_sending();
        let seen = Seen::of(&p.rec);
        let keep = (sending.as_ref()).map_or(0, |s| s.body_bytes(p.rec.secrets()));
        let finish = Finish::Completed {
            sent: &sent,
            response: &response,
            prefix: &[],
        };
        engine.shared.console.finish(p.rec, finish);
        let entry = sending.map(|sending| {
            let head = Head {
                sent: sent.clone(),
                status,
                reason: reason.clone(),
                version: HttpVersion::Http2,
                headers: response.headers.clone(),
                timing: timing.clone(),
                warnings: warnings.clone(),
            };
            Entry::new(sending, seen, keep, head)
        });
        let handshake = SessionHandshake {
            sent,
            status,
            reason,
            headers: response.headers,
            timing,
            tls,
            subprotocol: None,
            warnings,
            at_unix_us: crate::session::unix_us(),
        };
        (handshake, entry)
    }

    /// The call ended before any response header: failed with `e`, or cancelled.
    fn fail(self, engine: &Engine, e: Option<&EngineError>) {
        let console = &engine.shared.console;
        match e {
            Some(e) => console.finish(self.p.rec, Finish::Failed(e)),
            None => console.finish(self.p.rec, Finish::Cancelled),
        }
    }
}

/// Starts the call of `ready`; its request stream takes messages at once. Fails, ending
/// the console entry, only on invalid metadata.
fn start(
    engine: &Engine,
    ready: Ready,
    cancel: CancellationToken,
) -> Result<(CallHandle, MethodDescriptor, Opening), EngineError> {
    let Ready {
        p,
        channel,
        method,
        first,
        metadata,
        deadline,
        sent,
        warnings,
        timing,
        tls,
    } = ready;
    let opening = Opening {
        p,
        sent,
        warnings,
        timing,
        tls,
    };
    match call::start(channel, method.clone(), metadata, first, deadline, cancel) {
        Ok(call) => Ok((call, method, opening)),
        Err(e) => {
            let e = EngineError::from(e);
            opening.fail(engine, Some(&e));
            Err(e)
        }
    }
}

/// Runs the call of `ready` to its final status, sending only its first message.
pub(super) async fn once(
    engine: &Engine,
    ready: Ready,
    cancel: CancellationToken,
    started: Instant,
) -> Result<GrpcReply, EngineError> {
    let (call, _, opening) = start(engine, ready, cancel.clone())?;
    // The request body yields the first message (if any) before reading `input`, so
    // dropping `input` now half-closes the stream right after that message.
    let CallHandle {
        mut events, input, ..
    } = call;
    drop(input);
    let mut opening = Some(opening);
    let mut handshake = None;
    let mut messages = Vec::new();
    let status = loop {
        let event = tokio::select! {
            biased;
            () = cancel.cancelled() => None,
            event = events.recv() => event,
        };
        match event {
            Some(CallEvent::Headers {
                status,
                reason,
                headers,
            }) => {
                if let Some(o) = opening.take() {
                    handshake = Some(o.open(engine, (status, reason), headers).0);
                }
            }
            Some(CallEvent::Message { json, .. }) => messages.push(json),
            Some(CallEvent::Status(status)) => break status,
            Some(CallEvent::Failed(e)) => {
                let e = EngineError::from(e);
                if let Some(o) = opening {
                    o.fail(engine, Some(&e));
                }
                return Err(e);
            }
            None => {
                if let Some(o) = opening {
                    o.fail(engine, None);
                }
                return Err(EngineError::from(HttpError::Cancelled));
            }
        }
    };
    // Ended before any header (the deadline): the handshake has none.
    let handshake = match (handshake, opening) {
        (Some(handshake), _) => handshake,
        (None, Some(o)) => o.open(engine, (200, String::from("OK")), Vec::new()).0,
        (None, None) => unreachable!("a call opens exactly once"),
    };
    Ok(GrpcReply {
        handshake,
        messages,
        status,
        elapsed_ms: started.elapsed().as_millis() as u64,
    })
}

/// One live gRPC call, driven on the engine's runtime.
pub(super) struct Session {
    pub(super) engine: Engine,
    pub(super) tab: String,
    pub(super) generation: u64,
    pub(super) events: mpsc::Sender<SessionEvent>,
    pub(super) stop: CancellationToken,
}

/// The history side of a running call: the entry once the call opened, before that
/// the messages logged so far, which it gets when it opens.
struct Record {
    entry: Option<Entry>,
    early: Vec<(SessionMessage, Bytes)>,
}

impl Record {
    fn push(&mut self, m: &SessionMessage, data: &Bytes) {
        match &mut self.entry {
            Some(entry) => entry.push(m, false, data),
            None => self.early.push((m.clone(), data.clone())),
        }
    }

    fn opened(&mut self, entry: Option<Entry>) {
        self.entry = entry;
        let early = std::mem::take(&mut self.early);
        if let Some(entry) = &mut self.entry {
            for (m, data) in &early {
                entry.push(m, false, data);
            }
        }
    }
}

impl Session {
    async fn emit(&self, e: SessionEvent) {
        // Full channel: wait (backpressure to the stream); a gone listener drops events.
        let _ = self.events.send(e).await;
    }

    /// Logs a data message, adds it to the history record and emits it; nothing once
    /// the tab is no longer this session's.
    async fn log(&self, dir: MessageDir, text: String, size: u64, record: &mut Record) {
        let data = Bytes::from(text);
        let registry = &self.engine.live_sessions;
        let Some((seq, at_unix_us)) = registry.log(&self.tab, self.generation, false, &data) else {
            return;
        };
        let preview = cut(&String::from_utf8_lossy(&data), PREVIEW_BYTES).to_owned();
        let m = SessionMessage {
            seq,
            dir,
            at_unix_us,
            kind: MessageKind::Data,
            preview,
            size,
            sse_event: None,
            sse_id: None,
            rpc: None,
            event: None,
            ack_id: None,
            op_id: None,
            topic: None,
            qos: None,
            retain: None,
            packet_id: None,
        };
        record.push(&m, &data);
        self.emit(SessionEvent::Message(m)).await;
    }

    /// Emits `Open` once the response `headers` arrived.
    async fn open(
        &self,
        opening: &mut Option<Opening>,
        head: (u16, String),
        headers: Vec<(String, String)>,
        record: &mut Record,
    ) {
        if let Some(o) = opening.take() {
            let (handshake, entry) = o.open(&self.engine, head, headers);
            record.opened(entry);
            self.emit(SessionEvent::Open { handshake }).await;
        }
    }

    pub(super) async fn drive(self, ready: Ready, mut cmds: mpsc::Receiver<Cmd>) {
        // Resets the call's stream once the session is over.
        let call_stop = self.stop.child_token();
        let mut record = Record {
            entry: None,
            early: Vec::new(),
        };
        let (code, by) = match start(&self.engine, ready, call_stop.clone()) {
            Err(e) => (None, CloseBy::Error { error: info(&e) }),
            Ok((call, method, opening)) => {
                let pumped = self.pump(call, &method, opening, &mut record, &mut cmds);
                pumped.await
            }
        };
        call_stop.cancel();
        self.engine
            .live_sessions
            .release(&self.tab, self.generation);
        if let Some(entry) = record.entry {
            entry.record(&self.engine.handle);
        }
        let reason = None;
        self.emit(SessionEvent::Closed { code, reason, by }).await;
    }

    /// Sends and receives until the final status, a failure or the session closes.
    async fn pump(
        &self,
        call: CallHandle,
        method: &MethodDescriptor,
        opening: Opening,
        record: &mut Record,
        cmds: &mut mpsc::Receiver<Cmd>,
    ) -> (Option<u16>, CloseBy) {
        let CallHandle {
            mut events,
            mut input,
        } = call;
        let mut opening = Some(opening);
        let end = loop {
            tokio::select! {
                biased;
                () = self.stop.cancelled() => break (None, CloseBy::Cancelled),
                cmd = cmds.recv() => match cmd {
                    None => break (None, CloseBy::Cancelled),
                    Some((SessionCmd::Send(m), reply)) => {
                        let Some(requests) = &input else {
                            let _ = reply.send(Err(EngineError::SessionReceiveOnly));
                            continue;
                        };
                        let message = match json::to_message(method.input(), &m.text) {
                            Ok(message) => message,
                            Err(e) => {
                                let _ = reply.send(Err(EngineError::from(e)));
                                continue;
                            }
                        };
                        if requests.send(message).await.is_err() {
                            let _ = reply.send(Err(EngineError::SessionNotOpen));
                            continue;
                        }
                        let size = m.text.len() as u64;
                        self.log(MessageDir::Sent, m.text, size, record).await;
                        let _ = reply.send(Ok(()));
                    }
                    Some((SessionCmd::EndStream, reply)) => {
                        // Dropping the request stream half-closes it; again, nothing.
                        input = None;
                        let _ = reply.send(Ok(()));
                    }
                    Some((SessionCmd::Close { .. }, reply)) => {
                        let _ = reply.send(Ok(()));
                        break (None, CloseBy::Client);
                    }
                    Some((SessionCmd::Emit(_), reply)) => {
                        let e = EngineError::SessionCmdUnsupported { cmd: "emit" };
                        let _ = reply.send(Err(e));
                    }
                    Some((SessionCmd::Publish(_), reply)) => {
                        let e = EngineError::SessionCmdUnsupported { cmd: "publish" };
                        let _ = reply.send(Err(e));
                    }
                    Some((SessionCmd::Subscribe(_), reply)) => {
                        let e = EngineError::SessionCmdUnsupported { cmd: "subscribe" };
                        let _ = reply.send(Err(e));
                    }
                    Some((SessionCmd::Unsubscribe { .. }, reply)) => {
                        let e = EngineError::SessionCmdUnsupported { cmd: "unsubscribe" };
                        let _ = reply.send(Err(e));
                    }
                },
                event = events.recv() => match event {
                    Some(CallEvent::Headers { status, reason, headers }) => {
                        self.open(&mut opening, (status, reason), headers, record).await;
                    }
                    Some(CallEvent::Message { json, size }) => {
                        self.log(MessageDir::Received, json, size, record).await;
                    }
                    Some(CallEvent::Status(status)) => {
                        // Ended before any header (the deadline): the handshake has none.
                        let ok = (200, String::from("OK"));
                        self.open(&mut opening, ok, Vec::new(), record).await;
                        if let Some(entry) = &mut record.entry {
                            entry.push_line(&status_line(&status));
                        }
                        let code = u16::try_from(status.code).ok();
                        self.emit(SessionEvent::Status(status)).await;
                        break (code, CloseBy::Server);
                    }
                    Some(CallEvent::Failed(e)) => {
                        let e = EngineError::from(e);
                        if let Some(o) = opening.take() {
                            o.fail(&self.engine, Some(&e));
                        }
                        break (None, CloseBy::Error { error: info(&e) });
                    }
                    None => break (None, CloseBy::Server),
                },
            }
        };
        // Closed or cancelled before any header.
        if let Some(o) = opening {
            o.fail(&self.engine, None);
        }
        end
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sensitive_trailers_are_masked_in_the_status_line() {
        let status = GrpcStatus {
            code: 0,
            name: "OK".into(),
            message: String::new(),
            trailers: vec![
                ("x-api-key".into(), "tr-4417".into()),
                ("authorization".into(), "Bearer tr-9932".into()),
                ("x-region".into(), "eu".into()),
            ],
            details_json: None,
            at_unix_us: 0,
        };
        let line: serde_json::Value = serde_json::from_str(&status_line(&status)).unwrap();
        assert_eq!(
            line["trailers"],
            serde_json::json!([
                ["x-api-key", "***"],
                ["authorization", "***"],
                ["x-region", "eu"]
            ])
        );
    }
}
