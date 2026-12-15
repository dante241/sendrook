//! Mock server DTOs: JSON shape, round-trip, constants and the saved mocks of
//! `UserSettings`, one test per clause (AC-01.a–e).

use sendrook_model::*;
use serde::{Serialize, de::DeserializeOwned};
use serde_json::{Value, json};

/// JSON of `v`, after checking it reads back equal.
fn rt<T: Serialize + DeserializeOwned + PartialEq + std::fmt::Debug>(v: &T) -> Value {
    let j = serde_json::to_value(v).unwrap();
    assert_eq!(&serde_json::from_value::<T>(j.clone()).unwrap(), v, "{j}");
    j
}

fn spec_source() -> MockSource {
    MockSource::Spec {
        path: "specs/users.yaml".into(),
    }
}

fn knobs() -> MockKnobs {
    MockKnobs {
        latency_ms: 250,
        error_rate: 12.5,
    }
}

fn saved(id: Id, workspace_id: Id) -> SavedMock {
    SavedMock {
        id,
        workspace_id,
        root: "/tmp/ws".into(),
        name: "Users API mock".into(),
        source: spec_source(),
        port: 4010,
        knobs: knobs(),
        seed: Some(42),
    }
}

fn info(id: Id) -> MockInfo {
    MockInfo {
        id,
        name: "Users API mock".into(),
        source: spec_source(),
        port: 4010,
        url: "http://127.0.0.1:4010".into(),
        running: true,
        knobs: MockKnobs::default(),
        operations: 5,
        examples: 0,
        error: None,
        warnings: vec![],
    }
}

fn hit(mock: Id, operation: Option<&str>) -> MockHit {
    MockHit {
        mock,
        seq: 3,
        at_ms: 1_700_000_000_000,
        method: "GET".into(),
        path: "/v1/users?page=1".into(),
        status: 200,
        ms: 4,
        source: MockHitSource::Example {
            name: "page 1".into(),
        },
        operation: operation.map(Into::into),
    }
}

// ---- AC-01.a: `MockSource` tag `type` ----

#[test]
fn ac01_a_mock_source_spec_and_collection_json() {
    // `MockSource::Spec {path: "specs/users.yaml"}` ↔ `{"type":"spec","path":"specs/users.yaml"}`
    assert_eq!(
        rt(&spec_source()),
        json!({"type": "spec", "path": "specs/users.yaml"})
    );
    // `MockSource::Collection {id}` ↔ `{"type":"collection","id":"<id>"}`
    let id = Id::new();
    assert_eq!(
        rt(&MockSource::Collection { id }),
        json!({"type": "collection", "id": id.to_string()})
    );
}

// ---- AC-01.b: `MockHitSource` tag `kind`, 8 variants ----

#[test]
fn ac01_b_mock_hit_source_eight_variants_json() {
    // `MockHitSource` 8 biến thể ↔ đúng 8 JSON ở AC-01 (`kind` snake_case, `example` mang `name`)
    let cases = [
        (
            MockHitSource::Example {
                name: "page 1".into(),
            },
            json!({"kind": "example", "name": "page 1"}),
        ),
        (MockHitSource::SpecExample, json!({"kind": "spec_example"})),
        (MockHitSource::Generated, json!({"kind": "generated"})),
        (MockHitSource::Injected, json!({"kind": "injected"})),
        (MockHitSource::NoRoute, json!({"kind": "no_route"})),
        (
            MockHitSource::MethodNotAllowed,
            json!({"kind": "method_not_allowed"}),
        ),
        (MockHitSource::NoResponse, json!({"kind": "no_response"})),
        (MockHitSource::Preflight, json!({"kind": "preflight"})),
    ];
    for (source, j) in cases {
        assert_eq!(rt(&source), j);
        assert_eq!(serde_json::from_value::<MockHitSource>(j).unwrap(), source);
    }
}

// ---- AC-01.c: DTO round-trip, `None` written as `null` ----

#[test]
fn ac01_c_mock_knobs_and_def_round_trip() {
    // `pub struct MockKnobs { pub latency_ms: u32, pub error_rate: f64 }`
    assert_eq!(rt(&knobs()), json!({"latency_ms": 250, "error_rate": 12.5}));
    // `pub struct MockDef { id, name, source, port, knobs, seed: Option<u64>, collection: Option<Id> }`
    let (id, collection) = (Id::new(), Id::new());
    let def = MockDef {
        id,
        name: "Users API mock".into(),
        source: spec_source(),
        port: 0,
        knobs: knobs(),
        seed: Some(7),
        collection: Some(collection),
    };
    assert_eq!(
        rt(&def),
        json!({
            "id": id.to_string(),
            "name": "Users API mock",
            "source": {"type": "spec", "path": "specs/users.yaml"},
            "port": 0,
            "knobs": {"latency_ms": 250, "error_rate": 12.5},
            "seed": 7,
            "collection": collection.to_string(),
        })
    );
    // `Vec`/`Option` luôn ghi khoá — DTO IPC
    let bare = MockDef {
        seed: None,
        collection: None,
        ..def
    };
    let j = rt(&bare);
    assert_eq!(j["seed"], Value::Null);
    assert_eq!(j["collection"], Value::Null);
    assert!(j.as_object().unwrap().contains_key("seed"));
    assert!(j.as_object().unwrap().contains_key("collection"));
}

#[test]
fn ac01_c_saved_mock_round_trip_seed_none_is_null() {
    // `pub struct SavedMock { id, workspace_id, root, name, source, port, knobs, seed }` — không host
    let (id, ws) = (Id::new(), Id::new());
    assert_eq!(
        rt(&saved(id, ws)),
        json!({
            "id": id.to_string(),
            "workspace_id": ws.to_string(),
            "root": "/tmp/ws",
            "name": "Users API mock",
            "source": {"type": "spec", "path": "specs/users.yaml"},
            "port": 4010,
            "knobs": {"latency_ms": 250, "error_rate": 12.5},
            "seed": 42,
        })
    );
    // `seed: None` → `"seed":null`
    let j = rt(&SavedMock {
        seed: None,
        ..saved(id, ws)
    });
    assert!(j.as_object().unwrap().contains_key("seed"), "{j}");
    assert_eq!(j["seed"], Value::Null);
}

#[test]
fn ac01_c_mock_info_round_trip_error_none_is_null() {
    // `MockInfo` (`error: None` → `"error":null`)
    let id = Id::new();
    assert_eq!(
        rt(&info(id)),
        json!({
            "id": id.to_string(),
            "name": "Users API mock",
            "source": {"type": "spec", "path": "specs/users.yaml"},
            "port": 4010,
            "url": "http://127.0.0.1:4010",
            "running": true,
            "knobs": {"latency_ms": 0, "error_rate": 0.0},
            "operations": 5,
            "examples": 0,
            "error": null,
            "warnings": [],
        })
    );
    let failing = MockInfo {
        error: Some(Diagnostic::new("spec.syntax", "Syntax error").arg("line", "3")),
        warnings: vec![
            Diagnostic::new("mock.example_skipped", "Example x was skipped")
                .arg("name", "x")
                .arg("reason", "too_large"),
        ],
        ..info(id)
    };
    let j = rt(&failing);
    assert_eq!(j["error"]["code"], json!("spec.syntax"));
    assert_eq!(j["warnings"][0]["code"], json!("mock.example_skipped"));
}

#[test]
fn ac01_c_mock_hit_round_trip_operation_none_is_null() {
    // `pub struct MockHit { mock, seq, at_ms, method, path, status, ms, source, operation }`
    let mock = Id::new();
    assert_eq!(
        rt(&hit(mock, Some("GET /users"))),
        json!({
            "mock": mock.to_string(),
            "seq": 3,
            "at_ms": 1_700_000_000_000u64,
            "method": "GET",
            "path": "/v1/users?page=1",
            "status": 200,
            "ms": 4,
            "source": {"kind": "example", "name": "page 1"},
            "operation": "GET /users",
        })
    );
    // `MockHit` (`operation: None` → `"operation":null`)
    let j = rt(&hit(mock, None));
    assert!(j.as_object().unwrap().contains_key("operation"), "{j}");
    assert_eq!(j["operation"], Value::Null);
}

#[test]
fn ac01_c_mock_event_tag_event() {
    // `MockEvent` (`{"event":"traffic","hit":…}`, `{"event":"changed","info":…}`)
    let id = Id::new();
    let h = hit(id, Some("GET /users"));
    let traffic = MockEvent::Traffic { hit: h.clone() };
    assert_eq!(
        rt(&traffic),
        json!({"event": "traffic", "hit": serde_json::to_value(&h).unwrap()})
    );
    let i = info(id);
    let changed = MockEvent::Changed { info: i.clone() };
    assert_eq!(
        rt(&changed),
        json!({"event": "changed", "info": serde_json::to_value(&i).unwrap()})
    );
}

// ---- AC-01.d: constants and default knobs ----

#[test]
fn ac01_d_constants_and_default_knobs() {
    // `MOCK_DEFAULT_PORT == 4010`, `MOCK_TRAFFIC_LIMIT == 200`, `MOCK_LATENCY_MAX_MS == 60000`,
    // `MOCK_EXAMPLE_LIMIT == 16 * 1024 * 1024`
    assert_eq!(MOCK_DEFAULT_PORT, 4010u16);
    assert_eq!(MOCK_TRAFFIC_LIMIT, 200usize);
    assert_eq!(MOCK_LATENCY_MAX_MS, 60_000u32);
    assert_eq!(MOCK_EXAMPLE_LIMIT, 16u64 * 1024 * 1024);
    // `MockKnobs::default()` = `{latency_ms: 0, error_rate: 0.0}`
    let d = MockKnobs::default();
    assert_eq!(d.latency_ms, 0);
    assert_eq!(d.error_rate, 0.0);
}

// ---- AC-01.e: `UserSettings.mock_servers` ----

#[test]
fn ac01_e_user_settings_without_mock_servers_reads_empty() {
    // `UserSettings` JSON thiếu `mock_servers` → `[]`
    let s: UserSettings = serde_json::from_value(json!({"language": "vi"})).unwrap();
    assert_eq!(s.mock_servers, Vec::<SavedMock>::new());
}

#[test]
fn ac01_e_empty_mock_servers_is_not_written() {
    // `mock_servers` rỗng → khoá không được ghi
    let j = serde_json::to_value(UserSettings::default()).unwrap();
    assert!(!j.as_object().unwrap().contains_key("mock_servers"), "{j}");
}

#[test]
fn ac01_e_one_saved_mock_round_trips_and_unknown_keys_kept() {
    // có một `SavedMock` → round-trip; khoá lạ khác vẫn giữ
    let (id, ws) = (Id::new(), Id::new());
    let mut j = serde_json::to_value(UserSettings {
        mock_servers: vec![saved(id, ws)],
        ..UserSettings::default()
    })
    .unwrap();
    assert_eq!(
        j["mock_servers"],
        json!([serde_json::to_value(saved(id, ws)).unwrap()])
    );
    j.as_object_mut()
        .unwrap()
        .insert("x-future".into(), json!({"keep": true}));
    let back: UserSettings = serde_json::from_value(j.clone()).unwrap();
    assert_eq!(back.mock_servers, vec![saved(id, ws)]);
    assert_eq!(back.extra.get("x-future"), Some(&json!({"keep": true})));
    assert_eq!(serde_json::to_value(&back).unwrap(), j);
}
