//! The server settings, its secret scope and its state and outcome names through serde,
//! and the port bounds of saving the user settings.
//!
//! | Clause | Test |
//! |---|---|
//! | AC-01.a | `ac01_a_settings_without_mcp_server_read_default_and_write_none` |
//! | AC-01.b | `ac01_b_mcp_server_round_trip_keeps_unknown_keys` |
//! | AC-01.c | `ac01_c_mcp_server_secret_scope_json` |
//! | AC-01.d | `ac01_d_state_and_outcome_names` |
//! | AC-01.e | `ac01_e_port_below_1024_is_refused_and_bounds_are_saved` |

use std::fs;

use sendrook_model::{
    MCP_SERVER_DEFAULT_PORT, McpOutcome, McpServerSettings, McpServerState, SecretScope,
    UserSettings,
};
use serde_json::{Value, json};

use super::support::{Machine, args, fail, must};

#[test]
fn ac01_a_settings_without_mcp_server_read_default_and_write_none() {
    let old: UserSettings = serde_json::from_str("{}").unwrap();
    assert_eq!(old.mcp_server, McpServerSettings::default());
    assert!(!old.mcp_server.enabled);
    assert_eq!(old.mcp_server.port, 7731);
    assert_eq!(MCP_SERVER_DEFAULT_PORT, 7731);
    let written = serde_json::to_value(&old).unwrap();
    assert!(written.get("mcp_server").is_none(), "{written}");
}

#[test]
fn ac01_b_mcp_server_round_trip_keeps_unknown_keys() {
    let s: UserSettings =
        serde_json::from_value(json!({"mcp_server": {"enabled": true, "port": 7800, "x": 1}}))
            .unwrap();
    assert!(s.mcp_server.enabled);
    assert_eq!(s.mcp_server.port, 7800);
    let back = serde_json::to_value(&s).unwrap();
    assert_eq!(
        back["mcp_server"],
        json!({"enabled": true, "port": 7800, "x": 1})
    );
    let again: UserSettings = serde_json::from_value(back).unwrap();
    assert_eq!(again, s);
    let only: UserSettings =
        serde_json::from_value(json!({"mcp_server": {"enabled": true}})).unwrap();
    assert!(only.mcp_server.enabled);
    assert_eq!(only.mcp_server.port, 7731);
}

#[test]
fn ac01_c_mcp_server_secret_scope_json() {
    assert_eq!(
        serde_json::to_value(SecretScope::McpServer).unwrap(),
        json!({"type": "mcp_server"})
    );
    assert_eq!(
        serde_json::from_value::<SecretScope>(json!({"type": "mcp_server"})).unwrap(),
        SecretScope::McpServer
    );
}

#[test]
fn ac01_d_state_and_outcome_names() {
    for (s, name) in [
        (McpServerState::Off, "off"),
        (McpServerState::Running, "running"),
        (McpServerState::Error, "error"),
    ] {
        assert_eq!(serde_json::to_value(s).unwrap(), json!(name));
        assert_eq!(
            serde_json::from_value::<McpServerState>(json!(name)).unwrap(),
            s
        );
    }
    for (o, name) in [
        (McpOutcome::Ok, "ok"),
        (McpOutcome::Denied, "denied"),
        (McpOutcome::Timeout, "timeout"),
        (McpOutcome::Cancelled, "cancelled"),
        (McpOutcome::Error, "error"),
    ] {
        assert_eq!(serde_json::to_value(&o).unwrap(), json!(name));
        assert_eq!(
            serde_json::from_value::<McpOutcome>(json!(name)).unwrap(),
            o
        );
    }
}

#[test]
fn ac01_e_port_below_1024_is_refused_and_bounds_are_saved() {
    let m = Machine::new();
    let engine = m.engine();
    let save = |port: u16| {
        let snap = engine.user_settings_snapshot();
        let mut s = snap.settings;
        s.mcp_server.port = port;
        engine.set_user_settings_checked(s, snap.revision)
    };
    // A first save so the file exists.
    must(save(7731));
    for port in [80u16, 0] {
        let before = fs::read(m.settings_file()).ok();
        let (code, a) = fail(save(port));
        assert_eq!(code, "mcp_server.port_invalid", "port {port}");
        assert_eq!(a, args(&[("port", &port.to_string())]));
        assert_eq!(fs::read(m.settings_file()).ok(), before, "port {port}");
    }
    for port in [1024u16, 65535] {
        must(save(port));
        assert_eq!(engine.user_settings().mcp_server.port, port);
        let file: Value = serde_json::from_slice(&fs::read(m.settings_file()).unwrap()).unwrap();
        assert_eq!(file["mcp_server"]["port"], json!(port));
    }
}
