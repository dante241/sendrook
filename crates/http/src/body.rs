//! Body handling shared by h1 and h2: request bodies to wire bytes, response bodies
//! from wire bytes (Content-Encoding decode + spill to disk).

use std::collections::hash_map::RandomState;
use std::hash::BuildHasher;
use std::io::{Read, Write};
use std::path::Path;

use sendrook_model::{RawLang, ResolvedBody, ResolvedPartValue, ResponseBody};

use crate::HttpError;

/// Encoded request body plus the Content-Type it implies (auto header).
pub(crate) struct Encoded {
    pub bytes: Vec<u8>,
    pub content_type: Option<String>,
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
            bytes: url::form_urlencoded::Serializer::new(String::new())
                .extend_pairs(fields)
                .finish()
                .into_bytes(),
            content_type: Some("application/x-www-form-urlencoded".to_owned()),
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
                    ResolvedPartValue::File { path, content_type } => {
                        let file_name = path
                            .file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_default();
                        let content_type = content_type.clone().unwrap_or_else(|| {
                            mime_guess::from_path(path)
                                .first_or_octet_stream()
                                .to_string()
                        });
                        let head = format!(
                            "; filename=\"{}\"\r\nContent-Type: {content_type}\r\n\r\n",
                            escape(&file_name)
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
}

/// Removes a gzip/deflate/br Content-Encoding, then keeps the body in memory or, when
/// larger than `spill_bytes`, in a persisted temp file. An empty body (HEAD, 204, 304,
/// `Content-Length: 0`) has nothing to decode and reports no encoding.
pub(crate) fn decode(
    headers: &[(String, String)],
    wire: Vec<u8>,
    spill_bytes: u64,
) -> Result<Decoded, HttpError> {
    let coding = headers
        .iter()
        .rev()
        .find(|(n, _)| n.eq_ignore_ascii_case("content-encoding"))
        .filter(|_| !wire.is_empty())
        .map(|(_, v)| v.trim().to_ascii_lowercase());
    let decode_err = |e: std::io::Error| HttpError::Body(format!("cannot decode response: {e}"));
    let mut decoded = Vec::new();
    let encoding = match coding.as_deref() {
        Some(c @ ("gzip" | "x-gzip")) => {
            flate2::read::MultiGzDecoder::new(wire.as_slice())
                .read_to_end(&mut decoded)
                .map_err(decode_err)?;
            Some(c.to_owned())
        }
        Some("deflate") => {
            flate2::read::ZlibDecoder::new(wire.as_slice())
                .read_to_end(&mut decoded)
                .map_err(decode_err)?;
            Some("deflate".to_owned())
        }
        Some("br") => {
            brotli::Decompressor::new(wire.as_slice(), 4096)
                .read_to_end(&mut decoded)
                .map_err(decode_err)?;
            Some("br".to_owned())
        }
        _ => {
            decoded = wire;
            None
        }
    };

    let size = decoded.len() as u64;
    let body = if size > spill_bytes {
        let mut file = tempfile::Builder::new().prefix("sendrook-").tempfile()?;
        file.write_all(&decoded)?;
        let path = file
            .into_temp_path()
            .keep()
            .map_err(|e| HttpError::Io(e.error))?;
        ResponseBody::File(path)
    } else {
        ResponseBody::Memory(decoded)
    };
    Ok(Decoded {
        body,
        encoding,
        size,
    })
}
