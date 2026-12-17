//! The errors of an MQTT session, with their stable codes.

use std::collections::BTreeMap;

use sendrook_model::ErrorInfo;
use sendrook_model::protocol_api::ProtocolError;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub(crate) enum Error {
    #[error("the MQTT broker refused the connection ({code}): {reason}")]
    ConnectRefused { code: u8, reason: String },
    #[error("no CONNACK within {ms} ms")]
    ConnackTimeout { ms: u64 },
    #[error("invalid MQTT packet: {preview}")]
    PacketInvalid { preview: String },
    #[error("MQTT packet of {bytes} bytes is above the limit of {max}")]
    PayloadTooLarge { bytes: u64, max: u64 },
    #[error("no PINGRESP for {ms} ms")]
    PingTimeout { ms: u64 },
    #[error("invalid MQTT topic {topic}")]
    TopicInvalid { topic: String },
    #[error("invalid MQTT topic filter {filter}")]
    FilterInvalid { filter: String },
    #[error("invalid MQTT QoS {qos}")]
    QosInvalid { qos: u8 },
    #[error("MQTT 3.1.1 needs a client id unless clean session is on")]
    ClientIdRequired,
    /// A JSON publish payload that does not parse.
    #[error("message is not valid JSON at {line}:{column}")]
    JsonInvalid { line: usize, column: usize },
    /// A binary publish payload that is not base64.
    #[error("binary message is not valid base64")]
    BinaryInvalid,
}

impl Error {
    pub(crate) fn code(&self) -> &'static str {
        match self {
            Self::ConnectRefused { .. } => "mqtt.connect_refused",
            Self::ConnackTimeout { .. } => "mqtt.connack_timeout",
            Self::PacketInvalid { .. } => "mqtt.packet_invalid",
            Self::PayloadTooLarge { .. } => "mqtt.payload_too_large",
            Self::PingTimeout { .. } => "mqtt.ping_timeout",
            Self::TopicInvalid { .. } => "mqtt.topic_invalid",
            Self::FilterInvalid { .. } => "mqtt.filter_invalid",
            Self::QosInvalid { .. } => "mqtt.qos_invalid",
            Self::ClientIdRequired => "mqtt.client_id_required",
            Self::JsonInvalid { .. } => "ws.json_invalid",
            Self::BinaryInvalid => "ws.binary_invalid",
        }
    }

    fn pairs(&self) -> Vec<(&'static str, String)> {
        match self {
            Self::ConnectRefused { code, reason } => {
                vec![("code", code.to_string()), ("reason", reason.clone())]
            }
            Self::ConnackTimeout { ms } | Self::PingTimeout { ms } => {
                vec![("ms", ms.to_string())]
            }
            Self::PacketInvalid { preview } => vec![("preview", preview.clone())],
            Self::PayloadTooLarge { bytes, max } => {
                vec![("bytes", bytes.to_string()), ("max", max.to_string())]
            }
            Self::TopicInvalid { topic } => vec![("topic", topic.clone())],
            Self::FilterInvalid { filter } => vec![("filter", filter.clone())],
            Self::QosInvalid { qos } => vec![("qos", qos.to_string())],
            Self::JsonInvalid { line, column } => {
                vec![("line", line.to_string()), ("column", column.to_string())]
            }
            Self::ClientIdRequired | Self::BinaryInvalid => Vec::new(),
        }
    }

    /// The message arguments, by name.
    pub(crate) fn args(&self) -> BTreeMap<String, String> {
        (self.pairs().into_iter())
            .map(|(k, v)| (k.to_owned(), v))
            .collect()
    }

    /// The user can fix it in the request or the message.
    fn user_fixable(&self) -> bool {
        matches!(
            self,
            Self::TopicInvalid { .. }
                | Self::FilterInvalid { .. }
                | Self::QosInvalid { .. }
                | Self::ClientIdRequired
                | Self::JsonInvalid { .. }
                | Self::BinaryInvalid
        )
    }

    /// How a session that ends with this error reports it.
    pub(crate) fn info(&self) -> ErrorInfo {
        ErrorInfo {
            code: self.code().into(),
            message: self.to_string(),
            detail: self.args(),
        }
    }
}

impl From<Error> for ProtocolError {
    fn from(e: Error) -> Self {
        ProtocolError {
            code: e.code(),
            args: e.pairs(),
            message: e.to_string(),
            user_fixable: e.user_fixable(),
        }
    }
}
