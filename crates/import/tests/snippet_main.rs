//! UC17 snippets: `rust-reqwest`, `js-fetch`, `python-requests`, `go-nethttp` (AC-09).
//!
//! String literals are checked with per-language decoding oracles (`scan`), so the tests
//! assert what a literal *means*, not how a writer chose to spell it.

use crate::common;

use std::path::{Path, PathBuf};

use sendrook_import::export::snippet;
use sendrook_model::{
    ClientCert, HeaderOrigin, HeaderOriginKind, RawLang, RequestSettings, ResolvedBody,
    ResolvedHeader, ResolvedPart, ResolvedPartValue, ResolvedRequest, Snippet, SnippetLang,
    WireAuth,
};

/// The seven AC-09 sample cases (names from `common::cases`).
const CASES: [&str; 7] = [
    "get",
    "json_post",
    "form_dup_keys",
    "multipart_file",
    "binary",
    "unicode_quotes",
    "head",
];

/// Workspace root the golden cases and the AC-09.d requests resolve file paths against.
const ROOT: &str = "/work/shop";

/// AC-09.b body: quote, backslash, `$`, braces, newline, non-ASCII.
const TRICKY: &str = "a\"b\\c$d{e}\né";

// ---- request builders ----

fn request(
    method: &str,
    url: &str,
    headers: &[(&str, &str)],
    body: ResolvedBody,
) -> ResolvedRequest {
    ResolvedRequest {
        method: method.into(),
        url: url.into(),
        params: vec![],
        headers: headers
            .iter()
            .map(|(name, value)| ResolvedHeader {
                name: (*name).into(),
                value: (*value).into(),
                origin: HeaderOrigin {
                    kind: HeaderOriginKind::Request,
                    id: None,
                    name: None,
                },
            })
            .collect(),
        disabled_auto_headers: vec![],
        body,
        settings: RequestSettings::default().effective(),
        auth: WireAuth::None,
    }
}

fn get() -> ResolvedRequest {
    request(
        "GET",
        "https://api.example.com/items",
        &[],
        ResolvedBody::None,
    )
}

fn tricky_body() -> ResolvedRequest {
    request(
        "POST",
        "https://api.example.com/notes",
        &[("Content-Type", "text/plain")],
        ResolvedBody::Raw {
            lang: RawLang::Text,
            text: TRICKY.into(),
        },
    )
}

fn form_a1_a2() -> ResolvedRequest {
    request(
        "POST",
        "https://api.example.com/form",
        &[],
        ResolvedBody::FormUrlencoded(vec![("a".into(), "1".into()), ("a".into(), "2".into())]),
    )
}

fn file_path() -> PathBuf {
    common::under(Path::new(ROOT), "files/r.png")
}

fn multipart_file() -> ResolvedRequest {
    request(
        "POST",
        "https://api.example.com/upload",
        &[],
        ResolvedBody::Multipart(vec![ResolvedPart {
            name: "file".into(),
            value: ResolvedPartValue::File {
                path: file_path(),
                file_name: "r.png".into(),
                content_type: Some("image/png".into()),
            },
        }]),
    )
}

fn binary_file() -> ResolvedRequest {
    request(
        "PUT",
        "https://api.example.com/blobs/1",
        &[],
        ResolvedBody::Binary(file_path()),
    )
}

// ---- assertions ----

fn golden(lang: SnippetLang, case: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/snippet")
        .join(lang.id())
        .join(format!("{case}.txt"))
}

/// Every AC-09 case renders exactly its golden; `SENDROOK_BLESS=1` first (re)writes
/// non-empty output, the comparison runs either way.
fn assert_goldens(lang: SnippetLang) {
    let cases = common::cases(Path::new(ROOT));
    let mut failures = Vec::new();
    for name in CASES {
        let (_, req) = cases
            .iter()
            .find(|(n, _)| *n == name)
            .unwrap_or_else(|| panic!("common::cases has no {name}"));
        let text = snippet::render(lang, req).text;
        let path = golden(lang, name);
        if std::env::var_os("SENDROOK_BLESS").is_some_and(|v| v == "1") && !text.is_empty() {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, &text).unwrap();
        }
        match std::fs::read_to_string(&path) {
            Ok(want) if want == text => {}
            Ok(want) => failures.push(format!(
                "{name}: differs\n--- want\n{want}\n--- got\n{text}"
            )),
            Err(e) => failures.push(format!("{}: {e}", path.display())),
        }
    }
    assert!(
        failures.is_empty(),
        "{}:\n{}",
        lang.id(),
        failures.join("\n")
    );
}

fn assert_has_literal(lang: SnippetLang, req: &ResolvedRequest, want: &str) {
    let text = snippet::render(lang, req).text;
    let scan = scan(lang, &text);
    assert!(
        scan.literals.iter().any(|l| l == want),
        "{}: no string literal decoding to {want:?}; literals {:?}\n{text}",
        lang.id(),
        scan.literals
    );
}

/// `a=1&a=2` kept in order with the duplicate: either as consecutive literals
/// `"a", "1", "a", "2"` (native list/pairs API) or as one pre-encoded literal `a=1&a=2`.
fn assert_form_order_kept(lang: SnippetLang) {
    let text = snippet::render(lang, &form_a1_a2()).text;
    let literals = scan(lang, &text).literals;
    let pairs = literals.windows(4).any(|w| w == ["a", "1", "a", "2"]);
    let encoded = literals.iter().any(|l| l.contains("a=1&a=2"));
    assert!(
        pairs || encoded,
        "{}: form a=1&a=2 lost order/duplicate; literals {literals:?}\n{text}",
        lang.id()
    );
}

fn assert_warning(snippet: &Snippet, code: &str, args: &[(&str, &str)]) {
    let found = snippet.warnings.iter().any(|w| {
        w.code == code
            && args
                .iter()
                .all(|(k, v)| w.args.get(*k).map(String::as_str) == Some(*v))
    });
    assert!(found, "no {code} {args:?} in {:?}", snippet.warnings);
}

// ---- per-language clauses a–d ----

macro_rules! language_tests {
    ($module:ident, $lang:expr) => {
        mod $module {
            use super::*;

            const LANG: SnippetLang = $lang;

            #[test]
            fn ac_09_a_seven_cases_match_golden() {
                assert_goldens(LANG);
            }

            #[test]
            fn ac_09_b_body_literal_decodes_to_original() {
                assert_has_literal(LANG, &tricky_body(), TRICKY);
            }

            #[test]
            fn ac_09_c_form_duplicate_keys_keep_order() {
                assert_form_order_kept(LANG);
            }

            #[test]
            fn ac_09_d_multipart_file_uses_absolute_path() {
                assert_has_literal(LANG, &multipart_file(), file_path().to_str().unwrap());
            }

            #[test]
            fn ac_09_d_binary_uses_absolute_path() {
                assert_has_literal(LANG, &binary_file(), file_path().to_str().unwrap());
            }
        }
    };
}

language_tests!(rust_reqwest, SnippetLang::RustReqwest);
language_tests!(js_fetch, SnippetLang::JsFetch);
language_tests!(python_requests, SnippetLang::PythonRequests);
language_tests!(go_nethttp, SnippetLang::GoNethttp);

// ---- AR-83 ----

const SECRET: &str = "s3cret";
/// AR-83: "History và export tự che giá trị secret và token auth (`***`)".
/// The auth-derived Digest password never appears in the snippet.
fn assert_no_auth_secret(lang: SnippetLang) {
    let text = snippet::render(lang, &with_digest()).text;
    assert!(!text.is_empty(), "{}: nothing rendered", lang.id());
    assert!(
        !text.contains(SECRET),
        "{}: {SECRET} leaked:\n{text}",
        lang.id()
    );
}

/// AR-83: "History và export tự che giá trị secret và token auth (`***`)".
#[test]
fn ar_83_export_never_contains_auth_secret_rust_reqwest() {
    assert_no_auth_secret(SnippetLang::RustReqwest);
}

/// AR-83: "History và export tự che giá trị secret và token auth (`***`)".
#[test]
fn ar_83_export_never_contains_auth_secret_js_fetch() {
    assert_no_auth_secret(SnippetLang::JsFetch);
}

/// AR-83: "History và export tự che giá trị secret và token auth (`***`)".
#[test]
fn ar_83_export_never_contains_auth_secret_python_requests() {
    assert_no_auth_secret(SnippetLang::PythonRequests);
}

/// AR-83: "History và export tự che giá trị secret và token auth (`***`)".
#[test]
fn ar_83_export_never_contains_auth_secret_go_nethttp() {
    assert_no_auth_secret(SnippetLang::GoNethttp);
}

// ---- AC-09.c example ----

#[test]
fn ac_09_c_example_python_data_list_of_tuples() {
    let text = snippet::render(SnippetLang::PythonRequests, &form_a1_a2()).text;
    assert!(
        text.contains(r#"data=[("a", "1"), ("a", "2")]"#),
        "python form must be a list of tuples:\n{text}"
    );
}

// ---- AC-09.e edges ----

fn with_client_cert() -> ResolvedRequest {
    let mut req = get();
    req.settings.client_cert = Some(ClientCert::new("/work/shop/c.pem", "/work/shop/k.pem"));
    req
}

fn with_digest() -> ResolvedRequest {
    let mut req = get();
    req.auth = WireAuth::Digest {
        username: "alice".into(),
        password: SECRET.into(),
        algorithm: None,
        qop: None,
    };
    req
}

#[test]
fn ac_09_e_edge_js_fetch_client_cert_warns_setting_unsupported() {
    let out = snippet::render(SnippetLang::JsFetch, &with_client_cert());
    assert_warning(
        &out,
        "export.setting_unsupported",
        &[("lang", "js-fetch"), ("setting", "client_cert")],
    );
}

#[test]
fn ac_09_e_edge_js_fetch_client_cert_adds_comment() {
    let plain = scan(
        SnippetLang::JsFetch,
        &snippet::render(SnippetLang::JsFetch, &get()).text,
    );
    let text = snippet::render(SnippetLang::JsFetch, &with_client_cert()).text;
    let cert = scan(SnippetLang::JsFetch, &text);
    assert!(
        cert.comments > plain.comments,
        "client cert must add a comment:\n{text}"
    );
}

#[test]
fn ac_09_e_edge_rust_reqwest_digest_warns_auth_unsupported() {
    let out = snippet::render(SnippetLang::RustReqwest, &with_digest());
    assert_warning(
        &out,
        "export.auth_unsupported",
        &[("lang", "rust-reqwest"), ("auth", "digest")],
    );
}

#[test]
fn ac_09_e_edge_rust_reqwest_digest_adds_comment() {
    let lang = SnippetLang::RustReqwest;
    let plain = scan(lang, &snippet::render(lang, &get()).text);
    let text = snippet::render(lang, &with_digest()).text;
    let digest = scan(lang, &text);
    assert!(
        digest.comments > plain.comments,
        "digest must add a comment:\n{text}"
    );
}

// ---- literal oracles ----

/// String literals (decoded) and comment count of a snippet, per the language's lexical rules.
struct Scan {
    literals: Vec<String>,
    comments: usize,
}

fn scan(lang: SnippetLang, text: &str) -> Scan {
    let c: Vec<char> = text.chars().collect();
    let mut out = Scan {
        literals: Vec::new(),
        comments: 0,
    };
    let at = |i: usize, s: &str| {
        s.chars()
            .enumerate()
            .all(|(k, ch)| c.get(i + k) == Some(&ch))
    };
    let ident = |i: usize| i > 0 && (c[i - 1].is_alphanumeric() || c[i - 1] == '_');
    let mut i = 0;
    while i < c.len() {
        let python = lang == SnippetLang::PythonRequests;
        if (python && c[i] == '#') || (!python && at(i, "//")) {
            out.comments += 1;
            while i < c.len() && c[i] != '\n' {
                i += 1;
            }
            continue;
        }
        if !python && at(i, "/*") {
            out.comments += 1;
            i += 2;
            while i < c.len() && !at(i, "*/") {
                i += 1;
            }
            i += 2;
            continue;
        }
        let (literal, next) = match lang {
            SnippetLang::RustReqwest => rust_literal(&c, i, ident(i)),
            SnippetLang::JsFetch => js_literal(&c, i),
            SnippetLang::PythonRequests => python_literal(&c, i, ident(i)),
            SnippetLang::GoNethttp => go_literal(&c, i),
            other => panic!("no oracle for {}", other.id()),
        };
        match next {
            Some(next) => {
                out.literals.extend(literal);
                i = next;
            }
            None => i += 1,
        }
    }
    out
}

/// Decoded text being built: chars, raw bytes (Go `\x`/octal) and UTF-16 units (JS `\u`).
#[derive(Default)]
struct Buf {
    bytes: Vec<u8>,
    high: Option<u16>,
    bad: bool,
}

impl Buf {
    fn char(&mut self, ch: char) {
        let mut tmp = [0; 4];
        self.bytes.extend(ch.encode_utf8(&mut tmp).as_bytes());
    }

    fn code(&mut self, code: u32) {
        match char::from_u32(code) {
            Some(ch) => self.char(ch),
            None => self.bad = true,
        }
    }

    fn utf16(&mut self, unit: u16) {
        match (self.high.take(), unit) {
            (None, 0xD800..=0xDBFF) => self.high = Some(unit),
            (Some(high), 0xDC00..=0xDFFF) => {
                let code =
                    0x10000 + ((u32::from(high) - 0xD800) << 10) + (u32::from(unit) - 0xDC00);
                self.code(code);
            }
            (None, _) => self.code(u32::from(unit)),
            (Some(_), _) => self.bad = true,
        }
    }

    fn finish(self) -> Option<String> {
        if self.bad || self.high.is_some() {
            return None;
        }
        String::from_utf8(self.bytes).ok()
    }
}

fn hex(c: &[char], from: usize, len: usize) -> Option<u32> {
    let digits: String = c.get(from..from + len)?.iter().collect();
    u32::from_str_radix(&digits, 16).ok()
}

/// `{…}` hex escape (`\u{…}` in Rust/JS) starting at `from` (the `{`); returns code + index after `}`.
fn braced_hex(c: &[char], from: usize) -> Option<(u32, usize)> {
    if c.get(from) != Some(&'{') {
        return None;
    }
    let end = (from..c.len()).find(|&k| c[k] == '}')?;
    let digits: String = c[from + 1..end].iter().filter(|&&ch| ch != '_').collect();
    Some((u32::from_str_radix(&digits, 16).ok()?, end + 1))
}

/// Literal starting at `i` (if any): decoded text (None if invalid) and the index after it.
type Lexed = (Option<String>, Option<usize>);

fn rust_literal(c: &[char], i: usize, after_ident: bool) -> Lexed {
    if c[i] == 'r' && !after_ident {
        let hashes = c[i + 1..].iter().take_while(|&&ch| ch == '#').count();
        if c.get(i + 1 + hashes) == Some(&'"') {
            let start = i + 2 + hashes;
            let close: String = std::iter::once('"')
                .chain(std::iter::repeat_n('#', hashes))
                .collect();
            let close: Vec<char> = close.chars().collect();
            let end = (start..c.len()).find(|&k| c[k..].starts_with(&close));
            return match end {
                Some(end) => (
                    Some(c[start..end].iter().collect()),
                    Some(end + close.len()),
                ),
                None => (None, Some(c.len())),
            };
        }
    }
    if c[i] != '"' {
        return (None, None);
    }
    let mut buf = Buf::default();
    let mut k = i + 1;
    while k < c.len() && c[k] != '"' {
        if c[k] != '\\' {
            buf.char(c[k]);
            k += 1;
            continue;
        }
        let esc = c.get(k + 1).copied().unwrap_or('\0');
        k += 2;
        match esc {
            'n' => buf.char('\n'),
            'r' => buf.char('\r'),
            't' => buf.char('\t'),
            '0' => buf.char('\0'),
            '\\' | '"' | '\'' => buf.char(esc),
            'x' => {
                match hex(c, k, 2).filter(|&v| v <= 0x7F) {
                    Some(v) => buf.code(v),
                    None => buf.bad = true,
                }
                k += 2;
            }
            'u' => match braced_hex(c, k) {
                Some((code, next)) => {
                    buf.code(code);
                    k = next;
                }
                None => buf.bad = true,
            },
            '\n' => {
                while k < c.len() && c[k].is_whitespace() {
                    k += 1;
                }
            }
            _ => buf.bad = true,
        }
    }
    (buf.finish(), Some(k + 1))
}

fn js_literal(c: &[char], i: usize) -> Lexed {
    let quote = c[i];
    if !matches!(quote, '"' | '\'' | '`') {
        return (None, None);
    }
    let mut buf = Buf::default();
    let mut k = i + 1;
    while k < c.len() && c[k] != quote {
        if quote == '`' && c[k] == '$' && c.get(k + 1) == Some(&'{') {
            buf.bad = true; // interpolation: not a plain literal
        }
        if c[k] != '\\' {
            buf.char(c[k]);
            k += 1;
            continue;
        }
        let esc = c.get(k + 1).copied().unwrap_or('\0');
        k += 2;
        match esc {
            'n' => buf.char('\n'),
            'r' => buf.char('\r'),
            't' => buf.char('\t'),
            'b' => buf.char('\u{8}'),
            'f' => buf.char('\u{c}'),
            'v' => buf.char('\u{b}'),
            '0' => buf.char('\0'),
            'x' => {
                match hex(c, k, 2) {
                    Some(v) => buf.code(v),
                    None => buf.bad = true,
                }
                k += 2;
            }
            'u' => {
                if let Some((code, next)) = braced_hex(c, k) {
                    buf.code(code);
                    k = next;
                } else {
                    match hex(c, k, 4) {
                        Some(v) => buf.utf16(v as u16),
                        None => buf.bad = true,
                    }
                    k += 4;
                }
            }
            '\n' => {}
            other => buf.char(other),
        }
    }
    (buf.finish(), Some(k + 1))
}

fn python_literal(c: &[char], i: usize, after_ident: bool) -> Lexed {
    let prefix = if after_ident {
        0
    } else {
        c[i..]
            .iter()
            .take(2)
            .take_while(|ch| "rRbBuUfF".contains(**ch))
            .count()
    };
    let q = i + prefix;
    let Some(&quote) = c.get(q).filter(|ch| matches!(ch, '"' | '\'')) else {
        return (None, None);
    };
    let raw = c[i..q].iter().any(|ch| matches!(ch, 'r' | 'R'));
    let triple = c.get(q + 1) == Some(&quote) && c.get(q + 2) == Some(&quote);
    let close: Vec<char> = std::iter::repeat_n(quote, if triple { 3 } else { 1 }).collect();
    let mut buf = Buf::default();
    let mut k = q + close.len();
    while k < c.len() && !c[k..].starts_with(&close) {
        if c[k] != '\\' {
            buf.char(c[k]);
            k += 1;
            continue;
        }
        let esc = c.get(k + 1).copied().unwrap_or('\0');
        if raw {
            buf.char('\\');
            buf.char(esc);
            k += 2;
            continue;
        }
        k += 2;
        match esc {
            'n' => buf.char('\n'),
            'r' => buf.char('\r'),
            't' => buf.char('\t'),
            'a' => buf.char('\u{7}'),
            'b' => buf.char('\u{8}'),
            'f' => buf.char('\u{c}'),
            'v' => buf.char('\u{b}'),
            '\\' | '"' | '\'' => buf.char(esc),
            '\n' => {}
            'x' | 'u' | 'U' => {
                let len = match esc {
                    'x' => 2,
                    'u' => 4,
                    _ => 8,
                };
                match hex(c, k, len) {
                    Some(v) => buf.code(v),
                    None => buf.bad = true,
                }
                k += len;
            }
            '0'..='7' => {
                let digits: String = c[k - 1..]
                    .iter()
                    .take(3)
                    .take_while(|ch| ('0'..='7').contains(*ch))
                    .collect();
                k += digits.len() - 1;
                buf.code(u32::from_str_radix(&digits, 8).unwrap_or(0));
            }
            other => {
                buf.char('\\');
                buf.char(other);
            }
        }
    }
    (buf.finish(), Some(k + close.len()))
}

fn go_literal(c: &[char], i: usize) -> Lexed {
    match c[i] {
        '`' => {
            let end = (i + 1..c.len()).find(|&k| c[k] == '`').unwrap_or(c.len());
            let text: String = c[i + 1..end].iter().filter(|&&ch| ch != '\r').collect();
            (Some(text), Some(end + 1))
        }
        '"' | '\'' => {
            let quote = c[i];
            let mut buf = Buf::default();
            let mut k = i + 1;
            while k < c.len() && c[k] != quote {
                if c[k] != '\\' {
                    buf.char(c[k]);
                    k += 1;
                    continue;
                }
                let esc = c.get(k + 1).copied().unwrap_or('\0');
                k += 2;
                match esc {
                    'a' => buf.char('\u{7}'),
                    'b' => buf.char('\u{8}'),
                    'f' => buf.char('\u{c}'),
                    'n' => buf.char('\n'),
                    'r' => buf.char('\r'),
                    't' => buf.char('\t'),
                    'v' => buf.char('\u{b}'),
                    '\\' => buf.char('\\'),
                    '"' if quote == '"' => buf.char('"'),
                    '\'' if quote == '\'' => buf.char('\''),
                    'x' => {
                        match hex(c, k, 2) {
                            Some(v) => buf.bytes.push(v as u8),
                            None => buf.bad = true,
                        }
                        k += 2;
                    }
                    'u' | 'U' => {
                        let len = if esc == 'u' { 4 } else { 8 };
                        match hex(c, k, len) {
                            Some(v) => buf.code(v),
                            None => buf.bad = true,
                        }
                        k += len;
                    }
                    '0'..='7' => {
                        let digits: String = c[k - 1..].iter().take(3).collect();
                        match u32::from_str_radix(&digits, 8).ok().filter(|v| *v <= 0xFF) {
                            Some(v) => buf.bytes.push(v as u8),
                            None => buf.bad = true,
                        }
                        k += 2;
                    }
                    _ => buf.bad = true,
                }
            }
            // Rune literals are not strings.
            let literal = if quote == '"' { buf.finish() } else { None };
            (literal, Some(k + 1))
        }
        _ => (None, None),
    }
}
