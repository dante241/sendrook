//! Postman scripts through the engine's import: the script count of a source (AC-03.d),
//! trust after importing scripts (AC-14.h) and the end-to-end flow of an imported
//! collection (AC-27.a–c).

use std::fs;

use sendrook_model::{Id, Item, TrustDecision, TrustState, UntrustedScripts, WorkspaceTemplate};

use crate::support::*;

/// Id of request `name` as saved in the workspace folder.
fn saved_request(t: &Team, name: &str) -> Id {
    fn find(items: &[Item], name: &str) -> Option<Id> {
        items.iter().find_map(|i| match i {
            Item::Request(r) if r.name == name => Some(r.id),
            Item::Folder(f) => find(&f.items, name),
            _ => None,
        })
    }
    let opened = sendrook_workspace::open(t.root()).unwrap().workspace;
    opened
        .collections
        .iter()
        .find_map(|c| find(&c.items, name))
        .unwrap_or_else(|| panic!("no request {name}"))
}

async fn imported_team() -> (Team, Id) {
    let t = team().await;
    import_all(
        &t.engine,
        OLD_POSTMAN.as_bytes(),
        "old.postman_collection.json",
    )
    .await;
    let get = saved_request(&t, "Get");
    (t, get)
}

#[tokio::test]
async fn ac03_d_import_source_counts_script_blocks() {
    let t = team().await;
    let (_dir, path) = old_postman_file();
    let batch = t.engine.import_preview_paths(vec![path]).await.unwrap();
    assert_eq!(batch.sources.len(), 1);
    assert_eq!(batch.sources[0].scripts, 2);
}

#[tokio::test]
async fn ac14_h_importing_scripts_drops_trust_plain_import_keeps_it() {
    let data = tempfile::tempdir().unwrap();
    let parent = tempfile::tempdir().unwrap();
    let engine = sendrook_engine::Engine::with_shared(
        sendrook_engine::EngineShared::new(team_options(
            &store(),
            data.path(),
            sendrook_script::Limits::default(),
        ))
        .unwrap(),
    );

    engine
        .create_workspace(
            &parent.path().join("plain"),
            "plain",
            WorkspaceTemplate::Empty,
        )
        .await
        .unwrap();
    import_all(
        &engine,
        PLAIN_POSTMAN.as_bytes(),
        "plain.postman_collection.json",
    )
    .await;
    assert_eq!(
        engine.workspace_trust().await.unwrap().state,
        TrustState::Trusted
    );

    let dir = parent.path().join("scripted");
    engine
        .create_workspace(&dir, "scripted", WorkspaceTemplate::Empty)
        .await
        .unwrap();
    let id = yaml(&dir.join("sendrook.yaml"))["id"]
        .as_str()
        .unwrap()
        .to_string();
    import_all(
        &engine,
        OLD_POSTMAN.as_bytes(),
        "old.postman_collection.json",
    )
    .await;
    assert_eq!(
        engine.workspace_trust().await.unwrap().state,
        TrustState::Unknown
    );
    assert!(
        engine
            .user_settings()
            .trusted_workspaces
            .iter()
            .all(|w| w.id.to_string() != id)
    );
}

#[tokio::test]
async fn ac27_a_imported_scripts_ask_for_trust() {
    let (t, get) = imported_team().await;
    let r = t.send_mode(get, UntrustedScripts::Ask).await;
    assert_eq!(err_code(r), "workspace.trust_required");
    assert_eq!(t.server.count(), 0);
}

#[tokio::test]
async fn ac27_b_trusted_import_runs_its_scripts() {
    let (t, get) = imported_team().await;
    t.trust().await;
    let d = done(t.send_mode(get, UntrustedScripts::Ask).await.unwrap());
    assert_eq!(verdicts(&d.tests), pass(&["is 200"]));
    assert_eq!(
        t.dev_values().await.get("seen").map(String::as_str),
        Some("1")
    );
}

#[tokio::test]
async fn ac27_c_denied_import_skips_its_scripts() {
    let (t, get) = imported_team().await;
    t.engine
        .set_workspace_trust(TrustDecision::Deny)
        .await
        .unwrap();
    let d = done(t.send_mode(get, UntrustedScripts::Ask).await.unwrap());
    assert!(d.tests.is_empty());
    assert!(
        !with_code(&d.warnings, "script.skipped_untrusted").is_empty(),
        "{:?}",
        d.warnings
    );
    assert!(!t.dev_values().await.contains_key("seen"));
    assert!(
        !fs::read_to_string(t.root().join(".sendrook/local.yaml"))
            .unwrap_or_default()
            .contains("seen")
    );
}
