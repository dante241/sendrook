//! JSON shape of the runner types (AC-01.a–f).

use sendrook_model::{Id, RunEvent, RunOptions, RunOutcome, RunTarget, RunTargetKind, SendContext};
use serde_json::{Value, json};

use super::support::*;

const REPORT_KEYS: [&str; 16] = [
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

fn keys(v: &Value) -> Vec<String> {
    v.as_object().unwrap().keys().cloned().collect()
}

#[tokio::test]
async fn ac01_a_run_report_keys_in_order_with_null_options() {
    let s = shop().await;
    let report = s.report(item(s.ids.empty), RunOptions::default()).await;
    let v = serde_json::to_value(&report).unwrap();
    assert_eq!(keys(&v), REPORT_KEYS);
    assert_eq!(v["data_file"], Value::Null);
    assert_eq!(v["error"], Value::Null);
}

#[tokio::test]
async fn ac01_b_run_event_is_tagged_by_kind() {
    assert_eq!(
        serde_json::to_value(RunEvent::Started { total: 13 }).unwrap(),
        json!({"kind": "started", "total": 13})
    );
    let s = shop().await;
    let report = s.report(item(s.ids.ping), RunOptions::default()).await;
    let it = report.iterations[0].items[0].clone();
    let events = [
        RunEvent::Started { total: 1 },
        RunEvent::RequestStarted {
            iteration: 0,
            index: 0,
            request_id: it.request_id,
            name: it.name.clone(),
        },
        RunEvent::RequestDone {
            iteration: 0,
            index: 0,
            item: it,
        },
        RunEvent::IterationDone { iteration: 0 },
        RunEvent::Finished {
            totals: report.totals.clone(),
            cancelled: false,
        },
    ];
    let kinds: Vec<Value> = events
        .iter()
        .map(|e| serde_json::to_value(e).unwrap()["kind"].clone())
        .collect();
    assert_eq!(
        kinds,
        [
            "started",
            "request_started",
            "request_done",
            "iteration_done",
            "finished"
        ]
    );
}

#[test]
fn ac01_c_run_target_round_trips() {
    let ws = serde_json::to_value(RunTarget::Workspace).unwrap();
    assert_eq!(ws, json!({"kind": "workspace"}));
    assert_eq!(
        serde_json::from_value::<RunTarget>(ws).unwrap(),
        RunTarget::Workspace
    );
    let id = Id::new();
    let it = serde_json::to_value(RunTarget::Item(id)).unwrap();
    assert_eq!(it, json!({"kind": "item", "id": id.to_string()}));
    assert_eq!(
        serde_json::from_value::<RunTarget>(it).unwrap(),
        RunTarget::Item(id)
    );
}

#[test]
fn ac01_d_outcome_and_target_kind_are_snake_case() {
    assert_eq!(
        [RunOutcome::Passed, RunOutcome::Failed, RunOutcome::Error]
            .iter()
            .map(|o| serde_json::to_value(o).unwrap())
            .collect::<Vec<_>>(),
        [json!("passed"), json!("failed"), json!("error")]
    );
    assert_eq!(
        [
            RunTargetKind::Workspace,
            RunTargetKind::Collection,
            RunTargetKind::Folder,
            RunTargetKind::Request
        ]
        .iter()
        .map(|k| serde_json::to_value(k).unwrap())
        .collect::<Vec<_>>(),
        [
            json!("workspace"),
            json!("collection"),
            json!("folder"),
            json!("request")
        ]
    );
}

#[test]
fn ac01_e_send_context_without_data_or_iteration_reads() {
    let mut v = serde_json::to_value(SendContext::default()).unwrap();
    let obj = v.as_object_mut().unwrap();
    obj.remove("data");
    obj.remove("iteration");
    let ctx: SendContext = serde_json::from_value(v).unwrap();
    assert!(ctx.data.is_empty());
    assert_eq!(ctx.iteration, None);
}

#[test]
fn ac01_f_run_options_default() {
    let o = RunOptions::default();
    assert_eq!(o.iterations, None);
    assert_eq!(o.data, None);
    assert_eq!(o.delay_ms, 0);
    assert!(!o.stop_on_failure);
    assert!(o.folders.is_empty());
    assert_eq!(o.requests, None);
    assert_eq!(o.context, SendContext::default());
}
