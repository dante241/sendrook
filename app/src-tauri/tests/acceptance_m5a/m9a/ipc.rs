//! The spec commands through IPC against the engine's real spec storage, watcher and
//! sync: the error object of a path outside `specs/` and of a stale revision,
//! `spec://changed` for a file written outside the app (the API Design window only) and
//! `workspace://changed` in `main` after a sync committed from the API Design window.

use std::thread;
use std::time::Duration;

use serde_json::{Value, json};

use super::support::*;

/// Asserts `e` is the IPC error object `{code, message, detail?}` with `code`.
fn assert_error(e: &Value, code: &str) {
    assert_eq!(e["code"], code, "{e}");
    assert!(
        e["message"].as_str().is_some_and(|m| !m.is_empty()),
        "no message in {e}"
    );
    assert!(
        e.get("detail").is_none_or(Value::is_object),
        "detail is not an object in {e}"
    );
}

#[test]
fn ac22_b_spec_read_outside_the_specs_folder_is_path_invalid() {
    let fx = fx();
    let (_, w) = fx.api_design(Value::Null);
    let e = err(&w, "spec_read", json!({ "path": "../x" }));
    assert_error(&e, "spec.path_invalid");
}

#[test]
fn ac22_b_spec_save_with_an_old_revision_is_changed_on_disk() {
    let fx = fx();
    let (_, w) = fx.api_design(json!(PETS));
    let read = ok(&w, "spec_read", json!({ "path": PETS }));
    let old = read["revision"].as_str().unwrap().to_owned();
    let outside = format!("{PETS_V1}# edited outside\n");
    fx.write_spec(PETS, &outside);

    let e = err(
        &w,
        "spec_save",
        json!({ "path": PETS, "text": PETS_V1, "expectedRevision": old }),
    );
    assert_error(&e, "spec.changed_on_disk");
    assert_eq!(
        fx.read_file(PETS),
        outside,
        "the refused save wrote nothing"
    );
}

#[test]
fn ac22_f_a_spec_written_outside_reaches_the_api_design_window_not_main() {
    let fx = fx();
    let (_, w) = fx.api_design(json!(PETS));
    let at_design = on_window(&w, "spec://changed");
    let at_main = on_window(fx.main(), "spec://changed");

    fx.write_spec(PETS, &format!("{PETS_V1}# edited outside\n"));
    let read = ok(&w, "spec_read", json!({ "path": PETS }));
    let expected = json!({ "path": PETS, "revision": read["revision"] });
    at_design.wait("spec://changed with the new revision", |v| *v == expected);

    thread::sleep(Duration::from_millis(300));
    assert!(
        at_main.all().is_empty(),
        "main got spec://changed: {:?}",
        at_main.all()
    );
}

#[test]
fn ac22_g_a_sync_committed_from_api_design_announces_the_new_requests_to_main() {
    let fx = fx();
    let (_, w) = fx.api_design(json!(PETS));
    let plan = ok(
        &w,
        "spec_sync_preview",
        json!({ "path": PETS, "collection": null }),
    );
    let include: Vec<Value> = plan["added"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["key"].clone())
        .collect();
    assert_eq!(include.len(), 3, "{plan}");
    let changed = on_window(fx.main(), "workspace://changed");

    let report = ok(
        &w,
        "spec_sync_commit",
        json!({ "id": plan["id"], "include": include, "theirs": [], "expectedVarsRevision": revision(&w) }),
    );
    let created: Vec<String> = report["created"]
        .as_array()
        .unwrap()
        .iter()
        .map(|id| id.as_str().unwrap().to_owned())
        .collect();
    assert_eq!(created.len(), 3, "{report}");

    eventually(
        "workspace://changed in main naming the 3 new requests",
        || {
            let seen = Value::Array(changed.all()).to_string();
            created
                .iter()
                .all(|id| seen.contains(id.as_str()))
                .then_some(())
        },
    );
}
