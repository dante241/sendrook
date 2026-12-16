//! User settings carry a revision: a change based on the current revision is written
//! and bumps it; a change based on an older one is refused and writes nothing.

use std::fs;
use std::path::Path;

use sendrook_engine::{Engine, EngineShared, SharedOptions};
use sendrook_model::{Theme, UserSettings};

/// An engine whose shared settings live in the file `path`.
fn engine_with_settings_file(path: &Path) -> Engine {
    Engine::with_shared(
        EngineShared::new(SharedOptions {
            settings_path: Some(path.to_path_buf()),
            ..SharedOptions::new(sendrook_test_support::memory_stores())
        })
        .unwrap(),
    )
}

fn on_disk(path: &Path) -> UserSettings {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

#[test]
fn ac04_c_set_with_current_revision_returns_next_snapshot_and_writes() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("settings.json");
    let engine = engine_with_settings_file(&file);

    let before = engine.user_settings_snapshot();
    let mut wanted = before.settings.clone();
    wanted.theme = Theme::Dark;
    wanted.editor_font_size += 3;

    let after = engine
        .set_user_settings_checked(wanted.clone(), before.revision)
        .unwrap();
    assert_eq!(after.revision, before.revision + 1);
    assert_eq!(after.settings, wanted);
    assert_eq!(engine.user_settings_snapshot(), after);
    assert_eq!(on_disk(&file), wanted);

    // The next change is based on the new revision.
    wanted.ui_zoom_pct += 10;
    let next = engine
        .set_user_settings_checked(wanted.clone(), after.revision)
        .unwrap();
    assert_eq!(next.revision, after.revision + 1);
    assert_eq!(on_disk(&file), wanted);
}

#[test]
fn ac04_d_set_with_stale_revision_is_refused_and_file_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("settings.json");
    let engine = engine_with_settings_file(&file);

    let first = engine.user_settings_snapshot();
    let mut s = first.settings.clone();
    s.editor_font_size += 1;
    let current = engine
        .set_user_settings_checked(s.clone(), first.revision)
        .unwrap();
    let bytes = fs::read(&file).unwrap();

    let mut stale = s.clone();
    stale.theme = Theme::Light;
    stale.editor_font_size += 5;
    let err = engine
        .set_user_settings_checked(stale, first.revision)
        .unwrap_err();
    assert_eq!(err.code(), "settings.stale_revision");
    assert_eq!(fs::read(&file).unwrap(), bytes, "settings.json untouched");
    assert_eq!(engine.user_settings_snapshot(), current);
}

#[test]
fn ac04_g_adding_a_recent_workspace_bumps_the_revision() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("settings.json");
    let engine = engine_with_settings_file(&file);

    let before = engine.user_settings_snapshot();
    let after = engine.add_recent("/work/api").unwrap();
    assert_eq!(after.revision, before.revision + 1);
    assert_eq!(
        after.settings.recent_workspaces.first().unwrap(),
        "/work/api"
    );
    assert_eq!(engine.user_settings_snapshot(), after);
    assert_eq!(
        on_disk(&file).recent_workspaces,
        after.settings.recent_workspaces
    );

    let again = engine.add_recent("/work/web").unwrap();
    assert_eq!(again.revision, after.revision + 1);
    assert_eq!(
        again.settings.recent_workspaces[..2],
        ["/work/web".to_string(), "/work/api".to_string()]
    );
}

#[test]
fn ac04_c_revision_is_shared_by_engines_over_one_shared_state() {
    let dir = tempfile::tempdir().unwrap();
    let shared = EngineShared::new(SharedOptions {
        settings_path: Some(dir.path().join("settings.json")),
        ..SharedOptions::new(sendrook_test_support::memory_stores())
    })
    .unwrap();
    let a = Engine::with_shared(shared.clone());
    let b = Engine::with_shared(shared);

    let before = b.user_settings_snapshot();
    let mut s = before.settings.clone();
    s.editor_font_size += 2;
    let after = a.set_user_settings_checked(s, before.revision).unwrap();
    assert_eq!(b.user_settings_snapshot(), after);
    assert_eq!(
        b.set_user_settings_checked(before.settings, before.revision)
            .unwrap_err()
            .code(),
        "settings.stale_revision"
    );
}
