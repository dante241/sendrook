//! Tests of the `token` module: the access token in the machine store and session ids.

use std::sync::Arc;

use regex::Regex;
use sendrook_model::McpServerState;
use sendrook_storage::{MemoryStore, SecretStore, UnavailableStore};
use tokio::net::TcpStream;

use super::{read_token, session_id};
use crate::service::tests::{Fake4, free_port, server_on, settings};
use crate::service::{Activity, McpServer};

const KEY: &str = "sendrook/app/mcp_server/token";

fn token_shape() -> Regex {
    Regex::new("^[A-Za-z0-9_-]{43}$").unwrap()
}

#[test]
fn ac04_b_session_id_is_32_lowercase_hex_and_differs() {
    let hex = Regex::new("^[0-9a-f]{32}$").unwrap();
    let first = session_id();
    let second = session_id();
    assert!(hex.is_match(&first), "{first}");
    assert!(hex.is_match(&second), "{second}");
    assert_ne!(first, second);
}

#[tokio::test]
async fn ac10_a_first_enable_stores_a_base64url_token() {
    let store = Arc::new(MemoryStore::default());
    let (server, _fake) = server_on(Arc::clone(&store));
    let status = server.apply(&settings(), Some(0)).await;
    assert_eq!(status.state, McpServerState::Running);
    let stored = store.get(KEY).unwrap().expect("token stored");
    assert!(token_shape().is_match(&stored), "{stored}");
    assert_eq!(server.token().await.unwrap(), stored);
}

#[tokio::test]
async fn ac10_b_token_stays_out_of_settings_and_files() {
    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(MemoryStore::default());
    let (server, _fake) = server_on(Arc::clone(&store));
    let wanted = settings();
    let status = server.apply(&wanted, Some(0)).await;
    let token = server.token().await.unwrap();
    let path = dir.path().join("settings.json");
    std::fs::write(&path, serde_json::to_vec(&wanted).unwrap()).unwrap();
    std::fs::write(
        dir.path().join("status.json"),
        serde_json::to_vec(&status).unwrap(),
    )
    .unwrap();
    let activity = serde_json::to_vec(&server.activity()).unwrap();
    std::fs::write(dir.path().join("activity.json"), activity).unwrap();
    for entry in std::fs::read_dir(dir.path()).unwrap() {
        let text = std::fs::read_to_string(entry.unwrap().path()).unwrap();
        assert!(!text.contains(&token), "{text}");
    }
    assert_eq!(store.get(KEY).unwrap().as_deref(), Some(token.as_str()));
}

#[tokio::test]
async fn ac10_c_token_survives_restart_and_a_new_server() {
    let store = Arc::new(MemoryStore::default());
    let (server, _fake) = server_on(Arc::clone(&store));
    server.apply(&settings(), Some(0)).await;
    let token = server.token().await.unwrap();
    server.stop().await;
    server.apply(&settings(), Some(0)).await;
    assert_eq!(server.token().await.unwrap(), token);
    drop(server);
    let (again, _fake) = server_on(Arc::clone(&store));
    again.apply(&settings(), Some(0)).await;
    assert_eq!(again.token().await.unwrap(), token);
}

#[tokio::test]
async fn ac10_d_reset_token_replaces_the_stored_value() {
    let store = Arc::new(MemoryStore::default());
    let (server, _fake) = server_on(Arc::clone(&store));
    server.apply(&settings(), Some(0)).await;
    let old = server.token().await.unwrap();
    let new = server.reset_token().await.unwrap();
    assert_ne!(new, old);
    assert!(token_shape().is_match(&new), "{new}");
    assert_eq!(store.get(KEY).unwrap().as_deref(), Some(new.as_str()));
    assert_eq!(read_token(store.as_ref()).await.unwrap(), new);
}

#[tokio::test]
async fn ac10_e_unavailable_store_is_error_without_listener() {
    let activity = Arc::new(Activity::new());
    let tools = Arc::new(Fake4 {
        activity: Arc::clone(&activity),
        calls: Default::default(),
        cancelled: Default::default(),
    });
    let server = McpServer::new(tools, Arc::new(UnavailableStore), activity);
    let port = free_port();
    let status = server.apply(&settings(), Some(port)).await;
    assert_eq!(status.state, McpServerState::Error, "{status:?}");
    assert_eq!(status.addr, None);
    assert_eq!(
        status.error.map(|e| e.code).as_deref(),
        Some("mcp_server.token_unavailable")
    );
    assert!(TcpStream::connect(("127.0.0.1", port)).await.is_err());
    let err = server.token().await.unwrap_err();
    assert_eq!(err.code(), "mcp_server.token_unavailable");
}

#[tokio::test]
async fn read_token_needs_a_stored_token() {
    let empty = MemoryStore::default();
    let err = read_token(&empty).await.unwrap_err();
    assert_eq!(err.code(), "mcp_server.token_unavailable");
    let err = read_token(&UnavailableStore).await.unwrap_err();
    assert_eq!(err.code(), "mcp_server.token_unavailable");
}
