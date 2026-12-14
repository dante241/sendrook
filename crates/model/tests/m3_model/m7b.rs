//! gRPC and MCP request kinds in the model, one test per clause (AC-01.a–g, AC-03.a–d).

use sendrook_model::*;
use serde::{Serialize, de::DeserializeOwned};
use serde_json::{Value, json};

fn rt<T: Serialize + DeserializeOwned + PartialEq + std::fmt::Debug>(v: &T) -> Value {
    let j = serde_json::to_value(v).unwrap();
    assert_eq!(&serde_json::from_value::<T>(j.clone()).unwrap(), v, "{j}");
    assert_eq!(&from_yaml::<T>(&to_yaml(v).unwrap()).unwrap(), v);
    j
}

/// Top-level keys of a YAML mapping, in written order.
fn keys(yaml: &str) -> Vec<&str> {
    let top = |l: &&str| !l.starts_with([' ', '-']);
    yaml.lines()
        .filter(top)
        .filter_map(|l| l.split(':').next())
        .collect()
}

fn next_key<'a>(yaml: &'a str, key: &str) -> Option<&'a str> {
    let k = keys(yaml);
    k.iter()
        .position(|x| *x == key)
        .and_then(|i| k.get(i + 1).copied())
}

fn transport(v: Value) -> McpTransport {
    serde_json::from_value(v).unwrap()
}

fn greeter() -> GrpcSpec {
    GrpcSpec {
        method: "helloworld.Greeter/SayHello".into(),
        message: "{\"name\": \"{{who}}\"}".into(),
        ..GrpcSpec::default()
    }
}

fn mcp_http() -> McpSpec {
    let call = McpCall {
        kind: McpCallKind::Tool,
        name: "read_file".into(),
        arguments: "{\"path\": \"a.txt\"}".into(),
    };
    McpSpec {
        transport: transport(json!({"type": "http"})),
        call: Some(call),
        extra: Extra::new(),
    }
}

#[test]
fn ac01_a_kind_strings_and_format_version() {
    assert_eq!(CURRENT_FORMAT_VERSION, 10);
    use RequestKind::*;
    let table = [
        (Http, "http", None),
        (Graphql, "graphql", Some(7)),
        (Websocket, "websocket", Some(7)),
        (Sse, "sse", Some(7)),
        (Grpc, "grpc", Some(8)),
        (Mcp, "mcp", Some(8)),
    ];
    for (k, s, v) in table {
        assert_eq!(rt(&k), json!(s));
        assert_eq!(from_yaml::<RequestKind>(s).unwrap(), k);
        assert_eq!(k.min_format_version(), v, "{s}");
    }
}

#[test]
fn ac01_b_grpc_spec_round_trip_and_empty_fields_unwritten() {
    assert_eq!(
        rt(&GrpcSpec::default()),
        json!({"source": {"type": "reflection"}})
    );
    let missing: GrpcSpec = serde_json::from_value(json!({})).unwrap();
    assert_eq!(missing.source, GrpcSource::Reflection);
    let j = rt(&greeter());
    assert_eq!(j["method"], json!("helloworld.Greeter/SayHello"));
    assert_eq!(j["message"], json!("{\"name\": \"{{who}}\"}"));
    let files = vec!["proto/helloworld.proto".to_owned()];
    let proto = |import_paths: Vec<String>| GrpcSpec {
        source: GrpcSource::Proto {
            files: files.clone(),
            import_paths,
        },
        ..GrpcSpec::default()
    };
    let want = json!({"type": "proto", "files": ["proto/helloworld.proto"]});
    assert_eq!(rt(&proto(vec![]))["source"], want);
    let with = rt(&proto(vec!["vendor".into()]));
    assert_eq!(with["source"]["import_paths"], json!(["vendor"]));
}

#[test]
fn ac01_c_mcp_spec_round_trip_and_empty_fields_unwritten() {
    let stdio = json!({"type": "stdio", "command": "node files-mcp.mjs"});
    assert_eq!(rt(&transport(stdio.clone())), stdio);
    let full = json!({
        "type": "stdio",
        "command": "node files-mcp.mjs",
        "env": [{"key": "ROOT", "value": "/tmp"}],
        "cwd": "/srv",
    });
    assert_eq!(rt(&transport(full.clone())), full);
    assert_eq!(
        rt(&transport(json!({"type": "http"}))),
        json!({"type": "http"})
    );
    let kinds = [
        (McpCallKind::Tool, "tool"),
        (McpCallKind::Resource, "resource"),
        (McpCallKind::Prompt, "prompt"),
    ];
    for (kind, s) in kinds {
        assert_eq!(rt(&kind), json!(s));
    }
    let j = rt(&mcp_http());
    let call = json!({"kind": "tool", "name": "read_file", "arguments": "{\"path\": \"a.txt\"}"});
    assert_eq!(j, json!({"transport": {"type": "http"}, "call": call}));
    let bare = McpSpec {
        call: Some(McpCall {
            kind: McpCallKind::Prompt,
            name: "p".into(),
            arguments: String::new(),
        }),
        ..mcp_http()
    };
    assert_eq!(rt(&bare)["call"], json!({"kind": "prompt", "name": "p"}));
    let none = McpSpec {
        call: None,
        ..mcp_http()
    };
    assert_eq!(rt(&none), json!({"transport": {"type": "http"}}));
}

#[test]
fn ac01_d_unknown_keys_kept_in_grpc_mcp_and_transport() {
    let id = Id::new();
    let file = format!(
        "id: {id}\nname: a\nkind: mcp\nmethod: POST\nurl: ''\ngrpc:\n  x-future: 1\nmcp:\n  transport:\n    type: stdio\n    command: srv\n    x-future: 1\n  x-future: 1\n"
    );
    let r: Request = from_yaml(&file).unwrap();
    assert_eq!(
        r.grpc.as_ref().unwrap().extra.get("x-future"),
        Some(&json!(1))
    );
    assert_eq!(
        r.mcp.as_ref().unwrap().extra.get("x-future"),
        Some(&json!(1))
    );
    let back: Request = from_yaml(&to_yaml(&r).unwrap()).unwrap();
    let j = serde_json::to_value(&back).unwrap();
    assert_eq!(j["grpc"]["x-future"], json!(1));
    assert_eq!(j["mcp"]["x-future"], json!(1));
    assert_eq!(j["mcp"]["transport"]["x-future"], json!(1), "{j}");
    assert_eq!(back, r);
}

#[test]
fn ac01_e_greeter_yaml_layout_and_byte_stable() {
    let mut g = Request::new_of_kind("Greeter.SayHello", RequestKind::Grpc);
    g.url = "grpc://localhost:50051".into();
    g.headers = vec![KeyValue::new("x-trace", "t1")];
    g.grpc = Some(greeter());
    g.mcp = Some(mcp_http());
    g.auth = Auth::None;
    let mut live = g.clone();
    live.realtime = Some(RealtimeSpec {
        ping_interval_s: Some(30),
        ..RealtimeSpec::default()
    });
    for r in [g, live] {
        let first = to_yaml(&r).unwrap();
        assert_eq!(next_key(&first, "name"), Some("kind"), "{first}");
        assert!(first.contains("\nkind: grpc\n"), "{first}");
        let k = keys(&first);
        let before = |a, b| k.iter().position(|x| *x == a) < k.iter().position(|x| *x == b);
        assert!(before("headers", "grpc"), "{first}");
        if r.realtime.is_some() {
            assert_eq!(next_key(&first, "realtime"), Some("grpc"), "{first}");
        }
        assert_eq!(next_key(&first, "grpc"), Some("mcp"), "{first}");
        assert_eq!(next_key(&first, "mcp"), Some("auth"), "{first}");
        let back: Request = from_yaml(&first).unwrap();
        assert_eq!((&back, to_yaml(&back).unwrap()), (&r, first));
    }
}

#[test]
fn ac01_f_session_events_message_kinds_rpc_and_end_stream() {
    let status = GrpcStatus {
        code: 0,
        name: "OK".into(),
        message: String::new(),
        trailers: vec![("x-served-by".into(), "fixture".into())],
        details_json: None,
        at_unix_us: 2,
    };
    let s = rt(&SessionEvent::Status(status));
    assert_eq!(
        [&s["type"], &s["code"], &s["name"]],
        [&json!("status"), &json!(0), &json!("OK")]
    );
    let server = McpServerInfo {
        era: McpEra::Modern,
        protocol_version: "2026-07-28".into(),
        name: "files".into(),
        version: "1.0.0".into(),
        tools: true,
        resources: true,
        prompts: false,
        instructions: None,
    };
    let ready = rt(&SessionEvent::Ready {
        server: server.clone(),
    });
    assert_eq!(ready["type"], json!("ready"));
    assert_eq!(ready["server"], serde_json::to_value(&server).unwrap());
    let msg = |kind, rpc| SessionMessage {
        seq: 1,
        dir: MessageDir::Received,
        at_unix_us: 1,
        kind,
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
    };
    let kinds = [
        (MessageKind::Data, "data"),
        (MessageKind::Rpc, "rpc"),
        (MessageKind::Stderr, "stderr"),
    ];
    for (kind, s) in kinds {
        assert_eq!(rt(&kind), json!(s));
        assert!(rt(&msg(kind, None)).get("rpc").is_none());
    }
    let info = RpcInfo {
        method: Some("tools/call".into()),
        id: Some("2".into()),
        elapsed_ms: Some(12),
        error_code: None,
    };
    assert_eq!(
        rt(&msg(MessageKind::Rpc, Some(info)))["rpc"]["method"],
        json!("tools/call")
    );
    rt(&SessionCmd::EndStream);
}

#[test]
fn ac01_f_rpc_dtos_round_trip() {
    let kinds = [
        (GrpcMethodKind::Unary, "unary"),
        (GrpcMethodKind::Server, "server"),
        (GrpcMethodKind::Client, "client"),
        (GrpcMethodKind::Bidi, "bidi"),
    ];
    for (kind, s) in kinds {
        assert_eq!(rt(&kind), json!(s));
    }
    assert_eq!(rt(&McpEra::Legacy), json!("legacy"));
    let method = GrpcMethodInfo {
        name: "SayHello".into(),
        path: "helloworld.Greeter/SayHello".into(),
        kind: GrpcMethodKind::Unary,
        input: "helloworld.HelloRequest".into(),
        output: "helloworld.HelloReply".into(),
    };
    rt(&GrpcServices {
        fetched_unix_ms: 1,
        services: vec![GrpcServiceInfo {
            name: "helloworld.Greeter".into(),
            methods: vec![method],
        }],
    });
    rt(&McpEntry {
        name: "read_file".into(),
        title: None,
        description: Some("d".into()),
        schema_json: Some("{}".into()),
        uri: None,
        mime_type: None,
        destructive: false,
        read_only: true,
    });
    rt(&McpCallResult {
        result_json: "{}".into(),
        is_error: false,
        input_required: false,
        elapsed_ms: 3,
    });
    let env = TemplateField::McpEnv {
        index: 0,
        part: KvPart::Value,
    };
    for f in [TemplateField::GrpcMessage, TemplateField::McpCommand, env] {
        rt(&f);
    }
    rt(&TemplateField::McpArguments);
}

#[test]
fn ac01_g_script_census_commands_default_zero() {
    let old = json!({"total": 2, "collection": false, "folders": 1, "requests": 1});
    let c: ScriptCensus = serde_json::from_value(old).unwrap();
    assert_eq!(c.commands, 0);
    let now = ScriptCensus { commands: 3, ..c };
    assert_eq!(rt(&now)["commands"], json!(3));
}

/// `GET https://api.test/ping` with a raw text body.
fn ping(url: &str) -> Request {
    let mut r = Request::new_of_kind("Ping", RequestKind::Http);
    r.url = url.into();
    r.body = Body::raw(RawLang::Text, "hello");
    r
}

fn to(mut r: Request, k: RequestKind) -> Request {
    r.apply(RequestEdit::Kind(k));
    r
}

#[test]
fn ac03_a_ping_to_grpc_gets_default_spec_keeps_method_body() {
    let before = ping("https://api.test/ping");
    let r = to(before.clone(), RequestKind::Grpc);
    assert_eq!(
        (r.kind, &r.grpc),
        (RequestKind::Grpc, &Some(GrpcSpec::default()))
    );
    assert_eq!((r.method.as_str(), &r.body), ("GET", &before.body));
    assert!(to_yaml(&r).unwrap().contains("\nkind: grpc\n"));
    let n = Request::new_of_kind("n", RequestKind::Grpc);
    assert_eq!(n.grpc, Some(GrpcSpec::default()));
}

#[test]
fn ac03_b_mcp_transport_follows_url_scheme() {
    let http = json!({"type": "http"});
    let stdio = json!({"type": "stdio", "command": ""});
    let table = [
        ("https://api.test/ping", &http),
        ("http://localhost:3000/mcp", &http),
        ("wss://x", &stdio),
        ("", &stdio),
    ];
    for (url, want) in table {
        let r = to(ping(url), RequestKind::Mcp);
        assert_eq!(r.kind, RequestKind::Mcp);
        let t = serde_json::to_value(&r.mcp.unwrap().transport).unwrap();
        assert_eq!(&t, want, "{url}");
    }
    let n = Request::new_of_kind("n", RequestKind::Mcp);
    let t = serde_json::to_value(&n.mcp.unwrap().transport).unwrap();
    assert_eq!(t, stdio);
}

#[test]
fn ac03_c_grpc_and_mcp_kept_across_kind_changes() {
    let mut r = ping("https://api.test/ping");
    r.grpc = Some(greeter());
    r.mcp = Some(McpSpec {
        transport: transport(json!({"type": "stdio", "command": "srv"})),
        ..mcp_http()
    });
    let (grpc, mcp) = (r.grpc.clone(), r.mcp.clone());
    let r = to(to(r, RequestKind::Grpc), RequestKind::Http);
    assert_eq!((r.kind, &r.grpc, &r.mcp), (RequestKind::Http, &grpc, &mcp));
    let yaml = to_yaml(&r).unwrap();
    assert!(
        keys(&yaml).contains(&"grpc") && keys(&yaml).contains(&"mcp"),
        "{yaml}"
    );
    let g = to(r.clone(), RequestKind::Grpc);
    assert_eq!(g.grpc.unwrap().method, "helloworld.Greeter/SayHello");
    let m = to(r, RequestKind::Mcp);
    assert_eq!((m.kind, &m.mcp), (RequestKind::Mcp, &mcp));
}

#[test]
fn ac03_d_grpc_and_mcp_edits_replace_or_remove_block() {
    let mut r = Request::new_of_kind("Greeter.SayHello", RequestKind::Grpc);
    r.apply(RequestEdit::Grpc(Some(greeter())));
    assert_eq!(r.grpc, Some(greeter()));
    r.apply(RequestEdit::Grpc(None));
    assert_eq!(r.grpc, None);
    r.apply(RequestEdit::Mcp(Some(mcp_http())));
    assert_eq!(r.mcp, Some(mcp_http()));
    r.apply(RequestEdit::Mcp(None));
    assert_eq!(r.mcp, None);
    rt(&RequestEdit::Grpc(Some(greeter())));
    rt(&RequestEdit::Mcp(None));
}
