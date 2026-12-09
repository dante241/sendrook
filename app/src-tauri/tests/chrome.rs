//! macOS window chrome: overlaid title bar, transparent window with sidebar vibrancy and the
//! traffic lights moved into the head of the floating sidebar, both in the static config of the
//! first window and in the spec Rust builds every other workspace window from.

use std::path::Path;

use sendrook_app::windows::{WindowKind, WindowSpec};
use serde_json::Value;

/// Range (logical points) the traffic lights stay inside: the head of the floating sidebar.
const IN_SIDEBAR_HEAD: std::ops::RangeInclusive<f64> = 14.0..=28.0;

fn macos_windows() -> Vec<Value> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tauri.macos.conf.json");
    let conf: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    conf["app"]["windows"]
        .as_array()
        .cloned()
        .unwrap_or_default()
}

#[test]
fn macos_config_overlays_the_title_bar_with_vibrancy_and_traffic_lights_in_the_sidebar_head() {
    let windows = macos_windows();
    assert!(!windows.is_empty());
    for w in windows {
        assert_eq!(w["titleBarStyle"], "Overlay");
        assert_eq!(w["transparent"], true);
        let effects: Vec<String> = w["windowEffects"]["effects"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e.as_str().unwrap().to_lowercase())
            .collect();
        assert!(effects.contains(&"sidebar".to_owned()), "{effects:?}");
        let x = w["trafficLightPosition"]["x"].as_f64().unwrap();
        let y = w["trafficLightPosition"]["y"].as_f64().unwrap();
        assert!(IN_SIDEBAR_HEAD.contains(&x), "x {x}");
        assert!(IN_SIDEBAR_HEAD.contains(&y), "y {y}");
    }
}

#[test]
fn workspace_windows_built_in_rust_put_the_traffic_lights_where_the_config_does() {
    let main = WindowSpec::main("workspace-x");
    assert_eq!(main.kind, WindowKind::Main);
    let (x, y) = main
        .traffic_light
        .expect("a workspace window overlays its title bar");
    assert!(IN_SIDEBAR_HEAD.contains(&x), "x {x}");
    assert!(IN_SIDEBAR_HEAD.contains(&y), "y {y}");
    let conf = &macos_windows()[0]["trafficLightPosition"];
    assert_eq!(
        (x, y),
        (conf["x"].as_f64().unwrap(), conf["y"].as_f64().unwrap())
    );
}

#[test]
fn the_settings_window_keeps_the_native_title_bar() {
    assert_eq!(WindowSpec::settings(None).traffic_light, None);
}
