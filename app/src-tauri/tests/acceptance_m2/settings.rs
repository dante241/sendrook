//! User settings as a revisioned snapshot: shortcut overrides, compare-and-set
//! writes, the `settings://changed` broadcast and recent workspaces.

use std::fs;
use std::time::Duration;

use serde_json::{Value, json};

use crate::m2::{harness, harness_at, on_window, wait_for, workspace};

fn read_json(path: &std::path::Path) -> Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

/// Default settings as the app serialises them, without any `shortcuts` key.
fn plain_settings() -> Value {
    let h = harness();
    let mut s = h.ok("settings_get", json!({}))["settings"].clone();
    s.as_object_mut().unwrap().remove("shortcuts");
    s
}

#[test]
fn settings_without_shortcuts_load_empty_and_save_without_the_key() {
    let data = tempfile::tempdir().unwrap();
    fs::write(
        data.path().join("settings.json"),
        serde_json::to_vec_pretty(&plain_settings()).unwrap(),
    )
    .unwrap();
    let h = harness_at(data.path());
    let snap = h.ok("settings_get", json!({}));
    let shortcuts = &snap["settings"]["shortcuts"];
    assert!(
        shortcuts.is_null() || shortcuts.as_object().is_some_and(|m| m.is_empty()),
        "{shortcuts}"
    );

    let mut s = snap["settings"].clone();
    s["theme"] = json!("Dark");
    h.ok(
        "settings_set",
        json!({ "settings": s, "expectedRevision": snap["revision"] }),
    );
    let saved = read_json(&h.settings_file());
    assert_eq!(saved["theme"], "Dark");
    assert!(saved.get("shortcuts").is_none(), "{saved}");
}

#[test]
fn shortcut_overrides_round_trip_including_unknown_command_ids() {
    let data = tempfile::tempdir().unwrap();
    let mut s = plain_settings();
    let shortcuts = json!({
        "palette": [{ "key": "p", "code": "KeyP", "mod_key": true, "alt": false, "shift": true }],
        "future-cmd": []
    });
    s["shortcuts"] = shortcuts.clone();
    fs::write(
        data.path().join("settings.json"),
        serde_json::to_vec_pretty(&s).unwrap(),
    )
    .unwrap();

    let h = harness_at(data.path());
    let snap = h.ok("settings_get", json!({}));
    assert_eq!(snap["settings"]["shortcuts"], shortcuts);

    let mut next = snap["settings"].clone();
    next["theme"] = json!("Dark");
    h.ok(
        "settings_set",
        json!({ "settings": next, "expectedRevision": snap["revision"] }),
    );
    assert_eq!(read_json(&h.settings_file())["shortcuts"], shortcuts);
}

#[test]
fn settings_write_with_current_revision_bumps_it_and_reaches_every_window() {
    let h = harness();
    let ws = workspace(&h.main, "http://127.0.0.1:9/");
    let second = h.open_workspace_window(&h.main, &ws.root());
    let on_main = on_window(&h.main, "settings://changed");
    let on_second = on_window(&second, "settings://changed");

    let snap = h.ok("settings_get", json!({}));
    assert!(
        snap["settings"].is_object() && snap["revision"].is_u64(),
        "{snap}"
    );
    let rev = snap["revision"].as_u64().unwrap();
    let mut s = snap["settings"].clone();
    s["theme"] = json!("Dark");
    let next = h.ok(
        "settings_set",
        json!({ "settings": s, "expectedRevision": rev }),
    );
    assert_eq!(next["revision"].as_u64(), Some(rev + 1));
    assert_eq!(next["settings"]["theme"], "Dark");

    for ev in [&on_main, &on_second] {
        let seen = wait_for(Duration::from_secs(5), || {
            ev.all().contains(&next).then_some(())
        });
        assert!(
            seen.is_some(),
            "every window receives the new snapshot: {:?}",
            ev.all()
        );
    }
    assert_eq!(h.ok("settings_get", json!({})), next);
}

#[test]
fn settings_write_with_stale_revision_fails_and_leaves_the_file_untouched() {
    let h = harness();
    let snap = h.ok("settings_get", json!({}));
    let rev = snap["revision"].as_u64().unwrap();
    let mut s = snap["settings"].clone();
    s["theme"] = json!("Dark");
    h.ok(
        "settings_set",
        json!({ "settings": s.clone(), "expectedRevision": rev }),
    );
    let before = fs::read(h.settings_file()).unwrap();

    s["theme"] = json!("Light");
    let e = h.err(
        "settings_set",
        json!({ "settings": s, "expectedRevision": rev }),
    );
    assert_eq!(e["code"], "settings.stale_revision");
    assert_eq!(fs::read(h.settings_file()).unwrap(), before);
    assert_eq!(
        h.ok("settings_get", json!({}))["revision"].as_u64(),
        Some(rev + 1)
    );
}

#[test]
fn recording_a_recent_workspace_bumps_the_settings_revision() {
    let h = harness();
    let before = h.ok("settings_get", json!({}))["revision"]
        .as_u64()
        .unwrap();
    let ws = workspace(&h.main, "http://127.0.0.1:9/");
    let after = h.ok("settings_get", json!({}));
    assert!(after["revision"].as_u64().unwrap() > before);
    let recent = after["settings"]["recent_workspaces"].as_array().unwrap();
    let root = ws.root();
    assert!(
        recent.iter().any(|p| {
            let p = std::path::Path::new(p.as_str().unwrap());
            p == ws.dir.path() || p == root
        }),
        "{recent:?}"
    );

    let rev = after["revision"].as_u64().unwrap();
    h.ok("workspace_open", json!({ "path": ws.dir.path() }));
    assert!(
        h.ok("settings_get", json!({}))["revision"]
            .as_u64()
            .unwrap()
            > rev
    );
}
