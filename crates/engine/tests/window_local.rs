//! Tabs per window in `.sendrook/local.yaml`: each window key reads and writes only
//! its own entry, legacy tabs move into `main`, and a fresh session keeps only `main`.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use sendrook_engine::{Engine, EngineShared, SharedOptions, WorkspaceRegistry};
use sendrook_model::{
    Id, LocalState, Pane, WindowLocalState, WindowTab, WorkspaceTemplate, from_yaml, to_yaml,
};
use serde_json::Value;

fn local_file(root: &Path) -> PathBuf {
    root.join(".sendrook").join("local.yaml")
}

fn write_local_text(root: &Path, text: &str) {
    let file = local_file(root);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, text).unwrap();
}

/// The file as a plain YAML tree, to check which keys sit where.
fn local_tree(root: &Path) -> Value {
    from_yaml(&fs::read_to_string(local_file(root)).unwrap()).unwrap()
}

fn window_keys(root: &Path) -> Vec<String> {
    local_tree(root)["windows"]
        .as_object()
        .map(|m| m.keys().cloned().collect())
        .unwrap_or_default()
}

fn tabs(ids: &[Id], active: usize) -> WindowLocalState {
    WindowLocalState {
        tabs: ids
            .iter()
            .enumerate()
            .map(|(i, id)| WindowTab {
                tab_id: format!("tab-{i}-{id}"),
                request_id: *id,
                pinned: i == 0,
                extra: Default::default(),
            })
            .collect(),
        active_tab: Some(format!("tab-{active}-{}", ids[active])),
        secondary_tab: None,
        focused_pane: Pane::Primary,
        inspector_hidden: false,
        extra: Default::default(),
    }
}

/// An empty workspace at `<dir>/ws` opened in a CLI engine.
async fn opened(dir: &Path) -> (Engine, PathBuf) {
    let root = dir.join("ws");
    let engine = Engine::new(sendrook_engine::SharedOptions::new(
        sendrook_test_support::memory_stores(),
    ))
    .unwrap();
    engine
        .create_workspace(&root, "ws", WorkspaceTemplate::Empty)
        .await
        .unwrap();
    (engine, root)
}

#[tokio::test(flavor = "multi_thread")]
async fn ac29_a_legacy_tabs_read_as_main_window_and_first_write_drops_them() {
    let dir = tempfile::tempdir().unwrap();
    let (engine, root) = opened(dir.path()).await;
    let r1 = Id::new();
    write_local_text(
        &root,
        &format!("open_tabs:\n- id: {r1}\n  pinned: true\nactive_tab: {r1}\nx-custom: keep\n"),
    );

    let main = engine.window_local("main").await.unwrap();
    let expected = WindowLocalState {
        tabs: vec![WindowTab {
            tab_id: r1.to_string(),
            request_id: r1,
            pinned: true,
            extra: Default::default(),
        }],
        active_tab: Some(r1.to_string()),
        ..WindowLocalState::default()
    };
    assert_eq!(main, expected);

    engine.set_window_local("main", main).await.unwrap();
    let text = fs::read_to_string(local_file(&root)).unwrap();
    assert!(text.contains("windows:"));
    let tree = local_tree(&root);
    assert!(tree.get("open_tabs").is_none(), "legacy field gone: {text}");
    assert!(
        tree.get("active_tab").is_none(),
        "legacy field gone: {text}"
    );
    assert_eq!(tree["x-custom"], "keep", "unknown field kept: {text}");
    let back: LocalState = from_yaml(&text).unwrap();
    assert_eq!(back.windows["main"], expected);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac29_a_first_write_of_another_window_also_migrates_legacy_tabs() {
    let dir = tempfile::tempdir().unwrap();
    let (engine, root) = opened(dir.path()).await;
    let r1 = Id::new();
    write_local_text(
        &root,
        &format!("open_tabs:\n- id: {r1}\n  pinned: false\nactive_tab: {r1}\nx-custom: 7\n"),
    );

    let other = tabs(&[Id::new()], 0);
    engine
        .set_window_local("w-other", other.clone())
        .await
        .unwrap();
    let tree = local_tree(&root);
    assert!(tree.get("open_tabs").is_none());
    assert!(tree.get("active_tab").is_none());
    assert_eq!(tree["x-custom"], 7);
    let back: LocalState = from_yaml(&fs::read_to_string(local_file(&root)).unwrap()).unwrap();
    assert_eq!(back.windows["w-other"], other);
    assert_eq!(back.windows["main"].tabs[0].request_id, r1);
    assert_eq!(
        back.windows["main"].active_tab.as_deref(),
        Some(r1.to_string().as_str())
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac29_b_setting_one_window_changes_only_its_entry() {
    let dir = tempfile::tempdir().unwrap();
    let (engine, root) = opened(dir.path()).await;
    let main = tabs(&[Id::new(), Id::new()], 1);
    let k = tabs(&[Id::new()], 0);
    engine.set_window_local("main", main.clone()).await.unwrap();
    engine.set_window_local("w-K", k).await.unwrap();

    let k2 = WindowLocalState {
        secondary_tab: Some("tab-x".into()),
        focused_pane: Pane::Secondary,
        ..tabs(&[Id::new(), Id::new()], 0)
    };
    engine.set_window_local("w-K", k2.clone()).await.unwrap();

    assert_eq!(engine.window_local("main").await.unwrap(), main);
    assert_eq!(engine.window_local("w-K").await.unwrap(), k2);
    let back: LocalState = from_yaml(&fs::read_to_string(local_file(&root)).unwrap()).unwrap();
    assert_eq!(back.windows.len(), 2);
    assert_eq!(back.windows["main"], main);
    assert_eq!(back.windows["w-K"], k2);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac29_b_unknown_window_reads_empty() {
    let dir = tempfile::tempdir().unwrap();
    let (engine, _) = opened(dir.path()).await;
    assert_eq!(
        engine.window_local("w-none").await.unwrap(),
        WindowLocalState::default()
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_hidden_inspector_round_trips_per_window_and_is_omitted_when_shown() {
    let dir = tempfile::tempdir().unwrap();
    let (engine, root) = opened(dir.path()).await;
    let hidden = WindowLocalState {
        inspector_hidden: true,
        ..tabs(&[Id::new()], 0)
    };
    let shown = tabs(&[Id::new()], 0);
    engine
        .set_window_local("main", hidden.clone())
        .await
        .unwrap();
    engine.set_window_local("w-K", shown.clone()).await.unwrap();

    let tree = local_tree(&root);
    assert_eq!(tree["windows"]["main"]["inspector_hidden"], true);
    assert!(tree["windows"]["w-K"].get("inspector_hidden").is_none());
    assert_eq!(engine.window_local("main").await.unwrap(), hidden);
    assert_eq!(engine.window_local("w-K").await.unwrap(), shown);

    // Shown again: the key leaves the file.
    engine
        .set_window_local(
            "main",
            WindowLocalState {
                inspector_hidden: false,
                ..hidden
            },
        )
        .await
        .unwrap();
    assert!(
        local_tree(&root)["windows"]["main"]
            .get("inspector_hidden")
            .is_none()
    );
    assert!(!engine.window_local("main").await.unwrap().inspector_hidden);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac29_b_a_write_keeps_unknown_fields_of_the_stored_window_and_its_tabs() {
    let dir = tempfile::tempdir().unwrap();
    let (engine, root) = opened(dir.path()).await;
    let (r1, r2) = (Id::new(), Id::new());
    write_local_text(
        &root,
        &format!(
            "windows:\n  main:\n    tabs:\n    - tab_id: t1\n      request_id: {r1}\n      pinned: false\n      x-tab: kept\n    - tab_id: t2\n      request_id: {r2}\n      pinned: false\n      x-tab: replaced\n    active_tab: t1\n    x-win: kept\n"
        ),
    );

    // The UI knows no unknown fields: it sends t1 moved after t2, t2 with its own
    // extra, and a new tab t3.
    let mut sent = engine.window_local("main").await.unwrap();
    for tab in &mut sent.tabs {
        tab.extra.clear();
    }
    sent.extra.clear();
    sent.tabs.reverse();
    sent.tabs[0].extra.insert("x-tab".into(), "fresh".into());
    sent.tabs.push(WindowTab {
        tab_id: "t3".into(),
        request_id: Id::new(),
        pinned: true,
        extra: Default::default(),
    });
    sent.active_tab = Some("t3".into());
    engine.set_window_local("main", sent).await.unwrap();

    let main = &local_tree(&root)["windows"]["main"];
    assert_eq!(main["x-win"], "kept");
    assert_eq!(main["active_tab"], "t3");
    let tabs = main["tabs"].as_array().unwrap();
    let ids: Vec<&str> = tabs.iter().map(|t| t["tab_id"].as_str().unwrap()).collect();
    assert_eq!(ids, ["t2", "t1", "t3"]);
    assert_eq!(tabs[0]["x-tab"], "fresh", "the incoming extra wins");
    assert_eq!(tabs[1]["x-tab"], "kept");
    assert!(tabs[2].get("x-tab").is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac29_d_active_env_stays_at_workspace_level() {
    let dir = tempfile::tempdir().unwrap();
    let (engine, root) = opened(dir.path()).await;
    let env = Id::new();
    engine
        .set_local_state(LocalState {
            file_change: None,
            reload_on_change: true,
            active_env: Some(env),
            ..LocalState::default()
        })
        .await
        .unwrap();

    engine
        .set_window_local("main", tabs(&[Id::new()], 0))
        .await
        .unwrap();
    engine
        .set_window_local("w-K", tabs(&[Id::new()], 0))
        .await
        .unwrap();

    assert_eq!(engine.local_state().await.unwrap().active_env, Some(env));
    let tree = local_tree(&root);
    assert_eq!(tree["active_env"], env.to_string());
    for key in ["main", "w-K"] {
        assert!(tree["windows"][key].get("active_env").is_none());
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac29_g_local_yaml_writes_are_deterministic() {
    let dir = tempfile::tempdir().unwrap();
    let (engine, root) = opened(dir.path()).await;
    write_local_text(&root, "x-custom: keep\n");
    let main = tabs(&[Id::new(), Id::new()], 0);
    let k = tabs(&[Id::new()], 0);
    engine.set_window_local("main", main.clone()).await.unwrap();
    engine.set_window_local("w-K", k.clone()).await.unwrap();
    let bytes = fs::read(local_file(&root)).unwrap();
    let text = String::from_utf8(bytes.clone()).unwrap();
    assert!(text.ends_with('\n') && !text.contains('\r'));

    // Load → save with no change gives the same bytes.
    let state: LocalState = from_yaml(&text).unwrap();
    assert_eq!(to_yaml(&state).unwrap(), text);
    engine.set_window_local("w-K", k).await.unwrap();
    engine.set_window_local("main", main).await.unwrap();
    assert_eq!(fs::read(local_file(&root)).unwrap(), bytes);
    engine
        .set_local_state(engine.local_state().await.unwrap())
        .await
        .unwrap();
    assert_eq!(fs::read(local_file(&root)).unwrap(), bytes);
}

fn registry() -> WorkspaceRegistry {
    WorkspaceRegistry::new(
        EngineShared::new(SharedOptions::new(sendrook_test_support::memory_stores())).unwrap(),
    )
}

/// Workspace at `<dir>/ws` (closed again) whose `local.yaml` has a `main` window,
/// a secondary window, an active env and an unknown field.
async fn with_two_windows(dir: &Path) -> (PathBuf, WindowLocalState, Id) {
    let (engine, root) = opened(dir).await;
    let main = tabs(&[Id::new()], 0);
    let env = Id::new();
    let mut state = LocalState {
        file_change: None,
        reload_on_change: true,
        active_env: Some(env),
        ..LocalState::default()
    };
    state.windows.insert("main".into(), main.clone());
    state
        .windows
        .insert("w-01HZZZZZZZZZZZZZZZZZZZZZZZ".into(), tabs(&[Id::new()], 0));
    state.extra.insert("x-custom".into(), "keep".into());
    engine.set_local_state(state).await.unwrap();
    drop(engine);
    (root, main, env)
}

#[tokio::test(flavor = "multi_thread")]
async fn ac29_h_fresh_session_keeps_only_main_on_next_write() {
    let dir = tempfile::tempdir().unwrap();
    let (root, main, env) = with_two_windows(dir.path()).await;

    let reg = registry();
    let engine = reg.open(&root).await.unwrap().0;
    let main2 = tabs(&[main.tabs[0].request_id, Id::new()], 1);
    engine
        .set_window_local("main", main2.clone())
        .await
        .unwrap();

    assert_eq!(window_keys(&root), ["main"]);
    let tree = local_tree(&root);
    assert_eq!(tree["x-custom"], "keep");
    assert_eq!(tree["active_env"], env.to_string());
    assert_eq!(engine.window_local("main").await.unwrap(), main2);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac29_h_windows_of_the_live_session_are_kept() {
    let dir = tempfile::tempdir().unwrap();
    let (root, main, _) = with_two_windows(dir.path()).await;

    let reg = registry();
    let engine = reg.open(&root).await.unwrap().0;
    engine
        .set_window_local("w-new", tabs(&[Id::new()], 0))
        .await
        .unwrap();
    // Another window of the same live session opens the same root.
    let same = reg.open(&root).await.unwrap().0;
    assert!(Arc::ptr_eq(&engine, &same));
    same.set_window_local("main", main).await.unwrap();
    assert_eq!(window_keys(&root), ["main", "w-new"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac29_h_remove_window_local_drops_only_that_entry() {
    let dir = tempfile::tempdir().unwrap();
    let (engine, root) = opened(dir.path()).await;
    let main = tabs(&[Id::new()], 0);
    engine.set_window_local("main", main.clone()).await.unwrap();
    engine
        .set_window_local("w-gone", tabs(&[Id::new()], 0))
        .await
        .unwrap();

    engine.remove_window_local("w-gone").await.unwrap();
    assert_eq!(window_keys(&root), ["main"]);
    assert_eq!(engine.window_local("main").await.unwrap(), main);
    assert_eq!(
        engine.window_local("w-gone").await.unwrap(),
        WindowLocalState::default()
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac29_h_removing_a_missing_key_is_a_no_op() {
    let dir = tempfile::tempdir().unwrap();
    let (engine, root) = opened(dir.path()).await;
    // Legacy content too: a no-op must not migrate or rewrite anything.
    let r1 = Id::new();
    write_local_text(
        &root,
        &format!(
            "open_tabs:\n- id: {r1}\n  pinned: true\nwindows:\n  main: {{}}\nx-custom: keep\n"
        ),
    );
    let bytes = fs::read(local_file(&root)).unwrap();
    engine.remove_window_local("w-missing").await.unwrap();
    assert_eq!(fs::read(local_file(&root)).unwrap(), bytes);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac29_h_removing_with_no_local_file_is_a_no_op() {
    let dir = tempfile::tempdir().unwrap();
    let (engine, root) = opened(dir.path()).await;
    let before = fs::read(local_file(&root)).ok();
    engine.remove_window_local("w-missing").await.unwrap();
    assert_eq!(fs::read(local_file(&root)).ok(), before);
}
