//! Initializing a repository for a workspace that has none: `git init`, a first
//! commit of every workspace file with the injected program and environment, and
//! the errors for a workspace already in a repository or a missing program.

use std::path::{Path, PathBuf};

use sendrook_engine::{CreateOptions, Engine, EngineShared, SharedOptions};
use sendrook_model::{NewItem, ParentRef, WorkspaceTemplate};
use tempfile::TempDir;

use crate::git_support::{git, git_env};

/// Engine with the isolated Git environment and `program` (if any), and workspace
/// `Shop` created without a repository but with a collection and a request.
async fn workspace(program: Option<PathBuf>) -> (TempDir, Engine, PathBuf) {
    workspace_with(program, git_env()).await
}

/// [`workspace`] with the Git environment `env`.
async fn workspace_with(
    program: Option<PathBuf>,
    env: Vec<(String, String)>,
) -> (TempDir, Engine, PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let w = dunce::canonicalize(tmp.path()).unwrap().join("w");
    let shared = EngineShared::new(SharedOptions {
        git_program: program,
        git_env: env,
        ..SharedOptions::new(sendrook_test_support::memory_stores())
    })
    .unwrap();
    let engine = Engine::with_shared(shared);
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
    let (shop, _) = engine
        .create_item(ParentRef::Workspace, NewItem::Collection, "Shop", None)
        .await
        .unwrap();
    let (order, _) = engine
        .create_item(
            ParentRef::Collection(shop),
            NewItem::Request,
            "Create order",
            None,
        )
        .await
        .unwrap();
    engine.save_request(order).await.unwrap();
    (tmp, engine, w)
}

/// Every file under `dir` except `.git`, relative with `/`, sorted.
fn files(dir: &Path) -> Vec<String> {
    fn walk(root: &Path, dir: &Path, out: &mut Vec<String>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.file_name().is_some_and(|n| n == ".git") {
                continue;
            }
            if path.is_dir() {
                walk(root, &path, out);
            } else {
                let rel = path.strip_prefix(root).unwrap();
                out.push(rel.to_string_lossy().replace('\\', "/"));
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, dir, &mut out);
    out.sort();
    out
}

#[tokio::test]
async fn ac18_a_init_commits_every_workspace_file_with_the_injected_identity() {
    let (_tmp, engine, w) = workspace(None).await;
    assert!(!w.join(".git").exists());

    engine.git_init().await.unwrap();

    assert!(w.join(".git").is_dir());
    assert_eq!(git(&w, &["rev-list", "--count", "HEAD"]).trim(), "1");
    assert_eq!(
        git(&w, &["log", "-1", "--format=%s"]).trim(),
        "Create workspace Shop"
    );
    assert_eq!(git(&w, &["log", "-1", "--format=%an"]).trim(), "Ada");
    assert_eq!(git(&w, &["status", "--porcelain"]), "");
    assert!(!git(&w, &["branch", "--show-current"]).trim().is_empty());

    let mut tracked: Vec<String> = git(&w, &["ls-files"]).lines().map(str::to_owned).collect();
    tracked.sort();
    assert!(tracked.iter().any(|f| f == ".gitignore"), "{tracked:?}");
    assert!(
        tracked.iter().any(|f| f.ends_with(".req.yaml")),
        "{tracked:?}"
    );
    let on_disk: Vec<String> = files(&w)
        .into_iter()
        .filter(|f| !f.starts_with(".sendrook/"))
        .collect();
    assert_eq!(tracked, on_disk);

    let status = engine.git_status().await.unwrap();
    assert!(status.files.is_empty(), "{:?}", status.files);
    let branch = status.repo.expect("a repository").branch;
    assert!(branch.is_some_and(|b| !b.is_empty()));
}

/// Files of the first commit, sorted.
fn tracked(w: &Path) -> Vec<String> {
    let mut out: Vec<String> = git(w, &["ls-files"]).lines().map(str::to_owned).collect();
    out.sort();
    out
}

#[tokio::test]
async fn init_without_a_gitignore_commits_the_workspace_files_but_local_state() {
    let (_tmp, engine, w) = workspace(None).await;
    std::fs::remove_file(w.join(".gitignore")).unwrap();
    std::fs::write(w.join(".env"), "TOKEN=secret\n").unwrap();

    engine.git_init().await.unwrap();

    assert_eq!(git(&w, &["rev-list", "--count", "HEAD"]).trim(), "1");
    let tracked = tracked(&w);
    assert!(
        tracked.iter().any(|f| f.ends_with(".req.yaml")),
        "{tracked:?}"
    );
    assert!(tracked.iter().any(|f| f == ".gitignore"), "{tracked:?}");
    assert!(!tracked.iter().any(|f| f == ".env"), "{tracked:?}");
    assert!(
        tracked.iter().all(|f| !f.starts_with(".sendrook/")),
        "{tracked:?}"
    );
    assert_eq!(git(&w, &["status", "--porcelain"]), "");
}

#[tokio::test]
async fn init_leaves_out_what_the_gitignore_ignores() {
    let (_tmp, engine, w) = workspace(None).await;
    let mut ignore = std::fs::read_to_string(w.join(".gitignore")).unwrap();
    ignore.push_str("*.req.yaml\n");
    std::fs::write(w.join(".gitignore"), ignore).unwrap();

    engine.git_init().await.unwrap();

    let tracked = tracked(&w);
    assert!(tracked.iter().any(|f| f == ".gitignore"), "{tracked:?}");
    assert!(
        tracked.iter().all(|f| !f.ends_with(".req.yaml")),
        "{tracked:?}"
    );
    assert_eq!(git(&w, &["status", "--porcelain"]), "");
}

#[tokio::test]
async fn init_that_fails_after_git_init_leaves_no_repository_behind() {
    let mut env = git_env();
    env.push(("GIT_AUTHOR_DATE".to_owned(), "not a date".to_owned()));
    let (_tmp, engine, w) = workspace_with(None, env).await;

    let e = engine.git_init().await.unwrap_err();

    assert_eq!(e.code(), "git.command_failed", "{e:?}");
    assert!(!w.join(".git").exists());
    assert!(engine.git_status().await.unwrap().repo.is_none());
}

#[tokio::test]
async fn init_that_fails_keeps_a_git_folder_that_was_there_before() {
    let mut env = git_env();
    env.push(("GIT_AUTHOR_DATE".to_owned(), "not a date".to_owned()));
    let (_tmp, engine, w) = workspace_with(None, env).await;
    git(&w, &["init", "-q"]);
    git(&w, &["add", "-A"]);
    git(&w, &["commit", "-q", "-m", "first"]);
    let first = git(&w, &["rev-parse", "HEAD"]).trim().to_owned();
    std::fs::remove_file(w.join(".git/HEAD")).unwrap();
    assert!(engine.git_status().await.unwrap().repo.is_none());

    let e = engine.git_init().await.unwrap_err();

    assert_eq!(e.code(), "git.command_failed", "{e:?}");
    let object = w.join(".git/objects").join(&first[..2]).join(&first[2..]);
    assert!(object.is_file(), "{} is gone", object.display());
}

/// Set in the re-run test process that inherits variables naming another repository.
#[cfg(unix)]
const CHILD_MARK: &str = "SENDROOK_GIT_INIT_REPOSITORY_VARS_CHILD";

#[cfg(unix)]
#[tokio::test]
async fn init_ignores_inherited_variables_naming_another_repository() {
    let vars = ["GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE"];
    if std::env::var_os(CHILD_MARK).is_none() {
        // The variables would redirect every other test's `git`, so they are only
        // set in a re-run of this one test.
        let child = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "git_init::init_ignores_inherited_variables_naming_another_repository",
                "--exact",
                "--nocapture",
                "--test-threads=1",
            ])
            .envs(vars.map(|k| (k, "/nonexistent/elsewhere")))
            .env(CHILD_MARK, "1")
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&child.stdout);
        let stderr = String::from_utf8_lossy(&child.stderr);
        assert!(
            child.status.success(),
            "child test failed: {}\n{stdout}\n{stderr}",
            child.status
        );
        // A filter that matches nothing passes with 0 tests.
        assert!(
            stdout.contains("running 1 test"),
            "the child did not run exactly this test:\n{stdout}"
        );
        return;
    }
    let (_tmp, engine, w) = workspace(None).await;

    engine.git_init().await.unwrap();

    // The `git` of the test would follow the variables too, so the repository is
    // checked on disk: it has `HEAD`, an index and a branch with the first commit.
    assert!(w.join(".git/HEAD").is_file());
    assert!(w.join(".git/index").is_file());
    let branches = std::fs::read_dir(w.join(".git/refs/heads"))
        .unwrap()
        .count();
    assert_eq!(branches, 1);
}

#[tokio::test]
async fn ac18_a_init_works_with_an_explicit_program_path() {
    let program = PathBuf::from(git(Path::new("."), &["--exec-path"]).trim()).join("git");
    let program = if program.exists() {
        program
    } else {
        PathBuf::from("git")
    };
    let (_tmp, engine, w) = workspace(Some(program)).await;

    engine.git_init().await.unwrap();

    assert_eq!(
        git(&w, &["log", "-1", "--format=%s %an"]).trim(),
        "Create workspace Shop Ada"
    );
}

#[tokio::test]
async fn ac18_b_init_in_a_repository_fails_with_step_init_and_adds_no_commit() {
    let (_tmp, engine, w) = workspace(None).await;
    git(&w, &["init"]);
    git(&w, &["add", "-A"]);
    git(&w, &["commit", "-m", "first"]);

    let e = engine.git_init().await.unwrap_err();

    assert_eq!(e.code(), "git.command_failed", "{e:?}");
    assert_eq!(e.args().get("step").map(String::as_str), Some("init"));
    assert_eq!(git(&w, &["rev-list", "--count", "HEAD"]).trim(), "1");
    assert_eq!(git(&w, &["log", "-1", "--format=%s"]).trim(), "first");
}

#[tokio::test]
async fn ac18_b_init_with_a_missing_program_is_not_installed_and_creates_no_repo() {
    let missing = tempfile::tempdir().unwrap().path().join("no-such-git");
    let (_tmp, engine, w) = workspace(Some(missing)).await;

    let e = engine.git_init().await.unwrap_err();

    assert_eq!(e.code(), "git.not_installed", "{e:?}");
    assert!(!w.join(".git").exists());
}
