//! The protocols the composition roots register with the engine.

use std::sync::Arc;

use sendrook_model::protocol_api::ProtocolRegistry;
use sendrook_proto_mqtt::MqttProtocol;

/// Every protocol crate of the app and the CLI, one per request kind.
pub fn registry() -> ProtocolRegistry {
    let mut registry = ProtocolRegistry::default();
    registry.register(Arc::new(MqttProtocol::default()));
    registry
}
