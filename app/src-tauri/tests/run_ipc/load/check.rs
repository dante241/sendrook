//! `load_check` (plan, warnings, field errors) and the saved load tests with their
//! `settings://changed` broadcast.

use serde_json::{Value, json};

use super::fixture::*;
use crate::support::*;

fn check(fx: &LoadFx, spec: Value) -> Result<Value, Value> {
    let args = json!({ "target": item(fx.health), "spec": spec });
    invoke(&fx.lt, "load_check", args)
}

fn warns_remote(plan: &Value) -> Option<Value> {
    let warnings = plan["warnings"].as_array().expect("LoadPlan.warnings");
    warnings
        .iter()
        .find(|d| d["code"] == "load.remote_target")
        .cloned()
}

#[test]
fn ac02_e_check_warns_on_the_remote_host_only_and_sends_nothing() {
    let fx = load_fx();
    let plan = check(&fx, spec_on("3", "", "1m", "0s", Some("Remote"))).unwrap();
    let warning = warns_remote(&plan).unwrap_or_else(|| panic!("no warning: {plan}"));
    assert_eq!(warning["args"]["host"], REMOTE_HOST, "{warning}");
    let plan = check(&fx, spec("3", "", "1m", "0s")).unwrap();
    assert_eq!(warns_remote(&plan), None, "{plan}");
    assert_eq!(fx.srv.count(), 0, "load_check sends nothing");
}

#[test]
fn ac02_f_check_errors_carry_the_engine_code_and_the_field() {
    let fx = load_fx();
    let cases = [
        (spec("5", "x", "30s", "0"), "load.invalid", "rps"),
        (spec("5", "", "30s", "-1"), "load.invalid", "ramp_up"),
        (spec("abc", "", "2x", "0"), "load.invalid", "vus"),
        (spec("5", "", "11m", "0"), "load.cap_exceeded", "duration"),
    ];
    for (s, want, field) in cases {
        let e = check(&fx, s).unwrap_err();
        assert_eq!(
            (code(&e), &e["detail"]["field"]),
            (want, &json!(field)),
            "{e}"
        );
        assert!(!e["message"].as_str().unwrap_or_default().is_empty(), "{e}");
    }
    let e = check(&fx, spec("5", "", "11m", "0")).unwrap_err();
    let max = e["detail"]["max"].as_str().unwrap_or_default();
    assert!(!max.is_empty(), "the cap is named: {e}");
    assert_eq!(fx.srv.count(), 0);
}

fn load_tests(snapshot: &Value) -> Vec<Value> {
    let list = snapshot["settings"].get("load_tests");
    list.and_then(Value::as_array).cloned().unwrap_or_default()
}

#[test]
fn ac05_f_save_and_delete_send_one_settings_changed_to_every_window() {
    let fx = load_fx();
    let (on_main, on_lt) = (
        record(&fx.h.main, "settings://changed"),
        record(&fx.lt, "settings://changed"),
    );
    let mut test = json!({
        "id": sendrook_model::Id::new(), "workspace_id": fx.ws_id,
        "root": fx.root(), "name": "Smoke", "target": item(fx.health),
        "target_path": "load/health.req.yaml", "spec": spec("2", "", "30s", "0"),
    });
    ok(&fx.lt, "load_test_save", json!({ "test": test }));
    test["name"] = json!("Soak");
    ok(&fx.lt, "load_test_save", json!({ "test": test }));
    for sink in [&on_main, &on_lt] {
        let got = settled(sink);
        assert_eq!(got.len(), 2, "one event per save: {got:?}");
        let names: Vec<_> = got
            .iter()
            .map(|s| load_tests(s)[0]["name"].clone())
            .collect();
        assert_eq!(names, [json!("Smoke"), json!("Soak")]);
        assert_eq!(load_tests(&got[1]).len(), 1, "replaced in place");
    }
    let listed = ok(&fx.lt, "load_test_list", json!({}));
    assert_eq!(listed.as_array().unwrap().len(), 1, "{listed}");

    ok(&fx.lt, "load_test_delete", json!({ "id": test["id"] }));
    for sink in [&on_main, &on_lt] {
        let got = settled(sink);
        assert_eq!(got.len(), 3, "{got:?}");
        assert!(load_tests(&got[2]).is_empty(), "{}", got[2]);
    }
    test["name"] = json!("");
    let e = err(&fx.lt, "load_test_save", json!({ "test": test }));
    assert_eq!(code(&e), "saved.name_required", "{e}");
    assert_eq!(settled(&on_main).len(), 3, "no event after an error");
    assert_eq!(settled(&on_lt).len(), 3, "no event after an error");
}
