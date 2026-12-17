//! Streamable HTTP transport over `sendrook-http`.
//!
//! Every message is one `POST` of the base request; the answer is JSON or an event
//! stream, read on its own task so later messages (answers to server requests, cancel
//! notifications) go out while a stream is still open.

use std::sync::{Arc, Mutex};

use sendrook_http::sse::{Parser, SseEvent};
use sendrook_http::{SendOptions, Streamed, send_streaming};
use sendrook_model::{
    HeaderOrigin, McpEra, RawLang, ResolvedBody, ResolvedHeader, ResolvedRequest,
};
use serde_json::Value;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use crate::client::VERSION_KEY;
use crate::error::McpError;
use crate::transport::{Incoming, MAX_MESSAGE_BYTES, Transport};

/// Messages received but not yet taken by the client.
const INCOMING: usize = 256;

/// Streamable HTTP at the URL of a base request: every message one `POST`.
pub struct HttpTransport {
    base: ResolvedRequest,
    opts: SendOptions,
    incoming: mpsc::Sender<Incoming>,
    /// `Mcp-Session-Id` handed out by the `initialize` answer; cleared by a `POST`
    /// that finds the session gone.
    session: Arc<Mutex<Option<String>>>,
    /// `MCP-Protocol-Version` once the handshake agreed on one.
    version: Option<String>,
    /// Stops the `POST`s in flight and the readers of open answers on `close`.
    cancel: CancellationToken,
}

impl HttpTransport {
    /// The transport of `base` sent with `opts`, and the receiver of what the server
    /// sends.
    pub fn new(
        base: ResolvedRequest,
        opts: SendOptions,
    ) -> (HttpTransport, mpsc::Receiver<Incoming>) {
        let (incoming, rx) = mpsc::channel(INCOMING);
        let transport = HttpTransport {
            base,
            opts,
            incoming,
            session: Arc::new(Mutex::new(None)),
            version: None,
            cancel: CancellationToken::new(),
        };
        (transport, rx)
    }

    fn session(&self) -> Option<String> {
        self.session.lock().expect("session id").clone()
    }

    /// The base request as `method` with the session headers and `extra` added.
    fn request(&self, method: &str, extra: Vec<(&str, String)>) -> ResolvedRequest {
        let mut req = self.base.clone();
        req.method = method.to_owned();
        let session = self.session().map(|id| ("Mcp-Session-Id", id));
        let version = self.version.clone().map(|v| ("MCP-Protocol-Version", v));
        req.headers.extend(
            extra
                .into_iter()
                .chain(session)
                .chain(version)
                .map(|(name, value)| ResolvedHeader {
                    name: name.to_owned(),
                    value,
                    origin: HeaderOrigin::auto(),
                }),
        );
        req
    }
}

/// One `POST` of a message and what it needs to hand its answer to the client.
struct Post {
    req: ResolvedRequest,
    opts: SendOptions,
    cancel: CancellationToken,
    incoming: mpsc::Sender<Incoming>,
    session: Arc<Mutex<Option<String>>>,
    /// The id of a request (a message with a method and an id).
    id: Option<u64>,
    initialize: bool,
}

impl Post {
    /// Sends the message and hands its answer on (read on a task of its own); a
    /// failure of a request reaches the client as [`Incoming::Failed`].
    async fn run(self) -> Result<(), McpError> {
        let answer = send_streaming(&self.req, &self.opts, self.cancel).await?;
        let status = answer.head.status;
        let had_session = self.session.lock().expect("session id").is_some();
        if status == 404 && had_session {
            *self.session.lock().expect("session id") = None;
            let _ = self.incoming.send(Incoming::SessionExpired).await;
            return Ok(());
        }
        if status >= 400 {
            // An error on a notification or on an answer to the server concerns no
            // request of ours.
            if self.id.is_some() {
                let error = McpError::HttpStatus { status };
                let failed = Incoming::Failed { id: self.id, error };
                let _ = self.incoming.send(failed).await;
            }
            return Ok(());
        }
        if self.initialize
            && let Some(id) = header(&answer, "mcp-session-id")
        {
            *self.session.lock().expect("session id") = Some(id.to_owned());
        }
        let stream = header(&answer, "content-type")
            .is_some_and(|t| t.trim_start().starts_with("text/event-stream"));
        tokio::spawn(read_answer(answer, stream, self.id, self.incoming));
        Ok(())
    }
}

impl Transport for HttpTransport {
    /// Sends `msg`: `initialize` and notifications return once the server took them;
    /// any other request returns at once, its `POST` racing the client's timeout and
    /// cancel, so later messages go out meanwhile.
    async fn send(&mut self, msg: Value) -> Result<(), McpError> {
        let method = msg["method"].as_str().map(str::to_owned);
        let mut extra = vec![("Accept", "application/json, text/event-stream".to_owned())];
        if let Some(method) = &method {
            extra.push(("Mcp-Method", method.clone()));
            let params = &msg["params"];
            let name = match method.as_str() {
                "tools/call" | "prompts/get" => params["name"].as_str(),
                "resources/read" => params["uri"].as_str(),
                _ => None,
            };
            if let Some(name) = name {
                extra.push(("Mcp-Name", name.to_owned()));
            }
            // A modern request names its version in `_meta`; the header must match it,
            // the probe included, before any handshake set one.
            if self.version.is_none()
                && let Some(version) = params["_meta"][VERSION_KEY].as_str()
            {
                extra.push(("MCP-Protocol-Version", version.to_owned()));
            }
        }
        let mut req = self.request("POST", extra);
        req.body = ResolvedBody::Raw {
            lang: RawLang::Json,
            text: msg.to_string(),
        };
        let id = method.as_ref().and_then(|_| msg["id"].as_u64());
        let initialize = method.as_deref() == Some("initialize");
        let post = Post {
            req,
            opts: self.opts.clone(),
            cancel: self.cancel.child_token(),
            incoming: self.incoming.clone(),
            session: Arc::clone(&self.session),
            id,
            initialize,
        };
        if id.is_none() || initialize {
            return post.run().await;
        }
        tokio::spawn(async move {
            let incoming = post.incoming.clone();
            if let Err(error) = post.run().await {
                let _ = incoming.send(Incoming::Failed { id, error }).await;
            }
        });
        Ok(())
    }

    fn set_protocol(&mut self, _era: McpEra, version: &str) {
        self.version = Some(version.to_owned());
    }

    async fn close(&mut self) {
        if self.session().is_some() {
            let req = self.request("DELETE", Vec::new());
            let _ = send_streaming(&req, &self.opts, self.cancel.child_token()).await;
            *self.session.lock().expect("session id") = None;
        }
        self.cancel.cancel();
    }
}

impl Drop for HttpTransport {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

fn header<'a>(answer: &'a Streamed, name: &str) -> Option<&'a str> {
    answer
        .head
        .headers
        .iter()
        .find(|(key, _)| key.eq_ignore_ascii_case(name))
        .map(|(_, value)| value.as_str())
}

/// Hands the JSON-RPC messages of the answer to request `id` to the client: each event
/// of a stream as it arrives, a JSON body once complete. A body or event above
/// [`MAX_MESSAGE_BYTES`] stops the reading and fails the request.
async fn read_answer(
    mut answer: Streamed,
    stream: bool,
    id: Option<u64>,
    incoming: mpsc::Sender<Incoming>,
) {
    let too_large = |bytes: u64| Incoming::Failed {
        id,
        error: McpError::MessageTooLarge {
            bytes,
            max: MAX_MESSAGE_BYTES,
        },
    };
    let mut parser = Parser::new();
    let mut body = Vec::new();
    while let Some(Ok(chunk)) = answer.chunks.recv().await {
        if !stream {
            let bytes = (body.len() + chunk.len()) as u64;
            if bytes > MAX_MESSAGE_BYTES {
                let _ = incoming.send(too_large(bytes)).await;
                return;
            }
            body.extend_from_slice(&chunk);
            continue;
        }
        for event in parser.push(&chunk) {
            match event {
                SseEvent::Event { data, .. } => deliver(&incoming, data).await,
                SseEvent::TooLarge(bytes) => {
                    let _ = incoming.send(too_large(bytes)).await;
                    return;
                }
                SseEvent::Comment(_) | SseEvent::Retry(_) => {}
            }
        }
    }
    if stream {
        for event in parser.finish() {
            if let SseEvent::Event { data, .. } = event {
                deliver(&incoming, data).await;
            }
        }
    } else if !body.is_empty() {
        deliver(&incoming, String::from_utf8_lossy(&body).into_owned()).await;
    }
}

async fn deliver(incoming: &mpsc::Sender<Incoming>, raw: String) {
    if let Ok(value) = serde_json::from_str::<Value>(&raw) {
        let _ = incoming.send(Incoming::Message { value, raw }).await;
    }
}

#[cfg(test)]
#[path = "http/tests.rs"]
mod tests;
