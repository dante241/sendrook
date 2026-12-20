//! Code snippets, UC66 part A: HTTPie, wget, PHP ext-curl, Kotlin OkHttp (AC-10).

use crate::common;

use std::path::{Path, PathBuf};

use sendrook_import::export::snippet;
use sendrook_model::{
    Diagnostic, HeaderOrigin, HeaderOriginKind, RawLang, RequestSettings, ResolvedBody,
    ResolvedHeader, ResolvedRequest, Snippet, SnippetLang,
};

/// The languages of this part.
const LANGS: [SnippetLang; 4] = [
    SnippetLang::Httpie,
    SnippetLang::Wget,
    SnippetLang::Php,
    SnippetLang::Kotlin,
];

/// The seven sample requests of AC-09/AC-10.
const CASES: [&str; 7] = [
    "get",
    "json_post",
    "form_dup_keys",
    "multipart_file",
    "binary",
    "unicode_quotes",
    "head",
];

/// The hard string of AC-09.b.
const HARD: &str = "a\"b\\c$d{e}\né";

/// Absolute root the sample file paths live under (goldens hold absolute paths).
fn root() -> PathBuf {
    PathBuf::from("/work/shop")
}

fn case(name: &str) -> ResolvedRequest {
    common::cases(&root())
        .into_iter()
        .find(|(n, _)| *n == name)
        .unwrap_or_else(|| panic!("no sample case {name}"))
        .1
}

fn raw_post(text: &str) -> ResolvedRequest {
    ResolvedRequest {
        method: "POST".into(),
        url: "https://api.example.com/notes".into(),
        params: vec![],
        headers: vec![ResolvedHeader {
            name: "Content-Type".into(),
            value: "text/plain".into(),
            origin: HeaderOrigin {
                kind: HeaderOriginKind::Request,
                id: None,
                name: None,
            },
        }],
        disabled_auto_headers: vec![],
        body: ResolvedBody::Raw {
            lang: RawLang::Text,
            text: text.into(),
        },
        settings: RequestSettings::default().effective(),
        auth: Default::default(),
    }
}

fn render(lang: SnippetLang, req: &ResolvedRequest) -> Snippet {
    snippet::render(lang, req)
}

fn has_warning(warnings: &[Diagnostic], code: &str, args: &[(&str, &str)]) -> bool {
    warnings.iter().any(|w| {
        w.code == code
            && args
                .iter()
                .all(|(k, v)| w.args.get(*k).map(String::as_str) == Some(*v))
    })
}

/// Compares `actual` with `fixtures/snippet/<lang>/<case>.txt`; `SENDROOK_BLESS=1` rewrites it.
fn assert_text_golden(lang: SnippetLang, case: &str, actual: &str) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/snippet")
        .join(lang.id())
        .join(format!("{case}.txt"));
    if std::env::var_os("SENDROOK_BLESS").is_some_and(|v| v == "1") {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, actual).unwrap();
        return;
    }
    let want = std::fs::read_to_string(&path).unwrap_or_else(|e| {
        panic!(
            "{}: {e} (run with SENDROOK_BLESS=1 to create it)",
            path.display()
        )
    });
    assert_eq!(actual, want, "golden {}", path.display());
}

// ---- oracles: decode every string literal of a snippet back to its value ----

/// POSIX shell words of `text` (`'…'`, `"…"`, `\` escapes, `$'…'`, line continuations,
/// `#` comments).
fn shell_words(text: &str) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut words = Vec::new();
    let mut cur: Option<String> = None;
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        match c {
            '#' if cur.is_none() => {
                while i < chars.len() && chars[i] != '\n' {
                    i += 1;
                }
                continue;
            }
            c if c.is_whitespace() || c == '|' || c == ';' => {
                if let Some(w) = cur.take() {
                    words.push(w);
                }
            }
            '\\' => {
                if let Some(&n) = chars.get(i + 1) {
                    if n != '\n' {
                        cur.get_or_insert_default().push(n);
                    }
                    i += 1;
                }
            }
            '\'' => {
                let w = cur.get_or_insert_default();
                i += 1;
                while i < chars.len() && chars[i] != '\'' {
                    w.push(chars[i]);
                    i += 1;
                }
            }
            '$' if chars.get(i + 1) == Some(&'\'') => {
                let w = cur.get_or_insert_default();
                i += 2;
                while i < chars.len() && chars[i] != '\'' {
                    if chars[i] == '\\' {
                        i += 1;
                        match chars.get(i) {
                            Some('n') => w.push('\n'),
                            Some('t') => w.push('\t'),
                            Some('r') => w.push('\r'),
                            Some(&o) => w.push(o),
                            None => {}
                        }
                    } else {
                        w.push(chars[i]);
                    }
                    i += 1;
                }
            }
            '"' => {
                let w = cur.get_or_insert_default();
                i += 1;
                while i < chars.len() && chars[i] != '"' {
                    if chars[i] == '\\' && matches!(chars.get(i + 1), Some('$' | '`' | '"' | '\\'))
                    {
                        i += 1;
                    } else if chars[i] == '$' || chars[i] == '`' {
                        // Unescaped expansion: not a literal.
                        w.push('\u{FFFD}');
                        i += 1;
                        continue;
                    }
                    w.push(chars[i]);
                    i += 1;
                }
            }
            c => cur.get_or_insert_default().push(c),
        }
        i += 1;
    }
    if let Some(w) = cur {
        words.push(w);
    }
    words
}

/// Whether some shell word of `text` carries `value` whole (the word itself, or after
/// an `--option=` prefix).
fn shell_carries(text: &str, value: &str) -> bool {
    shell_words(text).iter().any(|w| {
        w == value || w.ends_with(&format!("={value}")) || w.ends_with(&format!(":{value}"))
    })
}

/// Values of PHP single-quoted literals: only `\\` and `\'` are escapes.
fn php_literals(text: &str) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        match chars[i] {
            '"' => {
                // Skip double-quoted strings so their content is not mistaken for quotes.
                i += 1;
                while i < chars.len() && chars[i] != '"' {
                    if chars[i] == '\\' {
                        i += 1;
                    }
                    i += 1;
                }
            }
            '/' if chars.get(i + 1) == Some(&'/') => {
                while i < chars.len() && chars[i] != '\n' {
                    i += 1;
                }
            }
            '#' => {
                while i < chars.len() && chars[i] != '\n' {
                    i += 1;
                }
            }
            '\'' => {
                let mut s = String::new();
                i += 1;
                while i < chars.len() && chars[i] != '\'' {
                    if chars[i] == '\\' && matches!(chars.get(i + 1), Some('\\' | '\'')) {
                        i += 1;
                    }
                    s.push(chars[i]);
                    i += 1;
                }
                out.push(s);
            }
            _ => {}
        }
        i += 1;
    }
    out
}

/// Values of Kotlin `"…"` literals (not raw `"""`); `None` for a literal with an
/// unescaped `$` template or an unknown escape.
fn kotlin_literals(text: &str) -> Vec<Option<String>> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        match chars[i] {
            '/' if chars.get(i + 1) == Some(&'/') => {
                while i < chars.len() && chars[i] != '\n' {
                    i += 1;
                }
            }
            '\'' => {
                // Char literal: `'x'` or `'\x'`.
                i += if chars.get(i + 1) == Some(&'\\') {
                    3
                } else {
                    2
                };
            }
            '"' if chars.get(i + 1) == Some(&'"') && chars.get(i + 2) == Some(&'"') => {
                i += 3;
                while i + 2 < chars.len()
                    && !(chars[i] == '"' && chars[i + 1] == '"' && chars[i + 2] == '"')
                {
                    i += 1;
                }
                i += 2;
                out.push(None);
            }
            '"' => {
                let mut s = Some(String::new());
                i += 1;
                while i < chars.len() && chars[i] != '"' {
                    let c = chars[i];
                    if c == '\\' {
                        i += 1;
                        let decoded = match chars.get(i) {
                            Some('n') => Some('\n'),
                            Some('r') => Some('\r'),
                            Some('t') => Some('\t'),
                            Some('b') => Some('\u{8}'),
                            Some('\\') => Some('\\'),
                            Some('"') => Some('"'),
                            Some('\'') => Some('\''),
                            Some('$') => Some('$'),
                            Some('u') => {
                                let hex: String =
                                    chars[i + 1..(i + 5).min(chars.len())].iter().collect();
                                i += 4;
                                u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32)
                            }
                            _ => None,
                        };
                        match (decoded, s.as_mut()) {
                            (Some(d), Some(v)) => v.push(d),
                            _ => s = None,
                        }
                    } else if c == '$'
                        && chars
                            .get(i + 1)
                            .is_some_and(|n| *n == '{' || n.is_alphabetic() || *n == '_')
                    {
                        s = None;
                    } else if let Some(v) = s.as_mut() {
                        v.push(c);
                    }
                    i += 1;
                }
                out.push(s);
            }
            _ => {}
        }
        i += 1;
    }
    out
}

fn carries(lang: SnippetLang, text: &str, value: &str) -> bool {
    match lang {
        SnippetLang::Httpie | SnippetLang::Wget => shell_carries(text, value),
        SnippetLang::Php => php_literals(text).iter().any(|s| s == value),
        SnippetLang::Kotlin => kotlin_literals(text)
            .iter()
            .any(|s| s.as_deref() == Some(value)),
        other => panic!("no oracle for {other:?}"),
    }
}

// ---- AC-10.a: golden text, 4 languages × 7 cases ----

fn golden(lang: SnippetLang) {
    for name in CASES {
        let text = render(lang, &case(name)).text;
        assert_text_golden(lang, name, &text);
    }
}

#[test]
fn ac_10_a_httpie_matches_golden() {
    golden(SnippetLang::Httpie);
}

#[test]
fn ac_10_a_wget_matches_golden() {
    golden(SnippetLang::Wget);
}

#[test]
fn ac_10_a_php_matches_golden() {
    golden(SnippetLang::Php);
}

#[test]
fn ac_10_a_kotlin_matches_golden() {
    golden(SnippetLang::Kotlin);
}

// ---- AC-10.c: hard literals decode back to the original ----

#[test]
fn ac_10_c_hard_body_decodes_in_every_language() {
    let req = raw_post(HARD);
    for lang in LANGS {
        let text = render(lang, &req).text;
        assert!(
            carries(lang, &text, HARD),
            "{}: no literal decodes to {HARD:?}\n{text}",
            lang.id()
        );
    }
}

#[test]
fn ac_10_c_unicode_quotes_case_decodes_in_every_language() {
    let req = case("unicode_quotes");
    let ResolvedBody::Raw { text: body, .. } = &req.body else {
        panic!("unicode_quotes has a raw body");
    };
    for lang in LANGS {
        let text = render(lang, &req).text;
        assert!(
            carries(lang, &text, body),
            "{}: body literal lost\n{text}",
            lang.id()
        );
    }
}

#[test]
fn ac_10_c_kotlin_escapes_dollar() {
    let text = render(SnippetLang::Kotlin, &raw_post("price $5")).text;
    assert!(text.contains(r#""price \$5""#), "{text}");
}

#[test]
fn ac_10_c_php_single_quotes_escape_only_backslash_and_quote() {
    let text = render(SnippetLang::Php, &raw_post(r"it's \ ok")).text;
    assert!(text.contains(r"'it\'s \\ ok'"), "{text}");
    let text = render(SnippetLang::Php, &raw_post("a\"b$c\nd")).text;
    assert!(text.contains("'a\"b$c\nd'"), "{text}");
}

// ---- AC-10.d: edges ----

#[test]
fn ac_10_d_wget_multipart_is_setting_unsupported() {
    let s = render(SnippetLang::Wget, &case("multipart_file"));
    assert!(
        has_warning(
            &s.warnings,
            "export.setting_unsupported",
            &[("lang", "wget"), ("setting", "multipart")]
        ),
        "{:?}",
        s.warnings
    );
}

#[test]
fn ac_10_d_httpie_digest_uses_auth_type_with_masked_password() {
    let s = render(SnippetLang::Httpie, &case("digest"));
    assert!(s.text.contains("-A digest -a 'alice:***'"), "{}", s.text);
    assert!(!s.text.contains("s3cret"), "{}", s.text);
}
