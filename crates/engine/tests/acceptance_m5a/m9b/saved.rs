//! AC-18: saved mocks in the user settings, scoped to `(workspace_id, root)`:
//! create (name, port 4010/4011…), list per workspace, start a saved mock, update its
//! knobs, delete, and nothing under the workspace root changes.

use std::fs;
use std::path::Path;

use sendrook_model::{Id, MockKnobs, MockSource, SavedMock, UserSettings};
use serde_json::Value;

use super::support::*;

/// A spec without `info.title`.
const NO_TITLE: &str = "openapi: 3.1.0
info:
  version: 1.0.0
paths: {}
";

const PETS: &str = "specs/pets.yaml";
const NO_TITLE_PATH: &str = "specs/notitle.yaml";
const KEEP: &str = "zz_unknown_key";

/// Workspaces A (the specs) and B (empty) on one data dir whose settings file already
/// holds an unknown key.
async fn two() -> (Fx, Fx) {
    let data = std::sync::Arc::new(tempfile::tempdir().unwrap());
    let mut settings = serde_json::to_value(UserSettings::default()).unwrap();
    settings[KEEP] = Value::from("kept");
    fs::write(data.path().join("settings.json"), settings.to_string()).unwrap();
    let sh = shared(data.path());
    let a = fx_on(
        sh.clone(),
        data.clone(),
        "a-api",
        &[
            (USERS, MOCK_USERS),
            (PETS, PETS_V1),
            (NO_TITLE_PATH, NO_TITLE),
        ],
    )
    .await;
    let b = fx_on(sh, data, "b-api", &[]).await;
    (a, b)
}

async fn create(fx: &Fx, path: &str) -> SavedMock {
    fx.mocks
        .mock_server_create(&fx.engine, path)
        .await
        .unwrap_or_else(|e| panic!("mock_server_create: {} {:?}", e.code(), e.args()))
}

#[tokio::test(flavor = "multi_thread")]
async fn ac18_a_create_saves_a_scoped_mock_on_4010() {
    let (a, _b) = two().await;
    let saved = create(&a, USERS).await;
    let expected = SavedMock {
        id: saved.id,
        workspace_id: a.model().id,
        root: a.root.to_string_lossy().into_owned(),
        name: "Users API mock".into(),
        source: MockSource::Spec { path: USERS.into() },
        port: 4010,
        knobs: MockKnobs::default(),
        seed: None,
    };
    assert_eq!(saved, expected);
    assert_eq!(a.mocks.mock_servers(&a.engine), vec![expected]);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac18_b_same_spec_reuses_next_spec_takes_the_next_port() {
    let (a, _b) = two().await;
    let first = create(&a, USERS).await;
    let again = create(&a, USERS).await;
    assert_eq!(again.id, first.id);
    assert_eq!(a.mocks.mock_servers(&a.engine).len(), 1);
    let pets = create(&a, PETS).await;
    assert_eq!((pets.port, pets.name.as_str()), (4011, "Pets API mock"));
    let untitled = create(&a, NO_TITLE_PATH).await;
    assert_eq!(untitled.name, "notitle mock");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac18_c_other_workspace_sees_no_saved_mock() {
    let (a, b) = two().await;
    create(&a, USERS).await;
    assert_eq!(b.mocks.mock_servers(&b.engine), vec![]);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac18_d_start_saved_uses_the_saved_port_and_knobs() {
    let (a, _b) = two().await;
    let saved = create(&a, USERS).await;
    a.set_saved_port(saved.id, 0);
    let info = a.mocks.mock_start_saved(&a.engine, saved.id).await.unwrap();
    assert!(info.port > 0);
    assert_eq!(info.url, format!("http://127.0.0.1:{}", info.port));
    assert_eq!(info.knobs, saved.knobs);
    assert_eq!(get(info.port, "/v1/users").await.status, 200);
    let e = a
        .mocks
        .mock_start_saved(&a.engine, Id::new())
        .await
        .unwrap_err();
    assert_eq!(e.code(), "mock.not_found");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac18_e_update_writes_knobs_running_or_stopped() {
    let (a, _b) = two().await;
    let saved = create(&a, USERS).await;
    a.set_saved_port(saved.id, 0);
    a.mocks.mock_start_saved(&a.engine, saved.id).await.unwrap();
    a.mocks
        .mock_update(&a.engine, saved.id, knobs(120, 5.0))
        .await
        .unwrap();
    assert_eq!(a.mocks.mock_servers(&a.engine)[0].knobs, knobs(120, 5.0));
    a.mocks.mock_stop(&a.engine, saved.id).await.unwrap();
    a.mocks
        .mock_update(&a.engine, saved.id, knobs(200, 1.0))
        .await
        .unwrap();
    assert_eq!(a.mocks.mock_servers(&a.engine)[0].knobs, knobs(200, 1.0));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac18_f_delete_stops_a_running_mock_first() {
    let (a, _b) = two().await;
    let saved = create(&a, USERS).await;
    a.set_saved_port(saved.id, 0);
    let info = a.mocks.mock_start_saved(&a.engine, saved.id).await.unwrap();
    a.mocks
        .mock_server_delete(&a.engine, saved.id)
        .await
        .unwrap();
    assert!(refused(info.port).await, "port still open");
    assert_eq!(a.mocks.mock_servers(&a.engine), vec![]);
}

fn settings_file(data: &Path) -> Value {
    serde_json::from_slice(&fs::read(data.join("settings.json")).unwrap()).unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn ac18_g_workspace_files_untouched_and_unknown_settings_key_kept() {
    let (a, _b) = two().await;
    // A new workspace starts at format 1; move the manifest to format 10 and reopen.
    let yaml = a.path("sendrook.yaml");
    let text = fs::read_to_string(&yaml).unwrap();
    assert!(text.contains("format_version: 1\n"), "{text}");
    fs::write(
        &yaml,
        text.replace("format_version: 1\n", "format_version: 10\n"),
    )
    .unwrap();
    a.engine.open_workspace(&a.root).await.unwrap();
    let before = files(&a.root);
    let manifest = fs::read(a.path("sendrook.yaml")).unwrap();
    let saved = create(&a, USERS).await;
    a.set_saved_port(saved.id, 0);
    a.mocks.mock_start_saved(&a.engine, saved.id).await.unwrap();
    a.mocks
        .mock_update(&a.engine, saved.id, knobs(120, 5.0))
        .await
        .unwrap();
    a.mocks
        .mock_server_delete(&a.engine, saved.id)
        .await
        .unwrap();
    create(&a, PETS).await;
    assert_eq!(files(&a.root), before);
    assert_eq!(fs::read(a.path("sendrook.yaml")).unwrap(), manifest);
    assert_eq!(a.model().format_version, 10);
    assert_eq!(settings_file(a.data.path())[KEEP], "kept");
}
