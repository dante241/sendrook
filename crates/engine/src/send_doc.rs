//! `sendrook.send/1` documents of single sends: built by the engine while it sends.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use sendrook_model::{Diagnostic, Id, RequestKind, Response, ResponseBody, SendContext};
use serde_json::{Value, json};
use tokio::runtime::Handle;

use crate::console_redact::{Secrets, redact_exchange};
use crate::drafts::current;
use crate::send::{ExecutionResult, Ran};
use crate::{CancellationToken, Engine, EngineError, GrpcReply, McpOnce};

/// `schema` of a single send document.
pub const SEND_SCHEMA: &str = "sendrook.send/1";

/// A response body as `{encoding, text}`: UTF-8 text verbatim, anything else base64.
fn body_json(bytes: &[u8]) -> Value {
    match std::str::from_utf8(bytes) {
        Ok(text) => json!({ "encoding": "utf8", "text": text }),
        Err(_) => json!({ "encoding": "base64", "text": STANDARD.encode(bytes) }),
    }
}

/// A `sendrook.send/1` document with nothing sent yet, for `request` (`{id, name}` or
/// null).
fn send_doc(request: Value) -> Value {
    json!({
        "schema": SEND_SCHEMA,
        "request": request,
        "cancelled": false,
        "response": null,
        "sent": null,
        "tests": [],
        "script_logs": [],
        "warnings": [],
        "error": null,
    })
}

/// A `sendrook.send/1` document of a send that failed before anything was sent:
/// `request` is `{id, name}`, or null when the request is not known.
pub fn send_error_json(request: Option<(Id, &str)>, error: &Diagnostic) -> Value {
    let request = request.map_or(Value::Null, |(id, name)| json!({ "id": id, "name": name }));
    let mut doc = send_doc(request);
    doc["error"] = json!(error);
    doc
}

/// Records `error` (a failure after the send, such as saving cookies) in a
/// `sendrook.send/1` document; an error the document already holds is kept.
pub fn set_send_error(doc: &mut Value, error: &Diagnostic) {
    if doc["error"].is_null() {
        doc["error"] = json!(error);
    }
}

impl Engine {
    /// The name of request `id`; empty when the id or the session is unknown.
    async fn request_name(&self, id: Id) -> String {
        match self.session().await {
            Ok(s) => current(&s, id).map(|d| d.request.name).unwrap_or_default(),
            Err(_) => String::new(),
        }
    }

    /// [`send_error_json`] for request `id` of this engine, named after the request.
    /// Inside an async runtime the name is left empty.
    pub fn send_error_json_blocking(&self, id: Id, error: &Diagnostic) -> Value {
        let name = if Handle::try_current().is_ok() {
            String::new()
        } else {
            self.handle.block_on(self.request_name(id))
        };
        send_error_json(Some((id, &name)), error)
    }

    /// Sends request `id` and returns the result as a `sendrook.send/1` document: the
    /// wire request and response headers with secrets masked, the body read (a spilled
    /// body file is then deleted), a send error or cancel recorded in the document.
    /// `Err` only when a spilled body cannot be read.
    pub async fn send_json(
        &self,
        id: Id,
        ctx: SendContext,
        cancel: CancellationToken,
    ) -> Result<Value, EngineError> {
        // An unknown id leaves the name empty; the send then reports the error.
        let name = self.request_name(id).await;
        let mut doc = send_doc(json!({ "id": id, "name": name }));
        let mut ran = Ran::default();
        match self.run(id, ctx, cancel, None, &mut ran).await {
            Ok(ExecutionResult::Cancelled) => doc["cancelled"] = true.into(),
            Err(e) => doc["error"] = json!(e.diagnostic()),
            Ok(ExecutionResult::Completed {
                response,
                sent,
                mut warnings,
                mut tests,
                mut script_logs,
            }) => {
                let mut secrets = Secrets::of(&ran.secrets);
                let exchange = redact_exchange(&mut secrets, &sent, &response.headers);
                let mut url = response.url.clone();
                secrets.scrub_in_place(&mut url);
                // Scripts saw the response, so their output may hold what the
                // exchange just taught `secrets` (a `Set-Cookie` value).
                for d in &mut warnings {
                    secrets.scrub_in_place(&mut d.message);
                    for v in d.args.values_mut() {
                        secrets.scrub_in_place(v);
                    }
                }
                for log in &mut script_logs {
                    secrets.scrub_in_place(&mut log.text);
                }
                for t in &mut tests {
                    crate::assertions::mask_test(t, &secrets);
                }
                let body = self.body_json(&response).await;
                let headers: Vec<Value> = (exchange.response_headers.into_iter())
                    .map(|(name, value)| json!({ "name": name, "value": value }))
                    .collect();
                let view = body.map(|body| {
                    json!({
                        "status": response.status,
                        "reason": response.reason,
                        "version": response.version,
                        "url": url,
                        "headers": headers,
                        "body": body,
                        "size": response.size,
                        "timing": response.timing,
                    })
                });
                self.discard(response).await;
                doc["response"] = view?;
                doc["sent"] = json!(exchange.sent);
                doc["tests"] = json!(tests);
                doc["script_logs"] = json!(script_logs);
                doc["warnings"] = json!(warnings);
            }
        }
        Ok(doc)
    }

    /// The body of `response` as `{encoding, text}`, read from its spill file if any.
    async fn body_json(&self, response: &Response) -> Result<Value, EngineError> {
        match &response.body {
            ResponseBody::Memory(bytes) => Ok(body_json(bytes)),
            ResponseBody::File(path) => {
                let path = path.clone();
                let bytes = self
                    .blocking(move || std::fs::read(path))
                    .await?
                    .map_err(|e| EngineError::Internal(e.to_string()))?;
                Ok(body_json(&bytes))
            }
        }
    }

    /// Sync wrapper over [`Engine::send_json`]; refuses to run inside an async runtime.
    pub fn send_json_blocking(
        &self,
        id: Id,
        ctx: SendContext,
        cancel: CancellationToken,
    ) -> Result<Value, EngineError> {
        if Handle::try_current().is_ok() {
            return Err(EngineError::BlockingInAsync);
        }
        self.handle.block_on(self.send_json(id, ctx, cancel))
    }

    /// The kind of request `id` (its draft if any); refuses to run inside an async
    /// runtime.
    pub fn request_kind_blocking(&self, id: Id) -> Result<RequestKind, EngineError> {
        if Handle::try_current().is_ok() {
            return Err(EngineError::BlockingInAsync);
        }
        self.handle.block_on(async {
            let s = self.session().await?;
            Ok(current(&s, id)?.request.kind)
        })
    }

    /// Sync wrapper over [`Engine::grpc_call`]; refuses to run inside an async runtime.
    pub fn grpc_call_blocking(
        &self,
        id: Id,
        ctx: SendContext,
        cancel: CancellationToken,
    ) -> Result<GrpcReply, EngineError> {
        if Handle::try_current().is_ok() {
            return Err(EngineError::BlockingInAsync);
        }
        self.handle.block_on(self.grpc_call(id, ctx, cancel))
    }

    /// Sync wrapper over [`Engine::mcp_once`]; refuses to run inside an async runtime.
    pub fn mcp_once_blocking(
        &self,
        id: Id,
        ctx: SendContext,
        cancel: CancellationToken,
    ) -> Result<McpOnce, EngineError> {
        if Handle::try_current().is_ok() {
            return Err(EngineError::BlockingInAsync);
        }
        self.handle.block_on(self.mcp_once(id, ctx, cancel))
    }
}
