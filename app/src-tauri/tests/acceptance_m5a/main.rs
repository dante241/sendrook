#![cfg(feature = "acceptance")]
//! Script acceptance suite for the desktop adapter (AC-16): the trust and script
//! commands are registered, bound, permitted and thin, the bindings carry the new types,
//! no `fs:`/`shell:` permission is granted, and the commands work black-box through
//! `sendrook_app::build_app` on `MockRuntime` (real engine) over the `team-api` parts in
//! `support.rs`.
//!
//! Run: `cargo test -p sendrook-app --features acceptance --test acceptance`.
//!
//! | Clause | Tests |
//! |---|---|
//! | AC-16.a | `ac16_a_new_commands_registered_bound_permitted_thin` |
//! | AC-16.b | `ac16_b_trust_set_and_get` |
//! | AC-16.c | `ac16_c_untrusted_send_is_a_coded_error_without_response_events` |
//! | AC-16.d | `ac16_d_response_event_carries_tests_and_logs` |
//! | AC-16.e | `ac16_e_item_scripts_set_and_config_get` |
//! | AC-16.f | `ac16_f_bindings_carry_script_and_trust_types` |
//! | AC-16.g | `ac16_g_no_fs_or_shell_permission` |
#![allow(clippy::disallowed_methods)]

#[path = "../acceptance_m1/main.rs"]
mod m1;
#[path = "../acceptance_m1b/main.rs"]
mod m1b;
#[path = "../acceptance_m2/main.rs"]
mod m2;
#[path = "../acceptance_m3/main.rs"]
mod m3;
#[path = "../acceptance_m3b/main.rs"]
mod m3b;
#[path = "../acceptance_m4/main.rs"]
mod m4;
#[path = "../acceptance_m4b/main.rs"]
mod m4b;
#[path = "../acceptance_m4c/main.rs"]
mod m4c;
/// The interop app harness, shared by `m4c` and `support`.
#[path = "../acceptance_m4c/support.rs"]
mod m4c_support;

mod m10;
mod m11a;
mod m11b;
mod m12a;
mod m12b;
mod m12c;
mod m13;
mod m5c;
mod m6a;
mod m6b;
mod m7a;
mod m7b;
mod m8a;
mod m8b;
mod m9a;
mod m9b;
mod support;

/// The app's real context (capabilities included). `generate_context!` emits a
/// `#[no_mangle]` symbol, so it expands once per test binary, here; every module calls
/// `crate::context()`.
pub fn context() -> tauri::Context<tauri::test::MockRuntime> {
    tauri::generate_context!()
}

use std::fs;
use std::thread;
use std::time::Duration;

use serde_json::json;

use support::*;

const COMMANDS: [&str; 4] = [
    "workspace_trust_get",
    "workspace_trust_set",
    "workspace_trust_roots",
    "item_scripts_set",
];

#[test]
fn ac16_a_new_commands_registered_bound_permitted_thin() {
    let lib = read("src/lib.rs");
    let collected = lib
        .split("collect_commands!")
        .nth(1)
        .expect("no collect_commands!");
    let collected = &collected[..collected.find(']').unwrap_or(collected.len())];
    let bindings = read("../ui/src/lib/bindings.ts");
    let build = read("build.rs");
    let contract = read("tests/contract.rs");
    let perms = permissions();
    let found = commands_in_source();
    for cmd in COMMANDS {
        assert!(
            collected.contains(&format!("::{cmd}")),
            "collect_commands! lacks {cmd}"
        );
        let quoted = format!("\"{cmd}\"");
        assert!(bindings.contains(&quoted), "bindings.ts lacks {cmd}");
        assert!(build.contains(&quoted), "build.rs COMMANDS lacks {cmd}");
        assert!(contract.contains(&quoted), "tests/contract.rs lacks {cmd}");
        assert!(
            perms.contains(&allow(cmd)),
            "capability lacks {}",
            allow(cmd)
        );
        let (_, lines) = found
            .iter()
            .find(|(n, _)| n == cmd)
            .unwrap_or_else(|| panic!("no #[tauri::command] fn {cmd}"));
        assert!(*lines <= 20, "{cmd} spans {lines} lines");
    }
}

#[test]
fn ac16_b_trust_set_and_get() {
    let h = app();
    let _ws = create_workspace(&h.main, "Trusting");
    assert_eq!(
        ok(&h.main, "workspace_trust_get", json!({}))["state"],
        "trusted"
    );
    let revoked = ok(
        &h.main,
        "workspace_trust_set",
        json!({ "decision": "revoke" }),
    );
    assert_eq!(revoked["state"], "unknown");
    assert_eq!(
        ok(&h.main, "workspace_trust_get", json!({}))["state"],
        "unknown"
    );
    ok(
        &h.main,
        "workspace_trust_set",
        json!({ "decision": "trust" }),
    );
    assert_eq!(
        ok(&h.main, "workspace_trust_get", json!({}))["state"],
        "trusted"
    );
}

fn send_args(id: &sendrook_model::Id) -> serde_json::Value {
    json!({ "tabId": "tab-1", "id": id, "promptAnswers": {}, "remember": false })
}

#[test]
fn ac16_c_untrusted_send_is_a_coded_error_without_response_events() {
    let h = app();
    let team = team_dir();
    ok(&h.main, "workspace_open", json!({ "path": team.path() }));
    let events = h.record("response://tab-1");
    let e = err(&h.main, "request_send", send_args(&team.echo));
    assert_eq!(e["code"], "workspace.trust_required", "{e}");
    assert!(e["message"].is_string(), "{e}");
    for key in [
        "total",
        "collection",
        "folders",
        "requests",
        "origin",
        "name",
    ] {
        assert!(e["detail"].get(key).is_some(), "detail lacks {key}: {e}");
    }
    thread::sleep(Duration::from_millis(300));
    assert!(
        events.lock().unwrap().is_empty(),
        "{:?}",
        events.lock().unwrap()
    );
    assert_eq!(team.hits(), 0);
}

#[test]
fn ac16_d_response_event_carries_tests_and_logs() {
    let h = app();
    let team = team_dir();
    ok(&h.main, "workspace_open", json!({ "path": team.path() }));
    ok(
        &h.main,
        "workspace_trust_set",
        json!({ "decision": "trust" }),
    );
    let events = h.record("response://tab-1");
    ok(&h.main, "request_send", send_args(&team.echo));
    let got = wait_for(&events, |e| e.iter().any(|v| v.get("Completed").is_some()));
    let view = got
        .iter()
        .find_map(|v| v.get("Completed"))
        .unwrap_or_else(|| panic!("no Completed event: {got:?}"));
    let tests = view["tests"].as_array().expect("ResponseView.tests");
    assert_eq!(tests.len(), 3, "{view}");
    let names: Vec<&str> = tests.iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["collection ok", "echoes name", "status 200"]);
    let logs = view["script_logs"]
        .as_array()
        .expect("ResponseView.script_logs");
    assert_eq!(logs.len(), 1, "{view}");
    assert_eq!(logs[0]["text"], "lastUser = \"Sendrook\"");
}

#[test]
fn ac16_e_item_scripts_set_and_config_get() {
    let h = app();
    let team = team_dir();
    ok(&h.main, "workspace_open", json!({ "path": team.path() }));
    let before = ok(&h.main, "item_config_get", json!({ "id": team.team }));
    assert_eq!(
        before["scripts"]["post_response"], COLLECTION_POST,
        "{before}"
    );
    let rev = before["revision"].as_u64().unwrap();

    let after = ok(
        &h.main,
        "item_scripts_set",
        json!({
            "id": team.team,
            "scripts": { "pre_request": "next_pre();", "post_response": "next_post();" },
            "expectedRevision": rev,
        }),
    );
    assert_eq!(after["revision"].as_u64().unwrap(), rev + 1, "{after}");
    assert_eq!(after["scripts"]["pre_request"], "next_pre();");
    let file =
        fs::read_to_string(team.root().join("collections/team-api/_collection.yaml")).unwrap();
    assert!(
        file.contains("next_pre();") && file.contains("next_post();"),
        "{file}"
    );

    let kept = ok(
        &h.main,
        "item_config_set",
        json!({
            "id": team.team,
            "variables": after["variables"],
            "headers": after["headers"],
            "auth": after["auth"],
            "expectedRevision": after["revision"],
        }),
    );
    assert_eq!(kept["scripts"], after["scripts"], "{kept}");
}

#[test]
fn ac16_f_bindings_carry_script_and_trust_types() {
    let bindings = read("../ui/src/lib/bindings.ts");
    for name in [
        "Scripts",
        "TestResult",
        "TestSource",
        "TrustState",
        "TrustDecision",
        "WorkspaceTrust",
        "ScriptCensus",
        "UntrustedScripts",
    ] {
        assert!(
            bindings.contains(&format!("export type {name} =")),
            "bindings.ts lacks {name}"
        );
    }
}

#[test]
fn ac16_g_no_fs_or_shell_permission() {
    for p in permissions() {
        assert!(
            !p.starts_with("fs:") && !p.starts_with("shell:"),
            "capability grants {p}"
        );
    }
}
