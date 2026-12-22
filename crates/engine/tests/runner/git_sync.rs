//! Exchange of the open workspace with its upstream through the engine: push,
//! fetch and pull (also a pull stopping at a conflict or refused by local edits),
//! cancelling a sync by its operation id, a pull over a request with an unsaved
//! draft, and the edit, commit and push flow without leaving the engine.

use std::path::Path;
use std::time::Duration;

use sendrook_engine::{Engine, EngineError};
use sendrook_model::{
    ConflictKind, GitFileState, GitItemMark, GitMark, GitMerge, GitStatus, GitSyncKind, Id,
    RequestEdit,
};
use tokio::sync::broadcast::error::RecvError;
use tokio::time::{Instant, timeout};

use crate::git_support::{G, git, scenario_g};

/// How long after an operation its workspace event may arrive.
const SOON: Duration = Duration::from_secs(2);

/// How long a cancelled sync may take to return.
#[cfg(unix)]
const CANCEL: Duration = Duration::from_secs(1);

/// URL the teammate gives `Create order`.
const THEIRS_URL: &str = "{{baseUrl}}/orders/new";

fn repo(s: &GitStatus) -> &sendrook_model::GitRepo {
    s.repo.as_ref().expect("a repository")
}

fn file<'a>(s: &'a GitStatus, path: &str) -> &'a sendrook_model::GitFile {
    s.files
        .iter()
        .find(|f| f.path == path)
        .unwrap_or_else(|| panic!("{path} not in {:?}", s.files))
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

/// The teammate sets the `Create order` URL to [`THEIRS_URL`], commits and pushes.
fn teammate_pushes(g: &G) {
    write_url(&g.t, G::CREATE_ORDER, THEIRS_URL);
    git(&g.t, &["commit", "-q", "-am", "feat: new orders"]);
    git(&g.t, &["push", "-q"]);
}

/// `git --git-dir <remote> <args>`: its stdout.
fn remote_git(g: &G, args: &[&str]) -> String {
    let r = g.r.to_string_lossy().into_owned();
    let mut all = vec!["--git-dir", r.as_str()];
    all.extend_from_slice(args);
    git(g.tmp.path(), &all)
}

fn read(root: &Path, rel: &str) -> String {
    std::fs::read_to_string(root.join(rel)).unwrap()
}

// AC-14.a: a push after one commit puts the commit on the remote and leaves the
// branch 0 commits ahead.
#[tokio::test]
async fn ac14_a_push_sends_the_commit_and_clears_ahead() {
    let g = scenario_g().await;
    save_url(&g.engine, g.create_order, "{{baseUrl}}/v2/orders").await;
    git(&g.w, &["commit", "-q", "-am", "feat: v2"]);
    let before = g.engine.git_status().await.unwrap();
    assert_eq!(repo(&before).ahead, 1, "{before:#?}");

    g.engine
        .git_sync(GitSyncKind::Push, Id::new())
        .await
        .unwrap();

    let subject = remote_git(&g, &["log", "-1", "--format=%s", "main"]);
    assert_eq!(subject.trim(), "feat: v2");
    let s = g.engine.git_status().await.unwrap();
    assert_eq!(repo(&s).ahead, 0, "{s:#?}");
}

// AC-14.b: a fetch after the teammate pushed shows the branch 1 commit behind and
// leaves the workspace file as it was.
#[tokio::test]
async fn ac14_b_fetch_counts_behind_and_keeps_the_file() {
    let g = scenario_g().await;
    teammate_pushes(&g);
    let before = read(&g.w, G::CREATE_ORDER);

    g.engine
        .git_sync(GitSyncKind::Fetch, Id::new())
        .await
        .unwrap();

    let s = g.engine.git_status().await.unwrap();
    assert_eq!(repo(&s).behind, 1, "{s:#?}");
    assert_eq!(read(&g.w, G::CREATE_ORDER), before);
}

// AC-14.b: a pull after the teammate pushed takes the teammate's file, reloads the
// workspace within 2 s and leaves the branch 0 commits behind.
#[tokio::test]
async fn ac14_b_pull_takes_the_teammate_file_and_reloads_within_2s() {
    let g = scenario_g().await;
    teammate_pushes(&g);
    let mut ws = g.engine.subscribe();

    g.engine
        .git_sync(GitSyncKind::Pull, Id::new())
        .await
        .unwrap();

    assert_eq!(read(&g.w, G::CREATE_ORDER), read(&g.t, G::CREATE_ORDER));
    let end = Instant::now() + SOON;
    let mut events = 0;
    loop {
        let left = end.saturating_duration_since(Instant::now());
        match timeout(left, ws.recv()).await {
            Ok(Ok(_)) => {
                events += 1;
                let url = g.engine.request(g.create_order).await.unwrap().request.url;
                if url == THEIRS_URL {
                    break;
                }
            }
            Ok(Err(RecvError::Lagged(_))) => {}
            Ok(Err(RecvError::Closed)) => panic!("workspace event channel closed"),
            Err(_) => {
                panic!("no WorkspaceEvent with the teammate URL within {SOON:?} ({events} events)")
            }
        }
    }
    let s = g.engine.git_status().await.unwrap();
    assert_eq!(repo(&s).behind, 0, "{s:#?}");
}

// AC-14.c: a push from a branch without an upstream fails with `git.no_upstream`
// naming the branch.
#[tokio::test]
async fn ac14_c_push_without_upstream_is_no_upstream() {
    let g = scenario_g().await;
    g.engine.git_switch("feature/x".into(), true).await.unwrap();

    let e = g
        .engine
        .git_sync(GitSyncKind::Push, Id::new())
        .await
        .unwrap_err();

    assert_code(&e, "git.no_upstream");
    assert_eq!(
        e.args().get("branch").map(String::as_str),
        Some("feature/x")
    );
}

// AC-14.c: a pull on a branch without an upstream fails with `git.no_upstream`
// naming the branch.
#[tokio::test]
async fn ac14_c_pull_without_upstream_is_no_upstream() {
    let g = scenario_g().await;
    g.engine.git_switch("feature/x".into(), true).await.unwrap();

    let e = g
        .engine
        .git_sync(GitSyncKind::Pull, Id::new())
        .await
        .unwrap_err();

    assert_code(&e, "git.no_upstream");
    assert_eq!(
        e.args().get("branch").map(String::as_str),
        Some("feature/x")
    );
}

// AC-14.d: cancelling a fetch from a server that never answers makes the sync
// return `git.cancelled` within 1 s; the cancel reports `true`, and `false` once
// the sync has returned.
#[cfg(unix)]
#[tokio::test]
async fn ac14_d_cancel_of_a_hanging_fetch_is_cancelled_within_1s() {
    let g = scenario_g().await;
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    // Accepts connections and keeps them open without ever answering.
    std::thread::spawn(move || {
        let mut held = vec![];
        for stream in listener.incoming() {
            held.push(stream);
        }
    });
    let url = format!("git://127.0.0.1:{port}/remote.git");
    git(&g.w, &["remote", "set-url", "origin", &url]);
    let op = Id::new();

    let sync = async {
        let r = g.engine.git_sync(GitSyncKind::Fetch, op).await;
        (r, Instant::now())
    };
    let cancel = async {
        tokio::time::sleep(Duration::from_millis(500)).await;
        (g.engine.git_cancel(op), Instant::now())
    };
    let ((result, returned), (cancelled, at)) = tokio::join!(sync, cancel);

    assert!(cancelled, "git_cancel found no running sync: {result:?}");
    let e = result.unwrap_err();
    assert_code(&e, "git.cancelled");
    let took = returned.saturating_duration_since(at);
    assert!(took <= CANCEL, "returned {took:?} after the cancel");
    assert!(!g.engine.git_cancel(op), "the sync is still registered");
}

// AC-14.d: cancelling an id no sync runs under reports `false`.
#[tokio::test]
async fn ac14_d_cancel_of_an_unknown_id_is_false() {
    let g = scenario_g().await;

    assert!(!g.engine.git_cancel(Id::new()));
}

// AC-14.f: a pull stopping at a conflict succeeds; the status shows the merge of
// one `origin/main` commit and `create-order.req.yaml` conflicted.
#[tokio::test]
async fn ac14_f_pull_stopping_at_a_conflict_is_ok_and_merging() {
    let g = scenario_g().await;
    teammate_pushes(&g);
    save_url(&g.engine, g.create_order, "{{baseUrl}}/v2/orders").await;
    git(&g.w, &["commit", "-q", "-am", "feat: v2"]);

    g.engine
        .git_sync(GitSyncKind::Pull, Id::new())
        .await
        .unwrap();

    let s = g.engine.git_status().await.unwrap();
    assert_eq!(
        repo(&s).merging,
        Some(GitMerge {
            theirs: "origin/main".into(),
            remote: Some("origin".into()),
            commits: 1,
        }),
        "{s:#?}"
    );
    assert_eq!(file(&s, G::CREATE_ORDER).state, GitFileState::Conflicted);
}

// AC-14.g: a pull refused because an uncommitted edit touches the file the
// teammate changed fails with `git.command_failed` step `pull` and a message, and
// leaves the workspace file as it was.
#[tokio::test]
async fn ac14_g_pull_blocked_by_local_edit_is_command_failed() {
    let g = scenario_g().await;
    teammate_pushes(&g);
    save_url(&g.engine, g.create_order, "{{baseUrl}}/v2/orders").await;
    let before = read(&g.w, G::CREATE_ORDER);

    let e = g
        .engine
        .git_sync(GitSyncKind::Pull, Id::new())
        .await
        .unwrap_err();

    assert_code(&e, "git.command_failed");
    let args = e.args();
    assert_eq!(args.get("step").map(String::as_str), Some("pull"), "{e:?}");
    let message = args.get("message").map(String::as_str).unwrap_or_default();
    assert!(!message.trim().is_empty(), "empty message: {e:?}");
    assert_eq!(read(&g.w, G::CREATE_ORDER), before);
}

/// Scenario G with an unsaved `{{baseUrl}}/draft` draft of `Create order`, the
/// teammate's change of that file pushed and pulled by the engine; the conflicts of
/// the first workspace event within [`SOON`] that reports any.
async fn pull_over_draft(g: &G) -> Vec<(Id, ConflictKind)> {
    g.engine
        .edit_request(g.create_order, RequestEdit::Url("{{baseUrl}}/draft".into()))
        .await
        .unwrap();
    teammate_pushes(g);
    let mut ws = g.engine.subscribe();

    g.engine
        .git_sync(GitSyncKind::Pull, Id::new())
        .await
        .unwrap();

    let end = Instant::now() + SOON;
    loop {
        let left = end.saturating_duration_since(Instant::now());
        match timeout(left, ws.recv()).await {
            Ok(Ok(e)) if !e.conflicts.is_empty() => return e.conflicts,
            Ok(Ok(_)) | Ok(Err(RecvError::Lagged(_))) => {}
            Ok(Err(RecvError::Closed)) => panic!("workspace event channel closed"),
            Err(_) => panic!("no WorkspaceEvent with conflicts within {SOON:?}"),
        }
    }
}

// AC-15.a: a pull rewriting a request with an unsaved draft reports it changed on
// disk.
#[tokio::test]
async fn ac15_a_pull_over_a_draft_reports_changed_on_disk() {
    let g = scenario_g().await;

    let conflicts = pull_over_draft(&g).await;

    assert!(
        conflicts.contains(&(g.create_order, ConflictKind::ChangedOnDisk)),
        "{conflicts:?}"
    );
}

// AC-15.b: after that pull the draft keeps its URL and stays dirty, and the
// conflict's disk version is the teammate's.
#[tokio::test]
async fn ac15_b_pull_over_a_draft_keeps_it_and_offers_the_teammate_version() {
    let g = scenario_g().await;
    pull_over_draft(&g).await;

    let draft = g.engine.request(g.create_order).await.unwrap();
    assert_eq!(draft.request.url, "{{baseUrl}}/draft");
    assert!(draft.dirty);
    let conflict = g.engine.request_conflict(g.create_order).await.unwrap();
    let disk = conflict.disk.expect("a disk version");
    assert_eq!(disk.url, THEIRS_URL);
}

/// Scenario G with `Create order` set to `{{baseUrl}}/v3/orders` and saved, then
/// staged and committed as `feat: v3` by the engine; the status after the save and
/// after the commit.
async fn commit_v3(g: &G) -> (GitStatus, GitStatus) {
    save_url(&g.engine, g.create_order, "{{baseUrl}}/v3/orders").await;
    let saved = g.engine.git_status().await.unwrap();
    g.engine
        .git_stage(vec![G::CREATE_ORDER.into()])
        .await
        .unwrap();
    g.engine.git_commit("feat: v3".into()).await.unwrap();
    let committed = g.engine.git_status().await.unwrap();
    (saved, committed)
}

// AC-29.a: a saved edit marks `Create order` modified; staging and committing it
// clears the marks and leaves the branch 1 commit ahead.
#[tokio::test]
async fn ac29_a_save_stage_commit_clears_marks_and_is_ahead_1() {
    let g = scenario_g().await;

    let (saved, committed) = commit_v3(&g).await;

    assert!(
        saved.items.contains(&GitItemMark {
            id: g.create_order,
            mark: GitMark::Modified,
        }),
        "{:#?}",
        saved.items
    );
    assert_eq!(committed.items, vec![]);
    assert_eq!(repo(&committed).ahead, 1, "{committed:#?}");
}

// AC-29.b: pushing that commit leaves the branch 0 commits ahead and the remote's
// `main` holds the new URL.
#[tokio::test]
async fn ac29_b_push_sends_the_edit_to_the_remote() {
    let g = scenario_g().await;
    commit_v3(&g).await;

    g.engine
        .git_sync(GitSyncKind::Push, Id::new())
        .await
        .unwrap();

    let s = g.engine.git_status().await.unwrap();
    assert_eq!(repo(&s).ahead, 0, "{s:#?}");
    let spec = format!("main:{}", G::CREATE_ORDER);
    let text = remote_git(&g, &["show", &spec]);
    assert!(text.contains("{{baseUrl}}/v3/orders"), "{text}");
}
