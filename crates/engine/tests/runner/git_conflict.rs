//! Merge conflicts of the open workspace: the two sides of a conflicted file with
//! the request fields they set differently, resolving the file with one side or a
//! side per field, and aborting the merge.
//! Committing while a merge is in progress is covered in `git_ops.rs`.

use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

use sendrook_engine::Engine;
use sendrook_model::{
    Example, ExampleBody, ExampleResponse, GitConflictField, GitFileState, GitItemMark, GitMark,
    GitMerge, GitResolution, GitSide, GitStatus, HttpVersion, Id, KeyValue, Request, RequestEdit,
    from_yaml, to_yaml,
};
use tokio::time::{Instant, sleep};

use crate::git_support::{G, git, git_env, scenario_c, scenario_g};

/// How long after a change on disk the engine may take to show it.
const SOON: Duration = Duration::from_secs(2);

/// Text of stage `n` (1 base, 2 ours, 3 theirs) of `path` in the index of `w`.
fn stage(w: &Path, n: u8, path: &str) -> String {
    git(w, &["show", &format!(":{n}:{path}")])
}

/// Paths of `w` git still lists as unmerged.
fn unmerged(w: &Path) -> String {
    git(w, &["diff", "--name-only", "--diff-filter=U"])
        .trim()
        .to_owned()
}

/// `git pull` in `w`, which has to stop at a conflict.
fn pull_conflict(w: &Path) {
    let out = Command::new("git")
        .args([
            "-c",
            "core.autocrlf=false",
            "pull",
            "-q",
            "--no-rebase",
            "--no-edit",
        ])
        .current_dir(w)
        .envs(git_env())
        .output()
        .unwrap();
    assert!(!out.status.success(), "the pull merged without a conflict");
}

/// Rewrites request file `rel` under `root` as `edit` changes its request.
fn rewrite(root: &Path, rel: &str, edit: impl FnOnce(&mut Request)) {
    let path = root.join(rel);
    let mut request: Request = from_yaml(&std::fs::read_to_string(&path).unwrap()).unwrap();
    edit(&mut request);
    std::fs::write(path, to_yaml(&request).unwrap()).unwrap();
}

/// `git_status()` polled until `ok` accepts it, for at most [`SOON`].
async fn status_until(engine: &Engine, what: &str, ok: impl Fn(&GitStatus) -> bool) -> GitStatus {
    let end = Instant::now() + SOON;
    loop {
        let s = engine.git_status().await.unwrap();
        if ok(&s) {
            return s;
        }
        if Instant::now() >= end {
            panic!("no status {what} within {SOON:?}; last {s:#?}");
        }
        sleep(Duration::from_millis(100)).await;
    }
}

/// The saved request of `create_order` polled until `ok` accepts it, for at most
/// [`SOON`] (the watcher has to reload the file first).
async fn request_until(g: &G, what: &str, ok: impl Fn(&Request) -> bool) -> Request {
    let end = Instant::now() + SOON;
    loop {
        let r = g.engine.request(g.create_order).await.unwrap().request;
        if ok(&r) {
            return r;
        }
        if Instant::now() >= end {
            panic!("no request {what} within {SOON:?}; last {r:#?}");
        }
        sleep(Duration::from_millis(100)).await;
    }
}

fn field(key: &str, ours: Option<&str>, theirs: Option<&str>) -> GitConflictField {
    GitConflictField {
        key: key.to_owned(),
        ours: ours.map(str::to_owned),
        theirs: theirs.map(str::to_owned),
    }
}

fn keep(pairs: &[(&str, GitSide)]) -> GitResolution {
    GitResolution::Fields {
        keep: pairs
            .iter()
            .map(|(k, side)| ((*k).to_owned(), *side))
            .collect::<BTreeMap<_, _>>(),
    }
}

fn file<'a>(s: &'a GitStatus, path: &str) -> &'a sendrook_model::GitFile {
    s.files
        .iter()
        .find(|f| f.path == path)
        .unwrap_or_else(|| panic!("{path} not in {:?}", s.files))
}

/// No file of `s` is conflicted and no node is marked conflicted.
fn no_conflict(s: &GitStatus) -> bool {
    s.files.iter().all(|f| f.state != GitFileState::Conflicted)
        && s.items.iter().all(|m| m.mark != GitMark::Conflicted)
}

#[tokio::test(flavor = "multi_thread")]
async fn status_shows_the_merge_and_the_conflicted_file_and_nodes() {
    let g = scenario_g().await;
    scenario_c(&g).await;
    let s = status_until(&g.engine, "with the conflict", |s| {
        s.files
            .iter()
            .any(|f| f.path == G::CREATE_ORDER && f.state == GitFileState::Conflicted)
    })
    .await;
    let repo = s.repo.as_ref().expect("inside a repository");
    assert_eq!(
        repo.merging,
        Some(GitMerge {
            theirs: "origin/main".into(),
            remote: Some("origin".into()),
            commits: 1,
        })
    );
    assert_eq!(file(&s, G::CREATE_ORDER).state, GitFileState::Conflicted);
    for id in [g.create_order, g.shop] {
        let m = GitItemMark {
            id,
            mark: GitMark::Conflicted,
        };
        assert!(s.items.contains(&m), "{m:?} not in {:?}", s.items);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn conflict_has_the_three_requests_the_item_and_both_texts() {
    let g = scenario_g().await;
    scenario_c(&g).await;
    let (base, ours, theirs) = (
        stage(&g.w, 1, G::CREATE_ORDER),
        stage(&g.w, 2, G::CREATE_ORDER),
        stage(&g.w, 3, G::CREATE_ORDER),
    );
    let c = g.engine.git_conflict(G::CREATE_ORDER.into()).await.unwrap();
    assert_eq!(c.path, G::CREATE_ORDER);
    assert_eq!(c.item, Some(g.create_order));
    assert_eq!(c.base, Some(from_yaml::<Request>(&base).unwrap()));
    assert_eq!(c.ours, Some(from_yaml::<Request>(&ours).unwrap()));
    assert_eq!(c.theirs, Some(from_yaml::<Request>(&theirs).unwrap()));
    assert_eq!(c.ours_text.as_deref(), Some(ours.as_str()));
    assert_eq!(c.theirs_text.as_deref(), Some(theirs.as_str()));
}

#[tokio::test(flavor = "multi_thread")]
async fn conflict_lists_the_differing_fields_in_order() {
    let g = scenario_g().await;
    scenario_c(&g).await;
    let c = g.engine.git_conflict(G::CREATE_ORDER.into()).await.unwrap();
    assert_eq!(
        c.fields,
        vec![
            field(
                "url",
                Some("{{baseUrl}}/v2/orders"),
                Some("{{baseUrl}}/orders/new"),
            ),
            field("settings.timeout", None, Some("5000")),
            field("headers.Idempotency-Key", Some("{{$uuid}}"), None),
        ]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn conflict_of_a_path_without_conflict_is_refused() {
    let g = scenario_g().await;
    scenario_c(&g).await;
    let path = "collections/shop/list-orders.req.yaml";
    let e = g.engine.git_conflict(path.into()).await.unwrap_err();
    assert_eq!(e.code(), "git.not_conflicted", "{e:?}");
    assert_eq!(e.args().get("path").map(String::as_str), Some(path));
}

#[tokio::test(flavor = "multi_thread")]
async fn conflict_of_a_file_that_is_no_request_has_only_the_texts() {
    let g = scenario_g().await;
    let rel = "sendrook.yaml";
    let append = |root: &Path, line: &str| {
        let path = root.join(rel);
        let mut text = std::fs::read_to_string(&path).unwrap();
        text.push_str(line);
        std::fs::write(path, text).unwrap();
    };
    append(&g.t, "# theirs\n");
    git(&g.t, &["commit", "-q", "-am", "theirs"]);
    git(&g.t, &["push", "-q"]);
    append(&g.w, "# ours\n");
    git(&g.w, &["commit", "-q", "-am", "ours"]);
    pull_conflict(&g.w);
    assert_eq!(unmerged(&g.w), rel);
    let (ours, theirs) = (stage(&g.w, 2, rel), stage(&g.w, 3, rel));

    let c = g.engine.git_conflict(rel.into()).await.unwrap();
    assert_eq!(c.path, rel);
    assert_eq!(c.ours, None);
    assert_eq!(c.theirs, None);
    assert_eq!(c.fields, vec![]);
    assert_eq!(c.ours_text.as_deref(), Some(ours.as_str()));
    assert_eq!(c.theirs_text.as_deref(), Some(theirs.as_str()));
}

#[tokio::test(flavor = "multi_thread")]
async fn header_fields_compare_whole_entries_by_name_and_position() {
    let g = scenario_g().await;
    let accept = KeyValue::new("Accept", "application/json");
    let mut accept_off = accept.clone();
    accept_off.enabled = false;
    let theirs_headers = vec![
        accept_off.clone(),
        KeyValue::new("X-Trace", "a"),
        KeyValue::new("X-Trace", "c"),
    ];
    rewrite(&g.t, G::CREATE_ORDER, |r| r.headers = theirs_headers);
    git(&g.t, &["commit", "-q", "-am", "theirs headers"]);
    git(&g.t, &["push", "-q"]);
    g.engine
        .edit_request(
            g.create_order,
            RequestEdit::Headers(vec![
                accept,
                KeyValue::new("X-Trace", "a"),
                KeyValue::new("X-Trace", "b"),
            ]),
        )
        .await
        .unwrap();
    g.engine.save_request(g.create_order).await.unwrap();
    git(&g.w, &["commit", "-q", "-am", "ours headers"]);
    pull_conflict(&g.w);
    assert_eq!(unmerged(&g.w), G::CREATE_ORDER);

    let c = g.engine.git_conflict(G::CREATE_ORDER.into()).await.unwrap();
    let off = serde_json::to_string(&accept_off).unwrap();
    assert_eq!(
        c.fields,
        vec![
            field("headers.Accept", Some("application/json"), Some(&off)),
            field("headers.X-Trace#2", Some("b"), Some("c")),
        ]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn resolve_by_fields_writes_the_merged_request_and_stages_it() {
    let g = scenario_g().await;
    scenario_c(&g).await;
    let mut expected: Request = from_yaml(&stage(&g.w, 2, G::CREATE_ORDER)).unwrap();
    expected.settings.timeout_ms = Some(5000);

    g.engine
        .git_resolve(
            G::CREATE_ORDER.into(),
            keep(&[
                ("url", GitSide::Ours),
                ("settings.timeout", GitSide::Theirs),
                ("headers.Idempotency-Key", GitSide::Ours),
            ]),
        )
        .await
        .unwrap();

    let text = std::fs::read_to_string(g.w.join(G::CREATE_ORDER)).unwrap();
    assert!(!text.contains("<<<<<<<"), "markers left in {text}");
    assert!(!text.contains(">>>>>>>"), "markers left in {text}");
    let written: Request = from_yaml(&text).unwrap();
    assert_eq!(written, expected);
    assert_eq!(to_yaml(&written).unwrap(), text, "not deterministic YAML");
    assert_eq!(unmerged(&g.w), "");

    let s = status_until(&g.engine, "without the conflict", |s| {
        no_conflict(s) && s.files.iter().any(|f| f.path == G::CREATE_ORDER)
    })
    .await;
    assert!(file(&s, G::CREATE_ORDER).staged, "{:?}", s.files);

    let r = request_until(&g, "with the merged values", |r| {
        r.settings.timeout_ms == Some(5000)
    })
    .await;
    assert_eq!(r.url, "{{baseUrl}}/v2/orders");
    assert_eq!(
        r.headers,
        vec![KeyValue::new("Idempotency-Key", "{{$uuid}}")]
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn resolve_with_theirs_takes_stage_three_and_stages_it() {
    let g = scenario_g().await;
    scenario_c(&g).await;
    let theirs = stage(&g.w, 3, G::CREATE_ORDER);
    g.engine
        .git_resolve(G::CREATE_ORDER.into(), GitResolution::Theirs)
        .await
        .unwrap();
    assert_eq!(
        std::fs::read_to_string(g.w.join(G::CREATE_ORDER)).unwrap(),
        theirs
    );
    assert_eq!(unmerged(&g.w), "");
    let s = status_until(&g.engine, "without the conflict", |s| {
        no_conflict(s) && s.files.iter().any(|f| f.path == G::CREATE_ORDER)
    })
    .await;
    assert!(file(&s, G::CREATE_ORDER).staged, "{:?}", s.files);
}

#[tokio::test(flavor = "multi_thread")]
async fn resolve_with_ours_takes_stage_two_and_stages_it() {
    let g = scenario_g().await;
    scenario_c(&g).await;
    let ours = stage(&g.w, 2, G::CREATE_ORDER);
    g.engine
        .git_resolve(G::CREATE_ORDER.into(), GitResolution::Ours)
        .await
        .unwrap();
    assert_eq!(
        std::fs::read_to_string(g.w.join(G::CREATE_ORDER)).unwrap(),
        ours
    );
    assert_eq!(unmerged(&g.w), "");
    // Stage 2 is HEAD: nothing is left to commit, but the merge is still in progress.
    let s = status_until(&g.engine, "without changed files", |s| s.files.is_empty()).await;
    assert!(
        s.repo.as_ref().is_some_and(|r| r.merging.is_some()),
        "{s:#?}"
    );
    assert_eq!(
        git(&g.w, &["diff", "--cached", "--name-only", "HEAD"]).trim(),
        ""
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn resolve_with_the_side_that_deleted_the_file_removes_it() {
    let g = scenario_g().await;
    git(&g.t, &["rm", "-q", "--", G::CREATE_ORDER]);
    git(&g.t, &["commit", "-q", "-m", "drop create order"]);
    git(&g.t, &["push", "-q"]);
    g.engine
        .edit_request(
            g.create_order,
            RequestEdit::Url("{{baseUrl}}/v2/orders".into()),
        )
        .await
        .unwrap();
    g.engine.save_request(g.create_order).await.unwrap();
    git(&g.w, &["commit", "-q", "-am", "feat: v2"]);
    pull_conflict(&g.w);
    assert_eq!(unmerged(&g.w), G::CREATE_ORDER);

    g.engine
        .git_resolve(G::CREATE_ORDER.into(), GitResolution::Theirs)
        .await
        .unwrap();
    assert!(!g.w.join(G::CREATE_ORDER).exists(), "file still on disk");
    assert_eq!(
        git(&g.w, &["ls-files", "--", G::CREATE_ORDER]).trim(),
        "",
        "file still in the index"
    );
    assert_eq!(unmerged(&g.w), "");
}

/// Scenario G with example `ok` of `Create order` (committed when `committed`), a
/// teammate's rename of the request to `Place order` in its file and an url change
/// on both sides, pulled into a conflict.
async fn rename_conflict_with_an_example(committed: bool) -> G {
    let g = scenario_g().await;
    let example = Example {
        id: Id::new(),
        request_id: g.create_order,
        name: "ok".into(),
        response: ExampleResponse {
            status: 201,
            reason: "Created".into(),
            version: HttpVersion::Http11,
            headers: vec![],
            body: ExampleBody::File {
                path: "collections/shop/create-order.ok.example.body".into(),
            },
            extra: Default::default(),
        },
        extra: Default::default(),
    };
    let shop = g.w.join("collections/shop");
    std::fs::write(shop.join("create-order.ok.example.body"), "{}").unwrap();
    std::fs::write(
        shop.join("create-order.ok.example.yaml"),
        to_yaml(&example).unwrap(),
    )
    .unwrap();
    if committed {
        git(&g.w, &["add", "-A"]);
        git(&g.w, &["commit", "-q", "-m", "docs: example"]);
    }
    let end = Instant::now() + SOON;
    while g
        .engine
        .example_list(g.create_order)
        .await
        .unwrap()
        .is_empty()
    {
        assert!(Instant::now() < end, "the example never loaded");
        sleep(Duration::from_millis(100)).await;
    }
    rewrite(&g.t, G::CREATE_ORDER, |r| {
        r.name = "Place order".into();
        r.url = "{{baseUrl}}/orders/new".into();
    });
    git(&g.t, &["commit", "-q", "-am", "feat: place order"]);
    git(&g.t, &["push", "-q"]);
    g.engine
        .edit_request(
            g.create_order,
            RequestEdit::Url("{{baseUrl}}/v2/orders".into()),
        )
        .await
        .unwrap();
    g.engine.save_request(g.create_order).await.unwrap();
    git(&g.w, &["commit", "-q", "-am", "feat: v2"]);
    pull_conflict(&g.w);
    g
}

#[tokio::test(flavor = "multi_thread")]
async fn resolve_keeping_a_name_that_moves_the_file_stages_the_move() {
    let g = rename_conflict_with_an_example(true).await;

    g.engine
        .git_resolve(
            G::CREATE_ORDER.into(),
            keep(&[("name", GitSide::Theirs), ("url", GitSide::Ours)]),
        )
        .await
        .unwrap();

    let moved = "collections/shop/place-order.req.yaml";
    assert_eq!(unmerged(&g.w), "");
    assert_eq!(git(&g.w, &["diff", "--name-only"]), "", "unstaged changes");
    assert_eq!(
        git(&g.w, &["ls-files", "--others", "--exclude-standard"]),
        "",
        "untracked files"
    );
    git(&g.w, &["commit", "-q", "--no-edit"]);
    let tree = git(&g.w, &["ls-tree", "-r", "--name-only", "HEAD"]);
    assert!(tree.lines().any(|l| l == moved), "{tree}");
    assert!(!tree.lines().any(|l| l == G::CREATE_ORDER), "{tree}");
    for ext in ["yaml", "body"] {
        let new = format!("collections/shop/place-order.ok.example.{ext}");
        let old = format!("collections/shop/create-order.ok.example.{ext}");
        assert!(tree.lines().any(|l| l == new), "{new} not in {tree}");
        assert!(!tree.lines().any(|l| l == old), "{old} still in {tree}");
    }
    let committed: Request = from_yaml(&git(&g.w, &["show", &format!("HEAD:{moved}")])).unwrap();
    assert_eq!(committed.name, "Place order");
    assert_eq!(committed.url, "{{baseUrl}}/v2/orders");
}

#[tokio::test(flavor = "multi_thread")]
async fn resolve_that_moves_an_example_never_committed_still_resolves() {
    let g = rename_conflict_with_an_example(false).await;

    g.engine
        .git_resolve(
            G::CREATE_ORDER.into(),
            keep(&[("name", GitSide::Theirs), ("url", GitSide::Ours)]),
        )
        .await
        .unwrap();

    assert_eq!(unmerged(&g.w), "");
    assert_eq!(git(&g.w, &["diff", "--name-only"]), "", "unstaged changes");
    let shop = g.w.join("collections/shop");
    assert!(shop.join("place-order.ok.example.yaml").is_file());
    assert!(!shop.join("create-order.ok.example.yaml").exists());
    git(&g.w, &["commit", "-q", "--no-edit"]);
    let tree = git(&g.w, &["ls-tree", "-r", "--name-only", "HEAD"]);
    assert!(
        tree.lines()
            .any(|l| l == "collections/shop/place-order.req.yaml"),
        "{tree}"
    );
    assert!(!tree.lines().any(|l| l.contains("create-order")), "{tree}");
}

#[tokio::test(flavor = "multi_thread")]
async fn committing_the_resolved_merge_ends_it() {
    let g = scenario_g().await;
    scenario_c(&g).await;
    g.engine
        .git_resolve(
            G::CREATE_ORDER.into(),
            keep(&[
                ("url", GitSide::Ours),
                ("settings.timeout", GitSide::Theirs),
                ("headers.Idempotency-Key", GitSide::Ours),
            ]),
        )
        .await
        .unwrap();
    git(&g.w, &["commit", "-q", "--no-edit"]);
    let s = status_until(&g.engine, "without a merge", |s| {
        s.repo.as_ref().is_some_and(|r| r.merging.is_none())
    })
    .await;
    assert!(no_conflict(&s), "{s:#?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn resolve_with_a_field_left_out_is_refused_and_changes_nothing() {
    let g = scenario_g().await;
    scenario_c(&g).await;
    let before = std::fs::read(g.w.join(G::CREATE_ORDER)).unwrap();
    let e = g
        .engine
        .git_resolve(
            G::CREATE_ORDER.into(),
            keep(&[
                ("url", GitSide::Ours),
                ("settings.timeout", GitSide::Theirs),
            ]),
        )
        .await
        .unwrap_err();
    assert_eq!(e.code(), "git.resolve_incomplete", "{e:?}");
    assert_eq!(e.args().get("missing").map(String::as_str), Some("1"));
    assert_eq!(std::fs::read(g.w.join(G::CREATE_ORDER)).unwrap(), before);
    assert_eq!(unmerged(&g.w), G::CREATE_ORDER);
}

#[tokio::test(flavor = "multi_thread")]
async fn merge_abort_restores_the_file_from_before_the_pull() {
    let g = scenario_g().await;
    scenario_c(&g).await;
    let before = git(&g.w, &["show", &format!("HEAD:{}", G::CREATE_ORDER)]);
    g.engine.git_merge_abort().await.unwrap();
    assert_eq!(
        std::fs::read_to_string(g.w.join(G::CREATE_ORDER)).unwrap(),
        before
    );
    let s = status_until(&g.engine, "without a merge", |s| {
        s.repo.as_ref().is_some_and(|r| r.merging.is_none())
    })
    .await;
    assert!(no_conflict(&s), "{s:#?}");
    let expected: Request = from_yaml(&before).unwrap();
    request_until(&g, "as before the pull", |r| *r == expected).await;
}
