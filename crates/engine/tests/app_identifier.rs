//! The CLI finds the desktop app's data folder (user settings, trust) through
//! `APP_IDENTIFIER`: it must be the bundle identifier the app is built with.

use std::fs;
use std::path::Path;

#[test]
fn app_identifier_matches_the_tauri_bundle_identifier() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../app/src-tauri/tauri.conf.json");
    let config: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap();
    assert_eq!(
        config["identifier"].as_str(),
        Some(sendrook_engine::APP_IDENTIFIER)
    );
}
