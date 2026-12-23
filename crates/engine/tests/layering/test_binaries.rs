//! Keeps the number of integration-test binaries flat: every package with test
//! sources lists its `[[test]]` roots explicitly (`autotests = false`), every
//! test source file is compiled into one of those roots, acceptance roots need
//! the `acceptance` feature, and the target count stays under the ceilings.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Component, Path, PathBuf};

use regex::Regex;

use super::cargo_metadata;

const ENGINE: &str = "sendrook-engine";
const ENGINE_MAX_TARGETS: usize = 6;
const WORKSPACE_MAX_TARGETS: usize = 30;

/// One `[[test]]` block of a manifest.
struct TestTarget {
    name: String,
    path: Option<String>,
    required_features: Vec<String>,
}

/// The parts of a package manifest the guard needs.
struct Manifest {
    autotests_off: bool,
    tests: Vec<TestTarget>,
}

fn unquote(value: &str) -> String {
    value.trim().trim_matches('"').to_string()
}

fn parse_manifest(text: &str) -> Manifest {
    let mut manifest = Manifest {
        autotests_off: false,
        tests: Vec::new(),
    };
    let mut section = String::new();
    for raw in text.lines() {
        let line = raw.split('#').next().unwrap_or("").trim();
        if line.starts_with('[') {
            section = line.to_string();
            if section == "[[test]]" {
                manifest.tests.push(TestTarget {
                    name: String::new(),
                    path: None,
                    required_features: Vec::new(),
                });
            }
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let (key, value) = (key.trim(), value.trim());
        match section.as_str() {
            "[package]" if key == "autotests" => manifest.autotests_off = value == "false",
            "[[test]]" => {
                let target = manifest.tests.last_mut().expect("inside a [[test]] block");
                match key {
                    "name" => target.name = unquote(value),
                    "path" => target.path = Some(unquote(value)),
                    "required-features" => {
                        target.required_features = value
                            .trim_start_matches('[')
                            .trim_end_matches(']')
                            .split(',')
                            .map(unquote)
                            .filter(|f| !f.is_empty())
                            .collect();
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
    manifest
}

/// `tests/*.rs` and `tests/*/main.rs` of a package: what Cargo would build as
/// separate binaries without `autotests = false`.
fn test_sources(package_dir: &Path) -> BTreeSet<PathBuf> {
    let mut sources = BTreeSet::new();
    let Ok(entries) = fs::read_dir(package_dir.join("tests")) else {
        return sources;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            let main = path.join("main.rs");
            if main.is_file() {
                sources.insert(normalize(&main));
            }
        } else if path.extension().is_some_and(|e| e == "rs") {
            sources.insert(normalize(&path));
        }
    }
    sources
}

/// Lexically resolves `.` and `..` so paths reached through `#[path]` compare
/// equal to the listed ones.
fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other),
        }
    }
    out
}

/// Every file compiled into the binary rooted at `root`: follows
/// `#[path = "…"] mod x;` (relative to the containing file's folder) and plain
/// `mod x;` (from the folder of a mod-rs style file, or `<stem>/` otherwise).
fn reached_from(root: &Path, reached: &mut BTreeSet<PathBuf>) {
    let path_attr = Regex::new(r#"^\s*#\[path\s*=\s*"([^"]+)"\]\s*(.*)$"#).unwrap();
    let mod_decl = Regex::new(r"^\s*(?:pub(?:\([^)]*\))?\s+)?mod\s+(\w+)\s*;").unwrap();
    let mut stack = vec![(normalize(root), true)];
    while let Some((file, owns_dir)) = stack.pop() {
        if !reached.insert(file.clone()) {
            continue;
        }
        let Ok(text) = fs::read_to_string(&file) else {
            continue;
        };
        let folder = file.parent().unwrap_or(Path::new("")).to_path_buf();
        let child_dir = if owns_dir {
            folder.clone()
        } else {
            folder.join(file.file_stem().unwrap_or_default())
        };
        let mut pending: Option<String> = None;
        // Open `[` of a multi-line attribute still being read.
        let mut attr_depth = 0i32;
        for line in text.lines() {
            if attr_depth > 0 {
                attr_depth += bracket_balance(line);
                continue;
            }
            let mut rest = line.to_string();
            if let Some(caps) = path_attr.captures(line) {
                pending = Some(caps[1].to_string());
                rest = caps[2].to_string();
            }
            if let Some(caps) = mod_decl.captures(&rest) {
                match pending.take() {
                    Some(target) => stack.push((normalize(&folder.join(target)), true)),
                    None => {
                        let name = &caps[1];
                        let flat = child_dir.join(format!("{name}.rs"));
                        if flat.is_file() {
                            stack.push((normalize(&flat), false));
                        } else {
                            stack.push((normalize(&child_dir.join(name).join("mod.rs")), true));
                        }
                    }
                }
            } else if rest.trim_start().starts_with("#[") {
                attr_depth = bracket_balance(&rest).max(0);
            } else if !rest.trim().is_empty() && !rest.trim_start().starts_with("//") {
                pending = None;
            }
        }
    }
}

fn bracket_balance(line: &str) -> i32 {
    line.chars()
        .map(|c| match c {
            '[' => 1,
            ']' => -1,
            _ => 0,
        })
        .sum()
}

/// `path` under `root` with `/` separators on every OS.
fn relative(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .components()
        .map(|c| c.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

/// Test-binary layout violations of `packages` (name, package folder) inside
/// the workspace at `root`.
fn layout_violations(root: &Path, packages: &[(String, PathBuf)]) -> Vec<String> {
    let mut problems = Vec::new();
    let mut total = 0;
    for (name, dir) in packages {
        let sources = test_sources(dir);
        let manifest_path = dir.join("Cargo.toml");
        let text = fs::read_to_string(&manifest_path)
            .unwrap_or_else(|e| panic!("read {}: {e}", manifest_path.display()));
        let manifest = parse_manifest(&text);
        total += manifest.tests.len();
        if sources.is_empty() && manifest.tests.is_empty() {
            continue;
        }
        if !manifest.autotests_off {
            problems.push(format!(
                "{name} ({}): has test sources but no `autotests = false` in [package]",
                relative(root, &manifest_path)
            ));
        }
        let mut reached = BTreeSet::new();
        for target in &manifest.tests {
            if target.name == "acceptance"
                && !target.required_features.iter().any(|f| f == "acceptance")
            {
                problems.push(format!(
                    "{name}: [[test]] `acceptance` lacks required-features = [\"acceptance\"]"
                ));
            }
            let root_file = match &target.path {
                Some(path) => dir.join(path),
                None => {
                    let flat = dir.join("tests").join(format!("{}.rs", target.name));
                    if flat.is_file() {
                        flat
                    } else {
                        dir.join("tests").join(&target.name).join("main.rs")
                    }
                }
            };
            reached_from(&root_file, &mut reached);
        }
        for source in sources.difference(&reached) {
            problems.push(format!(
                "{} ({name}): not reached from any [[test]] root",
                relative(root, source)
            ));
        }
        if name == ENGINE && manifest.tests.len() > ENGINE_MAX_TARGETS {
            problems.push(format!(
                "{name} has {} test targets (max {ENGINE_MAX_TARGETS})",
                manifest.tests.len()
            ));
        }
    }
    if total > WORKSPACE_MAX_TARGETS {
        problems.push(format!(
            "workspace has {total} test targets (max {WORKSPACE_MAX_TARGETS})"
        ));
    }
    problems
}

/// A throwaway workspace whose packages are written from (path, content) pairs.
struct FakeWorkspace {
    dir: tempfile::TempDir,
    packages: Vec<(String, PathBuf)>,
}

impl FakeWorkspace {
    fn new() -> Self {
        Self {
            dir: tempfile::tempdir().unwrap(),
            packages: Vec::new(),
        }
    }

    fn package(&mut self, name: &str, rel_dir: &str, files: &[(&str, &str)]) -> &mut Self {
        let dir = self.dir.path().join(rel_dir);
        for (path, content) in files {
            let file = dir.join(path);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, content).unwrap();
        }
        self.packages.push((name.to_string(), dir));
        self
    }

    fn violations(&self) -> Vec<String> {
        layout_violations(self.dir.path(), &self.packages)
    }
}

const ENGINE_MANIFEST: &str = "[package]\nname = \"sendrook-engine\"\nautotests = false\n\n[features]\nacceptance = []\n\n[[test]]\nname = \"it\"\npath = \"tests/it/main.rs\"\n\n[[test]]\nname = \"acceptance\"\npath = \"tests/acceptance_m5a/main.rs\"\nrequired-features = [\"acceptance\"]\n";

const IT_ROOT: &str = "#[path = \"../a.rs\"]\nmod a;\n";

const ACCEPTANCE_ROOT: &str = "#![cfg(feature = \"acceptance\")]\nmod m6a;\n#[path = \"../acceptance_m3/main.rs\"]\nmod m3;\n";

fn engine_files() -> Vec<(&'static str, &'static str)> {
    vec![
        ("Cargo.toml", ENGINE_MANIFEST),
        ("tests/it/main.rs", IT_ROOT),
        ("tests/a.rs", "#[test]\nfn a() {}\n"),
        ("tests/acceptance_m5a/main.rs", ACCEPTANCE_ROOT),
        ("tests/acceptance_m5a/m6a.rs", "mod reports;\n"),
        (
            "tests/acceptance_m5a/m6a/reports.rs",
            "#[test]\nfn r() {}\n",
        ),
        ("tests/acceptance_m3/main.rs", "mod common;\nmod flow;\n"),
        ("tests/acceptance_m3/common.rs", "pub fn helper() {}\n"),
        ("tests/acceptance_m3/flow.rs", "#[test]\nfn f() {}\n"),
    ]
}

fn manifest_with_targets(name: &str, count: usize) -> String {
    let mut text = format!("[package]\nname = \"{name}\"\nautotests = false\n");
    for i in 0..count {
        text.push_str(&format!(
            "\n[[test]]\nname = \"t{i}\"\npath = \"tests/t{i}.rs\"\n"
        ));
    }
    text
}

fn has(problems: &[String], parts: &[&str]) -> bool {
    problems
        .iter()
        .any(|p| parts.iter().all(|part| p.contains(part)))
}

#[test]
fn ac01_c_missing_autotests_fails() {
    let manifest = ENGINE_MANIFEST.replace("autotests = false\n", "");
    let mut files = engine_files();
    files[0].1 = &manifest;
    let mut ws = FakeWorkspace::new();
    ws.package(ENGINE, "crates/engine", &files);
    let problems = ws.violations();
    assert!(
        has(&problems, &["sendrook-engine", "autotests"]),
        "{problems:?}"
    );
}

#[test]
fn ac01_d_acceptance_without_feature_fails() {
    let manifest = ENGINE_MANIFEST.replace("required-features = [\"acceptance\"]\n", "");
    let mut files = engine_files();
    files[0].1 = &manifest;
    let mut ws = FakeWorkspace::new();
    ws.package(ENGINE, "crates/engine", &files);
    let problems = ws.violations();
    assert!(
        has(
            &problems,
            &["sendrook-engine", "acceptance", "required-features"]
        ),
        "{problems:?}"
    );
}

#[test]
fn ac01_f_unlisted_file_fails() {
    let mut files = engine_files();
    files.push(("tests/x.rs", "#[test]\nfn x() {}\n"));
    let mut ws = FakeWorkspace::new();
    ws.package(ENGINE, "crates/engine", &files);
    let problems = ws.violations();
    assert!(
        has(
            &problems,
            &[
                "crates/engine/tests/x.rs",
                "sendrook-engine",
                "not reached from any [[test]] root"
            ]
        ),
        "{problems:?}"
    );
}

#[test]
fn ac01_f_orphan_main_fails() {
    let mut files = engine_files();
    files.push(("tests/y/main.rs", "#[test]\nfn y() {}\n"));
    let mut ws = FakeWorkspace::new();
    ws.package(ENGINE, "crates/engine", &files);
    let problems = ws.violations();
    assert!(
        has(
            &problems,
            &[
                "crates/engine/tests/y/main.rs",
                "sendrook-engine",
                "not reached from any [[test]] root"
            ]
        ),
        "{problems:?}"
    );
}

#[test]
fn ac01_f_path_include_counts_as_reached() {
    // `tests/shared.rs` is only pulled in by `#[path]` from a non-root file.
    let mut files = engine_files();
    files[2].1 = "#[path = \"shared.rs\"]\nmod shared;\n#[test]\nfn a() {}\n";
    files.push(("tests/shared.rs", "pub fn helper() {}\n"));
    let mut ws = FakeWorkspace::new();
    ws.package(ENGINE, "crates/engine", &files);
    let problems = ws.violations();
    assert!(problems.is_empty(), "{problems:?}");
}

#[test]
fn ac01_g_too_many_targets_fails() {
    let engine = manifest_with_targets(ENGINE, ENGINE_MAX_TARGETS + 1);
    let mut ws = FakeWorkspace::new();
    ws.package(ENGINE, "crates/engine", &[("Cargo.toml", &engine)]);
    let problems = ws.violations();
    assert!(
        has(&problems, &["sendrook-engine", "7 test targets"]),
        "{problems:?}"
    );

    let a = manifest_with_targets("sendrook-a", 16);
    let b = manifest_with_targets("sendrook-b", 15);
    let mut ws = FakeWorkspace::new();
    ws.package("sendrook-a", "crates/a", &[("Cargo.toml", &a)]);
    ws.package("sendrook-b", "crates/b", &[("Cargo.toml", &b)]);
    let problems = ws.violations();
    assert!(
        has(&problems, &["workspace", "31 test targets"]),
        "{problems:?}"
    );
}

#[test]
fn ac01_e_workspace_layout_holds() {
    let meta = cargo_metadata(true);
    let root = PathBuf::from(meta["workspace_root"].as_str().expect("workspace_root"));
    let packages: Vec<(String, PathBuf)> = meta["packages"]
        .as_array()
        .expect("packages")
        .iter()
        .map(|p| {
            let manifest = PathBuf::from(p["manifest_path"].as_str().expect("manifest_path"));
            (
                p["name"].as_str().expect("name").to_string(),
                manifest.parent().unwrap().to_path_buf(),
            )
        })
        .collect();
    let problems = layout_violations(&root, &packages);
    assert!(
        problems.is_empty(),
        "test binary layout violations:\n{}",
        problems.join("\n")
    );
}
