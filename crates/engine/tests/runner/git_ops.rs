//! Local Git operations of the open workspace through the engine: stage, unstage,
//! commit (also the commit that concludes a merge), branches, switch, the commit
//! list and diffs, with their errors and the status pushed after each of them.

use std::path::{Path, PathBuf};
use std::time::Duration;

use sendrook_engine::{CreateOptions, Engine, EngineError, EngineShared, SharedOptions};
use sendrook_model::{GIT_LOG_LIMIT, GitStatus, Id, RequestEdit, WorkspaceTemplate};
use tokio::sync::broadcast::{Receiver, error::RecvError};
use tokio::time::{Instant, timeout};

use crate::git_support::{G, git, git_env, scenario_c, scenario_g};

/// How long after an operation its status (or workspace event) may arrive.
const SOON: Duration = Duration::from_secs(2);

const LIST_ORDERS: &str = "collections/shop/list-orders.req.yaml";

fn file<'a>(s: &'a GitStatus, path: &str) -> &'a sendrook_model::GitFile {
    s.files
        .iter()
        .find(|f| f.path == path)
        .unwrap_or_else(|| panic!("{path} not in {:?}", s.files))
}

fn repo(s: &GitStatus) -> &sendrook_model::GitRepo {
    s.repo.as_ref().expect("a repository")
}

fn assert_code(e: &EngineError, code: &str) {
    assert_eq!(e.code(), code, "{e:?}");
}

/// Rewrites the `url:` line of the request file `rel` under `root` to `url`.
fn write_url(root: &Path, rel: &str, url: &str) {
    let path = root.join(rel);
    let text = std::fs::read_to_string(&path).unwrap();
    let edited: String = text
        .lines()
        .map(|line| {
            if line.starts_with("url:") {
                format!("url: '{url}'\n")
            } else {
                format!("{line}\n")
            }
        })
        .collect();
    assert_ne!(edited, text, "no url line in {text}");
    std::fs::write(path, edited).unwrap();
}

/// Sets the URL of request `id` through the engine and saves it.
async fn save_url(engine: &Engine, id: Id, url: &str) {
    engine
        .edit_request(id, RequestEdit::Url(url.into()))
        .await
        .unwrap();
    engine.save_request(id).await.unwrap();
}

/// The first status on `rx` within [`SOON`] that `ok` accepts.
async fn next_git(
    rx: &mut Receiver<GitStatus>,
    what: &str,
    ok: impl Fn(&GitStatus) -> bool,
) -> GitStatus {
    let end = Instant::now() + SOON;
    let mut seen = vec![];
    loop {
        let left = end.saturating_duration_since(Instant::now());
        match timeout(left, rx.recv()).await {
            Ok(Ok(s)) if ok(&s) => return s,
            Ok(Ok(s)) => seen.push(s),
            Ok(Err(RecvError::Lagged(_))) => {}
            Ok(Err(RecvError::Closed)) => panic!("git status channel closed"),
            Err(_) => panic!("no status {what} within {SOON:?}; got {seen:#?}"),
        }
    }
}

/// Engine with Git environment `env` and `program` (if any).
fn engine_with(env: Vec<(String, String)>, program: Option<PathBuf>) -> Engine {
    let shared = EngineShared::new(SharedOptions {
        git_program: program,
        git_env: env,
        ..SharedOptions::new(sendrook_test_support::memory_stores())
    })
    .unwrap();
    Engine::with_shared(shared)
}

/// Scenario G with `Create order` set to `{{baseUrl}}/v2/orders` and saved.
async fn edited() -> G {
    let g = scenario_g().await;
    save_url(&g.engine, g.create_order, "{{baseUrl}}/v2/orders").await;
    g
}

/// Scenario G on branch `feature/x` (created by the engine) with `List orders` set
/// to `{{baseUrl}}/v2/orders`, committed by the engine.
async fn feature_x_commit() -> G {
    let g = scenario_g().await;
    g.engine.git_switch("feature/x".into(), true).await.unwrap();
    save_url(&g.engine, g.list_orders, "{{baseUrl}}/v2/orders").await;
    g.engine.git_stage(vec![LIST_ORDERS.into()]).await.unwrap();
    g.engine.git_commit("feat: v2 list".into()).await.unwrap();
    g
}

/// Scenario C, its only conflicted file resolved to the ours side with the git
/// command line, so the index equals `HEAD` while the merge is still in progress.
async fn merge_resolved_to_ours() -> G {
    let g = scenario_g().await;
    scenario_c(&g).await;
    git(&g.w, &["checkout", "--ours", "--", G::CREATE_ORDER]);
    git(&g.w, &["add", "--", G::CREATE_ORDER]);
    let s = g.engine.git_status().await.unwrap();
    assert_eq!(s.files, vec![], "index should equal HEAD");
    assert!(repo(&s).merging.is_some(), "merge should be in progress");
    g
}

// AC-12.a: staging a saved edit marks the file staged.
#[tokio::test]
async fn ac12_a_stage_marks_the_file_staged() {
    let g = edited().await;

    g.engine
        .git_stage(vec![G::CREATE_ORDER.into()])
        .await
        .unwrap();

    let s = g.engine.git_status().await.unwrap();
    assert!(file(&s, G::CREATE_ORDER).staged, "{:#?}", s.files);
}

// AC-12.a: unstaging a staged file marks it not staged.
#[tokio::test]
async fn ac12_a_unstage_marks_the_file_not_staged() {
    let g = edited().await;
    g.engine
        .git_stage(vec![G::CREATE_ORDER.into()])
        .await
        .unwrap();

    g.engine
        .git_unstage(vec![G::CREATE_ORDER.into()])
        .await
        .unwrap();

    let s = g.engine.git_status().await.unwrap();
    assert!(!file(&s, G::CREATE_ORDER).staged, "{:#?}", s.files);
}

// Staging or unstaging no paths changes nothing: an empty list never falls back
// to Git's whole tree.
#[tokio::test]
async fn stage_and_unstage_of_no_paths_change_nothing() {
    let g = edited().await;
    std::fs::write(g.w.join("notes.txt"), "mine").unwrap();

    g.engine.git_stage(vec![]).await.unwrap();
    assert_eq!(git(&g.w, &["diff", "--cached", "--name-only"]), "");

    g.engine
        .git_stage(vec![G::CREATE_ORDER.into()])
        .await
        .unwrap();
    g.engine.git_unstage(vec![]).await.unwrap();
    assert_eq!(
        git(&g.w, &["diff", "--cached", "--name-only"]).trim(),
        G::CREATE_ORDER
    );
}

// AC-12.b: commit returns the summary line, marks it mine, heads the log, leaves no
// files and puts the branch one ahead of its upstream.
#[tokio::test]
async fn ac12_b_commit_returns_summary_mine_heads_log_and_is_one_ahead() {
    let g = edited().await;
    g.engine
        .git_stage(vec![G::CREATE_ORDER.into()])
        .await
        .unwrap();

    let commit = g
        .engine
        .git_commit("feat: v2\n\nbody".into())
        .await
        .unwrap();

    assert_eq!(commit.summary, "feat: v2");
    assert!(commit.mine, "{commit:?}");
    let log = g.engine.git_log(1).await.unwrap();
    assert_eq!(log.len(), 1, "{log:?}");
    assert_eq!(log[0].id, commit.id);
    let s = g.engine.git_status().await.unwrap();
    assert_eq!(s.files, vec![]);
    assert_eq!(repo(&s).ahead, 1);
}

// The commit list is capped at `GIT_LOG_LIMIT` entries.
#[tokio::test]
async fn git_log_is_capped_at_the_limit() {
    let g = scenario_g().await;
    for n in 0..GIT_LOG_LIMIT {
        git(
            &g.w,
            &["commit", "-q", "--allow-empty", "-m", &format!("c{n}")],
        );
    }

    let log = g.engine.git_log(GIT_LOG_LIMIT + 5).await.unwrap();

    assert_eq!(log.len(), GIT_LOG_LIMIT as usize);
}

// AC-12.c: a blank message is `git.empty_message` and commits nothing.
#[tokio::test]
async fn ac12_c_blank_message_is_empty_message_and_commits_nothing() {
    let g = edited().await;
    g.engine
        .git_stage(vec![G::CREATE_ORDER.into()])
        .await
        .unwrap();
    let head = git(&g.w, &["rev-parse", "HEAD"]);

    let e = g.engine.git_commit("  \n".into()).await.unwrap_err();

    assert_code(&e, "git.empty_message");
    assert_eq!(git(&g.w, &["rev-parse", "HEAD"]), head);
    let s = g.engine.git_status().await.unwrap();
    assert!(file(&s, G::CREATE_ORDER).staged, "{:#?}", s.files);
}

// AC-12.c: nothing staged is `git.nothing_to_commit`.
#[tokio::test]
async fn ac12_c_nothing_staged_is_nothing_to_commit() {
    let g = edited().await;
    let head = git(&g.w, &["rev-parse", "HEAD"]);

    let e = g.engine.git_commit("feat: v2".into()).await.unwrap_err();

    assert_code(&e, "git.nothing_to_commit");
    assert_eq!(git(&g.w, &["rev-parse", "HEAD"]), head);
}

// AC-12.c: no Git identity is `git.identity_missing`.
#[tokio::test]
async fn ac12_c_missing_identity_is_identity_missing() {
    let G { tmp, engine, w, .. } = scenario_g().await;
    drop(engine);
    git(&w, &["config", "user.useConfigOnly", "true"]);
    write_url(&w, G::CREATE_ORDER, "{{baseUrl}}/v2/orders");
    git(&w, &["add", "--", G::CREATE_ORDER]);
    let head = git(&w, &["rev-parse", "HEAD"]);
    let anonymous: Vec<(String, String)> = git_env()
        .into_iter()
        .filter(|(k, _)| !k.starts_with("GIT_AUTHOR_") && !k.starts_with("GIT_COMMITTER_"))
        .chain([("EMAIL".to_owned(), String::new())])
        .collect();
    let engine = engine_with(anonymous, None);
    engine.open_workspace(&w).await.unwrap();

    let e = engine.git_commit("feat: v2".into()).await.unwrap_err();

    assert_code(&e, "git.identity_missing");
    assert_eq!(git(&w, &["rev-parse", "HEAD"]), head);
    drop(tmp);
}

// AC-12.d: a path leaving the workspace or an absolute path is
// `workspace.path_outside` with the path, for stage and unstage.
#[tokio::test]
async fn ac12_d_outside_or_absolute_path_is_path_outside() {
    let g = edited().await;
    for path in ["../x", "/etc/passwd"] {
        let e = g.engine.git_stage(vec![path.into()]).await.unwrap_err();
        assert_code(&e, "workspace.path_outside");
        assert!(e.args().contains_key("path"), "stage {path}: {e:?}");

        let e = g.engine.git_unstage(vec![path.into()]).await.unwrap_err();
        assert_code(&e, "workspace.path_outside");
        assert!(e.args().contains_key("path"), "unstage {path}: {e:?}");
    }
    let s = g.engine.git_status().await.unwrap();
    assert!(!file(&s, G::CREATE_ORDER).staged);
}

// AC-12.d: every local operation on a workspace outside any repository is
// `git.not_a_repo`.
#[tokio::test]
async fn ac12_d_workspace_without_repository_is_not_a_repo() {
    let tmp = tempfile::tempdir().unwrap();
    let w = dunce::canonicalize(tmp.path()).unwrap().join("w");
    let engine = engine_with(git_env(), None);
    engine
        .create_workspace_with(
            &w,
            "Shop",
            WorkspaceTemplate::Empty,
            CreateOptions {
                git: false,
                gitignore: true,
            },
        )
        .await
        .unwrap();

    let e = engine.git_stage(vec!["sendrook.yaml".into()]).await;
    assert_code(&e.unwrap_err(), "git.not_a_repo");
    let e = engine.git_unstage(vec!["sendrook.yaml".into()]).await;
    assert_code(&e.unwrap_err(), "git.not_a_repo");
    let e = engine.git_commit("feat: v2".into()).await;
    assert_code(&e.unwrap_err(), "git.not_a_repo");
    let e = engine.git_branches().await;
    assert_code(&e.unwrap_err(), "git.not_a_repo");
    let e = engine.git_log(1).await;
    assert_code(&e.unwrap_err(), "git.not_a_repo");
    let e = engine.git_switch("feature/x".into(), true).await;
    assert_code(&e.unwrap_err(), "git.not_a_repo");
    let e = engine.git_diff("sendrook.yaml".into(), false).await;
    assert_code(&e.unwrap_err(), "git.not_a_repo");
    assert!(!w.join(".git").exists());
}

// AC-12.d: a missing `git_program` is `git.not_installed` for the operations that
// run Git.
#[tokio::test]
async fn ac12_d_missing_program_is_not_installed() {
    let G {
        tmp,
        engine,
        w,
        create_order,
        ..
    } = scenario_g().await;
    drop(engine);
    let engine = engine_with(git_env(), Some(tmp.path().join("no-such-git")));
    engine.open_workspace(&w).await.unwrap();
    save_url(&engine, create_order, "{{baseUrl}}/v2/orders").await;
    let head = git(&w, &["rev-parse", "HEAD"]);

    let e = engine.git_stage(vec![G::CREATE_ORDER.into()]).await;
    assert_code(&e.unwrap_err(), "git.not_installed");
    let e = engine.git_unstage(vec![G::CREATE_ORDER.into()]).await;
    assert_code(&e.unwrap_err(), "git.not_installed");
    let e = engine.git_commit("feat: v2".into()).await;
    assert_code(&e.unwrap_err(), "git.not_installed");
    let e = engine.git_switch("feature/x".into(), true).await;
    assert_code(&e.unwrap_err(), "git.not_installed");

    assert_eq!(git(&w, &["rev-parse", "HEAD"]), head);
    assert_eq!(git(&w, &["diff", "--cached", "--name-only"]), "");
    assert_eq!(git(&w, &["branch", "--show-current"]).trim(), "main");
}

// AC-13.a: a fresh scenario has only `main`, current.
#[tokio::test]
async fn ac13_a_branches_are_main_current() {
    let g = scenario_g().await;

    let branches = g.engine.git_branches().await.unwrap();

    assert_eq!(branches.len(), 1, "{branches:#?}");
    assert_eq!(branches[0].name, "main");
    assert!(branches[0].current);
}

// AC-13.a: switching with `create` makes `feature/x` the current one of two
// branches.
#[tokio::test]
async fn ac13_a_switch_create_makes_feature_x_current_of_two() {
    let g = scenario_g().await;

    g.engine.git_switch("feature/x".into(), true).await.unwrap();

    let s = g.engine.git_status().await.unwrap();
    assert_eq!(repo(&s).branch.as_deref(), Some("feature/x"));
    let branches = g.engine.git_branches().await.unwrap();
    assert_eq!(branches.len(), 2, "{branches:#?}");
    let current: Vec<&str> = branches
        .iter()
        .filter(|b| b.current)
        .map(|b| b.name.as_str())
        .collect();
    assert_eq!(current, ["feature/x"]);
    assert!(branches.iter().any(|b| b.name == "main" && !b.current));
}

// AC-13.b: switching back to `main` after a commit on `feature/x` reloads the
// workspace within 2 s with the `main` URL of `List orders`.
#[tokio::test]
async fn ac13_b_switch_back_reloads_main_version_within_2s() {
    let g = feature_x_commit().await;
    let mut ws = g.engine.subscribe();

    g.engine.git_switch("main".into(), false).await.unwrap();

    let end = Instant::now() + SOON;
    let mut events = 0;
    loop {
        let left = end.saturating_duration_since(Instant::now());
        match timeout(left, ws.recv()).await {
            Ok(Ok(_)) => {
                events += 1;
                let url = g.engine.request(g.list_orders).await.unwrap().request.url;
                if url == "{{baseUrl}}/orders" {
                    break;
                }
            }
            Ok(Err(RecvError::Lagged(_))) => {}
            Ok(Err(RecvError::Closed)) => panic!("workspace event channel closed"),
            Err(_) => {
                panic!("no WorkspaceEvent with the main URL within {SOON:?} ({events} events)")
            }
        }
    }
    let text = std::fs::read_to_string(g.w.join(LIST_ORDERS)).unwrap();
    assert!(!text.contains("/v2/orders"), "{text}");
}

// AC-13.c: the work tree diff of a saved edit has a `+` line with the new value.
#[tokio::test]
async fn ac13_c_worktree_diff_has_plus_line_with_new_value() {
    let g = edited().await;

    let diff = g
        .engine
        .git_diff(G::CREATE_ORDER.into(), false)
        .await
        .unwrap();

    assert_eq!(diff.path, G::CREATE_ORDER);
    assert!(!diff.staged);
    assert!(
        diff.text
            .lines()
            .any(|l| l.starts_with('+') && !l.starts_with("+++") && l.contains("/v2/orders")),
        "{}",
        diff.text
    );
}

// AC-13.d: a switch Git refuses over local changes is `git.command_failed` with
// step `switch` and Git's message; branch and file stay as they were.
#[tokio::test]
async fn ac13_d_dirty_worktree_switch_is_command_failed_and_changes_nothing() {
    let g = feature_x_commit().await;
    g.engine.git_switch("main".into(), false).await.unwrap();
    write_url(&g.w, LIST_ORDERS, "{{baseUrl}}/dirty");
    let before = std::fs::read_to_string(g.w.join(LIST_ORDERS)).unwrap();

    let e = g
        .engine
        .git_switch("feature/x".into(), false)
        .await
        .unwrap_err();

    assert_code(&e, "git.command_failed");
    let args = e.args();
    assert_eq!(args.get("step").map(String::as_str), Some("switch"));
    assert!(
        args.get("message").is_some_and(|m| !m.trim().is_empty()),
        "{e:?}"
    );
    assert_eq!(git(&g.w, &["branch", "--show-current"]).trim(), "main");
    assert_eq!(
        std::fs::read_to_string(g.w.join(LIST_ORDERS)).unwrap(),
        before
    );
}

// AC-13.d: switching to a branch that does not exist without `create` is
// `git.command_failed` with step `switch`.
#[tokio::test]
async fn ac13_d_unknown_branch_without_create_is_command_failed() {
    let g = scenario_g().await;

    let e = g
        .engine
        .git_switch("no-such-branch".into(), false)
        .await
        .unwrap_err();

    assert_code(&e, "git.command_failed");
    assert_eq!(e.args().get("step").map(String::as_str), Some("switch"));
    assert_eq!(git(&g.w, &["branch", "--show-current"]).trim(), "main");
}

// AC-17.g: during a merge with nothing left to resolve, a blank message commits the
// merge with Git's prepared message, ending the merge and leaving nothing behind.
#[tokio::test]
async fn ac17_g_blank_message_during_merge_commits_merge_msg() {
    let g = merge_resolved_to_ours().await;
    let merge_msg = std::fs::read_to_string(g.w.join(".git/MERGE_MSG")).unwrap();
    let subject = merge_msg.lines().next().unwrap().to_owned();

    g.engine.git_commit(String::new()).await.unwrap();

    let s = g.engine.git_status().await.unwrap();
    assert_eq!(repo(&s).merging, None);
    assert_eq!(repo(&s).behind, 0);
    assert_eq!(git(&g.w, &["log", "-1", "--format=%s"]).trim(), subject);
    let parents = git(&g.w, &["log", "-1", "--format=%P"]);
    assert_eq!(
        parents.split_whitespace().count(),
        2,
        "not a merge: {parents}"
    );
}

// AC-17.g: during a merge, a typed message is the subject of the merge commit.
#[tokio::test]
async fn ac17_g_typed_message_during_merge_is_the_subject() {
    let g = merge_resolved_to_ours().await;

    g.engine
        .git_commit("merge: keep mine".into())
        .await
        .unwrap();

    assert_eq!(
        git(&g.w, &["log", "-1", "--format=%s"]).trim(),
        "merge: keep mine"
    );
    let s = g.engine.git_status().await.unwrap();
    assert_eq!(repo(&s).merging, None);
}

// AC-17.g: outside a merge, a blank message is `git.empty_message`.
#[tokio::test]
async fn ac17_g_blank_message_outside_merge_is_empty_message() {
    let g = edited().await;
    g.engine
        .git_stage(vec![G::CREATE_ORDER.into()])
        .await
        .unwrap();

    let e = g.engine.git_commit(String::new()).await.unwrap_err();

    assert_code(&e, "git.empty_message");
}

// AC-11.c: the engine's stage pushes the new status within 2 s.
#[tokio::test]
async fn ac11_c_stage_pushes_status() {
    let g = edited().await;
    let mut rx = g.engine.subscribe_git();

    g.engine
        .git_stage(vec![G::CREATE_ORDER.into()])
        .await
        .unwrap();

    next_git(&mut rx, "with create-order staged", |s| {
        s.files
            .iter()
            .any(|f| f.path == G::CREATE_ORDER && f.staged)
    })
    .await;
}

// AC-11.c: the engine's commit pushes the new status within 2 s.
#[tokio::test]
async fn ac11_c_commit_pushes_status() {
    let g = edited().await;
    g.engine
        .git_stage(vec![G::CREATE_ORDER.into()])
        .await
        .unwrap();
    let mut rx = g.engine.subscribe_git();

    g.engine.git_commit("feat: v2".into()).await.unwrap();

    let s = next_git(&mut rx, "with no files", |s| s.files.is_empty()).await;
    assert_eq!(repo(&s).ahead, 1);
}
