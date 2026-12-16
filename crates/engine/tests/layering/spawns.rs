//! Only the process crate spawns child processes.

use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn rel(path: &Path) -> String {
    path.strip_prefix(root())
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

fn rs_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if path.file_name().is_some_and(|n| n == "tests") {
                continue;
            }
            rs_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs")
            && !path
                .file_name()
                .is_some_and(|n| n == "tests.rs" || n == "testkit.rs")
        {
            out.push(path);
        }
    }
}

/// `src` with every `#[cfg(test)] mod … { … }` blanked out; line numbers are kept.
fn strip_test_regions(src: &str) -> String {
    let attr =
        regex::Regex::new(r"#\[cfg\(test\)\]\s*(?:pub(?:\([^)]*\))?\s+)?mod\s+\w+\s*\{").unwrap();
    let mut out = src.to_owned();
    while let Some(m) = attr.find(&out) {
        let bytes = out.as_bytes();
        let mut depth = 0usize;
        let mut end = out.len();
        for (i, &b) in bytes.iter().enumerate().skip(m.end() - 1) {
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
        let blank: String = out[m.start()..end]
            .chars()
            .map(|c| if c == '\n' { '\n' } else { ' ' })
            .collect();
        out.replace_range(m.start()..end, &blank);
    }
    out
}

/// Production sources (`crates/*/src`, `app/src-tauri/src`) with test code removed:
/// `tests.rs`, `testkit.rs`, `tests/` folders, `#[cfg(test)] mod … { }` regions and
/// the `sendrook-test-support` crate. Paths are relative to the workspace root.
fn prod_sources() -> Vec<(PathBuf, String)> {
    let root = root();
    let mut dirs = vec![root.join("app/src-tauri/src")];
    for entry in std::fs::read_dir(root.join("crates")).unwrap().flatten() {
        if entry.file_name() == "test-support" {
            continue;
        }
        dirs.push(entry.path().join("src"));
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
            (PathBuf::from(rel(&path)), strip_test_regions(&src))
        })
        .collect()
}

/// 1-based lines of `src` that call `Command::new` outside `crates/process/src/`.
fn spawn_hits(path: &Path, src: &str) -> Vec<usize> {
    let path = path.to_string_lossy().replace('\\', "/");
    if path.starts_with("crates/process/src/") || path.contains("/crates/process/src/") {
        return Vec::new();
    }
    let call = regex::Regex::new(r"\bCommand\s*::\s*new\b").unwrap();
    strip_test_regions(src)
        .lines()
        .enumerate()
        .filter(|(_, line)| {
            let code = line.trim_start();
            !code.starts_with("//") && call.is_match(code)
        })
        .map(|(i, _)| i + 1)
        .collect()
}

fn report(sources: &[(PathBuf, String)]) -> Vec<String> {
    sources
        .iter()
        .flat_map(|(path, src)| {
            spawn_hits(path, src)
                .into_iter()
                .map(move |line| format!("{}:{line}", path.display()))
        })
        .collect()
}

/// The body of the top-level `key = [ … ]` array in `toml`, one-line or multi-line.
fn toml_array(toml: &str, key: &str) -> Option<String> {
    let head = regex::Regex::new(&format!(r"(?m)^\s*{}\s*=\s*\[", regex::escape(key))).unwrap();
    let start = head.find(toml)?.end();
    let mut depth = 1usize;
    let mut in_str = false;
    for (i, c) in toml[start..].char_indices() {
        match c {
            '"' => in_str = !in_str,
            '[' if !in_str => depth += 1,
            ']' if !in_str => {
                depth -= 1;
                if depth == 0 {
                    return Some(toml[start..start + i].to_owned());
                }
            }
            _ => {}
        }
    }
    None
}

/// 1-based lines of `src` with an `allow(clippy::disallowed_methods)` not gated on `cfg(test)`.
fn ungated_allows(src: &str) -> Vec<usize> {
    let allow = regex::Regex::new(r"allow\s*\(\s*clippy::disallowed_methods\s*\)").unwrap();
    let gated = regex::Regex::new(r"cfg\s*\(\s*test\s*\)|cfg_attr\s*\(\s*test\s*,").unwrap();
    src.lines()
        .enumerate()
        .filter(|(_, line)| {
            let code = line.trim_start();
            !code.starts_with("//") && allow.is_match(code) && !gated.is_match(code)
        })
        .map(|(i, _)| i + 1)
        .collect()
}

#[test]
fn ac03_a_command_new_only_in_process() {
    let sources = prod_sources();
    assert!(
        sources
            .iter()
            .any(|(p, _)| p.starts_with("crates/process/src")),
        "the scan must cover crates/process/src"
    );
    assert!(
        sources
            .iter()
            .any(|(p, _)| p.starts_with("app/src-tauri/src")),
        "the scan must cover app/src-tauri/src"
    );
    let hits = report(&sources);
    assert!(
        hits.is_empty(),
        "Command::new outside crates/process/src/: {hits:#?}"
    );
}

#[test]
fn ac03_a_scanner_flags_tampered_source() {
    let cli = "crates/git/src/cli.rs";
    let sources = vec![
        (
            PathBuf::from("crates/process/src/lib.rs"),
            "fn run() { let _ = std::process::Command::new(\"git\"); }\n".to_owned(),
        ),
        (
            PathBuf::from(cli),
            "fn a() {}\nfn spawned() { let _ = std::process::Command::new(\"x\"); }\n".to_owned(),
        ),
    ];
    assert_eq!(
        report(&sources),
        vec![format!("{cli}:2")],
        "only the tampered git cli source must be reported, at its own path"
    );

    let tokio = "fn run(p: &str) { let _ = tokio::process::Command::new(p); }\n";
    assert_eq!(
        spawn_hits(Path::new("crates/mcp/src/stdio.rs"), tokio),
        vec![1]
    );
    assert!(spawn_hits(Path::new("crates/process/src/lib.rs"), tokio).is_empty());

    let in_test = "fn a() {}\n#[cfg(test)]\nmod tests {\n    fn b() { std::process::Command::new(\"git\"); }\n}\n";
    assert!(
        spawn_hits(Path::new("crates/git/src/cli.rs"), in_test).is_empty(),
        "Command::new inside #[cfg(test)] mod tests must not be reported"
    );
}

#[test]
fn ac03_b_clippy_bans_command_new() {
    let toml = std::fs::read_to_string(root().join("clippy.toml")).unwrap();
    let methods =
        toml_array(&toml, "disallowed-methods").expect("clippy.toml declares disallowed-methods");
    let entry = |path: &str| {
        regex::Regex::new(&format!(
            r#"\{{[^}}]*path\s*=\s*"{}"[^}}]*\}}"#,
            regex::escape(path)
        ))
        .unwrap()
        .find(&methods)
        .map(|m| m.as_str().to_owned())
    };
    assert!(
        entry("std::process::Command::new").is_some(),
        "disallowed-methods must ban std::process::Command::new"
    );
    let tokio = entry("tokio::process::Command::new")
        .expect("disallowed-methods must ban tokio::process::Command::new");
    assert!(
        regex::Regex::new(r"allow-invalid\s*=\s*true")
            .unwrap()
            .is_match(&tokio),
        "the tokio entry needs allow-invalid = true: {tokio}"
    );

    let types = toml_array(&toml, "disallowed-types")
        .map(|types| {
            regex::Regex::new(r#"path\s*=\s*"rumqttc::[\w:]+""#)
                .unwrap()
                .find_iter(&types)
                .count()
        })
        .unwrap_or(0);
    assert_eq!(types, 8, "the 8 rumqttc disallowed-types entries stay");
}

#[test]
fn ac03_c_only_process_allows_disallowed_methods() {
    let lib = std::fs::read_to_string(root().join("crates/process/src/lib.rs")).unwrap();
    let allow_inner =
        regex::Regex::new(r"#!\[\s*allow\s*\(\s*clippy::disallowed_methods\s*\)\s*\]").unwrap();
    assert!(
        allow_inner.is_match(&lib),
        "crates/process/src/lib.rs must carry #![allow(clippy::disallowed_methods)]"
    );

    assert_eq!(
        ungated_allows("#![allow(clippy::disallowed_methods)]\nfn a() {}\n"),
        vec![1]
    );
    assert!(
        ungated_allows("#![cfg_attr(test, allow(clippy::disallowed_methods))]\n").is_empty(),
        "a cfg(test)-gated allow is fine"
    );

    let mut offenders = Vec::new();
    for (path, src) in prod_sources() {
        if path.starts_with("crates/process/src") {
            continue;
        }
        for line in ungated_allows(&src) {
            offenders.push(format!("{}:{line}", path.display()));
        }
    }
    assert!(
        offenders.is_empty(),
        "allow(clippy::disallowed_methods) outside crates/process/src without cfg(test): {offenders:#?}"
    );
}
