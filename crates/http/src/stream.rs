//! `send_streaming`: the hops of `send` (redirects, cookies, Digest) up to the final head,
//! then the body handed out as it arrives (transfer framing removed), never buffered
//! whole. HTTP/1.1 only.

use std::time::Instant;

use bytes::Bytes;
use sendrook_model::{HttpVersion, ResolvedRequest, SentRequest, Timing};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use crate::h1::Sink;
use crate::{
    Flavor, HttpError, Reply, ResponseHead, SendOptions, bounded, hops, micros, sent_request,
};

/// A response whose body is still arriving.
pub struct Streamed {
    pub sent: SentRequest,
    pub head: ResponseHead,
    /// Up to the head (`download` = 0).
    pub timing: Timing,
    /// Body bytes in order; `None` once the server ends the body, or after cancel.
    pub chunks: mpsc::Receiver<Result<Bytes, HttpError>>,
}

/// Chunks in flight before the reader waits for the consumer.
const IN_FLIGHT: usize = 16;

/// Sends `req` (auto `Accept: text/event-stream`, `Accept-Encoding: identity`) and returns
/// as soon as the final head is in. `settings.timeout_ms` bounds the time to that head,
/// not the stream; `cancel` aborts either and closes the connection.
pub async fn send_streaming(
    req: &ResolvedRequest,
    opts: &SendOptions,
    cancel: CancellationToken,
) -> Result<Streamed, HttpError> {
    let started = Instant::now();
    let to_head = bounded(req.settings.timeout_ms, hops(req, opts, &Flavor::Sse));
    let last = tokio::select! {
        biased;
        () = cancel.cancelled() => return Err(HttpError::Cancelled),
        last = to_head => last?,
    };
    let Reply::Open(mut open) = last.reply else {
        return Err(HttpError::Protocol(
            "HTTP/2 negotiated for a stream offering http/1.1 only".into(),
        ));
    };
    let head = ResponseHead {
        status: open.status,
        reason: std::mem::take(&mut open.reason),
        version: HttpVersion::Http11,
        headers: open.headers.clone(),
    };
    let sent = sent_request(
        last.method,
        &last.sent_url,
        HttpVersion::Http11,
        std::mem::take(&mut open.sent_headers),
        last.origins,
        open.body_size,
    );
    let timing = Timing {
        dns: micros(last.dns),
        connect: micros(last.connect),
        tls: micros(last.tls),
        ttfb: micros(open.ttfb),
        download: 0,
        total: micros(started.elapsed()),
    };
    let (tx, chunks) = mpsc::channel(IN_FLIGHT);
    tokio::spawn(async move {
        let mut sink = Chunks(tx);
        let read = tokio::select! {
            biased;
            () = cancel.cancelled() => Ok(()),
            read = open.read_body(&mut sink) => read,
        };
        if let Err(e) = read {
            let _ = sink.0.send(Err(e)).await;
        }
        // Dropping `open` closes the connection; dropping the sender ends `chunks`.
    });
    Ok(Streamed {
        sent,
        head,
        timing,
        chunks,
    })
}

/// Hands each piece of body to the consumer; fails once the consumer is gone.
struct Chunks(mpsc::Sender<Result<Bytes, HttpError>>);

impl Sink for Chunks {
    async fn put(&mut self, bytes: &[u8]) -> Result<(), HttpError> {
        if bytes.is_empty() {
            return Ok(());
        }
        (self.0.send(Ok(Bytes::copy_from_slice(bytes))).await).map_err(|_| HttpError::Cancelled)
    }
}
