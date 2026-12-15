//! `Engine::git_status` / `subscribe_git` / `git_init` on scenarios G and C: marks of
//! sidebar nodes, refresh after changes inside and outside the app, the loader and
//! watcher over conflict markers, and a new repository for a workspace.

use sendrook_model::{GitFileState, GitMark, GitStatus, Id, ParentRef};
use tokio_util::sync::CancellationToken;

use super::support::*;

fn ids(s: &GitStatus) -> Vec<Id> {
    s.items.iter().map(|m| m.id).collect()
}

/// A local server answering `200 ok` to every request; its port.
async fn ok_server() -> u16 {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        while let Ok((mut s, _)) = listener.accept().await {
            tokio::spawn(async move {
                let mut buf = vec![0u8; 4096];
                let _ = s.read(&mut buf).await;
                let _ = s
                    .write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok")
                    .await;
            });
        }
    });
    port
}

// ---------------------------------------------------------------- AC-08, AC-09

#[tokio::test(flavor = "multi_thread")]
async fn ac08_b_open_shows_our_side_of_a_conflicted_request_with_a_warning() {
    let g = scenario_g().await;
    scenario_c(&g).await;
    assert!(read(&g.w, CREATE_ORDER).contains("<<<<<<<"));
    let snap = g.engine.open_workspace(&g.w).await.unwrap();
    let warn = snap
        .warnings
        .iter()
        .find(|d| d.code == "workspace.git_conflict")
        .unwrap_or_else(|| panic!("no workspace.git_conflict in {:?}", snap.warnings));
    assert_eq!(warn.args, args(&[("path", CREATE_ORDER)]));
    let draft = g.engine.request(g.create_order).await.unwrap();
    assert_eq!(draft.request.url, "{{baseUrl}}/v2/orders");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac09_a_pull_with_markers_reloads_the_tree_with_our_side() {
    let g = scenario_g().await;
    let mut rx = g.engine.subscribe();
    scenario_c(&g).await;
    let ev = recv_where(&mut rx, BUDGET, |e| {
        node(&e.tree.nodes, g.create_order).is_some()
    })
    .await
    .expect("no WorkspaceEvent with Create order after the pull");
    let n = node(&ev.tree.nodes, g.create_order).unwrap();
    assert_eq!(n.name, "Create order");
    let draft = g.engine.request(g.create_order).await.unwrap();
    assert_eq!(draft.request.url, "{{baseUrl}}/v2/orders");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac09_b_reopen_warns_about_the_conflicted_file() {
    let g = scenario_g().await;
    scenario_c(&g).await;
    let snap = g.engine.open_workspace(&g.w).await.unwrap();
    assert!(
        snap.warnings.iter().any(
            |d| d.code == "workspace.git_conflict" && d.args == args(&[("path", CREATE_ORDER)])
        ),
        "{:?}",
        snap.warnings
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac09_c_changes_only_under_dot_git_send_no_workspace_event() {
    let g = scenario_g().await;
    let mut rx = g.engine.subscribe();
    settle(&mut rx).await;
    git(&g.w, &["commit", "-q", "--allow-empty", "-m", "x"]);
    let got = recv_where(&mut rx, QUIET, |_| true).await;
    assert!(
        got.is_none(),
        "WorkspaceEvent after a .git-only change: {got:?}"
    );
}

// ---------------------------------------------------------------- AC-10

#[tokio::test(flavor = "multi_thread")]
async fn ac10_a_saved_request_marks_it_and_its_collection() {
    let g = scenario_g().await;
    save_url(&g.engine, g.create_order, "{{baseUrl}}/v2/orders").await;
    let s = g
        .status_where(|s| mark(s, g.create_order) == Some(GitMark::Modified))
        .await;
    assert_eq!(mark(&s, g.shop), Some(GitMark::Modified));
    assert_eq!(s.files[0].path, CREATE_ORDER, "{:#?}", s.files);
    assert_eq!(s.files[0].item, Some(g.create_order));
    let mut sorted = ids(&s);
    sorted.sort_by_key(|id| id.to_string());
    assert_eq!(ids(&s), sorted, "items are sorted by id");
    assert!(s.available);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac10_b_new_request_marks_up_two_levels() {
    let g = scenario_g().await;
    let refund = request(
        &g.engine,
        ParentRef::Folder(g.admin),
        "Refund",
        "POST",
        "{{baseUrl}}/refunds",
    )
    .await;
    let s = g
        .status_where(|s| mark(s, refund) == Some(GitMark::New))
        .await;
    assert_eq!(mark(&s, g.admin), Some(GitMark::Modified), "{:#?}", s.items);
    assert_eq!(mark(&s, g.shop), Some(GitMark::Modified), "{:#?}", s.items);
    assert_eq!(mark(&s, g.create_order), None);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac10_b_new_example_marks_its_request() {
    let g = scenario_g().await;
    let port = ok_server().await;
    save_url(
        &g.engine,
        g.list_orders,
        &format!("http://127.0.0.1:{port}/orders"),
    )
    .await;
    git(&g.w, &["commit", "-q", "-am", "local url"]);
    g.status_where(|s| s.files.is_empty()).await;

    let tab = Id::new().to_string();
    let view = g
        .engine
        .send_for_tab(
            &tab,
            g.list_orders,
            Default::default(),
            CancellationToken::new(),
        )
        .await
        .unwrap_or_else(|e| panic!("send: {}", e.code()))
        .expect("send cancelled");
    g.engine
        .example_save(
            g.list_orders,
            sendrook_model::ResponseRef::Snapshot {
                id: view.snapshot_id,
            },
            "ok".into(),
            false,
        )
        .await
        .unwrap();
    let s = g
        .status_where(|s| s.files.iter().any(|f| f.path.ends_with(".example.yaml")))
        .await;
    assert_eq!(
        mark(&s, g.list_orders),
        Some(GitMark::Modified),
        "{:#?}",
        s.items
    );
    let ex = s
        .files
        .iter()
        .find(|f| f.path.ends_with(".example.yaml"))
        .unwrap();
    assert_eq!(ex.item, Some(g.list_orders));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac10_c_staged_files_stay_marked() {
    let g = scenario_g().await;
    save_url(&g.engine, g.create_order, "{{baseUrl}}/v2/orders").await;
    git(&g.w, &["add", CREATE_ORDER]);
    let s = g
        .status_where(|s| file(s, CREATE_ORDER).is_some_and(|f| f.staged))
        .await;
    assert_eq!(mark(&s, g.create_order), Some(GitMark::Modified));
    assert_eq!(mark(&s, g.shop), Some(GitMark::Modified));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac10_c_conflicted_beats_modified_and_new() {
    let g = scenario_g().await;
    scenario_c(&g).await;
    save_url(&g.engine, g.list_orders, "{{baseUrl}}/v9/orders").await;
    let refund = request(
        &g.engine,
        ParentRef::Folder(g.admin),
        "Refund",
        "POST",
        "{{baseUrl}}/refunds",
    )
    .await;
    let s = g
        .status_where(|s| mark(s, refund) == Some(GitMark::New) && mark(s, g.list_orders).is_some())
        .await;
    assert_eq!(mark(&s, g.create_order), Some(GitMark::Conflicted));
    assert_eq!(mark(&s, g.list_orders), Some(GitMark::Modified));
    assert_eq!(
        mark(&s, g.admin),
        Some(GitMark::Modified),
        "modified beats new"
    );
    assert_eq!(
        mark(&s, g.shop),
        Some(GitMark::Conflicted),
        "conflicted beats all"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac10_d_environment_manifest_and_specs_have_no_item() {
    let g = scenario_g().await;
    let rev = g.engine.environments().await.unwrap().revision;
    g.engine
        .create_environment("Dev".into(), rev)
        .await
        .unwrap();
    let manifest = read(&g.w, "sendrook.yaml");
    write(&g.w, "sendrook.yaml", &format!("{manifest}# note\n"));
    write(&g.w, "specs/orders.yaml", "openapi: 3.1.0\n");
    let s = g
        .status_where(|s| {
            file(s, "sendrook.yaml").is_some()
                && s.files.iter().any(|f| f.path.starts_with("specs/"))
                && s.files.iter().any(|f| f.path.ends_with(".env.yaml"))
        })
        .await;
    for f in &s.files {
        assert_eq!(f.item, None, "{f:?}");
    }
    assert!(s.items.is_empty(), "{:#?}", s.items);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac10_e_after_committing_everything_nothing_is_marked() {
    let g = scenario_g().await;
    save_url(&g.engine, g.create_order, "{{baseUrl}}/v2/orders").await;
    g.status_where(|s| !s.files.is_empty()).await;
    git(&g.w, &["add", "-A"]);
    git(&g.w, &["commit", "-q", "-m", "all"]);
    let s = g.status_where(|s| s.files.is_empty()).await;
    assert!(s.items.is_empty(), "{:#?}", s.items);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac10_f_no_repo_and_missing_git_program() {
    let p = plain(None).await;
    let s = p.engine.git_status().await.unwrap();
    assert_eq!(s.repo, None);
    assert!(s.files.is_empty() && s.items.is_empty(), "{s:#?}");

    let g = scenario_g_with(Some(missing_program()), git_env()).await;
    save_url(&g.engine, g.create_order, "{{baseUrl}}/v2/orders").await;
    let s = g.status_where(|s| file(s, CREATE_ORDER).is_some()).await;
    assert!(!s.available);
    let repo = s
        .repo
        .expect("status is still read without the git program");
    assert_eq!(repo.branch.as_deref(), Some("main"));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac10_g_renamed_marks_modified_deleted_marks_only_parents() {
    let g = scenario_g().await;
    let moved = "collections/shop/admin/remove-order.req.yaml";
    git(&g.w, &["mv", DELETE_ORDER, moved]);
    let s = g
        .status_where(|s| {
            file(s, moved).is_some_and(|f| f.state == GitFileState::Renamed)
                && mark(s, g.delete_order).is_some()
        })
        .await;
    assert_eq!(mark(&s, g.delete_order), Some(GitMark::Modified));
    assert_eq!(file(&s, moved).unwrap().from.as_deref(), Some(DELETE_ORDER));

    let g = scenario_g().await;
    std::fs::remove_file(g.w.join(DELETE_ORDER)).unwrap();
    let s = g
        .status_where(|s| {
            file(s, DELETE_ORDER).is_some_and(|f| f.state == GitFileState::Deleted)
                && mark(s, g.admin).is_some()
        })
        .await;
    assert_eq!(file(&s, DELETE_ORDER).unwrap().item, None);
    assert_eq!(mark(&s, g.delete_order), None);
    assert_eq!(mark(&s, g.admin), Some(GitMark::Modified));
    assert_eq!(mark(&s, g.shop), Some(GitMark::Modified));
}

// ---------------------------------------------------------------- AC-11

async fn next_status(
    rx: &mut tokio::sync::broadcast::Receiver<GitStatus>,
    what: &str,
    pred: impl FnMut(&GitStatus) -> bool,
) -> GitStatus {
    recv_where(rx, BUDGET, pred)
        .await
        .unwrap_or_else(|| panic!("no GitStatus within {BUDGET:?}: {what}"))
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_a_a_file_written_outside_the_app_is_sent() {
    let g = scenario_g().await;
    let mut rx = g.engine.subscribe_git();
    write(&g.w, "notes.md", "hello\n");
    next_status(&mut rx, "notes.md", |s| file(s, "notes.md").is_some()).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_b_save_request_is_sent() {
    let g = scenario_g().await;
    let mut rx = g.engine.subscribe_git();
    save_url(&g.engine, g.create_order, "{{baseUrl}}/v2/orders").await;
    next_status(&mut rx, "saved request", |s| {
        file(s, CREATE_ORDER).is_some()
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_c_stage_and_commit_of_the_engine_are_sent() {
    let g = scenario_g().await;
    save_url(&g.engine, g.create_order, "{{baseUrl}}/v2/orders").await;
    g.status_where(|s| file(s, CREATE_ORDER).is_some()).await;
    let mut rx = g.engine.subscribe_git();
    g.engine.git_stage(vec![CREATE_ORDER.into()]).await.unwrap();
    next_status(&mut rx, "staged", |s| {
        file(s, CREATE_ORDER).is_some_and(|f| f.staged)
    })
    .await;
    g.engine.git_commit("feat: v2".into()).await.unwrap();
    next_status(&mut rx, "committed", |s| s.files.is_empty()).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_d_a_commit_outside_the_app_is_sent() {
    let g = scenario_g().await;
    let mut rx = g.engine.subscribe_git();
    save_url(&g.engine, g.create_order, "{{baseUrl}}/v2/orders").await;
    next_status(&mut rx, "dirty", |s| !s.files.is_empty()).await;
    git(&g.w, &["commit", "-q", "-am", "outside"]);
    let s = next_status(&mut rx, "files [] after the commit", |s| s.files.is_empty()).await;
    assert!(s.items.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac11_e_unchanged_status_sends_nothing() {
    let g = scenario_g().await;
    g.engine.git_status().await.unwrap();
    let mut rx = g.engine.subscribe_git();
    settle(&mut rx).await;
    git(&g.w, &["status"]);
    let got = recv_where(&mut rx, QUIET, |_| true).await;
    assert!(got.is_none(), "GitStatus without a change: {got:?}");
}

// ---------------------------------------------------------------- AC-18

#[tokio::test(flavor = "multi_thread")]
async fn ac18_a_git_init_commits_the_workspace_with_the_injected_identity() {
    let p = plain(None).await;
    p.engine.git_init().await.unwrap();
    assert!(p.w.join(".git").exists());
    let subjects = git(&p.w, &["log", "--format=%s"]);
    assert_eq!(subjects.trim(), "Create workspace Shop");
    assert_eq!(git(&p.w, &["status", "--porcelain"]).trim(), "");
    assert!(!git(&p.w, &["branch", "--show-current"]).trim().is_empty());
    assert_eq!(git(&p.w, &["log", "-1", "--format=%an"]).trim(), "Ada");
    let tracked = git(&p.w, &["ls-files"]);
    for f in [".gitignore", "sendrook.yaml", CREATE_ORDER, DELETE_ORDER] {
        assert!(
            tracked.lines().any(|l| l == f),
            "{f} not committed: {tracked}"
        );
    }
    let s = status_where(&p.engine, |s| s.repo.is_some()).await;
    assert!(s.files.is_empty(), "{:#?}", s.files);
    assert!(s.repo.unwrap().branch.is_some());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac18_b_existing_repo_and_missing_program() {
    let g = scenario_g().await;
    let (code, a) = err(g.engine.git_init().await.unwrap_err());
    assert_eq!(code, "git.command_failed");
    assert_eq!(a.get("step").map(String::as_str), Some("init"));

    let p = plain(Some(missing_program())).await;
    let (code, _) = err(p.engine.git_init().await.unwrap_err());
    assert_eq!(code, "git.not_installed");
    assert!(!p.w.join(".git").exists());
}
