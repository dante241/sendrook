//! The login-shell PATH lookup leaves the app for sendrook-platform.

use std::collections::BTreeSet;

use super::super::{allowed, cargo_metadata, package};
use super::common::{code, read, repo_root, rust_files};

/// Code of every `.rs` file of the platform `shell` module (`shell.rs` or
/// `shell/`), with test regions after `#[cfg(test)]` cut off.
fn platform_shell_sources() -> Vec<String> {
    let src = repo_root().join("crates/platform/src");
    let mut files = Vec::new();
    if src.join("shell.rs").is_file() {
        files.push(src.join("shell.rs"));
    }
    rust_files(&src.join("shell"), &mut files);
    assert!(
        !files.is_empty(),
        "sendrook_platform::shell needs crates/platform/src/shell.rs or src/shell/mod.rs"
    );
    files
        .iter()
        .map(|p| {
            let source = code(&std::fs::read_to_string(p).expect("read shell module file"));
            source
                .split("#[cfg(test)]")
                .next()
                .unwrap_or_default()
                .to_owned()
        })
        .collect()
}

/// Normal `sendrook-*` dependencies of `crate_name` from cargo metadata.
fn internal_normal_deps(meta: &serde_json::Value, crate_name: &str) -> BTreeSet<String> {
    package(meta, crate_name)["dependencies"]
        .as_array()
        .expect("dependencies array")
        .iter()
        .filter(|d| d["kind"].is_null())
        .filter_map(|d| d["name"].as_str())
        .filter(|n| n.starts_with("sendrook-"))
        .map(str::to_owned)
        .collect()
}

/// The app reaches the process crate only through `sendrook-platform`: the app
/// depends on platform and not on process, platform depends on process, and
/// `allowed()` gives platform {model, process} and the app platform.
#[test]
fn moved_platform_app_reaches_process_only_through_platform() {
    let meta = cargo_metadata(true);
    let app = internal_normal_deps(&meta, "sendrook-app");
    assert!(
        app.contains("sendrook-platform"),
        "sendrook-app must depend on sendrook-platform: {app:?}"
    );
    assert!(
        !app.contains("sendrook-process"),
        "sendrook-app must not depend on sendrook-process directly: {app:?}"
    );
    let platform = internal_normal_deps(&meta, "sendrook-platform");
    assert!(
        platform.contains("sendrook-process"),
        "sendrook-platform must depend on sendrook-process: {platform:?}"
    );

    let allowed = allowed();
    assert_eq!(
        allowed.get("sendrook-platform"),
        Some(&BTreeSet::from([
            "sendrook-model",
            "sendrook-storage",
            "sendrook-process",
            "sendrook-proto-mqtt"
        ])),
        "allowed()[\"sendrook-platform\"]"
    );
    assert!(
        allowed
            .get("sendrook-app")
            .is_some_and(|deps| deps.contains("sendrook-platform")),
        "allowed()[\"sendrook-app\"] must contain sendrook-platform"
    );
}

/// `ARCHITECTURE.md` lists the crate in layer L6a, allowed {model, process}.
#[test]
fn moved_platform_is_an_l6a_row_of_the_architecture_table() {
    let doc = read("ARCHITECTURE.md");
    let row = doc
        .lines()
        .find(|l| {
            l.split('|')
                .nth(1)
                .is_some_and(|c| c.trim().trim_matches('`') == "sendrook-platform")
        })
        .expect("ARCHITECTURE.md crate table has a sendrook-platform row");
    let cells: Vec<&str> = row.split('|').map(str::trim).collect();
    assert_eq!(
        cells.get(2),
        Some(&"L6a"),
        "layer of sendrook-platform: {row}"
    );
    let deps: BTreeSet<&str> = cells
        .get(3)
        .expect("dependency column")
        .split(',')
        .map(|d| d.trim().trim_matches('`'))
        .collect();
    assert_eq!(
        deps,
        BTreeSet::from([
            "sendrook-model",
            "sendrook-storage",
            "sendrook-process",
            "sendrook-proto-mqtt"
        ]),
        "allowed dependencies of sendrook-platform: {row}"
    );
}

/// The architecture index puts `crates/platform/**` under the
/// `rust-composition-root` rule.
#[test]
fn moved_platform_is_scoped_to_the_composition_root_rule() {
    let index = read(".omp/rules/architecture-index.md");
    assert!(
        index
            .lines()
            .any(|l| l.contains("`crates/platform/**`") && l.contains("`rust-composition-root`")),
        ".omp/rules/architecture-index.md must map crates/platform/** to rust-composition-root"
    );
}

/// The manifest inherits its package metadata from the workspace, the
/// workspace declares the crate as a dependency key, and the dependency lists
/// in `m2_model.rs` and the app's `contract.rs` know the new crate.
#[test]
fn moved_platform_manifest_inherits_the_workspace_package_fields() {
    let manifest = read("crates/platform/Cargo.toml");
    for field in [
        "version",
        "edition",
        "rust-version",
        "license",
        "repository",
    ] {
        let line = format!("{field}.workspace = true");
        assert!(
            manifest.lines().any(|l| l.trim() == line),
            "crates/platform/Cargo.toml must set `{line}`"
        );
    }
    assert!(
        read("Cargo.toml")
            .contains(r#"sendrook-platform = { path = "crates/platform", version = "0.1.0" }"#),
        "[workspace.dependencies] must declare sendrook-platform"
    );
    for (file, list) in [
        ("crates/model/tests/m2_model.rs", "M12R_RUST_DEPS"),
        (
            "app/src-tauri/tests/acceptance_m2/contract.rs",
            "LATER_RUST_DEPS",
        ),
    ] {
        let source = read(file);
        let block = source
            .split_once(&format!("const {list}"))
            .and_then(|(_, rest)| rest.split_once("];"))
            .map(|(body, _)| body)
            .unwrap_or_else(|| panic!("{file} declares `const {list}`"));
        assert!(
            block.contains("\"sendrook-platform\""),
            "{file}: {list} must list sendrook-platform"
        );
    }
}

/// `sendrook_platform::shell` has a `pub struct ShellPath` with
/// `new() -> Arc<ShellPath>`, `prefetch(self: &Arc<Self>)` and
/// `get(&self) -> Option<String>`, keeps no mutable `static`, and asks the
/// shell through `login_shell_path`.
#[test]
fn moved_platform_shell_path_contract() {
    let lib = code(&read("crates/platform/src/lib.rs"));
    let decl = regex::Regex::new(r"\bpub\s+mod\s+shell\s*[;{]").expect("mod regex");
    assert!(
        decl.is_match(&lib),
        "crates/platform/src/lib.rs must declare `pub mod shell`"
    );

    let shell = platform_shell_sources().join("\n");
    let checks = [
        (r"\bpub\s+struct\s+ShellPath\b", "`pub struct ShellPath`"),
        (
            r"\bfn\s+new\s*\(\s*\)\s*->\s*(?:[\w:]+::)?Arc\s*<\s*(?:ShellPath|Self)\s*>",
            "`fn new() -> Arc<ShellPath>`",
        ),
        (
            r"\bfn\s+prefetch\s*\(\s*self\s*:\s*&\s*(?:[\w:]+::)?Arc\s*<\s*(?:ShellPath|Self)\s*>\s*,?\s*\)",
            "`fn prefetch(self: &Arc<Self>)`",
        ),
        (
            r"\bfn\s+get\s*\(\s*&\s*self\s*,?\s*\)\s*->\s*Option\s*<\s*String\s*>",
            "`fn get(&self) -> Option<String>`",
        ),
        (r"\blogin_shell_path\b", "a call to `login_shell_path`"),
    ];
    for (pattern, what) in checks {
        assert!(
            regex::Regex::new(pattern)
                .expect("shell regex")
                .is_match(&shell),
            "sendrook_platform::shell must contain {what}"
        );
    }
    let mutable_static = regex::Regex::new(
        r"\bstatic\s+(?:mut\s+\w+|\w+\s*:[^=;]*\b(?:OnceLock|OnceCell|LazyLock|Lazy|Mutex|RwLock|Cell|RefCell|Atomic\w*)\b)",
    )
    .expect("regex");
    assert!(
        !mutable_static.is_match(&shell),
        "sendrook_platform::shell must keep no mutable `static`"
    );
}

/// The app's `shell_path` module is gone, its rc-file daemon test lives in the
/// platform crate, and `lib.rs` uses `ShellPath` instead.
#[test]
fn moved_platform_app_uses_the_shell_path_of_platform() {
    let app_src = repo_root().join("app/src-tauri/src");
    for left in ["shell_path.rs", "shell_path"] {
        assert!(
            !app_src.join(left).exists(),
            "app/src-tauri/src/{left} must be deleted"
        );
    }

    let mut files = Vec::new();
    rust_files(&repo_root().join("crates/platform/src"), &mut files);
    assert!(
        files.iter().any(|p| std::fs::read_to_string(p)
            .expect("read platform source")
            .contains("fn a_daemon_left_by_an_rc_file_does_not_hide_the_path")),
        "test `a_daemon_left_by_an_rc_file_does_not_hide_the_path` must move to crates/platform/src"
    );

    let lib = code(&read("app/src-tauri/src/lib.rs"));
    assert!(
        !lib.contains("shell_path::"),
        "app/src-tauri/src/lib.rs still uses the app's shell_path module"
    );
    assert!(
        lib.contains("ShellPath"),
        "app/src-tauri/src/lib.rs must use sendrook_platform's ShellPath"
    );
    let squeezed: String = lib.chars().filter(|c| !c.is_whitespace()).collect();
    assert!(
        squeezed.contains(".prefetch()"),
        "app/src-tauri/src/lib.rs must call `prefetch()` on its ShellPath"
    );
    let value = command_path_fn_value(&squeezed)
        .expect("app/src-tauri/src/lib.rs must set `command_path_fn`");
    assert!(
        value.contains("Some(") && (value.contains(".get()") || value.contains("ShellPath::get")),
        "`command_path_fn` must be `Some(..)` of a function calling `ShellPath::get`: {value}"
    );
}

/// The expression given to `command_path_fn` (field init `:` or assignment `=`)
/// in whitespace-free `source`, up to the `,`, `;` or `}` that closes it.
fn command_path_fn_value(source: &str) -> Option<&str> {
    let (_, rest) = source
        .match_indices("command_path_fn")
        .map(|(i, m)| source.split_at(i + m.len()))
        .find(|(_, rest)| {
            (rest.starts_with(':') && !rest.starts_with("::"))
                || (rest.starts_with('=') && !rest.starts_with("=="))
        })?;
    let rest = &rest[1..];
    let mut depth = 0i32;
    for (i, c) in rest.char_indices() {
        match c {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' if depth == 0 => return Some(&rest[..i]),
            ')' | ']' | '}' => depth -= 1,
            ',' | ';' if depth == 0 => return Some(&rest[..i]),
            _ => {}
        }
    }
    Some(rest)
}
