//! WebSocket (RFC 6455): the opening handshake over the crate's own HTTP/1.1 codec,
//! limits and the accept key.

use std::time::Instant;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use bytes::Bytes;
use ring::rand::SecureRandom;
use sendrook_model::{HttpVersion, ResolvedRequest, SentRequest, Timing, TlsInfo};
use tokio_util::sync::CancellationToken;
use url::Position;

use crate::{
    Alpn, Flavor, Hop, HttpError, Io, ResponseHead, SendOptions, Wire, bounded, connect, h1,
    micros, request_url, sent_request, set_cookies, validate,
};

/// An open connection after a `101 Switching Protocols`, ready for WebSocket frames.
pub struct Upgraded {
    pub sent: SentRequest,
    pub head: ResponseHead,
    /// Up to the 101 head (`download` = 0).
    pub timing: Timing,
    pub tls_info: Option<TlsInfo>,
    pub io: Box<dyn Io>,
    /// Bytes the server sent right after the head (already read off `io`).
    pub leftover: Bytes,
}

/// Opens a `ws://`/`wss://` connection (TLS offering `http/1.1` only; HTTP proxies always
/// via `CONNECT`) and performs the opening handshake: `GET` with the user's headers plus
/// the RFC 6455 ones, the jar's cookies, and the 101 checked (`Sec-WebSocket-Accept`, a
/// subprotocol that was offered). Redirects and auth challenges are not followed: any
/// other status is `ws.handshake_failed`. `settings.timeout_ms` bounds connect +
/// handshake only.
pub async fn connect_upgrade(
    req: &ResolvedRequest,
    opts: &SendOptions,
    cancel: CancellationToken,
) -> Result<Upgraded, HttpError> {
    let handshake = bounded(req.settings.timeout_ms, handshake(req, opts));
    tokio::select! {
        biased;
        () = cancel.cancelled() => Err(HttpError::Cancelled),
        result = handshake => result,
    }
}

async fn handshake(req: &ResolvedRequest, opts: &SendOptions) -> Result<Upgraded, HttpError> {
    let started = Instant::now();
    validate(req)?;
    let mut hop = Hop {
        method: "GET".to_owned(),
        url: request_url(req, &["ws", "wss"])?,
        headers: req.headers.clone(),
        body: None,
        auth: req.auth.clone(),
        digest: None,
    };
    let conn = connect::open(&hop.url, &req.settings, opts, Alpn::Http1).await?;
    let key = new_key()?;
    let Wire {
        url,
        headers,
        origins,
    } = hop.prepare(false, req, opts, &Flavor::Ws(&key))?;
    let target = &url[Position::BeforePath..Position::AfterQuery];
    let mut reply = h1::start(conn.io, &hop.method, target, headers, None).await?;
    if let Some(jar) = &opts.cookies {
        jar.store(&hop.url, &set_cookies(&reply.headers));
    }
    if reply.status != 101 {
        return Err(HttpError::WsHandshake {
            status: reply.status,
        });
    }
    let header = |name: &str| {
        (reply.headers.iter().rev())
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.trim())
    };
    if header("sec-websocket-accept") != Some(accept_key(&key).as_str()) {
        return Err(HttpError::WsAccept);
    }
    if let Some(chosen) = header("sec-websocket-protocol") {
        let offered = (hop.headers.iter())
            .filter(|h| h.name.eq_ignore_ascii_case("sec-websocket-protocol"))
            .flat_map(|h| h.value.split(','))
            .any(|p| p.trim() == chosen);
        if !offered {
            return Err(HttpError::WsSubprotocol {
                protocol: chosen.to_owned(),
            });
        }
    }
    let head = ResponseHead {
        status: reply.status,
        reason: std::mem::take(&mut reply.reason),
        version: HttpVersion::Http11,
        headers: std::mem::take(&mut reply.headers),
    };
    let sent = sent_request(
        hop.method,
        &url,
        HttpVersion::Http11,
        std::mem::take(&mut reply.sent_headers),
        origins,
        0,
    );
    let timing = Timing {
        dns: micros(conn.dns),
        connect: micros(conn.connect),
        tls: micros(conn.tls),
        ttfb: micros(reply.ttfb),
        download: 0,
        total: micros(started.elapsed()),
    };
    let (io, leftover) = reply.into_io();
    Ok(Upgraded {
        sent,
        head,
        timing,
        tls_info: conn.tls_info,
        io,
        leftover: Bytes::from(leftover),
    })
}

/// A fresh `Sec-WebSocket-Key`: 16 random bytes, base64.
fn new_key() -> Result<String, HttpError> {
    let mut bytes = [0u8; 16];
    ring::rand::SystemRandom::new()
        .fill(&mut bytes)
        .map_err(|_| HttpError::Protocol("no system randomness for Sec-WebSocket-Key".into()))?;
    Ok(STANDARD.encode(bytes))
}

/// Largest message a session reads or writes.
pub const MAX_MESSAGE_BYTES: usize = 16 * 1024 * 1024;

/// Largest single frame a session reads.
pub const MAX_FRAME_BYTES: usize = 16 * 1024 * 1024;

const GUID: &str = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11";

/// `Sec-WebSocket-Accept` for the `Sec-WebSocket-Key` `key`: base64(SHA-1(key + GUID)).
pub fn accept_key(key: &str) -> String {
    let mut ctx = ring::digest::Context::new(&ring::digest::SHA1_FOR_LEGACY_USE_ONLY);
    ctx.update(key.as_bytes());
    ctx.update(GUID.as_bytes());
    STANDARD.encode(ctx.finish())
}
