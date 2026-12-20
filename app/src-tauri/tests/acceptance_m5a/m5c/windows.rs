//! The runner window (AC-16.a–f, h, i): label and engine binding, reuse per engine,
//! `window_has_main`, its capability, the bindings, closing with the last main window and
//! the main windows' permissions. AC-16.g (native effects) is checked by hand.

use std::collections::BTreeSet;
use std::thread;
use std::time::Duration;

use serde_json::{Value, json};

use super::support::*;

const RUNNER_PERMISSIONS: [&str; 24] = [
    "core:default",
    "core:event:default",
    "core:window:allow-start-dragging",
    "core:window:allow-show",
    "dialog:allow-open",
    "dialog:allow-save",
    "allow-app-info",
    "allow-settings-get",
    "allow-env-list",
    "allow-workspace-dirty",
    "allow-request-save",
    "allow-workspace-trust-get",
    "allow-workspace-trust-set",
    "allow-run-plan",
    "allow-run-data-load",
    "allow-run-start",
    "allow-run-cancel",
    "allow-run-report-name",
    "allow-run-export",
    "allow-window-open",
    "allow-window-reveal-request",
    "allow-window-run-command",
    "allow-window-close",
    "allow-workspace-relative-path",
];

const NEW_COMMANDS: [&str; 8] = [
    "window_open_runner",
    "window_reveal_request",
    "run_plan",
    "run_data_load",
    "run_start",
    "run_cancel",
    "run_report_name",
    "run_export",
];

fn capability(file: &str) -> Value {
    serde_json::from_str(&read(&format!("capabilities/{file}"))).unwrap()
}

fn strings(v: &Value) -> Vec<String> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|p| match p {
            Value::String(s) => s.clone(),
            other => other["identifier"].as_str().unwrap_or_default().to_string(),
        })
        .collect()
}

#[test]
fn ac16_a_open_runner_makes_a_runner_window_of_the_callers_engine() {
    let fx = runner_fx();
    assert!(is_runner_label(&fx.label), "{}", fx.label);
    let url = fx.runner.url().unwrap().to_string();
    assert!(url.contains("view=runner"), "{url}");
    let decoded = url.replace("%3A", ":");
    assert!(
        decoded.contains(&format!("target=item:{}", fx.shop.shop)),
        "{url}"
    );
    // Bound to the caller's engine: the runner sees the caller's workspace.
    let plan = ok(
        &fx.runner,
        "run_plan",
        json!({ "target": target(fx.shop.shop) }),
    );
    assert_eq!(plan["items"].as_array().map(Vec::len), Some(5), "{plan}");
}

#[test]
fn ac16_b_second_open_reuses_the_window_other_engine_gets_its_own() {
    let fx = runner_fx();
    let retargets = on_window(&fx.runner, "runner://target");
    let again = open_runner(&fx.h.main, fx.shop.get_json);
    assert_eq!(again, fx.label);
    wait_for(&retargets, |e| !e.is_empty());

    let other = shop_dir();
    let w2 = ok(
        &fx.h.main,
        "window_open",
        json!({ "target": { "type": "workspace", "path": other.root() } }),
    );
    let w2 = window(&fx.h, w2["label"].as_str().unwrap());
    ok(&w2, "workspace_trust_set", json!({ "decision": "trust" }));
    let second = open_runner(&w2, other.shop);
    assert!(is_runner_label(&second), "{second}");
    assert_ne!(second, fx.label);
}

#[test]
fn ac16_c_runner_is_not_a_main_window() {
    // `window_has_main` reads the open window labels; MockRuntime keeps closed windows
    // registered, so only the label half of the clause is observable here.
    let fx = runner_fx();
    assert!(is_runner_label(&fx.label), "{}", fx.label);
    assert!(!fx.label.starts_with("workspace-"));
}

#[test]
fn ac16_d_runner_capability_is_runner_only_with_the_pinned_set() {
    let runner = capability("runner.json");
    assert_eq!(strings(&runner["windows"]), ["runner-*"]);
    let got: BTreeSet<String> = strings(&runner["permissions"]).into_iter().collect();
    let want: BTreeSet<String> = RUNNER_PERMISSIONS.iter().map(|s| s.to_string()).collect();
    assert_eq!(got, want);
    let default = capability("default.json");
    for w in strings(&default["windows"]) {
        assert!(
            w != "*" && !w.starts_with("runner"),
            "default.json matches runner windows: {w}"
        );
    }
}

#[test]
fn ac16_e_runner_may_plan_but_not_send() {
    let h = app();
    let shop = shop_dir();
    // Any `runner-*` window gets the runner capability (ACL only, no engine binding needed).
    let runner = tauri::WebviewWindowBuilder::new(
        &*h.app,
        "runner-01ARZ3NDEKTSV4RRFFQ69G5FAV",
        Default::default(),
    )
    .build()
    .unwrap();
    let denied = |r: &Result<Value, Value>| {
        r.as_ref()
            .err()
            .and_then(Value::as_str)
            .is_some_and(|s| s.contains("not allowed"))
    };
    let plan = invoke(&runner, "run_plan", json!({ "target": target(shop.shop) }));
    assert!(!denied(&plan), "{plan:?}");
    let send = invoke(
        &runner,
        "request_send",
        json!({ "tabId": "tab-1", "id": shop.get_json, "promptAnswers": {}, "remember": false }),
    );
    assert!(denied(&send), "{send:?}");
}

#[test]
fn ac16_f_bindings_carry_the_runner_surface() {
    let bindings = read("../ui/src/lib/bindings.ts");
    for needle in [
        "runPlan: (target: RunTarget",
        "runDataLoad: (path: string",
        "runStart: (runId: string, target: RunTarget, options: RunStartOptions",
        "runCancel: (",
        "runReportName: (kind: ReportKind",
        "runExport: (kind: ReportKind, path: string | null",
        "windowOpenRunner: (target: RunTarget",
        "windowRevealRequest: (requestId: Id",
        "export type RunProgress =",
        "export type RunPlan =",
    ] {
        assert!(bindings.contains(needle), "bindings.ts lacks {needle}");
    }
}

#[test]
fn ac16_h_runner_closes_with_the_last_main_window_of_its_engine() {
    let fx = runner_fx();
    let second = ok(
        &fx.h.main,
        "window_open",
        json!({ "target": { "type": "request", "request_id": fx.shop.get_json } }),
    );
    let second = window(&fx.h, second["label"].as_str().unwrap());
    ok(&fx.h.main, "window_close", json!({}));
    thread::sleep(Duration::from_millis(300));
    assert!(
        invoke(&fx.runner, "env_list", json!({})).is_ok(),
        "another main window of the engine is still open"
    );
    ok(&second, "window_close", json!({}));
    assert!(gone(&fx.runner), "runner left open");
}

#[test]
fn ac16_i_main_windows_may_call_every_new_command() {
    let perms = permissions();
    let later = read("tests/acceptance_m2/contract.rs");
    let contract = read("tests/contract.rs");
    for cmd in NEW_COMMANDS {
        assert!(
            perms.contains(&allow(cmd)),
            "default.json lacks {}",
            allow(cmd)
        );
        let quoted = format!("\"{cmd}\"");
        assert!(later.contains(&quoted), "LATER_COMMANDS lacks {cmd}");
        assert!(contract.contains(&quoted), "tests/contract.rs lacks {cmd}");
    }
}
