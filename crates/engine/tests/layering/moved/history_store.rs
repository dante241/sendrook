//! The history store port lives in sendrook-storage.

use regex::Regex;

use super::common::{code, repo_root, rust_files};

/// Comment-stripped sources under `dir` (relative to the repo root).
fn sources(dir: &str) -> String {
    let mut files = Vec::new();
    rust_files(&repo_root().join(dir), &mut files);
    files.sort();
    files
        .iter()
        .map(|p| code(&std::fs::read_to_string(p).expect("read source")))
        .collect::<Vec<_>>()
        .join("\n")
}

fn re(pattern: &str) -> Regex {
    Regex::new(pattern).expect("regex")
}

fn takes_store(_: &dyn sendrook_storage::HistoryStore) {}

/// `sendrook_storage::HistoryStore` is a public, object-safe trait of the
/// storage crate.
#[test]
fn moved_history_store_lives_in_storage() {
    let _: fn(&dyn sendrook_storage::HistoryStore) = takes_store;
}

/// The engine neither defines, implements nor re-exports the history store port.
#[test]
fn moved_history_store_is_gone_from_the_engine() {
    let src = sources("crates/engine/src");
    let found: Vec<_> = [
        (
            "a `trait HistoryStore` definition",
            r"\btrait\s+HistoryStore\b",
        ),
        (
            "an `impl ... HistoryStore for`",
            r"\bimpl\b[^{;]*\bHistoryStore\s+for\b",
        ),
        (
            "a `pub use` of HistoryStore",
            r"\bpub(\s*\([^)]*\))?\s+use\s+[^;]*\bHistoryStore\b[^;]*;",
        ),
    ]
    .into_iter()
    .filter(|(_, p)| re(p).is_match(&src))
    .map(|(what, _)| what)
    .collect();
    assert!(
        found.is_empty(),
        "crates/engine/src must not contain {found:?} (the port lives in sendrook-storage)"
    );
}

/// The history recorder stays in the engine: `HistoryState`, `Sending`,
/// `Seen`, `Ended` and `Recorded` are defined there and not in storage.
#[test]
fn moved_history_store_keeps_the_recorder_in_the_engine() {
    let engine = sources("crates/engine/src");
    let storage = sources("crates/storage/src");
    let def = |name: &str| re(&format!(r"\b(struct|enum|type|trait|union)\s+{name}\b"));
    let names = ["HistoryState", "Sending", "Seen", "Ended", "Recorded"];
    let missing: Vec<_> = names.iter().filter(|n| !def(n).is_match(&engine)).collect();
    assert!(
        missing.is_empty(),
        "crates/engine/src must still define the history recorder {missing:?}"
    );
    let moved: Vec<_> = names.iter().filter(|n| def(n).is_match(&storage)).collect();
    assert!(
        moved.is_empty(),
        "crates/storage/src must not define the history recorder {moved:?}"
    );
}
