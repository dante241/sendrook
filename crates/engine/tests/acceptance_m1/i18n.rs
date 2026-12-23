//! Fluent locales: parity en ⇄ vi, coverage of error/warning codes, fallback chain,
//! negotiation and locale discovery.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use sendrook_engine::i18n::{Translator, available, negotiate};
use sendrook_engine::{ERROR_CODES, WARNING_CODES};

fn locales() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../locales")
}

/// Message ids → value text (continuation lines joined) of one `.ftl` source.
/// Lines that are neither comment, blank, continuation nor `id = value` are errors.
fn parse_ftl(text: &str) -> Result<BTreeMap<String, String>, String> {
    let mut out = BTreeMap::new();
    let mut current: Option<String> = None;
    for (n, line) in text.lines().enumerate() {
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with(' ') || line.starts_with('\t') {
            let Some(id) = &current else {
                return Err(format!("line {}: continuation without message", n + 1));
            };
            let v = out.get_mut(id).unwrap_or_else(|| unreachable!());
            *v = format!("{v} {}", line.trim());
            continue;
        }
        let Some((id, value)) = line.split_once('=') else {
            return Err(format!("line {}: expected `id = value`", n + 1));
        };
        let id = id.trim();
        let bare = id.strip_prefix('-').unwrap_or(id);
        let valid = bare.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
            && bare
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
        if !valid {
            return Err(format!("line {}: bad message id `{id}`", n + 1));
        }
        if out
            .insert(id.to_string(), value.trim().to_string())
            .is_some()
        {
            return Err(format!("line {}: duplicate id `{id}`", n + 1));
        }
        current = Some(id.to_string());
    }
    Ok(out)
}

fn ftl_files(lang: &str) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for entry in fs::read_dir(locales().join(lang)).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == "ftl") {
            let name = path.file_name().unwrap().to_string_lossy().to_string();
            out.insert(name, fs::read_to_string(&path).unwrap());
        }
    }
    out
}

/// Ids present on one side only, per file: `file: id` lines.
fn parity(en: &BTreeMap<String, String>, vi: &BTreeMap<String, String>) -> Vec<String> {
    let mut problems = Vec::new();
    let names: BTreeSet<&String> = en.keys().chain(vi.keys()).collect();
    for name in names {
        let a = en
            .get(name)
            .map(|t| parse_ftl(t).unwrap())
            .unwrap_or_default();
        let b = vi
            .get(name)
            .map(|t| parse_ftl(t).unwrap())
            .unwrap_or_default();
        for id in a.keys().filter(|k| !b.contains_key(*k)) {
            problems.push(format!("{name}: {id} missing in vi"));
        }
        for id in b.keys().filter(|k| !a.contains_key(*k)) {
            problems.push(format!("{name}: {id} missing in en"));
        }
    }
    problems
}

/// Codes without a `.`→`-` key in the given `errors.ftl` text.
fn missing_codes<'a>(codes: &[&'a str], errors_ftl: &str) -> Vec<&'a str> {
    let ids = parse_ftl(errors_ftl).unwrap();
    codes
        .iter()
        .copied()
        .filter(|c| !ids.contains_key(&c.replace('.', "-")))
        .collect()
}

#[test]
fn ac18_a_locale_parity_en_vi() {
    let en = ftl_files("en");
    let vi = ftl_files("vi");
    assert!(!en.is_empty());
    assert_eq!(
        en.keys().collect::<Vec<_>>(),
        vi.keys().collect::<Vec<_>>(),
        "same .ftl files in en and vi"
    );
    for (lang, files) in [("en", &en), ("vi", &vi)] {
        for (name, text) in files {
            let ids = parse_ftl(text).unwrap_or_else(|e| panic!("{lang}/{name}: {e}"));
            for (id, value) in ids {
                assert!(!value.is_empty(), "{lang}/{name}: `{id}` is empty");
            }
        }
    }
    let problems = parity(&en, &vi);
    assert!(problems.is_empty(), "{problems:#?}");
}

#[test]
fn ac18_a_parity_failure_names_the_id() {
    let mut en = BTreeMap::new();
    en.insert(
        "app.ftl".to_string(),
        "app-title = A\napp-x = X\n".to_string(),
    );
    let mut vi = BTreeMap::new();
    vi.insert("app.ftl".to_string(), "app-title = A\n".to_string());
    let problems = parity(&en, &vi);
    assert_eq!(problems.len(), 1);
    assert!(problems[0].contains("app-x"), "{problems:?}");
}

#[test]
fn ac18_b_every_error_code_has_en_and_vi_key() {
    assert!(!ERROR_CODES.is_empty());
    assert!(!ERROR_CODES.contains(&"engine.unimplemented"));
    for code in [
        "workspace.path_outside",
        "workspace.read_only",
        "engine.invalid_move",
        "engine.undo_expired",
        "engine.no_response",
        "engine.bad_regex",
        "engine.settings_parse",
        "engine.invalid_tab",
        "format.json_invalid",
        "format.xml_invalid",
        "import.curl_not_curl",
        "import.curl_syntax",
        "import.curl_missing_url",
        "http.timeout",
        "http.connect",
    ] {
        assert!(ERROR_CODES.contains(&code), "ERROR_CODES lacks {code}");
    }
    for lang in ["en", "vi"] {
        let text = fs::read_to_string(locales().join(lang).join("errors.ftl")).unwrap();
        let missing = missing_codes(ERROR_CODES, &text);
        assert!(missing.is_empty(), "{lang}: {missing:?}");
    }
}

#[test]
fn ac18_f_every_warning_code_has_en_and_vi_key() {
    for code in ["import.curl_unsupported_option", "request.path_param_empty"] {
        assert!(WARNING_CODES.contains(&code), "WARNING_CODES lacks {code}");
    }
    for lang in ["en", "vi"] {
        let text = fs::read_to_string(locales().join(lang).join("errors.ftl")).unwrap();
        let missing = missing_codes(WARNING_CODES, &text);
        assert!(missing.is_empty(), "{lang}: {missing:?}");
    }
}

#[test]
fn ac18_g_removed_vi_key_is_reported_by_code() {
    let text = fs::read_to_string(locales().join("vi").join("errors.ftl")).unwrap();
    let stripped: String = text
        .lines()
        .filter(|l| {
            !l.split('=')
                .next()
                .is_some_and(|id| id.trim() == "request-path_param_empty")
        })
        .map(|l| format!("{l}\n"))
        .collect();
    assert_ne!(stripped, text, "vi/errors.ftl has request-path_param_empty");
    assert_eq!(
        missing_codes(WARNING_CODES, &stripped),
        vec!["request.path_param_empty"]
    );
}

#[test]
fn ac18_e_available_lists_every_locale_dir() {
    let dirs: BTreeSet<String> = fs::read_dir(locales())
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.is_dir())
        .map(|p| p.file_name().unwrap().to_string_lossy().to_string())
        .collect();
    let got: BTreeSet<String> = available().into_iter().map(String::from).collect();
    assert_eq!(got, dirs);
    assert!(got.contains("en") && got.contains("vi"));
}

#[test]
fn ac17_g_negotiate() {
    assert_eq!(negotiate(&["vi-VN"]), "vi");
    assert_eq!(negotiate(&["fr"]), "en");
    assert_eq!(negotiate(&["en-US"]), "en");
}

/// `text` of a `.ftl` file without message `id` (and its continuation lines).
fn without_message(text: &str, id: &str) -> String {
    let mut skipping = false;
    let mut out = String::new();
    for line in text.lines() {
        if !(line.starts_with(' ') || line.starts_with('\t')) {
            skipping = line.split_once('=').is_some_and(|(k, _)| k.trim() == id);
        }
        if !skipping {
            out.push_str(line);
            out.push('\n');
        }
    }
    out
}

/// Builds a copy of the translations crate against the repository locales with
/// `dropped` removed from `vi/errors.ftl`, and prints its `vi` rendering of `ids`.
fn vi_without(dropped: &str, ids: &[&str]) -> String {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let tmp = tempfile::tempdir().unwrap();
    for (lang, files) in [("en", ftl_files("en")), ("vi", ftl_files("vi"))] {
        let dir = tmp.path().join("locales").join(lang);
        fs::create_dir_all(&dir).unwrap();
        for (name, text) in files {
            let text = if lang == "vi" && name == "errors.ftl" {
                without_message(&text, dropped)
            } else {
                text
            };
            fs::write(dir.join(name), text).unwrap();
        }
    }
    let krate = tmp.path().join("crates/i18n");
    fs::create_dir_all(krate.join("src/bin")).unwrap();
    for file in ["build.rs", "src/lib.rs"] {
        fs::copy(repo.join("crates/i18n").join(file), krate.join(file)).unwrap();
    }
    fs::copy(repo.join("Cargo.lock"), krate.join("Cargo.lock")).unwrap();
    let root_manifest = fs::read_to_string(repo.join("Cargo.toml")).unwrap();
    let mut deps: String = root_manifest
        .lines()
        .filter(|l| l.starts_with("fluent-bundle ") || l.starts_with("unic-langid "))
        .map(|l| format!("{l}\n"))
        .collect();
    let model = dunce::canonicalize(repo.join("crates/model")).unwrap();
    deps.push_str(&format!(
        "sendrook-model = {{ path = '{}' }}\n",
        model.display()
    ));
    fs::write(
        krate.join("Cargo.toml"),
        format!(
            "[package]\nname = \"sendrook-i18n\"\nversion = \"0.0.0\"\nedition = \"2024\"\n\n\
             [dependencies]\n{deps}\n[workspace]\n"
        ),
    )
    .unwrap();
    fs::write(
        krate.join("src/bin/probe.rs"),
        "fn main() {\n    let t = sendrook_i18n::Translator::new(\"vi\");\n    \
         for id in std::env::args().skip(1) {\n        \
         println!(\"{}\", t.message(&id, &Default::default()));\n    }\n}\n",
    )
    .unwrap();
    let out = Command::new(std::env::var("CARGO").unwrap_or_else(|_| "cargo".into()))
        .args([
            "run",
            "-q",
            "--offline",
            "--bin",
            "probe",
            "--manifest-path",
        ])
        .arg(krate.join("Cargo.toml"))
        .arg("--")
        .args(ids)
        .env(
            "CARGO_TARGET_DIR",
            repo.join("target/acceptance-i18n-probe"),
        )
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

#[test]
fn ac17_d_translator_fallback_chain_never_empty() {
    let no_args = BTreeMap::new();
    let en = parse_ftl(&fs::read_to_string(locales().join("en/errors.ftl")).unwrap()).unwrap();
    let mut plain = en
        .iter()
        .filter(|(_, v)| !v.contains('{'))
        .map(|(id, _)| id.as_str());
    let (id, kept) = (
        plain
            .next()
            .expect("an errors.ftl message without placeables"),
        plain.next().expect("a second one"),
    );
    // No `fr` locale: falls back to English.
    assert_eq!(Translator::new("fr").message(id, &no_args), en[id]);
    // Id missing in `vi` only: the English sentence; ids `vi` has stay Vietnamese.
    let vi_kept = Translator::new("vi").message(kept, &no_args);
    assert_ne!(vi_kept, en[kept], "`{kept}` is translated in vi");
    assert_eq!(
        vi_without(id, &[id, kept]),
        format!("{}\n{vi_kept}\n", en[id])
    );
    // Unknown everywhere: the id itself.
    assert_eq!(
        Translator::new("vi").message("no-such-message-id", &no_args),
        "no-such-message-id"
    );
    assert_eq!(
        Translator::new("vi").error("no.such_code", &no_args),
        "no.such_code"
    );
}

#[test]
fn ac17_c_error_translated_with_args_without_isolation_marks() {
    let args = sendrook_http::HttpError::Timeout(100).args();
    for lang in ["en", "vi"] {
        let text = Translator::new(lang).error("http.timeout", &args);
        assert!(!text.is_empty());
        assert_ne!(text, "http.timeout", "{lang} has a sentence");
        assert!(!text.contains(['\u{2068}', '\u{2069}']), "{text:?}");
        assert!(text.contains("100"), "{lang}: args filled: {text}");
        assert!(!text.contains('{'), "{lang}: no raw placeable: {text}");
    }
    assert_ne!(
        Translator::new("en").error("http.timeout", &args),
        Translator::new("vi").error("http.timeout", &args)
    );
}

#[test]
fn ac17_h_menu_keys_exist() {
    for lang in ["en", "vi"] {
        let ids =
            parse_ftl(&fs::read_to_string(locales().join(lang).join("menu.ftl")).unwrap()).unwrap();
        for key in [
            "menu-edit",
            "menu-edit-undo",
            "menu-edit-redo",
            "menu-edit-cut",
            "menu-edit-copy",
            "menu-edit-paste",
            "menu-edit-select-all",
            "menu-app-quit",
        ] {
            assert!(ids.contains_key(key), "{lang}/menu.ftl lacks {key}");
        }
    }
}
