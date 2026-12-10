//! Per-checkout UI state in `.sendrook/local.yaml`.

use std::fs;

use sendrook_model::{Id, LocalState, TabState};
use sendrook_workspace::{read_local, write_local};

fn sample() -> LocalState {
    let (a, b) = (Id::new(), Id::new());
    LocalState {
        file_change: None,
        reload_on_change: true,
        open_tabs: vec![
            TabState {
                id: a,
                pinned: true,
            },
            TabState {
                id: b,
                pinned: false,
            },
        ],
        active_tab: Some(b),
        active_env: None,
        ..LocalState::default()
    }
}

#[test]
fn missing_file_reads_as_default() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(read_local(dir.path()).unwrap(), LocalState::default());
}

#[test]
fn ac12_i_write_then_read_round_trips_in_local_yaml() {
    let dir = tempfile::tempdir().unwrap();
    let state = sample();
    write_local(dir.path(), &state).unwrap();
    assert!(dir.path().join(".sendrook").join("local.yaml").is_file());
    assert_eq!(read_local(dir.path()).unwrap(), state);
}

#[test]
fn ac12_i_unknown_field_survives_read_and_write() {
    let dir = tempfile::tempdir().unwrap();
    let id = Id::new();
    let local = dir.path().join(".sendrook").join("local.yaml");
    fs::create_dir_all(local.parent().unwrap()).unwrap();
    fs::write(
        &local,
        format!("open_tabs:\n- id: {id}\n  pinned: true\nactive_tab: {id}\nx-custom: 1\n"),
    )
    .unwrap();

    let state = read_local(dir.path()).unwrap();
    assert_eq!(state.open_tabs, vec![TabState { id, pinned: true }]);
    assert_eq!(state.active_tab, Some(id));
    assert_eq!(
        state.extra.get("x-custom"),
        Some(&serde_json::Value::from(1))
    );

    write_local(dir.path(), &state).unwrap();
    assert!(fs::read_to_string(&local).unwrap().contains("x-custom"));
    assert_eq!(read_local(dir.path()).unwrap(), state);
}

#[test]
fn write_is_deterministic() {
    let dir = tempfile::tempdir().unwrap();
    let local = dir.path().join(".sendrook").join("local.yaml");
    let state = sample();
    write_local(dir.path(), &state).unwrap();
    let first = fs::read(&local).unwrap();
    write_local(dir.path(), &state.clone()).unwrap();
    assert_eq!(fs::read(&local).unwrap(), first);
}
