//! curl command lines → requests.

use sendrook_model::url::split_url;
use sendrook_model::{
    Auth, AuthPlacement, AwsSigV4Auth, BasicAuth, BearerAuth, Body, ClientCert, Collection,
    Diagnostic, DigestAuth, Extra, Id, Item, KeyValue, MultipartPart, PartValue, RawLang, Request,
    RequestSettings,
};

use crate::ImportError;

/// A collection holding the one request described by `input`.
pub fn parse(input: &str) -> Result<(Collection, Vec<Diagnostic>), ImportError> {
    let (request, warnings) = parse_request(input)?;
    let collection = Collection {
        variables: vec![],
        headers: vec![],
        id: Id::new(),
        name: request.name.clone(),
        auth: Auth::Inherit,
        settings: RequestSettings::default(),
        description: String::new(),
        items: vec![Item::Request(request)],
        extra: Extra::new(),
    };
    Ok((collection, warnings))
}

/// The request described by `input`; unsupported options become warnings.
pub fn parse_request(input: &str) -> Result<(Request, Vec<Diagnostic>), ImportError> {
    let first = input.split_whitespace().next().unwrap_or_default();
    if !first.eq_ignore_ascii_case("curl") && !first.eq_ignore_ascii_case("curl.exe") {
        return Err(ImportError::NotCurl);
    }
    let tokens = if is_cmd(input) {
        tokenize_cmd(input)?
    } else {
        tokenize_bash(input)?
    };
    let mut cmd = Command::default();
    let mut args = tokens.into_iter().skip(1).peekable();
    while let Some(tok) = args.next() {
        let text = tok.text.as_str();
        if let Some(name) = text.strip_prefix("--") {
            match option(&format!("--{name}")) {
                Some((opt, true)) => {
                    let value = args.next().map(|t| t.text).unwrap_or_default();
                    cmd.apply(opt, value, tok.pos);
                }
                Some((opt, false)) => cmd.apply(opt, String::new(), tok.pos),
                None => {
                    // Unknown options may take a value; a following non-option, non-URL word is it.
                    if args
                        .peek()
                        .is_some_and(|n| !n.text.starts_with('-') && !n.text.contains("://"))
                    {
                        args.next();
                    }
                    cmd.unsupported(text, tok.pos);
                }
            }
        } else if text.len() > 1 && text.starts_with('-') {
            // Short options cluster (`-sL`); a value-taking one consumes the rest or the next word.
            for (i, c) in text.char_indices().skip(1) {
                match option(&format!("-{c}")) {
                    Some((opt, true)) => {
                        let rest = &text[i + c.len_utf8()..];
                        let value = if rest.is_empty() {
                            args.next().map(|t| t.text).unwrap_or_default()
                        } else {
                            rest.to_owned()
                        };
                        cmd.apply(opt, value, tok.pos);
                        break;
                    }
                    Some((opt, false)) => cmd.apply(opt, String::new(), tok.pos),
                    None => {
                        cmd.unsupported(&format!("-{c}"), tok.pos);
                        break;
                    }
                }
            }
        } else if cmd.url.is_none() {
            cmd.url = Some(tok.text);
        } else {
            cmd.unsupported(text, tok.pos);
        }
    }
    cmd.into_request()
}

/// What a recognised option does.
#[derive(Clone, Copy)]
enum Opt {
    Method,
    Header,
    Data,
    DataRaw,
    DataUrlencode,
    Form,
    FormString,
    User,
    Digest,
    OAuth2Bearer,
    AwsSigv4,
    Cookie,
    UserAgent,
    Referer,
    Url,
    Proxy,
    MaxTime,
    Cert,
    Key,
    Location,
    Insecure,
    Head,
    Get,
    /// Accepted without effect: output/verbosity, and decompression the engine always does.
    Ignored,
}

/// `(meaning, takes a value)` of the option spelled `name`.
fn option(name: &str) -> Option<(Opt, bool)> {
    Some(match name {
        "-X" | "--request" => (Opt::Method, true),
        "-H" | "--header" => (Opt::Header, true),
        "-d" | "--data" | "--data-ascii" | "--data-binary" => (Opt::Data, true),
        "--data-raw" => (Opt::DataRaw, true),
        "--data-urlencode" => (Opt::DataUrlencode, true),
        "-F" | "--form" => (Opt::Form, true),
        "--form-string" => (Opt::FormString, true),
        "-u" | "--user" => (Opt::User, true),
        "--digest" => (Opt::Digest, false),
        "--oauth2-bearer" => (Opt::OAuth2Bearer, true),
        "--aws-sigv4" => (Opt::AwsSigv4, true),
        "-b" | "--cookie" => (Opt::Cookie, true),
        "-A" | "--user-agent" => (Opt::UserAgent, true),
        "-e" | "--referer" => (Opt::Referer, true),
        "--url" => (Opt::Url, true),
        "-x" | "--proxy" => (Opt::Proxy, true),
        "-m" | "--max-time" => (Opt::MaxTime, true),
        "-E" | "--cert" => (Opt::Cert, true),
        "--key" => (Opt::Key, true),
        "-L" | "--location" => (Opt::Location, false),
        "-k" | "--insecure" => (Opt::Insecure, false),
        "-I" | "--head" => (Opt::Head, false),
        "-G" | "--get" => (Opt::Get, false),
        "-s" | "--silent" | "-v" | "--verbose" | "--compressed" => (Opt::Ignored, false),
        _ => return None,
    })
}

/// One `-d`-family argument.
enum Data {
    /// Sent as written.
    Text(String),
    /// `@path`: the body is that file.
    File(String),
    /// `--data-urlencode name=value`, value not yet encoded.
    Field(String, String),
}

impl Data {
    fn encoded(&self) -> String {
        match self {
            Self::Text(t) => t.clone(),
            Self::File(p) => format!("@{p}"),
            Self::Field(k, v) if k.is_empty() => percent_encode(v),
            Self::Field(k, v) => format!("{k}={}", percent_encode(v)),
        }
    }
}

#[derive(Default)]
struct Command {
    method: Option<String>,
    url: Option<String>,
    headers: Vec<KeyValue>,
    data: Vec<Data>,
    parts: Vec<MultipartPart>,
    get: bool,
    head: bool,
    settings: RequestSettings,
    cert: Option<String>,
    key: Option<String>,
    user: Option<String>,
    digest: bool,
    bearer: Option<String>,
    sigv4: Option<String>,
    warnings: Vec<Diagnostic>,
}

impl Command {
    fn apply(&mut self, opt: Opt, value: String, pos: usize) {
        match opt {
            Opt::Method => self.method = Some(value),
            Opt::Header => {
                let (k, v) = value.split_once(':').unwrap_or((&value, ""));
                self.headers.push(KeyValue::new(k.trim(), v.trim()));
            }
            Opt::Data => match value.strip_prefix('@') {
                Some(path) => self.data.push(Data::File(path.to_owned())),
                None => self.data.push(Data::Text(value)),
            },
            Opt::DataRaw => self.data.push(Data::Text(value)),
            Opt::DataUrlencode => {
                let (k, v) = value.split_once('=').unwrap_or(("", &value));
                self.data.push(Data::Field(k.to_owned(), v.to_owned()));
            }
            Opt::Form => {
                let (name, v) = value.split_once('=').unwrap_or((&value, ""));
                let part = match v.strip_prefix('@') {
                    Some(file) => {
                        let mut fields = file.split(';');
                        let path = fields.next().unwrap_or_default();
                        let ct = fields.find_map(|f| f.trim().strip_prefix("type="));
                        PartValue::file(path, ct.map(str::to_owned))
                    }
                    None => PartValue::text(v),
                };
                self.parts.push(MultipartPart::new(name, part));
            }
            Opt::FormString => {
                let (name, v) = value.split_once('=').unwrap_or((&value, ""));
                self.parts
                    .push(MultipartPart::new(name, PartValue::text(v)));
            }
            Opt::User => self.user = Some(value),
            Opt::Digest => self.digest = true,
            Opt::OAuth2Bearer => self.bearer = Some(value),
            Opt::AwsSigv4 => self.sigv4 = Some(value),
            Opt::Cookie => self.headers.push(KeyValue::new("Cookie", value)),
            Opt::UserAgent => self.headers.push(KeyValue::new("User-Agent", value)),
            Opt::Referer => self.headers.push(KeyValue::new("Referer", value)),
            Opt::Url => self.url = Some(value),
            Opt::Proxy => self.settings.proxy = Some(value),
            Opt::MaxTime => match value.parse::<f64>() {
                Ok(secs) if secs >= 0.0 => {
                    self.settings.timeout_ms = Some((secs * 1000.0).round() as u64);
                }
                _ => self.unsupported(&format!("--max-time {value}"), pos),
            },
            Opt::Cert => self.cert = Some(value),
            Opt::Key => self.key = Some(value),
            Opt::Location => self.settings.follow_redirects = Some(true),
            Opt::Insecure => self.settings.verify_tls = Some(false),
            Opt::Head => self.head = true,
            Opt::Get => self.get = true,
            Opt::Ignored => {}
        }
    }

    fn unsupported(&mut self, option: &str, pos: usize) {
        self.warnings.push(
            Diagnostic::new(
                "import.curl_unsupported_option",
                format!("unsupported curl option {option} at {pos}"),
            )
            .arg("option", option)
            .arg("position", pos.to_string()),
        );
    }

    /// The auth the `-u`/`--digest`/`--oauth2-bearer`/`--aws-sigv4` options set (D15).
    fn auth(&self) -> Auth {
        let (user, pass) = match &self.user {
            Some(u) => u.split_once(':').unwrap_or((u, "")),
            None => ("", ""),
        };
        if let Some(provider) = &self.sigv4 {
            // `aws:amz:<region>:<service>`
            let mut fields = provider.split(':').skip(2);
            return Auth::AwsSigv4(AwsSigV4Auth {
                access_key: user.to_owned(),
                secret_key: pass.to_owned(),
                session_token: None,
                region: fields.next().unwrap_or_default().to_owned(),
                service: fields.next().unwrap_or_default().to_owned(),
                add_to: AuthPlacement::Header,
                extra: Extra::new(),
            });
        }
        if let Some(token) = &self.bearer {
            return Auth::Bearer(BearerAuth {
                token: token.clone(),
                prefix: None,
                extra: Extra::new(),
            });
        }
        if self.user.is_none() {
            return Auth::Inherit;
        }
        let (username, password) = (user.to_owned(), pass.to_owned());
        if self.digest {
            Auth::Digest(DigestAuth {
                username,
                password,
                algorithm: None,
                qop: None,
                extra: Extra::new(),
            })
        } else {
            Auth::Basic(BasicAuth {
                username,
                password,
                extra: Extra::new(),
            })
        }
    }

    fn into_request(mut self) -> Result<(Request, Vec<Diagnostic>), ImportError> {
        let mut url = self.url.take().ok_or(ImportError::MissingUrl)?;
        let joined = || {
            self.data
                .iter()
                .map(Data::encoded)
                .collect::<Vec<_>>()
                .join("&")
        };
        let body = if self.get {
            if !self.data.is_empty() {
                url.push(if url.contains('?') { '&' } else { '?' });
                url.push_str(&joined());
            }
            Body::None
        } else if !self.parts.is_empty() {
            Body::multipart(std::mem::take(&mut self.parts))
        } else {
            match self.data.as_slice() {
                [] => Body::None,
                [Data::File(path)] => Body::binary(path.clone()),
                data if data.iter().all(|d| matches!(d, Data::Field(..))) => Body::form_urlencoded(
                    data.iter()
                        .filter_map(|d| match d {
                            Data::Field(k, v) => Some(KeyValue::new(k, v)),
                            _ => None,
                        })
                        .collect(),
                ),
                _ => {
                    let content_type = self
                        .headers
                        .iter()
                        .find(|h| h.key.eq_ignore_ascii_case("content-type"))
                        .map(|h| h.value.to_ascii_lowercase());
                    let text = joined();
                    match content_type {
                        // curl's own default for `-d` is a form: an encoded form stays one
                        // (Sendrook adds that Content-Type itself), anything else keeps the
                        // header explicitly so the wire matches.
                        None => match form_fields(&text) {
                            Some(fields) => Body::form_urlencoded(fields),
                            None => {
                                self.headers.push(KeyValue::new(
                                    "Content-Type",
                                    "application/x-www-form-urlencoded",
                                ));
                                Body::raw(RawLang::Text, text)
                            }
                        },
                        Some(ct) => {
                            let lang = match ct {
                                ct if ct.contains("json") => RawLang::Json,
                                ct if ct.contains("xml") => RawLang::Xml,
                                ct if ct.contains("html") => RawLang::Html,
                                ct if ct.contains("javascript") => RawLang::Javascript,
                                _ => RawLang::Text,
                            };
                            Body::raw(lang, text)
                        }
                    }
                }
            }
        };
        let auth = self.auth();
        if let Some(cert) = self.cert.take() {
            let key = self.key.take().unwrap_or_else(|| cert.clone());
            self.settings.client_cert = Some(ClientCert::new(cert, key));
        }
        let method = self.method.unwrap_or_else(|| {
            if self.head {
                "HEAD"
            } else if body == Body::None {
                "GET"
            } else {
                "POST"
            }
            .to_owned()
        });
        let (url, params) = split_url(&url);
        let request = Request {
            id: Id::new(),
            name: url.clone(),
            method,
            url,
            params,
            path_params: Vec::new(),
            headers: self.headers,
            disabled_auto_headers: Vec::new(),
            body,
            auth,
            settings: self.settings,
            description: String::new(),
            extra: Extra::new(),
        };
        Ok((request, self.warnings))
    }
}

/// A shell word and the byte offset where it starts in the input.
struct Token {
    pos: usize,
    text: String,
}

/// Windows cmd syntax: `^` escapes and line continuations (as "Copy as cURL (cmd)" writes).
fn is_cmd(input: &str) -> bool {
    input.contains("^\"") || input.lines().any(|l| l.trim_end().ends_with('^'))
}

/// POSIX shell words: `'…'`, `"…"`, `$'…'`, `\` escapes and `\`-newline continuations.
fn tokenize_bash(input: &str) -> Result<Vec<Token>, ImportError> {
    let mut tokens = Vec::new();
    let mut cur: Option<(usize, Vec<u8>)> = None;
    let mut chars = input.char_indices().peekable();
    while let Some((pos, c)) = chars.next() {
        if c.is_whitespace() {
            if let Some((start, bytes)) = cur.take() {
                tokens.push(token(start, &bytes));
            }
            continue;
        }
        if c == '\\' {
            match chars.peek().map(|&(_, n)| n) {
                Some('\n') => {
                    chars.next();
                    continue;
                }
                Some('\r') if input[pos + 2..].starts_with('\n') => {
                    chars.next();
                    chars.next();
                    continue;
                }
                _ => {}
            }
        }
        let buf = &mut cur.get_or_insert_with(|| (pos, Vec::new())).1;
        match c {
            '\\' => match chars.next() {
                Some((_, n)) => push_char(buf, n),
                None => buf.push(b'\\'),
            },
            '\'' => loop {
                match chars.next() {
                    Some((_, '\'')) => break,
                    Some((_, n)) => push_char(buf, n),
                    None => return Err(ImportError::Syntax { position: pos }),
                }
            },
            '"' => double_quoted(&mut chars, buf, pos)?,
            '$' if chars.peek().is_some_and(|&(_, n)| n == '\'') => {
                chars.next();
                ansi_c_quoted(&mut chars, buf, pos)?;
            }
            '$' if chars.peek().is_some_and(|&(_, n)| n == '"') => {
                chars.next();
                double_quoted(&mut chars, buf, pos)?;
            }
            _ => push_char(buf, c),
        }
    }
    if let Some((start, bytes)) = cur {
        tokens.push(token(start, &bytes));
    }
    Ok(tokens)
}

type Chars<'a> = std::iter::Peekable<std::str::CharIndices<'a>>;

fn double_quoted(chars: &mut Chars, buf: &mut Vec<u8>, open: usize) -> Result<(), ImportError> {
    loop {
        match chars.next() {
            Some((_, '"')) => return Ok(()),
            Some((_, '\\')) => match chars.peek().map(|&(_, n)| n) {
                Some('\n') => {
                    chars.next();
                }
                Some(n @ ('"' | '\\' | '$' | '`')) => {
                    chars.next();
                    push_char(buf, n);
                }
                _ => buf.push(b'\\'),
            },
            Some((_, n)) => push_char(buf, n),
            None => return Err(ImportError::Syntax { position: open }),
        }
    }
}

/// Body of `$'…'` after the opening quote, with bash's ANSI-C escapes.
fn ansi_c_quoted(chars: &mut Chars, buf: &mut Vec<u8>, open: usize) -> Result<(), ImportError> {
    let unclosed = ImportError::Syntax { position: open };
    loop {
        let (_, c) = chars.next().ok_or_else(|| unclosed.clone())?;
        match c {
            '\'' => return Ok(()),
            '\\' => {
                let (_, e) = chars.next().ok_or_else(|| unclosed.clone())?;
                match e {
                    'n' => buf.push(b'\n'),
                    't' => buf.push(b'\t'),
                    'r' => buf.push(b'\r'),
                    'a' => buf.push(0x07),
                    'b' => buf.push(0x08),
                    'e' | 'E' => buf.push(0x1b),
                    'f' => buf.push(0x0c),
                    'v' => buf.push(0x0b),
                    '\\' | '\'' | '"' | '?' => push_char(buf, e),
                    'x' => buf.push(radix_digits(chars, 16, 2).unwrap_or(0) as u8),
                    'u' | 'U' => {
                        let max = if e == 'u' { 4 } else { 8 };
                        let ch = radix_digits(chars, 16, max).and_then(char::from_u32);
                        push_char(buf, ch.unwrap_or(char::REPLACEMENT_CHARACTER));
                    }
                    '0'..='7' => {
                        let first = e.to_digit(8).unwrap_or(0);
                        let rest = radix_digits(chars, 8, 2);
                        let value = match rest {
                            Some(r) if r < 8 => first * 8 + r,
                            Some(r) => first * 64 + r,
                            None => first,
                        };
                        buf.push(value as u8);
                    }
                    _ => {
                        buf.push(b'\\');
                        push_char(buf, e);
                    }
                }
            }
            _ => push_char(buf, c),
        }
    }
}

/// Up to `max` digits in `radix` from `chars`; `None` when there is none.
fn radix_digits(chars: &mut Chars, radix: u32, max: usize) -> Option<u32> {
    let mut value: Option<u32> = None;
    for _ in 0..max {
        let Some(d) = chars.peek().and_then(|&(_, c)| c.to_digit(radix)) else {
            break;
        };
        chars.next();
        value = Some(value.unwrap_or(0).wrapping_mul(radix).wrapping_add(d));
    }
    value
}

/// cmd.exe `^` handling, then the C runtime's argument splitting (`"…"`, `\"`).
fn tokenize_cmd(input: &str) -> Result<Vec<Token>, ImportError> {
    // Stage 1: cmd.exe. `^` escapes outside cmd quotes; `^` + newline continues the line,
    // `^` + newline + newline is a literal newline.
    let mut chars: Vec<(usize, char)> = Vec::new();
    let mut in_quote = false;
    let mut it = input.char_indices().peekable();
    while let Some((pos, c)) = it.next() {
        match c {
            '^' if !in_quote => {
                let Some((npos, n)) = it.next() else { break };
                let newline = match n {
                    '\n' => true,
                    '\r' if it.peek().is_some_and(|&(_, c)| c == '\n') => {
                        it.next();
                        true
                    }
                    _ => false,
                };
                if !newline {
                    chars.push((npos, n));
                } else if it.peek().is_some_and(|&(_, c)| c == '\n' || c == '\r') {
                    if it.next().is_some_and(|(_, c)| c == '\r') {
                        it.next();
                    }
                    chars.push((npos, '\n'));
                }
            }
            '"' => {
                in_quote = !in_quote;
                chars.push((pos, c));
            }
            _ => chars.push((pos, c)),
        }
    }
    // Stage 2: C runtime rules. 2n backslashes + `"` → n backslashes and a quote toggle,
    // 2n+1 → n backslashes and a literal `"`; other backslashes are literal.
    let mut tokens = Vec::new();
    let mut cur: Option<(usize, String)> = None;
    let mut open_quote: Option<usize> = None;
    let mut i = 0;
    while i < chars.len() {
        let (pos, c) = chars[i];
        i += 1;
        if c.is_whitespace() && open_quote.is_none() {
            if let Some((start, text)) = cur.take() {
                tokens.push(Token { pos: start, text });
            }
            continue;
        }
        let text = &mut cur.get_or_insert_with(|| (pos, String::new())).1;
        match c {
            '\\' => {
                let mut n = 1;
                while chars.get(i).is_some_and(|&(_, c)| c == '\\') {
                    n += 1;
                    i += 1;
                }
                if chars.get(i).is_some_and(|&(_, c)| c == '"') {
                    text.extend(std::iter::repeat_n('\\', n / 2));
                    if n % 2 == 1 {
                        text.push('"');
                        i += 1;
                    }
                } else {
                    text.extend(std::iter::repeat_n('\\', n));
                }
            }
            '"' => match open_quote {
                Some(_) if chars.get(i).is_some_and(|&(_, c)| c == '"') => {
                    text.push('"');
                    i += 1;
                }
                Some(_) => open_quote = None,
                None => open_quote = Some(pos),
            },
            _ => text.push(c),
        }
    }
    if let Some(position) = open_quote {
        return Err(ImportError::Syntax { position });
    }
    if let Some((start, text)) = cur {
        tokens.push(Token { pos: start, text });
    }
    Ok(tokens)
}

fn token(pos: usize, bytes: &[u8]) -> Token {
    Token {
        pos,
        text: String::from_utf8_lossy(bytes).into_owned(),
    }
}

fn push_char(buf: &mut Vec<u8>, c: char) {
    buf.extend_from_slice(c.encode_utf8(&mut [0; 4]).as_bytes());
}

/// curl's `--data-urlencode` encoding: everything but unreserved characters as `%XX`.
fn percent_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
            out.push(char::from(b));
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// `text` as form fields when it is an `application/x-www-form-urlencoded` payload:
/// `key=value` pairs joined by `&`, only URL-safe characters and `%XX` escapes.
fn form_fields(text: &str) -> Option<Vec<KeyValue>> {
    let safe = |b: u8| b.is_ascii_alphanumeric() || b"-._~*+%=".contains(&b);
    text.split('&')
        .map(|pair| {
            let (k, v) = pair.split_once('=')?;
            if k.is_empty() || !pair.bytes().all(safe) {
                return None;
            }
            Some(KeyValue::new(form_decode(k)?, form_decode(v)?))
        })
        .collect()
}

/// Decodes one form component: `+` is a space, `%XX` a byte; `None` on a bad escape.
fn form_decode(s: &str) -> Option<String> {
    let mut out = Vec::with_capacity(s.len());
    let mut bytes = s.bytes();
    while let Some(b) = bytes.next() {
        out.push(match b {
            b'+' => b' ',
            b'%' => {
                let hex = [bytes.next()?, bytes.next()?];
                if !hex.iter().all(u8::is_ascii_hexdigit) {
                    return None;
                }
                u8::from_str_radix(std::str::from_utf8(&hex).ok()?, 16).ok()?
            }
            b => b,
        });
    }
    String::from_utf8(out).ok()
}
