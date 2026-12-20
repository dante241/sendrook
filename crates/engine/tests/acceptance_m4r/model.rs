//! New optional model fields, seen from files and the engine: environment `color`
//! (AC-10.a/b), shortcut `ctrl` (AC-11.a), workspace `default_env` (AC-30.a) and the user
//! flag `onboarding_seen` (AC-32.a). Old files load unchanged and round-trip byte for byte.

use std::fs;

use sendrook_engine::Engine;
use sendrook_model::{EnvColor, Environment, ShortcutBinding, UserSettings, from_yaml, to_yaml};

use crate::m4r::common::*;

#[test]
fn ac10_a_env_color_reads_lowercase_and_round_trips() {
    let text = "id: 01HXACCEPTV0000000000000E2\nname: Production\ncolor: red\n";
    let env: Environment = from_yaml(text).unwrap();
    assert_eq!(env.color, Some(EnvColor::Red));
    let out = to_yaml(&env).unwrap();
    assert!(out.contains("color: red"), "{out}");
    for (word, color) in [
        ("gray", EnvColor::Gray),
        ("green", EnvColor::Green),
        ("amber", EnvColor::Amber),
        ("red", EnvColor::Red),
    ] {
        let env: Environment = from_yaml(&format!(
            "id: 01HXACCEPTV0000000000000E2\nname: P\ncolor: {word}\n"
        ))
        .unwrap();
        assert_eq!(env.color, Some(color), "{word}");
    }
}

#[tokio::test]
async fn ac10_a_env_without_color_is_none_and_its_file_is_rewritten_byte_for_byte() {
    let (mut ws, ids) = shop();
    ws.environments.iter_mut().for_each(|e| e.color = None);
    let fx = Fx::open(&ws, None).await;
    let dev_file = find_file(fx.root(), "environments/dev.env.yaml");
    let before = fs::read(&dev_file).unwrap();
    assert!(!String::from_utf8_lossy(&before).contains("color"));

    let snap = fx.engine.environments().await.unwrap();
    let dev = snap
        .environments
        .iter()
        .find(|e| e.id == ids.dev)
        .unwrap()
        .clone();
    assert_eq!(dev.color, None);
    fx.engine
        .save_environment(dev, snap.revision)
        .await
        .unwrap();

    assert_eq!(
        fs::read(&dev_file).unwrap(),
        before,
        "a None colour must not add a key"
    );
}

#[tokio::test]
async fn ac10_a_production_red_is_written_as_color_red() {
    let (ws, ids) = shop();
    let fx = Fx::open(&ws, None).await;
    let text = text(&find_file(fx.root(), "environments/production.env.yaml"));
    assert!(text.contains("color: red"), "{text}");
    let snap = fx.engine.environments().await.unwrap();
    let prod = snap.environments.iter().find(|e| e.id == ids.prod).unwrap();
    assert_eq!(prod.color, Some(EnvColor::Red));
}

#[tokio::test]
async fn ac10_b_unknown_color_is_a_parse_error_with_file_and_line() {
    let (ws, ids) = shop();
    let dir = tempfile::tempdir().unwrap();
    save_workspace(dir.path(), &ws);
    let file = find_file(dir.path(), "environments/production.env.yaml");
    let body = text(&file).replace("color: red", "color: purple");
    fs::write(&file, body.as_bytes()).unwrap();
    let line = body.lines().position(|l| l.starts_with("color:")).unwrap() + 1;

    // A file that does not parse is a `workspace.parse` diagnostic and the file is
    // skipped; the rest of the workspace still opens (AC-01.j).
    let engine = Engine::new(sendrook_engine::SharedOptions::new(
        sendrook_test_support::memory_stores(),
    ))
    .unwrap();
    let snap = engine.open_workspace(dir.path()).await.unwrap();

    let err = snap
        .warnings
        .iter()
        .find(|w| w.code == "workspace.parse")
        .unwrap_or_else(|| panic!("purple is not a colour: {:?}", snap.warnings));
    let all = format!("{} {:?}", err.code, err.args);
    assert!(
        err.args
            .get("path")
            .is_some_and(|p| p.contains("production.env.yaml")),
        "file missing: {all}"
    );
    assert!(
        err.args.values().any(|v| v == &line.to_string()),
        "line {line} missing: {all}"
    );
    let envs = engine.environments().await.unwrap();
    assert!(
        envs.environments.iter().all(|e| e.id != ids.prod),
        "an environment with an unknown colour must not load"
    );
}

#[test]
fn ac11_a_binding_without_ctrl_loads_false_and_false_is_never_written() {
    let b: ShortcutBinding = serde_json::from_str(
        r#"{"key":"e","code":"KeyE","mod_key":true,"alt":false,"shift":false}"#,
    )
    .unwrap();
    assert!(!b.ctrl);
    let out = serde_json::to_value(&b).unwrap();
    assert!(out.get("ctrl").is_none(), "{out}");

    let on = ShortcutBinding { ctrl: true, ..b };
    let out = serde_json::to_value(&on).unwrap();
    assert_eq!(out["ctrl"], serde_json::json!(true));
}

#[test]
fn ac11_a_old_settings_file_with_shortcuts_loads() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    fs::write(
        &path,
        r#"{"shortcuts":{"palette":[{"key":"k","code":"KeyK","mod_key":true,"alt":false,"shift":false}]}}"#,
    )
    .unwrap();
    let s = Engine::load_user_settings(&path).unwrap();
    assert!(!s.shortcuts["palette"][0].ctrl);
}

#[tokio::test]
async fn ac30_a_default_env_round_trips_and_absent_key_is_none_and_not_added() {
    let (ws, ids) = shop();
    let fx = Fx::open(&ws, None).await;
    let manifest = fx.path("sendrook.yaml");
    let before = fs::read(&manifest).unwrap();
    assert!(!String::from_utf8_lossy(&before).contains("default_env"));
    let loaded: sendrook_model::Workspace = from_yaml(&text(&manifest)).unwrap();
    assert_eq!(loaded.default_env, None);
    // Rewrite sendrook.yaml through the engine with the same settings: bytes unchanged.
    fx.engine
        .set_settings(
            sendrook_model::SettingsTarget::Workspace,
            ws.settings.clone(),
        )
        .await
        .unwrap();
    assert_eq!(
        fs::read(&manifest).unwrap(),
        before,
        "absent key must stay absent"
    );

    let mut with = ws.clone();
    with.default_env = Some(ids.prod);
    let dir2 = tempfile::tempdir().unwrap();
    save_workspace(dir2.path(), &with);
    let written = text(&dir2.path().join("sendrook.yaml"));
    assert!(
        written.contains(&format!("default_env: {}", ids.prod)),
        "{written}"
    );
    let back: sendrook_model::Workspace = from_yaml(&written).unwrap();
    assert_eq!(back.default_env, Some(ids.prod));
}

#[test]
fn ac32_a_onboarding_seen_absent_in_an_existing_file_is_true_and_default_is_false() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("settings.json");
    fs::write(&path, r#"{"theme":"Dark"}"#).unwrap();
    assert!(Engine::load_user_settings(&path).unwrap().onboarding_seen);

    let missing = dir.path().join("none.json");
    assert!(
        !Engine::load_user_settings(&missing)
            .unwrap()
            .onboarding_seen
    );
    assert!(!UserSettings::default().onboarding_seen);

    for flag in [false, true] {
        let s = UserSettings {
            onboarding_seen: flag,
            ..UserSettings::default()
        };
        let out = serde_json::to_value(&s).unwrap();
        assert_eq!(
            out["onboarding_seen"],
            serde_json::json!(flag),
            "always written"
        );
    }
}
