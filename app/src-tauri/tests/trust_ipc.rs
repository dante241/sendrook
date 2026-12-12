//! Trust and script commands through `sendrook_app::build_app` on `MockRuntime` with a
//! real engine. Fixtures: workspace `Trusting` built through IPC (no git; collection
//! `C` pre + post → folder `F` pre → request `R`) and the `team-api` parts (`Echo user`).
//! Clause map: AC-16.a `registered_*`; AC-16.b `trust_set_*`, `trust_roots_*`;
//! AC-16.c `untrusted_send_*`; AC-16.d `trusted_send_*`; AC-16.e `item_scripts_set_*`;
//! AC-16.f `bindings_*`; AC-16.g `no_fs_or_shell_*`.
//! Census, `TrustState`, the `workspace.trust_required` args and `vars.stale_revision`
//! are pinned as the shared contract ("Hợp đồng chung", Model/Engine/Mã mới) states them;
//! census `total` counts pre and post blocks separately (D15).

mod trust_ipc_support;

use std::thread;
use std::time::Duration;

use serde_json::json;
use trust_ipc_support::*;

#[test]
fn registered_bound_permitted() {
    let lib = read("src/lib.rs");
    let collected = lib
        .split("collect_commands!")
        .nth(1)
        .expect("no collect_commands!");
    let collected = &collected[..collected.find(']').unwrap_or(collected.len())];
    let (build, contract) = (read("build.rs"), read("tests/contract.rs"));
    let permitted: Vec<String> = capabilities()
        .iter()
        .flat_map(|(_, c)| permissions_of(c))
        .collect();
    for cmd in [
        "workspace_trust_get",
        "workspace_trust_set",
        "workspace_trust_roots",
        "item_scripts_set",
    ] {
        assert!(collected.contains(cmd), "collect_commands! lacks {cmd}");
        let quoted = format!("\"{cmd}\"");
        assert!(build.contains(&quoted), "build.rs COMMANDS lacks {cmd}");
        assert!(contract.contains(&quoted), "tests/contract.rs lacks {cmd}");
        assert!(
            permitted.contains(&allow(cmd)),
            "no capability permits {cmd}"
        );
    }
}

#[test]
fn trust_set_and_get_with_census() {
    let fx = fx();
    let t = ok(&fx.h.main, "workspace_trust_get", json!({}));
    assert_eq!(t["state"], "unknown", "{t}");
    assert_eq!(t["origin"], "folder", "{t}");
    let census = json!({"total": 3, "collection": true, "folders": 1, "requests": 0});
    assert_eq!(t["census"], census, "{t}");
    for (decision, state) in [
        ("deny", "denied"),
        ("trust", "trusted"),
        ("revoke", "unknown"),
    ] {
        let set = ok(
            &fx.h.main,
            "workspace_trust_set",
            json!({ "decision": decision }),
        );
        assert_eq!(set["state"], state, "{decision}: {set}");
        let got = ok(&fx.h.main, "workspace_trust_get", json!({}));
        assert_eq!(got["state"], state, "{decision}: {got}");
    }
}

#[test]
fn trust_roots_by_path() {
    let fx = fx();
    let root = ok(&fx.h.main, "workspace_tree", json!({}))["root"].clone();
    let missing = format!("{}-missing", root.as_str().unwrap());
    let args = json!({ "roots": [root, missing] });
    let before = ok(&fx.h.main, "workspace_trust_roots", args.clone());
    assert_eq!(before, json!([false, false]));
    ok(
        &fx.h.main,
        "workspace_trust_set",
        json!({ "decision": "trust" }),
    );
    let after = ok(&fx.h.main, "workspace_trust_roots", args);
    assert_eq!(after, json!([true, false]));
}

#[test]
fn untrusted_send_is_coded_error_with_census_detail() {
    let fx = fx();
    let events = record(&fx.h.main, "response://tab-1");
    let e = invoke(&fx.h.main, "request_send", send_args(&fx.req)).expect_err("must ask");
    assert_eq!(e["code"], "workspace.trust_required", "{e}");
    assert!(e["message"].as_str().is_some_and(|m| !m.is_empty()), "{e}");
    let detail = json!({
        "total": "3", "collection": "true", "folders": "1", "requests": "0",
        "origin": "folder", "name": "Trusting",
    });
    assert_eq!(e["detail"], detail, "{e}");
    thread::sleep(Duration::from_millis(300));
    assert!(
        events.lock().unwrap().is_empty(),
        "{:?}",
        events.lock().unwrap()
    );
    assert_eq!(*fx.hits.lock().unwrap(), 0);
}

#[test]
fn trusted_send_event_has_tests_and_logs() {
    let h = harness();
    let team = team_dir();
    ok(&h.main, "workspace_open", json!({ "path": team.path() }));
    ok(
        &h.main,
        "workspace_trust_set",
        json!({ "decision": "trust" }),
    );
    let events = record(&h.main, "response://tab-1");
    ok(&h.main, "request_send", send_args(team.echo));
    let view = completed(&events);
    assert_eq!(view["tests"].as_array().map(Vec::len), Some(3), "{view}");
    let logs = view["script_logs"].as_array();
    assert!(logs.is_some_and(|l| !l.is_empty()), "{view}");
}

#[test]
fn item_scripts_set_writes_and_config_set_keeps_scripts() {
    let fx = fx();
    let before = ok(&fx.h.main, "item_config_get", json!({ "id": fx.folder }));
    assert_eq!(before["scripts"]["pre_request"], "const f = 1;", "{before}");
    let rev = before["revision"].as_u64().unwrap();
    let after = set_scripts(
        &fx.h,
        &fx.folder,
        json!({ "post_response": "folder_post();" }),
    );
    assert!(after["revision"].as_u64().unwrap() > rev, "{after}");
    assert_eq!(
        after["scripts"]["post_response"], "folder_post();",
        "{after}"
    );
    let root = ok(&fx.h.main, "workspace_tree", json!({}))["root"].clone();
    let file = folder_file(std::path::Path::new(root.as_str().unwrap()));
    assert!(
        std::fs::read_to_string(&file)
            .unwrap()
            .contains("folder_post();")
    );
    let stale = json!({ "id": fx.folder, "scripts": {}, "expectedRevision": rev });
    let e = err(&fx.h.main, "item_scripts_set", stale);
    assert_eq!(e["code"], "vars.stale_revision", "{e}");
    let col = ok(&fx.h.main, "item_config_get", json!({ "id": fx.col }));
    assert_eq!(col["scripts"]["pre_request"], "const c = 1;", "{col}");

    let kept = ok(
        &fx.h.main,
        "item_config_set",
        json!({
            "id": fx.folder, "variables": after["variables"], "headers": after["headers"],
            "auth": after["auth"], "expectedRevision": after["revision"],
        }),
    );
    assert_eq!(kept["scripts"], after["scripts"], "{kept}");
}

#[test]
fn bindings_carry_script_and_trust_types() {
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
fn no_fs_or_shell_permission() {
    for (file, cap) in capabilities() {
        for p in permissions_of(&cap) {
            assert!(
                !p.starts_with("fs:") && !p.starts_with("shell:"),
                "{file} grants {p}"
            );
        }
    }
}
