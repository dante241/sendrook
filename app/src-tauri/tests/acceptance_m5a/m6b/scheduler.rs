//! The monitor scheduler of the app (`AppState.monitors`), driven by `fire_due(app, now)`
//! with synthetic times and a recording `Notifier` (AC-14.a–e, AC-15.a–e) and the last run
//! in `monitor_list` (AC-16.a). AC-14.f and AC-15.f are checked by hand.

use std::fs;
use std::sync::{Arc, Mutex};

use sendrook_app::AppState;
use sendrook_app::monitors::Notifier;
use sendrook_engine::i18n::Translator;
use sendrook_model::Id;
use serde_json::{Value, json};
use tauri::Manager;

use super::support::*;
use crate::support::wait_for;

const MIN: u64 = 60_000;

#[derive(Default)]
struct Recorded(Mutex<Vec<(String, String)>>);

impl Notifier for Recorded {
    fn notify(&self, title: &str, body: &str) {
        self.0
            .lock()
            .unwrap()
            .push((title.to_owned(), body.to_owned()));
    }
}

impl Recorded {
    fn all(&self) -> Vec<(String, String)> {
        self.0.lock().unwrap().clone()
    }
}

/// The fixture with a recording notifier and `health` saved; `now0` = when it was saved.
struct Sched {
    fx: OpsFx,
    notes: Arc<Recorded>,
    health: Value,
    now0: u64,
}

fn sched_lang(lang: Option<&str>, edit: impl FnOnce(&OpsFx, &mut Value)) -> Sched {
    let fx = ops_fx_lang(lang);
    let notes = Arc::new(Recorded::default());
    state(&fx).monitors.set_notifier(notes.clone());
    let mut health = fx.health();
    edit(&fx, &mut health);
    let health = fx.save_monitor(&health);
    let next = state(&fx).monitors.next_of(id(&health));
    let now0 = next.map(|n| n - 15 * MIN).unwrap_or(0);
    Sched {
        fx,
        notes,
        health,
        now0,
    }
}

fn sched() -> Sched {
    sched_lang(None, |_, _| {})
}

fn state(fx: &OpsFx) -> tauri::State<'_, AppState> {
    fx.app.state::<AppState>()
}

fn id(v: &Value) -> Id {
    serde_json::from_value(v["id"].clone()).unwrap()
}

fn fire(fx: &OpsFx, now: u64) -> Vec<Id> {
    let handle = fx.app.handle().clone();
    tauri::async_runtime::block_on(async move {
        let state = handle.state::<AppState>();
        state.monitors.fire_due(&handle, now).await
    })
}

fn runs(w: &Window, monitor: &Value) -> Vec<Value> {
    let q = json!({ "query": { "monitor_id": monitor["id"], "kind": null, "limit": 0 } });
    ok(w, "run_history_list", q).as_array().unwrap().clone()
}

#[test]
fn ac14_a_due_monitor_runs_once_per_time() {
    let s = sched();
    let health = id(&s.health);
    assert_eq!(fire(&s.fx, s.now0 + 16 * MIN), [health]);
    let got = runs(&s.fx.lt(), &s.health);
    assert_eq!(got.len(), 1, "{got:?}");
    assert_eq!(got[0]["source"], "monitor");
    assert!(fire(&s.fx, s.now0 + 16 * MIN).is_empty());
}

#[test]
fn ac14_b_missed_interval_fires_once() {
    let s = sched();
    let health = id(&s.health);
    fire(&s.fx, s.now0 + 16 * MIN);
    assert_eq!(fire(&s.fx, s.now0 + 61 * MIN), [health]);
    assert_eq!(runs(&s.fx.lt(), &s.health).len(), 2);
    let list = ok(&s.fx.lt(), "monitor_list", json!({}));
    assert_eq!(list[0]["next_unix_ms"], s.now0 + 76 * MIN, "{list}");
    assert!(fire(&s.fx, s.now0 + 62 * MIN).is_empty());
}

#[test]
fn ac14_c_running_monitor_is_skipped() {
    let s = sched_lang(None, |fx, m| m["target"] = item(fx.ws.slow));
    let handle = s.fx.app.handle().clone();
    let at = s.now0 + 16 * MIN;
    let (a, b) = tauri::async_runtime::block_on(async move {
        let state = handle.state::<AppState>();
        let first = state.monitors.fire_due(&handle, at);
        let second = async {
            tokio::time::sleep(std::time::Duration::from_millis(200)).await;
            state.monitors.fire_due(&handle, at).await
        };
        tokio::join!(first, second)
    });
    assert_eq!(a, [id(&s.health)]);
    assert!(b.is_empty(), "{b:?}");
}

#[test]
fn ac14_d_disabled_or_deleted_never_runs_new_one_scheduled_from_save() {
    let s = sched_lang(None, |_, m| m["enabled"] = json!(false));
    assert!(fire(&s.fx, s.now0 + 16 * MIN + 365 * 24 * 60 * MIN).is_empty());
    assert_eq!(state(&s.fx).monitors.next_of(id(&s.health)), None);

    let s = sched();
    ok(
        &s.fx.lt(),
        "monitor_delete",
        json!({ "id": s.health["id"] }),
    );
    assert!(fire(&s.fx, s.now0 + 16 * MIN).is_empty());

    let before = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64;
    let fresh = s.fx.save_monitor(&s.fx.health());
    let next = state(&s.fx)
        .monitors
        .next_of(id(&fresh))
        .expect("scheduled");
    assert!(
        next >= before + 15 * MIN && next <= before + 15 * MIN + 60_000,
        "{next}"
    );
}

#[test]
fn ac14_e_missing_root_is_a_recorded_error() {
    let s = sched();
    let ran = on_window(&s.fx.main, "monitor://ran");
    fs::remove_dir_all(s.fx.ws.root()).unwrap();
    assert_eq!(fire(&s.fx, s.now0 + 16 * MIN), [id(&s.health)]);
    let got = wait_for(&ran, |e| !e.is_empty());
    assert_eq!(got[0]["run"]["outcome"], "error", "{got:?}");
    let list = runs(&s.fx.lt(), &s.health);
    assert_eq!(list.len(), 1, "{list:?}");
    let record = ok(
        &s.fx.lt(),
        "run_history_get",
        json!({ "id": list[0]["id"] }),
    );
    assert!(record["error"]["code"].is_string(), "{record}");
}

#[test]
fn ac15_a_failure_notifies_the_os_once() {
    let s = sched();
    fire(&s.fx, s.now0 + 16 * MIN);
    let notes = s.notes.all();
    assert_eq!(notes.len(), 1, "{notes:?}");
    let (title, body) = &notes[0];
    assert_eq!(title, "Monitor failed: Health check");
    for part in ["Auth › Me", "Production", "500", "1"] {
        assert!(body.contains(part), "{body} lacks {part}");
    }
}

#[test]
fn ac15_b_one_window_gets_the_failure_card() {
    let s = sched();
    let lt = s.fx.loadtest(Some(s.fx.ws.me));
    let (on_main, on_lt) = (
        on_window(&s.fx.main, "monitor://failed"),
        on_window(&lt, "monitor://failed"),
    );
    fire(&s.fx, s.now0 + 16 * MIN);
    let (m, l) = (settled(&on_main), settled(&on_lt));
    assert_eq!(m.len() + l.len(), 1, "main {m:?} loadtest {l:?}");
    let card = m.first().or(l.first()).unwrap();
    assert_eq!(card["monitor_id"], s.health["id"]);
    assert_eq!(card["name"], "Health check");
    assert_eq!(card["error"]["code"], "monitor.failed");
    let detail = &card["error"]["detail"];
    assert_eq!(detail["target"], "Auth › Me");
    assert_eq!(detail["environment"], "Production");
    assert_eq!(detail["cause"], "500");
    assert_eq!(detail["streak"], "1");
    let run = runs(&s.fx.lt(), &s.health);
    assert_eq!(card["run_id"], run[0]["id"]);
}

#[test]
fn ac15_c_passing_run_is_announced_not_alerted() {
    let s = sched();
    let mut health = s.health.clone();
    health["target"] = item(s.fx.ws.health);
    s.fx.save_monitor(&health);
    let lt = s.fx.loadtest(Some(s.fx.ws.health));
    let failed = on_window(&s.fx.main, "monitor://failed");
    let (ran_main, ran_lt) = (
        on_window(&s.fx.main, "monitor://ran"),
        on_window(&lt, "monitor://ran"),
    );
    let next = state(&s.fx).monitors.next_of(id(&s.health)).unwrap();
    assert_eq!(fire(&s.fx, next + MIN), [id(&s.health)]);
    for sink in [&ran_main, &ran_lt] {
        let got = settled(sink);
        assert_eq!(got.len(), 1, "{got:?}");
        assert_eq!(got[0]["monitor_id"], s.health["id"]);
        assert_eq!(got[0]["run"]["outcome"], "passed");
    }
    assert!(settled(&failed).is_empty());
    assert!(s.notes.all().is_empty());
}

#[test]
fn ac15_d_muted_or_silent_monitor_records_without_alerts() {
    let far = u64::MAX / 2;
    for edit in [
        Box::new(move |_: &OpsFx, m: &mut Value| m["mute_until_ms"] = json!(far))
            as Box<dyn FnOnce(&OpsFx, &mut Value)>,
        Box::new(|_: &OpsFx, m: &mut Value| m["notify"] = json!(false)),
    ] {
        let s = sched_lang(None, edit);
        let failed = on_window(&s.fx.main, "monitor://failed");
        fire(&s.fx, s.now0 + 16 * MIN);
        assert!(settled(&failed).is_empty());
        assert!(s.notes.all().is_empty());
        assert_eq!(runs(&s.fx.lt(), &s.health).len(), 1);
    }
    let s = sched_lang(None, |_, m| m["mute_until_ms"] = json!(1_000));
    fire(&s.fx, s.now0 + 16 * MIN);
    assert_eq!(s.notes.all().len(), 1);
}

#[test]
fn ac15_e_notification_follows_the_user_language() {
    let s = sched_lang(Some("vi"), |_, _| {});
    fire(&s.fx, s.now0 + 16 * MIN);
    let notes = s.notes.all();
    let (title, _) = notes.first().expect("a notification");
    let args = [("name".to_owned(), "Health check".to_owned())]
        .into_iter()
        .collect();
    let vi = Translator::new("vi").message("monitor-notify-title", &args);
    let en = Translator::new("en").message("monitor-notify-title", &args);
    assert_eq!(title, &vi);
    assert_ne!(vi, en);
}

#[test]
fn ac16_a_monitor_list_shows_the_last_run() {
    let s = sched();
    fire(&s.fx, s.now0 + 16 * MIN);
    fire(&s.fx, s.now0 + 32 * MIN);
    let list = ok(&s.fx.lt(), "monitor_list", json!({}));
    let last = &list[0]["last"];
    assert_eq!(last["outcome"], "failed", "{list}");
    assert_eq!(last["id"], runs(&s.fx.lt(), &s.health)[0]["id"]);
}
