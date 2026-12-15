//! Merge conflicts through the engine on scenario C (and variants): merge state and
//! marks, the three request sides and their differing fields, resolving by side or by
//! field, abort, and the merge commit.

use std::collections::BTreeMap;

use sendrook_model::{
    GitConflictField, GitFileState, GitMark, GitMerge, GitResolution, GitSide, GitSyncKind, Id,
    KeyValue, RequestEdit,
};

use super::support::*;

const IDEM: &str = "headers.Idempotency-Key";
const TIMEOUT: &str = "settings.timeout";

async fn conflicted() -> G {
    let g = scenario_g().await;
    scenario_c(&g).await;
    g
}

fn field(key: &str, ours: Option<&str>, theirs: Option<&str>) -> GitConflictField {
    GitConflictField {
        key: key.into(),
        ours: ours.map(Into::into),
        theirs: theirs.map(Into::into),
    }
}

fn keep(pairs: &[(&str, GitSide)]) -> GitResolution {
    GitResolution::Fields {
        keep: pairs
            .iter()
            .map(|(k, s)| ((*k).to_owned(), *s))
            .collect::<BTreeMap<_, _>>(),
    }
}

fn unmerged(g: &G) -> String {
    git(&g.w, &["diff", "--name-only", "--diff-filter=U"])
        .trim()
        .to_owned()
}

fn merging(s: &sendrook_model::GitStatus) -> Option<GitMerge> {
    s.repo.as_ref().and_then(|r| r.merging.clone())
}

/// `W` commits `rel` as changed by `edit` through the engine (stage + commit) and pulls.
async fn commit_and_pull(g: &G, rel: &str, message: &str) {
    g.engine.git_stage(vec![rel.into()]).await.unwrap();
    g.engine.git_commit(message.into()).await.unwrap();
    g.engine
        .git_sync(GitSyncKind::Pull, Id::new())
        .await
        .unwrap_or_else(|e| panic!("pull into a conflict: {} {:?}", e.code(), e.args()));
    assert_eq!(unmerged(g), rel);
}

// ---------------------------------------------------------------- AC-16

#[tokio::test(flavor = "multi_thread")]
async fn ac16_a_merge_state_and_conflicted_marks() {
    let g = conflicted().await;
    let s = g.status_where(|s| merging(s).is_some()).await;
    assert_eq!(
        merging(&s),
        Some(GitMerge {
            theirs: "origin/main".into(),
            remote: Some("origin".into()),
            commits: 1,
        })
    );
    let f = file(&s, CREATE_ORDER).expect("conflicted file");
    assert_eq!(
        (&f.state, f.staged, f.unstaged),
        (&GitFileState::Conflicted, false, true)
    );
    assert_eq!(mark(&s, g.create_order), Some(GitMark::Conflicted));
    assert_eq!(mark(&s, g.shop), Some(GitMark::Conflicted));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac16_b_conflict_has_the_three_request_sides() {
    let g = conflicted().await;
    let c = g.engine.git_conflict(CREATE_ORDER.into()).await.unwrap();
    assert_eq!(c.path, CREATE_ORDER);
    assert_eq!(c.item, Some(g.create_order));
    let url = |r: &Option<sendrook_model::Request>| r.as_ref().map(|r| r.url.clone());
    assert_eq!(url(&c.base).as_deref(), Some("{{baseUrl}}/orders"));
    assert_eq!(url(&c.ours).as_deref(), Some("{{baseUrl}}/v2/orders"));
    assert_eq!(url(&c.theirs).as_deref(), Some("{{baseUrl}}/orders/new"));
    assert_eq!(c.theirs.as_ref().unwrap().settings.timeout_ms, Some(5000));
    assert!(
        c.ours
            .as_ref()
            .unwrap()
            .headers
            .iter()
            .any(|h| h.key == "Idempotency-Key")
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac16_c_fields_in_order_with_display_values() {
    let g = conflicted().await;
    let c = g.engine.git_conflict(CREATE_ORDER.into()).await.unwrap();
    assert_eq!(
        c.fields,
        vec![
            field(
                "url",
                Some("{{baseUrl}}/v2/orders"),
                Some("{{baseUrl}}/orders/new")
            ),
            field(TIMEOUT, None, Some("5000")),
            field(IDEM, Some("{{$uuid}}"), None),
        ]
    );
    let ours = c.ours_text.expect("ours_text");
    let theirs = c.theirs_text.expect("theirs_text");
    assert!(
        ours.contains("{{baseUrl}}/v2/orders") && !ours.contains("<<<<<<<"),
        "{ours}"
    );
    assert!(
        theirs.contains("{{baseUrl}}/orders/new") && !theirs.contains("<<<<<<<"),
        "{theirs}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn ac16_d_clean_path_and_non_request_conflict() {
    let g = conflicted().await;
    let (code, a) = err(g.engine.git_conflict(LIST_ORDERS.into()).await.unwrap_err());
    assert_eq!(code, "git.not_conflicted");
    assert_eq!(a, args(&[("path", LIST_ORDERS)]));

    let g = scenario_g().await;
    g.teammate("sendrook.yaml", "teammate manifest", |t| {
        format!("{t}# theirs\n")
    });
    let mine = read(&g.w, "sendrook.yaml");
    write(&g.w, "sendrook.yaml", &format!("{mine}# mine\n"));
    commit_and_pull(&g, "sendrook.yaml", "my manifest").await;
    let c = g.engine.git_conflict("sendrook.yaml".into()).await.unwrap();
    assert_eq!((c.ours, c.theirs, c.base), (None, None, None));
    assert!(c.fields.is_empty(), "{:?}", c.fields);
    assert!(c.ours_text.expect("ours_text").contains("# mine"));
    assert!(c.theirs_text.expect("theirs_text").contains("# theirs"));
}

#[tokio::test(flavor = "multi_thread")]
async fn ac16_e_enabled_only_and_duplicate_header_names() {
    let g = scenario_g().await;
    let id = g.create_order;
    let base = vec![
        KeyValue::new("X-Mode", "on"),
        KeyValue::new("X-Dup", "1"),
        KeyValue::new("X-Dup", "2"),
    ];
    g.engine
        .edit_request(id, RequestEdit::Headers(base.clone()))
        .await
        .unwrap();
    g.engine.save_request(id).await.unwrap();
    g.engine.git_stage(vec![CREATE_ORDER.into()]).await.unwrap();
    g.engine.git_commit("headers".into()).await.unwrap();
    g.engine
        .git_sync(GitSyncKind::Push, Id::new())
        .await
        .unwrap();

    // The teammate edits through an engine of its own on its clone.
    git(&g.t, &["pull", "-q", "--no-rebase"]);
    let mate = engine_with(None, git_env());
    mate.open_workspace(&g.t).await.unwrap();
    let off = KeyValue {
        enabled: false,
        ..KeyValue::new("X-Mode", "on")
    };
    let theirs = vec![
        off.clone(),
        KeyValue::new("X-Dup", "1"),
        KeyValue::new("X-Dup", "3"),
    ];
    mate.edit_request(id, RequestEdit::Headers(theirs))
        .await
        .unwrap();
    mate.save_request(id).await.unwrap();
    git(&g.t, &["commit", "-q", "-am", "teammate headers"]);
    git(&g.t, &["push", "-q"]);

    let ours = vec![
        KeyValue::new("X-Mode", "on"),
        KeyValue::new("X-Dup", "1"),
        KeyValue::new("X-Dup", "2w"),
    ];
    g.engine
        .edit_request(id, RequestEdit::Headers(ours))
        .await
        .unwrap();
    g.engine.save_request(id).await.unwrap();
    commit_and_pull(&g, CREATE_ORDER, "my headers").await;

    let c = g.engine.git_conflict(CREATE_ORDER.into()).await.unwrap();
    let off_json = serde_json::to_string(&off).unwrap();
    assert_eq!(
        c.fields,
        vec![
            field("headers.X-Mode", Some("on"), Some(&off_json)),
            field("headers.X-Dup#2", Some("2w"), Some("3")),
        ]
    );
}

// ---------------------------------------------------------------- AC-17

#[tokio::test(flavor = "multi_thread")]
async fn ac17_a_fields_resolution_writes_the_merged_request() {
    let g = conflicted().await;
    g.engine
        .git_resolve(
            CREATE_ORDER.into(),
            keep(&[
                ("url", GitSide::Ours),
                (TIMEOUT, GitSide::Theirs),
                (IDEM, GitSide::Ours),
            ]),
        )
        .await
        .unwrap();
    let text = read(&g.w, CREATE_ORDER);
    assert!(
        !text.contains("<<<<<<<") && !text.contains(">>>>>>>"),
        "{text}"
    );
    assert!(text.ends_with('\n') && !text.contains('\r'), "{text:?}");
    assert_eq!(unmerged(&g), "");
    let s = g
        .status_where(|s| file(s, CREATE_ORDER).is_some_and(|f| f.staged))
        .await;
    let f = file(&s, CREATE_ORDER).unwrap();
    assert_ne!(f.state, GitFileState::Conflicted);
    assert!(!f.unstaged, "{f:?}");

    let r = eventually(BUDGET, || async {
        let d = g.engine.request(g.create_order).await.ok()?;
        (d.request.settings.timeout_ms == Some(5000)).then_some(d.request)
    })
    .await
    .expect("the tree did not reload the merged request");
    assert_eq!(r.url, "{{baseUrl}}/v2/orders");
    assert!(
        r.headers
            .iter()
            .any(|h| h.key == "Idempotency-Key" && h.value == "{{$uuid}}" && h.enabled),
        "{:?}",
        r.headers
    );
    // The file is the deterministic write of that request: saving it again keeps it.
    g.engine.save_request(g.create_order).await.unwrap();
    assert_eq!(read(&g.w, CREATE_ORDER), text);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac17_b_whole_side_resolution_takes_its_stage() {
    let g = conflicted().await;
    let stage3 = git(&g.w, &["show", &format!(":3:{CREATE_ORDER}")]);
    g.engine
        .git_resolve(CREATE_ORDER.into(), GitResolution::Theirs)
        .await
        .unwrap();
    assert_eq!(read(&g.w, CREATE_ORDER), stage3);
    assert_eq!(unmerged(&g), "");
    let s = g
        .status_where(|s| file(s, CREATE_ORDER).is_some_and(|f| f.staged))
        .await;
    assert_ne!(
        file(&s, CREATE_ORDER).unwrap().state,
        GitFileState::Conflicted
    );

    let g = conflicted().await;
    let stage2 = git(&g.w, &["show", &format!(":2:{CREATE_ORDER}")]);
    g.engine
        .git_resolve(CREATE_ORDER.into(), GitResolution::Ours)
        .await
        .unwrap();
    assert_eq!(read(&g.w, CREATE_ORDER), stage2);
    assert_eq!(unmerged(&g), "");
    let staged = git(&g.w, &["ls-files", "--stage", CREATE_ORDER]);
    assert!(staged.contains(" 0\t"), "resolved at stage 0: {staged}");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac17_c_choosing_the_deleted_side_removes_the_file() {
    let g = scenario_g().await;
    git(&g.t, &["rm", "-q", DELETE_ORDER]);
    git(&g.t, &["commit", "-q", "-m", "drop delete order"]);
    git(&g.t, &["push", "-q"]);
    save_url(&g.engine, g.delete_order, "{{baseUrl}}/orders/2").await;
    commit_and_pull(&g, DELETE_ORDER, "edit delete order").await;
    g.engine
        .git_resolve(DELETE_ORDER.into(), GitResolution::Theirs)
        .await
        .unwrap();
    assert!(!g.w.join(DELETE_ORDER).exists());
    assert_eq!(git(&g.w, &["ls-files", DELETE_ORDER]).trim(), "");
    assert_eq!(unmerged(&g), "");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac17_d_merge_commit_ends_the_merge() {
    let g = conflicted().await;
    g.engine
        .git_resolve(CREATE_ORDER.into(), GitResolution::Theirs)
        .await
        .unwrap();
    g.engine.git_commit("merge".into()).await.unwrap();
    let s = g.engine.git_status().await.unwrap();
    assert_eq!(merging(&s), None);
    assert_eq!(git(&g.w, &["log", "-1", "--format=%s"]).trim(), "merge");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac17_e_missing_field_choice_is_resolve_incomplete() {
    let g = conflicted().await;
    let before = read(&g.w, CREATE_ORDER);
    let (code, a) = err(g
        .engine
        .git_resolve(
            CREATE_ORDER.into(),
            keep(&[
                ("url", GitSide::Ours),
                (IDEM, GitSide::Ours),
                ("bogus", GitSide::Theirs),
            ]),
        )
        .await
        .unwrap_err());
    assert_eq!(code, "git.resolve_incomplete");
    assert_eq!(a, args(&[("missing", "1")]));
    assert_eq!(read(&g.w, CREATE_ORDER), before);
    assert_eq!(unmerged(&g), CREATE_ORDER);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac17_f_merge_abort_restores_the_pre_pull_file() {
    let g = conflicted().await;
    let head = git(&g.w, &["show", &format!("HEAD:{CREATE_ORDER}")]);
    let mut rx = g.engine.subscribe();
    settle(&mut rx).await;
    g.engine.git_merge_abort().await.unwrap();
    assert_eq!(read(&g.w, CREATE_ORDER), head);
    let s = g.status_where(|s| merging(s).is_none()).await;
    assert!(s.files.is_empty(), "{:#?}", s.files);
    let ev = recv_where(&mut rx, WAIT, |e| {
        node(&e.tree.nodes, g.create_order).is_some()
    })
    .await;
    assert!(ev.is_some(), "no tree reload after the abort");
    let d = g.engine.request(g.create_order).await.unwrap();
    assert_eq!(d.request.url, "{{baseUrl}}/v2/orders");
    assert_eq!(d.request.settings.timeout_ms, None);
}

#[tokio::test(flavor = "multi_thread")]
async fn ac17_g_ours_then_empty_message_commits_the_merge() {
    let g = conflicted().await;
    g.engine
        .git_resolve(CREATE_ORDER.into(), GitResolution::Ours)
        .await
        .unwrap();
    let s = g
        .status_where(|s| s.files.is_empty() && merging(s).is_some())
        .await;
    assert!(s.items.is_empty(), "{:#?}", s.items);
    g.engine.git_commit(String::new()).await.unwrap();
    let s = g.engine.git_status().await.unwrap();
    assert_eq!(merging(&s), None);
    assert_eq!(s.repo.as_ref().unwrap().behind, 0);
    let parents = git(&g.w, &["log", "-1", "--format=%P"]);
    assert_eq!(
        parents.split_whitespace().count(),
        2,
        "a merge commit: {parents}"
    );

    let (code, _) = err(g.engine.git_commit(String::new()).await.unwrap_err());
    assert_eq!(code, "git.empty_message", "outside a merge");
}

#[tokio::test(flavor = "multi_thread")]
async fn ac17_g_typed_message_is_used_for_the_merge_commit() {
    let g = conflicted().await;
    g.engine
        .git_resolve(CREATE_ORDER.into(), GitResolution::Ours)
        .await
        .unwrap();
    g.engine
        .git_commit("merge: keep mine".into())
        .await
        .unwrap();
    assert_eq!(
        git(&g.w, &["log", "-1", "--format=%s"]).trim(),
        "merge: keep mine"
    );
    let s = g.engine.git_status().await.unwrap();
    assert_eq!(merging(&s), None);
}
