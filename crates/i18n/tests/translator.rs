//! `Translator` lookups: requested language, then `en`, then the id itself; never
//! empty and never wrapped in Unicode isolation marks. `negotiate` maps tags to
//! an available language.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use fluent_syntax::ast::{Entry, Expression, InlineExpression, Pattern, PatternElement};
use fluent_syntax::parser;
use sendrook_i18n::{Translator, negotiate};

fn no_args() -> BTreeMap<String, String> {
    BTreeMap::new()
}

fn locales() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../locales")
}

/// The plain-text value of message `id` in `locales/<lang>/<area>.ftl`.
fn plain(lang: &str, area: &str, id: &str) -> String {
    let source = fs::read_to_string(locales().join(lang).join(format!("{area}.ftl"))).unwrap();
    let resource = parser::parse(source.as_str()).unwrap();
    for entry in resource.body {
        if let Entry::Message(message) = entry
            && message.id.name == id
        {
            let pattern = message.value.unwrap();
            return pattern
                .elements
                .iter()
                .map(|element| match element {
                    PatternElement::TextElement { value } => *value,
                    PatternElement::Placeable { .. } => panic!("`{id}` is not plain text"),
                })
                .collect();
        }
    }
    panic!("`{id}` not found in {lang}/{area}.ftl");
}

/// Variables written directly in the pattern (not inside a selector).
fn inline_variables<'s>(pattern: &Pattern<&'s str>) -> Vec<&'s str> {
    pattern
        .elements
        .iter()
        .filter_map(|element| match element {
            PatternElement::Placeable {
                expression: Expression::Inline(InlineExpression::VariableReference { id }),
            } => Some(id.name),
            _ => None,
        })
        .collect()
}

#[test]
fn negotiate_maps_region_tags_and_falls_back_to_en() {
    assert_eq!(negotiate(&["vi-VN"]), "vi");
    assert_eq!(negotiate(&["fr"]), "en");
}

#[test]
fn ac23_a_lang_is_the_negotiated_language() {
    assert_eq!(Translator::new("vi-VN").lang(), "vi");
    assert_eq!(Translator::new("vi").lang(), "vi");
    assert_eq!(Translator::new("en").lang(), "en");
    assert_eq!(Translator::new("xx").lang(), "en");
}

#[test]
fn message_uses_the_requested_language() {
    for lang in ["en", "vi"] {
        assert_eq!(
            Translator::new(lang).message("menu-edit", &no_args()),
            plain(lang, "menu", "menu-edit"),
            "{lang}"
        );
    }
}

#[test]
fn unknown_language_falls_back_to_en() {
    assert_eq!(
        Translator::new("fr").message("menu-edit", &no_args()),
        plain("en", "menu", "menu-edit")
    );
}

fn args(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect()
}

/// Engine args are strings; a count still picks the Fluent plural variant.
#[test]
fn template_strict_reads_singular_for_one_warning() {
    let en = Translator::new("en");
    let one = en.error("template.strict", &args(&[("count", "1")]));
    let two = en.error("template.strict", &args(&[("count", "2")]));
    assert!(one.starts_with("1 template problem;"), "{one}");
    assert!(two.starts_with("2 template problems;"), "{two}");
    let vi = Translator::new("vi").error("template.strict", &args(&[("count", "1")]));
    assert!(vi.contains("1 cảnh báo") && !vi.contains("lỗi"), "{vi}");
}

/// The CLI mock lines read "1 example" / "1 operation", and plural for other counts.
#[test]
fn cli_mock_counts_use_the_plural_variant() {
    let en = Translator::new("en");
    let listen = |ops: &str, ex: &str| {
        en.message(
            "cli-mock-listening",
            &args(&[
                ("url", "http://127.0.0.1:4010"),
                ("operations", ops),
                ("examples", ex),
            ]),
        )
    };
    let one = listen("1", "1");
    assert!(one.ends_with("(1 operation, 1 example)"), "{one}");
    let many = listen("0", "2");
    assert!(many.ends_with("(0 operations, 2 examples)"), "{many}");
    let reload = en.message(
        "cli-mock-reload",
        &args(&[("operations", "1"), ("examples", "3")]),
    );
    assert_eq!(reload, "Reloaded: 1 operation, 3 examples");
}

/// `vars.env_file_invalid` names the broken line when the engine sends one.
#[test]
fn env_file_invalid_names_the_line_when_given() {
    for lang in ["en", "vi"] {
        let t = Translator::new(lang);
        let path = ("path", "ci.env");
        let with = t.error("vars.env_file_invalid", &args(&[path, ("line", "17")]));
        let without = t.error("vars.env_file_invalid", &args(&[path]));
        assert!(
            with.contains("ci.env") && with.contains("17"),
            "{lang}: {with}"
        );
        assert!(without.contains("ci.env"), "{lang}: {without}");
        assert_ne!(with, without, "{lang}");
        let other = t.error("vars.env_file_invalid", &args(&[path, ("line", "1")]));
        assert!(other.contains(" 1"), "{lang}: {other}");
    }
}

/// Message ids of `locales/<lang>/<area>.ftl` (none when the file does not exist).
fn ids(lang: &str, area: &str) -> Vec<String> {
    let Ok(source) = fs::read_to_string(locales().join(lang).join(format!("{area}.ftl"))) else {
        return Vec::new();
    };
    let resource = parser::parse(source.as_str()).unwrap();
    resource
        .body
        .into_iter()
        .filter_map(|entry| match entry {
            Entry::Message(message) => Some(message.id.name.to_owned()),
            _ => None,
        })
        .collect()
}

/// Every `en` message id that `lang` does not define renders as the `en` sentence
/// (`fr` defines none, so it exercises every id).
#[test]
fn id_missing_in_the_language_falls_back_to_the_en_sentence() {
    let en = Translator::new("en");
    let mut checked = 0;
    for entry in fs::read_dir(locales().join("en")).unwrap() {
        let path = entry.unwrap().path();
        let area = path.file_stem().unwrap().to_str().unwrap().to_owned();
        for lang in ["vi", "fr"] {
            let defined = ids(lang, &area);
            let t = Translator::new(lang);
            for id in ids("en", &area).iter().filter(|id| !defined.contains(id)) {
                let english = en.message(id, &no_args());
                assert_ne!(&english, id, "en lacks `{id}`");
                assert_eq!(t.message(id, &no_args()), english, "{lang}: `{id}`");
                checked += 1;
            }
        }
    }
    assert!(checked > 0);
}

#[test]
fn id_missing_everywhere_falls_back_to_the_id() {
    for lang in ["en", "vi", "fr"] {
        let t = Translator::new(lang);
        assert_eq!(t.message("no-such-message", &no_args()), "no-such-message");
        assert_eq!(t.error("no.such_code", &no_args()), "no.such_code");
    }
}

#[test]
fn error_looks_up_the_code_with_dots_turned_into_dashes() {
    let mut args = BTreeMap::new();
    args.insert("addr".to_owned(), "127.0.0.1:9".to_owned());
    args.insert("message".to_owned(), "refused".to_owned());
    for lang in ["en", "vi"] {
        let t = Translator::new(lang);
        for code in ["http.connect", "request.path_param_empty"] {
            let translated = t.error(code, &args);
            assert_ne!(translated, code, "{lang}: no key for {code}");
            assert_eq!(
                translated,
                t.message(&code.replace('.', "-"), &args),
                "{lang}"
            );
        }
    }
}

#[test]
fn every_message_is_non_empty_without_isolation_marks_and_fills_args() {
    for lang in ["en", "vi"] {
        let t = Translator::new(lang);
        for entry in fs::read_dir(locales().join(lang)).unwrap() {
            let path = entry.unwrap().path();
            let source = fs::read_to_string(&path).unwrap();
            let resource = parser::parse(source.as_str()).unwrap();
            for entry in resource.body {
                let Entry::Message(message) = entry else {
                    continue;
                };
                let id = message.id.name;
                let variables = message
                    .value
                    .as_ref()
                    .map(inline_variables)
                    .unwrap_or_default();
                let args: BTreeMap<String, String> = variables
                    .iter()
                    .map(|name| (name.to_string(), format!("[{name}]")))
                    .collect();
                let text = t.message(id, &args);
                assert!(!text.trim().is_empty(), "{lang}: `{id}` is empty");
                assert!(
                    !text.contains(['\u{2068}', '\u{2069}']),
                    "{lang}: `{id}` has isolation marks: {text:?}"
                );
                for value in args.values() {
                    assert!(
                        text.contains(value.as_str()),
                        "{lang}: `{id}` lacks {value}: {text:?}"
                    );
                }
            }
        }
    }
}
