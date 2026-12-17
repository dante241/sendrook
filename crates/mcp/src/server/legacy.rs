//! Sessions of the legacy era (`initialize` handshake, `Mcp-Session-Id`).

use std::collections::VecDeque;
use std::sync::{Mutex, PoisonError};

use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

use super::{
    Dispatcher, HttpOut, INVALID_REQUEST, MAX_SESSIONS, Message, Reply, Request,
    SUPPORTED_VERSIONS, header, http,
};

/// The answer to an `initialize` asking for a version the server does not speak.
const LATEST: &str = SUPPORTED_VERSIONS[1];
/// The version of a session request without a version header; the only one with batches.
pub(super) const OLDEST: &str = SUPPORTED_VERSIONS[3];

/// Open sessions, oldest first: id and the client name its `initialize` gave.
#[derive(Default)]
pub(super) struct Sessions(Mutex<VecDeque<(String, Option<String>)>>);

impl Sessions {
    fn open(&self, id: String, client: Option<String>) {
        let mut sessions = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if sessions.len() >= MAX_SESSIONS {
            sessions.pop_front();
        }
        sessions.push_back((id, client));
    }

    /// The client of session `id`, `None` when no such session is open.
    fn client(&self, id: &str) -> Option<Option<String>> {
        let sessions = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        sessions
            .iter()
            .find(|(open, _)| open == id)
            .map(|(_, client)| client.clone())
    }

    /// Ends session `id`; whether it was open.
    fn close(&self, id: &str) -> bool {
        let mut sessions = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let before = sessions.len();
        sessions.retain(|(open, _)| open != id);
        sessions.len() != before
    }
}

/// The legacy version answering an `initialize` that asks for `asked`.
fn negotiate(asked: Option<&str>) -> &'static str {
    SUPPORTED_VERSIONS[1..]
        .iter()
        .copied()
        .find(|version| Some(*version) == asked)
        .unwrap_or(LATEST)
}

/// The version a session request speaks: its header, `OLDEST` without one. The header
/// was already checked against the supported versions.
fn session_version(headers: &[(String, String)]) -> &'static str {
    let asked = header(headers, "mcp-protocol-version");
    SUPPORTED_VERSIONS
        .into_iter()
        .find(|version| Some(*version) == asked)
        .unwrap_or(OLDEST)
}

/// The negotiated version and client name when `request` is an `initialize`.
pub(super) fn initialize(request: &Request) -> Option<(&'static str, Option<String>)> {
    (request.method == "initialize").then(|| {
        let params = &request.params;
        let client = params["clientInfo"]["name"].as_str().map(str::to_owned);
        (negotiate(params["protocolVersion"].as_str()), client)
    })
}

impl Dispatcher {
    /// Answers `DELETE` of session `id`: 204 when it was open, else 404.
    pub(super) fn end_session(&self, id: &str) -> HttpOut {
        if self.sessions.close(id) {
            http(Reply::empty(204), None)
        } else {
            http(Reply::empty(404), None)
        }
    }

    /// Answers one legacy message over HTTP: `initialize` opens a session, anything
    /// else needs one.
    pub(super) async fn legacy_http(
        &self,
        message: Message,
        headers: &[(String, String)],
        cancel: CancellationToken,
    ) -> HttpOut {
        if let Message::Request(request) = &message
            && let Some((version, client)) = initialize(request)
        {
            let id = (self.new_session_id)();
            self.sessions.open(id.clone(), client.clone());
            let reply = self.initialize_reply(request.id.clone(), version);
            let mut out = http(reply, client);
            out.headers.push(("Mcp-Session-Id".to_owned(), id));
            return out;
        }
        let client = match self.session_client(headers, message.id()) {
            Ok(client) => client,
            Err(out) => return out,
        };
        match message {
            Message::Request(request) => {
                let version = session_version(headers);
                let reply = self
                    .dispatch(request, version, client.clone(), cancel)
                    .await;
                http(reply, client)
            }
            _ => http(Reply::empty(202), client),
        }
    }

    /// Answers a batch over HTTP: only a session speaking `OLDEST` takes one.
    pub(super) async fn batch_http(
        &self,
        items: Vec<Value>,
        headers: &[(String, String)],
        cancel: CancellationToken,
    ) -> HttpOut {
        let client = match self.session_client(headers, Value::Null) {
            Ok(client) => client,
            Err(out) => return out,
        };
        if session_version(headers) != OLDEST {
            return http(not_a_batch(), client);
        }
        let reply = match self.batch(items, client.clone(), cancel).await {
            Some(answers) => Reply::ok(answers),
            None => Reply::empty(202),
        };
        http(reply, client)
    }

    /// Answers the messages of a batch in order; `None` when none needs an answer.
    pub(super) async fn batch(
        &self,
        items: Vec<Value>,
        client: Option<String>,
        cancel: CancellationToken,
    ) -> Option<Value> {
        if items.is_empty() {
            return Reply::message(not_a_batch());
        }
        let mut answers = Vec::new();
        for item in items {
            let reply = match Message::parse(item) {
                Ok(Message::Request(request)) => {
                    self.dispatch(request, OLDEST, client.clone(), cancel.clone())
                        .await
                }
                Ok(_) => continue,
                Err(reply) => reply,
            };
            answers.extend(Reply::message(reply));
        }
        (!answers.is_empty()).then_some(Value::Array(answers))
    }

    /// The result of `initialize` in `version`.
    pub(super) fn initialize_reply(&self, id: Value, version: &str) -> Reply {
        let mut result = json!({
            "protocolVersion": version,
            "capabilities": {"tools": {}},
            "serverInfo": {"name": self.info.name, "version": self.info.version},
        });
        if let Some(instructions) = &self.info.instructions {
            result["instructions"] = json!(instructions);
        }
        Reply::ok(json!({"jsonrpc": "2.0", "id": id, "result": result}))
    }

    /// The client of the session the headers name; 400 without one, 404 when unknown.
    fn session_client(
        &self,
        headers: &[(String, String)],
        id: Value,
    ) -> Result<Option<String>, HttpOut> {
        let Some(session) = header(headers, "mcp-session-id") else {
            let mut reply = Reply::error(id, INVALID_REQUEST, "No session");
            reply.status = 400;
            return Err(http(reply, None));
        };
        self.sessions.client(session).ok_or_else(|| {
            let mut reply = Reply::error(id, INVALID_REQUEST, "Session not found");
            reply.status = 404;
            http(reply, None)
        })
    }
}

/// `-32600` for a batch where none is accepted.
pub(super) fn not_a_batch() -> Reply {
    Reply::error(Value::Null, INVALID_REQUEST, "Invalid Request")
}

#[cfg(test)]
mod tests;
