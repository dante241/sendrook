//! The MQTT dialect: CONNECT, publish, subscribe and acks over a raw stream or a
//! WebSocket, without IO.

mod codec;

/// The state of an MQTT session.
pub(crate) struct MqttState;

#[cfg(test)]
mod tests;
