//! Local Git operations of the engine on scenario G: stage, unstage, commit, log,
//! branches, switch and diff, with their refusals.

use sendrook_model::{GitStatus, RequestEdit};

use super::support::*;

/// Scenario G with `Create order` saved at `{{baseUrl}}/v2/orders`.
async fn edited() -> G {
    let g = scenario_g().await;
    save_url(&g.engine, g.create_order, "{{baseUrl}}/v2/orders").await;
    g.status_where(|s| file(s, CREATE_ORDER).is_some()).await;
    g
}

fn staged(s: &GitStatus) -> Option<bool> {
    file(s, CREATE_ORDER).map(|f| f.staged)
}

// ---------------------------------------------------------------- AC-12

#[tokio::test(flavor = "multi_thread")]
async fn ac12_a_stage_and_unstage() {
    let g = edited().await;
    g.engine.git_stage(vec![CREATE_ORDER.into()]).await.unwrap();
    let s = g.engine.git_status().await.unwrap();
    assert_eq!(staged(&s), Some(true), "{:#?}", s.files);
    g.engine
        .git_unstage(vec![CREATE_ORDER.into()])
        .await
        .unwrap();
    let s = g.engine.git_status().await.unwrap();
    assert_eq!(staged(&s), Some(false), "{:#?}", s.files);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac12_b_commit_returns_the_commit_and_clears_the_status() {
    let g = edited().await;
    g.engine.git_stage(vec![CREATE_ORDER.into()]).await.unwrap();
    let c = g
        .engine
        .git_commit("feat: v2\n\nbody".into())
        .await
        .unwrap();
    assert_eq!(c.summary, "feat: v2");
    assert!(c.mine);
    assert_eq!(c.author, "Ada");
    let log = g.engine.git_log(1).await.unwrap();
    assert_eq!(log.len(), 1);
    assert_eq!(log[0].id, c.id);
    assert_eq!(
        git(&g.w, &["log", "-1", "--format=%B"]).trim(),
        "feat: v2\n\nbody"
    );
    let s = g.engine.git_status().await.unwrap();
    assert!(s.files.is_empty(), "{:#?}", s.files);
    assert_eq!(s.repo.unwrap().ahead, 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac12_c_empty_message_nothing_staged_identity_missing() {
    let g = edited().await;
    g.engine.git_stage(vec![CREATE_ORDER.into()]).await.unwrap();
    let head = git(&g.w, &["rev-parse", "HEAD"]);
    for blank in ["  \n", ""] {
        let (code, _) = err(g.engine.git_commit(blank.into()).await.unwrap_err());
        assert_eq!(code, "git.empty_message", "{blank:?}");
    }
    assert_eq!(
        git(&g.w, &["rev-parse", "HEAD"]),
        head,
        "no commit was made"
    );

    g.engine
        .git_unstage(vec![CREATE_ORDER.into()])
        .await
        .unwrap();
    let (code, _) = err(g.engine.git_commit("msg".into()).await.unwrap_err());
    assert_eq!(code, "git.nothing_to_commit");

    let anon = scenario_g_with(None, no_identity_env()).await;
    save_url(&anon.engine, anon.create_order, "{{baseUrl}}/v2/orders").await;
    anon.engine
        .git_stage(vec![CREATE_ORDER.into()])
        .await
        .unwrap();
    let (code, _) = err(anon.engine.git_commit("msg".into()).await.unwrap_err());
    assert_eq!(code, "git.identity_missing");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac12_d_outside_paths_no_repo_missing_program() {
    let g = edited().await;
    for bad in ["../x", "/etc/passwd"] {
        let (code, a) = err(g.engine.git_stage(vec![bad.into()]).await.unwrap_err());
        assert_eq!(code, "workspace.path_outside", "{bad}");
        assert_eq!(a.get("path").map(String::as_str), Some(bad));
        let (code, _) = err(g.engine.git_diff(bad.into(), false).await.unwrap_err());
        assert_eq!(code, "workspace.path_outside", "{bad}");
    }

    let p = plain(None).await;
    let (code, _) = err(p
        .engine
        .git_stage(vec!["sendrook.yaml".into()])
        .await
        .unwrap_err());
    assert_eq!(code, "git.not_a_repo");
    let (code, _) = err(p.engine.git_branches().await.unwrap_err());
    assert_eq!(code, "git.not_a_repo");

    let m = scenario_g_with(Some(missing_program()), git_env()).await;
    save_url(&m.engine, m.create_order, "{{baseUrl}}/v2/orders").await;
    let (code, _) = err(m
        .engine
        .git_stage(vec![CREATE_ORDER.into()])
        .await
        .unwrap_err());
    assert_eq!(code, "git.not_installed");
}

// ---------------------------------------------------------------- AC-13

#[tokio::test(flavor = "multi_thread")]
async fn ac13_a_branches_and_switch_create() {
    let g = scenario_g().await;
    let b = g.engine.git_branches().await.unwrap();
    assert_eq!(b.len(), 1, "{b:#?}");
    assert_eq!(b[0].name, "main");
    assert!(b[0].current);
    g.engine.git_switch("feature/x".into(), true).await.unwrap();
    let b = g.engine.git_branches().await.unwrap();
    assert_eq!(b.len(), 2, "{b:#?}");
    let current: Vec<&str> = b
        .iter()
        .filter(|b| b.current)
        .map(|b| b.name.as_str())
        .collect();
    assert_eq!(current, ["feature/x"]);
    assert_eq!(git(&g.w, &["branch", "--show-current"]).trim(), "feature/x");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_b_switch_back_reloads_the_tree() {
    let g = scenario_g().await;
    g.engine.git_switch("feature/x".into(), true).await.unwrap();
    save_url(&g.engine, g.list_orders, "{{baseUrl}}/v2/orders").await;
    g.engine.git_stage(vec![LIST_ORDERS.into()]).await.unwrap();
    g.engine.git_commit("feat: v2 list".into()).await.unwrap();
    let mut rx = g.engine.subscribe();
    settle(&mut rx).await;
    g.engine.git_switch("main".into(), false).await.unwrap();
    let ev = recv_where(&mut rx, BUDGET, |e| {
        node(&e.tree.nodes, g.list_orders)
            .is_some_and(|n| n.url.as_deref() == Some("{{baseUrl}}/orders"))
    })
    .await;
    assert!(
        ev.is_some(),
        "no WorkspaceEvent with the main URL within {BUDGET:?}"
    );
    let draft = g.engine.request(g.list_orders).await.unwrap();
    assert_eq!(draft.request.url, "{{baseUrl}}/orders");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_c_diff_shows_the_new_value() {
    let g = edited().await;
    let d = g.engine.git_diff(CREATE_ORDER.into(), false).await.unwrap();
    assert_eq!(d.path, CREATE_ORDER);
    assert!(!d.staged && !d.binary);
    assert!(
        d.text
            .lines()
            .any(|l| l.starts_with('+') && l.contains("{{baseUrl}}/v2/orders")),
        "{}",
        d.text
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac13_d_refused_switch_changes_nothing() {
    let g = scenario_g().await;
    g.engine.git_switch("feature/x".into(), true).await.unwrap();
    save_url(&g.engine, g.list_orders, "{{baseUrl}}/v2/orders").await;
    g.engine.git_stage(vec![LIST_ORDERS.into()]).await.unwrap();
    g.engine.git_commit("feat: v2 list".into()).await.unwrap();
    g.engine.git_switch("main".into(), false).await.unwrap();
    g.status_where(|s| s.repo.as_ref().and_then(|r| r.branch.as_deref()) == Some("main"))
        .await;
    g.engine
        .edit_request(g.list_orders, RequestEdit::Url("{{baseUrl}}/dirty".into()))
        .await
        .unwrap();
    g.engine.save_request(g.list_orders).await.unwrap();
    let before = read(&g.w, LIST_ORDERS);

    let (code, a) = err(g
        .engine
        .git_switch("feature/x".into(), false)
        .await
        .unwrap_err());
    assert_eq!(code, "git.command_failed");
    assert_eq!(a.get("step").map(String::as_str), Some("switch"));
    assert!(a.get("message").is_some_and(|m| !m.is_empty()), "{a:?}");
    assert_eq!(git(&g.w, &["branch", "--show-current"]).trim(), "main");
    assert_eq!(read(&g.w, LIST_ORDERS), before);

    let (code, a) = err(g
        .engine
        .git_switch("no/such-branch".into(), false)
        .await
        .unwrap_err());
    assert_eq!(code, "git.command_failed");
    assert_eq!(a.get("step").map(String::as_str), Some("switch"));
}
