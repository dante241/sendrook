//! Fetch, pull and push of the engine on scenario G against bare remote `R` and the
//! teammate clone `T`: counts, reloads, drafts over pulled files, refusals, cancel, and
//! the edit → commit → push demo.

#[cfg(unix)]
use std::time::Instant;

use sendrook_model::{ConflictKind, GitFileState, GitMerge, GitSyncKind, Id, RequestEdit};

use super::support::*;

fn upstream_counts(s: &sendrook_model::GitStatus) -> (u32, u32) {
    let r = s.repo.as_ref().expect("repo");
    (r.ahead, r.behind)
}

fn remote_subject(g: &G) -> String {
    let dir = g.r.to_string_lossy().into_owned();
    git(&g.w, &["--git-dir", &dir, "log", "-1", "--format=%s"])
        .trim()
        .to_owned()
}

// ---------------------------------------------------------------- AC-14

#[tokio::test(flavor = "multi_thread")]
async fn ac14_a_push_sends_the_commit() {
    let g = scenario_g().await;
    save_url(&g.engine, g.create_order, "{{baseUrl}}/v2/orders").await;
    g.engine.git_stage(vec![CREATE_ORDER.into()]).await.unwrap();
    let c = g.engine.git_commit("feat: push me".into()).await.unwrap();
    g.engine
        .git_sync(GitSyncKind::Push, Id::new())
        .await
        .unwrap();
    assert_eq!(remote_subject(&g), c.summary);
    let s = g.status_where(|s| upstream_counts(s) == (0, 0)).await;
    assert!(s.files.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_b_fetch_counts_behind_and_pull_updates_the_files() {
    let g = scenario_g().await;
    g.teammate(LIST_ORDERS, "teammate list", |t| {
        set_line(&t, "url:", "url: '{{baseUrl}}/team/orders'")
    });
    let before = read(&g.w, LIST_ORDERS);
    g.engine
        .git_sync(GitSyncKind::Fetch, Id::new())
        .await
        .unwrap();
    let s = g.status_where(|s| upstream_counts(s) == (0, 1)).await;
    assert!(s.files.is_empty());
    assert_eq!(read(&g.w, LIST_ORDERS), before, "fetch left W alone");

    let mut rx = g.engine.subscribe();
    settle(&mut rx).await;
    g.engine
        .git_sync(GitSyncKind::Pull, Id::new())
        .await
        .unwrap();
    assert_eq!(read(&g.w, LIST_ORDERS), read(&g.t, LIST_ORDERS));
    let ev = recv_where(&mut rx, BUDGET, |e| {
        node(&e.tree.nodes, g.list_orders)
            .is_some_and(|n| n.url.as_deref() == Some("{{baseUrl}}/team/orders"))
    })
    .await;
    assert!(
        ev.is_some(),
        "no WorkspaceEvent after the pull within {BUDGET:?}"
    );
    g.status_where(|s| upstream_counts(s) == (0, 0)).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_c_sync_without_upstream_is_no_upstream() {
    let g = scenario_g().await;
    g.engine.git_switch("feature/x".into(), true).await.unwrap();
    for kind in [GitSyncKind::Push, GitSyncKind::Pull] {
        let (code, a) = err(g.engine.git_sync(kind, Id::new()).await.unwrap_err());
        assert_eq!(code, "git.no_upstream", "{kind:?}");
        assert_eq!(a, args(&[("branch", "feature/x")]), "{kind:?}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_d_cancel_of_an_unknown_op_is_false() {
    let g = scenario_g().await;
    assert!(!g.engine.git_cancel(Id::new()));
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn ac14_d_cancel_stops_a_hanging_fetch() {
    let g = scenario_g().await;
    let port = hanging_server();
    let url = format!("http://127.0.0.1:{port}/r.git");
    git(&g.w, &["remote", "set-url", "origin", &url]);
    let op = Id::new();
    let sync = async {
        let r = g.engine.git_sync(GitSyncKind::Fetch, op).await;
        (r, Instant::now())
    };
    let cancel = async {
        tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        (g.engine.git_cancel(op), Instant::now())
    };
    let ((result, done), (cancelled, at)) = tokio::join!(sync, cancel);
    assert!(cancelled, "git_cancel of the running op");
    let (code, _) = err(result.unwrap_err());
    assert_eq!(code, "git.cancelled");
    assert!(
        done.duration_since(at) <= CANCEL_BUDGET,
        "{:?}",
        done.duration_since(at)
    );
    assert!(!g.engine.git_cancel(op), "the op is gone once it ended");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_f_pull_into_a_conflict_is_ok_and_merging() {
    let g = scenario_g().await;
    scenario_c(&g).await;
    let s = g
        .status_where(|s| s.repo.as_ref().is_some_and(|r| r.merging.is_some()))
        .await;
    assert_eq!(
        s.repo.as_ref().unwrap().merging,
        Some(GitMerge {
            theirs: "origin/main".into(),
            remote: Some("origin".into()),
            commits: 1,
        })
    );
    assert_eq!(
        file(&s, CREATE_ORDER).map(|f| f.state),
        Some(GitFileState::Conflicted)
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac14_g_pull_blocked_by_a_dirty_tree_is_command_failed() {
    let g = scenario_g().await;
    g.teammate(CREATE_ORDER, "teammate create", |t| {
        set_line(&t, "url:", "url: '{{baseUrl}}/team/orders'")
    });
    save_url(&g.engine, g.create_order, "{{baseUrl}}/mine/orders").await;
    let before = read(&g.w, CREATE_ORDER);
    let (code, a) = err(g
        .engine
        .git_sync(GitSyncKind::Pull, Id::new())
        .await
        .unwrap_err());
    assert_eq!(code, "git.command_failed");
    assert_eq!(a.get("step").map(String::as_str), Some("pull"));
    assert!(
        a.get("message").is_some_and(|m| !m.trim().is_empty()),
        "{a:?}"
    );
    assert_eq!(read(&g.w, CREATE_ORDER), before);
}

// ---------------------------------------------------------------- AC-15

#[tokio::test(flavor = "multi_thread")]
async fn ac15_a_b_pull_over_a_draft_reports_changed_on_disk_and_keeps_it() {
    let g = scenario_g().await;
    g.engine
        .edit_request(g.create_order, RequestEdit::Url("{{baseUrl}}/draft".into()))
        .await
        .unwrap();
    g.teammate(CREATE_ORDER, "teammate create", |t| {
        set_line(&t, "url:", "url: '{{baseUrl}}/team/orders'")
    });
    let mut rx = g.engine.subscribe();
    settle(&mut rx).await;
    g.engine
        .git_sync(GitSyncKind::Pull, Id::new())
        .await
        .unwrap();
    let ev = recv_where(&mut rx, WAIT, |e| {
        e.conflicts
            .iter()
            .any(|(id, k)| *id == g.create_order && *k == ConflictKind::ChangedOnDisk)
    })
    .await;
    assert!(ev.is_some(), "no ChangedOnDisk for Create order");

    let draft = g.engine.request(g.create_order).await.unwrap();
    assert_eq!(draft.request.url, "{{baseUrl}}/draft");
    assert!(draft.dirty);
    let c = g.engine.request_conflict(g.create_order).await.unwrap();
    assert_eq!(
        c.disk.map(|r| r.url).as_deref(),
        Some("{{baseUrl}}/team/orders")
    );
}

// ---------------------------------------------------------------- AC-29

#[tokio::test(flavor = "multi_thread")]
async fn ac29_a_b_edit_commit_push_without_leaving_the_app() {
    let g = scenario_g().await;
    save_url(&g.engine, g.create_order, "{{baseUrl}}/v3/orders").await;
    let s = g.status_where(|s| mark(s, g.create_order).is_some()).await;
    assert_eq!(
        mark(&s, g.create_order),
        Some(sendrook_model::GitMark::Modified)
    );

    g.engine.git_stage(vec![CREATE_ORDER.into()]).await.unwrap();
    g.engine.git_commit("feat: v3".into()).await.unwrap();
    let s = g.engine.git_status().await.unwrap();
    assert!(s.items.is_empty(), "{:#?}", s.items);
    assert_eq!(upstream_counts(&s), (1, 0));

    g.engine
        .git_sync(GitSyncKind::Push, Id::new())
        .await
        .unwrap();
    let s = g.engine.git_status().await.unwrap();
    assert_eq!(upstream_counts(&s).0, 0);
    let dir = g.r.to_string_lossy().into_owned();
    let spec = format!("main:{CREATE_ORDER}");
    let pushed = git(&g.w, &["--git-dir", &dir, "show", &spec]);
    assert!(pushed.contains("{{baseUrl}}/v3/orders"), "{pushed}");
}
