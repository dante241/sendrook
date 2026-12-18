//! The localhost HTTP listener: Host, Origin, Bearer and size checks in front of the
//! dispatcher. Never sends CORS headers.

use std::convert::Infallible;
use std::io;
use std::net::Ipv4Addr;
use std::sync::{Arc, PoisonError, RwLock};

use bytes::Bytes;
use http_body_util::{BodyExt, Full, LengthLimitError, Limited};
use hyper::body::Incoming;
use hyper::header::{AUTHORIZATION, HOST, HeaderMap, HeaderValue, ORIGIN, WWW_AUTHENTICATE};
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper::{Request, Response};
use hyper_util::rt::{TokioIo, TokioTimer};
use sendrook_engine::EngineError;
use sendrook_mcp::server::{Dispatcher, HttpIn};
use sendrook_mcp::transport::MAX_MESSAGE_BYTES;
use tokio::net::TcpListener;
use tokio_util::sync::CancellationToken;

use crate::HEADER_READ_TIMEOUT;

/// What the listener needs from the server: the dispatcher, the current token and where
/// to report the name of an authenticated client.
pub(crate) struct Gate {
    pub(crate) dispatcher: Arc<Dispatcher>,
    pub(crate) token: Arc<RwLock<String>>,
    pub(crate) seen: Box<dyn Fn(&str) + Send + Sync>,
}

/// Listens on `127.0.0.1:<port>` (`0` = any free port).
pub(crate) fn bind(port: u16) -> Result<TcpListener, EngineError> {
    let failed = |e: io::Error| match e.kind() {
        io::ErrorKind::AddrInUse => EngineError::McpServerPortInUse { port },
        _ => EngineError::McpServerBindFailed {
            port,
            reason: e.to_string(),
        },
    };
    let listener = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, port)).map_err(failed)?;
    listener.set_nonblocking(true).map_err(failed)?;
    TcpListener::from_std(listener).map_err(failed)
}

/// Accepts connections on `listener` until `cancel` fires; open connections are dropped
/// then, which cancels their calls.
pub(crate) async fn serve(listener: TcpListener, gate: Arc<Gate>, cancel: CancellationToken) {
    let port = listener.local_addr().map_or(0, |addr| addr.port());
    let mut http = http1::Builder::new();
    // Without a timer hyper keeps no header-read timeout.
    http.timer(TokioTimer::new())
        .header_read_timeout(HEADER_READ_TIMEOUT);
    loop {
        let stream = tokio::select! {
            () = cancel.cancelled() => return,
            accepted = listener.accept() => match accepted {
                Ok((stream, _)) => stream,
                Err(_) => continue,
            },
        };
        let gate = Arc::clone(&gate);
        let cancel = cancel.clone();
        let http = http.clone();
        tokio::spawn(async move {
            let service = service_fn(|req| {
                let gate = Arc::clone(&gate);
                async move { Ok::<_, Infallible>(answer(&gate, port, req).await) }
            });
            let conn = http.serve_connection(TokioIo::new(stream), service);
            tokio::select! {
                _ = conn => {}
                () = cancel.cancelled() => {}
            }
        });
    }
}

/// Checks Host, Origin and Bearer in that order, reads the body up to
/// `MAX_MESSAGE_BYTES` within `HEADER_READ_TIMEOUT` (else 408), then lets the dispatcher
/// answer. A rejected request is answered at once, its body discarded unread. A
/// connection dropped while the call runs drops this future, which cancels the call.
async fn answer(gate: &Gate, port: u16, req: Request<Incoming>) -> Response<Full<Bytes>> {
    let (parts, body) = req.into_parts();
    let max = usize::try_from(MAX_MESSAGE_BYTES).unwrap_or(usize::MAX);
    let rejected = if !host_allowed(&parts.headers, port) || !origin_allowed(&parts.headers) {
        Some(empty(403))
    } else if !bearer_matches(&parts.headers, &gate.token) {
        let mut out = empty(401);
        out.headers_mut()
            .insert(WWW_AUTHENTICATE, HeaderValue::from_static("Bearer"));
        Some(out)
    } else {
        None
    };
    if let Some(out) = rejected {
        // Closing with unread bytes resets the connection and the client could miss the
        // answer, so the body is drained in the background, keeping nothing.
        tokio::spawn(discard(body, max));
        return out;
    }
    let body =
        match tokio::time::timeout(HEADER_READ_TIMEOUT, Limited::new(body, max).collect()).await {
            Ok(Ok(collected)) => collected.to_bytes(),
            Ok(Err(e)) if e.is::<LengthLimitError>() => return empty(413),
            Ok(Err(_)) => return empty(400),
            Err(_) => return empty(408),
        };
    let headers = parts
        .headers
        .iter()
        .filter_map(|(name, value)| {
            let value = value.to_str().ok()?;
            Some((name.as_str().to_owned(), value.to_owned()))
        })
        .collect();
    let input = HttpIn {
        method: parts.method.as_str().to_owned(),
        path: parts.uri.path().to_owned(),
        headers,
        body,
    };
    // The call runs on its own task so that a dropped connection only cancels it: the
    // tool sees the cancel and ends its own way.
    let cancel = CancellationToken::new();
    let cancel_on_drop = cancel.clone().drop_guard();
    let dispatcher = Arc::clone(&gate.dispatcher);
    let call = tokio::spawn(async move { dispatcher.answer_http(input, cancel).await });
    let Ok(out) = call.await else {
        return empty(500);
    };
    drop(cancel_on_drop);
    if let Some(client) = &out.client {
        (gate.seen)(client);
    }
    let mut response = Response::builder().status(out.status);
    for (name, value) in &out.headers {
        response = response.header(name, value);
    }
    response
        .body(Full::new(Bytes::from(out.body)))
        .unwrap_or_else(|_| empty(500))
}

/// Reads and drops `body` until it ends, `max` bytes went by or `HEADER_READ_TIMEOUT`
/// passed; dropping it then closes the connection.
async fn discard(mut body: Incoming, max: usize) {
    let drain = async {
        let mut seen = 0usize;
        while let Some(Ok(frame)) = body.frame().await {
            seen = seen.saturating_add(frame.data_ref().map_or(0, Bytes::len));
            if seen > max {
                break;
            }
        }
    };
    let _ = tokio::time::timeout(HEADER_READ_TIMEOUT, drain).await;
}

fn empty(status: u16) -> Response<Full<Bytes>> {
    let mut out = Response::new(Full::new(Bytes::new()));
    *out.status_mut() =
        hyper::StatusCode::from_u16(status).unwrap_or(hyper::StatusCode::INTERNAL_SERVER_ERROR);
    out
}

/// `Host` names this listener: a loopback name with its port.
fn host_allowed(headers: &HeaderMap, port: u16) -> bool {
    let Some(host) = headers.get(HOST).and_then(|v| v.to_str().ok()) else {
        return false;
    };
    let Some((name, given)) = host.rsplit_once(':') else {
        return false;
    };
    given.parse() == Ok(port) && loopback(name)
}

/// `Origin` is absent or a loopback page.
fn origin_allowed(headers: &HeaderMap) -> bool {
    let Some(origin) = headers.get(ORIGIN) else {
        return true;
    };
    let Some(rest) = origin.to_str().ok().and_then(|o| {
        o.strip_prefix("http://")
            .or_else(|| o.strip_prefix("https://"))
    }) else {
        return false;
    };
    let name = if rest.starts_with('[') {
        rest.find(']').map_or("", |end| &rest[..=end])
    } else {
        rest.split([':', '/']).next().unwrap_or_default()
    };
    loopback(name)
}

fn loopback(name: &str) -> bool {
    name == "127.0.0.1" || name == "[::1]" || name.eq_ignore_ascii_case("localhost")
}

/// `Authorization: Bearer <token>` compared in constant time.
fn bearer_matches(headers: &HeaderMap, token: &RwLock<String>) -> bool {
    let Some(given) = headers
        .get(AUTHORIZATION)
        .and_then(|v| v.as_bytes().strip_prefix(b"Bearer "))
    else {
        return false;
    };
    let token = token.read().unwrap_or_else(PoisonError::into_inner);
    same_bytes(given, token.as_bytes())
}

/// Equal bytes, taking the same time wherever they differ.
fn same_bytes(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

#[cfg(test)]
mod tests;
