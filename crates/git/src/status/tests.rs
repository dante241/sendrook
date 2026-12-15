use std::path::Path;
use std::process::Command;

use sendrook_model::{GitFile, GitFileState, GitMerge, GitRepo};

use crate::Repo;
use crate::testkit::{bare_remote, env, git, repo};

fn file(path: &str, state: GitFileState, staged: bool, unstaged: bool) -> GitFile {
    GitFile {
        path: path.to_owned(),
        from: None,
        state,
        staged,
        unstaged,
        item: None,
    }
}

fn write(dir: &Path, rel: &str, body: &str) {
    let path = dir.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, body).unwrap();
}

fn status(root: &Path) -> (GitRepo, Vec<GitFile>) {
    Repo::discover(root).unwrap().unwrap().status().unwrap()
}

fn short(dir: &Path, rev: &str) -> String {
    git(dir, &["rev-parse", "--short=7", rev]).trim().to_owned()
}

/// A repository whose last commit holds the workspace `api/` (requests `a`, `b`,
/// `c`, `x`, and a `.gitignore` ignoring `.sendrook/local.yaml`) and `other.txt`
/// outside it.
fn api_repo() -> (tempfile::TempDir, std::path::PathBuf) {
    let (tmp, dir) = repo();
    for name in ["a", "b", "c", "x"] {
        write(
            &dir,
            &format!("api/{name}.req.yaml"),
            &format!("name: {name}\n"),
        );
    }
    write(&dir, "api/.gitignore", ".sendrook/local.yaml\n");
    write(&dir, "other.txt", "other\n");
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-q", "-m", "api"]);
    (tmp, dir)
}

/// `git merge <rev>`, which must stop on a conflict.
fn merge_with_conflict(dir: &Path, rev: &str) {
    let out = Command::new("git")
        .args(["-c", "core.autocrlf=false", "merge", "-q", rev])
        .current_dir(dir)
        .envs(env())
        .output()
        .unwrap();
    assert!(!out.status.success(), "git merge {rev} did not conflict");
    assert!(dir.join(".git/MERGE_HEAD").exists());
}

#[test]
fn a_clean_repository_has_no_files_and_its_branch_and_head() {
    let (_tmp, dir) = repo();
    let (repo, files) = status(&dir);
    assert_eq!(files, vec![]);
    assert_eq!(
        repo,
        GitRepo {
            branch: Some("main".into()),
            head: Some(short(&dir, "HEAD")),
            upstream: None,
            ahead: 0,
            behind: 0,
            merging: None,
        }
    );
}

#[test]
fn ac03_a_paths_are_relative_to_the_workspace_and_files_outside_it_are_absent() {
    let (_tmp, dir) = api_repo();
    write(&dir, "api/a.req.yaml", "name: a2\n");
    write(&dir, "other.txt", "changed\n");
    write(&dir, "root-new.txt", "new\n");
    let (_, files) = status(&dir.join("api"));
    assert_eq!(
        files,
        vec![file("a.req.yaml", GitFileState::Modified, false, true)]
    );
}

#[test]
fn ac03_a_a_workspace_at_the_repository_root_keeps_full_paths() {
    let (_tmp, dir) = api_repo();
    write(&dir, "api/a.req.yaml", "name: a2\n");
    write(&dir, "other.txt", "changed\n");
    let (_, files) = status(&dir);
    assert_eq!(
        files,
        vec![
            file("api/a.req.yaml", GitFileState::Modified, false, true),
            file("other.txt", GitFileState::Modified, false, true),
        ]
    );
}

#[test]
fn ac03_b_staged_and_unstaged_follow_index_and_work_tree() {
    let (_tmp, dir) = api_repo();
    write(&dir, "api/a.req.yaml", "name: a2\n");
    write(&dir, "api/b.req.yaml", "name: b2\n");
    git(&dir, &["add", "api/b.req.yaml"]);
    write(&dir, "api/b.req.yaml", "name: b3\n");
    write(&dir, "api/c.req.yaml", "name: c2\n");
    git(&dir, &["add", "api/c.req.yaml"]);
    let (_, files) = status(&dir.join("api"));
    assert_eq!(
        files,
        vec![
            file("a.req.yaml", GitFileState::Modified, false, true),
            file("b.req.yaml", GitFileState::Modified, true, true),
            file("c.req.yaml", GitFileState::Modified, true, false),
        ]
    );
}

#[test]
fn ac03_c_deleted_files_and_one_new_entry_per_file_in_a_new_folder() {
    let (_tmp, dir) = api_repo();
    std::fs::remove_file(dir.join("api/c.req.yaml")).unwrap();
    git(&dir, &["rm", "-q", "api/b.req.yaml"]);
    write(&dir, "api/d/e.req.yaml", "name: e\n");
    write(&dir, "api/d/f.req.yaml", "name: f\n");
    write(&dir, "api/g.req.yaml", "name: g\n");
    git(&dir, &["add", "api/g.req.yaml"]);
    let (_, files) = status(&dir.join("api"));
    assert_eq!(
        files,
        vec![
            file("b.req.yaml", GitFileState::Deleted, true, false),
            file("c.req.yaml", GitFileState::Deleted, false, true),
            file("d/e.req.yaml", GitFileState::New, false, true),
            file("d/f.req.yaml", GitFileState::New, false, true),
            file("g.req.yaml", GitFileState::New, true, false),
        ]
    );
}

#[test]
fn ac03_d_a_staged_move_is_one_renamed_entry_with_its_old_path() {
    let (_tmp, dir) = api_repo();
    git(&dir, &["mv", "api/x.req.yaml", "api/y.req.yaml"]);
    let (_, files) = status(&dir.join("api"));
    assert_eq!(
        files,
        vec![GitFile {
            from: Some("x.req.yaml".into()),
            ..file("y.req.yaml", GitFileState::Renamed, true, false)
        }]
    );
}

#[test]
fn ac03_e_ignored_files_are_absent_and_files_are_sorted_by_path() {
    let (_tmp, dir) = api_repo();
    write(&dir, "api/.sendrook/local.yaml", "env: dev\n");
    write(&dir, "api/z.req.yaml", "name: z\n");
    write(&dir, "api/m/n.req.yaml", "name: n\n");
    write(&dir, "api/b.req.yaml", "name: b2\n");
    write(&dir, "api/a.req.yaml", "name: a2\n");
    let (_, files) = status(&dir.join("api"));
    assert_eq!(
        files,
        vec![
            file("a.req.yaml", GitFileState::Modified, false, true),
            file("b.req.yaml", GitFileState::Modified, false, true),
            file("m/n.req.yaml", GitFileState::New, false, true),
            file("z.req.yaml", GitFileState::New, false, true),
        ]
    );
}

#[test]
fn ac03_f_a_folder_outside_any_repository_has_no_repo() {
    let tmp = tempfile::tempdir().unwrap();
    assert_eq!(Repo::discover(tmp.path()).unwrap(), None);
}

#[test]
fn ac03_f_a_repository_without_commits_lists_every_file_as_new_on_main() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("repo");
    std::fs::create_dir(&dir).unwrap();
    git(&dir, &["init", "-q"]);
    write(&dir, "a.req.yaml", "name: a\n");
    write(&dir, "d/e.req.yaml", "name: e\n");
    write(&dir, "s.req.yaml", "name: s\n");
    git(&dir, &["add", "s.req.yaml"]);
    let (repo, files) = status(&dir);
    assert_eq!(
        repo,
        GitRepo {
            branch: Some("main".into()),
            head: None,
            upstream: None,
            ahead: 0,
            behind: 0,
            merging: None,
        }
    );
    assert_eq!(
        files,
        vec![
            file("a.req.yaml", GitFileState::New, false, true),
            file("d/e.req.yaml", GitFileState::New, false, true),
            file("s.req.yaml", GitFileState::New, true, false),
        ]
    );
}

#[test]
fn a_detached_head_has_no_branch() {
    let (_tmp, dir) = api_repo();
    git(&dir, &["switch", "-q", "--detach", "HEAD~1"]);
    let (repo, _) = status(&dir);
    assert_eq!(repo.branch, None);
    assert_eq!(repo.head, Some(short(&dir, "HEAD")));
}

#[test]
fn the_upstream_and_the_distance_to_it_come_from_the_tracking_branch() {
    let (_tmp, dir) = api_repo();
    let (_rtmp, remote) = bare_remote(&dir);
    let other_tmp = tempfile::tempdir().unwrap();
    let other = other_tmp.path().join("other");
    git(
        other_tmp.path(),
        &["clone", "-q", &remote.to_string_lossy(), "other"],
    );
    for n in 0..2 {
        write(&other, "theirs.txt", &n.to_string());
        git(&other, &["add", "-A"]);
        git(&other, &["commit", "-q", "-m", "theirs"]);
    }
    git(&other, &["push", "-q", "origin", "main"]);
    write(&dir, "ours.txt", "ours\n");
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-q", "-m", "ours"]);
    git(&dir, &["fetch", "-q", "origin"]);
    let (repo, _) = status(&dir);
    assert_eq!(repo.upstream.as_deref(), Some("origin/main"));
    assert_eq!((repo.ahead, repo.behind), (1, 2));
}

#[test]
fn a_merge_of_the_upstream_names_it_and_its_conflicted_file_is_unstaged_only() {
    let (_tmp, dir) = api_repo();
    let (_rtmp, remote) = bare_remote(&dir);
    let other_tmp = tempfile::tempdir().unwrap();
    let other = other_tmp.path().join("other");
    git(
        other_tmp.path(),
        &["clone", "-q", &remote.to_string_lossy(), "other"],
    );
    write(&other, "api/a.req.yaml", "name: theirs\n");
    git(&other, &["commit", "-q", "-am", "theirs"]);
    git(&other, &["push", "-q", "origin", "main"]);
    write(&dir, "api/a.req.yaml", "name: ours\n");
    git(&dir, &["commit", "-q", "-am", "ours"]);
    git(&dir, &["fetch", "-q", "origin"]);
    merge_with_conflict(&dir, "origin/main");
    let (repo, files) = status(&dir.join("api"));
    assert_eq!(
        repo.merging,
        Some(GitMerge {
            theirs: "origin/main".into(),
            remote: Some("origin".into()),
            commits: 1,
        })
    );
    assert_eq!(
        files,
        vec![file("a.req.yaml", GitFileState::Conflicted, false, true)]
    );
}

#[test]
fn a_merge_of_another_commit_names_its_short_sha() {
    let (_tmp, dir) = api_repo();
    git(&dir, &["switch", "-q", "-c", "side"]);
    for n in 0..2 {
        write(&dir, "api/a.req.yaml", &format!("name: side{n}\n"));
        git(&dir, &["commit", "-q", "-am", "side"]);
    }
    git(&dir, &["switch", "-q", "main"]);
    write(&dir, "api/a.req.yaml", "name: main\n");
    git(&dir, &["commit", "-q", "-am", "main"]);
    merge_with_conflict(&dir, "side");
    let (repo, files) = status(&dir);
    assert_eq!(
        repo.merging,
        Some(GitMerge {
            theirs: short(&dir, "side"),
            remote: None,
            commits: 2,
        })
    );
    assert_eq!(
        files,
        vec![file(
            "api/a.req.yaml",
            GitFileState::Conflicted,
            false,
            true
        )]
    );
}
