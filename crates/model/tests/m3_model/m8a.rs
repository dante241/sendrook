//! GraphQL-over-WebSocket and Socket.IO model types: serde shape, key layout,
//! log row fields and kind changes, one test per clause (AC-01.a–g, AC-03.a–d).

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

fn join_ops() -> SavedEmit {
    SavedEmit {
        name: "Join ops".into(),
        event: "join".into(),
        args: "[\"ops\"]".into(),
        ack: true,
    }
}

fn notifications_spec() -> SocketioSpec {
    SocketioSpec {
        auth: "{\"token\": \"{{apiKey}}\"}".into(),
        listeners: vec!["notify".into()],
        messages: vec![join_ops()],
        ..SocketioSpec::default()
    }
}

/// `SIO Notifications`: `GET {{sioUrl}}/admin?token=1` with auth, a listener
/// and one saved emit.
fn sio_notifications() -> Request {
    let mut r = Request::new_of_kind("SIO Notifications", RequestKind::Socketio);
    r.url = "{{sioUrl}}/admin".into();
    r.params = vec![KeyValue::new("token", "1")];
    r.socketio = Some(notifications_spec());
    r
}

fn prices_ws() -> GraphqlWsSpec {
    GraphqlWsSpec {
        init_payload: "{\"token\": \"{{apiKey}}\"}".into(),
        ..GraphqlWsSpec::default()
    }
}

#[test]
fn ac01_a_socketio_kind_string_and_format_version() {
    use RequestKind::*;
    let table = [
        (Socketio, "socketio", Some(9)),
        (Graphql, "graphql", Some(7)),
        (Grpc, "grpc", Some(8)),
        (Mcp, "mcp", Some(8)),
    ];
    for (k, s, v) in table {
        assert_eq!(rt(&k), json!(s));
        assert_eq!(from_yaml::<RequestKind>(s).unwrap(), k);
        assert_eq!(k.min_format_version(), v, "{s}");
    }
    let yaml = to_yaml(&sio_notifications()).unwrap();
    assert!(yaml.contains("\nkind: socketio\n"), "{yaml}");
}

#[test]
fn ac01_b_graphql_ws_spec_round_trip_and_defaults_unwritten() {
    assert_eq!(rt(&GraphqlWsSpec::default()), json!({}));
    let missing: GraphqlWsSpec = serde_json::from_value(json!({})).unwrap();
    assert_eq!(missing, GraphqlWsSpec::default());
    assert_eq!(missing.protocol, GraphqlWsProtocol::Auto);

    let mut r = Request::new_of_kind("Prices", RequestKind::Graphql);
    r.graphql_ws = Some(GraphqlWsSpec::default());
    let yaml = to_yaml(&r).unwrap();
    assert!(yaml.lines().any(|l| l == "graphql_ws: {}"), "{yaml}");

    let protocols = [
        (GraphqlWsProtocol::Auto, "auto"),
        (GraphqlWsProtocol::TransportWs, "transport_ws"),
        (GraphqlWsProtocol::Legacy, "legacy"),
    ];
    for (p, s) in protocols {
        assert_eq!(rt(&p), json!(s));
    }

    let legacy = GraphqlWsSpec {
        url: "wss://api.test/graphql".into(),
        protocol: GraphqlWsProtocol::Legacy,
        ..prices_ws()
    };
    let want = json!({
        "url": "wss://api.test/graphql",
        "protocol": "legacy",
        "init_payload": "{\"token\": \"{{apiKey}}\"}",
    });
    assert_eq!(rt(&legacy), want);
    let modern = GraphqlWsSpec {
        protocol: GraphqlWsProtocol::TransportWs,
        ..GraphqlWsSpec::default()
    };
    assert_eq!(rt(&modern), json!({"protocol": "transport_ws"}));
    assert_eq!(
        rt(&prices_ws()),
        json!({"init_payload": "{\"token\": \"{{apiKey}}\"}"})
    );
    rt(&TemplateField::GraphqlInitPayload);
}

#[test]
fn ac01_c_socketio_spec_and_saved_emit_defaults_unwritten() {
    assert_eq!(rt(&SocketioSpec::default()), json!({}));
    let missing: SocketioSpec = serde_json::from_value(json!({})).unwrap();
    assert_eq!(missing, SocketioSpec::default());
    assert_eq!(missing.reconnect, None);

    let off = SocketioSpec {
        reconnect: Some(false),
        ..SocketioSpec::default()
    };
    assert_eq!(rt(&off), json!({"reconnect": false}));
    let yaml = to_yaml(&off).unwrap();
    assert!(yaml.lines().any(|l| l == "reconnect: false"), "{yaml}");

    let full = SocketioSpec {
        path: "/rt/".into(),
        ..notifications_spec()
    };
    let emit = json!({"name": "Join ops", "event": "join", "args": "[\"ops\"]", "ack": true});
    let want = json!({
        "path": "/rt/",
        "auth": "{\"token\": \"{{apiKey}}\"}",
        "listeners": ["notify"],
        "messages": [emit],
    });
    assert_eq!(rt(&full), want);

    let bare = SavedEmit {
        args: String::new(),
        ack: false,
        ..join_ops()
    };
    assert_eq!(rt(&bare), json!({"name": "Join ops", "event": "join"}));
    rt(&TemplateField::SocketioAuth);
}

#[test]
fn ac01_d_unknown_keys_kept_in_graphql_ws_and_socketio() {
    let id = Id::new();
    let file = format!(
        "id: {id}\nname: a\nkind: socketio\nmethod: GET\nurl: ''\ngraphql_ws:\n  x-future: 1\nsocketio:\n  x-future: 1\n"
    );
    let r: Request = from_yaml(&file).unwrap();
    let gql = r.graphql_ws.as_ref().unwrap();
    assert_eq!(gql.extra.get("x-future"), Some(&json!(1)));
    let sio = r.socketio.as_ref().unwrap();
    assert_eq!(sio.extra.get("x-future"), Some(&json!(1)));
    let back: Request = from_yaml(&to_yaml(&r).unwrap()).unwrap();
    let j = serde_json::to_value(&back).unwrap();
    assert_eq!(j["graphql_ws"], json!({"x-future": 1}), "{j}");
    assert_eq!(j["socketio"], json!({"x-future": 1}), "{j}");
    assert_eq!(back, r);
}

#[test]
fn ac01_e_sio_notifications_yaml_layout_and_byte_stable() {
    let mut sio = sio_notifications();
    sio.auth = Auth::None;
    let mut every = sio.clone();
    every.grpc = Some(GrpcSpec::default());
    every.mcp = Some(McpSpec {
        transport: serde_json::from_value(json!({"type": "http"})).unwrap(),
        call: None,
        extra: Extra::new(),
    });
    every.graphql_ws = Some(prices_ws());
    for r in [sio, every] {
        let first = to_yaml(&r).unwrap();
        assert_eq!(next_key(&first, "name"), Some("kind"), "{first}");
        assert!(first.contains("\nkind: socketio\n"), "{first}");
        assert_eq!(next_key(&first, "socketio"), Some("auth"), "{first}");
        if r.graphql_ws.is_some() {
            assert_eq!(next_key(&first, "grpc"), Some("mcp"), "{first}");
            assert_eq!(next_key(&first, "mcp"), Some("graphql_ws"), "{first}");
            assert_eq!(next_key(&first, "graphql_ws"), Some("socketio"), "{first}");
        }
        let back: Request = from_yaml(&first).unwrap();
        assert_eq!((&back, to_yaml(&back).unwrap()), (&r, first));
    }
}

fn row(event: Option<&str>, ack_id: Option<u64>, op_id: Option<&str>) -> SessionMessage {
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
        event: event.map(Into::into),
        ack_id,
        op_id: op_id.map(Into::into),
        topic: None,
        qos: None,
        retain: None,
        packet_id: None,
    }
}

#[test]
fn ac01_f_session_message_event_ack_id_op_id() {
    let none = rt(&row(None, None, None));
    for key in ["event", "ack_id", "op_id"] {
        assert!(none.get(key).is_none(), "{key}: {none}");
    }
    let some = rt(&row(Some("notify"), Some(1), Some("1")));
    assert_eq!(
        [&some["event"], &some["ack_id"], &some["op_id"]],
        [&json!("notify"), &json!(1), &json!("1")]
    );
    let old = json!({
        "seq": 1,
        "dir": "received",
        "at_unix_us": 1,
        "kind": "event",
        "preview": "[]",
        "size": 2,
        "sse_event": null,
        "sse_id": null,
    });
    let read: SessionMessage = serde_json::from_value(old).unwrap();
    assert_eq!(read, row(None, None, None));
}

#[test]
fn ac01_g_ack_kind_and_emit_command() {
    assert_eq!(rt(&MessageKind::Ack), json!("ack"));
    let emit = SioEmit {
        event: "join".into(),
        args: "[\"ops\"]".into(),
        ack: true,
    };
    let cmd = SessionCmd::Emit(emit.clone());
    let j = serde_json::to_value(&cmd).unwrap();
    assert_eq!(serde_json::from_value::<SessionCmd>(j).unwrap(), cmd);
    rt(&emit);
}

/// `GET https://api.test/ping`.
fn ping() -> Request {
    let mut r = Request::new_of_kind("Ping", RequestKind::Http);
    r.url = "https://api.test/ping".into();
    r
}

fn to(mut r: Request, k: RequestKind) -> Request {
    r.apply(RequestEdit::Kind(k));
    r
}

#[test]
fn ac03_a_ping_to_socketio_gets_default_spec_keeps_method_url() {
    let r = to(ping(), RequestKind::Socketio);
    assert_eq!(
        (r.kind, &r.socketio),
        (RequestKind::Socketio, &Some(SocketioSpec::default()))
    );
    assert_eq!(
        (r.method.as_str(), r.url.as_str()),
        ("GET", "https://api.test/ping")
    );
    assert!(to_yaml(&r).unwrap().contains("\nkind: socketio\n"));
}

#[test]
fn ac03_b_socketio_and_graphql_ws_kept_across_kind_changes() {
    let mut r = ping();
    r.socketio = Some(SocketioSpec {
        path: "/rt/".into(),
        ..SocketioSpec::default()
    });
    let r = to(to(r, RequestKind::Http), RequestKind::Socketio);
    assert_eq!(r.kind, RequestKind::Socketio);
    assert_eq!(r.socketio.unwrap().path, "/rt/");

    let mut g = Request::new_of_kind("Prices", RequestKind::Graphql);
    g.graphql_ws = Some(prices_ws());
    let g = to(to(g, RequestKind::Http), RequestKind::Graphql);
    assert_eq!(
        (g.kind, &g.graphql_ws),
        (RequestKind::Graphql, &Some(prices_ws()))
    );
}

#[test]
fn ac03_c_socketio_and_graphql_ws_edits_replace_or_remove_block() {
    let mut r = Request::new_of_kind("SIO Notifications", RequestKind::Socketio);
    r.apply(RequestEdit::Socketio(Some(notifications_spec())));
    assert_eq!(r.socketio, Some(notifications_spec()));
    r.apply(RequestEdit::Socketio(None));
    assert_eq!(r.socketio, None);
    r.apply(RequestEdit::GraphqlWs(Some(prices_ws())));
    assert_eq!(r.graphql_ws, Some(prices_ws()));
    r.apply(RequestEdit::GraphqlWs(None));
    assert_eq!(r.graphql_ws, None);
    rt(&RequestEdit::Socketio(Some(notifications_spec())));
    rt(&RequestEdit::GraphqlWs(None));
}

#[test]
fn ac03_d_new_socketio_request_is_get_with_default_spec() {
    let n = Request::new_of_kind("n", RequestKind::Socketio);
    assert_eq!(
        (n.method.as_str(), &n.socketio),
        ("GET", &Some(SocketioSpec::default()))
    );
}
