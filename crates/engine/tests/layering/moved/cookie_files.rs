//! Cookie jar files are handled by sendrook-storage.

use std::path::PathBuf;

use regex::Regex;
use sendrook_model::Id;
use sendrook_storage::{CookieFiles, DirCookieFiles};

use super::common::{code, read};

fn re(pattern: &str) -> Regex {
    Regex::new(pattern).expect("regex")
}

fn is_cookie_files<T: CookieFiles>() {}

/// `CookieFiles` is a public, object-safe, `Send + Sync` port of the storage
/// crate, and `DirCookieFiles::new(PathBuf)` builds an implementation of it.
#[test]
fn moved_cookie_files_port_lives_in_storage() {
    let _: fn(&dyn CookieFiles) = |_| {};
    fn send_sync<T: Send + Sync + ?Sized>() {}
    send_sync::<dyn CookieFiles>();
    let _: fn(PathBuf) -> DirCookieFiles = DirCookieFiles::new;
    is_cookie_files::<DirCookieFiles>();
}

/// `DirCookieFiles` keeps the jar of workspace `ws` at `<dir>/cookies/<ws>.json`:
/// `save` then `load` round-trips the JSON, `take` returns the path and bytes and
/// removes the file, so a second `take` is `None`.
#[test]
fn moved_cookie_files_dir_keeps_the_jar_under_cookies_ws_json() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let files: Box<dyn CookieFiles> = Box::new(DirCookieFiles::new(tmp.path().to_path_buf()));
    let ws = Id::new();
    let json = r#"{"cookies":[]}"#;
    let path = tmp.path().join("cookies").join(format!("{ws}.json"));

    assert_eq!(files.load(ws), None, "no jar saved yet");
    files.save(ws, json).expect("save");
    assert!(path.is_file(), "jar file at {}", path.display());
    let tmp_file = tmp.path().join("cookies").join(format!(".{ws}.json.tmp"));
    assert!(
        !tmp_file.exists(),
        "no temporary file left after save: {}",
        tmp_file.display()
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&path)
            .expect("metadata")
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o600, "jar file mode");
    }
    assert_eq!(files.load(ws).as_deref(), Some(json));

    let taken = files.take(ws).expect("take");
    assert_eq!(taken, Some((path.clone(), json.as_bytes().to_vec())));
    assert!(!path.exists(), "take removes the jar file");
    assert_eq!(files.take(ws).expect("second take"), None);
}

/// The engine's `cookies.rs` keeps the jar runtime but does no per-workspace
/// jar file I/O itself: it calls the
/// `CookieFiles` port instead.
#[test]
fn moved_cookie_files_engine_keeps_no_jar_file_io() {
    let src = code(&read("crates/engine/src/cookies.rs"));

    let forbidden: Vec<_> = [
        ("a `fn load`", r"\bfn\s+load\b"),
        ("a `fn save`", r"\bfn\s+save\b"),
        ("a `fn file`", r"\bfn\s+file\b"),
        ("`create_dir_all`", r"\bcreate_dir_all\b"),
        ("`fs::rename`", r"\bfs::rename\b"),
        ("`fs::remove_file`", r"\bfs::remove_file\b"),
        ("`OpenOptions`", r"\bOpenOptions\b"),
    ]
    .into_iter()
    .filter(|(_, p)| re(p).is_match(&src))
    .map(|(what, _)| what)
    .collect();
    assert!(
        forbidden.is_empty(),
        "crates/engine/src/cookies.rs must not contain {forbidden:?} (jar files go through CookieFiles)"
    );

    assert!(
        re(r"\b(Dir)?CookieFiles\b").is_match(&src),
        "crates/engine/src/cookies.rs must call the CookieFiles port"
    );

    let kept: Vec<_> = [
        r"\bstruct\s+CookieState\b",
        r"\bfn\s+jar\b",
        r"\bfn\s+after_send\b",
        r"\bfn\s+take_saved\b",
    ]
    .into_iter()
    .filter(|p| !re(p).is_match(&src))
    .collect();
    assert!(
        kept.is_empty(),
        "crates/engine/src/cookies.rs must still define {kept:?}"
    );
}
