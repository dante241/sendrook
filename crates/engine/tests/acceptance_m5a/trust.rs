//! Workspace trust: the per-machine list (AC-14), what a send does in an untrusted
//! workspace (AC-15.a–f) and the trust of recent roots (AC-23.f).

use std::fs;
use std::path::Path;
use std::time::Duration;

use sendrook_engine::{Engine, EngineShared};
use sendrook_model::{TrustDecision, TrustOrigin, TrustState, UntrustedScripts, WorkspaceTemplate};

use crate::support::*;

fn bare_engine(data: &Path) -> Engine {
    Engine::with_shared(
        EngineShared::new(team_options(
            &store(),
            data,
            sendrook_script::Limits::default(),
        ))
        .unwrap(),
    )
}

fn canonical(p: &Path) -> String {
    dunce::canonicalize(p)
        .unwrap()
        .to_string_lossy()
        .into_owned()
}

fn copy_dir(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).unwrap();
        }
    }
}

async fn state(engine: &Engine) -> TrustState {
    engine.workspace_trust().await.unwrap().state
}

#[tokio::test]
async fn ac14_a_created_workspace_is_trusted_and_listed() {
    let data = tempfile::tempdir().unwrap();
    let parent = tempfile::tempdir().unwrap();
    let dir = parent.path().join("made-here");
    let engine = bare_engine(data.path());
    engine
        .create_workspace(&dir, "made-here", WorkspaceTemplate::Empty)
        .await
        .unwrap();
    assert_eq!(state(&engine).await, TrustState::Trusted);
    let id = yaml(&dir.join("sendrook.yaml"))["id"]
        .as_str()
        .unwrap()
        .to_string();
    let list = engine.user_settings().trusted_workspaces;
    assert_eq!(list.len(), 1, "{list:?}");
    assert_eq!(list[0].id.to_string(), id);
    assert_eq!(list[0].root, canonical(&dir));
}

#[tokio::test]
async fn ac14_b_opened_clone_is_unknown() {
    let t = team().await;
    assert_eq!(state(&t.engine).await, TrustState::Unknown);
}

#[tokio::test]
async fn ac14_c_copy_of_a_trusted_workspace_is_unknown() {
    let t = trusted().await;
    let other = tempfile::tempdir().unwrap();
    let copy = other.path().join("copy");
    copy_dir(t.root(), &copy);
    t.engine.open_workspace(&copy).await.unwrap();
    assert_eq!(state(&t.engine).await, TrustState::Unknown);
}

#[tokio::test]
async fn ac14_d_trusted_flag_in_workspace_files_is_ignored() {
    let t = team().await;
    let manifest = t.root().join("sendrook.yaml");
    let mut text = fs::read_to_string(&manifest).unwrap();
    text.push_str("trusted: true\n");
    fs::write(&manifest, text).unwrap();
    let local = t.root().join(".sendrook/local.yaml");
    let mut text = fs::read_to_string(&local).unwrap_or_default();
    text.push_str("trusted: true\n");
    fs::create_dir_all(local.parent().unwrap()).unwrap();
    fs::write(&local, text).unwrap();
    let engine = t.reopen(sendrook_script::Limits::default()).await;
    assert_eq!(state(&engine).await, TrustState::Unknown);
}

#[tokio::test]
async fn ac14_e_trusting_twice_keeps_one_entry_with_a_new_time() {
    let t = team().await;
    t.trust().await;
    let first = t.engine.user_settings().trusted_workspaces;
    assert_eq!(first.len(), 1);
    tokio::time::sleep(Duration::from_millis(20)).await;
    t.trust().await;
    let second = t.engine.user_settings().trusted_workspaces;
    assert_eq!(second.len(), 1);
    assert!(second[0].trusted_unix_ms > first[0].trusted_unix_ms);
}

#[tokio::test]
async fn ac14_f_revoke_removes_the_entry() {
    let t = trusted().await;
    let after = t
        .engine
        .set_workspace_trust(TrustDecision::Revoke)
        .await
        .unwrap();
    assert_eq!(after.state, TrustState::Unknown);
    assert!(t.engine.user_settings().trusted_workspaces.is_empty());
}

#[tokio::test]
async fn ac14_g_deny_lasts_for_the_session_only() {
    let t = team().await;
    let after = t
        .engine
        .set_workspace_trust(TrustDecision::Deny)
        .await
        .unwrap();
    assert_eq!(after.state, TrustState::Denied);
    assert_eq!(state(&t.engine).await, TrustState::Denied);
    let engine = t.reopen(sendrook_script::Limits::default()).await;
    assert_eq!(state(&engine).await, TrustState::Unknown);
}

#[tokio::test]
async fn ac15_a_untrusted_send_asks_before_network() {
    let t = team().await;
    let r = t.send_mode(t.ids.echo, UntrustedScripts::Ask).await;
    let e = r.expect_err("expected trust_required");
    assert_eq!(e.code(), "workspace.trust_required");
    let args = e.args();
    let get = |k: &str| args.get(k).map(String::as_str);
    assert_eq!(get("total"), Some("16"));
    assert_eq!(get("collection"), Some("true"));
    assert_eq!(get("folders"), Some("1"));
    assert_eq!(get("requests"), Some("11"));
    assert_eq!(get("origin"), Some("git"));
    assert_eq!(get("name"), Some("team-api"));
    assert_eq!(t.server.count(), 0);
}

#[tokio::test]
async fn ac15_b_dependency_send_waits_for_trust() {
    let t = team().await;
    let r = t.send_mode(t.ids.me, UntrustedScripts::Ask).await;
    assert_eq!(err_code(r), "workspace.trust_required");
    assert_eq!(t.server.count(), 0);
}

fn assert_skipped(t: &Team, d: &Done) {
    let hit = hits_on(&t.server, "/echo").pop().expect("no /echo request");
    assert!(hit.header("x-trace").is_none());
    assert!(d.tests.is_empty());
    let w = with_code(&d.warnings, "script.skipped_untrusted");
    assert_eq!(w.len(), 1, "{:?}", d.warnings);
    assert_eq!(arg(w[0], "count"), Some("5"));
}

#[tokio::test]
async fn ac15_c_denied_sends_without_scripts() {
    let t = team().await;
    t.engine
        .set_workspace_trust(TrustDecision::Deny)
        .await
        .unwrap();
    let d = done(
        t.send_mode(t.ids.echo, UntrustedScripts::Ask)
            .await
            .unwrap(),
    );
    assert_skipped(&t, &d);
}

#[tokio::test]
async fn ac15_d_skip_mode_sends_without_scripts_and_without_asking() {
    let t = team().await;
    let d = done(
        t.send_mode(t.ids.echo, UntrustedScripts::Skip)
            .await
            .unwrap(),
    );
    assert_skipped(&t, &d);
    assert_eq!(state(&t.engine).await, TrustState::Unknown);
}

#[tokio::test]
async fn ac15_e_request_without_scripts_needs_no_trust() {
    let t = team().await;
    let d = done(
        t.send_mode(t.ids.ping, UntrustedScripts::Ask)
            .await
            .unwrap(),
    );
    assert_eq!(d.response.status, 200);
    assert!(d.warnings.is_empty(), "{:?}", d.warnings);
}

#[tokio::test]
async fn ac15_f_origin_folder_without_git() {
    let t = team_with(
        TeamOptions {
            git: false,
            ..TeamOptions::default()
        },
        |_, _| {},
    )
    .await;
    assert_eq!(
        t.engine.workspace_trust().await.unwrap().origin,
        TrustOrigin::Folder
    );
    let e = t
        .send_mode(t.ids.echo, UntrustedScripts::Ask)
        .await
        .expect_err("expected trust_required");
    assert_eq!(e.args().get("origin").map(String::as_str), Some("folder"));
}

#[cfg(unix)]
#[tokio::test]
async fn ac23_f_trusted_roots_through_symlink_untrusted_and_missing() {
    let t = trusted().await;
    let links = tempfile::tempdir().unwrap();
    let link = links.path().join("via-link");
    std::os::unix::fs::symlink(t.root(), &link).unwrap();
    let untrusted = tempfile::tempdir().unwrap();
    let roots = [
        link.to_string_lossy().into_owned(),
        untrusted.path().to_string_lossy().into_owned(),
        links.path().join("missing").to_string_lossy().into_owned(),
    ];
    assert_eq!(t.engine.trusted_roots(&roots), [true, false, false]);
}
