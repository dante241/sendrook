//! AC-01: the gRPC / MCP model types on the wire and on disk.

use std::fs;

use sendrook_model::{
    Extra, GrpcSource, GrpcSpec, GrpcStatus, McpCall, McpCallKind, McpEra, McpServerInfo, McpSpec,
    McpTransport, MessageDir, MessageKind, RealtimeSpec, Request, RequestKind, RpcInfo,
    ScriptCensus, SessionCmd, SessionEvent, SessionMessage, from_yaml, to_yaml,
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

#[test]
fn ac01_a_request_kind_values_and_min_format_version() {
    for (kind, text) in [(RequestKind::Grpc, "grpc"), (RequestKind::Mcp, "mcp")] {
        assert_eq!(serde_json::to_value(kind).unwrap(), json!(text));
        assert_eq!(
            serde_json::from_value::<RequestKind>(json!(text)).unwrap(),
            kind
        );
        assert_eq!(to_yaml(&kind).unwrap().trim(), text);
        assert_eq!(from_yaml::<RequestKind>(text).unwrap(), kind);
        assert_eq!(kind.min_format_version(), Some(8));
    }
    for kind in [
        RequestKind::Graphql,
        RequestKind::Websocket,
        RequestKind::Sse,
    ] {
        assert_eq!(kind.min_format_version(), Some(7), "{kind:?}");
    }
    assert_eq!(RequestKind::Http.min_format_version(), None);
}

#[test]
fn ac01_b_grpc_spec_round_trip_and_defaults() {
    let mut extra = Extra::new();
    extra.insert("x-later".into(), json!(true));
    let full = GrpcSpec {
        source: GrpcSource::Proto {
            files: vec!["protos/greeter.proto".into()],
            import_paths: vec!["protos".into()],
        },
        method: "helloworld.Greeter/SayHello".into(),
        message: r#"{"name": "{{who}}"}"#.into(),
        extra,
    };
    let v = serde_json::to_value(&full).unwrap();
    assert_eq!(v["source"]["type"], "proto");
    assert_eq!(serde_json::from_value::<GrpcSpec>(v).unwrap(), full);
    assert_eq!(
        from_yaml::<GrpcSpec>(&to_yaml(&full).unwrap()).unwrap(),
        full
    );

    let bare: GrpcSpec = serde_json::from_value(json!({})).unwrap();
    assert_eq!(bare.source, GrpcSource::Reflection);
    assert_eq!(bare, GrpcSpec::default());
    let v = serde_json::to_value(GrpcSpec::default()).unwrap();
    let obj = v.as_object().unwrap();
    assert!(!obj.contains_key("method"), "{v}");
    assert!(!obj.contains_key("message"), "{v}");
    assert_eq!(v["source"]["type"], "reflection");

    let no_imports = GrpcSource::Proto {
        files: vec!["a.proto".into()],
        import_paths: vec![],
    };
    let v = serde_json::to_value(&no_imports).unwrap();
    assert_eq!(v, json!({"type": "proto", "files": ["a.proto"]}));
    assert_eq!(serde_json::from_value::<GrpcSource>(v).unwrap(), no_imports);
}

#[test]
fn ac01_c_mcp_spec_round_trip_and_empty_keys() {
    let spec = McpSpec {
        transport: McpTransport::Stdio {
            command: "node files-mcp.mjs".into(),
            env: vec![kv("FIXTURE_TOKEN", "{{apiKey}}")],
            cwd: Some("tools".into()),
            extra: Extra::new(),
        },
        call: Some(search_call()),
        extra: Extra::new(),
    };
    let v = serde_json::to_value(&spec).unwrap();
    assert_eq!(v["transport"]["type"], "stdio");
    assert_eq!(v["transport"]["command"], "node files-mcp.mjs");
    assert_eq!(v["transport"]["cwd"], "tools");
    assert_eq!(v["call"]["kind"], "tool");
    assert_eq!(v["call"]["name"], "search_files");
    assert_eq!(serde_json::from_value::<McpSpec>(v).unwrap(), spec);
    assert_eq!(
        from_yaml::<McpSpec>(&to_yaml(&spec).unwrap()).unwrap(),
        spec
    );

    let v = serde_json::to_value(McpTransport::stdio("x")).unwrap();
    assert_eq!(v, json!({"type": "stdio", "command": "x"}));
    let v = serde_json::to_value(McpTransport::http()).unwrap();
    assert_eq!(v, json!({"type": "http"}));
    assert_eq!(
        serde_json::from_value::<McpTransport>(v).unwrap(),
        McpTransport::http()
    );

    for (kind, text) in [
        (McpCallKind::Tool, "tool"),
        (McpCallKind::Resource, "resource"),
        (McpCallKind::Prompt, "prompt"),
    ] {
        assert_eq!(serde_json::to_value(kind).unwrap(), json!(text));
    }
    let call = McpCall {
        kind: McpCallKind::Resource,
        name: "file:///fixtures/readme.md".into(),
        arguments: String::new(),
    };
    let v = serde_json::to_value(&call).unwrap();
    assert!(v.get("arguments").is_none(), "{v}");
    assert_eq!(serde_json::from_value::<McpCall>(v).unwrap(), call);
    let no_call = McpSpec {
        transport: McpTransport::http(),
        call: None,
        extra: Extra::new(),
    };
    assert!(
        serde_json::to_value(&no_call)
            .unwrap()
            .get("call")
            .is_none()
    );
}

#[test]
fn ac01_d_unknown_keys_in_grpc_mcp_transport_kept() {
    let yaml = "method: helloworld.Greeter/SayHello\nx-future: 1\n";
    let spec: GrpcSpec = from_yaml(yaml).unwrap();
    assert_eq!(spec.extra.get("x-future"), Some(&json!(1)));
    assert!(to_yaml(&spec).unwrap().contains("x-future: 1"));

    let yaml = "transport:\n  type: stdio\n  command: node x.mjs\n  x-future: 1\ncall:\n  kind: tool\n  name: t\nx-future: 1\n";
    let spec: McpSpec = from_yaml(yaml).unwrap();
    assert_eq!(spec.extra.get("x-future"), Some(&json!(1)));
    let again: Value = serde_json::to_value(&spec).unwrap();
    assert_eq!(again["x-future"], json!(1));
    assert_eq!(again["transport"]["x-future"], json!(1), "{again}");
    let written = to_yaml(&spec).unwrap();
    assert_eq!(from_yaml::<McpSpec>(&written).unwrap(), spec);
    let back: Value = from_yaml(&written).unwrap();
    let input: Value = from_yaml(yaml).unwrap();
    assert_eq!(back, input);
}

#[test]
fn ac01_e_yaml_key_order_and_save_load_save_stable() {
    let (model, ids) = rpc_model("127.0.0.1:1", "http://127.0.0.1:2");
    let mut ws = model.clone();
    let say_hello = req_mut(&mut ws, ids.say_hello).clone();
    let keys = top_keys(&to_yaml(&say_hello).unwrap());
    let name = keys.iter().position(|k| k == "name").unwrap();
    assert_eq!(keys[name + 1], "kind", "{keys:?}");
    assert!(keys.contains(&"grpc".to_string()), "{keys:?}");

    let mut all: Request = say_hello.clone();
    all.realtime = Some(RealtimeSpec::default());
    all.realtime.as_mut().unwrap().ping_interval_s = Some(5);
    all.mcp = Some(McpSpec {
        transport: McpTransport::http(),
        call: None,
        extra: Extra::new(),
    });
    all.auth = bearer("x");
    let keys = top_keys(&to_yaml(&all).unwrap());
    let at = keys.iter().position(|k| k == "realtime").unwrap();
    assert_eq!(
        &keys[at..at + 4],
        ["realtime", "grpc", "mcp", "auth"],
        "{keys:?}"
    );

    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("rpc-api");
    fs::create_dir_all(&dir).unwrap();
    save_workspace(&dir, &model);
    let file = dir.join(SAY_HELLO_FILE);
    let first = fs::read(&file).unwrap();
    let mut opened = sendrook_workspace::open(&dir).unwrap();
    sendrook_workspace::save(&opened.workspace, &dir, &mut opened.file_index).unwrap();
    assert_eq!(fs::read(&file).unwrap(), first);
    let text = String::from_utf8(first).unwrap();
    let keys = top_keys(&text);
    let name = keys.iter().position(|k| k == "name").unwrap();
    assert_eq!(keys[name + 1], "kind", "{text}");
    assert!(text.contains("kind: grpc"), "{text}");
}

fn server() -> McpServerInfo {
    McpServerInfo {
        era: McpEra::Legacy,
        protocol_version: "2025-11-25".into(),
        name: "files-mcp".into(),
        version: "1.0.0".into(),
        tools: true,
        resources: true,
        prompts: true,
        instructions: None,
    }
}

fn message(rpc: Option<RpcInfo>) -> SessionMessage {
    SessionMessage {
        seq: 1,
        dir: MessageDir::Sent,
        at_unix_us: 1,
        kind: MessageKind::Rpc,
        preview: "{}".into(),
        size: 2,
        sse_event: None,
        sse_id: None,
        rpc,
        event: None,
        ack_id: None,
        op_id: None,
        topic: None,
        qos: None,
        retain: None,
        packet_id: None,
    }
}

#[test]
fn ac01_f_session_event_and_message_serde() {
    let status = SessionEvent::Status(GrpcStatus {
        code: 0,
        name: "OK".into(),
        message: String::new(),
        trailers: vec![("x-served-by".into(), "fixture".into())],
        details_json: None,
        at_unix_us: 2,
    });
    let v = serde_json::to_value(&status).unwrap();
    assert_eq!(v["type"], "status");
    assert_eq!(v["code"], 0);
    assert_eq!(v["name"], "OK");
    assert_eq!(serde_json::from_value::<SessionEvent>(v).unwrap(), status);

    let ready = SessionEvent::Ready { server: server() };
    let v = serde_json::to_value(&ready).unwrap();
    assert_eq!(v["type"], "ready");
    assert_eq!(v["server"]["name"], "files-mcp");
    assert_eq!(v["server"]["era"], "legacy");
    assert_eq!(serde_json::from_value::<SessionEvent>(v).unwrap(), ready);

    for (kind, text) in [
        (MessageKind::Data, "data"),
        (MessageKind::Rpc, "rpc"),
        (MessageKind::Stderr, "stderr"),
    ] {
        assert_eq!(serde_json::to_value(kind).unwrap(), json!(text));
        assert_eq!(
            serde_json::from_value::<MessageKind>(json!(text)).unwrap(),
            kind
        );
    }

    let plain = message(None);
    let v = serde_json::to_value(&plain).unwrap();
    assert!(v.get("rpc").is_none(), "{v}");
    assert_eq!(serde_json::from_value::<SessionMessage>(v).unwrap(), plain);
    let with = message(Some(RpcInfo {
        method: Some("tools/call".into()),
        id: Some("3".into()),
        elapsed_ms: None,
        error_code: Some(-32602),
    }));
    let v = serde_json::to_value(&with).unwrap();
    assert_eq!(v["rpc"]["method"], "tools/call");
    assert_eq!(serde_json::from_value::<SessionMessage>(v).unwrap(), with);

    let end = SessionCmd::EndStream;
    let v = serde_json::to_value(&end).unwrap();
    assert_eq!(serde_json::from_value::<SessionCmd>(v).unwrap(), end);
}

#[test]
fn ac01_g_census_commands_default_zero() {
    let old = json!({"total": 2, "collection": true, "folders": 0, "requests": 1});
    let census: ScriptCensus = serde_json::from_value(old).unwrap();
    assert_eq!(census.commands, 0);
    assert_eq!(census.total, 2);
}
