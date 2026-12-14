//! Deterministic, lossless YAML for the persisted model.

use proptest::prelude::*;
use sendrook_model::{
    Auth, Body, ClientCert, Collection, EffectiveSettings, Extra, Folder, Id, Item, KeyValue,
    ModelError, MultipartPart, PartValue, RawLang, Request, RequestSettings, Workspace, from_yaml,
    to_yaml,
};

/// Load-test types and `ReportKind::Html` (JSON shape and lossless round trip).
mod load {
    use std::collections::BTreeMap;

    use sendrook_model::{
        AxisTick, ChartAxis, Diagnostic, ErrorCount, LoadBucket, LoadConfig, LoadEvent,
        LoadOptions, LoadPlan, LoadReport, LoadTargetRequest, LoadThresholdKind, LoadThresholds,
        LoadTotals, ReportKind, RunTargetInfo, RunTargetKind, SendContext, ThresholdResult,
    };
    use serde::{Serialize, de::DeserializeOwned};
    use serde_json::{Value, json};

    fn round_trip<T: Serialize + DeserializeOwned + PartialEq + std::fmt::Debug>(v: &T) -> Value {
        let json = serde_json::to_value(v).unwrap();
        assert_eq!(&serde_json::from_value::<T>(json.clone()).unwrap(), v);
        json
    }

    fn warning() -> Diagnostic {
        Diagnostic {
            code: "load.remote_target".into(),
            args: BTreeMap::from([("host".into(), "api.example.com".into())]),
            message: "remote".into(),
        }
    }

    fn config(rps: Option<u32>) -> LoadConfig {
        LoadConfig {
            vus: 50,
            rps,
            duration_ms: 120_000,
            ramp_up_ms: 30_000,
            no_limits: false,
        }
    }

    fn target() -> RunTargetInfo {
        RunTargetInfo {
            kind: RunTargetKind::Collection,
            id: "01ARZ3NDEKTSV4RRFFQ69G5FAV".parse().unwrap(),
            name: "Shop API".into(),
        }
    }

    fn request() -> LoadTargetRequest {
        LoadTargetRequest {
            id: "01ARZ3NDEKTSV4RRFFQ69G5FAW".parse().unwrap(),
            name: "Key".into(),
            method: "GET".into(),
            url: "{{baseUrl}}/ok?api_key=***".into(),
        }
    }

    fn bucket(at_ms: u64) -> LoadBucket {
        LoadBucket {
            at_ms,
            width_ms: 1000,
            requests: 40,
            errors: 2,
            dropped: 1,
            vus: 10,
            p50_us: 12_300,
            p95_us: 45_600,
            p99_us: 78_900,
            status_2xx: 35,
            status_3xx: 1,
            status_4xx: 2,
            status_5xx: 1,
        }
    }

    fn totals() -> LoadTotals {
        LoadTotals {
            requests: 400,
            errors: 8,
            dropped: 3,
            checks_passed: 390,
            checks_failed: 10,
            error_rate: 2.0,
            rps: 199.5,
            min_us: 1_000,
            p50_us: 12_300,
            p95_us: 45_600,
            p99_us: 78_900,
            max_us: 99_000,
        }
    }

    fn thresholds() -> Vec<ThresholdResult> {
        vec![
            ThresholdResult {
                kind: LoadThresholdKind::ErrorRate,
                limit: 1.0,
                actual: 2.0,
                passed: false,
            },
            ThresholdResult {
                kind: LoadThresholdKind::P95,
                limit: 500.0,
                actual: 45.6,
                passed: true,
            },
        ]
    }

    fn axis() -> ChartAxis {
        ChartAxis {
            y_max: 100.0,
            y_ticks: vec![0.0, 50.0, 100.0],
            x_ticks: vec![AxisTick {
                at_ms: 60_000,
                label: "1:00".into(),
            }],
        }
    }

    #[test]
    fn ac01_a_report_kind_html_is_html_and_others_keep_their_names() {
        for (kind, name) in [
            (ReportKind::Junit, "junit"),
            (ReportKind::Json, "json"),
            (ReportKind::Html, "html"),
        ] {
            assert_eq!(round_trip(&kind), json!(name));
        }
    }

    #[test]
    fn ac01_b_load_events_are_tagged_by_kind_and_round_trip() {
        let started = LoadEvent::Started {
            requests: 2,
            warnings: vec![],
        };
        assert_eq!(
            round_trip(&started),
            json!({"kind": "started", "requests": 2, "warnings": []})
        );
        let tick = round_trip(&LoadEvent::Tick(bucket(1000)));
        assert_eq!(tick["kind"], "tick", "{tick}");
        assert_eq!(tick["at_ms"], 1000, "{tick}");
        assert_eq!(tick["p95_us"], 45_600, "{tick}");
        let done = round_trip(&LoadEvent::Completed {
            totals: totals(),
            cancelled: true,
        });
        assert_eq!(done["kind"], "completed", "{done}");
        assert_eq!(done["cancelled"], true, "{done}");
        assert_eq!(done["totals"]["requests"], 400, "{done}");
        round_trip(&LoadEvent::Started {
            requests: 1,
            warnings: vec![warning()],
        });
    }

    #[test]
    fn ac01_c_threshold_kinds_are_snake_case() {
        assert_eq!(round_trip(&LoadThresholdKind::P95), json!("p95"));
        assert_eq!(
            round_trip(&LoadThresholdKind::ErrorRate),
            json!("error_rate")
        );
        let v = round_trip(&thresholds()[0]);
        assert_eq!(
            v,
            json!({"kind": "error_rate", "limit": 1.0, "actual": 2.0, "passed": false})
        );
    }

    #[test]
    fn ac01_c_config_rps_none_is_null_and_reads_back_none() {
        let v = round_trip(&config(None));
        assert_eq!(v["rps"], Value::Null, "{v}");
        assert!(v.as_object().unwrap().contains_key("rps"), "{v}");
        let back: LoadConfig = serde_json::from_value(v).unwrap();
        assert_eq!(back.rps, None);
        assert_eq!(round_trip(&config(Some(200)))["rps"], 200);
    }

    #[test]
    fn ac01_c_thresholds_plan_axis_and_error_count_round_trip() {
        assert_eq!(
            LoadThresholds::default(),
            LoadThresholds {
                max_error_rate_pct: None,
                max_p95_ms: None
            }
        );
        round_trip(&LoadThresholds {
            max_error_rate_pct: Some(1.5),
            max_p95_ms: Some(500),
        });
        round_trip(&LoadPlan {
            target: target(),
            requests: vec![request()],
            warnings: vec![warning()],
        });
        round_trip(&axis());
        let e = round_trip(&ErrorCount {
            code: "http.timeout".into(),
            count: 3,
        });
        assert_eq!(e, json!({"code": "http.timeout", "count": 3}));
        let options = LoadOptions {
            config: config(Some(200)),
            thresholds: LoadThresholds::default(),
            folders: vec!["Orders".into()],
            context: SendContext::default(),
        };
        assert_eq!(round_trip(&options)["folders"], json!(["Orders"]));
    }

    #[test]
    fn ac01_c_load_report_with_every_field_round_trips_with_field_keys() {
        let report = LoadReport {
            target: target(),
            environment: Some("dev".into()),
            config: config(Some(200)),
            requests: vec![request()],
            started_unix_ms: 1_797_156_000_000,
            finished_unix_ms: 1_797_156_120_000,
            elapsed_ms: 120_000,
            totals: totals(),
            connect_p50_us: 800,
            tls_p50_us: 1_500,
            buckets: vec![bucket(0), bucket(1000)],
            errors_by_code: vec![ErrorCount {
                code: "http.timeout".into(),
                count: 3,
            }],
            thresholds: thresholds(),
            warnings: vec![warning()],
            axis: axis(),
            cancelled: false,
            error: Some(warning()),
        };
        let v = round_trip(&report);
        let mut keys: Vec<&str> = v.as_object().unwrap().keys().map(String::as_str).collect();
        keys.sort_unstable();
        let mut want = vec![
            "target",
            "environment",
            "config",
            "requests",
            "started_unix_ms",
            "finished_unix_ms",
            "elapsed_ms",
            "totals",
            "connect_p50_us",
            "tls_p50_us",
            "buckets",
            "errors_by_code",
            "thresholds",
            "warnings",
            "axis",
            "cancelled",
            "error",
        ];
        want.sort_unstable();
        assert_eq!(keys, want);
    }
}

fn kv(key: &str, value: &str, enabled: bool) -> KeyValue {
    KeyValue {
        enabled,
        ..KeyValue::new(key, value)
    }
}

fn request(name: &str, body: Body) -> Request {
    Request {
        kind: Default::default(),
        realtime: None,
        grpc: None,
        mcp: None,
        graphql_ws: None,
        socketio: None,
        mqtt: None,
        soap: None,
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
        assertions: vec![],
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
                    kind: Default::default(),
                    realtime: None,
                    grpc: None,
                    mcp: None,
                    graphql_ws: None,
                    socketio: None,
                    mqtt: None,
                    soap: None,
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
                    assertions: vec![],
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

// ---- AC-01: run types serialize as the shared JSON contract ----

mod run {
    use sendrook_model::{
        Diagnostic, Id, IterationInfo, RunData, RunEvent, RunItem, RunOptions, RunOutcome,
        RunReport, RunTarget, RunTargetInfo, RunTargetKind, RunTotals, SendContext,
    };
    use serde_json::{Value, json};

    const ULID: &str = "01ARZ3NDEKTSV4RRFFQ69G5FAV";

    fn id() -> Id {
        ULID.parse().unwrap()
    }

    fn totals() -> RunTotals {
        RunTotals {
            requests: 2,
            passed: 1,
            failed: 1,
            errors: 0,
            skipped: 0,
            tests: 3,
            tests_passed: 2,
            tests_failed: 1,
        }
    }

    fn item() -> RunItem {
        RunItem {
            request_id: id(),
            name: "Get".into(),
            path: "Team API / Users / Get".into(),
            method: "GET".into(),
            url: "https://example.com/users".into(),
            status: None,
            reason: None,
            elapsed_us: 0,
            outcome: RunOutcome::Error,
            response_headers: vec![],
            timing: None,
            tests: vec![],
            warnings: vec![],
            script_logs: vec![],
            sent: None,
            error: None,
        }
    }

    fn report() -> RunReport {
        RunReport {
            target: RunTargetInfo {
                kind: RunTargetKind::Collection,
                id: id(),
                name: "Team API".into(),
            },
            environment: None,
            iteration_count: 1,
            data_file: None,
            data_rows: 0,
            delay_ms: 0,
            stop_on_failure: false,
            request_ids: vec![id()],
            started_unix_ms: 1,
            finished_unix_ms: 2,
            duration_us: 1000,
            iterations: vec![],
            totals: totals(),
            cancelled: false,
            stopped: false,
            error: None,
        }
    }

    fn keys(value: &Value) -> Vec<&str> {
        let mut keys: Vec<&str> = value
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        keys.sort_unstable();
        keys
    }

    fn sorted<'a>(names: &[&'a str]) -> Vec<&'a str> {
        let mut names = names.to_vec();
        names.sort_unstable();
        names
    }

    const REPORT_KEYS: &[&str] = &[
        "target",
        "environment",
        "iteration_count",
        "data_file",
        "data_rows",
        "delay_ms",
        "stop_on_failure",
        "request_ids",
        "started_unix_ms",
        "finished_unix_ms",
        "duration_us",
        "iterations",
        "totals",
        "cancelled",
        "stopped",
        "error",
    ];

    #[test]
    fn ac01_a_run_report_has_the_contract_keys_in_declaration_order() {
        let report = report();
        let value = serde_json::to_value(&report).unwrap();
        assert_eq!(keys(&value), sorted(REPORT_KEYS));
        for key in ["environment", "data_file", "error"] {
            assert_eq!(value[key], Value::Null, "{key} must be null, not absent");
        }
        let text = serde_json::to_string(&report).unwrap();
        let positions: Vec<usize> = REPORT_KEYS
            .iter()
            .map(|key| text.find(&format!("\"{key}\":")).unwrap())
            .collect();
        assert!(
            positions.windows(2).all(|w| w[0] < w[1]),
            "keys out of declaration order: {text}"
        );
        assert_eq!(
            value["target"],
            json!({"kind": "collection", "id": ULID, "name": "Team API"})
        );
        assert_eq!(
            keys(&value["totals"]),
            sorted(&[
                "requests",
                "passed",
                "failed",
                "errors",
                "skipped",
                "tests",
                "tests_passed",
                "tests_failed",
            ])
        );
        let back: RunReport = serde_json::from_value(value).unwrap();
        assert_eq!(back, report);
    }

    #[test]
    fn ac01_a_run_item_options_serialize_as_null() {
        let value = serde_json::to_value(item()).unwrap();
        assert_eq!(
            keys(&value),
            sorted(&[
                "request_id",
                "name",
                "path",
                "method",
                "url",
                "status",
                "reason",
                "elapsed_us",
                "outcome",
                "response_headers",
                "timing",
                "tests",
                "warnings",
                "script_logs",
                "sent",
                "error",
            ])
        );
        for key in ["status", "reason", "timing", "sent", "error"] {
            assert_eq!(value[key], Value::Null, "{key} must be null, not absent");
        }
        assert_eq!(value["request_id"], json!(ULID));
    }

    #[test]
    fn ac01_a_run_iteration_keys_and_error_diagnostic() {
        let iteration = sendrook_model::RunIteration {
            index: 0,
            data: [("user".to_string(), "ann".to_string())].into(),
            duration_us: 5,
            items: vec![RunItem {
                error: Some(Diagnostic::new("http.timeout", "timed out")),
                ..item()
            }],
        };
        let value = serde_json::to_value(&iteration).unwrap();
        assert_eq!(
            keys(&value),
            sorted(&["index", "data", "duration_us", "items"])
        );
        assert_eq!(value["data"], json!({"user": "ann"}));
        assert_eq!(
            value["items"][0]["error"],
            json!({"code": "http.timeout", "message": "timed out"})
        );
    }

    #[test]
    fn ac01_b_run_events_are_tagged_by_kind() {
        assert_eq!(
            serde_json::to_value(RunEvent::Started { total: 13 }).unwrap(),
            json!({"kind": "started", "total": 13})
        );
        let events = [
            (RunEvent::Started { total: 13 }, "started"),
            (
                RunEvent::RequestStarted {
                    iteration: 0,
                    index: 1,
                    request_id: id(),
                    name: "Get".into(),
                },
                "request_started",
            ),
            (
                RunEvent::RequestDone {
                    iteration: 0,
                    index: 1,
                    item: item(),
                },
                "request_done",
            ),
            (RunEvent::IterationDone { iteration: 0 }, "iteration_done"),
            (
                RunEvent::Finished {
                    totals: totals(),
                    cancelled: true,
                },
                "finished",
            ),
        ];
        for (event, kind) in events {
            let value = serde_json::to_value(&event).unwrap();
            assert_eq!(value["kind"], json!(kind), "{value}");
            let back: RunEvent = serde_json::from_value(value).unwrap();
            assert_eq!(back, event);
        }
        let started = serde_json::to_value(RunEvent::RequestStarted {
            iteration: 2,
            index: 3,
            request_id: id(),
            name: "Get".into(),
        })
        .unwrap();
        assert_eq!(
            started,
            json!({"kind": "request_started", "iteration": 2, "index": 3, "request_id": ULID, "name": "Get"})
        );
        let finished = serde_json::to_value(RunEvent::Finished {
            totals: totals(),
            cancelled: false,
        })
        .unwrap();
        assert_eq!(finished["cancelled"], json!(false));
        assert_eq!(finished["totals"]["tests_failed"], json!(1));
    }

    #[test]
    fn ac01_c_run_target_is_kind_tagged_and_reads_back() {
        let workspace = serde_json::to_value(RunTarget::Workspace).unwrap();
        assert_eq!(workspace, json!({"kind": "workspace"}));
        let item = serde_json::to_value(RunTarget::Item(id())).unwrap();
        assert_eq!(item, json!({"kind": "item", "id": ULID}));
        assert_eq!(
            serde_json::from_value::<RunTarget>(workspace).unwrap(),
            RunTarget::Workspace
        );
        assert_eq!(
            serde_json::from_value::<RunTarget>(item).unwrap(),
            RunTarget::Item(id())
        );
    }

    #[test]
    fn ac01_d_outcome_and_target_kind_are_snake_case_strings() {
        for (outcome, text) in [
            (RunOutcome::Passed, "passed"),
            (RunOutcome::Failed, "failed"),
            (RunOutcome::Error, "error"),
        ] {
            assert_eq!(serde_json::to_value(outcome).unwrap(), json!(text));
            assert_eq!(
                serde_json::from_value::<RunOutcome>(json!(text)).unwrap(),
                outcome
            );
        }
        for (kind, text) in [
            (RunTargetKind::Workspace, "workspace"),
            (RunTargetKind::Collection, "collection"),
            (RunTargetKind::Folder, "folder"),
            (RunTargetKind::Request, "request"),
        ] {
            assert_eq!(serde_json::to_value(kind).unwrap(), json!(text));
            assert_eq!(
                serde_json::from_value::<RunTargetKind>(json!(text)).unwrap(),
                kind
            );
        }
    }

    #[test]
    fn ac01_e_send_context_without_data_or_iteration_still_reads() {
        let old = r#"{"environment":"active","env_file_vars":{},"overrides":{"a":"1"},"prompt_answers":{},"strict":true}"#;
        let ctx: SendContext = serde_json::from_str(old).unwrap();
        assert!(ctx.data.is_empty());
        assert_eq!(ctx.iteration, None);
        assert!(ctx.strict);
        assert_eq!(ctx.overrides.get("a").map(String::as_str), Some("1"));
    }

    #[test]
    fn ac01_e_send_context_round_trips_data_and_iteration() {
        let ctx = SendContext {
            data: [("user".to_string(), "ann".to_string())].into(),
            iteration: Some(IterationInfo { index: 1, count: 3 }),
            ..SendContext::default()
        };
        let value = serde_json::to_value(&ctx).unwrap();
        assert_eq!(value["data"], json!({"user": "ann"}));
        assert_eq!(value["iteration"], json!({"index": 1, "count": 3}));
        assert_eq!(serde_json::from_value::<SendContext>(value).unwrap(), ctx);
        let plain = serde_json::to_value(SendContext::default()).unwrap();
        assert_eq!(plain["iteration"], Value::Null);
    }

    #[test]
    fn ac01_f_run_options_default_is_one_plain_pass() {
        let options = RunOptions::default();
        assert_eq!(options.iterations, None);
        assert_eq!(options.data, None);
        assert_eq!(options.delay_ms, 0);
        assert!(!options.stop_on_failure);
        assert!(options.folders.is_empty());
        assert_eq!(options.requests, None);
        assert_eq!(options.context, SendContext::default());
    }

    #[test]
    fn ac01_f_run_options_and_data_keys() {
        let options = RunOptions {
            iterations: Some(2),
            data: Some(RunData {
                name: "users.csv".into(),
                rows: vec![[("user".to_string(), "ann".to_string())].into()],
            }),
            requests: Some(vec![id()]),
            ..RunOptions::default()
        };
        let value = serde_json::to_value(&options).unwrap();
        assert_eq!(
            keys(&value),
            sorted(&[
                "context",
                "iterations",
                "data",
                "delay_ms",
                "stop_on_failure",
                "folders",
                "requests",
            ])
        );
        assert_eq!(
            value["data"],
            json!({"name": "users.csv", "rows": [{"user": "ann"}]})
        );
        assert_eq!(
            serde_json::from_value::<RunOptions>(value).unwrap(),
            options
        );
        let plain = serde_json::to_value(RunOptions::default()).unwrap();
        for key in ["iterations", "data", "requests"] {
            assert_eq!(plain[key], Value::Null, "{key} must be null, not absent");
        }
    }

    #[test]
    fn ac01_a_run_header_keys() {
        let header = sendrook_model::RunHeader {
            name: "Content-Type".into(),
            value: "text/plain".into(),
        };
        assert_eq!(
            serde_json::to_value(&header).unwrap(),
            json!({"name": "Content-Type", "value": "text/plain"})
        );
    }

    #[cfg(feature = "specta")]
    #[test]
    fn ac01_g_every_run_type_is_a_specta_type() {
        fn is_type<T: specta::Type>() {}
        is_type::<RunTarget>();
        is_type::<RunTargetKind>();
        is_type::<RunTargetInfo>();
        is_type::<RunOptions>();
        is_type::<RunData>();
        is_type::<RunReport>();
        is_type::<sendrook_model::RunIteration>();
        is_type::<RunItem>();
        is_type::<sendrook_model::RunHeader>();
        is_type::<RunOutcome>();
        is_type::<RunTotals>();
        is_type::<RunEvent>();
        is_type::<IterationInfo>();
        is_type::<SendContext>();
    }
}

// ---- runner window types shared by the app and the engine ----

mod runner {
    use sendrook_model::{
        EnvironmentSelection, ErrorInfo, Id, ReportKind, RunDataPreview, RunEvent, RunPlan,
        RunPlanItem, RunProgress, RunStartOptions,
    };
    use serde_json::json;
    use std::collections::BTreeMap;

    const ULID: &str = "01ARZ3NDEKTSV4RRFFQ69G5FAV";

    #[test]
    fn run_plan_and_data_preview_keys() {
        let plan = RunPlan {
            target_path: "users".into(),
            items: vec![RunPlanItem {
                id: ULID.parse::<Id>().unwrap(),
                name: "Get".into(),
                method: "GET".into(),
                path: "Users / Get".into(),
            }],
        };
        let v = serde_json::to_value(&plan).unwrap();
        assert_eq!(
            v,
            json!({"target_path": "users", "items": [
                {"id": ULID, "name": "Get", "method": "GET", "path": "Users / Get"}
            ]})
        );
        assert_eq!(serde_json::from_value::<RunPlan>(v).unwrap(), plan);
        let preview = RunDataPreview {
            name: "data.csv".into(),
            rows: 3,
        };
        assert_eq!(
            serde_json::to_value(&preview).unwrap(),
            json!({"name": "data.csv", "rows": 3})
        );
    }

    #[test]
    fn run_start_options_round_trip() {
        let options = RunStartOptions {
            environment: EnvironmentSelection::None,
            iterations: 2,
            delay_ms: 50,
            stop_on_failure: true,
            requests: vec![ULID.parse().unwrap()],
            data_path: Some("data.csv".into()),
            prompt_answers: BTreeMap::from([("token".to_string(), "t".to_string())]),
            remember: false,
        };
        let v = serde_json::to_value(&options).unwrap();
        for key in [
            "environment",
            "iterations",
            "delay_ms",
            "stop_on_failure",
            "requests",
            "data_path",
            "prompt_answers",
            "remember",
        ] {
            assert!(v.get(key).is_some(), "{key} missing: {v}");
        }
        assert_eq!(
            serde_json::from_value::<RunStartOptions>(v).unwrap(),
            options
        );
    }

    #[test]
    fn run_progress_is_externally_tagged_and_report_kind_snake_case() {
        let failed = RunProgress::Failed(ErrorInfo {
            code: "run.busy".into(),
            message: "busy".into(),
            detail: BTreeMap::new(),
        });
        let v = serde_json::to_value(&failed).unwrap();
        assert_eq!(v["Failed"]["code"], "run.busy", "{v}");
        assert_eq!(serde_json::from_value::<RunProgress>(v).unwrap(), failed);
        let event = RunProgress::Event(RunEvent::IterationDone { iteration: 0 });
        let v = serde_json::to_value(&event).unwrap();
        assert_eq!(v["Event"]["kind"], "iteration_done", "{v}");
        assert_eq!(serde_json::to_value(ReportKind::Junit).unwrap(), "junit");
        assert_eq!(serde_json::to_value(ReportKind::Json).unwrap(), "json");
    }

    #[cfg(feature = "specta")]
    #[test]
    fn every_runner_type_is_a_specta_type() {
        fn is_type<T: specta::Type>() {}
        is_type::<sendrook_model::Assertion>();
        is_type::<sendrook_model::AssertTarget>();
        is_type::<sendrook_model::AssertOp>();
        is_type::<RunPlan>();
        is_type::<RunPlanItem>();
        is_type::<RunDataPreview>();
        is_type::<RunStartOptions>();
        is_type::<RunProgress>();
        is_type::<ReportKind>();
    }
}
