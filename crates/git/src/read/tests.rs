use std::path::Path;
use std::process::Command;

use sendrook_model::{GitBranch, GitDiff, GitFileState};

use crate::testkit::{bare_remote, env, git, repo};
use crate::{ConflictBlobs, Repo};

fn open(dir: &Path) -> Repo {
    Repo::discover(dir).unwrap().unwrap()
}

fn commit_file(dir: &Path, name: &str, content: &[u8], message: &str) {
    std::fs::write(dir.join(name), content).unwrap();
    git(dir, &["add", "-A"]);
    git(dir, &["commit", "-q", "-m", message]);
}

/// `git merge <branch>` that is expected to stop on a conflict.
fn merge_with_conflict(dir: &Path, branch: &str) {
    let out = Command::new("git")
        .args(["-c", "core.autocrlf=false", "merge", "-q", branch])
        .current_dir(dir)
        .envs(env())
        .output()
        .unwrap();
    assert!(!out.status.success(), "merge of {branch} did not conflict");
}

/// `git commit -q -m <message> [extra]` with author and committer date both `date`.
fn commit_at(dir: &Path, message: &str, date: &str, extra: &[&str]) {
    let out = Command::new("git")
        .args(["commit", "-q", "-m", message])
        .args(extra)
        .current_dir(dir)
        .envs(env())
        .env("GIT_AUTHOR_DATE", date)
        .env("GIT_COMMITTER_DATE", date)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "commit failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

fn diff(path: &str, staged: bool, binary: bool, text: &str) -> GitDiff {
    GitDiff {
        path: path.to_owned(),
        staged,
        binary,
        text: text.to_owned(),
    }
}

// Branches

#[test]
fn ac04_c_branches_are_sorted_by_name_with_one_current_and_their_upstream_distance() {
    let (_tmp, dir) = repo();
    let (_rtmp, remote) = bare_remote(&dir);
    git(&dir, &["branch", "feature"]);
    git(&dir, &["branch", "alpha"]);
    // One local commit not pushed.
    commit_file(&dir, "local.txt", b"local\n", "local");
    let (state, _) = open(&dir).status().unwrap();
    assert_eq!(state.branch.as_deref(), Some("main"));
    assert_eq!(state.upstream.as_deref(), Some("origin/main"));
    assert_eq!((state.ahead, state.behind), (1, 0));
    // A teammate pushes one commit, then we fetch it.
    let mate_tmp = tempfile::tempdir().unwrap();
    let mate = mate_tmp.path().join("mate");
    git(
        mate_tmp.path(),
        &[
            "clone",
            "-q",
            &remote.to_string_lossy(),
            &mate.to_string_lossy(),
        ],
    );
    commit_file(&mate, "mate.txt", b"mate\n", "mate");
    git(&mate, &["push", "-q", "origin", "main"]);
    git(&dir, &["fetch", "-q"]);
    let (state, _) = open(&dir).status().unwrap();
    assert_eq!(state.upstream.as_deref(), Some("origin/main"));
    assert_eq!((state.ahead, state.behind), (1, 1));

    let branches = open(&dir).branches().unwrap();
    assert_eq!(
        branches,
        vec![
            GitBranch {
                name: "alpha".into(),
                current: false,
                upstream: None,
                ahead: 0,
                behind: 0,
            },
            GitBranch {
                name: "feature".into(),
                current: false,
                upstream: None,
                ahead: 0,
                behind: 0,
            },
            GitBranch {
                name: "main".into(),
                current: true,
                upstream: Some("origin/main".into()),
                ahead: 1,
                behind: 1,
            },
        ]
    );
}

#[test]
fn ac04_c_the_current_branch_follows_a_switch() {
    let (_tmp, dir) = repo();
    git(&dir, &["switch", "-q", "-c", "topic"]);
    let branches = open(&dir).branches().unwrap();
    let current: Vec<&str> = branches
        .iter()
        .filter(|b| b.current)
        .map(|b| b.name.as_str())
        .collect();
    assert_eq!(current, ["topic"]);
    let names: Vec<&str> = branches.iter().map(|b| b.name.as_str()).collect();
    assert_eq!(names, ["main", "topic"]);
}

#[test]
fn ac04_c_a_detached_head_has_no_current_branch() {
    let (_tmp, dir) = repo();
    git(&dir, &["switch", "-q", "--detach", "HEAD"]);
    let branches = open(&dir).branches().unwrap();
    assert_eq!(branches.len(), 1);
    assert_eq!(branches[0].name, "main");
    assert!(!branches[0].current);
}

#[test]
fn ac04_b_a_detached_head_has_no_branch_and_a_short_head() {
    let (_tmp, dir) = repo();
    git(&dir, &["switch", "-q", "--detach", "HEAD"]);
    let sha = git(&dir, &["rev-parse", "HEAD"]).trim().to_owned();
    let (repo, _) = open(&dir).status().unwrap();
    assert_eq!(repo.branch, None);
    assert_eq!(repo.head, Some(sha[..7].to_owned()));
}

// Log

#[test]
fn ac04_d_log_lists_the_newest_commits_first_with_short_id_summary_author_and_time() {
    let (_tmp, dir) = repo();
    std::fs::write(dir.join("a.txt"), "a\n").unwrap();
    git(&dir, &["add", "-A"]);
    commit_at(
        &dir,
        "second line one\n\nbody text",
        "1700000000 +0000",
        &[],
    );
    std::fs::write(dir.join("b.txt"), "b\n").unwrap();
    git(&dir, &["add", "-A"]);
    commit_at(
        &dir,
        "third",
        "1700000100 +0000",
        &["--author=Bob <bob@example.test>"],
    );
    let head = git(&dir, &["rev-parse", "HEAD"]).trim().to_owned();
    let prev = git(&dir, &["rev-parse", "HEAD~1"]).trim().to_owned();

    let log = open(&dir).log(2, Some("ada@example.test")).unwrap();
    assert_eq!(log.len(), 2);

    assert_eq!(log[0].id, head);
    assert_eq!(log[0].short, head[..7]);
    assert_eq!(log[0].summary, "third");
    assert_eq!(log[0].author, "Bob");
    assert!(!log[0].mine);
    assert_eq!(log[0].time_ms, 1_700_000_100_000);

    assert_eq!(log[1].id, prev);
    assert_eq!(log[1].short, prev[..7]);
    assert_eq!(log[1].summary, "second line one");
    assert_eq!(log[1].author, "Ada");
    assert!(log[1].mine);
    assert_eq!(log[1].time_ms, 1_700_000_000_000);
}

#[test]
fn ac04_d_mine_is_false_for_another_email_or_no_email() {
    let (_tmp, dir) = repo();
    let r = open(&dir);
    let other = r.log(5, Some("eve@example.test")).unwrap();
    assert_eq!(other.len(), 1);
    assert_eq!(other[0].summary, "init");
    assert!(!other[0].mine);
    let none = r.log(5, None).unwrap();
    assert_eq!(none.len(), 1);
    assert!(!none[0].mine);
}

#[test]
fn ac04_d_log_of_a_repository_without_commits_is_empty() {
    let tmp = tempfile::tempdir().unwrap();
    git(tmp.path(), &["init", "-q"]);
    assert_eq!(
        open(tmp.path()).log(10, Some("ada@example.test")).unwrap(),
        vec![]
    );
}

// Diff

#[test]
fn ac05_a_worktree_diff_is_the_hunks_only() {
    let (_tmp, dir) = repo();
    commit_file(&dir, "f.txt", b"a\nb\n", "f");
    std::fs::write(dir.join("f.txt"), "a\nc\n").unwrap();
    let d = open(&dir).diff("f.txt", false).unwrap();
    assert_eq!(
        d,
        diff("f.txt", false, false, "@@ -1,2 +1,2 @@\n a\n-b\n+c\n")
    );
    for header in ["diff --git", "---", "+++"] {
        assert!(!d.text.contains(header), "{header} in {:?}", d.text);
    }
}

#[test]
fn ac05_a_hunks_keep_three_lines_of_context() {
    let (_tmp, dir) = repo();
    let lines: String = (1..=10).map(|n| format!("{n}\n")).collect();
    commit_file(&dir, "n.txt", lines.as_bytes(), "n");
    std::fs::write(dir.join("n.txt"), lines.replace("5\n", "X\n")).unwrap();
    let d = open(&dir).diff("n.txt", false).unwrap();
    assert_eq!(d.text, "@@ -2,7 +2,7 @@\n 2\n 3\n 4\n-5\n+X\n 6\n 7\n 8\n");
}

#[test]
fn ac05_b_staged_diff_is_head_against_index_and_ignores_later_worktree_edits() {
    let (_tmp, dir) = repo();
    commit_file(&dir, "f.txt", b"a\nb\n", "f");
    std::fs::write(dir.join("f.txt"), "a\nc\n").unwrap();
    git(&dir, &["add", "f.txt"]);
    std::fs::write(dir.join("f.txt"), "a\nd\n").unwrap();
    let r = open(&dir);
    assert_eq!(
        r.diff("f.txt", true).unwrap(),
        diff("f.txt", true, false, "@@ -1,2 +1,2 @@\n a\n-b\n+c\n")
    );
    assert_eq!(
        r.diff("f.txt", false).unwrap(),
        diff("f.txt", false, false, "@@ -1,2 +1,2 @@\n a\n-c\n+d\n")
    );
}

#[test]
fn ac05_c_an_untracked_file_diffs_against_empty() {
    let (_tmp, dir) = repo();
    std::fs::write(dir.join("x.txt"), "x\n").unwrap();
    assert_eq!(
        open(&dir).diff("x.txt", false).unwrap(),
        diff("x.txt", false, false, "@@ -0,0 +1 @@\n+x\n")
    );
}

#[test]
fn ac05_c_a_newly_staged_file_diffs_against_empty_head() {
    let (_tmp, dir) = repo();
    std::fs::write(dir.join("x.txt"), "x\n").unwrap();
    git(&dir, &["add", "x.txt"]);
    assert_eq!(
        open(&dir).diff("x.txt", true).unwrap(),
        diff("x.txt", true, false, "@@ -0,0 +1 @@\n+x\n")
    );
}

#[test]
fn ac05_c_paths_are_relative_to_the_workspace_root() {
    let (_tmp, dir) = repo();
    std::fs::create_dir_all(dir.join("ws")).unwrap();
    commit_file(&dir, "ws/f.txt", b"a\nb\n", "f");
    std::fs::write(dir.join("ws/f.txt"), "a\nc\n").unwrap();
    let r = open(&dir.join("ws"));
    assert_eq!(
        r.diff("f.txt", false).unwrap(),
        diff("f.txt", false, false, "@@ -1,2 +1,2 @@\n a\n-b\n+c\n")
    );
}

#[test]
fn ac05_d_a_file_with_a_nul_byte_is_binary_without_text() {
    let (_tmp, dir) = repo();
    commit_file(&dir, "bin.dat", b"a\0b\n", "bin");
    std::fs::write(dir.join("bin.dat"), b"a\0c\n").unwrap();
    assert_eq!(
        open(&dir).diff("bin.dat", false).unwrap(),
        diff("bin.dat", false, true, "")
    );
}

#[test]
fn ac05_d_a_text_file_that_gains_a_nul_byte_is_binary() {
    let (_tmp, dir) = repo();
    commit_file(&dir, "f.dat", b"a\nb\n", "text");
    std::fs::write(dir.join("f.dat"), b"a\0b\n").unwrap();
    assert_eq!(
        open(&dir).diff("f.dat", false).unwrap(),
        diff("f.dat", false, true, "")
    );
}

#[test]
fn ac05_d_an_untracked_file_with_a_nul_byte_is_binary() {
    let (_tmp, dir) = repo();
    std::fs::write(dir.join("new.dat"), b"a\0b\n").unwrap();
    assert_eq!(
        open(&dir).diff("new.dat", false).unwrap(),
        diff("new.dat", false, true, "")
    );
}

#[test]
fn ac05_d_a_binary_file_that_loses_its_nul_byte_is_binary() {
    let (_tmp, dir) = repo();
    commit_file(&dir, "f.dat", b"a\0b\n", "bin");
    std::fs::write(dir.join("f.dat"), b"a\nb\n").unwrap();
    assert_eq!(
        open(&dir).diff("f.dat", false).unwrap(),
        diff("f.dat", false, true, "")
    );
}

#[test]
fn ac05_d_an_unchanged_file_has_empty_text() {
    let (_tmp, dir) = repo();
    let r = open(&dir);
    assert_eq!(
        r.diff("README", false).unwrap(),
        diff("README", false, false, "")
    );
    assert_eq!(
        r.diff("README", true).unwrap(),
        diff("README", true, false, "")
    );
}

// Conflict stages

#[test]
fn ac06_a_modify_modify_conflict_reads_the_three_stages_from_the_index() {
    let (_tmp, dir) = repo();
    commit_file(&dir, "f.txt", b"base\n", "base");
    git(&dir, &["switch", "-q", "-c", "side"]);
    commit_file(&dir, "f.txt", b"theirs\n", "theirs");
    git(&dir, &["switch", "-q", "main"]);
    commit_file(&dir, "f.txt", b"ours\n", "ours");
    merge_with_conflict(&dir, "side");
    // The work tree file now holds conflict markers; the stages must not.
    let on_disk = std::fs::read_to_string(dir.join("f.txt")).unwrap();
    assert!(on_disk.contains("<<<<<<<"));

    let blobs = open(&dir).conflict("f.txt").unwrap();
    assert_eq!(
        blobs,
        Some(ConflictBlobs {
            base: Some(b"base\n".to_vec()),
            ours: Some(b"ours\n".to_vec()),
            theirs: Some(b"theirs\n".to_vec()),
        })
    );
}

#[test]
fn ac06_c_status_reports_the_conflicted_path_as_conflicted() {
    let (_tmp, dir) = repo();
    commit_file(&dir, "f.txt", b"base\n", "base");
    git(&dir, &["switch", "-q", "-c", "side"]);
    commit_file(&dir, "f.txt", b"theirs\n", "theirs");
    git(&dir, &["switch", "-q", "main"]);
    commit_file(&dir, "f.txt", b"ours\n", "ours");
    merge_with_conflict(&dir, "side");
    let (_, files) = open(&dir).status().unwrap();
    let file = files.iter().find(|f| f.path == "f.txt").unwrap();
    assert_eq!(file.state, GitFileState::Conflicted);
}

#[test]
fn ac06_a_conflict_paths_are_relative_to_the_workspace_root() {
    let (_tmp, dir) = repo();
    std::fs::create_dir_all(dir.join("ws")).unwrap();
    commit_file(&dir, "ws/f.txt", b"base\n", "base");
    git(&dir, &["switch", "-q", "-c", "side"]);
    commit_file(&dir, "ws/f.txt", b"theirs\n", "theirs");
    git(&dir, &["switch", "-q", "main"]);
    commit_file(&dir, "ws/f.txt", b"ours\n", "ours");
    merge_with_conflict(&dir, "side");
    let blobs = open(&dir.join("ws")).conflict("f.txt").unwrap().unwrap();
    assert_eq!(blobs.ours, Some(b"ours\n".to_vec()));
    assert_eq!(blobs.theirs, Some(b"theirs\n".to_vec()));
}

#[test]
fn ac06_b_modify_delete_leaves_the_deleting_side_none() {
    let (_tmp, dir) = repo();
    commit_file(&dir, "f.txt", b"base\n", "base");
    git(&dir, &["switch", "-q", "-c", "side"]);
    commit_file(&dir, "f.txt", b"theirs\n", "theirs");
    git(&dir, &["switch", "-q", "main"]);
    git(&dir, &["rm", "-q", "f.txt"]);
    git(&dir, &["commit", "-q", "-m", "delete"]);
    merge_with_conflict(&dir, "side");
    assert_eq!(
        open(&dir).conflict("f.txt").unwrap(),
        Some(ConflictBlobs {
            base: Some(b"base\n".to_vec()),
            ours: None,
            theirs: Some(b"theirs\n".to_vec()),
        })
    );
}

#[test]
fn ac06_b_add_add_has_no_base() {
    let (_tmp, dir) = repo();
    git(&dir, &["switch", "-q", "-c", "side"]);
    commit_file(&dir, "g.txt", b"theirs\n", "theirs");
    git(&dir, &["switch", "-q", "main"]);
    commit_file(&dir, "g.txt", b"ours\n", "ours");
    merge_with_conflict(&dir, "side");
    assert_eq!(
        open(&dir).conflict("g.txt").unwrap(),
        Some(ConflictBlobs {
            base: None,
            ours: Some(b"ours\n".to_vec()),
            theirs: Some(b"theirs\n".to_vec()),
        })
    );
}

#[test]
fn ac06_c_a_path_that_is_not_conflicted_has_none() {
    let (_tmp, dir) = repo();
    commit_file(&dir, "f.txt", b"base\n", "base");
    let r = open(&dir);
    assert_eq!(r.conflict("f.txt").unwrap(), None);
    git(&dir, &["switch", "-q", "-c", "side"]);
    commit_file(&dir, "f.txt", b"theirs\n", "theirs");
    git(&dir, &["switch", "-q", "main"]);
    commit_file(&dir, "f.txt", b"ours\n", "ours");
    merge_with_conflict(&dir, "side");
    assert_eq!(r.conflict("README").unwrap(), None);
    assert!(r.conflict("f.txt").unwrap().is_some());
}
