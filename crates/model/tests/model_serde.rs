//! Deterministic, lossless YAML for the persisted model.

use proptest::prelude::*;
use sendrook_model::{
    Auth, Body, ClientCert, Collection, EffectiveSettings, Extra, Folder, Id, Item, KeyValue,
    ModelError, MultipartPart, PartValue, RawLang, Request, RequestSettings, Workspace, from_yaml,
    to_yaml,
};

fn kv(key: &str, value: &str, enabled: bool) -> KeyValue {
    KeyValue {
        enabled,
        ..KeyValue::new(key, value)
    }
}

fn request(name: &str, body: Body) -> Request {
    Request {
        id: Id::new(),
        name: name.into(),
        method: "POST".into(),
        url: "https://example.com/{{path}}".into(),
        params: vec![kv("q", "yes", true), kv("off", "null", false)],
        path_params: vec![],
        headers: vec![kv("X-Trace", " 007 ", true)],
        disabled_auto_headers: vec!["User-Agent".into()],
        body,
        auth: Auth::Inherit,
        settings: RequestSettings::default(),
        description: String::new(),
        extra: Extra::new(),
        scripts: Default::default(),
    }
}

/// Serialized form must be stable: re-parsing and re-serializing gives the same bytes.
fn assert_stable<T>(v: &T) -> String
where
    T: serde::Serialize + serde::de::DeserializeOwned + PartialEq + std::fmt::Debug,
{
    let first = to_yaml(v).unwrap();
    let back: T = from_yaml(&first).unwrap();
    assert_eq!(back, *v, "round-trip changed the value:\n{first}");
    let second = to_yaml(&back).unwrap();
    assert_eq!(first, second, "second save not byte-identical");
    assert!(first.ends_with('\n'), "must end with LF:\n{first:?}");
    assert!(!first.contains('\r'), "must not contain CR:\n{first:?}");
    first
}

#[test]
fn raw_body_multiline_is_block_scalar_with_type_tag() {
    let r = request("raw", Body::raw(RawLang::Json, "a\nb"));
    let yaml = assert_stable(&r);
    assert!(
        yaml.contains("type: raw"),
        "enum must be tagged `type: raw`:\n{yaml}"
    );
    assert!(
        yaml.contains("text: |"),
        "multi-line text must be a `|` block:\n{yaml}"
    );
    assert!(yaml.ends_with('\n'));
    assert!(!yaml.contains('\r'));
}

#[test]
fn unknown_key_survives_round_trip() {
    let src = format!(
        "id: {}\nname: r\nmethod: GET\nurl: https://x.test\nx-custom: 1\n",
        Id::new()
    );
    let parsed: Request = from_yaml(&src).unwrap();
    let out = to_yaml(&parsed).unwrap();
    assert!(out.contains("x-custom: 1"), "unknown key lost:\n{out}");
    let reparsed: Request = from_yaml(&out).unwrap();
    assert_eq!(reparsed, parsed);
}

#[test]
fn nested_unknown_keys_survive_round_trip() {
    let raw = format!(
        "id: {}
name: r
method: POST
url: https://x.test
headers:
- key: A
  value: b
  x-hdr: 1
body:
  type: raw
  lang: json
  text: hello
  x-body: keep
settings:
  timeout_ms: 5
  client_cert:
    cert_path: c.pem
    key_path: k.pem
    x-cert: true
  x-set: s
",
        Id::new()
    );
    let multipart = format!(
        "id: {}
name: m
method: POST
url: https://x.test
body:
  type: multipart
  parts:
  - name: f
    value:
      type: text
      value: v
      x-val: 2
    x-part: 3
  x-body: 4
",
        Id::new()
    );
    for src in [raw, multipart] {
        let parsed: Request = from_yaml(&src).unwrap();
        let out = to_yaml(&parsed).unwrap();
        assert_eq!(out, src, "unknown nested keys changed");
        let reparsed: Request = from_yaml(&out).unwrap();
        assert_eq!(reparsed, parsed);
    }
}

#[test]
fn full_tree_is_deterministic() {
    let bodies = vec![
        Body::None,
        Body::raw(RawLang::Xml, "<a>\n  <b/>\n</a>\n"),
        Body::raw(RawLang::Text, "single line"),
        Body::raw(RawLang::Html, "\tindented\nlast"),
        Body::raw(RawLang::Javascript, "  lead\n\ntrail  \n\n"),
        Body::form_urlencoded(vec![kv("a", "1", true), kv("b", "no", false)]),
        Body::multipart(vec![
            MultipartPart::new("t", PartValue::text("line1\nline2")),
            MultipartPart {
                enabled: false,
                ..MultipartPart::new(
                    "f",
                    PartValue::file("files/a.bin", Some("application/octet-stream".into())),
                )
            },
            MultipartPart::new("g", PartValue::file("b.txt", None)),
        ]),
        Body::binary("data/blob.bin"),
    ];
    let mut requests: Vec<Item> = bodies
        .into_iter()
        .enumerate()
        .map(|(i, b)| Item::Request(request(&format!("req {i}"), b)))
        .collect();

    let mut with_settings = request("tuned", Body::None);
    with_settings.auth = Auth::None;
    with_settings.settings = RequestSettings {
        timeout_ms: Some(1500),
        follow_redirects: Some(false),
        max_redirects: Some(3),
        verify_tls: Some(false),
        proxy: Some("socks5://127.0.0.1:1080".into()),
        client_cert: Some(ClientCert::new("c.pem", "k.pem")),
        spill_bytes: Some(42),
        extra: Extra::new(),
    };
    with_settings
        .extra
        .insert("x-note".into(), "keep me".into());
    requests.push(Item::Request(with_settings.clone()));

    for item in &requests {
        if let Item::Request(r) = item {
            assert_stable(r);
        }
    }

    let inner = Folder {
        variables: vec![],
        headers: vec![],
        id: Id::new(),
        name: "inner".into(),
        auth: Auth::None,
        settings: RequestSettings {
            timeout_ms: Some(10),
            ..Default::default()
        },
        description: String::new(),
        items: vec![Item::Request(with_settings)],
        extra: Extra::new(),
        scripts: Default::default(),
    };
    let outer = Folder {
        variables: vec![],
        headers: vec![],
        id: Id::new(),
        name: "outer: folder".into(),
        auth: Auth::Inherit,
        settings: RequestSettings::default(),
        description: String::new(),
        items: vec![Item::Folder(inner)],
        extra: Extra::new(),
        scripts: Default::default(),
    };
    assert_stable(&outer);

    let mut items = requests;
    items.push(Item::Folder(outer));
    let collection = Collection {
        variables: vec![],
        headers: vec![],
        id: Id::new(),
        name: "Coll".into(),
        auth: Auth::Inherit,
        settings: RequestSettings {
            verify_tls: Some(false),
            ..Default::default()
        },
        description: String::new(),
        items,
        extra: Extra::new(),
        scripts: Default::default(),
    };
    assert_stable(&collection);

    let mut ws_extra = Extra::new();
    ws_extra.insert("x-custom".into(), 1.into());
    let ws = Workspace {
        default_env: None,
        variables: vec![],
        environments: vec![],
        id: Id::new(),
        name: "WS".into(),
        format_version: 1,
        settings: RequestSettings {
            follow_redirects: Some(true),
            ..Default::default()
        },
        collections: vec![collection],
        examples: Default::default(),
        extra: ws_extra,
    };
    assert_stable(&ws);
}

#[test]
fn malformed_yaml_is_model_yaml_error_with_line() {
    let err = from_yaml::<Request>("name: ok\nurl: [unclosed\nmethod: GET\n").unwrap_err();
    assert_eq!(err.code(), "model.yaml");
    match err {
        ModelError::Yaml { line, .. } => assert!(line >= 1, "line must be 1-based, got {line}"),
        #[allow(unreachable_patterns)]
        other => panic!("expected ModelError::Yaml, got {other:?}"),
    }
}

#[test]
fn overlay_child_wins_and_effective_defaults() {
    let parent = RequestSettings {
        timeout_ms: Some(100),
        follow_redirects: Some(false),
        max_redirects: Some(1),
        ..Default::default()
    };
    let child = RequestSettings {
        timeout_ms: Some(5),
        proxy: Some("http://p:8080".into()),
        ..Default::default()
    };
    let merged = parent.overlay(&child);
    assert_eq!(merged.timeout_ms, Some(5));
    assert_eq!(merged.follow_redirects, Some(false));
    assert_eq!(merged.max_redirects, Some(1));
    assert_eq!(merged.proxy.as_deref(), Some("http://p:8080"));
    assert_eq!(merged.verify_tls, None);

    assert_eq!(
        RequestSettings::default().effective(),
        EffectiveSettings {
            timeout_ms: 0,
            follow_redirects: true,
            max_redirects: 10,
            verify_tls: true,
            proxy: None,
            client_cert: None,
            spill_bytes: 10 * 1024 * 1024,
            decompress: true,
        }
    );
}

// ---- property test: ≥256 random requests ----

fn tricky_string() -> impl Strategy<Value = String> {
    prop_oneof![
        Just(String::new()),
        Just("yes".to_string()),
        Just("no".to_string()),
        Just("null".to_string()),
        Just("~".to_string()),
        Just("true".to_string()),
        Just("0123".to_string()),
        Just("1e3".to_string()),
        Just("-1".to_string()),
        Just(" lead".to_string()),
        Just("trail ".to_string()),
        Just("a\nb".to_string()),
        Just("a\n".to_string()),
        Just("\n\nx\n\n".to_string()),
        Just("  indented\nnext".to_string()),
        Just("tab\there".to_string()),
        Just("'single' \"double\"".to_string()),
        Just("key: value # not comment".to_string()),
        Just("- item".to_string()),
        Just("Tiếng Việt ĐƯỢC".to_string()),
        "[ \\ta-zA-Z0-9à-ỹ'\"\\\\:#{}\\[\\],&*!|>%@`-]{0,24}",
        "[ \\t\\na-zA-Z0-9à-ỹ'\":#-]{0,40}",
    ]
}

fn key_values() -> impl Strategy<Value = Vec<KeyValue>> {
    prop::collection::vec(
        (tricky_string(), tricky_string(), any::<bool>()).prop_map(|(key, value, enabled)| {
            KeyValue {
                enabled,
                ..KeyValue::new(key, value)
            }
        }),
        0..4,
    )
}

fn raw_lang() -> impl Strategy<Value = RawLang> {
    prop_oneof![
        Just(RawLang::Json),
        Just(RawLang::Xml),
        Just(RawLang::Text),
        Just(RawLang::Html),
        Just(RawLang::Javascript),
    ]
}

fn body() -> impl Strategy<Value = Body> {
    let part = (
        tricky_string(),
        any::<bool>(),
        prop_oneof![
            tricky_string().prop_map(PartValue::text),
            (tricky_string(), prop::option::of(tricky_string()))
                .prop_map(|(path, content_type)| PartValue::file(path, content_type)),
        ],
    )
        .prop_map(|(name, enabled, value)| MultipartPart {
            enabled,
            ..MultipartPart::new(name, value)
        });
    prop_oneof![
        Just(Body::None),
        (raw_lang(), tricky_string()).prop_map(|(lang, text)| Body::raw(lang, text)),
        key_values().prop_map(Body::form_urlencoded),
        prop::collection::vec(part, 0..3).prop_map(Body::multipart),
        tricky_string().prop_map(Body::binary),
    ]
}

fn settings() -> impl Strategy<Value = RequestSettings> {
    (
        prop::option::of(any::<u64>()),
        prop::option::of(any::<bool>()),
        prop::option::of(any::<u32>()),
        prop::option::of(any::<bool>()),
        prop::option::of(tricky_string()),
        prop::option::of(
            (tricky_string(), tricky_string())
                .prop_map(|(cert_path, key_path)| ClientCert::new(cert_path, key_path)),
        ),
        prop::option::of(any::<u64>()),
    )
        .prop_map(
            |(
                timeout_ms,
                follow_redirects,
                max_redirects,
                verify_tls,
                proxy,
                client_cert,
                spill_bytes,
            )| {
                RequestSettings {
                    timeout_ms,
                    follow_redirects,
                    max_redirects,
                    verify_tls,
                    proxy,
                    client_cert,
                    spill_bytes,
                    extra: Extra::new(),
                }
            },
        )
}

fn extra() -> impl Strategy<Value = Extra> {
    prop::collection::btree_map("x-[a-z]{1,8}", tricky_string(), 0..3).prop_map(|m| {
        m.into_iter()
            .map(|(k, v)| (k, serde_json::Value::String(v)))
            .collect()
    })
}

fn any_request() -> impl Strategy<Value = Request> {
    (
        (tricky_string(), tricky_string(), tricky_string()),
        key_values(),
        key_values(),
        prop::collection::vec(tricky_string(), 0..3),
        body(),
        prop_oneof![Just(Auth::Inherit), Just(Auth::None)],
        settings(),
        extra(),
    )
        .prop_map(
            |(
                (name, method, url),
                params,
                headers,
                disabled_auto_headers,
                body,
                auth,
                settings,
                extra,
            )| {
                Request {
                    id: Id::new(),
                    name,
                    method,
                    url,
                    params,
                    path_params: vec![],
                    headers,
                    disabled_auto_headers,
                    body,
                    auth,
                    settings,
                    description: String::new(),
                    extra,
                    scripts: Default::default(),
                }
            },
        )
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn random_request_round_trips_byte_identical(r in any_request()) {
        let first = to_yaml(&r).unwrap();
        let back: Request = from_yaml(&first).unwrap();
        prop_assert_eq!(&back, &r, "yaml was:\n{}", first);
        let second = to_yaml(&back).unwrap();
        prop_assert_eq!(&first, &second);
        prop_assert!(first.ends_with('\n'));
        prop_assert!(!first.contains('\r'));
    }
}
