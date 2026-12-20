//! Code snippets, UC66 part B: Java HttpClient, C# HttpClient, Swift URLSession (AC-10).

use crate::common;

use std::path::{Path, PathBuf};

use sendrook_import::export::snippet;
use sendrook_model::{
    Diagnostic, HeaderOrigin, HeaderOriginKind, RawLang, RequestSettings, ResolvedBody,
    ResolvedHeader, ResolvedRequest, Snippet, SnippetLang, WireAuth,
};

/// The languages of this part.
const LANGS: [SnippetLang; 3] = [SnippetLang::Java, SnippetLang::Csharp, SnippetLang::Swift];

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

fn user_header(name: &str, value: &str) -> ResolvedHeader {
    ResolvedHeader {
        name: name.into(),
        value: value.into(),
        origin: HeaderOrigin {
            kind: HeaderOriginKind::Request,
            id: None,
            name: None,
        },
    }
}

fn raw_post(text: &str) -> ResolvedRequest {
    ResolvedRequest {
        method: "POST".into(),
        url: "https://api.example.com/notes".into(),
        params: vec![],
        headers: vec![user_header("Content-Type", "text/plain")],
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

/// Compares `actual` with `fixtures/snippet/<lang>/<case>.txt`; `SENDROOK_BLESS=1`
/// rewrites the file first, the comparison always runs.
fn assert_text_golden(lang: SnippetLang, case: &str, actual: &str) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/snippet")
        .join(lang.id())
        .join(format!("{case}.txt"));
    if std::env::var_os("SENDROOK_BLESS").is_some_and(|v| v == "1") {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, actual).unwrap();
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

/// Skips a `//` line comment or `/* */` block comment starting at `i`; the index after it.
fn skip_comment(chars: &[char], i: usize) -> Option<usize> {
    match (chars.get(i), chars.get(i + 1)) {
        (Some('/'), Some('/')) => {
            let mut j = i;
            while j < chars.len() && chars[j] != '\n' {
                j += 1;
            }
            Some(j)
        }
        (Some('/'), Some('*')) => {
            let mut j = i + 2;
            while j + 1 < chars.len() && !(chars[j] == '*' && chars[j + 1] == '/') {
                j += 1;
            }
            Some(j + 2)
        }
        _ => None,
    }
}

fn hex_char(chars: &[char], from: usize, len: usize) -> Option<char> {
    let hex: String = chars.get(from..from + len)?.iter().collect();
    u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32)
}

/// Values of Java `"…"` literals; `None` for text blocks or unknown escapes.
fn java_literals(text: &str) -> Vec<Option<String>> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if let Some(next) = skip_comment(&chars, i) {
            i = next;
            continue;
        }
        match chars[i] {
            '\'' => {
                // Char literal.
                i += if chars.get(i + 1) == Some(&'\\') {
                    4
                } else {
                    3
                };
                continue;
            }
            '"' if chars.get(i + 1) == Some(&'"') && chars.get(i + 2) == Some(&'"') => {
                i += 3;
                while i + 2 < chars.len()
                    && !(chars[i] == '"' && chars[i + 1] == '"' && chars[i + 2] == '"')
                {
                    i += 1;
                }
                i += 3;
                out.push(None);
                continue;
            }
            '"' => {
                let mut s = Some(String::new());
                i += 1;
                while i < chars.len() && chars[i] != '"' {
                    let c = chars[i];
                    let decoded = if c == '\\' {
                        i += 1;
                        match chars.get(i) {
                            Some('n') => Some('\n'),
                            Some('r') => Some('\r'),
                            Some('t') => Some('\t'),
                            Some('b') => Some('\u{8}'),
                            Some('f') => Some('\u{c}'),
                            Some('s') => Some(' '),
                            Some('0') => Some('\0'),
                            Some('\\') => Some('\\'),
                            Some('"') => Some('"'),
                            Some('\'') => Some('\''),
                            Some('u') => {
                                let d = hex_char(&chars, i + 1, 4);
                                i += 4;
                                d
                            }
                            _ => None,
                        }
                    } else if c == '\n' {
                        None
                    } else {
                        Some(c)
                    };
                    match (decoded, s.as_mut()) {
                        (Some(d), Some(v)) => v.push(d),
                        _ => s = None,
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

/// Values of C# literals: verbatim `@"…"` (`""` is `"`) and regular `"…"`; `None` for
/// interpolated (`$`) or raw (`"""`) strings and unknown escapes.
fn csharp_literals(text: &str) -> Vec<Option<String>> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if let Some(next) = skip_comment(&chars, i) {
            i = next;
            continue;
        }
        let c = chars[i];
        if c == '\'' {
            i += if chars.get(i + 1) == Some(&'\\') {
                4
            } else {
                3
            };
            continue;
        }
        let interpolated = c == '$' && matches!(chars.get(i + 1), Some('"' | '@'))
            || c == '@' && chars.get(i + 1) == Some(&'$');
        let verbatim = c == '@' && chars.get(i + 1) == Some(&'"');
        if interpolated || verbatim {
            let at = chars[i..].iter().position(|&x| x == '"').map(|p| i + p);
            let Some(start) = at else { break };
            let is_verbatim = chars[i..start].contains(&'@');
            let mut s = String::new();
            let mut j = start + 1;
            while j < chars.len() {
                if chars[j] == '"' {
                    if is_verbatim && chars.get(j + 1) == Some(&'"') {
                        s.push('"');
                        j += 2;
                        continue;
                    }
                    break;
                }
                if !is_verbatim && chars[j] == '\\' {
                    j += 1;
                }
                s.push(chars[j]);
                j += 1;
            }
            out.push(if interpolated { None } else { Some(s) });
            i = j + 1;
            continue;
        }
        if c == '"' && chars.get(i + 1) == Some(&'"') && chars.get(i + 2) == Some(&'"') {
            i += 3;
            while i + 2 < chars.len()
                && !(chars[i] == '"' && chars[i + 1] == '"' && chars[i + 2] == '"')
            {
                i += 1;
            }
            i += 3;
            out.push(None);
            continue;
        }
        if c == '"' {
            let mut s = Some(String::new());
            i += 1;
            while i < chars.len() && chars[i] != '"' {
                let c = chars[i];
                let decoded = if c == '\\' {
                    i += 1;
                    match chars.get(i) {
                        Some('n') => Some('\n'),
                        Some('r') => Some('\r'),
                        Some('t') => Some('\t'),
                        Some('0') => Some('\0'),
                        Some('a') => Some('\u{7}'),
                        Some('b') => Some('\u{8}'),
                        Some('f') => Some('\u{c}'),
                        Some('v') => Some('\u{b}'),
                        Some('\\') => Some('\\'),
                        Some('"') => Some('"'),
                        Some('\'') => Some('\''),
                        Some('u') => {
                            let d = hex_char(&chars, i + 1, 4);
                            i += 4;
                            d
                        }
                        _ => None,
                    }
                } else if c == '\n' {
                    None
                } else {
                    Some(c)
                };
                match (decoded, s.as_mut()) {
                    (Some(d), Some(v)) => v.push(d),
                    _ => s = None,
                }
                i += 1;
            }
            out.push(s);
        }
        i += 1;
    }
    out
}

/// Values of Swift `"…"` and raw `#"…"#` literals; `None` for a literal with an
/// interpolation (`\(`, `\#(`), multi-line `"""` literals or unknown escapes.
fn swift_literals(text: &str) -> Vec<Option<String>> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if let Some(next) = skip_comment(&chars, i) {
            i = next;
            continue;
        }
        let hashes = chars[i..].iter().take_while(|&&c| c == '#').count();
        let q = i + hashes;
        if chars.get(q) != Some(&'"') {
            i += 1;
            continue;
        }
        if chars.get(q + 1) == Some(&'"') && chars.get(q + 2) == Some(&'"') {
            i = q + 3;
            while i + 2 < chars.len()
                && !(chars[i] == '"' && chars[i + 1] == '"' && chars[i + 2] == '"')
            {
                i += 1;
            }
            i += 3 + hashes;
            out.push(None);
            continue;
        }
        // Escapes start with `\` followed by `hashes` `#`s.
        let mut s = Some(String::new());
        let mut j = q + 1;
        while let Some(&c) = chars.get(j) {
            if c == '"' && chars[j + 1..].iter().take_while(|&&x| x == '#').count() >= hashes {
                j += 1 + hashes;
                break;
            }
            let escape =
                c == '\\' && chars[j + 1..].iter().take_while(|&&x| x == '#').count() >= hashes;
            if escape {
                j += 1 + hashes;
                let decoded = match chars.get(j) {
                    Some('n') => Some('\n'),
                    Some('r') => Some('\r'),
                    Some('t') => Some('\t'),
                    Some('0') => Some('\0'),
                    Some('\\') => Some('\\'),
                    Some('"') => Some('"'),
                    Some('\'') => Some('\''),
                    Some('u') if chars.get(j + 1) == Some(&'{') => {
                        let end = chars[j..].iter().position(|&x| x == '}').map(|p| j + p);
                        let d = end.and_then(|e| hex_char(&chars, j + 2, e - j - 2));
                        j = end.unwrap_or(j);
                        d
                    }
                    _ => None, // `\(` interpolation or unknown escape.
                };
                match (decoded, s.as_mut()) {
                    (Some(d), Some(v)) => v.push(d),
                    _ => s = None,
                }
            } else if c == '\n' {
                s = None;
            } else if let Some(v) = s.as_mut() {
                v.push(c);
            }
            j += 1;
        }
        out.push(s);
        i = j;
    }
    out
}

fn carries(lang: SnippetLang, text: &str, value: &str) -> bool {
    let literals = match lang {
        SnippetLang::Java => java_literals(text),
        SnippetLang::Csharp => csharp_literals(text),
        SnippetLang::Swift => swift_literals(text),
        other => panic!("no oracle for {other:?}"),
    };
    literals.iter().any(|s| s.as_deref() == Some(value))
}

// ---- AC-10.b: golden text, 3 languages × 7 cases ----

fn golden(lang: SnippetLang) {
    for name in CASES {
        let text = render(lang, &case(name)).text;
        assert_text_golden(lang, name, &text);
    }
}

#[test]
fn ac_10_b_java_matches_golden() {
    golden(SnippetLang::Java);
}

#[test]
fn ac_10_b_csharp_matches_golden() {
    golden(SnippetLang::Csharp);
}

#[test]
fn ac_10_b_swift_matches_golden() {
    golden(SnippetLang::Swift);
}

// ---- AC-10.c: hard literals decode back to the original ----

#[test]
fn ac_10_c_hard_body_decodes_in_java_csharp_swift() {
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
fn ac_10_c_csharp_verbatim_doubles_quotes() {
    let text = render(SnippetLang::Csharp, &raw_post(r#"say "hi""#)).text;
    assert!(text.contains(r#"@"say ""hi""""#), "{text}");
}

#[test]
fn ac_10_c_swift_backslash_paren_is_not_interpolation() {
    let body = r"total \(x) done";
    let text = render(SnippetLang::Swift, &raw_post(body)).text;
    assert!(
        carries(SnippetLang::Swift, &text, body),
        "no literal decodes to {body:?}\n{text}"
    );
}

// ---- AC-10.d: Java restricted headers → comment + warning ----

fn assert_java_restricted(name: &str, value: &str) {
    let mut req = case("get");
    req.headers.push(user_header(name, value));
    let s = render(SnippetLang::Java, &req);
    assert!(
        has_warning(
            &s.warnings,
            "export.header_unsupported",
            &[("lang", "java"), ("name", name)]
        ),
        "{name}: {:?}",
        s.warnings
    );
    assert!(
        s.text
            .lines()
            .any(|l| l.trim_start().starts_with("//") && l.contains(name)),
        "{name}: no comment line naming the header\n{}",
        s.text
    );
    assert!(
        !s.text.contains(&format!(".header(\"{name}\"")),
        "{name}: still set with .header(...)\n{}",
        s.text
    );
}

#[test]
fn ac_10_d_java_host_header_is_comment_and_warning() {
    assert_java_restricted("Host", "api.example.com");
}

#[test]
fn ac_10_d_java_connection_header_is_comment_and_warning() {
    assert_java_restricted("Connection", "keep-alive");
}

#[test]
fn ac_10_d_java_content_length_header_is_comment_and_warning() {
    assert_java_restricted("Content-Length", "0");
}

// ---- AR-83 ----

/// A Digest-authenticated GET whose password only the transport may know.
fn digest_request(password: &str) -> ResolvedRequest {
    ResolvedRequest {
        method: "GET".into(),
        url: "https://api.example.com/secure".into(),
        params: vec![],
        headers: vec![],
        disabled_auto_headers: vec![],
        body: ResolvedBody::None,
        settings: RequestSettings::default().effective(),
        auth: WireAuth::Digest {
            username: "alice".into(),
            password: password.into(),
            algorithm: None,
            qop: None,
        },
    }
}

fn assert_auth_secret_absent(lang: SnippetLang) {
    let password = "pw-Zq81-never-export";
    let s = render(lang, &digest_request(password));
    assert!(!s.text.is_empty(), "{}: empty snippet", lang.id());
    assert!(!s.text.contains(password), "{}:\n{}", lang.id(), s.text);
}

/// AR-83: "History và export tự che giá trị secret và token auth (`***`)."
#[test]
fn ar_83_export_never_contains_auth_secret_java() {
    assert_auth_secret_absent(SnippetLang::Java);
}

/// AR-83: "History và export tự che giá trị secret và token auth (`***`)."
#[test]
fn ar_83_export_never_contains_auth_secret_csharp() {
    assert_auth_secret_absent(SnippetLang::Csharp);
}

/// AR-83: "History và export tự che giá trị secret và token auth (`***`)."
#[test]
fn ar_83_export_never_contains_auth_secret_swift() {
    assert_auth_secret_absent(SnippetLang::Swift);
}
