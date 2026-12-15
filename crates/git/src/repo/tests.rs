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
    assert_eq!(top.workdir(), dir.canonicalize().unwrap());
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
