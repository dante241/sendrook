//! AC-01: the new model types on the wire and on disk.

use std::fs;

use sendrook_model::{
    Body, CloseBy, ErrorInfo, Extra, GraphqlSchemaInfo, HttpVersion, Id, MessageBody, MessageDir,
    MessageFormat, MessageKind, NodeKind, OutgoingMessage, RealtimeSpec, Request, RequestKind,
    SavedMessage, SentRequest, SessionCmd, SessionEvent, SessionHandshake, SessionMessage, Timing,
    TreeNode, from_yaml, to_yaml,
};
use serde_json::{Value, json};

use super::support::*;

fn yaml_value(r: &Request) -> Value {
    serde_json::to_value(r).unwrap()
}

#[test]
fn ac01_a_request_kind_values_default_and_http_not_written() {
    for (kind, text) in [
        (RequestKind::Http, "http"),
        (RequestKind::Graphql, "graphql"),
        (RequestKind::Websocket, "websocket"),
        (RequestKind::Sse, "sse"),
    ] {
        assert_eq!(serde_json::to_value(kind).unwrap(), json!(text));
        assert_eq!(
            serde_json::from_value::<RequestKind>(json!(text)).unwrap(),
            kind
        );
        assert_eq!(to_yaml(&kind).unwrap().trim(), text);
        assert_eq!(from_yaml::<RequestKind>(text).unwrap(), kind);
    }
    assert_eq!(RequestKind::default(), RequestKind::Http);

    let http = get_json();
    let v = yaml_value(&http);
    assert!(v.get("kind").is_none(), "{v}");
    assert!(!to_yaml(&http).unwrap().contains("kind:"));
    let mut without = v.clone();
    without.as_object_mut().unwrap().remove("kind");
    let back: Request = serde_json::from_value(without).unwrap();
    assert_eq!(back.kind, RequestKind::Http);

    let gql = countries();
    assert_eq!(yaml_value(&gql)["kind"], json!("graphql"));
}

#[test]
fn ac01_b_graphql_body_round_trip_optional_keys_and_extra() {
    let full = graphql_body("{ a }", "{\"x\":1}", Some("Q"));
    let v = serde_json::to_value(&full).unwrap();
    assert_eq!(v["type"], json!("graphql"));
    assert_eq!(v["query"], json!("{ a }"));
    assert_eq!(serde_json::from_value::<Body>(v).unwrap(), full);
    let yaml = to_yaml(&full).unwrap();
    assert_eq!(from_yaml::<Body>(&yaml).unwrap(), full);

    let bare = graphql_body("{ a }", "", None);
    let v = serde_json::to_value(&bare).unwrap();
    let obj = v.as_object().unwrap();
    assert!(!obj.contains_key("variables"), "{v}");
    assert!(!obj.contains_key("operation_name"), "{v}");

    let yaml = "type: graphql\nquery: ''\nx-future: 1\n";
    let body: Body = from_yaml(yaml).unwrap();
    match &body {
        Body::Graphql { extra, query, .. } => {
            assert_eq!(query, "");
            assert!(extra.contains_key("x-future"), "{extra:?}");
        }
        other => panic!("not graphql: {other:?}"),
    }
    let again = to_yaml(&body).unwrap();
    assert!(again.contains("x-future: 1"), "{again}");
    assert_eq!(from_yaml::<Body>(&again).unwrap(), body);
}

#[test]
fn ac01_c_realtime_spec_round_trip_and_none_not_written() {
    let mut extra = Extra::new();
    extra.insert("x-later".into(), json!(true));
    let spec = RealtimeSpec {
        messages: vec![
            SavedMessage {
                name: "ping".into(),
                format: MessageFormat::Json,
                text: r#"{"type":"ping"}"#.into(),
            },
            SavedMessage {
                name: "raw".into(),
                format: MessageFormat::Binary,
                text: "AAEC".into(),
            },
        ],
        ping_interval_s: Some(30),
        reconnect: Some(true),
        extra,
    };
    let json_text = serde_json::to_string(&spec).unwrap();
    assert_eq!(
        serde_json::from_str::<RealtimeSpec>(&json_text).unwrap(),
        spec
    );
    let yaml = to_yaml(&spec).unwrap();
    assert_eq!(from_yaml::<RealtimeSpec>(&yaml).unwrap(), spec);
    assert!(yaml.contains("x-later"), "{yaml}");
    for (format, text) in [
        (MessageFormat::Text, "text"),
        (MessageFormat::Json, "json"),
        (MessageFormat::Binary, "binary"),
    ] {
        assert_eq!(serde_json::to_value(format).unwrap(), json!(text));
    }

    let r = get_json();
    assert!(r.realtime.is_none());
    assert!(yaml_value(&r).get("realtime").is_none());
}

fn handshake() -> SessionHandshake {
    SessionHandshake {
        sent: SentRequest {
            method: "GET".into(),
            url: "ws://127.0.0.1:1/ws/chat?room=ops".into(),
            version: HttpVersion::Http11,
            headers: vec![],
            body_size: 0,
        },
        status: 101,
        reason: "Switching Protocols".into(),
        headers: vec![],
        timing: Timing::default(),
        tls: None,
        subprotocol: Some("chat.v2".into()),
        warnings: vec![],
        at_unix_us: 1,
    }
}

#[test]
fn ac01_d_session_event_json_by_type_and_round_trips() {
    let msg = SessionMessage {
        seq: 3,
        dir: MessageDir::Received,
        at_unix_us: 1_700_000_000_000_000,
        kind: MessageKind::Text,
        preview: "hi".into(),
        size: 2,
        sse_event: None,
        sse_id: None,
        rpc: None,
        event: None,
        ack_id: None,
        op_id: None,
        topic: None,
        qos: None,
        retain: None,
        packet_id: None,
    };
    let v = serde_json::to_value(SessionEvent::Message(msg.clone())).unwrap();
    assert_eq!(v["type"], json!("message"));
    assert_eq!(v["seq"], json!(3));
    assert_eq!(v["dir"], json!("received"));
    assert_eq!(v["kind"], json!("text"));
    assert_eq!(
        serde_json::from_value::<SessionEvent>(v).unwrap(),
        SessionEvent::Message(msg)
    );

    let v = serde_json::to_value(SessionEvent::Reconnecting {
        attempt: 2,
        delay_ms: 2000,
    })
    .unwrap();
    assert_eq!(
        v,
        json!({"type": "reconnecting", "attempt": 2, "delay_ms": 2000})
    );

    let closed = SessionEvent::Closed {
        code: Some(1000),
        reason: Some("bye".into()),
        by: CloseBy::Server,
    };
    let v = serde_json::to_value(&closed).unwrap();
    assert_eq!(
        v,
        json!({"type": "closed", "code": 1000, "reason": "bye", "by": {"kind": "server"}})
    );
    assert_eq!(serde_json::from_value::<SessionEvent>(v).unwrap(), closed);

    let err = CloseBy::Error {
        error: ErrorInfo {
            code: "ws.message_too_large".into(),
            message: "m".into(),
            detail: Default::default(),
        },
    };
    let v = serde_json::to_value(&err).unwrap();
    assert_eq!(v["kind"], json!("error"));
    assert_eq!(serde_json::from_value::<CloseBy>(v).unwrap(), err);

    let open = SessionEvent::Open {
        handshake: handshake(),
    };
    let v = serde_json::to_value(&open).unwrap();
    assert_eq!(v["type"], json!("open"));
    assert_eq!(v["handshake"]["subprotocol"], json!("chat.v2"));
    assert_eq!(serde_json::from_value::<SessionEvent>(v).unwrap(), open);

    let info = GraphqlSchemaInfo {
        fetched_unix_ms: 1,
        type_count: 18,
        schema_json: "{}".into(),
    };
    let body = MessageBody {
        format: MessageFormat::Binary,
        data: "AAEC".into(),
        size: 3,
        truncated: false,
    };
    let out = OutgoingMessage {
        format: MessageFormat::Json,
        text: "{}".into(),
    };
    let cmds = [
        SessionCmd::Send(out.clone()),
        SessionCmd::Close {
            code: Some(1000),
            reason: None,
        },
    ];
    assert_eq!(
        serde_json::from_str::<GraphqlSchemaInfo>(&serde_json::to_string(&info).unwrap()).unwrap(),
        info
    );
    assert_eq!(
        serde_json::from_str::<MessageBody>(&serde_json::to_string(&body).unwrap()).unwrap(),
        body
    );
    assert_eq!(
        serde_json::from_str::<OutgoingMessage>(&serde_json::to_string(&out).unwrap()).unwrap(),
        out
    );
    for cmd in cmds {
        let text = serde_json::to_string(&cmd).unwrap();
        assert_eq!(serde_json::from_str::<SessionCmd>(&text).unwrap(), cmd);
    }
}

/// Top-level keys of a YAML file, in order.
fn top_keys(text: &str) -> Vec<String> {
    text.lines()
        .filter(|l| !l.starts_with(' ') && !l.starts_with('-') && l.contains(':'))
        .map(|l| l.split(':').next().unwrap().to_string())
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn ac01_e_countries_yaml_layout_and_byte_stable_round_trip() {
    let fx = proto().await;
    let countries_file = fx.file(fx.ids.countries);
    let text = fs::read_to_string(&countries_file).unwrap();
    let keys = top_keys(&text);
    let name = keys.iter().position(|k| k == "name").unwrap();
    assert_eq!(keys[name + 1], "kind", "{text}");
    assert!(text.contains("kind: graphql"), "{text}");
    assert!(
        text.lines().any(|l| l.trim_start().starts_with("query: |")),
        "query not a block:\n{text}"
    );

    let chat_text = fs::read_to_string(fx.file(fx.ids.chat)).unwrap();
    let keys = top_keys(&chat_text);
    let body = keys.iter().position(|k| k == "body");
    let realtime = keys.iter().position(|k| k == "realtime").unwrap();
    if let Some(body) = body {
        assert_eq!(body + 1, realtime, "{chat_text}");
    }

    let before = snapshot(&fx.root);
    let mut opened = sendrook_workspace::open(&fx.root).unwrap();
    sendrook_workspace::save(&opened.workspace, &fx.root, &mut opened.file_index).unwrap();
    assert_eq!(snapshot(&fx.root), before);
}

/// Every file under `dir` (relative path → bytes), `.sendrook/` excluded.
pub fn snapshot(dir: &std::path::Path) -> std::collections::BTreeMap<String, Vec<u8>> {
    fn walk(
        root: &std::path::Path,
        dir: &std::path::Path,
        out: &mut std::collections::BTreeMap<String, Vec<u8>>,
    ) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            let rel = path
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            if rel.starts_with(".sendrook") {
                continue;
            }
            if path.is_dir() {
                walk(root, &path, out);
            } else {
                out.insert(rel, fs::read(&path).unwrap());
            }
        }
    }
    let mut out = Default::default();
    walk(dir, dir, &mut out);
    out
}

/// A copy of the committed `action/selftest` workspace (written by an earlier phase).
pub fn selftest_copy() -> (tempfile::TempDir, std::path::PathBuf) {
    fn copy(from: &std::path::Path, to: &std::path::Path) {
        fs::create_dir_all(to).unwrap();
        for entry in fs::read_dir(from).unwrap() {
            let path = entry.unwrap().path();
            let dest = to.join(path.file_name().unwrap());
            if path.is_dir() {
                copy(&path, &dest);
            } else {
                fs::copy(&path, &dest).unwrap();
            }
        }
    }
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("selftest");
    copy(&repo_root().join("action/selftest"), &dir);
    (tmp, dir)
}

#[test]
fn ac01_f_existing_http_files_load_and_save_unchanged() {
    let (_tmp, dir) = selftest_copy();
    let before = snapshot(&dir);
    let mut opened = sendrook_workspace::open(&dir).unwrap();
    sendrook_workspace::save(&opened.workspace, &dir, &mut opened.file_index).unwrap();
    assert_eq!(snapshot(&dir), before);
}

fn find_node(nodes: &[TreeNode], id: Id) -> Option<&TreeNode> {
    nodes.iter().find_map(|n| {
        if n.id == id {
            Some(n)
        } else {
            find_node(&n.children, id)
        }
    })
}

#[tokio::test(flavor = "multi_thread")]
async fn ac01_g_tree_node_request_kind() {
    let fx = proto().await;
    let tree = fx.engine.tree().await.unwrap();
    let chat = find_node(&tree.nodes, fx.ids.chat).unwrap();
    assert_eq!(chat.request_kind, Some(RequestKind::Websocket));
    let gql = find_node(&tree.nodes, fx.ids.countries).unwrap();
    assert_eq!(gql.request_kind, Some(RequestKind::Graphql));
    let coll = find_node(&tree.nodes, fx.ids.protocols).unwrap();
    assert_eq!(coll.kind, NodeKind::Collection);
    assert_eq!(coll.request_kind, None);
}

#[test]
fn ac01_h_bindings_have_every_m7a_type_and_command() {
    let text = fs::read_to_string(repo_root().join("app/ui/src/lib/bindings.ts")).unwrap();
    for ty in [
        "RequestKind",
        "RealtimeSpec",
        "SavedMessage",
        "MessageFormat",
        "GraphqlSchemaInfo",
        "SessionEvent",
        "SessionHandshake",
        "SessionMessage",
        "MessageDir",
        "MessageKind",
        "CloseBy",
        "OutgoingMessage",
        "MessageBody",
    ] {
        assert!(
            text.contains(&format!("export type {ty} ")),
            "bindings.ts has no `export type {ty}`"
        );
    }
    for cmd in [
        "session_open",
        "session_send",
        "session_close",
        "session_message",
        "session_clear",
        "graphql_schema",
        "item_create",
    ] {
        assert!(
            text.contains(&format!("(\"{cmd}\"")),
            "bindings.ts does not invoke {cmd}"
        );
    }
}
