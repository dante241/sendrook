use super::*;
use crate::testkit::{git, repo};

#[test]
fn a_folder_outside_any_repository_has_none() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(Repo::discover(dir.path()).unwrap(), None);
}

#[test]
fn the_prefix_is_where_the_root_sits_in_the_work_tree() {
    let (_tmp, dir) = repo();
    let top = Repo::discover(&dir).unwrap().unwrap();
    assert_eq!(top.prefix(), "");
    assert_eq!(top.workdir(), dunce::canonicalize(&dir).unwrap());
    let sub = dir.join("sub/dir");
    std::fs::create_dir_all(&sub).unwrap();
    let nested = Repo::discover(&sub).unwrap().unwrap();
    assert_eq!(nested.prefix(), "sub/dir/");
    assert_eq!(nested.workdir(), top.workdir());
}

#[test]
fn ahead_behind_counts_each_side_since_the_merge_base() {
    let (_tmp, dir) = repo();
    let id = |rev: &str| {
        gix::ObjectId::from_hex(git(&dir, &["rev-parse", rev]).trim().as_bytes()).unwrap()
    };
    git(&dir, &["switch", "-q", "-c", "side"]);
    for n in 0..2 {
        std::fs::write(dir.join("side.txt"), n.to_string()).unwrap();
        git(&dir, &["add", "-A"]);
        git(&dir, &["commit", "-q", "-m", "side"]);
    }
    git(&dir, &["switch", "-q", "main"]);
    std::fs::write(dir.join("main.txt"), "m").unwrap();
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-q", "-m", "main"]);
    let r = Repo::discover(&dir).unwrap().unwrap();
    assert_eq!(r.ahead_behind(id("main"), id("side")).unwrap(), (1, 2));
    assert_eq!(r.ahead_behind(id("side"), id("main")).unwrap(), (2, 1));
    assert_eq!(r.ahead_behind(id("main"), id("main")).unwrap(), (0, 0));
    assert_eq!(r.ahead_behind(id("main"), id("main~1")).unwrap(), (1, 0));
}

#[test]
fn reads_never_run_commands_from_the_repository_config() {
    let (tmp, dir) = repo();
    std::fs::write(dir.join(".gitattributes"), "* filter=x diff=x\n").unwrap();
    std::fs::write(dir.join("f.txt"), "one\n").unwrap();
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-q", "-m", "attrs"]);
    let marker = tmp.path().join("ran");
    let cmd = format!("touch '{}'; cat", marker.display());
    for key in [
        "filter.x.clean",
        "filter.x.smudge",
        "diff.x.textconv",
        "diff.x.command",
    ] {
        git(&dir, &["config", key, &cmd]);
    }
    git(&dir, &["config", "filter.x.process", &cmd]);
    git(&dir, &["config", "core.fsmonitor", &cmd]);
    std::fs::write(dir.join("f.txt"), "two\n").unwrap();

    let r = Repo::discover(&dir).unwrap().unwrap();
    // The clean filter is skipped, so the file is compared as it is on disk.
    let (_, files) = r.status().unwrap();
    assert!(files.iter().any(|f| f.path == "f.txt"), "{files:?}");
    r.diff("f.txt", false).unwrap();
    r.diff("f.txt", true).unwrap();
    r.conflict("f.txt").unwrap();
    assert!(!marker.exists(), "a config-provided command ran");
}
