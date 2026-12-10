//! Body handling shared by h1 and h2: request bodies to wire bytes, response bodies
//! from wire bytes (Content-Encoding decode, bounded memory with spill to disk).

use std::collections::hash_map::RandomState;
use std::hash::BuildHasher;
use std::io::{ErrorKind, Read, Write};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use sendrook_model::{RawLang, ResolvedBody, ResolvedPartValue, ResponseBody};

use crate::HttpError;
use crate::spill::SpillWriter;

/// Encoded request body plus the Content-Type it implies (auto header).
pub(crate) struct Encoded {
    pub bytes: Vec<u8>,
    pub content_type: Option<String>,
}

const FORM_CONTENT_TYPE: &str = "application/x-www-form-urlencoded";

/// The Content-Type `encode` will give `body`, without encoding it: `None` = no
/// Content-Type header, `Some(None)` = one whose value is only known once encoded
/// (multipart boundary).
pub(crate) fn declared_content_type(body: &ResolvedBody) -> Option<Option<String>> {
    match body {
        ResolvedBody::None | ResolvedBody::Binary(_) => None,
        ResolvedBody::Raw { lang, .. } => Some(Some(raw_content_type(*lang).to_owned())),
        ResolvedBody::FormUrlencoded(_) => Some(Some(FORM_CONTENT_TYPE.to_owned())),
        ResolvedBody::Multipart(_) => Some(None),
    }
}

/// The byte length `encode` will give `body` when it is known without reading files
/// or picking a multipart boundary.
pub(crate) fn declared_length(body: &ResolvedBody) -> Option<String> {
    match body {
        ResolvedBody::Raw { text, .. } => Some(text.len().to_string()),
        ResolvedBody::FormUrlencoded(fields) => Some(form_encode(fields).len().to_string()),
        _ => None,
    }
}

/// `None` means the request has no body at all.
pub(crate) async fn encode(body: &ResolvedBody) -> Result<Option<Encoded>, HttpError> {
    let encoded = match body {
        ResolvedBody::None => return Ok(None),
        ResolvedBody::Raw { lang, text } => Encoded {
            bytes: text.as_bytes().to_vec(),
            content_type: Some(raw_content_type(*lang).to_owned()),
        },
        ResolvedBody::FormUrlencoded(fields) => Encoded {
            bytes: form_encode(fields).into_bytes(),
            content_type: Some(FORM_CONTENT_TYPE.to_owned()),
        },
        ResolvedBody::Multipart(parts) => {
            let boundary = format!(
                "sendrook-{:016x}{:016x}",
                RandomState::new().hash_one(1u8),
                RandomState::new().hash_one(2u8)
            );
            let mut bytes = Vec::new();
            for part in parts {
                bytes.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
                let disposition = format!(
                    "Content-Disposition: form-data; name=\"{}\"",
                    escape(&part.name)
                );
                bytes.extend_from_slice(disposition.as_bytes());
                match &part.value {
                    ResolvedPartValue::Text(value) => {
                        bytes.extend_from_slice(b"\r\n\r\n");
                        bytes.extend_from_slice(value.as_bytes());
                    }
                    ResolvedPartValue::File {
                        path,
                        file_name,
                        content_type,
                    } => {
                        let content_type = content_type.clone().unwrap_or_else(|| {
                            mime_guess::from_path(file_name)
                                .first_or_octet_stream()
                                .to_string()
                        });
                        let head = format!(
                            "; filename=\"{}\"\r\nContent-Type: {content_type}\r\n\r\n",
                            escape(file_name)
                        );
                        bytes.extend_from_slice(head.as_bytes());
                        bytes.extend_from_slice(&read_file(path).await?);
                    }
                }
                bytes.extend_from_slice(b"\r\n");
            }
            bytes.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
            Encoded {
                bytes,
                content_type: Some(format!("multipart/form-data; boundary={boundary}")),
            }
        }
        ResolvedBody::Binary(path) => Encoded {
            bytes: read_file(path).await?,
            content_type: None,
        },
    };
    Ok(Some(encoded))
}

/// `application/x-www-form-urlencoded` pairs with a space as `%20` (not `+`), like the
/// cURL export, so both decode identically and the exported payload is the wire body.
fn form_encode(fields: &[(String, String)]) -> String {
    url::form_urlencoded::Serializer::new(String::new())
        .extend_pairs(fields)
        .finish()
        // A literal `+` is already `%2B`, so every `+` left is an encoded space.
        .replace('+', "%20")
}

fn raw_content_type(lang: RawLang) -> &'static str {
    match lang {
        RawLang::Json => "application/json",
        RawLang::Xml => "application/xml",
        RawLang::Text => "text/plain",
        RawLang::Html => "text/html",
        RawLang::Javascript => "application/javascript",
    }
}

/// Quoted-string escaping for multipart names (HTML form-data rules).
fn escape(s: &str) -> String {
    s.replace('"', "%22")
        .replace('\r', "%0D")
        .replace('\n', "%0A")
}

async fn read_file(path: &Path) -> Result<Vec<u8>, HttpError> {
    tokio::fs::read(path)
        .await
        .map_err(|source| HttpError::ReadFile {
            path: path.to_path_buf(),
            source,
        })
}

/// Decoded response body, the coding that was removed, and the stored body.
pub(crate) struct Decoded {
    pub body: ResponseBody,
    pub encoding: Option<String>,
    pub size: u64,
    /// The bytes as received, kept only when `encoding` is set.
    pub wire: Option<ResponseBody>,
}

/// Turns the received wire body into the response body. Without a (known) coding, or
/// without `decompress`, the wire bytes are the body. Otherwise they are streamed through
/// the decoder into a new `SpillWriter` on a blocking thread and the wire buffer is kept
/// as the wire body. An empty body (HEAD, 204, 304, `Content-Length: 0`) reports no encoding.
///
/// If this future is dropped (cancel/timeout) the decoder stops at its next chunk and both
/// spill files are deleted: files are only kept (`into_body`) once the result is delivered.
pub(crate) async fn finish(
    headers: &[(String, String)],
    mut wire: SpillWriter,
    spill_bytes: u64,
    decompress: bool,
) -> Result<Decoded, HttpError> {
    let coding = headers
        .iter()
        .rev()
        .find(|(n, _)| n.eq_ignore_ascii_case("content-encoding"))
        .filter(|_| decompress && wire.len() > 0)
        .map(|(_, v)| v.trim().to_ascii_lowercase())
        .filter(|c| is_known_coding(c));
    let Some(coding) = coding else {
        let size = wire.len();
        return Ok(Decoded {
            body: wire.into_body()?,
            encoding: None,
            size,
            wire: None,
        });
    };
    let guard = StopOnDrop(Arc::default());
    let stop = guard.0.clone();
    let (decoded, wire, coding) = tokio::task::spawn_blocking(move || {
        let mut decoded = SpillWriter::new(spill_bytes);
        {
            let reader = wire.reader()?;
            let mut decoder: Box<dyn Read + '_> = match coding.as_str() {
                "deflate" => Box::new(flate2::read::ZlibDecoder::new(reader)),
                "br" => Box::new(brotli::Decompressor::new(reader, 4096)),
                _ => Box::new(flate2::read::MultiGzDecoder::new(reader)),
            };
            let mut chunk = vec![0u8; 64 * 1024];
            loop {
                if stop.load(Ordering::Relaxed) {
                    return Err(HttpError::Body("decoding abandoned".into()));
                }
                let n = match decoder.read(&mut chunk) {
                    Ok(0) => break,
                    Ok(n) => n,
                    Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                    Err(e) => {
                        return Err(HttpError::Body(format!("cannot decode response: {e}")));
                    }
                };
                // Disk errors are I/O errors, not decode errors.
                decoded.write_all(&chunk[..n])?;
            }
        }
        Ok((decoded, wire, coding))
    })
    .await
    .map_err(|e| HttpError::Body(format!("decoder task failed: {e}")))??;
    // Kept alive across the await above; dropping it now is harmless.
    drop(guard);
    let size = decoded.len();
    Ok(Decoded {
        body: decoded.into_body()?,
        encoding: Some(coding),
        size,
        wire: Some(wire.into_body()?),
    })
}

/// A content coding the transport decodes.
fn is_known_coding(coding: &str) -> bool {
    matches!(coding, "gzip" | "x-gzip" | "deflate" | "br")
}

/// Tells the blocking decoder to stop when the awaiting future goes away.
struct StopOnDrop(Arc<AtomicBool>);

impl Drop for StopOnDrop {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}
