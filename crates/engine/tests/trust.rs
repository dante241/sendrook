//! Workspace trust: entries in the user settings matched by workspace id and canonical
//! root, the session-only deny, census and origin, trust dropped by an import bringing
//! scripts, and the trust of recent roots.
//! Clause map: AC-14.a `ac_14_a_*`; AC-14.b `ac_14_b_*`; AC-14.c `ac_14_c_*`;
//! AC-14.d `ac_14_d_*`; AC-14.e `ac_14_e_*`; AC-14.f `ac_14_f_*`; AC-14.g `ac_14_g_*`;
//! AC-14.h `ac_14_h_*`; AC-15.f `ac_15_f_*`; AC-23.f `ac_23_f_*`.

use crate::trust_support;

use std::fs;
use std::time::Duration;

use sendrook_engine::CreateOptions;
use sendrook_model::{ScriptCensus, TrustDecision, TrustOrigin, TrustState, WorkspaceTemplate};
use trust_support::*;

#[tokio::test]
async fn ac_14_a_create_trusts_by_id_and_canonical_root() {
    let tmp = tempfile::tempdir().unwrap();
    let settings = tmp.path().join("settings.yaml");
    let e = engine(&settings);
    let (a, b) = (tmp.path().join("a"), tmp.path().join("b"));
    e.create_workspace(&a, "A", WorkspaceTemplate::Empty)
        .await
        .unwrap();
    assert_eq!(state(&e).await, TrustState::Trusted);
    e.create_workspace_with(&b, "B", WorkspaceTemplate::Empty, CreateOptions::default())
        .await
        .unwrap();
    assert_eq!(state(&e).await, TrustState::Trusted);
    for dir in [&a, &b] {
        let (id, root) = (ws_id(dir), canonical(dir));
        assert!(
            trusted(&e).iter().any(|t| t.id == id && t.root == root),
            "{:?}",
            trusted(&e)
        );
        assert!(
            trusted_on_disk(&settings)
                .iter()
                .any(|t| t.id == id && t.root == root)
        );
    }
}

#[test]
fn ac_14_a_create_blocking_trusts() {
    let tmp = tempfile::tempdir().unwrap();
    let e = engine(&tmp.path().join("settings.yaml"));
    let dir = tmp.path().join("cli");
    e.create_workspace_blocking(&dir, "Cli").unwrap();
    let (id, root) = (ws_id(&dir), canonical(&dir));
    assert!(
        trusted(&e).iter().any(|t| t.id == id && t.root == root),
        "{:?}",
        trusted(&e)
    );
}

#[tokio::test]
async fn ac_14_b_open_without_entry_is_unknown() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = save(&tmp.path().join("team-api"), &scripted("team-api"));
    let e = engine(&tmp.path().join("settings.yaml"));
    e.open_workspace(&dir).await.unwrap();
    assert_eq!(state(&e).await, TrustState::Unknown);
}

#[tokio::test]
async fn ac_14_c_copy_or_move_of_trusted_is_unknown() {
    let tmp = tempfile::tempdir().unwrap();
    let e = engine(&tmp.path().join("settings.yaml"));
    let dir = tmp.path().join("orig");
    e.create_workspace(&dir, "Orig", WorkspaceTemplate::Empty)
        .await
        .unwrap();
    let copy = tmp.path().join("copy");
    copy_dir(&dir, &copy);
    e.open_workspace(&copy).await.unwrap();
    assert_eq!(state(&e).await, TrustState::Unknown);
    let moved = tmp.path().join("moved");
    fs::rename(&dir, &moved).unwrap();
    e.open_workspace(&moved).await.unwrap();
    assert_eq!(state(&e).await, TrustState::Unknown);
}

#[tokio::test]
async fn ac_14_d_trust_keys_in_workspace_files_are_ignored() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = save(&tmp.path().join("team-api"), &scripted("team-api"));
    fs::create_dir_all(dir.join(".sendrook")).unwrap();
    fs::write(
        dir.join(".sendrook/local.yaml"),
        "trusted: true\ntrust: true\n",
    )
    .unwrap();
    let manifest = dir.join("sendrook.yaml");
    let text = fs::read_to_string(&manifest).unwrap();
    fs::write(&manifest, format!("{text}trusted: true\n")).unwrap();
    let e = engine(&tmp.path().join("settings.yaml"));
    e.open_workspace(&dir).await.unwrap();
    assert_eq!(state(&e).await, TrustState::Unknown);
}

#[tokio::test]
async fn ac_14_e_trust_writes_one_entry_and_refreshes_time() {
    let tmp = tempfile::tempdir().unwrap();
    let settings = tmp.path().join("settings.yaml");
    let dir = save(&tmp.path().join("w"), &scripted("w"));
    let e = engine(&settings);
    e.open_workspace(&dir).await.unwrap();
    let t = e.set_workspace_trust(TrustDecision::Trust).await.unwrap();
    assert_eq!(t.state, TrustState::Trusted);
    let first = trusted_on_disk(&settings);
    assert_eq!(first.len(), 1, "{first:?}");
    assert_eq!(
        (first[0].id, first[0].root.clone()),
        (ws_id(&dir), canonical(&dir))
    );
    tokio::time::sleep(Duration::from_millis(20)).await;
    e.set_workspace_trust(TrustDecision::Trust).await.unwrap();
    let again = trusted_on_disk(&settings);
    assert_eq!(again.len(), 1, "{again:?}");
    assert!(
        again[0].trusted_unix_ms > first[0].trusted_unix_ms,
        "{first:?} {again:?}"
    );
}

#[tokio::test]
async fn ac_14_f_revoke_removes_entry() {
    let tmp = tempfile::tempdir().unwrap();
    let settings = tmp.path().join("settings.yaml");
    let e = engine(&settings);
    e.create_workspace(&tmp.path().join("w"), "W", WorkspaceTemplate::Empty)
        .await
        .unwrap();
    let t = e.set_workspace_trust(TrustDecision::Revoke).await.unwrap();
    assert_eq!(t.state, TrustState::Unknown);
    assert_eq!(state(&e).await, TrustState::Unknown);
    assert!(trusted(&e).is_empty() && trusted_on_disk(&settings).is_empty());
}

#[tokio::test]
async fn ac_14_g_deny_lasts_for_the_engine_only() {
    let tmp = tempfile::tempdir().unwrap();
    let settings = tmp.path().join("settings.yaml");
    let dir = save(&tmp.path().join("w"), &scripted("w"));
    let e = engine(&settings);
    e.open_workspace(&dir).await.unwrap();
    let t = e.set_workspace_trust(TrustDecision::Deny).await.unwrap();
    assert_eq!(t.state, TrustState::Denied);
    assert_eq!(state(&e).await, TrustState::Denied);
    drop(e);
    let fresh = engine(&settings);
    fresh.open_workspace(&dir).await.unwrap();
    assert_eq!(state(&fresh).await, TrustState::Unknown);
}

#[tokio::test]
async fn ac_14_h_import_with_scripts_drops_trust() {
    let tmp = tempfile::tempdir().unwrap();
    let settings = tmp.path().join("settings.yaml");
    let e = engine(&settings);
    let dir = tmp.path().join("w");
    e.create_workspace(&dir, "W", WorkspaceTemplate::Empty)
        .await
        .unwrap();
    commit(
        &e,
        e.import_preview_text(no_script_postman()).await.unwrap(),
    )
    .await;
    assert_eq!(state(&e).await, TrustState::Trusted);
    commit(
        &e,
        e.import_preview_paths(vec![old_postman()]).await.unwrap(),
    )
    .await;
    assert_eq!(state(&e).await, TrustState::Unknown);
    let id = ws_id(&dir);
    assert!(!trusted(&e).iter().any(|t| t.id == id), "{:?}", trusted(&e));
    assert!(!trusted_on_disk(&settings).iter().any(|t| t.id == id));
}

#[tokio::test]
async fn ac_15_f_origin_and_census() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = save(&tmp.path().join("w"), &scripted("w"));
    let e = engine(&tmp.path().join("settings.yaml"));
    e.open_workspace(&dir).await.unwrap();
    let t = e.workspace_trust().await.unwrap();
    assert_eq!(t.origin, TrustOrigin::Folder);
    let census = ScriptCensus {
        total: 4,
        collection: true,
        folders: 1,
        requests: 1,
        commands: 0,
    };
    assert_eq!(t.census, census);
    fs::create_dir_all(dir.join(".git")).unwrap();
    e.open_workspace(&dir).await.unwrap();
    assert_eq!(e.workspace_trust().await.unwrap().origin, TrustOrigin::Git);
}

#[cfg(unix)]
#[tokio::test]
async fn ac_23_f_trusted_roots_canonical() {
    let tmp = tempfile::tempdir().unwrap();
    let e = engine(&tmp.path().join("settings.yaml"));
    let dir = tmp.path().join("trusted");
    e.create_workspace(&dir, "T", WorkspaceTemplate::Empty)
        .await
        .unwrap();
    let link = tmp.path().join("link");
    std::os::unix::fs::symlink(&dir, &link).unwrap();
    let other = save(&tmp.path().join("other"), &scripted("other"));
    let roots = [link, other, tmp.path().join("missing")].map(|p| p.to_string_lossy().into_owned());
    assert_eq!(e.trusted_roots(&roots), vec![true, false, false]);
}

#[cfg(unix)]
#[tokio::test]
async fn ac_14_h_import_whose_untrust_fails_writes_nothing() {
    use std::os::unix::fs::PermissionsExt;
    let tmp = tempfile::tempdir().unwrap();
    let config = tmp.path().join("config");
    fs::create_dir_all(&config).unwrap();
    let settings = config.join("settings.yaml");
    let e = engine(&settings);
    let dir = tmp.path().join("w");
    e.create_workspace(&dir, "W", WorkspaceTemplate::Empty)
        .await
        .unwrap();
    let before = tree(&dir);
    let batch = e.import_preview_paths(vec![old_postman()]).await.unwrap();
    let keys = (batch.sources.iter())
        .flat_map(|s| s.items.iter().map(|i| i.key.clone()))
        .collect();
    let rev = e.environments().await.unwrap().revision;
    let lock = |mode| fs::set_permissions(&config, fs::Permissions::from_mode(mode)).unwrap();
    lock(0o555);
    let result = e
        .import_commit(batch.id, sendrook_model::ParentRef::Workspace, keys, rev)
        .await;
    lock(0o755);
    assert!(result.is_err(), "the settings write failed: {result:?}");
    assert_eq!(tree(&dir), before, "the import wrote workspace files");
}

/// Every file under `dir` with its bytes.
#[cfg(unix)]
fn tree(dir: &std::path::Path) -> Vec<(std::path::PathBuf, Vec<u8>)> {
    let mut out = vec![];
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for entry in fs::read_dir(&d).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
            } else {
                out.push((path.clone(), fs::read(&path).unwrap()));
            }
        }
    }
    out.sort();
    out
}
