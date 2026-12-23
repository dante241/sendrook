//! Locale parity: every message id of `locales/en/<area>.ftl` exists in
//! `locales/vi/<area>.ftl` and vice versa, every file parses as Fluent and no
//! message has an empty value; `available()` lists every locale directory, and a
//! copy of this crate built against a locales tree with an extra `fr/` directory
//! (and a message only `en` defines) lists `fr` and renders that message in `vi`
//! as the `en` sentence, without any code change.
#![allow(clippy::disallowed_methods)]

use std::collections::BTreeSet;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

use fluent_syntax::ast::{Entry, Pattern, PatternElement};
use fluent_syntax::parser;

fn locales() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../locales")
}

/// File stems of the `.ftl` files in `locales/<lang>/`.
fn areas(lang: &str) -> BTreeSet<String> {
    fs::read_dir(locales().join(lang))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "ftl"))
        .map(|path| path.file_stem().unwrap().to_str().unwrap().to_owned())
        .collect()
}

fn blank(pattern: &Pattern<&str>) -> bool {
    pattern.elements.iter().all(|element| match element {
        PatternElement::TextElement { value } => value.trim().is_empty(),
        PatternElement::Placeable { .. } => false,
    })
}

/// Message ids of `source`, plus one problem per syntax error or empty value.
fn ids(name: &str, source: &str, problems: &mut Vec<String>) -> BTreeSet<String> {
    let resource = match parser::parse(source) {
        Ok(resource) => resource,
        Err((resource, errors)) => {
            for error in errors {
                problems.push(format!("{name}: syntax error {error:?}"));
            }
            resource
        }
    };
    let mut ids = BTreeSet::new();
    for entry in resource.body {
        if let Entry::Message(message) = entry {
            let id = message.id.name.to_owned();
            if message.value.as_ref().is_none_or(blank) {
                problems.push(format!("{name}: `{id}` has an empty value"));
            }
            ids.insert(id);
        }
    }
    ids
}

/// Problems of one area: syntax errors, empty values and ids present in only one language.
fn check(area: &str, en: &str, vi: &str) -> Vec<String> {
    let mut problems = Vec::new();
    let en_ids = ids(&format!("en/{area}.ftl"), en, &mut problems);
    let vi_ids = ids(&format!("vi/{area}.ftl"), vi, &mut problems);
    for id in en_ids.difference(&vi_ids) {
        problems.push(format!(
            "`{id}` is in en/{area}.ftl but missing from vi/{area}.ftl"
        ));
    }
    for id in vi_ids.difference(&en_ids) {
        problems.push(format!(
            "`{id}` is in vi/{area}.ftl but missing from en/{area}.ftl"
        ));
    }
    problems
}

#[test]
fn en_and_vi_have_the_same_message_ids_and_valid_values() {
    let mut problems = Vec::new();
    let en_areas = areas("en");
    let vi_areas = areas("vi");
    for area in en_areas.symmetric_difference(&vi_areas) {
        problems.push(format!("{area}.ftl exists in only one of en, vi"));
    }
    for area in en_areas.intersection(&vi_areas) {
        let en = fs::read_to_string(locales().join("en").join(format!("{area}.ftl"))).unwrap();
        let vi = fs::read_to_string(locales().join("vi").join(format!("{area}.ftl"))).unwrap();
        problems.extend(check(area, &en, &vi));
    }
    assert!(problems.is_empty(), "{problems:#?}");
}

#[test]
fn a_key_only_in_en_is_reported_by_id() {
    let problems = check("app", "app-ok = Ok\napp-x = X\n", "app-ok = Được\n");
    assert_eq!(problems.len(), 1, "{problems:#?}");
    assert!(problems[0].contains("app-x"), "{problems:#?}");
}

#[test]
fn a_syntax_error_is_reported() {
    let problems = check("app", "app-ok = Ok\n", "app-ok = Được\napp-ok {\n");
    assert!(!problems.is_empty());
}

#[test]
fn an_empty_value_is_reported_by_id() {
    let problems = check(
        "app",
        "app-ok = Ok\napp-y =\n    .title = T\n",
        "app-ok = Được\napp-y =\n    .title = T\n",
    );
    assert!(!problems.is_empty());
    assert!(
        problems.iter().all(|p| p.contains("app-y")),
        "{problems:#?}"
    );
}

#[test]
fn available_lists_every_locale_directory() {
    let mut dirs: Vec<String> = fs::read_dir(locales())
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.is_dir())
        .map(|path| path.file_name().unwrap().to_str().unwrap().to_owned())
        .collect();
    dirs.sort();
    let mut available = sendrook_i18n::available();
    available.sort_unstable();
    assert_eq!(available, dirs);
    assert!(available.contains(&"en"));
    assert!(available.contains(&"vi"));
}

/// Message defined only in the `en` locales of the probe copy.
const EN_ONLY_ID: &str = "probe-en-only";
const EN_ONLY_TEXT: &str = "Only in English";

fn copy_dir(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).unwrap();
        }
    }
}

/// Builds and runs an example of a copy of this crate (unchanged manifest, build
/// script and sources) placed in a scratch workspace laid out like the repository,
/// whose `locales/` is the repository's plus `fr/app.ftl` and `EN_ONLY_ID` appended
/// to `en/errors.ftl`. Prints `available()` joined by `,`, then
/// `Translator::new("vi")`'s `EN_ONLY_ID` message.
fn build_probe() -> String {
    let crate_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    // Two levels up, taken lexically: a canonical Windows path is verbatim (`\\?\C:\…`)
    // and stops resolving once the manifest appends `/`-separated members to it.
    let repo = crate_dir.ancestors().nth(2).unwrap().to_path_buf();
    let scratch = Path::new(env!("CARGO_TARGET_TMPDIR")).join("i18n-added-locale");
    let ws = scratch.join("ws");
    if ws.exists() {
        fs::remove_dir_all(&ws).unwrap();
    }

    let copy = ws.join("crates/i18n");
    fs::create_dir_all(&copy).unwrap();
    for name in ["Cargo.toml", "build.rs"] {
        fs::copy(crate_dir.join(name), copy.join(name)).unwrap();
    }
    copy_dir(&crate_dir.join("src"), &copy.join("src"));
    fs::create_dir_all(copy.join("examples")).unwrap();
    fs::write(
        copy.join("examples/probe.rs"),
        format!(
            "fn main() {{\n    \
             let args = std::collections::BTreeMap::new();\n    \
             println!(\"{{}}\", sendrook_i18n::available().join(\",\"));\n    \
             println!(\"{{}}\", sendrook_i18n::Translator::new(\"vi\").message({EN_ONLY_ID:?}, &args));\n\
             }}\n"
        ),
    )
    .unwrap();

    let locales = ws.join("locales");
    copy_dir(&repo.join("locales"), &locales);
    fs::create_dir_all(locales.join("fr")).unwrap();
    fs::write(locales.join("fr/app.ftl"), "probe-fr = Bonjour\n").unwrap();
    let en_errors = locales.join("en/errors.ftl");
    let mut source = fs::read_to_string(&en_errors).unwrap();
    source.push_str(&format!("\n{EN_ONLY_ID} = {EN_ONLY_TEXT}\n"));
    fs::write(en_errors, source).unwrap();

    // Root manifest: the repository's, with the copy as the only member and every
    // path dependency pointing back into the repository. The repository path is written
    // with `/`: a `\` would start an escape inside a TOML basic string.
    let repo_dir = repo.to_string_lossy().replace('\\', "/");
    let manifest: String = fs::read_to_string(repo.join("Cargo.toml"))
        .unwrap()
        .lines()
        .map(|line| {
            if line.trim_start().starts_with("members") {
                "members = [\"crates/i18n\"]\n".to_owned()
            } else {
                let repo_path = format!("path = \"{repo_dir}/");
                format!("{}\n", line.replace("path = \"", &repo_path))
            }
        })
        .collect();
    fs::write(ws.join("Cargo.toml"), manifest).unwrap();
    fs::copy(repo.join("Cargo.lock"), ws.join("Cargo.lock")).unwrap();

    let cargo = env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let output = Command::new(cargo)
        .args(["run", "--offline", "--quiet", "--example", "probe"])
        .current_dir(&ws)
        .env("CARGO_TARGET_DIR", scratch.join("target"))
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "probe build failed:\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

fn probe() -> &'static str {
    static OUTPUT: OnceLock<String> = OnceLock::new();
    OUTPUT.get_or_init(build_probe)
}

#[test]
fn a_locale_directory_added_without_code_changes_is_available() {
    let available: Vec<&str> = probe().lines().next().unwrap().split(',').collect();
    for lang in ["en", "fr", "vi"] {
        assert!(available.contains(&lang), "{lang} not in {available:?}");
    }
}

#[test]
fn a_message_missing_in_vi_renders_the_en_sentence() {
    assert_eq!(probe().lines().nth(1), Some(EN_ONLY_TEXT));
}
