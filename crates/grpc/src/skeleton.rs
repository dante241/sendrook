//! Example JSON message of a method input type.

use prost_reflect::{DescriptorPool, FieldDescriptor, Kind, MessageDescriptor};
use serde_json::{Map, Value};

use crate::error::GrpcError;

/// Depth at which nested messages stop as `{}`; the input message is depth 0.
const MAX_DEPTH: usize = 3;

/// Pretty (2-space) proto3 JSON example of the input of `path` (`package.Service/Method`).
pub fn of(pool: &DescriptorPool, path: &str) -> Result<String, GrpcError> {
    let input = path
        .split_once('/')
        .and_then(|(service, method)| {
            pool.get_service_by_name(service)?
                .methods()
                .find(|m| m.name() == method)
        })
        .map(|method| method.input())
        .ok_or_else(|| GrpcError::MethodNotFound {
            method: path.to_owned(),
        })?;
    Ok(serde_json::to_string_pretty(&message(&input, 0)).expect("JSON values serialize"))
}

fn message(desc: &MessageDescriptor, depth: usize) -> Value {
    if let Some(value) = well_known(desc.full_name()) {
        return value;
    }
    if depth >= MAX_DEPTH {
        return Value::Object(Map::new());
    }
    let fields = desc
        .fields()
        .filter(|field| match field.containing_oneof() {
            // Only the first field of a oneof.
            Some(oneof) if !oneof.is_synthetic() => {
                oneof.fields().next().map(|f| f.number()) == Some(field.number())
            }
            _ => true,
        });
    let map = fields
        .map(|field| (field.json_name().to_owned(), field_value(&field, depth)))
        .collect();
    Value::Object(map)
}

fn field_value(field: &FieldDescriptor, depth: usize) -> Value {
    if field.is_map() {
        Value::Object(Map::new())
    } else if field.is_list() {
        Value::Array(vec![single(&field.kind(), depth)])
    } else {
        single(&field.kind(), depth)
    }
}

fn single(kind: &Kind, depth: usize) -> Value {
    match kind {
        Kind::Bool => Value::Bool(false),
        Kind::Int64 | Kind::Uint64 | Kind::Sint64 | Kind::Fixed64 | Kind::Sfixed64 => {
            Value::from("0")
        }
        Kind::Double
        | Kind::Float
        | Kind::Int32
        | Kind::Uint32
        | Kind::Sint32
        | Kind::Fixed32
        | Kind::Sfixed32 => Value::from(0),
        Kind::String | Kind::Bytes => Value::from(""),
        Kind::Enum(desc) => desc
            .values()
            .next()
            .map_or(Value::Null, |v| Value::from(v.name())),
        Kind::Message(desc) => message(desc, depth + 1),
    }
}

/// Well-known types whose proto3 JSON is not an object of their fields.
fn well_known(name: &str) -> Option<Value> {
    Some(match name {
        "google.protobuf.Timestamp" => Value::from("1970-01-01T00:00:00Z"),
        "google.protobuf.Duration" => Value::from("0s"),
        "google.protobuf.FieldMask"
        | "google.protobuf.StringValue"
        | "google.protobuf.BytesValue" => Value::from(""),
        "google.protobuf.Int64Value" | "google.protobuf.UInt64Value" => Value::from("0"),
        "google.protobuf.Int32Value"
        | "google.protobuf.UInt32Value"
        | "google.protobuf.FloatValue"
        | "google.protobuf.DoubleValue" => Value::from(0),
        "google.protobuf.BoolValue" => Value::Bool(false),
        "google.protobuf.Value" => Value::Null,
        "google.protobuf.ListValue" => Value::Array(Vec::new()),
        _ => return None,
    })
}

#[cfg(test)]
#[path = "skeleton/tests.rs"]
mod tests;
