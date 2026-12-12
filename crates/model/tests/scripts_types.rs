//! Model contract for request/folder/collection scripts, test results and workspace trust:
//! the typed `Scripts` block, its Postman event conversion both ways, the lenient reader that
//! also accepts the older event-array form, and the serde shape of the new trust types.
//!
//! Clauses: AC-01.b (empty `Scripts` not written), AC-02.a–d (`from_postman_events`),
//! AC-03.e (`to_postman_events`), AC-02.g (lenient `Deserialize`); plus the model contract
//! (format version 5, `TestResult`/trust enums, `UntrustedScripts` default, optional
//! `tests`/`script_logs` on `ResponseView`/`HistoryEntry`).
//! Script crate stub (run, Pool, Limits::default): checked in crates/script/tests/scripts_types.rs,
//! crate absent at red.

mod scripts_types_support;

use scripts_types_support::{ID, history_entry, response_view};
use sendrook_model::{
    CURRENT_FORMAT_VERSION, Collection, ConsoleLevel, ConsoleScriptLog, Folder, HistoryEntry,
    Request, ResponseView, Scripts, SendContext, TestResult, TestSource, TrustDecision,
    TrustOrigin, TrustState, UntrustedScripts, from_yaml, to_yaml,
};
use serde_json::{Value, json};

fn scripts(pre: &str, post: &str) -> Scripts {
    Scripts {
        pre_request: pre.into(),
        post_response: post.into(),
        ..Scripts::default()
    }
}

#[test]
fn format_version_is_five() {
    assert_eq!(CURRENT_FORMAT_VERSION, 5);
}

// ---- AC-01.b: empty blocks are not written ----

#[test]
fn ac01_b_empty_scripts_serialize_to_nothing() {
    assert!(Scripts::default().is_empty());
    assert_eq!(serde_json::to_value(Scripts::default()).unwrap(), json!({}));
    assert_eq!(
        serde_json::to_value(scripts("a", "")).unwrap(),
        json!({"pre_request": "a"})
    );
    assert!(!scripts("", "b").is_empty());
    let kept = Scripts {
        postman_events: vec![json!({"listen": "beforeQuery"})],
        ..Scripts::default()
    };
    assert!(!kept.is_empty());

    let req: Request =
        serde_json::from_value(json!({"id": ID, "name": "R", "method": "GET", "url": "/"}))
            .unwrap();
    assert_eq!(req.scripts, Scripts::default());
    assert!(serde_json::to_value(&req).unwrap().get("scripts").is_none());
    let yaml = format!("id: {ID}\nname: C\n");
    let c: Collection = from_yaml(&yaml).unwrap();
    let f: Folder = from_yaml(&yaml).unwrap();
    assert!(c.scripts.is_empty() && f.scripts.is_empty());
    assert!(!to_yaml(&c).unwrap().contains("scripts"));
    assert!(!to_yaml(&f).unwrap().contains("scripts"));
}

// ---- AC-02.a–d: Postman events → typed blocks ----

#[test]
fn ac02_a_to_d_from_postman_events_splits_known_and_unknown_events() {
    let other = json!({"listen": "beforeQuery", "script": {"exec": ["d"]}});
    let events = json!([
        {"listen": "prerequest", "script": {"exec": ["a", "b"]}},
        {"listen": "test", "script": {"exec": "c"}},
        other.clone(),
    ]);
    let (typed, kept) = Scripts::from_postman_events(&events).unwrap();
    assert_eq!(typed.pre_request, "a\nb");
    assert_eq!(typed.post_response, "c");
    assert_eq!(kept, vec![other]);
}

#[test]
fn ac02_c_events_of_one_kind_join_in_order() {
    let events = json!([
        {"listen": "test", "script": {"exec": ["one", "two"]}},
        {"listen": "test", "script": {"exec": "three"}},
    ]);
    let (typed, kept) = Scripts::from_postman_events(&events).unwrap();
    assert_eq!(typed.post_response, "one\ntwo\nthree");
    assert_eq!(typed.pre_request, "");
    assert!(kept.is_empty());
}

#[test]
fn ac02_a_a_value_that_is_not_an_event_array_is_none() {
    for v in [json!("x"), json!({"listen": "test"}), json!(3), Value::Null] {
        assert!(Scripts::from_postman_events(&v).is_none(), "{v}");
    }
}

// ---- AC-03.e: typed blocks → Postman events ----

#[test]
fn ac03_e_to_postman_events_writes_only_non_empty_blocks() {
    assert_eq!(
        scripts("a\nb", "c").to_postman_events(),
        vec![
            json!({"listen": "prerequest", "script": {"type": "text/javascript", "exec": ["a", "b"]}}),
            json!({"listen": "test", "script": {"type": "text/javascript", "exec": ["c"]}}),
        ]
    );
    assert_eq!(
        scripts("", "x\ny\nz").to_postman_events(),
        vec![
            json!({"listen": "test", "script": {"type": "text/javascript", "exec": ["x", "y", "z"]}})
        ]
    );
    assert!(Scripts::default().to_postman_events().is_empty());
}

// ---- AC-02.g: lenient `Deserialize` ----

#[test]
fn ac02_g_scripts_read_a_typed_map_or_an_event_array_in_json_and_yaml() {
    let typed: Scripts = serde_json::from_value(json!({"pre_request": "a"})).unwrap();
    assert_eq!(typed, scripts("a", ""));
    let typed: Scripts = from_yaml("pre_request: |\n  a\n  b\npost_response: c\n").unwrap();
    assert_eq!(typed, scripts("a\nb\n", "c"));

    let other = json!({"listen": "beforeQuery"});
    let legacy: Scripts = serde_json::from_value(
        json!([{"listen": "test", "script": {"exec": ["c"]}}, other.clone()]),
    )
    .unwrap();
    assert_eq!(legacy.post_response, "c");
    assert_eq!(legacy.postman_events, vec![other.clone()]);
    let legacy: Scripts =
        from_yaml("- listen: prerequest\n  script:\n    exec:\n    - a\n    - b\n").unwrap();
    assert_eq!(legacy, scripts("a\nb", ""));

    assert!(serde_json::from_value::<Scripts>(json!("x")).is_err());
    assert!(from_yaml::<Scripts>("x\n").is_err());
}

#[test]
fn ac02_g_an_m4_request_with_an_event_array_reads_into_typed_scripts() {
    let req: Request = serde_json::from_value(json!({
        "id": ID, "name": "Get", "method": "GET", "url": "/",
        "scripts": [{"listen": "test", "script": {"exec": ["pm.test('ok', () => {});"]}}],
    }))
    .unwrap();
    assert_eq!(req.scripts.post_response, "pm.test('ok', () => {});");
    assert!(!req.extra.contains_key("scripts"), "extra: {:?}", req.extra);
    let back = serde_json::to_value(&req).unwrap();
    assert_eq!(
        back["scripts"],
        json!({"post_response": "pm.test('ok', () => {});"})
    );
}

// ---- test results, trust and send-time policy ----

#[test]
fn test_results_and_trust_types_use_snake_case() {
    let result = TestResult {
        name: "ok".into(),
        passed: false,
        error: Some("boom".into()),
        source: TestSource::Assertion,
        owner: "C / R".into(),
        elapsed_us: 7,
    };
    let v = serde_json::to_value(&result).unwrap();
    assert_eq!(v["source"], "assertion");
    assert_eq!(serde_json::from_value::<TestResult>(v).unwrap(), result);
    assert_eq!(serde_json::to_value(TestSource::Script).unwrap(), "script");

    assert_eq!(
        serde_json::to_value(TrustState::Unknown).unwrap(),
        "unknown"
    );
    assert_eq!(
        serde_json::to_value(TrustDecision::Revoke).unwrap(),
        "revoke"
    );
    assert_eq!(serde_json::to_value(TrustOrigin::Git).unwrap(), "git");
    assert_eq!(serde_json::to_value(UntrustedScripts::Ask).unwrap(), "ask");
}

#[test]
fn untrusted_scripts_default_to_skip() {
    assert_eq!(UntrustedScripts::default(), UntrustedScripts::Skip);
    assert_eq!(
        SendContext::default().untrusted_scripts,
        UntrustedScripts::Skip
    );
}

fn result() -> TestResult {
    TestResult {
        name: "status is 200".into(),
        passed: true,
        error: None,
        source: TestSource::Script,
        owner: "Team API / Get".into(),
        elapsed_us: 12,
    }
}

fn log() -> ConsoleScriptLog {
    ConsoleScriptLog {
        level: ConsoleLevel::Info,
        text: "hello".into(),
        elapsed_us: 3,
    }
}

#[test]
fn response_view_tests_and_script_logs_are_optional_and_round_trip() {
    let mut view: ResponseView = serde_json::from_value(response_view()).unwrap();
    assert!(view.tests.is_empty() && view.script_logs.is_empty());
    let written = serde_json::to_value(&view).unwrap();
    assert!(written.get("tests").is_none() && written.get("script_logs").is_none());

    view.tests = vec![result()];
    view.script_logs = vec![log()];
    let written = serde_json::to_value(&view).unwrap();
    assert_eq!(written["tests"][0]["name"], "status is 200");
    assert_eq!(written["script_logs"][0]["text"], "hello");
    assert_eq!(
        serde_json::from_value::<ResponseView>(written).unwrap(),
        view
    );
}

#[test]
fn history_entry_tests_and_script_logs_are_optional_and_round_trip() {
    let mut entry: HistoryEntry = serde_json::from_value(history_entry()).unwrap();
    assert!(entry.tests.is_empty() && entry.script_logs.is_empty());
    let written = serde_json::to_value(&entry).unwrap();
    assert!(written.get("tests").is_none() && written.get("script_logs").is_none());

    entry.tests = vec![result()];
    entry.script_logs = vec![log()];
    let written = serde_json::to_value(&entry).unwrap();
    assert_eq!(written["tests"][0]["source"], "script");
    assert_eq!(
        serde_json::from_value::<HistoryEntry>(written).unwrap(),
        entry
    );
}
