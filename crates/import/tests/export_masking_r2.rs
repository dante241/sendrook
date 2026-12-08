//! No credential left in exported examples or proxy/comment text (T25): example
//! `cookie[]` value left out of Postman export; proxy password masked up to the last `@`;
//! comments escape U+2028/U+2029; an HTTPie method starting with `-` is never an option.

use sendrook_import::export::postman::{ExampleIn, export};
use sendrook_import::export::snippet;
use sendrook_import::postman;
use sendrook_model::{
    HeaderOrigin, HeaderOriginKind, RequestSettings, ResolvedBody, ResolvedHeader, ResolvedPart,
    ResolvedPartValue, ResolvedRequest, SnippetLang, WireAuth,
};

/// A Postman collection whose example response carries a `cookie[]` entry.
const COLLECTION_WITH_COOKIE: &str = r#"{
  "info": {
    "name": "Shop API",
    "schema": "https://schema.getpostman.com/json/collection/v2.1.0/collection.json"
  },
  "item": [{
    "name": "Login",
    "request": { "method": "POST", "url": "https://shop.test/login" },
    "response": [{
      "name": "Logged in",
      "code": 200,
      "status": "OK",
      "header": [],
      "cookie": [{ "key": "sid", "value": "s3cr3t" }],
      "body": "ok"
    }]
  }]
}"#;

/// An imported example `cookie[]` value does not reach the Postman export.
#[test]
fn example_cookie_value_is_masked_in_postman_export() {
    let imported = postman::parse(COLLECTION_WITH_COOKIE.as_bytes()).expect("parse");
    let examples: Vec<ExampleIn<'_>> = imported
        .examples
        .iter()
        .map(|e| ExampleIn {
            example: &e.example,
            body: Some("ok"),
        })
        .collect();
    let exported = export(&imported.collections[0], &examples);
    assert!(
        !exported.text.contains("s3cr3t"),
        "cookie value in clear:\n{}",
        exported.text
    );
}

fn request(method: &str, body: ResolvedBody) -> ResolvedRequest {
    ResolvedRequest {
        method: method.into(),
        url: "https://api.example.com/items".into(),
        params: vec![],
        headers: vec![],
        disabled_auto_headers: vec![],
        body,
        settings: RequestSettings::default().effective(),
        auth: WireAuth::None,
    }
}

/// Every one of the 12 languages: a password holding `/` is masked up to the last `@`
/// — it does not appear, and the proxy host stays.
#[test]
fn proxy_password_with_slash_is_masked_in_every_language() {
    let mut req = request("GET", ResolvedBody::None);
    req.settings.proxy = Some("http://u:p/ss@proxy.test:8080".into());
    let mut failures = Vec::new();
    for lang in SnippetLang::ALL {
        let text = snippet::render(lang, &req).text;
        if text.contains("p/ss") {
            failures.push(format!("{lang:?}: password in clear"));
        } else if !text.contains("proxy.test") {
            failures.push(format!("{lang:?}: proxy host dropped"));
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

/// User data with the Unicode line/paragraph separators (line terminators in JS and others).
const SEPARATORS: &str = "x\u{2028}INJECTED();\u{2029}y";

/// Line-comment marker of each language (exhaustive: a new language must pick one).
fn comment_marker(lang: SnippetLang) -> &'static str {
    match lang {
        SnippetLang::Curl
        | SnippetLang::Httpie
        | SnippetLang::Wget
        | SnippetLang::PythonRequests => "#",
        SnippetLang::RustReqwest
        | SnippetLang::JsFetch
        | SnippetLang::GoNethttp
        | SnippetLang::Php
        | SnippetLang::Java
        | SnippetLang::Csharp
        | SnippetLang::Swift
        | SnippetLang::Kotlin => "//",
    }
}

/// Requests whose user data reaches comments: a header name, proxy text, wget
/// multipart files, forbidden-header notes, auth notes.
fn hostile_requests() -> Vec<(&'static str, ResolvedRequest)> {
    let mut header_name = request("GET", ResolvedBody::None);
    header_name.headers.push(ResolvedHeader {
        name: SEPARATORS.into(),
        value: "1".into(),
        origin: HeaderOrigin {
            kind: HeaderOriginKind::Request,
            id: None,
            name: None,
        },
    });
    let mut proxy = request("GET", ResolvedBody::None);
    proxy.settings.proxy = Some(format!("http://proxy.test/{SEPARATORS}"));
    let multipart = request(
        "POST",
        ResolvedBody::Multipart(vec![ResolvedPart {
            name: SEPARATORS.into(),
            value: ResolvedPartValue::File {
                path: format!("/work/{SEPARATORS}.png").into(),
                file_name: format!("{SEPARATORS}.png"),
                content_type: None,
            },
        }]),
    );
    let mut headers = request("GET", ResolvedBody::None);
    for name in [
        "Host",
        "Connection",
        "Content-Length",
        "Content-Type",
        SEPARATORS,
    ] {
        headers.headers.push(ResolvedHeader {
            name: name.into(),
            value: SEPARATORS.into(),
            origin: HeaderOrigin {
                kind: HeaderOriginKind::Request,
                id: None,
                name: None,
            },
        });
    }
    let mut digest = request("GET", ResolvedBody::None);
    digest.auth = WireAuth::Digest {
        username: SEPARATORS.into(),
        password: "pw".into(),
        algorithm: None,
        qop: None,
    };
    vec![
        ("header name", header_name),
        ("proxy", proxy),
        ("multipart", multipart),
        ("headers", headers),
        ("digest", digest),
    ]
}

/// Comment lines of `text` for `lang`, after splitting on `\n`.
fn comment_lines(lang: SnippetLang, text: &str) -> Vec<&str> {
    let marker = comment_marker(lang);
    text.split('\n')
        .filter(|line| line.trim_start().starts_with(marker))
        .collect()
}

/// Every language (JS fetch included): no comment line holds a raw U+2028 or U+2029.
/// A raw separator inside a string literal is not checked.
#[test]
fn comment_text_escapes_unicode_line_separators_in_every_language() {
    assert!(SnippetLang::ALL.contains(&SnippetLang::JsFetch));
    let mut failures = Vec::new();
    for lang in SnippetLang::ALL {
        for (case, req) in hostile_requests() {
            let text = snippet::render(lang, &req).text;
            for line in comment_lines(lang, &text) {
                if line.contains(['\u{2028}', '\u{2029}']) {
                    failures.push(format!("{lang:?} {case}: separator in comment {line:?}"));
                }
            }
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

/// JS fetch, where U+2028/U+2029 end a `//` comment: a header name and proxy text
/// holding them leave no raw separator in any comment line.
#[test]
fn js_fetch_comments_escape_unicode_line_separators() {
    let mut failures = Vec::new();
    for (case, req) in hostile_requests() {
        let text = snippet::render(SnippetLang::JsFetch, &req).text;
        for line in comment_lines(SnippetLang::JsFetch, &text) {
            if line.contains(['\u{2028}', '\u{2029}']) {
                failures.push(format!("{case}: separator in comment {line:?}"));
            }
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

/// Shell words after quote removal (single/double quotes, backslashes, line continuations).
fn shell_words(text: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word: Option<String> = None;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' => match chars.next() {
                Some('\n') => {}
                Some(n) => word.get_or_insert_with(String::new).push(n),
                None => word.get_or_insert_with(String::new).push('\\'),
            },
            '\'' => {
                let w = word.get_or_insert_with(String::new);
                for q in chars.by_ref() {
                    if q == '\'' {
                        break;
                    }
                    w.push(q);
                }
            }
            '"' => {
                let w = word.get_or_insert_with(String::new);
                while let Some(q) = chars.next() {
                    match q {
                        '"' => break,
                        '\\' => match chars.peek() {
                            Some(&n @ ('$' | '`' | '"' | '\\')) => {
                                chars.next();
                                w.push(n);
                            }
                            Some('\n') => {
                                chars.next();
                            }
                            _ => w.push('\\'),
                        },
                        _ => w.push(q),
                    }
                }
            }
            '#' if word.is_none() => {
                for q in chars.by_ref() {
                    if q == '\n' {
                        break;
                    }
                }
            }
            ' ' | '\t' | '\n' => {
                if let Some(w) = word.take() {
                    words.push(w);
                }
            }
            _ => word.get_or_insert_with(String::new).push(c),
        }
    }
    words.extend(word);
    words
}

/// HTTPie: a method starting with `-` (`--download`) is one shell word that is not in
/// option position. HTTPie parses with argparse, which reads a dash-leading word as an
/// option anywhere on the line (even after the URL); the only way to keep a METHOD out
/// of option position is an end-of-options `--` word before it, so that is what
/// "not in option position" reduces to here.
#[test]
fn httpie_method_starting_with_dash_is_not_an_option() {
    let method = "--download";
    let text = snippet::render(SnippetLang::Httpie, &request(method, ResolvedBody::None)).text;
    let words = shell_words(&text);
    let at: Vec<usize> = (0..words.len()).filter(|&i| words[i] == method).collect();
    assert_eq!(
        at.len(),
        1,
        "method {method} not exactly one word in:\n{text}"
    );
    let at = at[0];
    assert!(
        words[..at].iter().any(|w| w == "--"),
        "method {method} not preceded by `--` (option position) in:\n{text}"
    );
}
