//! No mutable statics in production code.
//!
//! A `static` whose type holds a `Mutex`, `RwLock`, `Atomic*`, `Cell`, `RefCell` or
//! `UnsafeCell`, every `static mut` and every `thread_local!` is reported, except the
//! entries of `ALLOWED_STATICS`. Read-only statics (`LazyLock<Regex>`, constants,
//! write-once `OnceLock<Instant>`) do not match.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// `(path, static name, why it must stay process-wide)`.
const ALLOWED_STATICS: &[(&str, &str, &str)] = &[(
    "crates/process/src/lib.rs",
    "SPAWN_LOCK",
    "fd inheritance is process-wide",
)];

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn rs_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if path.file_name().is_some_and(|n| n != "tests") {
                rs_files(&path, out);
            }
        } else if path.extension().is_some_and(|e| e == "rs")
            && !path
                .file_name()
                .is_some_and(|n| n == "tests.rs" || n == "testkit.rs")
        {
            out.push(path);
        }
    }
}

/// Production sources (`crates/*/src` except `test-support`, `app/src-tauri/src`),
/// paths relative to the workspace root, `tests.rs`/`testkit.rs`/`tests/` left out.
fn prod_sources() -> Vec<(PathBuf, String)> {
    let root = root();
    let mut dirs = vec![root.join("app/src-tauri/src")];
    for entry in std::fs::read_dir(root.join("crates")).unwrap().flatten() {
        if entry.file_name() != "test-support" {
            dirs.push(entry.path().join("src"));
        }
    }
    let mut files = Vec::new();
    for dir in &dirs {
        rs_files(dir, &mut files);
    }
    files.sort();
    files
        .into_iter()
        .map(|path| {
            let src = std::fs::read_to_string(&path).unwrap();
            let rel = path
                .strip_prefix(&root)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            (PathBuf::from(rel), src)
        })
        .collect()
}

/// `src` with every item gated on `cfg(test)` or `cfg(any(test, feature = "fault-injection"))`
/// blanked out (up to its closing `}` or `;`), then comments and literal contents blanked
/// string-aware (a `"…//"` literal does not hide the rest of its line); line numbers are kept.
fn strip_test_regions(src: &str) -> String {
    let mut out = crate::cycles::strip_comments_keep_strings(src);
    let attr = regex::Regex::new(
        r#"#\[cfg\(\s*(?:test|any\(\s*(?:test\s*,\s*feature\s*=\s*"fault-injection"|feature\s*=\s*"fault-injection"\s*,\s*test)\s*,?\s*\))\s*\)\]"#,
    )
    .unwrap();
    while let Some(m) = attr.find(&out) {
        let bytes = out.as_bytes();
        let mut depth = 0usize;
        let mut end = out.len();
        for (i, &b) in bytes.iter().enumerate().skip(m.end()) {
            match b {
                b'{' | b'(' | b'[' => depth += 1,
                b'}' | b')' | b']' => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 && b == b'}' {
                        end = i + 1;
                        break;
                    }
                }
                b';' if depth == 0 => {
                    end = i + 1;
                    break;
                }
                _ => {}
            }
        }
        let blank: String = out[m.start()..end]
            .chars()
            .map(|c| if c == '\n' { '\n' } else { ' ' })
            .collect();
        out.replace_range(m.start()..end, &blank);
    }
    crate::cycles::strip_comments(&out)
}

/// Byte ranges of the `{ … }` bodies of `thread_local!` invocations in `src`.
fn thread_local_bodies(src: &str) -> Vec<(usize, usize)> {
    let head = regex::Regex::new(r"\bthread_local\s*!\s*\{").unwrap();
    head.find_iter(src)
        .map(|m| {
            let mut depth = 0usize;
            let mut end = src.len();
            for (i, b) in src.bytes().enumerate().skip(m.end() - 1) {
                match b {
                    b'{' => depth += 1,
                    b'}' => {
                        depth -= 1;
                        if depth == 0 {
                            end = i + 1;
                            break;
                        }
                    }
                    _ => {}
                }
            }
            (m.start(), end)
        })
        .collect()
}

/// `(name, 1-based line)` of every mutable static in production code of `src`.
fn mutable_statics(path: &Path, src: &str) -> Vec<(String, usize)> {
    let _ = path;
    let code = strip_test_regions(src);
    let decl = regex::Regex::new(r"(?:^|[^'\w])static\s+(mut\s+)?(\w+)\s*:([^=;]*)").unwrap();
    let interior =
        regex::Regex::new(r"\b(?:Mutex|RwLock|Atomic\w*|Cell\s*<|RefCell|UnsafeCell)").unwrap();
    let locals = thread_local_bodies(&code);
    decl.captures_iter(&code)
        .filter(|c| {
            let at = c.get(2).unwrap().start();
            c.get(1).is_some()
                || interior.is_match(&c[3])
                || locals.iter().any(|&(s, e)| s <= at && at < e)
        })
        .map(|c| {
            let at = c.get(2).unwrap().start();
            (c[2].to_owned(), code[..at].matches('\n').count() + 1)
        })
        .collect()
}

/// Mismatches between the hits of `sources` and `allowlist`: unlisted hits and stale entries.
fn check(sources: &[(PathBuf, String)], allowlist: &[(&str, &str, &str)]) -> Vec<String> {
    let mut found = BTreeSet::new();
    let mut errors = Vec::new();
    for (path, src) in sources {
        let rel = path.to_string_lossy().replace('\\', "/");
        for (name, line) in mutable_statics(path, src) {
            if !allowlist.iter().any(|&(p, n, _)| p == rel && n == name) {
                errors.push(format!("{rel}:{line}: mutable static `{name}`"));
            }
            found.insert((rel.clone(), name));
        }
    }
    for &(p, n, _) in allowlist {
        if !found.contains(&(p.to_owned(), n.to_owned())) {
            errors.push(format!("stale allowlist entry {p} `{n}`"));
        }
    }
    errors
}

fn names(src: &str) -> Vec<String> {
    mutable_statics(Path::new("crates/fake/src/lib.rs"), src)
        .into_iter()
        .map(|(name, _)| name)
        .collect()
}

#[test]
fn ac04_a_no_mutable_statics_outside_the_allowlist() {
    let sources = prod_sources();
    assert!(
        sources
            .iter()
            .any(|(p, _)| p == Path::new("crates/process/src/lib.rs")),
        "the scan must cover crates/process/src/lib.rs"
    );
    let errors = check(&sources, ALLOWED_STATICS);
    assert!(
        errors.is_empty(),
        "mutable statics outside ALLOWED_STATICS: {errors:#?}"
    );
}

#[test]
fn ac04_b_scanner_flags_mutex_static_mut_and_thread_local() {
    assert_eq!(names("static X: Mutex<u8> = Mutex::new(0);\n"), ["X"]);
    assert_eq!(names("static mut N: u32 = 0;\n"), ["N"]);
    assert_eq!(
        names("thread_local! {\n    static T: u8 = const { 0 };\n}\n"),
        ["T"]
    );
    assert_eq!(
        names("pub static L: LazyLock<RwLock<Vec<u8>>> = LazyLock::new(Default::default);\n"),
        ["L"]
    );
    assert_eq!(names("static A: AtomicU64 = AtomicU64::new(0);\n"), ["A"]);
    assert_eq!(
        names("fn f() {\n    static C: RefCell<u8> = RefCell::new(0);\n}\n"),
        ["C"]
    );
    assert_eq!(
        mutable_statics(
            Path::new("crates/fake/src/lib.rs"),
            "fn a() {}\n\nstatic X: Mutex<u8> = Mutex::new(0);\n"
        ),
        [("X".to_owned(), 3)]
    );
    // A `//` inside a string literal is not a comment: the rest of the line is still code.
    assert_eq!(
        names("fn f() { let s = \"a//b\"; static X: Mutex<u8> = Mutex::new(0); }\n"),
        ["X"]
    );
    assert_eq!(
        names("const S: &str = \"a//b\";\nstatic Y: RwLock<u8> = RwLock::new(0); // \"\n"),
        ["Y"]
    );
    // A real comment still hides its text.
    assert!(
        names("// static Z: Mutex<u8> = Mutex::new(0);\n/* static mut W: u8 = 0; */\n").is_empty()
    );
}

#[test]
fn ac04_b_lazy_regex_is_allowed() {
    assert!(
        names(
            "static RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(\"a\").unwrap());\n\
             const MAX: usize = 3;\n\
             static NAME: &str = \"x\";\n\
             static STARTED: OnceLock<Instant> = OnceLock::new();\n\
             static STARTUP_MS: OnceLock<u64> = OnceLock::new();\n\
             fn f(s: &'static str) -> &'static str { s }\n\
             // static X: Mutex<u8> = Mutex::new(0);\n"
        )
        .is_empty()
    );
    assert!(
        names(
            "#[cfg(test)]\nmod tests {\n    static X: Mutex<u8> = Mutex::new(0);\n}\n\
             #[cfg(any(test, feature = \"fault-injection\"))]\n\
             thread_local! {\n    static F: Cell<Option<usize>> = const { Cell::new(None) };\n}\n"
        )
        .is_empty(),
        "statics gated on cfg(test) or cfg(any(test, feature = \"fault-injection\")) are test code"
    );
}

#[test]
fn ac04_b_stale_allowlist_entry_fails() {
    let sources = vec![(
        PathBuf::from("crates/fake/src/lib.rs"),
        "static RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(\"a\").unwrap());\n".to_owned(),
    )];
    let errors = check(&sources, &[("crates/fake/src/lib.rs", "GONE", "why")]);
    assert_eq!(errors.len(), 1, "{errors:#?}");
    assert!(errors[0].contains("stale") && errors[0].contains("GONE"));

    let listed = vec![(
        PathBuf::from("crates/fake/src/lib.rs"),
        "static GONE: Mutex<u8> = Mutex::new(0);\n".to_owned(),
    )];
    assert!(check(&listed, &[("crates/fake/src/lib.rs", "GONE", "why")]).is_empty());
}
