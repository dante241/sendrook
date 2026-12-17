//! Plaintext secrets written into a request (`secret.plaintext` issues), moving one
//! into a secret variable (`Engine::secret_extract`) and masking the known secret shapes
//! in text leaving the machine ([`mask_text`]).

use std::sync::LazyLock;

use regex::{Regex, RegexSet};
use sendrook_model::{
    Auth, Body, Diagnostic, Extra, Id, Item, KeyValue, KvPart, PartValue, Request, RequestDraft,
    RequestKind, SecretScope, TemplateField, TemplateIssue, Variable, Workspace,
};
use sendrook_template::tokenize;

use crate::console_redact::MASK;
use crate::drafts::current;
use crate::sensitive::{HEADERS, QUERY};
use crate::{Engine, EngineError};
use sendrook_storage::secret_key;

const CODE: &str = "secret.plaintext";
/// Shorter values are never reported.
const MIN_CHARS: usize = 8;
/// Only this prefix of a raw body is scanned.
const BODY_CAP: usize = 1 << 20;

/// `(kind, pattern)` of the value shapes reported wherever they appear.
pub const PATTERNS: [(&str, &str); 7] = [
    ("aws_access_key", r"\b(?:AKIA|ASIA)[0-9A-Z]{16}\b"),
    (
        "jwt",
        r"\beyJ[A-Za-z0-9_-]{8,}\.eyJ[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]{8,}",
    ),
    (
        "github_token",
        r"\bgh[pousr]_[A-Za-z0-9]{36,}\b|\bgithub_pat_[A-Za-z0-9_]{60,}",
    ),
    ("slack_token", r"\bxox[abposr]-[A-Za-z0-9-]{10,}"),
    ("stripe_key", r"\b[sr]k_live_[A-Za-z0-9]{20,}"),
    ("google_api_key", r"\bAIza[0-9A-Za-z_-]{35}\b"),
    ("private_key", r"-----BEGIN (?:[A-Z]+ )?PRIVATE KEY-----"),
];

/// `(pattern, replacement)` masked only in text leaving the machine, before the leak
/// patterns: a whole PEM private key (its body too, `\n` escaped or not, up to the end
/// of a cut text) and the string value of a JSON field named like `private_key`.
const CONTEXT_PATTERNS: [(&str, &str); 2] = [
    (
        r"-----BEGIN (?:[A-Z]+ )?PRIVATE KEY-----[\s\S]*?(?:-----END (?:[A-Z]+ )?PRIVATE KEY-----|\z)",
        MASK,
    ),
    (
        r#"(?i)("[a-z0-9_-]*private[_-]?key"\s*:\s*")(?:[^"\\]|\\.)*""#,
        "${1}***\"",
    ),
];

/// One regex per pattern with its replacement; the patterns are constants checked by
/// the leak tests.
static LEAKS: LazyLock<Vec<(Regex, &'static str)>> = LazyLock::new(|| {
    CONTEXT_PATTERNS
        .into_iter()
        .chain(PATTERNS.iter().map(|(_, pattern)| (*pattern, MASK)))
        .filter_map(|(pattern, with)| Regex::new(pattern).ok().map(|r| (r, with)))
        .collect()
});

/// `text` with every leak pattern match replaced by `***`, and the count replaced.
pub fn mask_text(text: &str) -> (String, u32) {
    let mut out = text.to_owned();
    let mut count = 0u32;
    for (regex, with) in LEAKS.iter() {
        let hits = regex.find_iter(&out).count();
        if hits > 0 {
            count += u32::try_from(hits).unwrap_or(u32::MAX);
            out = regex.replace_all(&out, *with).into_owned();
        }
    }
    (out, count)
}

/// The set picks which patterns match; each regex then locates its spans.
struct Compiled {
    set: RegexSet,
    each: Vec<Regex>,
}

/// `None` only if a constant pattern failed to compile (caught by the tests).
static COMPILED: LazyLock<Option<Compiled>> = LazyLock::new(|| {
    let set = RegexSet::new(PATTERNS.iter().map(|p| p.1)).ok()?;
    let each = PATTERNS
        .iter()
        .map(|p| Regex::new(p.1))
        .collect::<Result<_, _>>()
        .ok()?;
    Some(Compiled { set, each })
});

/// A candidate secret: `start..end` in bytes of the field text.
struct Hit {
    kind: &'static str,
    start: usize,
    end: usize,
}

impl Hit {
    fn overlaps(&self, start: usize, end: usize) -> bool {
        self.start < end && start < self.end
    }
}

/// Every plaintext secret in `req` and its `auth`; spans in bytes of the field text.
pub(crate) fn scan(req: &Request, auth: &Auth) -> Vec<TemplateIssue> {
    let mut out = Vec::new();
    out_field(&mut out, TemplateField::Url, &req.url, query_hits(&req.url));
    for (i, p) in enabled(&req.params) {
        let named = is_listed(&QUERY, &p.key).then(|| whole(&p.value, "sensitive_query"));
        out_field(&mut out, kv_field(Kv::Param, i), &p.value, named);
    }
    for (i, h) in enabled(&req.headers) {
        out_field(&mut out, kv_field(Kv::Header, i), &h.value, header_hit(h));
    }
    match &req.body {
        Body::Raw { text, .. } => out_field(&mut out, TemplateField::Body, capped(text), None),
        Body::FormUrlencoded { fields, .. } => {
            for (i, f) in enabled(fields) {
                out_field(&mut out, kv_field(Kv::Form, i), &f.value, None);
            }
        }
        Body::Multipart { parts, .. } => {
            for (i, p) in parts.iter().enumerate().filter(|(_, p)| p.enabled) {
                if let PartValue::Text { value, .. } = &p.value {
                    out_field(&mut out, kv_field(Kv::Multipart, i), value, None);
                }
            }
        }
        Body::Graphql {
            query, variables, ..
        } => {
            out_field(&mut out, TemplateField::GraphqlQuery, capped(query), None);
            out_field(
                &mut out,
                TemplateField::GraphqlVariables,
                capped(variables),
                None,
            );
        }
        Body::None | Body::Binary { .. } => {}
    }
    match (req.kind, &req.socketio, &req.graphql_ws) {
        (RequestKind::Socketio, Some(sio), _) => {
            out_field(
                &mut out,
                TemplateField::SocketioAuth,
                capped(&sio.auth),
                None,
            );
        }
        (RequestKind::Graphql, _, Some(gql)) => {
            let payload = capped(&gql.init_payload);
            out_field(&mut out, TemplateField::GraphqlInitPayload, payload, None);
        }
        _ => {}
    }
    if let (RequestKind::Mqtt, Some(mqtt)) = (req.kind, &req.mqtt) {
        let client_id = capped(&mqtt.client_id);
        out_field(&mut out, TemplateField::MqttClientId, client_id, None);
        if let Some(will) = &mqtt.will {
            out_field(
                &mut out,
                TemplateField::MqttWillTopic,
                capped(&will.topic),
                None,
            );
            let payload = capped(&will.payload);
            out_field(&mut out, TemplateField::MqttWillPayload, payload, None);
        }
    }
    if let (RequestKind::Soap, Some(soap)) = (req.kind, &req.soap) {
        out_field(&mut out, TemplateField::SoapWsdl, capped(&soap.wsdl), None);
    }
    for key in AUTH_KEYS {
        if let Some(value) = auth_secret(auth, key) {
            let field = TemplateField::Auth {
                key: key.to_owned(),
            };
            out_field(&mut out, field, value, Some(whole(value, "auth_field")));
        }
    }
    out
}

/// The first [`BODY_CAP`] bytes of `text`, cut on a char boundary.
fn capped(text: &str) -> &str {
    let mut end = text.len().min(BODY_CAP);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

fn enabled(rows: &[KeyValue]) -> impl Iterator<Item = (usize, &KeyValue)> {
    rows.iter().enumerate().filter(|(_, r)| r.enabled)
}

fn is_listed(list: &[&str], name: &str) -> bool {
    list.iter().any(|n| n.eq_ignore_ascii_case(name.trim()))
}

/// The trimmed `value` as one hit.
fn whole(value: &str, kind: &'static str) -> Hit {
    Hit {
        kind,
        start: value.len() - value.trim_start().len(),
        end: value.trim_end().len(),
    }
}

/// `Authorization: Bearer|Basic <credential>` → the credential (`bearer`); other
/// listed headers → the whole value (`sensitive_header`).
fn header_hit(h: &KeyValue) -> Option<Hit> {
    if h.key.trim().eq_ignore_ascii_case("authorization") {
        let value = h.value.trim_start();
        let lead = h.value.len() - value.len();
        if let Some((scheme, rest)) = value.split_once(char::is_whitespace)
            && (scheme.eq_ignore_ascii_case("bearer") || scheme.eq_ignore_ascii_case("basic"))
        {
            let cred = rest.trim();
            let start = lead + scheme.len() + (rest.len() - rest.trim_start().len()) + 1;
            return Some(Hit {
                kind: "bearer",
                start,
                end: start + cred.len(),
            });
        }
    }
    is_listed(&HEADERS, &h.key).then(|| whole(&h.value, "sensitive_header"))
}

/// Values of listed parameters in the query part of `url`.
fn query_hits(url: &str) -> Vec<Hit> {
    let Some(q) = url.find('?') else {
        return vec![];
    };
    let query_end = url.find('#').filter(|&h| h > q).unwrap_or(url.len());
    let mut hits = vec![];
    let mut at = q + 1;
    for pair in url[q + 1..query_end].split('&') {
        if let Some((key, value)) = pair.split_once('=')
            && is_listed(&QUERY, key)
        {
            let start = at + key.len() + 1;
            hits.push(Hit {
                kind: "sensitive_query",
                start,
                end: start + value.len(),
            });
        }
        at += pair.len() + 1;
    }
    hits
}

/// Reports `named` hits plus pattern matches in `text`, skipping short values,
/// spans touching a `{{…}}` token and spans already reported in the field.
fn out_field(
    out: &mut Vec<TemplateIssue>,
    field: TemplateField,
    text: &str,
    named: impl IntoIterator<Item = Hit>,
) {
    let mut hits: Vec<Hit> = named.into_iter().collect();
    if let Some(c) = COMPILED.as_ref() {
        for i in c.set.matches(text).iter() {
            hits.extend(c.each[i].find_iter(text).map(|m| Hit {
                kind: PATTERNS[i].0,
                start: m.start(),
                end: m.end(),
            }));
        }
    }
    if hits.is_empty() {
        return;
    }
    let tokens = tokenize(text);
    let mut kept: Vec<Hit> = Vec::new();
    for h in hits {
        let short = text
            .get(h.start..h.end)
            .is_none_or(|s| s.chars().count() < MIN_CHARS);
        let templated = tokens
            .iter()
            .any(|t| h.overlaps(t.start as usize, t.end as usize));
        if !short && !templated && !kept.iter().any(|k| h.overlaps(k.start, k.end)) {
            kept.push(h);
        }
    }
    out.extend(kept.into_iter().map(|h| issue(field.clone(), h)));
}

fn issue(field: TemplateField, h: Hit) -> TemplateIssue {
    let (label, index) = label(&field);
    let mut d = Diagnostic::new(CODE, format!("{CODE}: {} in {label}", h.kind))
        .arg("kind", h.kind)
        .arg("field", label);
    if let Some(index) = index {
        d = d.arg("index", index.to_string());
    }
    TemplateIssue {
        field,
        start: h.start as u32,
        end: h.end as u32,
        diagnostic: d,
    }
}

/// Diagnostic `field` label and `index` of a field the scanner reports.
fn label(field: &TemplateField) -> (String, Option<u32>) {
    match field {
        TemplateField::Url => ("url".into(), None),
        TemplateField::Body => ("body".into(), None),
        TemplateField::BinaryPath => ("binary.path".into(), None),
        TemplateField::GraphqlQuery => ("graphql.query".into(), None),
        TemplateField::GraphqlVariables => ("graphql.variables".into(), None),
        TemplateField::GrpcMessage => ("grpc.message".into(), None),
        TemplateField::McpCommand => ("mcp.command".into(), None),
        TemplateField::McpArguments => ("mcp.arguments".into(), None),
        TemplateField::McpEnv { index, .. } => ("mcp.env.value".into(), Some(*index)),
        TemplateField::GraphqlInitPayload => ("graphql_ws.init_payload".into(), None),
        TemplateField::SocketioAuth => ("socketio.auth".into(), None),
        TemplateField::MqttClientId => ("mqtt.client_id".into(), None),
        TemplateField::MqttWillTopic => ("mqtt.will.topic".into(), None),
        TemplateField::MqttWillPayload => ("mqtt.will.payload".into(), None),
        TemplateField::SoapWsdl => ("soap.wsdl".into(), None),
        TemplateField::Auth { key } => (format!("auth.{key}"), None),
        TemplateField::Param { index, .. } => ("param.value".into(), Some(*index)),
        TemplateField::Header { index, .. } => ("header.value".into(), Some(*index)),
        TemplateField::Form { index, .. } => ("form.value".into(), Some(*index)),
        TemplateField::Multipart { index, .. } => ("multipart.value".into(), Some(*index)),
    }
}

enum Kv {
    Param,
    Header,
    Form,
    Multipart,
}

fn kv_field(kind: Kv, index: usize) -> TemplateField {
    let (index, part) = (index as u32, KvPart::Value);
    match kind {
        Kv::Param => TemplateField::Param { index, part },
        Kv::Header => TemplateField::Header { index, part },
        Kv::Form => TemplateField::Form { index, part },
        Kv::Multipart => TemplateField::Multipart { index, part },
    }
}

/// Auth fields holding a secret, by `TemplateField::Auth` key.
pub(crate) const AUTH_KEYS: [&str; 10] = [
    "password",
    "token",
    "value",
    "secret_key",
    "client_secret",
    "secret",
    "private_key",
    "consumer_secret",
    "token_secret",
    "session_token",
];

fn auth_secret<'a>(auth: &'a Auth, key: &str) -> Option<&'a str> {
    match (auth, key) {
        (Auth::Basic(a), "password") => Some(&a.password),
        (Auth::Digest(a), "password") => Some(&a.password),
        (Auth::Bearer(a), "token") => Some(&a.token),
        (Auth::ApiKey(a), "value") => Some(&a.value),
        (Auth::AwsSigv4(a), "secret_key") => Some(&a.secret_key),
        (Auth::AwsSigv4(a), "session_token") => a.session_token.as_deref(),
        (Auth::Oauth2(a), "client_secret") => a.client_secret.as_deref(),
        (Auth::Oauth2(a), "password") => a.password.as_deref(),
        (Auth::Jwt(a), "secret") => a.secret.as_deref(),
        (Auth::Jwt(a), "private_key") => a.private_key.as_deref(),
        (Auth::Oauth1(a), "consumer_secret") => a.consumer_secret.as_deref(),
        (Auth::Oauth1(a), "token") => a.token.as_deref(),
        (Auth::Oauth1(a), "token_secret") => a.token_secret.as_deref(),
        _ => None,
    }
}

pub(crate) fn auth_secret_mut<'a>(auth: &'a mut Auth, key: &str) -> Option<&'a mut String> {
    match (auth, key) {
        (Auth::Basic(a), "password") => Some(&mut a.password),
        (Auth::Digest(a), "password") => Some(&mut a.password),
        (Auth::Bearer(a), "token") => Some(&mut a.token),
        (Auth::ApiKey(a), "value") => Some(&mut a.value),
        (Auth::AwsSigv4(a), "secret_key") => Some(&mut a.secret_key),
        (Auth::AwsSigv4(a), "session_token") => a.session_token.as_mut(),
        (Auth::Oauth2(a), "client_secret") => a.client_secret.as_mut(),
        (Auth::Oauth2(a), "password") => a.password.as_mut(),
        (Auth::Jwt(a), "secret") => a.secret.as_mut(),
        (Auth::Jwt(a), "private_key") => a.private_key.as_mut(),
        (Auth::Oauth1(a), "consumer_secret") => a.consumer_secret.as_mut(),
        (Auth::Oauth1(a), "token") => a.token.as_mut(),
        (Auth::Oauth1(a), "token_secret") => a.token_secret.as_mut(),
        _ => None,
    }
}

/// The text of `field` in `req`, for editing.
fn field_mut<'a>(req: &'a mut Request, field: &TemplateField) -> Option<&'a mut String> {
    fn kv(rows: &mut [KeyValue], index: u32, part: KvPart) -> Option<&mut String> {
        rows.get_mut(index as usize).map(|r| match part {
            KvPart::Key => &mut r.key,
            KvPart::Value | KvPart::Path => &mut r.value,
        })
    }
    match (field, &mut req.body) {
        (TemplateField::Url, _) => Some(&mut req.url),
        (TemplateField::Param { index, part }, _) => kv(&mut req.params, *index, *part),
        (TemplateField::Header { index, part }, _) => kv(&mut req.headers, *index, *part),
        (TemplateField::Auth { key }, _) => auth_secret_mut(&mut req.auth, key),
        (TemplateField::Body, Body::Raw { text, .. }) => Some(text),
        (TemplateField::Form { index, part }, Body::FormUrlencoded { fields, .. }) => {
            kv(fields, *index, *part)
        }
        (TemplateField::Multipart { index, part }, Body::Multipart { parts, .. }) => {
            let p = parts.get_mut(*index as usize)?;
            match (part, &mut p.value) {
                (KvPart::Key, _) => Some(&mut p.name),
                (_, PartValue::Text { value, .. }) => Some(value),
                (_, PartValue::File { path, .. }) => Some(path),
            }
        }
        (TemplateField::BinaryPath, Body::Binary { path, .. }) => Some(path),
        (TemplateField::GraphqlQuery, Body::Graphql { query, .. }) => Some(query),
        (TemplateField::GraphqlVariables, Body::Graphql { variables, .. }) => Some(variables),
        (TemplateField::SocketioAuth, _) => req.socketio.as_mut().map(|s| &mut s.auth),
        (TemplateField::GraphqlInitPayload, _) => {
            req.graphql_ws.as_mut().map(|g| &mut g.init_payload)
        }
        (TemplateField::MqttClientId, _) => req.mqtt.as_mut().map(|m| &mut m.client_id),
        (TemplateField::MqttWillTopic, _) => {
            let will = req.mqtt.as_mut()?.will.as_mut()?;
            Some(&mut will.topic)
        }
        (TemplateField::MqttWillPayload, _) => {
            let will = req.mqtt.as_mut()?.will.as_mut()?;
            Some(&mut will.payload)
        }
        (TemplateField::SoapWsdl, _) => req.soap.as_mut().map(|s| &mut s.wsdl),
        _ => None,
    }
}

/// Byte offset of UTF-16 offset `at` in `text`, if it falls on a char boundary.
fn byte_at(text: &str, at: u32) -> Option<usize> {
    let mut units = 0u32;
    for (i, c) in text.char_indices() {
        if units == at {
            return Some(i);
        }
        if units > at {
            return None;
        }
        units += c.len_utf16() as u32;
    }
    (units == at).then_some(text.len())
}

/// The variable rows of `scope` in `ws`; machine scopes have none.
fn rows_mut<'a>(
    ws: &'a mut Workspace,
    scope: &SecretScope,
    name: &str,
) -> Result<&'a mut Vec<Variable>, EngineError> {
    fn walk(items: &mut [Item], id: Id) -> Option<&mut Vec<Variable>> {
        items.iter_mut().find_map(|item| match item {
            Item::Folder(f) => {
                if f.id == id {
                    Some(&mut f.variables)
                } else {
                    walk(&mut f.items, id)
                }
            }
            Item::Request(_) => None,
        })
    }
    match scope {
        SecretScope::Globals => Ok(&mut ws.variables),
        SecretScope::Environment { id } => ws
            .environments
            .iter_mut()
            .find(|e| e.id == *id)
            .map(|e| &mut e.variables)
            .ok_or_else(|| EngineError::EnvNotFound(id.to_string())),
        SecretScope::Collection { id } | SecretScope::Folder { id } => ws
            .collections
            .iter_mut()
            .find_map(|c| {
                if c.id == *id {
                    Some(&mut c.variables)
                } else {
                    walk(&mut c.items, *id)
                }
            })
            .ok_or(EngineError::NotFound(*id)),
        SecretScope::ClientCert { .. }
        | SecretScope::Proxy { .. }
        | SecretScope::Ai { .. }
        | SecretScope::McpServer => Err(EngineError::SecretNotSecret {
            key: name.to_owned(),
        }),
    }
}

impl Engine {
    /// Moves the text at `start..end` (UTF-16) of `field` of request `request_id` into
    /// a new secret variable `name` of `scope`, leaving `{{name}}` in the draft.
    /// An existing secret row `name` is reused; a plain one is `secret.name_taken`.
    /// Nothing changes unless `expected_revision` is the current vars revision.
    #[allow(clippy::too_many_arguments)]
    pub async fn secret_extract(
        &self,
        request_id: Id,
        field: TemplateField,
        start: u32,
        end: u32,
        name: String,
        scope: SecretScope,
        expected_revision: u64,
    ) -> Result<RequestDraft, EngineError> {
        let mut s = self.session().await?;
        if s.read_only {
            return Err(EngineError::ReadOnly);
        }
        if expected_revision != s.vars_revision {
            return Err(EngineError::StaleVarsRevision);
        }
        let mut draft = current(&s, request_id)?;
        let text = field_mut(&mut draft.request, &field).ok_or(EngineError::SecretSpanInvalid)?;
        let (Some(from), Some(to)) = (byte_at(text, start), byte_at(text, end)) else {
            return Err(EngineError::SecretSpanInvalid);
        };
        if from >= to {
            return Err(EngineError::SecretSpanInvalid);
        }
        let value = text[from..to].to_owned();
        text.replace_range(from..to, &format!("{{{{{name}}}}}"));

        let existing = rows_mut(&mut s.workspace, &scope, &name)?
            .iter()
            .find(|v| v.key == name)
            .map(|v| v.secret);
        if existing == Some(false) {
            return Err(EngineError::SecretNameTaken { name });
        }
        let store = self.secret_store(&s.root);
        let store_key = secret_key(&s.workspace.id, &scope, &name);
        let (st, k) = (store.clone(), store_key.clone());
        self.blocking(move || st.set(&k, &value)).await??;
        let row = name.clone();
        let written = self
            .write_vars(&mut s, expected_revision, |ws| {
                let rows = rows_mut(ws, &scope, &row)?;
                if !rows.iter().any(|v| v.key == row) {
                    rows.push(Variable {
                        key: row,
                        value: String::new(),
                        enabled: true,
                        prompt: false,
                        secret: true,
                        description: None,
                        extra: Extra::new(),
                    });
                }
                Ok(())
            })
            .await;
        if let Err(e) = written {
            if existing.is_none() {
                // Best effort: the value must not outlive a row that was never written.
                let _ = self.blocking(move || store.delete(&store_key)).await;
            }
            return Err(e);
        }
        draft.dirty = true;
        s.drafts.0.insert(request_id, draft.clone());
        self.publish_vars(&s);
        Ok(draft)
    }
}
