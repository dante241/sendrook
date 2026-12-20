//! Alerts of a failing monitor: still sent while the run history is off (the monitor list
//! then has no last run), and their en wording (one failure and several, no environment,
//! a run whose only failures are tests).

use std::collections::BTreeMap;
use std::fs;
use std::sync::Arc;

use sendrook_app::AppState;
use sendrook_engine::i18n::Translator;
use sendrook_model::Id;
use serde_json::{Value, json};
use tauri::Manager;
use tauri::test::MockRuntime;

use super::fixture::Sink;
use super::fixture::*;
use crate::support::*;

/// `mon-api` open and trusted in an en app with a recording notifier, plus request
/// `Teapot` (`/status/200`, asserts status 201).
struct AlertFx {
    app: sendrook_app::ReleaseOnDrop<MockRuntime>,
    main: Window,
    lt: Window,
    me: Id,
    teapot: Id,
    notes: Arc<Recorded>,
    _srv: Server,
    _dirs: [tempfile::TempDir; 2],
}

/// With `history_off`, a folder sits where the history database goes, so history is off.
fn alert_fx(history_off: bool) -> AlertFx {
    let data = tempfile::tempdir().unwrap();
    let settings = json!({ "language": "en" }).to_string();
    fs::write(data.path().join("settings.json"), settings).unwrap();
    if history_off {
        fs::create_dir(data.path().join("history.sqlite")).unwrap();
    }
    let (app, main) = build_mock_app(data.path());
    let srv = server();
    let dir = tempfile::tempdir().unwrap();
    let api = mon_api(dir.path(), &srv.base);
    let teapot = Id::new();
    let assert_201 = "assertions:\n- target:\n    kind: status\n  op: eq\n  expected: '201'\n";
    let url = "{{baseUrl}}/status/200";
    let text = format!("id: {teapot}\nname: Teapot\nmethod: GET\nurl: '{url}'\n{assert_201}");
    fs::write(api.root.join("collections/auth/teapot.req.yaml"), text).unwrap();
    let lt = open_trusted(&main, &api.root);
    let notes = record_notes(&app);
    AlertFx {
        app,
        main,
        lt,
        me: api.me,
        teapot,
        notes,
        _srv: srv,
        _dirs: [data, dir],
    }
}

impl AlertFx {
    /// Saves `Health check` of `target` on `environment`, every 15 min.
    fn save(&self, target: Id, environment: Option<&str>) -> Value {
        let m = json!({
            "id": Id::new(), "workspace_id": Id::new(), "root": "",
            "name": "Health check", "target": { "kind": "item", "id": target },
            "target_path": "auth/x.req.yaml", "environment": environment,
            "schedule": { "kind": "interval", "minutes": 15 },
            "notify": true, "enabled": true, "mute_until_ms": null,
        });
        ok(&self.lt, "monitor_save", json!({ "monitor": m }))
    }

    /// Runs `m` at its next time.
    fn fire_next(&self, m: &Value) {
        let next = next_on(&self.app, m).expect("scheduled");
        assert_eq!(fire_on(&self.app, next), [id(m)]);
    }

    fn bodies(&self) -> Vec<String> {
        self.notes.all().into_iter().map(|(_, body)| body).collect()
    }

    fn cards(&self) -> [Sink; 2] {
        [
            record(&self.main, "monitor://failed"),
            record(&self.lt, "monitor://failed"),
        ]
    }
}

/// The en sentences of the failure cards in `sinks`, sorted.
fn card_texts(sinks: &[Sink]) -> Vec<String> {
    let en = Translator::new("en");
    let mut texts: Vec<String> = (sinks.iter().flat_map(settled))
        .map(|card| {
            let detail: BTreeMap<String, String> =
                serde_json::from_value(card["error"]["detail"].clone()).unwrap();
            en.error(card["error"]["code"].as_str().unwrap(), &detail)
        })
        .collect();
    texts.sort();
    texts
}

#[test]
fn history_off_a_failing_monitor_still_announces_and_alerts() {
    let fx = alert_fx(true);
    let off = fx.app.state::<AppState>().idle.shared().history_error();
    assert_eq!(off.map(|e| e.code()), Some("history.unavailable"));
    let m = fx.save(fx.me, Some("Production"));
    let ran = record(&fx.lt, "monitor://ran");
    let cards = fx.cards();
    fx.fire_next(&m);
    let ran = settled(&ran);
    assert_eq!(ran.len(), 1, "{ran:?}");
    assert_eq!(ran[0]["run"]["outcome"], "failed");
    assert_eq!(
        card_texts(&cards),
        ["Auth › Me (Production) failed 1 time: 500"]
    );
    assert_eq!(fx.bodies(), ["Auth › Me (Production): 500, failed 1 time"]);
}

#[test]
fn history_off_the_monitor_list_still_lists_the_monitor_with_no_last_run() {
    let fx = alert_fx(true);
    let m = fx.save(fx.me, Some("Production"));
    fx.fire_next(&m);
    let list = ok(&fx.lt, "monitor_list", json!({}));
    assert_eq!(list.as_array().unwrap().len(), 1, "{list}");
    assert_eq!(list[0]["monitor"]["id"], m["id"]);
    assert!(list[0]["last"].is_null(), "{list}");
}

#[test]
fn the_streak_reads_one_time_or_n_times_and_no_environment_drops_the_parentheses() {
    let fx = alert_fx(false);
    // Without an environment `{{baseUrl}}` is unset, so the cause is the URL error.
    let m = fx.save(fx.me, None);
    let cards = fx.cards();
    for _ in 0..3 {
        fx.fire_next(&m);
    }
    assert_eq!(
        fx.bodies(),
        [
            "Auth › Me: http.invalid_url, failed 1 time",
            "Auth › Me: http.invalid_url, failed 2 times in a row",
            "Auth › Me: http.invalid_url, failed 3 times in a row",
        ]
    );
    assert_eq!(
        card_texts(&cards),
        [
            "Auth › Me failed 1 time: http.invalid_url",
            "Auth › Me failed 2 times in a row: http.invalid_url",
            "Auth › Me failed 3 times in a row: http.invalid_url",
        ]
    );
}

#[test]
fn a_2xx_run_failing_only_its_tests_names_the_failed_tests() {
    let fx = alert_fx(false);
    let m = fx.save(fx.teapot, Some("Production"));
    let cards = fx.cards();
    fx.fire_next(&m);
    assert_eq!(
        fx.bodies(),
        ["Auth › Teapot (Production): 1 test failed, failed 1 time"]
    );
    assert_eq!(
        card_texts(&cards),
        ["Auth › Teapot (Production) failed 1 time: 1 test failed"]
    );
}
