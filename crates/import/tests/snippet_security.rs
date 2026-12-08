//! Code snippets cannot leak the proxy password or let request data escape its place
//! (T20: proxy `user:***@` in every language; HTTPie method and `-` keys; comment lines).

use std::path::PathBuf;

use sendrook_import::export::snippet;
use sendrook_model::{
    AuthPlacement, ClientCert, Extra, HeaderOrigin, HeaderOriginKind, RequestSettings,
    ResolvedBody, ResolvedHeader, ResolvedPart, ResolvedPartValue, ResolvedRequest, SnippetLang,
    WireAuth,
};

const URL: &str = "https://api.example.com/items";

fn request(method: &str, body: ResolvedBody) -> ResolvedRequest {
    ResolvedRequest {
        method: method.into(),
        url: URL.into(),
        params: vec![],
        headers: vec![],
        disabled_auto_headers: vec![],
        body,
        settings: RequestSettings::default().effective(),
        auth: WireAuth::None,
    }
}

fn header(name: &str, value: &str) -> ResolvedHeader {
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

fn render(lang: SnippetLang, req: &ResolvedRequest) -> String {
    snippet::render(lang, req).text
}

/// A token of a POSIX shell command line: a word after quote removal, or an unquoted
/// shell metacharacter / expansion that would make the shell do more than run one command.
#[derive(Debug, PartialEq)]
enum Token {
    Word(String),
    Op(char),
}

/// Splits `text` the way a POSIX shell would (quotes, backslashes, line continuations,
/// leading `#` comments; newlines separate words); unquoted `;&|<>()` `$` `` ` `` are `Op`.
fn shell_split(text: &str) -> Vec<Token> {
    let mut tokens = Vec::new();
    let mut word: Option<String> = None;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' => match chars.next() {
                Some('\n') => {}
                Some(next) => word.get_or_insert_with(String::new).push(next),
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
                        '$' | '`' => tokens.push(Token::Op(q)),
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
                    tokens.push(Token::Word(w));
                }
            }
            ';' | '&' | '|' | '<' | '>' | '(' | ')' | '$' | '`' => {
                if let Some(w) = word.take() {
                    tokens.push(Token::Word(w));
                }
                tokens.push(Token::Op(c));
            }
            _ => word.get_or_insert_with(String::new).push(c),
        }
    }
    if let Some(w) = word {
        tokens.push(Token::Word(w));
    }
    tokens
}

fn words(tokens: &[Token]) -> Vec<&str> {
    tokens
        .iter()
        .filter_map(|t| match t {
            Token::Word(w) => Some(w.as_str()),
            Token::Op(_) => None,
        })
        .collect()
}

// ---- Proxy password -------------------------------------------------------------------

/// Every one of the 12 languages: the proxy password never appears, the proxy host is
/// kept (in code or a comment), and its user info reads `user:***@`.
#[test]
fn proxy_password_is_masked_in_every_language() {
    let mut req = request("GET", ResolvedBody::None);
    req.settings.proxy = Some("http://user:s3cr3t@proxy.test:8080".into());
    let mut failures = Vec::new();
    for lang in SnippetLang::ALL {
        let text = render(lang, &req);
        if text.contains("s3cr3t") {
            failures.push(format!("{lang:?}: password in clear"));
        } else if !text.contains("proxy.test") {
            failures.push(format!("{lang:?}: proxy host dropped"));
        } else if !text.contains("user:***@") {
            failures.push(format!("{lang:?}: proxy written without `user:***@`"));
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

// ---- Shell words ----------------------------------------------------------------------

const HOSTILE_METHOD: &str = "PURGE;touch /tmp/pwned $(id) `id` | cat > x";

/// curl, HTTPie, wget: a method with shell syntax stays inside one shell word and adds
/// no command, pipe, redirection or expansion.
fn assert_method_is_one_word(lang: SnippetLang) {
    let text = render(lang, &request(HOSTILE_METHOD, ResolvedBody::None));
    let tokens = shell_split(&text);
    let ops: Vec<&Token> = tokens
        .iter()
        .filter(|t| matches!(t, Token::Op(_)))
        .collect();
    assert!(
        ops.is_empty(),
        "{lang:?} shell operators {ops:?} in:\n{text}"
    );
    assert!(
        words(&tokens).iter().any(|w| w.contains(HOSTILE_METHOD)),
        "{lang:?}: method not kept in one word:\n{text}"
    );
}

#[test]
fn curl_method_cannot_inject_shell() {
    assert_method_is_one_word(SnippetLang::Curl);
}

#[test]
fn httpie_method_cannot_inject_shell() {
    assert_method_is_one_word(SnippetLang::Httpie);
}

#[test]
fn wget_method_cannot_inject_shell() {
    assert_method_is_one_word(SnippetLang::Wget);
}

/// HTTPie: the shell word carrying a request item whose key starts with `-` is not read
/// as an option: it does not start with `-`, or an earlier `--` ends the options.
fn assert_dash_key_is_not_an_option(req: &ResolvedRequest, key: &str) {
    let text = render(SnippetLang::Httpie, req);
    let tokens = shell_split(&text);
    let words = words(&tokens);
    let item = words
        .iter()
        .position(|w| w.contains(&key[1..]) && !w.contains("api.example.com"))
        .unwrap_or_else(|| panic!("no item for key {key} in:\n{text}"));
    let ends_options = words[..item].contains(&"--");
    assert!(
        !words[item].starts_with('-') || ends_options,
        "key {key} becomes option word {:?} in:\n{text}",
        words[item]
    );
}

#[test]
fn httpie_form_key_starting_with_dash_is_not_an_option() {
    let req = request(
        "POST",
        ResolvedBody::FormUrlencoded(vec![("--offline".into(), "1".into())]),
    );
    assert_dash_key_is_not_an_option(&req, "--offline");
}

#[test]
fn httpie_multipart_key_starting_with_dash_is_not_an_option() {
    let req = request(
        "POST",
        ResolvedBody::Multipart(vec![ResolvedPart {
            name: "-ofile".into(),
            value: ResolvedPartValue::Text("x".into()),
        }]),
    );
    assert_dash_key_is_not_an_option(&req, "-ofile");
}

#[test]
fn httpie_header_name_starting_with_dash_is_not_an_option() {
    let mut req = request("GET", ResolvedBody::None);
    req.headers.push(header("-vtrace", "1"));
    assert_dash_key_is_not_an_option(&req, "-vtrace");
}

// ---- Comment lines --------------------------------------------------------------------

/// User data with a line break and control characters.
const BREAKOUT: &str = "x\nINJECTED();\r\u{7}y";

/// Requests whose user data (part names, file paths, header names/values, auth and
/// settings strings) may end up in comments.
fn hostile_requests() -> Vec<ResolvedRequest> {
    let path = PathBuf::from(format!("/work/{BREAKOUT}.png"));
    let multipart = request(
        "POST",
        ResolvedBody::Multipart(vec![
            ResolvedPart {
                name: BREAKOUT.into(),
                value: ResolvedPartValue::Text(BREAKOUT.into()),
            },
            ResolvedPart {
                name: BREAKOUT.into(),
                value: ResolvedPartValue::File {
                    path: path.clone(),
                    file_name: format!("{BREAKOUT}.png"),
                    content_type: Some(BREAKOUT.into()),
                },
            },
        ]),
    );
    let mut headers = request("GET", ResolvedBody::None);
    for name in [
        "Host",
        "Connection",
        "Content-Length",
        "Content-Type",
        BREAKOUT,
    ] {
        headers.headers.push(header(name, BREAKOUT));
    }
    let mut digest = request("GET", ResolvedBody::None);
    digest.auth = WireAuth::Digest {
        username: BREAKOUT.into(),
        password: "pw".into(),
        algorithm: None,
        qop: Some(BREAKOUT.into()),
    };
    let mut sigv4 = request("GET", ResolvedBody::None);
    sigv4.auth = WireAuth::AwsSigV4 {
        access_key: BREAKOUT.into(),
        secret_key: "sk".into(),
        session_token: None,
        region: BREAKOUT.into(),
        service: BREAKOUT.into(),
        add_to: AuthPlacement::Header,
    };
    let mut settings = request("GET", ResolvedBody::None);
    settings.settings.follow_redirects = true;
    settings.settings.max_redirects = 3;
    settings.settings.proxy = Some(format!("http://proxy.test/{BREAKOUT}"));
    settings.settings.client_cert = Some(ClientCert {
        cert_path: format!("/work/{BREAKOUT}.crt"),
        key_path: format!("/work/{BREAKOUT}.key"),
        extra: Extra::default(),
    });
    let binary = request("POST", ResolvedBody::Binary(path));
    vec![multipart, headers, digest, sigv4, settings, binary]
}

fn is_comment(line: &str) -> bool {
    let t = line.trim_start();
    t.starts_with('#') || t.starts_with("//")
}

/// Every language: a comment line holds no line break or other control character, so
/// user data in a comment cannot start a new code line.
#[test]
fn user_data_cannot_break_out_of_a_comment_in_every_language() {
    let mut failures = Vec::new();
    for lang in SnippetLang::ALL {
        for req in hostile_requests() {
            let text = render(lang, &req);
            let lines: Vec<&str> = text.split('\n').collect();
            for (i, line) in lines.iter().enumerate() {
                if !is_comment(line) {
                    continue;
                }
                if line.chars().any(|c| c.is_control() && c != '\t') {
                    failures.push(format!("{lang:?}: control character in comment {line:?}"));
                }
                if lines
                    .get(i + 1)
                    .is_some_and(|next| next.trim_start().starts_with("INJECTED"))
                {
                    failures.push(format!("{lang:?}: comment {line:?} broken onto a new line"));
                }
            }
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}
