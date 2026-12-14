//! gRPC status codes and their standard names.

use std::time::{SystemTime, UNIX_EPOCH};

use http::HeaderMap;
use prost::Message as _;
use sendrook_model::GrpcStatus;
use serde_json::json;
use tonic::metadata::{Binary, MetadataValue};

const NAMES: [&str; 17] = [
    "OK",
    "CANCELLED",
    "UNKNOWN",
    "INVALID_ARGUMENT",
    "DEADLINE_EXCEEDED",
    "NOT_FOUND",
    "ALREADY_EXISTS",
    "PERMISSION_DENIED",
    "RESOURCE_EXHAUSTED",
    "FAILED_PRECONDITION",
    "ABORTED",
    "OUT_OF_RANGE",
    "UNIMPLEMENTED",
    "INTERNAL",
    "UNAVAILABLE",
    "DATA_LOSS",
    "UNAUTHENTICATED",
];

/// Status code of a call that ran out of time.
pub const DEADLINE_EXCEEDED: u32 = 4;
/// Status code of a call that broke inside the client or the server.
pub const INTERNAL: u32 = 13;

/// Microseconds since the Unix epoch: when a status arrived, on the clock of the session log.
fn now_us() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_micros() as u64)
}

/// Standard name of `code`; codes outside the standard set are `UNKNOWN`.
pub fn name(code: u32) -> &'static str {
    NAMES.get(code as usize).copied().unwrap_or("UNKNOWN")
}

/// A status produced by the client itself (no trailers).
pub fn local(code: u32, message: &str) -> GrpcStatus {
    GrpcStatus {
        code,
        name: name(code).to_owned(),
        message: message.to_owned(),
        trailers: Vec::new(),
        details_json: None,
        at_unix_us: now_us(),
    }
}

/// The status in `grpc-status` of trailers (or of a trailers-only response); every
/// entry of `headers` is kept as a trailer.
pub fn from_headers(headers: &HeaderMap) -> Option<GrpcStatus> {
    let status = tonic::Status::from_header_map(headers)?;
    let code = status.code() as u32;
    Some(GrpcStatus {
        code,
        name: name(code).to_owned(),
        message: status.message().to_owned(),
        trailers: pairs(headers),
        details_json: details_json(status.details()),
        at_unix_us: now_us(),
    })
}

/// Status of a response without `grpc-status`, from its HTTP status (gRPC HTTP mapping).
pub fn from_http(status: u16) -> GrpcStatus {
    let code = match status {
        400 => INTERNAL,
        401 => 16,
        403 => 7,
        404 => 12,
        429 | 502..=504 => 14,
        _ => 2,
    };
    local(code, &format!("HTTP status {status}"))
}

/// Header pairs with lowercase names, values decoded lossily.
pub fn pairs(headers: &HeaderMap) -> Vec<(String, String)> {
    headers
        .iter()
        .map(|(name, value)| {
            let value = String::from_utf8_lossy(value.as_bytes()).into_owned();
            (name.as_str().to_owned(), value)
        })
        .collect()
}

/// `google.rpc.Status` of `grpc-status-details-bin`.
#[derive(Clone, PartialEq, prost::Message)]
struct RpcStatus {
    #[prost(int32, tag = "1")]
    code: i32,
    #[prost(string, tag = "2")]
    message: String,
    #[prost(message, repeated, tag = "3")]
    details: Vec<prost_types::Any>,
}

/// `google.rpc.Status` as JSON (`details` keep `@type` and the base64 `value`).
fn details_json(details: &[u8]) -> Option<String> {
    if details.is_empty() {
        return None;
    }
    let status = RpcStatus::decode(details).ok()?;
    let details: Vec<_> = status
        .details
        .iter()
        .map(|any| {
            let value = MetadataValue::<Binary>::from_bytes(&any.value);
            let value = String::from_utf8_lossy(value.as_encoded_bytes()).into_owned();
            json!({"@type": any.type_url, "value": value})
        })
        .collect();
    let value = json!({"code": status.code, "message": status.message, "details": details});
    Some(value.to_string())
}

#[cfg(test)]
#[path = "status/tests.rs"]
mod tests;
