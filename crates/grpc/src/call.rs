//! Starts a call and streams its messages and final status.

use std::future::Future;
use std::pin::Pin;
use std::task::{Context, Poll};
use std::time::Duration;

use bytes::Bytes;
use http::header::{CONTENT_TYPE, TE, USER_AGENT};
use http::{HeaderValue, StatusCode};
use http_body_util::BodyExt;
use hyper::body::{Frame, Incoming};
use prost_reflect::{DynamicMessage, MethodDescriptor};
use sendrook_model::GrpcStatus;
use tokio::sync::mpsc;
use tokio::time::{Instant, sleep_until};
use tokio_util::sync::{CancellationToken, WaitForCancellationFutureOwned};
use tower::{Service, ServiceExt};

use crate::channel::{self, Channel};
use crate::codec::{DynamicCodec, protocol};
use crate::error::GrpcError;
use crate::{json, status};

/// Largest message a call receives.
pub const MAX_MESSAGE_BYTES: u64 = 16 * 1024 * 1024;

const SENDROOK_AGENT: &str = concat!("sendrook/", env!("CARGO_PKG_VERSION"));
const INPUT_CAPACITY: usize = 16;
const EVENT_CAPACITY: usize = 256;

/// A started call: its events, and the request stream of client-streaming and bidi
/// methods (dropping it half-closes). The request stream takes messages at once, before
/// the server answered: some servers send their headers only after the half-close.
pub struct CallHandle {
    pub events: mpsc::Receiver<CallEvent>,
    pub input: Option<mpsc::Sender<DynamicMessage>>,
}

/// The response headers, every reply as proto3 JSON, then one `Status` or `Failed`
/// that ends the call. `Headers` is missing only when the call ends before them (a
/// failure, or the deadline); the channel closes without an end once `cancel` fired.
#[derive(Debug)]
pub enum CallEvent {
    /// The response head: its HTTP status, reason phrase and headers.
    Headers {
        status: u16,
        reason: String,
        headers: Vec<(String, String)>,
    },
    /// One reply as proto3 JSON, and its size on the wire.
    Message { json: String, size: u64 },
    /// The final status of the call.
    Status(GrpcStatus),
    /// The call failed before a status.
    Failed(GrpcError),
}

/// Sends the request headers (`metadata` plus the gRPC ones) and `first` in a task of
/// its own and returns at once; only invalid metadata fails here. `deadline` is sent as
/// `grpc-timeout` and ends the call with `DEADLINE_EXCEEDED`; `cancel` resets the stream.
pub fn start(
    channel: Channel,
    method: MethodDescriptor,
    metadata: Vec<(String, String)>,
    first: Option<DynamicMessage>,
    deadline: Option<Duration>,
    cancel: CancellationToken,
) -> Result<CallHandle, GrpcError> {
    let mut headers = channel::metadata(&metadata)?;
    headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/grpc"));
    headers.insert(TE, HeaderValue::from_static("trailers"));
    if !headers.contains_key(USER_AGENT) {
        headers.insert(USER_AGENT, HeaderValue::from_static(SENDROOK_AGENT));
    }
    if let Some(deadline) = deadline {
        let value = HeaderValue::from_str(&grpc_timeout(deadline)).expect("timeout is ASCII");
        headers.insert("grpc-timeout", value);
    }
    let deadline = deadline.map(|d| Instant::now() + d);

    let codec = DynamicCodec::new(method.clone());
    let (input, requests) = match method.is_client_streaming() {
        true => {
            let (tx, rx) = mpsc::channel(INPUT_CAPACITY);
            (Some(tx), Some(rx))
        }
        false => (None, None),
    };
    // Ends the request stream (resetting it if still open) once the call is over.
    let stop = cancel.child_token();
    let body = RequestBody {
        first: first.map(|message| codec.encode(&message)),
        requests,
        codec,
        stop: Box::pin(stop.clone().cancelled_owned()),
    };
    let path = format!("/{}/{}", method.parent_service().full_name(), method.name());
    let mut request = http::Request::post(path)
        .body(tonic::body::Body::new(body))
        .map_err(|e| protocol(&e.to_string()))?;
    *request.headers_mut() = headers;

    let (tx, events) = mpsc::channel(EVENT_CAPACITY);
    let codec = DynamicCodec::new(method);
    tokio::spawn(respond(channel, request, codec, tx, deadline, stop, cancel));
    Ok(CallHandle { events, input })
}

/// Sends `request` and waits for the response head, then reads the body (see [`read`]).
async fn respond(
    mut channel: Channel,
    request: http::Request<tonic::body::Body>,
    codec: DynamicCodec,
    tx: mpsc::Sender<CallEvent>,
    deadline: Option<Instant>,
    stop: CancellationToken,
    cancel: CancellationToken,
) {
    let response = async {
        channel.ready().await?;
        channel.call(request).await
    };
    let response = tokio::select! {
        biased;
        () = cancel.cancelled() => {
            stop.cancel();
            return;
        }
        () = tx.closed() => {
            stop.cancel();
            return;
        }
        () = until(deadline) => {
            stop.cancel();
            let status = status::local(status::DEADLINE_EXCEEDED, "deadline exceeded");
            let _ = tx.send(CallEvent::Status(status)).await;
            return;
        }
        response = response => response,
    };
    let (parts, body) = match response {
        Ok(response) => response.into_parts(),
        Err(e) => {
            stop.cancel();
            let _ = tx.send(CallEvent::Failed(protocol(&e.to_string()))).await;
            return;
        }
    };
    if let Some(encoding) = parts.headers.get("grpc-encoding")
        && encoding != "identity"
    {
        stop.cancel();
        let encoding = String::from_utf8_lossy(encoding.as_bytes()).into_owned();
        let failed = CallEvent::Failed(GrpcError::CompressionUnsupported { encoding });
        let _ = tx.send(failed).await;
        return;
    }
    let head = CallEvent::Headers {
        status: parts.status.as_u16(),
        reason: parts
            .status
            .canonical_reason()
            .unwrap_or_default()
            .to_owned(),
        headers: status::pairs(&parts.headers),
    };
    if tx.send(head).await.is_err() {
        stop.cancel();
        return;
    }
    // A trailers-only response, or one that is not gRPC.
    let ended = (status::from_headers(&parts.headers)).or_else(|| {
        (parts.status != StatusCode::OK).then(|| status::from_http(parts.status.as_u16()))
    });
    if let Some(status) = ended {
        stop.cancel();
        let _ = tx.send(CallEvent::Status(status)).await;
        return;
    }
    read(body, codec, tx, deadline, stop).await;
}

/// `grpc-timeout` value: milliseconds while they fit the 8 digits, then coarser units.
fn grpc_timeout(deadline: Duration) -> String {
    const MAX: u128 = 99_999_999;
    let units = [
        (deadline.as_millis(), 'm'),
        (u128::from(deadline.as_secs()), 'S'),
        (u128::from(deadline.as_secs() / 60), 'M'),
    ];
    units
        .into_iter()
        .find(|(value, _)| *value <= MAX)
        .map(|(value, unit)| format!("{value}{unit}"))
        .unwrap_or_else(|| format!("{}H", (deadline.as_secs() / 3600).min(99_999_999)))
}

async fn until(deadline: Option<Instant>) {
    match deadline {
        Some(at) => sleep_until(at).await,
        None => std::future::pending().await,
    }
}

/// Forwards replies, then the status from the trailers. Returning drops `body`, which
/// resets the stream if it is still open, and `stop` ends the request stream.
async fn read(
    mut body: Incoming,
    mut codec: DynamicCodec,
    tx: mpsc::Sender<CallEvent>,
    deadline: Option<Instant>,
    stop: CancellationToken,
) {
    let _stop = stop.clone().drop_guard();
    let end = 'call: loop {
        let frame = tokio::select! {
            biased;
            () = stop.cancelled() => return,
            () = tx.closed() => return,
            () = until(deadline) => {
                break status::local(status::DEADLINE_EXCEEDED, "deadline exceeded").into();
            }
            frame = body.frame() => frame,
        };
        let frame = match frame {
            None => break status::local(status::INTERNAL, "stream ended without a status").into(),
            Some(Err(e)) => break CallEvent::Failed(protocol(&e.to_string())),
            Some(Ok(frame)) => frame,
        };
        let data = match frame.into_data() {
            Ok(data) => data,
            Err(frame) => {
                let Ok(trailers) = frame.into_trailers() else {
                    continue;
                };
                break status::from_headers(&trailers)
                    .unwrap_or_else(|| status::local(status::INTERNAL, "trailers without a status"))
                    .into();
            }
        };
        codec.push(&data);
        loop {
            let event = match codec.decode() {
                Ok(Some((message, size))) => CallEvent::Message {
                    json: json::to_json(&message),
                    size,
                },
                Ok(None) => break,
                Err(e) => break 'call CallEvent::Failed(e),
            };
            tokio::select! {
                biased;
                () = stop.cancelled() => return,
                sent = tx.send(event) => if sent.is_err() { return },
            }
        }
    };
    let _ = tx.send(end).await;
}

impl From<GrpcStatus> for CallEvent {
    fn from(status: GrpcStatus) -> CallEvent {
        CallEvent::Status(status)
    }
}

/// Request messages: `first`, then whatever arrives on `requests` until it closes.
/// Fails (resetting the stream) once `stop` fires.
struct RequestBody {
    first: Option<Bytes>,
    requests: Option<mpsc::Receiver<DynamicMessage>>,
    codec: DynamicCodec,
    stop: Pin<Box<WaitForCancellationFutureOwned>>,
}

impl hyper::body::Body for RequestBody {
    type Data = Bytes;
    type Error = std::io::Error;

    fn poll_frame(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Bytes>, std::io::Error>>> {
        let this = &mut *self;
        if this.stop.as_mut().poll(cx).is_ready() {
            return Poll::Ready(Some(Err(std::io::Error::other("call ended"))));
        }
        if let Some(first) = this.first.take() {
            return Poll::Ready(Some(Ok(Frame::data(first))));
        }
        let Some(requests) = this.requests.as_mut() else {
            return Poll::Ready(None);
        };
        match requests.poll_recv(cx) {
            Poll::Ready(Some(message)) => {
                Poll::Ready(Some(Ok(Frame::data(this.codec.encode(&message)))))
            }
            Poll::Ready(None) => {
                this.requests = None;
                Poll::Ready(None)
            }
            Poll::Pending => Poll::Pending,
        }
    }
}

#[cfg(test)]
#[path = "call/tests.rs"]
mod tests;
