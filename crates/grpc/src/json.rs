//! Proto3 canonical JSON to and from dynamic messages.

use prost_reflect::{DynamicMessage, MessageDescriptor};

use crate::error::GrpcError;

/// Parses proto3 JSON `text` as a `desc` message; unknown fields are an error.
pub fn to_message(desc: MessageDescriptor, text: &str) -> Result<DynamicMessage, GrpcError> {
    let invalid = |e: serde_json::Error| GrpcError::MessageInvalid {
        line: u32::try_from(e.line()).unwrap_or(u32::MAX),
        column: u32::try_from(e.column()).unwrap_or(u32::MAX),
        message: e.to_string(),
    };
    let mut de = serde_json::Deserializer::from_str(text);
    let message = DynamicMessage::deserialize(desc, &mut de).map_err(invalid)?;
    de.end().map_err(invalid)?;
    Ok(message)
}

/// Canonical proto3 JSON of `message`.
pub fn to_json(message: &DynamicMessage) -> String {
    serde_json::to_string(message).expect("a dynamic message always serializes to JSON")
}

#[cfg(test)]
#[path = "json/tests.rs"]
mod tests;
