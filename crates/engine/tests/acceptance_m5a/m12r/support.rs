//! Workspace `arch` for the m12r checks, built on the binary's shared builders: a global
//! secret row `token`, collection `Lab` with the HTTP request `Ping` and the MQTT request
//! `Sensors` (broker `127.0.0.1:1`, never reached), open and trusted on an engine.

use std::path::Path;
use std::sync::Arc;

use sendrook_engine::{Engine, EngineShared, SharedOptions};
use sendrook_model::protocol_api::ProtocolRegistry;
use sendrook_model::{Id, Item, MqttSpec, RequestKind, TrustDecision};
use sendrook_storage::SecretStores;
use tempfile::TempDir;

use crate::support::{collection, request, save_workspace, secret_var, workspace};

pub struct Arch {
    pub dir: TempDir,
    pub ws: Id,
    pub ping: Id,
    pub sensors: Id,
}

/// Writes `arch` into a new temp directory.
pub fn arch() -> Arch {
    let ping = request("Ping", "GET", "http://127.0.0.1:1/ping");
    let mut sensors = request("Sensors", "GET", "mqtt://127.0.0.1:1");
    sensors.kind = RequestKind::Mqtt;
    sensors.mqtt = Some(MqttSpec::default());
    let (ping_id, sensors_id) = (ping.id, sensors.id);
    let mut ws = workspace(vec![collection(
        "Lab",
        vec![Item::Request(ping), Item::Request(sensors)],
    )]);
    ws.variables.push(secret_var("token"));
    let dir = tempfile::tempdir().unwrap();
    save_workspace(dir.path(), &ws);
    Arch {
        dir,
        ws: ws.id,
        ping: ping_id,
        sensors: sensors_id,
    }
}

/// Opens and trusts the workspace at `dir` on `engine`.
pub async fn open(engine: &Engine, dir: &Path) {
    engine.open_workspace(dir).await.unwrap();
    engine
        .set_workspace_trust(TrustDecision::Trust)
        .await
        .unwrap();
}

/// A shared engine state over `stores` with `protocols`.
pub fn shared(stores: Arc<dyn SecretStores>, protocols: ProtocolRegistry) -> Arc<EngineShared> {
    EngineShared::new(SharedOptions {
        protocols,
        ..SharedOptions::new(stores)
    })
    .unwrap()
}

/// An engine over `stores` with `protocols`, `arch` open on it.
pub async fn engine_on(
    stores: Arc<dyn SecretStores>,
    protocols: ProtocolRegistry,
) -> (Engine, Arch) {
    let a = arch();
    let engine = Engine::with_shared(shared(stores, protocols));
    open(&engine, a.dir.path()).await;
    (engine, a)
}
