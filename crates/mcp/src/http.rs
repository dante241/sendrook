//! Streamable HTTP transport over `sendrook-http`.
//!
//! Every message is one `POST` of the base request; the answer is JSON or an event
//! stream, read on its own task so later messages (answers to server requests, cancel
//! notifications) go out while a stream is still open.

use sendrook_http::sse::{Parser, SseEvent};
use sendrook_http::{SendOptions, Streamed, send_streaming};
use sendrook_model::{
    HeaderOrigin, McpEra, RawLang, ResolvedBody, ResolvedHeader, ResolvedRequest,
};
use serde_json::Value;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use crate::error::McpError;
use crate::transport::{Incoming, Transport};

/// Messages received but not yet taken by the client.
const INCOMING: usize = 256;

pub struct HttpTransport {
    base: ResolvedRequest,
    opts: SendOptions,
    incoming: mpsc::Sender<Incoming>,
    /// `Mcp-Session-Id` handed out by the `initialize` answer.
    session: Option<String>,
    /// `MCP-Protocol-Version` once the handshake agreed on one.
    version: Option<String>,
    /// Stops the readers of open answers on `close`.
    cancel: CancellationToken,
}

impl HttpTransport {
    pub fn new(
        base: ResolvedRequest,
        opts: SendOptions,
    ) -> (HttpTransport, mpsc::Receiver<Incoming>) {
        let (incoming, rx) = mpsc::channel(INCOMING);
        let transport = HttpTransport {
            base,
            opts,
            incoming,
            session: None,
            version: None,
            cancel: CancellationToken::new(),
        };
        (transport, rx)
    }

    /// The base request as `method` with the session headers and `extra` added.
    fn request(&self, method: &str, extra: Vec<(&str, String)>) -> ResolvedRequest {
        let mut req = self.base.clone();
        req.method = method.to_owned();
        let session = self.session.clone().map(|id| ("Mcp-Session-Id", id));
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

impl Transport for HttpTransport {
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
        }
        let mut req = self.request("POST", extra);
        req.body = ResolvedBody::Raw {
            lang: RawLang::Json,
            text: msg.to_string(),
        };
        let answer = send_streaming(&req, &self.opts, self.cancel.child_token()).await?;
        let status = answer.head.status;
        if status == 404 && self.session.is_some() {
            self.session = None;
            let _ = self.incoming.send(Incoming::SessionExpired).await;
            return Ok(());
        }
        if status >= 400 {
            let id = msg.get("id").cloned();
            let _ = self
                .incoming
                .send(Incoming::HttpStatus { status, id })
                .await;
            return Ok(());
        }
        if method.as_deref() == Some("initialize")
            && let Some(id) = header(&answer, "mcp-session-id")
        {
            self.session = Some(id.to_owned());
        }
        let stream = header(&answer, "content-type")
            .is_some_and(|t| t.trim_start().starts_with("text/event-stream"));
        tokio::spawn(read_answer(answer, stream, self.incoming.clone()));
        Ok(())
    }

    fn set_protocol(&mut self, _era: McpEra, version: &str) {
        self.version = Some(version.to_owned());
    }

    async fn close(&mut self) {
        if self.session.is_some() {
            let req = self.request("DELETE", Vec::new());
            let _ = send_streaming(&req, &self.opts, self.cancel.child_token()).await;
            self.session = None;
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

/// Hands the JSON-RPC messages of one answer to the client: each event of a stream as it
/// arrives, a JSON body once complete.
async fn read_answer(mut answer: Streamed, stream: bool, incoming: mpsc::Sender<Incoming>) {
    let mut parser = Parser::new();
    let mut body = Vec::new();
    while let Some(Ok(chunk)) = answer.chunks.recv().await {
        if !stream {
            body.extend_from_slice(&chunk);
            continue;
        }
        for event in parser.push(&chunk) {
            if let SseEvent::Event { data, .. } = event {
                deliver(&incoming, data).await;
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
