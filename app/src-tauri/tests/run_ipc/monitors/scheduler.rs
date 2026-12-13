//! `Scheduler::fire_due` with synthetic times: which monitors run, when the next run is,
//! and the alerts of a run (`monitor://ran`, `monitor://failed`, `Notifier`).

use std::fs;

use sendrook_app::AppState;
use sendrook_engine::i18n::Translator;
use serde_json::json;
use tauri::Manager;

use super::fixture::*;
use crate::support::*;

#[test]
fn ac14_a_due_monitor_runs_once_per_time() {
    let fx = mon_fx();
    let (m, now0) = fx.saved(|_| {});
    assert_eq!(fx.fire(now0 + 16 * MIN), [id(&m)]);
    let runs = fx.runs(&m);
    assert_eq!(runs.len(), 1, "{runs:?}");
    assert_eq!(runs[0]["source"], "monitor");
    assert!(fx.fire(now0 + 16 * MIN).is_empty());
}

#[test]
fn ac14_b_missed_times_fire_once_and_next_counts_from_the_run() {
    let fx = mon_fx();
    let (m, now0) = fx.saved(|_| {});
    fx.fire(now0 + 16 * MIN);
    assert_eq!(fx.fire(now0 + 61 * MIN), [id(&m)]);
    assert_eq!(fx.runs(&m).len(), 2);
    let list = ok(&fx.lt, "monitor_list", json!({}));
    assert_eq!(list[0]["next_unix_ms"], now0 + 76 * MIN, "{list}");
    assert!(fx.fire(now0 + 62 * MIN).is_empty());
}

#[test]
fn ac14_c_a_running_monitor_is_skipped() {
    let fx = mon_fx();
    let (m, now0) = fx.saved(|m| m["target"] = json!({ "kind": "item", "id": fx.slow }));
    let (handle, at) = (fx.app.handle().clone(), now0 + 16 * MIN);
    let (a, b) = tauri::async_runtime::block_on(async move {
        let state = handle.state::<AppState>();
        let first = state.monitors.fire_due(&handle, at);
        let second = async {
            tokio::time::sleep(std::time::Duration::from_millis(200)).await;
            state.monitors.fire_due(&handle, at).await
        };
        tokio::join!(first, second)
    });
    assert_eq!(a, [id(&m)]);
    assert!(b.is_empty(), "{b:?}");
}

#[test]
fn ac14_d_disabled_or_deleted_never_runs_a_new_one_counts_from_its_save() {
    let fx = mon_fx();
    let (off, _) = fx.saved(|m| m["enabled"] = json!(false));
    assert_eq!(fx.next_of(&off), None);
    assert!(fx.fire(now_ms() + 365 * 24 * 60 * MIN).is_empty());

    let (m, now0) = fx.saved(|_| {});
    ok(&fx.lt, "monitor_delete", json!({ "id": m["id"] }));
    assert!(fx.fire(now0 + 16 * MIN).is_empty());

    let before = now_ms();
    let fresh = fx.save(&fx.monitor());
    let next = fx.next_of(&fresh).expect("scheduled");
    assert!(
        (before + 15 * MIN..=now_ms() + 15 * MIN).contains(&next),
        "{next}"
    );
}

#[test]
fn ac14_e_unopenable_root_is_a_recorded_error() {
    let fx = mon_fx();
    let (m, now0) = fx.saved(|_| {});
    let ran = record(&fx.main, "monitor://ran");
    fs::remove_dir_all(fx.dir.path().join("mon-api")).unwrap();
    assert_eq!(fx.fire(now0 + 16 * MIN), [id(&m)]);
    let got = settled(&ran);
    assert_eq!(got.len(), 1, "{got:?}");
    assert_eq!(got[0]["run"]["outcome"], "error");
    let runs = fx.runs(&m);
    assert_eq!(runs.len(), 1, "{runs:?}");
    let record = ok(&fx.lt, "run_history_get", json!({ "id": runs[0]["id"] }));
    assert!(record["error"]["code"].is_string(), "{record}");
}

#[test]
fn ac15_a_failure_notifies_once_with_the_fluent_title_and_body() {
    let fx = mon_fx();
    let (_, now0) = fx.saved(|_| {});
    fx.fire(now0 + 16 * MIN);
    let notes = fx.notes();
    assert_eq!(notes.len(), 1, "{notes:?}");
    let (title, body) = &notes[0];
    assert_eq!(title, "Monitor failed: Health check");
    for part in ["Auth › Me", "Production", "500", "1"] {
        assert!(body.contains(part), "{body} lacks {part}");
    }
}

#[test]
fn ac15_b_one_window_gets_the_failure_card() {
    let fx = mon_fx();
    let (m, now0) = fx.saved(|_| {});
    let (on_main, on_lt) = (
        record(&fx.main, "monitor://failed"),
        record(&fx.lt, "monitor://failed"),
    );
    fx.fire(now0 + 16 * MIN);
    let (a, b) = (settled(&on_main), settled(&on_lt));
    assert_eq!(a.len() + b.len(), 1, "main {a:?} loadtest {b:?}");
    let card = a.first().or(b.first()).unwrap();
    assert_eq!(card["monitor_id"], m["id"]);
    assert_eq!(card["run_id"], fx.runs(&m)[0]["id"]);
    assert_eq!(card["name"], "Health check");
    assert_eq!(card["error"]["code"], "monitor.failed");
    let detail = &card["error"]["detail"];
    assert_eq!(detail["target"], "Auth › Me");
    assert_eq!(detail["environment"], "Production");
    assert_eq!(detail["cause"], "500");
    assert_eq!(detail["streak"], "1");
}

#[test]
fn ac15_c_a_passing_run_is_announced_to_every_window_not_alerted() {
    let fx = mon_fx();
    let (m, now0) = fx.saved(|m| m["target"] = json!({ "kind": "item", "id": fx.health }));
    let failed = record(&fx.main, "monitor://failed");
    let ran = [
        record(&fx.main, "monitor://ran"),
        record(&fx.lt, "monitor://ran"),
    ];
    assert_eq!(fx.fire(now0 + 16 * MIN), [id(&m)]);
    for sink in &ran {
        let got = settled(sink);
        assert_eq!(got.len(), 1, "{got:?}");
        assert_eq!(got[0]["monitor_id"], m["id"]);
        assert_eq!(got[0]["run"]["outcome"], "passed");
    }
    assert!(settled(&failed).is_empty());
    assert!(fx.notes().is_empty());
}

#[test]
fn ac15_d_muted_or_silent_runs_are_recorded_without_alerts() {
    for (key, value) in [
        ("mute_until_ms", json!(u64::MAX / 2)),
        ("notify", json!(false)),
    ] {
        let fx = mon_fx();
        let (m, now0) = fx.saved(|m| m[key] = value);
        let failed = [
            record(&fx.main, "monitor://failed"),
            record(&fx.lt, "monitor://failed"),
        ];
        fx.fire(now0 + 16 * MIN);
        assert!(failed.iter().all(|s| settled(s).is_empty()), "{key}");
        assert!(fx.notes().is_empty(), "{key}");
        assert_eq!(fx.runs(&m).len(), 1, "{key}");
    }
    let fx = mon_fx();
    let (_, now0) = fx.saved(|m| m["mute_until_ms"] = json!(1_000));
    fx.fire(now0 + 16 * MIN);
    assert_eq!(fx.notes().len(), 1, "an expired mute alerts again");
}

#[test]
fn ac15_e_the_notification_follows_the_user_language() {
    let fx = mon_fx_lang(Some("vi"));
    let (_, now0) = fx.saved(|_| {});
    let cards = [
        record(&fx.main, "monitor://failed"),
        record(&fx.lt, "monitor://failed"),
    ];
    fx.fire(now0 + 16 * MIN);
    let notes = fx.notes();
    let (title, body) = notes.first().expect("a notification");
    let args = [("name".to_owned(), "Health check".to_owned())]
        .into_iter()
        .collect();
    let vi = Translator::new("vi").message("monitor-notify-title", &args);
    assert_eq!(title, &vi);
    assert_ne!(
        vi,
        Translator::new("en").message("monitor-notify-title", &args)
    );
    let got: Vec<_> = cards.iter().flat_map(settled).collect();
    let detail = &got.first().expect("a failure card")["error"]["detail"];
    let args = ["target", "environment", "cause", "streak"]
        .map(|k| (k.to_owned(), detail[k].as_str().unwrap().to_owned()))
        .into_iter()
        .collect();
    let vi_body = Translator::new("vi").message("monitor-notify-body", &args);
    assert_eq!(body, &vi_body);
}
