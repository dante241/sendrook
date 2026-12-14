//! AC-01.a–g: the GraphQL subscription / Socket.IO model types on the wire and on disk.

use std::fs;

use sendrook_model::{
    Extra, GraphqlWsProtocol, GraphqlWsSpec, McpSpec, McpTransport, MessageDir, MessageKind,
    RequestKind, SavedEmit, SessionCmd, SessionMessage, SioEmit, SocketioSpec, from_yaml, to_yaml,
};
use serde_json::{Value, json};

use super::support::*;

/// Top-level keys of a YAML mapping, in the order written.
fn top_keys(yaml: &str) -> Vec<String> {
    yaml.lines()
        .filter(|l| !l.starts_with([' ', '-', '#']) && !l.is_empty())
        .filter_map(|l| l.split_once(':').map(|(k, _)| k.to_string()))
        .collect()
}

fn pos(keys: &[String], key: &str) -> usize {
    keys.iter()
        .position(|k| k == key)
        .unwrap_or_else(|| panic!("no key {key} in {keys:?}"))
}

fn keys_of(v: &Value) -> Vec<String> {
    v.as_object().unwrap().keys().cloned().collect()
}

#[test]
fn ac01_a_socketio_kind_value_and_min_format_version() {
    let kind = RequestKind::Socketio;
    assert_eq!(serde_json::to_value(kind).unwrap(), json!("socketio"));
    assert_eq!(
        serde_json::from_value::<RequestKind>(json!("socketio")).unwrap(),
        kind
    );
    assert_eq!(to_yaml(&kind).unwrap().trim(), "socketio");
    assert_eq!(from_yaml::<RequestKind>("socketio").unwrap(), kind);
    assert_eq!(kind.min_format_version(), Some(9));
    assert_eq!(RequestKind::Graphql.min_format_version(), Some(7));
    assert_eq!(RequestKind::Grpc.min_format_version(), Some(8));
    assert_eq!(RequestKind::Mcp.min_format_version(), Some(8));
}

#[test]
fn ac01_b_graphql_ws_spec_defaults_and_protocol_values() {
    assert_eq!(
        serde_json::to_value(GraphqlWsSpec::default()).unwrap(),
        json!({})
    );
    let mut r = prices();
    r.graphql_ws = Some(GraphqlWsSpec::default());
    let yaml = to_yaml(&r).unwrap();
    assert!(yaml.lines().any(|l| l == "graphql_ws: {}"), "{yaml}");

    for (protocol, text) in [
        (GraphqlWsProtocol::TransportWs, "transport_ws"),
        (GraphqlWsProtocol::Legacy, "legacy"),
    ] {
        assert_eq!(serde_json::to_value(protocol).unwrap(), json!(text));
        let spec = GraphqlWsSpec {
            protocol,
            ..GraphqlWsSpec::default()
        };
        let v = serde_json::to_value(&spec).unwrap();
        assert_eq!(v, json!({ "protocol": text }));
        assert_eq!(serde_json::from_value::<GraphqlWsSpec>(v).unwrap(), spec);
    }
    assert_eq!(
        serde_json::from_value::<GraphqlWsProtocol>(json!("auto")).unwrap(),
        GraphqlWsProtocol::Auto
    );

    let full = GraphqlWsSpec {
        url: "ws://h/custom".into(),
        protocol: GraphqlWsProtocol::Auto,
        init_payload: r#"{"token": "{{apiKey}}"}"#.into(),
        extra: Extra::new(),
    };
    let v = serde_json::to_value(&full).unwrap();
    assert_eq!(
        v,
        json!({"url": "ws://h/custom", "init_payload": r#"{"token": "{{apiKey}}"}"#})
    );
    assert_eq!(
        from_yaml::<GraphqlWsSpec>(&to_yaml(&full).unwrap()).unwrap(),
        full
    );
}

#[test]
fn ac01_c_socketio_spec_and_saved_emit_defaults() {
    assert_eq!(
        serde_json::to_value(SocketioSpec::default()).unwrap(),
        json!({})
    );
    let off = SocketioSpec {
        reconnect: Some(false),
        ..SocketioSpec::default()
    };
    assert_eq!(
        serde_json::to_value(&off).unwrap(),
        json!({"reconnect": false})
    );
    assert!(to_yaml(&off).unwrap().contains("reconnect: false"));

    let bare = SavedEmit {
        name: "Ping".into(),
        event: "ping".into(),
        args: String::new(),
        ack: false,
    };
    assert_eq!(
        serde_json::to_value(&bare).unwrap(),
        json!({"name": "Ping", "event": "ping"})
    );
    let full = sio_notifications().socketio.unwrap();
    let v = serde_json::to_value(&full).unwrap();
    assert_eq!(
        v,
        json!({
            "auth": r#"{"token": "{{apiKey}}"}"#,
            "listeners": ["notify"],
            "messages": [{"name": "Join ops", "event": "join", "args": "[\"ops\"]", "ack": true}]
        })
    );
    assert_eq!(serde_json::from_value::<SocketioSpec>(v).unwrap(), full);
    assert_eq!(
        from_yaml::<SocketioSpec>(&to_yaml(&full).unwrap()).unwrap(),
        full
    );
    let with_path = SocketioSpec {
        path: "/rt/".into(),
        ..SocketioSpec::default()
    };
    assert_eq!(
        serde_json::to_value(&with_path).unwrap(),
        json!({"path": "/rt/"})
    );
}

#[test]
fn ac01_d_unknown_keys_kept_in_extra() {
    let gql: GraphqlWsSpec = from_yaml("protocol: legacy\nx-future: 1\n").unwrap();
    assert_eq!(gql.protocol, GraphqlWsProtocol::Legacy);
    assert_eq!(gql.extra.get("x-future"), Some(&json!(1)));
    assert!(to_yaml(&gql).unwrap().contains("x-future: 1"));

    let sio: SocketioSpec = from_yaml("path: /rt/\nx-future: 1\n").unwrap();
    assert_eq!(sio.path, "/rt/");
    assert_eq!(sio.extra.get("x-future"), Some(&json!(1)));
    assert!(to_yaml(&sio).unwrap().contains("x-future: 1"));
}

#[test]
fn ac01_e_sio_file_key_order_and_byte_round_trip() {
    let (_tmp, root, _) = written(|_, _| {});
    let file = root.join(SIO_FILE);
    let before = fs::read(&file).unwrap();
    let text = String::from_utf8(before.clone()).unwrap();
    let keys = top_keys(&text);
    assert_eq!(pos(&keys, "kind"), pos(&keys, "name") + 1, "{text}");
    assert!(text.lines().any(|l| l == "kind: socketio"), "{text}");

    let mut opened = sendrook_workspace::open(&root).unwrap();
    sendrook_workspace::save(&opened.workspace, &root, &mut opened.file_index).unwrap();
    assert_eq!(fs::read(&file).unwrap(), before);

    // Every block at once: mcp < graphql_ws < socketio < auth.
    let mut all = prices();
    all.mcp = Some(McpSpec {
        transport: McpTransport::http(),
        call: None,
        extra: Extra::new(),
    });
    all.socketio = Some(SocketioSpec {
        path: "/rt/".into(),
        ..SocketioSpec::default()
    });
    all.auth = sendrook_model::Auth::None;
    let yaml = to_yaml(&all).unwrap();
    let keys = top_keys(&yaml);
    assert!(pos(&keys, "mcp") < pos(&keys, "graphql_ws"), "{keys:?}");
    assert!(
        pos(&keys, "graphql_ws") < pos(&keys, "socketio"),
        "{keys:?}"
    );
    assert!(pos(&keys, "socketio") < pos(&keys, "auth"), "{keys:?}");
}

fn message(event: Option<&str>, ack_id: Option<u64>, op_id: Option<&str>) -> SessionMessage {
    SessionMessage {
        seq: 1,
        dir: MessageDir::Received,
        at_unix_us: 1,
        kind: MessageKind::Event,
        preview: "[]".into(),
        size: 2,
        sse_event: None,
        sse_id: None,
        rpc: None,
        event: event.map(str::to_string),
        ack_id,
        op_id: op_id.map(str::to_string),
        topic: None,
        qos: None,
        retain: None,
        packet_id: None,
    }
}

#[test]
fn ac01_f_session_message_event_ack_id_op_id() {
    let none = serde_json::to_value(message(None, None, None)).unwrap();
    for key in ["event", "ack_id", "op_id"] {
        assert!(!keys_of(&none).contains(&key.to_string()), "{none}");
    }
    let some = message(Some("notify"), Some(1), Some("1"));
    let v = serde_json::to_value(&some).unwrap();
    assert_eq!(v["event"], json!("notify"));
    assert_eq!(v["ack_id"], json!(1));
    assert_eq!(v["op_id"], json!("1"));
    assert_eq!(serde_json::from_value::<SessionMessage>(v).unwrap(), some);

    let old: SessionMessage = serde_json::from_value(none).unwrap();
    assert_eq!(old, message(None, None, None));
}

#[test]
fn ac01_g_ack_kind_and_emit_command() {
    assert_eq!(
        serde_json::to_value(MessageKind::Ack).unwrap(),
        json!("ack")
    );
    assert_eq!(
        serde_json::from_value::<MessageKind>(json!("ack")).unwrap(),
        MessageKind::Ack
    );
    let cmd = SessionCmd::Emit(SioEmit {
        event: "join".into(),
        args: r#"["ops"]"#.into(),
        ack: true,
    });
    let text = serde_json::to_string(&cmd).unwrap();
    assert_eq!(serde_json::from_str::<SessionCmd>(&text).unwrap(), cmd);
}
