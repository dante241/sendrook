//! Request kinds in the model. One test per clause: AC-01.a kind strings + default,
//! AC-01.b GraphQL body, AC-01.c realtime spec, AC-01.d session events, AC-01.e YAML
//! layout, AC-01.f HTTP bytes kept; `Request::apply(RequestEdit::Kind(k))` per D3/D33:
//! AC-03.a lift Raw JSON, AC-03.b other body, AC-03.c lower to Raw JSON, AC-03.d realtime
//! kinds, AC-03.e same kind; AC-03.g `Request::new_of_kind`.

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

fn gql(query: &str, variables: &str, op: Option<&str>) -> Body {
    let operation_name = op.map(Into::into);
    let (query, variables, extra) = (query.into(), variables.into(), Extra::new());
    Body::Graphql {
        query,
        variables,
        operation_name,
        extra,
    }
}

#[test]
fn ac01_a_kind_strings_default_http_unwritten() {
    assert_eq!(CURRENT_FORMAT_VERSION, 11);
    use RequestKind::*;
    for (k, s, v) in [(Http, "http", None), (Graphql, "graphql", Some(7))]
        .into_iter()
        .chain([(Websocket, "websocket", Some(7)), (Sse, "sse", Some(7))])
    {
        assert_eq!(rt(&k), json!(s));
        // Contract: `Http` → `None`, the other three → `Some(7)`.
        assert_eq!((k.min_format_version(), k.is_http()), (v, k == Http));
    }
    assert_eq!(RequestKind::default(), Http);
    let id = Id::new();
    let r: Request = from_yaml(&format!("id: {id}\nname: a\nmethod: GET\nurl: u\n")).unwrap();
    assert_eq!((r.kind, &r.realtime), (Http, &None));
    assert!(!keys(&to_yaml(&r).unwrap()).contains(&"kind"));
    assert!(serde_json::to_value(&r).unwrap().get("kind").is_none());
    assert_eq!(rt(&Request::new_of_kind("s", Sse))["kind"], json!("sse"));
}

#[test]
fn ac01_b_graphql_body_round_trip_skips_empty_keeps_extra() {
    let full =
        json!({"type": "graphql", "query": "{ a }", "variables": "{}", "operation_name": "Q"});
    assert_eq!(rt(&gql("{ a }", "{}", Some("Q"))), full);
    assert_eq!(
        rt(&gql("{ a }", "", None)),
        json!({"type": "graphql", "query": "{ a }"})
    );
    let b: Body = from_yaml("type: graphql\nquery: ''\nx-future: 1\n").unwrap();
    let Body::Graphql { extra, .. } = &b else {
        panic!("{b:?}")
    };
    assert_eq!(extra.get("x-future"), Some(&json!(1)));
    assert!(to_yaml(&b).unwrap().contains("x-future: 1"));
}

#[test]
fn ac01_c_realtime_spec_round_trip_with_extra_none_unwritten() {
    let mut extra = Extra::new();
    extra.insert("x-later".into(), json!([1]));
    let m = |format| SavedMessage {
        name: "m".into(),
        format,
        text: "t".into(),
    };
    let messages = vec![
        m(MessageFormat::Text),
        m(MessageFormat::Json),
        m(MessageFormat::Binary),
    ];
    let spec = RealtimeSpec {
        messages,
        ping_interval_s: Some(30),
        reconnect: Some(true),
        extra,
    };
    let j = rt(&spec);
    assert_eq!(j["x-later"], json!([1]));
    let formats: Vec<&Value> = (0..3).map(|i| &j["messages"][i]["format"]).collect();
    assert_eq!(formats, [&json!("text"), &json!("json"), &json!("binary")]);
    // Contract: empty `messages` is not written.
    assert!(rt(&RealtimeSpec::default()).get("messages").is_none());
    let r = Request::new_of_kind("h", RequestKind::Http);
    assert_eq!(r.realtime, None);
    assert!(!keys(&to_yaml(&r).unwrap()).contains(&"realtime"));
}

#[test]
fn ac01_d_session_events_tagged_by_type_and_dtos_round_trip() {
    let sent = SentRequest {
        method: "GET".into(),
        url: "ws://h/".into(),
        version: HttpVersion::Http11,
        headers: vec![],
        body_size: 0,
    };
    let handshake = SessionHandshake {
        sent,
        status: 101,
        reason: "Switching Protocols".into(),
        headers: vec![],
        timing: Timing::default(),
        tls: None,
        subprotocol: Some("chat.v2".into()),
        warnings: vec![],
        at_unix_us: 1,
    };
    let msg = SessionMessage {
        seq: 3,
        dir: MessageDir::Received,
        at_unix_us: 1,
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
    let open = rt(&SessionEvent::Open { handshake });
    assert_eq!(
        (&open["type"], &open["handshake"]["subprotocol"]),
        (&json!("open"), &json!("chat.v2"))
    );
    let m = rt(&SessionEvent::Message(msg));
    assert_eq!(
        [&m["type"], &m["seq"], &m["dir"], &m["kind"]],
        [
            &json!("message"),
            &json!(3),
            &json!("received"),
            &json!("text")
        ]
    );
    let re = SessionEvent::Reconnecting {
        attempt: 2,
        delay_ms: 2000,
    };
    assert_eq!(
        rt(&re),
        json!({"type": "reconnecting", "attempt": 2, "delay_ms": 2000})
    );
    let closed = SessionEvent::Closed {
        code: Some(1000),
        reason: Some("bye".into()),
        by: CloseBy::Server,
    };
    let want = json!({"type": "closed", "code": 1000, "reason": "bye", "by": {"kind": "server"}});
    assert_eq!(rt(&closed), want);
    for by in [CloseBy::Client, CloseBy::Cancelled] {
        rt(&SessionEvent::Closed {
            code: None,
            reason: None,
            by,
        });
    }
    rt(&GraphqlSchemaInfo {
        fetched_unix_ms: 1,
        type_count: 2,
        schema_json: "{}".into(),
    });
    rt(&MessageBody {
        format: MessageFormat::Text,
        data: "d".into(),
        size: 1,
        truncated: false,
    });
    let out = OutgoingMessage {
        format: MessageFormat::Binary,
        text: "AAE=".into(),
    };
    rt(&SessionCmd::Send(out.clone()));
    rt(&SessionCmd::Close {
        code: Some(1000),
        reason: None,
    });
    rt(&out);
    rt(&TemplateField::GraphqlQuery);
    rt(&TemplateField::GraphqlVariables);
}

#[test]
fn ac01_e_countries_yaml_layout_and_byte_stable() {
    let mut c = Request::new_of_kind("Countries", RequestKind::Graphql);
    c.body = gql(
        "query Countries {\n  name\n}",
        "{\"continent\": \"AS\"}",
        Some("Countries"),
    );
    let mut w = Request::new_of_kind("Chat stream", RequestKind::Websocket);
    w.body = Body::raw(RawLang::Text, "kept");
    let realtime_after_body = next_key(&to_yaml(&w).unwrap(), "body") == Some("realtime");
    assert!(realtime_after_body, "{}", to_yaml(&w).unwrap());
    for (r, kind, must) in [(c, "graphql", "query: |"), (w, "websocket", "\nrealtime:")] {
        let first = to_yaml(&r).unwrap();
        assert_eq!(next_key(&first, "name"), Some("kind"), "{first}");
        assert!(first.contains(&format!("\nkind: {kind}\n")), "{first}");
        assert!(first.contains(must), "{must}:\n{first}");
        let back: Request = from_yaml(&first).unwrap();
        assert_eq!((&back, to_yaml(&back).unwrap()), (&r, first));
    }
}

#[test]
fn ac01_f_existing_http_request_file_byte_stable() {
    let id = Id::new();
    let head = format!("id: {id}\nname: Post\nmethod: POST\nurl: https://x/u\n");
    let file = head
        + "headers:\n- key: A\n  value: \"2\"\nbody:\n  type: raw\n  lang: json\n  text: |-\n    {\n    }\nx-custom: keep\n";
    let r: Request = from_yaml(&file).unwrap();
    assert_eq!((r.kind, to_yaml(&r).unwrap()), (RequestKind::Http, file));
}

/// HTTP request with two headers and `body`.
fn http(method: &str, body: Body) -> Request {
    let mut r = Request::new_of_kind("Q", RequestKind::Http);
    r.method = method.into();
    r.headers = vec![
        KeyValue::new("Content-Type", "application/json"),
        KeyValue::new("X-Trace", "t1"),
    ];
    r.body = body;
    r
}

fn to(mut r: Request, k: RequestKind) -> Request {
    r.apply(RequestEdit::Kind(k));
    r
}

#[test]
fn ac03_a_raw_json_with_query_lifts_into_graphql() {
    let text = r#"{"query":"{ a }","variables":{"x":1},"operationName":"Q"}"#;
    let before = http("POST", Body::raw(RawLang::Json, text));
    let r = to(before.clone(), RequestKind::Graphql);
    assert_eq!((r.kind, r.method.as_str()), (RequestKind::Graphql, "POST"));
    assert_eq!(r.body, gql("{ a }", "{\n  \"x\": 1\n}", Some("Q")));
    assert_eq!(r.headers, before.headers);
    let text = r#"{"query":"{ b }","variables":"{\"y\": 2}"}"#;
    let r = to(
        http("POST", Body::raw(RawLang::Json, text)),
        RequestKind::Graphql,
    );
    assert_eq!(
        r.body,
        gql("{ b }", "{\"y\": 2}", None),
        "string variables kept"
    );
}

#[test]
fn ac03_b_other_body_becomes_empty_graphql_and_post() {
    let r = to(
        http("GET", Body::raw(RawLang::Text, "hello")),
        RequestKind::Graphql,
    );
    assert_eq!((r.kind, r.method.as_str()), (RequestKind::Graphql, "POST"));
    assert_eq!(r.body, gql("", "", None));
}

#[test]
fn ac03_c_graphql_lowers_to_pretty_raw_json() {
    let body = gql("{ a }", "{\n  \"x\": 1\n}", Some("Q"));
    let mut g = http("POST", body.clone());
    g.kind = RequestKind::Graphql;
    let r = to(g.clone(), RequestKind::Http);
    assert_eq!((r.kind, &r.headers), (RequestKind::Http, &g.headers));
    let Body::Raw { lang, text, .. } = &r.body else {
        panic!("{:?}", r.body)
    };
    assert_eq!(*lang, RawLang::Json);
    let v: Value = serde_json::from_str(text).unwrap();
    assert_eq!(
        (&v["query"], &v["operationName"]),
        (&json!("{ a }"), &json!("Q"))
    );
    assert_eq!(v.as_object().unwrap().len(), 3, "{text}");
    assert!(
        text.contains("\n  \"query\": "),
        "pretty, 2 spaces:\n{text}"
    );
    assert_eq!(to(r, RequestKind::Graphql).body, body, "nothing lost");
    g.body = gql("{ a }", "", None);
    let Body::Raw { text, .. } = to(g, RequestKind::Http).body else {
        panic!()
    };
    let v: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(v, json!({"query": "{ a }"}));
}

#[test]
fn ac03_d_realtime_kinds_keep_body_and_method_get_default_spec() {
    let body = Body::raw(RawLang::Text, "hello");
    let mut r = to(http("POST", body.clone()), RequestKind::Websocket);
    assert_eq!(
        (r.kind, &r.body, r.method.as_str()),
        (RequestKind::Websocket, &body, "POST")
    );
    assert_eq!(r.realtime, Some(RealtimeSpec::default()));
    let spec = RealtimeSpec {
        ping_interval_s: Some(15),
        ..RealtimeSpec::default()
    };
    r.apply(RequestEdit::Realtime(Some(spec.clone())));
    let r = to(r, RequestKind::Sse);
    assert_eq!(
        (r.kind, &r.realtime, &r.body),
        (RequestKind::Sse, &Some(spec), &body)
    );
    let r = to(r, RequestKind::Http);
    assert_eq!(
        (r.kind, &r.body, r.method.as_str()),
        (RequestKind::Http, &body, "POST")
    );
}

#[test]
fn ac03_e_same_kind_changes_nothing() {
    let json = r#"{"query":"{ a }","variables":{"x":1},"operationName":"Q"}"#;
    let bodies = [
        Body::raw(RawLang::Json, json),
        Body::raw(RawLang::Text, "hello"),
        gql("{ a }", "{}", Some("Q")),
        Body::None,
    ];
    use RequestKind::*;
    for k in [Http, Graphql, Websocket, Sse] {
        for body in &bodies {
            let mut r = http("PUT", body.clone());
            r.kind = k;
            assert_eq!(to(r.clone(), k), r, "{k:?} {body:?}");
        }
    }
    let edit: RequestEdit = serde_json::from_value(json!({"Kind": "graphql"})).unwrap();
    assert_eq!(edit, RequestEdit::Kind(Graphql));
}

#[test]
fn ac03_g_new_of_kind_sets_method_body_and_realtime() {
    let g = Request::new_of_kind("G", RequestKind::Graphql);
    assert_eq!(
        (g.name.as_str(), g.kind, g.method.as_str()),
        ("G", RequestKind::Graphql, "POST")
    );
    assert_eq!((&g.body, &g.realtime), (&gql("", "", None), &None));
    for k in [RequestKind::Websocket, RequestKind::Sse] {
        let r = Request::new_of_kind("S", k);
        assert_eq!((r.kind, r.method.as_str()), (k, "GET"));
        assert_eq!(r.realtime, Some(RealtimeSpec::default()));
    }
    let h = Request::new_of_kind("H", RequestKind::Http);
    assert_eq!(
        (h.kind, &h.realtime, &h.body),
        (RequestKind::Http, &None, &Body::None)
    );
}
