//! `{{template}}` tokenizing, analysis and interpolation (pure: no IO, clock or RNG).
//!
//! The engine supplies dynamic values, `process.env` and chained responses through
//! [`TemplateValues`].
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

use sendrook_model::{
    Auth, Body, Diagnostic, KeyValue, KvPart, McpTransport, PartValue, Request, TemplateField,
    TemplateIssue, VarScopes, Variables,
};

/// Variable values may nest templates this many levels deep.
const MAX_DEPTH: usize = 10;
/// Tokens one field may substitute (all nesting levels together).
const MAX_SUBSTITUTIONS: usize = 10_000;
/// Bytes substitution may insert into one field; the field's own text is not counted.
const MAX_SUBSTITUTED_BYTES: usize = 1 << 20;

/// `{{$uuid}}`, `{{$timestamp}}`, `{{$randomInt}}`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DynamicVar {
    Uuid,
    Timestamp,
    RandomInt,
}

/// When a chained request is (re)sent before its response is read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResendPolicy {
    Never,
    Missing,
    Expired { minutes: u32 },
}

/// What a `response(...)` expression reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Selector {
    Status,
    Header(String),
    Body,
    /// Full JSONPath; `.body.a.b` → `"$.a.b"`.
    BodyPath(String),
}

/// One `{{response("<ref>"[, "<resend>"]).<sel>}}` reference.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResponseExpr {
    /// Normalized text inside `{{ }}`; key of [`TemplateValues::responses`].
    pub key: String,
    pub target: String,
    pub resend: ResendPolicy,
    pub selector: Selector,
}

/// The engine's answer for one [`ResponseExpr`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChainValue {
    Value(String),
    Missing(Diagnostic),
}

/// Values the engine provides to [`resolve`].
pub struct TemplateValues<'a> {
    /// `None` = preview: dynamic tokens stay literal.
    pub dynamic: Option<&'a mut dyn FnMut(DynamicVar) -> String>,
    pub process_env: &'a Variables,
    pub responses: &'a BTreeMap<String, ChainValue>,
    /// Values of plugin template functions by name without `$` (`faker.name`);
    /// `None` or a `None` answer keeps the token literal.
    pub functions: Option<FunctionValue<'a>>,
}

/// The value of plugin template function `name` (without `$`); `None` keeps it literal.
pub type FunctionValue<'a> = &'a mut dyn FnMut(&str) -> Option<String>;

/// Inputs a request needs beyond its variable scopes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct References {
    pub process_env: BTreeSet<String>,
    pub responses: Vec<ResponseExpr>,
    pub prompts: BTreeSet<String>,
    /// Plugin template functions called, without `$`, once per occurrence in
    /// resolve order.
    pub functions: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TemplateResolution {
    pub request: Request,
    pub issues: Vec<TemplateIssue>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenKind {
    Variable,
    Dynamic,
    Env,
    Response,
    /// Starts with `response(` but does not parse; kept literal with a warning.
    InvalidResponse,
    Invalid,
}

/// One `{{...}}` span; `start..end` in UTF-8 bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    pub kind: TokenKind,
    pub name: String,
    pub start: u32,
    pub end: u32,
}

/// Splits `text` into template tokens. `{{` without a matching `}}` is plain text;
/// with nested openers the innermost `{{` wins (`{{{{x}}}}` → `{{x}}`).
pub fn tokenize(text: &str) -> Vec<Token> {
    let mut tokens = Vec::new();
    let mut cursor = 0;
    while let Some(open) = text[cursor..].find("{{").map(|i| cursor + i) {
        let Some(close) = text[open + 2..].find("}}").map(|i| open + 2 + i) else {
            break;
        };
        cursor = close + 2;
        let start = text[open..close].rfind("{{").map_or(open, |i| open + i);
        let inner = &text[start + 2..close];
        if inner.contains(['{', '}']) {
            continue;
        }
        let (kind, name) = classify(inner.trim());
        tokens.push(Token {
            kind,
            name,
            start: start as u32,
            end: cursor as u32,
        });
    }
    tokens
}

fn classify(inner: &str) -> (TokenKind, String) {
    let kind = if inner.is_empty() || inner == "$" {
        TokenKind::Invalid
    } else if inner.starts_with('$') {
        TokenKind::Dynamic
    } else if let Some(key) = inner.strip_prefix("process.env.") {
        if key.is_empty() {
            TokenKind::Invalid
        } else {
            return (TokenKind::Env, key.to_string());
        }
    } else if inner.starts_with("response(") {
        match parse_response(inner) {
            Some(expr) => return (TokenKind::Response, expr.target),
            None => TokenKind::InvalidResponse,
        }
    } else {
        TokenKind::Variable
    };
    (kind, inner.to_string())
}

fn dynamic_var(name: &str) -> Option<DynamicVar> {
    match name {
        "$uuid" => Some(DynamicVar::Uuid),
        "$timestamp" => Some(DynamicVar::Timestamp),
        "$randomInt" => Some(DynamicVar::RandomInt),
        _ => None,
    }
}

/// `$<ns>.<fn>` (`^[a-z][a-z0-9_]*\.[A-Za-z][A-Za-z0-9_]*$` after `$`) → `<ns>.<fn>`.
fn function_name(name: &str) -> Option<&str> {
    let call = name.strip_prefix('$')?;
    let (ns, func) = call.split_once('.')?;
    let ident = |s: &str, first: fn(&u8) -> bool, rest: fn(&u8) -> bool| {
        s.as_bytes().first().is_some_and(first)
            && s.as_bytes().iter().all(|b| rest(b) || *b == b'_')
    };
    let ns_ok = ident(ns, u8::is_ascii_lowercase, |b| {
        b.is_ascii_lowercase() || b.is_ascii_digit()
    });
    (ns_ok && ident(func, u8::is_ascii_alphabetic, u8::is_ascii_alphanumeric)).then_some(call)
}

/// `"text"` at the start of `s` → (`text`, rest after the closing quote).
fn quoted(s: &str) -> Option<(&str, &str)> {
    let s = s.trim_start().strip_prefix('"')?;
    let end = s.find('"')?;
    Some((&s[..end], &s[end + 1..]))
}

/// `name("arg")` → `arg`.
fn call_arg<'s>(sel: &'s str, name: &str) -> Option<&'s str> {
    let (arg, rest) = quoted(sel.strip_prefix(name)?.strip_prefix('(')?)?;
    (rest.trim() == ")").then_some(arg)
}

/// Parses `response("<ref>"[, "<resend>"]).<sel>` (trimmed token text).
fn parse_response(inner: &str) -> Option<ResponseExpr> {
    let (target, rest) = quoted(inner.strip_prefix("response(")?)?;
    if target.is_empty() {
        return None;
    }
    let rest = rest.trim_start();
    let (resend, rest) = match rest.strip_prefix(',') {
        Some(rest) => {
            let (policy, rest) = quoted(rest)?;
            let resend = match policy {
                "never" => ResendPolicy::Never,
                "missing" => ResendPolicy::Missing,
                _ => ResendPolicy::Expired {
                    minutes: policy.strip_prefix("expired:")?.parse().ok()?,
                },
            };
            (resend, rest.trim_start())
        }
        None => (ResendPolicy::Never, rest),
    };
    let sel = rest.strip_prefix(')')?.strip_prefix('.')?;
    let selector = match sel {
        "status" => Selector::Status,
        "body" => Selector::Body,
        _ => {
            if let Some(path) = sel.strip_prefix("body.").filter(|p| !p.is_empty()) {
                Selector::BodyPath(format!("$.{path}"))
            } else if let Some(path) = call_arg(sel, "body") {
                Selector::BodyPath(path.to_string())
            } else {
                Selector::Header(call_arg(sel, "header")?.to_string())
            }
        }
    };
    Some(ResponseExpr {
        key: inner.to_string(),
        target: target.to_string(),
        resend,
        selector,
    })
}

/// Winning `(value, prompt)` per variable name in [`VarScopes`] precedence order;
/// disabled rows skipped.
fn winners(s: &VarScopes) -> BTreeMap<&str, (&str, bool)> {
    let mut out = BTreeMap::new();
    let rows = s
        .global
        .iter()
        .chain(&s.collection)
        .chain(s.folders.iter().flatten())
        .chain(&s.environment);
    for v in rows.filter(|v| v.enabled) {
        out.insert(v.key.as_str(), (v.value.as_str(), v.prompt));
    }
    for layer in [&s.env_file, &s.prompt, &s.overrides, &s.data, &s.local] {
        for (k, v) in layer {
            out.insert(k.as_str(), (v.as_str(), false));
        }
    }
    out
}

/// Diagnostic `field` label and `index` of a field.
fn field_args(field: &TemplateField) -> (Cow<'static, str>, Option<u32>) {
    let kv = |part: &KvPart, labels: [&'static str; 3]| match part {
        KvPart::Key => labels[0],
        KvPart::Value => labels[1],
        KvPart::Path => labels[2],
    };
    let (label, index) = match field {
        TemplateField::Url => ("url", None),
        TemplateField::Body => ("body", None),
        TemplateField::BinaryPath => ("binary.path", None),
        TemplateField::GraphqlQuery => ("graphql.query", None),
        TemplateField::GraphqlVariables => ("graphql.variables", None),
        TemplateField::GrpcMessage => ("grpc.message", None),
        TemplateField::McpCommand => ("mcp.command", None),
        TemplateField::McpArguments => ("mcp.arguments", None),
        TemplateField::GraphqlInitPayload => ("graphql_ws.init_payload", None),
        TemplateField::SocketioAuth => ("socketio.auth", None),
        TemplateField::MqttClientId => ("mqtt.client_id", None),
        TemplateField::MqttWillTopic => ("mqtt.will.topic", None),
        TemplateField::MqttWillPayload => ("mqtt.will.payload", None),
        TemplateField::SoapWsdl => ("soap.wsdl", None),
        TemplateField::McpEnv { index, part } => (
            kv(part, ["mcp.env.key", "mcp.env.value", "mcp.env.value"]),
            Some(*index),
        ),
        TemplateField::Auth { key } => return (format!("auth.{key}").into(), None),
        TemplateField::Param { index, part } => (
            kv(part, ["param.key", "param.value", "param.value"]),
            Some(*index),
        ),
        TemplateField::Header { index, part } => (
            kv(part, ["header.name", "header.value", "header.value"]),
            Some(*index),
        ),
        TemplateField::Form { index, part } => (
            kv(part, ["form.key", "form.value", "form.value"]),
            Some(*index),
        ),
        TemplateField::Multipart { index, part } => (
            kv(part, ["multipart.key", "multipart.value", "multipart.path"]),
            Some(*index),
        ),
    };
    (label.into(), index)
}

/// Interpolation state. A `None` source (analyze/references) leaves its tokens
/// literal without a warning; `refs` records what the engine must supply.
/// The per-field budget: `subs` substitutions, `bytes` of template text produced
/// by nested expansion (the same in every run, as it never counts a value), and
/// `value_bytes` of inserted values, apart from one value over the cap
/// (`big_value`). Once `exhausted`, the rest of the field stays literal.
struct Ctx<'s, 'v> {
    vars: BTreeMap<&'s str, (&'s str, bool)>,
    dynamic: Option<&'v mut dyn FnMut(DynamicVar) -> String>,
    functions: Option<FunctionValue<'v>>,
    env: Option<&'v Variables>,
    responses: Option<&'v BTreeMap<String, ChainValue>>,
    refs: References,
    issues: Vec<TemplateIssue>,
    subs: usize,
    bytes: usize,
    value_bytes: usize,
    big_value: bool,
    exhausted: bool,
    warned: bool,
}

impl<'s> Ctx<'s, '_> {
    fn new(scopes: &'s VarScopes) -> Self {
        Ctx {
            vars: winners(scopes),
            dynamic: None,
            functions: None,
            env: None,
            responses: None,
            refs: References::default(),
            issues: Vec::new(),
            subs: 0,
            bytes: 0,
            value_bytes: 0,
            big_value: false,
            exhausted: false,
            warned: false,
        }
    }

    fn warn(&mut self, field: TemplateField, span: (u32, u32), code: &str, name: &str) {
        let (label, index) = field_args(&field);
        let mut d = Diagnostic::new(code, format!("{code}: {name} in {label}"))
            .arg("name", name)
            .arg("field", label);
        if let Some(index) = index {
            d = d.arg("index", index.to_string());
        }
        self.push(field, span, d);
    }

    fn push(&mut self, field: TemplateField, (start, end): (u32, u32), diagnostic: Diagnostic) {
        self.issues.push(TemplateIssue {
            field,
            start,
            end,
            diagnostic,
        });
    }

    /// One `template.recursion` warning per field for an exceeded budget.
    fn over_budget(&mut self, field: TemplateField, span: (u32, u32), name: &str) {
        if !self.warned {
            self.warned = true;
            self.warn(field, span, "template.recursion", name);
        }
    }

    /// Ends the field's budget.
    fn exhaust(&mut self, field: TemplateField, span: (u32, u32), name: &str) {
        self.exhausted = true;
        self.over_budget(field, span, name);
    }

    /// Expands `text`; issues of nested values point at the field token `top`.
    /// Nested text counts in `bytes`, a value token as its raw text; inserted
    /// values count in `value_bytes`, except one value over the cap per field.
    fn expand(
        &mut self,
        text: &str,
        field: TemplateField,
        top: Option<(u32, u32)>,
        stack: &mut Vec<&'s str>,
    ) -> String {
        let nested = top.is_some();
        let mut out = String::with_capacity(text.len());
        let mut last = 0;
        for t in tokenize(text) {
            let (start, end) = (t.start as usize, t.end as usize);
            let literal = &text[last..start];
            out.push_str(literal);
            if nested {
                self.bytes += literal.len();
            }
            let raw = &text[start..end];
            let span = top.unwrap_or((t.start, t.end));
            let leaf = t.kind != TokenKind::Variable;
            let value = if self.exhausted {
                None
            } else {
                self.token(t, raw, field.clone(), span, stack)
            };
            if nested && (leaf || value.is_none()) {
                self.bytes += raw.len();
            }
            match value {
                Some(v) if leaf && v.len() > MAX_SUBSTITUTED_BYTES && !self.big_value => {
                    self.big_value = true;
                    out.push_str(&v);
                }
                Some(v) if leaf && self.value_bytes + v.len() > MAX_SUBSTITUTED_BYTES => {
                    self.over_budget(field.clone(), span, raw[2..raw.len() - 2].trim());
                    out.push_str(raw);
                }
                Some(v) => {
                    if leaf {
                        self.value_bytes += v.len();
                    }
                    out.push_str(&v);
                }
                None => out.push_str(raw),
            }
            last = end;
        }
        let tail = &text[last..];
        out.push_str(tail);
        if nested {
            self.bytes += tail.len();
        }
        out
    }

    /// The replacement of one token; `None` keeps it literal.
    fn token(
        &mut self,
        t: Token,
        raw: &str,
        field: TemplateField,
        span: (u32, u32),
        stack: &mut Vec<&'s str>,
    ) -> Option<String> {
        if self.subs >= MAX_SUBSTITUTIONS {
            self.exhaust(field, span, raw[2..raw.len() - 2].trim());
            return None;
        }
        self.subs += 1;
        match t.kind {
            TokenKind::Invalid => None,
            TokenKind::InvalidResponse => {
                self.warn(field, span, "template.invalid_response", &t.name);
                None
            }
            TokenKind::Variable => {
                let Some((&name, &(value, prompt))) = self.vars.get_key_value(t.name.as_str())
                else {
                    self.warn(field, span, "template.undefined", &t.name);
                    return None;
                };
                if prompt {
                    self.refs.prompts.insert(t.name);
                    return None;
                }
                if stack.len() >= MAX_DEPTH || stack.contains(&name) {
                    self.warn(field, span, "template.recursion", name);
                    return None;
                }
                stack.push(name);
                let before = self.bytes;
                let out = self.expand(value, field.clone(), Some(span), stack);
                stack.pop();
                if self.bytes > MAX_SUBSTITUTED_BYTES {
                    // The caller counts the kept token instead.
                    self.bytes = before;
                    self.exhaust(field, span, name);
                    return None;
                }
                Some(out)
            }
            TokenKind::Dynamic => {
                if let Some(d) = dynamic_var(&t.name) {
                    return self.dynamic.as_mut().map(|f| f(d));
                }
                let Some(name) = function_name(&t.name) else {
                    self.warn(field, span, "template.unknown_dynamic", &t.name);
                    return None;
                };
                self.refs.functions.push(name.to_string());
                self.functions.as_mut().and_then(|f| f(name))
            }
            TokenKind::Env => {
                let env = self.env;
                let value = env.map(|env| env.get(&t.name).cloned());
                if value == Some(None) {
                    let name = format!("process.env.{}", t.name);
                    self.warn(field, span, "template.undefined", &name);
                }
                self.refs.process_env.insert(t.name);
                value.flatten()
            }
            TokenKind::Response => {
                let key = raw[2..raw.len() - 2].trim();
                if !self.refs.responses.iter().any(|r| r.key == key) {
                    self.refs.responses.extend(parse_response(key));
                }
                match self.responses?.get(key)? {
                    ChainValue::Value(v) => Some(v.clone()),
                    ChainValue::Missing(d) => {
                        self.push(field, span, d.clone());
                        None
                    }
                }
            }
        }
    }

    /// Expands every interpolated field of `request` in place (enabled rows only;
    /// never name/description).
    fn request(&mut self, request: &mut Request) {
        let mut f = |text: &mut String, field| {
            if text.contains("{{") {
                self.subs = 0;
                self.bytes = 0;
                self.value_bytes = 0;
                self.big_value = false;
                self.exhausted = false;
                self.warned = false;
                *text = self.expand(text, field, None, &mut Vec::new());
            }
        };
        f(&mut request.url, TemplateField::Url);
        fn rows(
            rows: &mut [KeyValue],
            f: &mut impl FnMut(&mut String, TemplateField),
            at: fn(u32, KvPart) -> TemplateField,
        ) {
            for (i, kv) in rows.iter_mut().enumerate().filter(|(_, kv)| kv.enabled) {
                f(&mut kv.key, at(i as u32, KvPart::Key));
                f(&mut kv.value, at(i as u32, KvPart::Value));
            }
        }
        rows(&mut request.params, &mut f, |index, part| {
            TemplateField::Param { index, part }
        });
        rows(&mut request.headers, &mut f, |index, part| {
            TemplateField::Header { index, part }
        });
        match &mut request.body {
            Body::None => {}
            Body::Graphql {
                query, variables, ..
            } => {
                f(query, TemplateField::GraphqlQuery);
                f(variables, TemplateField::GraphqlVariables);
            }
            Body::Raw { text, .. } => f(text, TemplateField::Body),
            Body::FormUrlencoded { fields, .. } => rows(fields, &mut f, |index, part| {
                TemplateField::Form { index, part }
            }),
            Body::Multipart { parts, .. } => {
                for (i, p) in parts.iter_mut().enumerate().filter(|(_, p)| p.enabled) {
                    let at = |part| TemplateField::Multipart {
                        index: i as u32,
                        part,
                    };
                    f(&mut p.name, at(KvPart::Key));
                    match &mut p.value {
                        PartValue::Text { value, .. } => f(value, at(KvPart::Value)),
                        PartValue::File { path, .. } => f(path, at(KvPart::Path)),
                    }
                }
            }
            Body::Binary { path, .. } => f(path, TemplateField::BinaryPath),
        }
        if let Some(grpc) = &mut request.grpc {
            f(&mut grpc.message, TemplateField::GrpcMessage);
        }
        if let Some(mcp) = &mut request.mcp {
            if let McpTransport::Stdio { command, env, .. } = &mut mcp.transport {
                f(command, TemplateField::McpCommand);
                rows(env, &mut f, |index, part| TemplateField::McpEnv {
                    index,
                    part,
                });
            }
            if let Some(call) = &mut mcp.call {
                f(&mut call.arguments, TemplateField::McpArguments);
            }
        }
        if let Some(ws) = &mut request.graphql_ws {
            f(&mut ws.url, TemplateField::Url);
            f(&mut ws.init_payload, TemplateField::GraphqlInitPayload);
        }
        if let Some(sio) = &mut request.socketio {
            f(&mut sio.auth, TemplateField::SocketioAuth);
        }
        if let Some(mqtt) = &mut request.mqtt {
            f(&mut mqtt.client_id, TemplateField::MqttClientId);
            if let Some(will) = &mut mqtt.will {
                f(&mut will.topic, TemplateField::MqttWillTopic);
                f(&mut will.payload, TemplateField::MqttWillPayload);
            }
        }
        if let Some(soap) = &mut request.soap {
            f(&mut soap.wsdl, TemplateField::SoapWsdl);
        }
        auth_fields(&mut request.auth, &mut f);
    }
}

/// Auth text fields by key: always present, and optional.
type AuthTexts<'a> = Vec<(&'static str, &'a mut String)>;
type AuthOptions<'a> = Vec<(&'static str, &'a mut Option<String>)>;

/// Calls `f` on every text field of `auth` with its `TemplateField::Auth` key
/// (the snake_case field name).
fn auth_fields(auth: &mut Auth, f: &mut impl FnMut(&mut String, TemplateField)) {
    let (texts, options): (AuthTexts, AuthOptions) = match auth {
        Auth::Inherit | Auth::None => return,
        Auth::Plugin(a) => {
            for (key, text) in &mut a.fields {
                f(text, TemplateField::Auth { key: key.clone() });
            }
            return;
        }
        Auth::Basic(a) => (
            vec![("username", &mut a.username), ("password", &mut a.password)],
            vec![],
        ),
        Auth::Bearer(a) => (
            vec![("token", &mut a.token)],
            vec![("prefix", &mut a.prefix)],
        ),
        Auth::ApiKey(a) => (vec![("key", &mut a.key), ("value", &mut a.value)], vec![]),
        Auth::Digest(a) => (
            vec![("username", &mut a.username), ("password", &mut a.password)],
            vec![],
        ),
        Auth::Oauth2(a) => (
            vec![
                ("token_url", &mut a.token_url),
                ("client_id", &mut a.client_id),
            ],
            vec![
                ("auth_url", &mut a.auth_url),
                ("device_url", &mut a.device_url),
                ("client_secret", &mut a.client_secret),
                ("scope", &mut a.scope),
                ("audience", &mut a.audience),
                ("resource", &mut a.resource),
                ("username", &mut a.username),
                ("password", &mut a.password),
                ("callback_url", &mut a.callback_url),
                ("token_prefix", &mut a.token_prefix),
                ("extra_params", &mut a.extra_params),
            ],
        ),
        Auth::AwsSigv4(a) => (
            vec![
                ("access_key", &mut a.access_key),
                ("secret_key", &mut a.secret_key),
                ("region", &mut a.region),
                ("service", &mut a.service),
            ],
            vec![("session_token", &mut a.session_token)],
        ),
        Auth::Jwt(a) => (
            vec![("payload_json", &mut a.payload_json)],
            vec![
                ("secret", &mut a.secret),
                ("private_key", &mut a.private_key),
                ("key_path", &mut a.key_path),
                ("header_json", &mut a.header_json),
                ("prefix", &mut a.prefix),
                ("query_key", &mut a.query_key),
            ],
        ),
        Auth::Oauth1(a) => (
            vec![("consumer_key", &mut a.consumer_key)],
            vec![
                ("consumer_secret", &mut a.consumer_secret),
                ("token", &mut a.token),
                ("token_secret", &mut a.token_secret),
                ("callback", &mut a.callback),
                ("verifier", &mut a.verifier),
                ("realm", &mut a.realm),
            ],
        ),
    };
    let options = options
        .into_iter()
        .filter_map(|(k, v)| v.as_mut().map(|v| (k, v)));
    for (key, text) in texts.into_iter().chain(options) {
        f(text, TemplateField::Auth { key: key.into() });
    }
}

/// Interpolates every template field of `request`.
pub fn resolve(
    request: &Request,
    scopes: &VarScopes,
    values: &mut TemplateValues,
) -> TemplateResolution {
    let mut ctx = Ctx::new(scopes);
    ctx.dynamic = match &mut values.dynamic {
        Some(f) => Some(&mut **f),
        None => None,
    };
    ctx.functions = match &mut values.functions {
        Some(f) => Some(&mut **f),
        None => None,
    };
    ctx.env = Some(values.process_env);
    ctx.responses = Some(values.responses);
    let mut request = request.clone();
    ctx.request(&mut request);
    TemplateResolution {
        request,
        issues: ctx.issues,
    }
}

/// Static warnings of `request` (no dynamic values, no responses).
pub fn analyze(request: &Request, scopes: &VarScopes) -> Vec<TemplateIssue> {
    let mut ctx = Ctx::new(scopes);
    ctx.request(&mut request.clone());
    ctx.issues
}

/// What the engine must supply before resolving `request`.
pub fn references(request: &Request, scopes: &VarScopes) -> References {
    let mut ctx = Ctx::new(scopes);
    ctx.request(&mut request.clone());
    ctx.refs
}
