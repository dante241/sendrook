//! Serde shape of the MCP server model: `UserSettings.mcp_server`, the `McpServer`
//! secret scope and the state / outcome strings. Pure values only.
//!
//! Checks:
//! - settings without `mcp_server` read as the default (`enabled false`,
//!   `port 7731`) and write no `mcp_server` key
//! - enabled + port + an unknown key round-trip; a missing port reads 7731
//! - `SecretScope::McpServer` ↔ `{"type":"mcp_server"}` (the `secret_key`
//!   half is a runner test)
//! - `McpServerState` and `McpOutcome` snake_case strings
//! - `McpAsk` / `McpActivity` without `in_app` read `false`; `true` round-trips

use serde_json::{Value, json};

use super::*;
use crate::{SecretScope, UserSettings};

fn settings(value: Value) -> UserSettings {
    serde_json::from_value(value).unwrap()
}

// ---- the default settings ----

#[test]
fn ac01_a_settings_without_mcp_server_read_the_default_and_write_no_key() {
    let read = settings(json!({}));
    assert_eq!(read.mcp_server, McpServerSettings::default());
    assert!(!read.mcp_server.enabled);
    assert_eq!(read.mcp_server.port, 7731);
    assert_eq!(MCP_SERVER_DEFAULT_PORT, 7731);
    assert!(read.mcp_server.is_default());
    let written = serde_json::to_value(&read).unwrap();
    assert!(
        written.get("mcp_server").is_none(),
        "default settings wrote mcp_server: {written}"
    );
}

// ---- the settings round trip ----

#[test]
fn ac01_b_enabled_port_and_unknown_key_round_trip() {
    let read = settings(json!({"mcp_server": {"enabled": true, "port": 7800, "x": 1}}));
    assert!(read.mcp_server.enabled);
    assert_eq!(read.mcp_server.port, 7800);
    assert_eq!(read.mcp_server.extra.get("x"), Some(&json!(1)));
    assert!(!read.mcp_server.is_default());
    let written = serde_json::to_value(&read).unwrap();
    assert_eq!(
        written["mcp_server"],
        json!({"enabled": true, "port": 7800, "x": 1})
    );
    assert_eq!(settings(written), read);
}

#[test]
fn ac01_b_a_missing_port_reads_the_default_port() {
    let read = settings(json!({"mcp_server": {"enabled": true}}));
    assert!(read.mcp_server.enabled);
    assert_eq!(read.mcp_server.port, 7731);
}

// ---- the secret scope ----

#[test]
fn ac01_c_mcp_server_scope_is_tagged_mcp_server() {
    assert_eq!(
        serde_json::to_value(SecretScope::McpServer).unwrap(),
        json!({"type": "mcp_server"})
    );
    let read: SecretScope = serde_json::from_value(json!({"type": "mcp_server"})).unwrap();
    assert_eq!(read, SecretScope::McpServer);
}

// ---- the state and outcome names ----

#[test]
#[allow(clippy::needless_borrows_for_generic_args)]
fn ac01_d_server_state_strings_are_snake_case() {
    for (state, text) in [
        (McpServerState::Off, "off"),
        (McpServerState::Running, "running"),
        (McpServerState::Error, "error"),
    ] {
        assert_eq!(serde_json::to_value(&state).unwrap(), json!(text));
        let read: McpServerState = serde_json::from_value(json!(text)).unwrap();
        assert_eq!(read, state);
    }
}

#[test]
fn ac01_d_outcome_strings_are_snake_case() {
    for (outcome, text) in [
        (McpOutcome::Ok, "ok"),
        (McpOutcome::Denied, "denied"),
        (McpOutcome::Timeout, "timeout"),
        (McpOutcome::Cancelled, "cancelled"),
        (McpOutcome::Error, "error"),
    ] {
        assert_eq!(serde_json::to_value(&outcome).unwrap(), json!(text));
        let read: McpOutcome = serde_json::from_value(json!(text)).unwrap();
        assert_eq!(read, outcome);
    }
}

// ---- the in-app flag of asks and activity ----

fn ask(in_app: bool) -> McpAsk {
    McpAsk {
        id: "a1".into(),
        client: "Sendrook Assistant".into(),
        workspace: "/w".into(),
        request_name: "Get users".into(),
        method: Some("GET".into()),
        kind: crate::RequestKind::default(),
        environment: None,
        snippet: "GET https://example.test/users".into(),
        unsaved: false,
        in_app,
    }
}

fn activity(in_app: bool) -> McpActivity {
    McpActivity {
        seq: 1,
        at_ms: 2,
        client: "Sendrook Assistant".into(),
        tool: "send_request".into(),
        workspace: Some("/w".into()),
        request: Some("Get users".into()),
        outcome: McpOutcome::Ok,
        code: None,
        status: Some(200),
        elapsed_ms: 3,
        in_app,
    }
}

/// `value` serialized, without its `in_app` key.
fn without_in_app<T: serde::Serialize>(value: &T) -> Value {
    let mut json = serde_json::to_value(value).unwrap();
    assert!(json.as_object_mut().unwrap().remove("in_app").is_some());
    json
}

#[test]
fn ac01_f_ask_and_activity_without_in_app_read_false() {
    let read: McpAsk = serde_json::from_value(without_in_app(&ask(true))).unwrap();
    assert_eq!(read, ask(false));
    let read: McpActivity = serde_json::from_value(without_in_app(&activity(true))).unwrap();
    assert_eq!(read, activity(false));
}

#[test]
fn ac01_f_ask_and_activity_with_in_app_true_round_trip() {
    let json = serde_json::to_value(ask(true)).unwrap();
    assert_eq!(json["in_app"], json!(true));
    assert_eq!(serde_json::from_value::<McpAsk>(json).unwrap(), ask(true));
    let json = serde_json::to_value(activity(true)).unwrap();
    assert_eq!(json["in_app"], json!(true));
    assert_eq!(
        serde_json::from_value::<McpActivity>(json).unwrap(),
        activity(true)
    );
}
