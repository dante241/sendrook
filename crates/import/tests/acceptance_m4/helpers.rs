//! Fixture access, tree lookups, warning helpers, `ResolvedRequest` builders and the
//! per-language string-literal oracles used by the snippet clauses.

#![allow(dead_code)]

use std::collections::BTreeMap;
use std::fmt::Debug;
use std::path::{Path, PathBuf};

use sendrook_import::{ImportError, Imported};
use sendrook_model::{
    Collection, Diagnostic, Folder, HeaderOrigin, HeaderOriginKind, Item, KeyValue,
    RequestSettings, ResolvedBody, ResolvedHeader, ResolvedRequest, WireAuth,
};

// ---------------------------------------------------------------- fixtures

pub fn crate_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

pub fn repo_root() -> PathBuf {
    crate_dir().join("../..")
}

/// This suite's fixture directory.
pub fn fixture_dir() -> PathBuf {
    crate_dir().join("tests/acceptance_m4/fixtures")
}

pub fn fixture(name: &str) -> Vec<u8> {
    let path = fixture_dir().join(name);
    std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

pub fn fixture_text(name: &str) -> String {
    String::from_utf8(fixture(name)).unwrap()
}

pub fn fixture_json(name: &str) -> serde_json::Value {
    serde_json::from_slice(&fixture(name)).unwrap()
}

/// Files of the crate's shared `tests/fixtures/` (M1 curl fixtures, T4–T10 goldens).
pub fn shared_fixture(rel: &str) -> PathBuf {
    crate_dir().join("tests/fixtures").join(rel)
}

/// The Shop API collection through `postman::parse`.
pub fn shop() -> Imported {
    sendrook_import::postman::parse(&fixture("shop.postman_collection.json"))
        .unwrap_or_else(|e| panic!("Shop API: {e:?}"))
}

// ---------------------------------------------------------------- errors / warnings

/// `(code, args)` of an expected error.
pub fn err_of<T: Debug>(r: Result<T, ImportError>) -> (String, BTreeMap<String, String>) {
    match r {
        Ok(v) => panic!("expected an error, got {v:?}"),
        Err(e) => (e.code().to_string(), e.args()),
    }
}

pub fn codes(warnings: &[Diagnostic]) -> Vec<&str> {
    warnings.iter().map(|w| w.code.as_str()).collect()
}

pub fn with_code<'a>(warnings: &'a [Diagnostic], code: &str) -> Vec<&'a Diagnostic> {
    warnings.iter().filter(|w| w.code == code).collect()
}

/// The single warning with `code` whose arg `key` is `value`.
pub fn warning_where<'a>(
    warnings: &'a [Diagnostic],
    code: &str,
    key: &str,
    value: &str,
) -> &'a Diagnostic {
    let hits: Vec<&Diagnostic> = with_code(warnings, code)
        .into_iter()
        .filter(|w| w.args.get(key).map(String::as_str) == Some(value))
        .collect();
    assert_eq!(
        hits.len(),
        1,
        "warnings {code} with {key}={value:?} in {warnings:#?}"
    );
    hits[0]
}

pub fn arg<'a>(d: &'a Diagnostic, key: &str) -> &'a str {
    d.args
        .get(key)
        .unwrap_or_else(|| panic!("{} has no arg {key}: {d:?}", d.code))
}

// ---------------------------------------------------------------- tree lookups

pub fn names(items: &[Item]) -> Vec<&str> {
    items
        .iter()
        .map(|i| match i {
            Item::Folder(f) => f.name.as_str(),
            Item::Request(r) => r.name.as_str(),
        })
        .collect()
}

pub fn folder<'a>(items: &'a [Item], name: &str) -> &'a Folder {
    items
        .iter()
        .find_map(|i| match i {
            Item::Folder(f) if f.name == name => Some(f),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no folder {name} in {:?}", names(items)))
}

/// Request `name` anywhere under `items`.
pub fn find_in<'a>(items: &'a [Item], name: &str) -> Option<&'a sendrook_model::Request> {
    items.iter().find_map(|i| match i {
        Item::Request(r) if r.name == name => Some(r),
        Item::Folder(f) => find_in(&f.items, name),
        Item::Request(_) => None,
    })
}

pub fn request<'a>(c: &'a Collection, name: &str) -> &'a sendrook_model::Request {
    find_in(&c.items, name).unwrap_or_else(|| panic!("no request {name} in {}", c.name))
}

pub fn request_mut<'a>(items: &'a mut [Item], name: &str) -> &'a mut sendrook_model::Request {
    fn walk<'b>(items: &'b mut [Item], name: &str) -> Option<&'b mut sendrook_model::Request> {
        for item in items {
            match item {
                Item::Request(r) if r.name == name => return Some(r),
                Item::Folder(f) => {
                    if let Some(r) = walk(&mut f.items, name) {
                        return Some(r);
                    }
                }
                Item::Request(_) => {}
            }
        }
        None
    }
    walk(items, name).unwrap_or_else(|| panic!("no request {name}"))
}

/// Every request of `items`, depth first.
pub fn all_requests(items: &[Item]) -> Vec<&sendrook_model::Request> {
    let mut out = Vec::new();
    for i in items {
        match i {
            Item::Request(r) => out.push(r),
            Item::Folder(f) => out.extend(all_requests(&f.items)),
        }
    }
    out
}

/// `(key, value, enabled)` of each row.
pub fn kvs(rows: &[KeyValue]) -> Vec<(String, String, bool)> {
    rows.iter()
        .map(|r| (r.key.clone(), r.value.clone(), r.enabled))
        .collect()
}

pub fn kv_row(key: &str, value: &str, enabled: bool) -> (String, String, bool) {
    (key.to_string(), value.to_string(), enabled)
}

// ---------------------------------------------------------------- resolved requests

pub fn resolved(method: &str, url: &str) -> ResolvedRequest {
    ResolvedRequest {
        method: method.into(),
        url: url.into(),
        params: vec![],
        headers: vec![],
        disabled_auto_headers: vec![],
        body: ResolvedBody::None,
        settings: RequestSettings::default().effective(),
        auth: WireAuth::None,
    }
}

/// A header the user typed on the request.
pub fn typed(name: &str, value: &str) -> ResolvedHeader {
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

pub fn raw_text(text: &str) -> ResolvedBody {
    ResolvedBody::Raw {
        lang: sendrook_model::RawLang::Text,
        text: text.into(),
    }
}

pub fn form(pairs: &[(&str, &str)]) -> ResolvedBody {
    ResolvedBody::FormUrlencoded(
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect(),
    )
}

/// Shell text with `\`-newline continuations joined and whitespace squashed.
pub fn squash(text: &str) -> String {
    text.replace("\\\r\n", " ")
        .replace("\\\n", " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn root_path() -> &'static Path {
    Path::new("/ws")
}

// ---------------------------------------------------------------- literal oracles

/// Whether `text` holds a string literal of language `lang` (a `SnippetLang` id) that
/// decodes to exactly `want`, by the language's own literal rules.
pub fn has_literal(lang: &str, text: &str, want: &str) -> bool {
    let decoders: &[Decoder] = match lang {
        "curl" | "httpie" | "wget" => &[posix],
        "rust-reqwest" => &[rust_raw, rust_str],
        "js-fetch" => &[js_str],
        "python-requests" => &[python_str],
        "go-nethttp" => &[go_raw, go_str],
        "php" => &[php_single],
        "java" => &[java_str],
        "csharp" => &[csharp_verbatim, csharp_str],
        "swift" => &[swift_str],
        "kotlin" => &[kotlin_str],
        other => panic!("no oracle for {other}"),
    };
    text.char_indices().any(|(at, _)| {
        decoders
            .iter()
            .any(|d| d(&text[at..]).is_some_and(|v| v == want))
    })
}

type Decoder = fn(&str) -> Option<String>;

/// POSIX single quotes, `'\''` joins.
fn posix(s: &str) -> Option<String> {
    let mut rest = s.strip_prefix('\'')?;
    let mut out = String::new();
    loop {
        let end = rest.find('\'')?;
        out.push_str(&rest[..end]);
        rest = &rest[end + 1..];
        match rest.strip_prefix("\\''") {
            Some(r) => {
                out.push('\'');
                rest = r;
            }
            None => return Some(out),
        }
    }
}

/// PHP single quotes: only `\\` and `\'` are escapes.
fn php_single(s: &str) -> Option<String> {
    let body = s.strip_prefix('\'')?;
    let mut out = String::new();
    let mut chars = body.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\'' => return Some(out),
            '\\' if matches!(chars.peek(), Some('\\') | Some('\'')) => {
                out.push(chars.next()?);
            }
            c => out.push(c),
        }
    }
    None
}

/// C# verbatim `@"…"`: `""` is one `"`.
fn csharp_verbatim(s: &str) -> Option<String> {
    let body = s.strip_prefix("@\"")?;
    let mut out = String::new();
    let mut chars = body.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '"' {
            if chars.peek() == Some(&'"') {
                chars.next();
                out.push('"');
            } else {
                return Some(out);
            }
        } else {
            out.push(c);
        }
    }
    None
}

/// Rust `r#"…"#` (any number of `#`).
fn rust_raw(s: &str) -> Option<String> {
    let rest = s.strip_prefix('r')?;
    let hashes = rest.chars().take_while(|c| *c == '#').count();
    let rest = rest[hashes..].strip_prefix('"')?;
    let close = format!("\"{}", "#".repeat(hashes));
    let end = rest.find(&close)?;
    Some(rest[..end].to_string())
}

/// Go raw string `` `…` ``.
fn go_raw(s: &str) -> Option<String> {
    let rest = s.strip_prefix('`')?;
    let end = rest.find('`')?;
    Some(rest[..end].to_string())
}

#[derive(Clone, Copy, Default)]
struct Rules {
    raw_newline: bool,
    brace_unicode: bool,
    four_hex_unicode: bool,
    eight_hex_unicode: bool,
    hex_byte: bool,
    dollar_template: bool,
}

fn rust_str(s: &str) -> Option<String> {
    c_like(
        s,
        Rules {
            raw_newline: true,
            brace_unicode: true,
            ..Rules::default()
        },
    )
}

fn js_str(s: &str) -> Option<String> {
    c_like(
        s,
        Rules {
            brace_unicode: true,
            four_hex_unicode: true,
            hex_byte: true,
            ..Rules::default()
        },
    )
}

fn python_str(s: &str) -> Option<String> {
    c_like(
        s,
        Rules {
            four_hex_unicode: true,
            eight_hex_unicode: true,
            hex_byte: true,
            ..Rules::default()
        },
    )
}

fn go_str(s: &str) -> Option<String> {
    c_like(
        s,
        Rules {
            four_hex_unicode: true,
            eight_hex_unicode: true,
            hex_byte: true,
            ..Rules::default()
        },
    )
}

fn java_str(s: &str) -> Option<String> {
    c_like(
        s,
        Rules {
            four_hex_unicode: true,
            ..Rules::default()
        },
    )
}

fn csharp_str(s: &str) -> Option<String> {
    c_like(
        s,
        Rules {
            four_hex_unicode: true,
            eight_hex_unicode: true,
            ..Rules::default()
        },
    )
}

fn swift_str(s: &str) -> Option<String> {
    c_like(
        s,
        Rules {
            brace_unicode: true,
            ..Rules::default()
        },
    )
}

fn kotlin_str(s: &str) -> Option<String> {
    c_like(
        s,
        Rules {
            four_hex_unicode: true,
            dollar_template: true,
            ..Rules::default()
        },
    )
}

/// A `"…"` literal with backslash escapes; `None` on an escape the language lacks
/// (e.g. Swift `\(` interpolation) or an unescaped Kotlin `$name` / `${` template.
fn c_like(s: &str, rules: Rules) -> Option<String> {
    let body = s.strip_prefix('"')?;
    let mut out = String::new();
    let mut chars = body.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' => return Some(out),
            '\n' | '\r' if !rules.raw_newline => return None,
            '$' if rules.dollar_template
                && chars
                    .peek()
                    .is_some_and(|n| *n == '{' || n.is_alphabetic() || *n == '_') =>
            {
                return None;
            }
            '\\' => {
                let e = chars.next()?;
                match e {
                    'n' => out.push('\n'),
                    'r' => out.push('\r'),
                    't' => out.push('\t'),
                    '0' => out.push('\0'),
                    '\\' | '"' | '\'' | '/' => out.push(e),
                    '$' if rules.dollar_template => out.push('$'),
                    'x' if rules.hex_byte => {
                        let hex: String = (0..2).filter_map(|_| chars.next()).collect();
                        out.push(char::from_u32(u32::from_str_radix(&hex, 16).ok()?)?);
                    }
                    'u' if rules.brace_unicode && chars.peek() == Some(&'{') => {
                        chars.next();
                        let mut hex = String::new();
                        loop {
                            match chars.next()? {
                                '}' => break,
                                h => hex.push(h),
                            }
                        }
                        out.push(char::from_u32(u32::from_str_radix(&hex, 16).ok()?)?);
                    }
                    'u' if rules.four_hex_unicode => {
                        let hex: String = (0..4).filter_map(|_| chars.next()).collect();
                        let unit = u32::from_str_radix(&hex, 16).ok()?;
                        if (0xD800..0xDC00).contains(&unit) {
                            // High surrogate: the low one follows as `\uXXXX`.
                            if chars.next()? != '\\' || chars.next()? != 'u' {
                                return None;
                            }
                            let low: String = (0..4).filter_map(|_| chars.next()).collect();
                            let low = u32::from_str_radix(&low, 16).ok()?;
                            let cp = 0x10000 + ((unit - 0xD800) << 10) + (low - 0xDC00);
                            out.push(char::from_u32(cp)?);
                        } else {
                            out.push(char::from_u32(unit)?);
                        }
                    }
                    'U' if rules.eight_hex_unicode => {
                        let hex: String = (0..8).filter_map(|_| chars.next()).collect();
                        out.push(char::from_u32(u32::from_str_radix(&hex, 16).ok()?)?);
                    }
                    _ => return None,
                }
            }
            c => out.push(c),
        }
    }
    None
}
