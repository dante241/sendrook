//! Own HTTP/1.1 codec: the request head is written byte-exact (user casing, order,
//! duplicates); the response is parsed with `httparse`.

use std::io;
use std::time::{Duration, Instant};

use sendrook_model::HttpVersion;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

use crate::spill::SpillWriter;
use crate::{Exchanged, HttpError, Io};

const MAX_HEADERS: usize = 256;
/// Upper bound for a response head; a peer that never ends its head cannot exhaust memory.
const MAX_HEAD_BYTES: usize = 256 * 1024;

/// Where body bytes go as they are read: memory/disk (`SpillWriter`) or a stream.
pub(crate) trait Sink {
    async fn put(&mut self, bytes: &[u8]) -> Result<(), HttpError>;
}

/// A response whose head has been read; the body (if any) is still on the wire.
pub(crate) struct Started {
    pub status: u16,
    pub reason: String,
    pub headers: Vec<(String, String)>,
    pub sent_headers: Vec<(String, String)>,
    pub body_size: u64,
    pub ttfb: Duration,
    header_bytes: u64,
    first_byte: Instant,
    /// HEAD, 1xx, 204, 304: no body, whatever the headers announce.
    no_body: bool,
    conn: Conn,
}

/// Writes the request and reads the final response head. `target` is the request-target:
/// origin-form (`/path?q`) or, via an HTTP proxy, absolute-form (`http://host/path?q`).
pub(crate) async fn start(
    io: Box<dyn Io>,
    method: &str,
    target: &str,
    headers: Vec<(String, String)>,
    body: Option<&[u8]>,
) -> Result<Started, HttpError> {
    let mut wire = format!("{method} {target} HTTP/1.1\r\n").into_bytes();
    for (name, value) in &headers {
        wire.extend_from_slice(name.as_bytes());
        wire.extend_from_slice(b": ");
        wire.extend_from_slice(value.as_bytes());
        wire.extend_from_slice(b"\r\n");
    }
    wire.extend_from_slice(b"\r\n");
    let body_size = body.map_or(0, <[u8]>::len) as u64;
    if let Some(body) = body {
        wire.extend_from_slice(body);
    }

    let started = Instant::now();
    let mut conn = Conn {
        io,
        buf: Vec::new(),
    };
    conn.io.write_all(&wire).await?;
    conn.io.flush().await?;

    let head = conn.read_head().await?;
    Ok(Started {
        no_body: method.eq_ignore_ascii_case("HEAD")
            || head.status / 100 == 1
            || head.status == 204
            || head.status == 304,
        status: head.status,
        reason: head.reason,
        headers: head.headers,
        sent_headers: headers,
        body_size,
        ttfb: head.first_byte.duration_since(started),
        header_bytes: head.size,
        first_byte: head.first_byte,
        conn,
    })
}

impl Started {
    /// Reads the whole body, buffered in memory up to `spill_bytes`, then on disk.
    pub(crate) async fn finish(mut self, spill_bytes: u64) -> Result<Exchanged, HttpError> {
        let mut body = SpillWriter::new(spill_bytes);
        self.read_body(&mut body).await?;
        Ok(Exchanged {
            version: HttpVersion::Http11,
            status: self.status,
            reason: self.reason,
            headers: self.headers,
            header_bytes: self.header_bytes,
            body,
            sent_headers: self.sent_headers,
            body_size: self.body_size,
            ttfb: self.ttfb,
            download: self.first_byte.elapsed(),
        })
    }

    /// Moves the body (transfer framing removed) into `sink` as it arrives.
    pub(crate) async fn read_body<S: Sink>(&mut self, sink: &mut S) -> Result<(), HttpError> {
        let header = |name: &str| {
            self.headers
                .iter()
                .rev()
                .find(|(n, _)| n.eq_ignore_ascii_case(name))
                .map(|(_, v)| v.as_str())
        };
        let chunked = header("transfer-encoding").is_some_and(|v| {
            v.rsplit(',')
                .next()
                .is_some_and(|c| c.trim().eq_ignore_ascii_case("chunked"))
        });
        let content_length = header("content-length")
            .map(|v| v.trim().parse::<u64>())
            .transpose()
            .map_err(|_| HttpError::Protocol("invalid Content-Length".into()))?;
        if self.no_body {
            Ok(())
        } else if chunked {
            self.conn.read_chunked(sink).await
        } else if let Some(len) = content_length {
            self.conn.copy_exact(len, sink).await
        } else {
            self.conn.read_to_close(sink).await
        }
    }

    /// The connection and the bytes already read past the head (after a 101).
    pub(crate) fn into_io(self) -> (Box<dyn Io>, Vec<u8>) {
        (self.conn.io, self.conn.buf)
    }
}

struct Head {
    status: u16,
    reason: String,
    headers: Vec<(String, String)>,
    size: u64,
    first_byte: Instant,
}

struct Conn {
    io: Box<dyn Io>,
    /// Received but not yet consumed bytes.
    buf: Vec<u8>,
}

impl Conn {
    /// Reads more bytes into `buf`; returns how many (0 = EOF).
    async fn fill(&mut self) -> Result<usize, HttpError> {
        let mut chunk = [0u8; 8192];
        let n = self.io.read(&mut chunk).await?;
        self.buf.extend_from_slice(&chunk[..n]);
        Ok(n)
    }

    async fn fill_or_eof(&mut self, what: &str) -> Result<(), HttpError> {
        match self.fill().await? {
            0 => Err(HttpError::Protocol(format!(
                "connection closed while reading {what}"
            ))),
            _ => Ok(()),
        }
    }

    /// Reads the final (non-1xx) response head.
    async fn read_head(&mut self) -> Result<Head, HttpError> {
        let mut first_byte = None;
        loop {
            if !self.buf.is_empty() {
                let mut slots = [httparse::EMPTY_HEADER; MAX_HEADERS];
                let mut parsed = httparse::Response::new(&mut slots);
                let status = parsed
                    .parse(&self.buf)
                    .map_err(|e| HttpError::Protocol(e.to_string()))?;
                if let httparse::Status::Complete(len) = status {
                    let code = parsed.code.unwrap_or(0);
                    let head = Head {
                        status: code,
                        reason: parsed.reason.unwrap_or("").to_owned(),
                        headers: parsed
                            .headers
                            .iter()
                            .map(|h| {
                                (
                                    h.name.to_owned(),
                                    String::from_utf8_lossy(h.value).into_owned(),
                                )
                            })
                            .collect(),
                        size: len as u64,
                        first_byte: first_byte.unwrap_or_else(Instant::now),
                    };
                    self.buf.drain(..len);
                    // Interim 1xx responses (except 101) precede the real one.
                    if code / 100 == 1 && code != 101 {
                        continue;
                    }
                    return Ok(head);
                }
            }
            if self.buf.len() > MAX_HEAD_BYTES {
                return Err(HttpError::Protocol(format!(
                    "response head exceeds {MAX_HEAD_BYTES} bytes"
                )));
            }
            self.fill_or_eof("the response head").await?;
            first_byte.get_or_insert_with(Instant::now);
        }
    }

    async fn take(&mut self, n: usize) -> Result<Vec<u8>, HttpError> {
        while self.buf.len() < n {
            self.fill_or_eof("the response body").await?;
        }
        let rest = self.buf.split_off(n);
        Ok(std::mem::replace(&mut self.buf, rest))
    }

    /// Moves exactly `n` body bytes into `sink`, never holding more than one read in memory.
    async fn copy_exact<S: Sink>(&mut self, mut n: u64, sink: &mut S) -> Result<(), HttpError> {
        loop {
            let available = usize::try_from(n).map_or(self.buf.len(), |n| n.min(self.buf.len()));
            sink.put(&self.buf[..available]).await?;
            self.buf.drain(..available);
            n -= available as u64;
            if n == 0 {
                return Ok(());
            }
            self.fill_or_eof("the response body").await?;
        }
    }

    /// One line without its CRLF.
    async fn line(&mut self) -> Result<Vec<u8>, HttpError> {
        loop {
            if let Some(pos) = self.buf.windows(2).position(|w| w == b"\r\n") {
                let mut line = self.take(pos + 2).await?;
                line.truncate(pos);
                return Ok(line);
            }
            self.fill_or_eof("a chunked body").await?;
        }
    }

    async fn read_chunked<S: Sink>(&mut self, sink: &mut S) -> Result<(), HttpError> {
        loop {
            let line = self.line().await?;
            let size = std::str::from_utf8(&line)
                .ok()
                .and_then(|l| l.split(';').next())
                .and_then(|s| u64::from_str_radix(s.trim(), 16).ok())
                .ok_or_else(|| HttpError::Protocol("invalid chunk size".into()))?;
            if size == 0 {
                // Trailers end with an empty line.
                while !self.line().await?.is_empty() {}
                return Ok(());
            }
            self.copy_exact(size, sink).await?;
            if !self.line().await?.is_empty() {
                return Err(HttpError::Protocol("missing CRLF after chunk".into()));
            }
        }
    }

    async fn read_to_close<S: Sink>(&mut self, sink: &mut S) -> Result<(), HttpError> {
        loop {
            sink.put(&self.buf).await?;
            self.buf.clear();
            match self.fill().await {
                Ok(0) => return Ok(()),
                Ok(_) => {}
                // Peers often close TLS without close_notify; the body still ended.
                Err(HttpError::Io(e)) if e.kind() == io::ErrorKind::UnexpectedEof => return Ok(()),
                Err(e) => return Err(e),
            }
        }
    }
}
