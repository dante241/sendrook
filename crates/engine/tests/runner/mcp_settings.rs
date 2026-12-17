//! MCP server settings and its token's secret scope through the public engine API.
//!
//! Checks:
//! - `secret_key` of `SecretScope::McpServer` = `sendrook/app/mcp_server/token`,
//!   whatever the workspace id and variable key
//! - `set_user_settings_checked` with `mcp_server.port` 80 or 0 fails
//!   `mcp_server.port_invalid {port}` and leaves `settings.json` as it was; 1024 and
//!   65535 are saved
//! - `secret_set` / `secret_reveal` of `SecretScope::McpServer` fail
//!   `secret.not_secret`; the workspace store gets no MCP server token

use std::path::PathBuf;
use std::sync::Arc;

use sendrook_engine::{Engine, EngineShared, SharedOptions};
use sendrook_model::{Id, SecretScope, WorkspaceTemplate};
use sendrook_storage::{MemoryStore, SecretStore, secret_key};
use tempfile::TempDir;

const TOKEN_KEY: &str = "sendrook/app/mcp_server/token";

/// Machine E with settings at `<tmp>/cfg/settings.json`; workspace W at `<tmp>/w`.
struct Fx {
    tmp: TempDir,
    engine: Engine,
    store: Arc<MemoryStore>,
}

impl Fx {
    fn settings_json(&self) -> PathBuf {
        self.tmp.path().join("cfg").join("settings.json")
    }
}

fn machine() -> Fx {
    let tmp = tempfile::tempdir().unwrap();
    let store = Arc::new(MemoryStore::default());
    let options = SharedOptions {
        secret_store: Arc::new(sendrook_storage::OneStore(
            store.clone() as Arc<dyn SecretStore>
        )),
        settings_path: Some(tmp.path().join("cfg").join("settings.json")),
        ..SharedOptions::new(sendrook_test_support::memory_stores())
    };
    let engine = Engine::with_shared(EngineShared::new(options).unwrap());
    Fx { tmp, engine, store }
}

async fn with_workspace() -> Fx {
    let fx = machine();
    fx.engine
        .create_workspace(&fx.tmp.path().join("w"), "Shop", WorkspaceTemplate::Empty)
        .await
        .unwrap();
    fx
}

/// Saves the current settings with `mcp_server` = `{enabled, port}`.
fn save_port(
    engine: &Engine,
    enabled: bool,
    port: u16,
) -> Result<(), sendrook_engine::EngineError> {
    let snapshot = engine.user_settings_snapshot();
    let mut settings = snapshot.settings;
    settings.mcp_server.enabled = enabled;
    settings.mcp_server.port = port;
    engine
        .set_user_settings_checked(settings, snapshot.revision)
        .map(|_| ())
}

// ---- the token's secret key ----

#[test]
fn ac01_c_token_store_key_is_one_machine_key() {
    let (a, b) = (Id::new(), Id::new());
    assert_eq!(
        secret_key(&a, &SecretScope::McpServer, "anything"),
        TOKEN_KEY
    );
    assert_eq!(secret_key(&b, &SecretScope::McpServer, "token"), TOKEN_KEY);
}

// ---- the port bounds ----

#[test]
fn ac01_e_port_outside_1024_to_65535_is_refused_and_the_file_is_kept() {
    let fx = machine();
    save_port(&fx.engine, true, 7800).unwrap();
    let before = std::fs::read(fx.settings_json()).unwrap();
    for port in [80_u16, 0, 1023] {
        let err = save_port(&fx.engine, true, port).unwrap_err();
        assert_eq!(err.code(), "mcp_server.port_invalid", "port {port}");
        let port_text = port.to_string();
        assert_eq!(
            err.args().get("port").map(String::as_str),
            Some(port_text.as_str()),
            "port {port}"
        );
        assert_eq!(
            std::fs::read(fx.settings_json()).unwrap(),
            before,
            "settings.json changed by port {port}"
        );
    }
}

#[test]
fn ac01_e_ports_1024_and_65535_are_saved() {
    let fx = machine();
    for port in [1024_u16, 65535] {
        save_port(&fx.engine, true, port).unwrap();
        assert_eq!(
            fx.engine.user_settings_snapshot().settings.mcp_server.port,
            port
        );
        let text = std::fs::read_to_string(fx.settings_json()).unwrap();
        let json: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(json["mcp_server"]["port"], port, "{text}");
    }
}

// ---- the token is not a workspace secret ----

#[tokio::test(flavor = "multi_thread")]
async fn ac01_f_secret_set_and_reveal_refuse_the_mcp_server_scope() {
    let fx = with_workspace().await;
    let err = fx
        .engine
        .secret_set(SecretScope::McpServer, "token".into(), "t-1".into())
        .await
        .unwrap_err();
    assert_eq!(err.code(), "secret.not_secret");
    assert_eq!(fx.store.get(TOKEN_KEY).unwrap(), None);
    fx.store.set(TOKEN_KEY, "t-0").unwrap();
    let err = fx
        .engine
        .secret_reveal(SecretScope::McpServer, "token".into())
        .await
        .unwrap_err();
    assert_eq!(err.code(), "secret.not_secret");
    assert_eq!(fx.store.get(TOKEN_KEY).unwrap().as_deref(), Some("t-0"));
}
