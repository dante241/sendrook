//! Collections as HAR 1.2.
//!
//! One entry per request in tree order. `{{var}}` references are kept; `:name` path
//! segments take their path param value (an empty value keeps `:name`). Enabled headers
//! of the collection, then each folder, then the request are folded in, followed by the
//! header (or query pair) of the auth in effect: a literal Bearer token or API key is
//! written as `***`, Basic always as `Basic ***`, a literal password in the URL's
//! userinfo as `user:***@` (each with `export.credential_masked`); other auth kinds are
//! left out with `export.auth_unsupported`. File contents (multipart file parts, binary
//! bodies) are not written (`export.file_content_skipped`); request settings and every
//! non-empty `extra` key (Bruno blocks…) and scripts have no place in HAR
//! (`export.field_dropped`; for scripts with `field: "scripts"`). The
//! response is the request's first example, or an empty one with status 0. Times and
//! dates are fixed so the same collection always exports the same text.

use std::borrow::Cow;

use sendrook_model::{
    Auth, AuthPlacement, Body, Collection, Diagnostic, Exported, Extra, HttpVersion, Item,
    KeyValue, PartValue, RawLang, Request, RequestKind, Scripts,
};
use serde_json::{Map, Value, json};

use super::postman::ExampleIn;

const FORMAT: &str = "har";
const MASK: &str = "***";
const STARTED: &str = "1970-01-01T00:00:00.000Z";
const HTTP_1_1: &str = "HTTP/1.1";

/// `collection` (with `examples`) as a HAR 1.2 log.
pub fn export(collection: &Collection, examples: &[ExampleIn<'_>]) -> Exported {
    let mut w = Writer {
        examples,
        warnings: vec![],
        entries: vec![],
    };
    let location = collection.name.as_str();
    w.extra(&collection.extra, &collection.scripts, location);
    let scope = Scope {
        headers: enabled(&collection.headers).collect(),
        auth: &collection.auth,
    };
    w.items(&collection.items, &scope, location);

    let log = json!({
        "log": {
            "version": "1.2",
            "creator": {"name": "Sendrook", "version": env!("CARGO_PKG_VERSION")},
            "entries": w.entries,
        }
    });
    let mut text = serde_json::to_string_pretty(&log).unwrap_or_default();
    text.push('\n');
    Exported {
        text,
        warnings: w.warnings,
    }
}

/// Headers and auth a request inherits from its collection and folders.
struct Scope<'a> {
    headers: Vec<&'a KeyValue>,
    auth: &'a Auth,
}

struct Writer<'a> {
    examples: &'a [ExampleIn<'a>],
    warnings: Vec<Diagnostic>,
    entries: Vec<Value>,
}

impl<'a> Writer<'a> {
    fn items(&mut self, items: &'a [Item], scope: &Scope<'a>, parent: &str) {
        for item in items {
            match item {
                Item::Folder(f) => {
                    let location = format!("{parent} / {}", f.name);
                    self.extra(&f.extra, &f.scripts, &location);
                    let mut headers = scope.headers.clone();
                    headers.extend(enabled(&f.headers));
                    let auth = if f.auth.is_inherit() {
                        scope.auth
                    } else {
                        &f.auth
                    };
                    self.items(&f.items, &Scope { headers, auth }, &location);
                }
                Item::Request(r) => {
                    if let Some(skipped) = kind_skipped(r, parent) {
                        self.warnings.push(skipped);
                        continue;
                    }
                    let location = format!("{parent} / {}", r.name);
                    let entry = self.entry(r, scope, &location);
                    self.entries.push(entry);
                }
            }
        }
    }

    fn entry(&mut self, r: &Request, scope: &Scope<'_>, location: &str) -> Value {
        let r = &*soap_as_http(r);
        self.extra(&r.extra, &r.scripts, location);
        if !r.assertions.is_empty() {
            self.warnings.push(assertions_dropped(location));
        }
        if !r.settings.is_empty() {
            self.warn(
                "export.field_dropped",
                &format!("{location}.settings"),
                "not supported by HAR, left out",
            );
        }
        let mut headers: Vec<Value> = scope
            .headers
            .iter()
            .copied()
            .chain(enabled(&r.headers))
            .map(|h| pair(&h.key, &h.value))
            .collect();
        let mut query: Vec<(String, String)> = enabled(&r.params)
            .map(|p| (p.key.clone(), p.value.clone()))
            .collect();
        let auth = if r.auth.is_inherit() {
            scope.auth
        } else {
            &r.auth
        };
        self.auth(auth, location, &mut headers, &mut query);

        let mut url = path_params(&r.url, &r.path_params);
        if !query.is_empty() {
            url.push(if url.contains('?') { '&' } else { '?' });
            let pairs: Vec<String> = query.iter().map(|(k, v)| format!("{k}={v}")).collect();
            url.push_str(&pairs.join("&"));
        }
        if let Some(masked) = mask_userinfo(&url) {
            self.masked(location);
            url = masked;
        }

        let mut request = Map::new();
        request.insert("method".into(), wire_method(r).into());
        request.insert("url".into(), url.into());
        request.insert("httpVersion".into(), HTTP_1_1.into());
        request.insert("cookies".into(), json!([]));
        request.insert("headers".into(), headers.into());
        request.insert(
            "queryString".into(),
            query.iter().map(|(k, v)| pair(k, v)).collect(),
        );
        if let Some(post) = self.post_data(r, location) {
            request.insert("postData".into(), post);
        }
        request.insert("headersSize".into(), (-1).into());
        request.insert("bodySize".into(), (-1).into());

        let response = self
            .examples
            .iter()
            .find(|e| e.example.request_id == r.id)
            .map_or_else(empty_response, response);
        json!({
            "startedDateTime": STARTED,
            "time": 0,
            "request": request,
            "response": response,
            "cache": {},
            "timings": {"send": 0, "wait": 0, "receive": 0},
        })
    }

    /// The header or query pair `auth` adds, masked where it holds a literal credential.
    fn auth(
        &mut self,
        auth: &Auth,
        location: &str,
        headers: &mut Vec<Value>,
        query: &mut Vec<(String, String)>,
    ) {
        match auth {
            Auth::Inherit | Auth::None => {}
            Auth::Basic(_) => {
                self.masked(location);
                headers.push(pair("Authorization", &format!("Basic {MASK}")));
            }
            Auth::Bearer(b) => {
                let token = self.credential(&b.token, location);
                let prefix = b.prefix.as_deref().unwrap_or("Bearer");
                headers.push(pair("Authorization", &format!("{prefix} {token}")));
            }
            Auth::ApiKey(k) => {
                let value = self.credential(&k.value, location);
                match k.add_to {
                    AuthPlacement::Header => headers.push(pair(&k.key, &value)),
                    AuthPlacement::Query => query.push((k.key.clone(), value)),
                }
            }
            Auth::Digest(_)
            | Auth::Oauth2(_)
            | Auth::AwsSigv4(_)
            | Auth::Jwt(_)
            | Auth::Oauth1(_)
            | Auth::Plugin(_) => self.warnings.push(
                Diagnostic::new(
                    "export.auth_unsupported",
                    format!("{location}: auth not supported by HAR, left out"),
                )
                .arg("location", location)
                .arg("lang", FORMAT)
                .arg("auth", auth_id(auth)),
            ),
        }
    }

    /// `value`, or `***` (reported) when it is a literal.
    fn credential(&mut self, value: &str, location: &str) -> String {
        if is_literal(value) {
            self.masked(location);
            MASK.into()
        } else {
            value.into()
        }
    }

    fn masked(&mut self, location: &str) {
        self.warn(
            "export.credential_masked",
            location,
            "credential written as ***",
        );
    }

    fn post_data(&mut self, r: &Request, location: &str) -> Option<Value> {
        let content_type = r
            .headers
            .iter()
            .find(|h| h.enabled && h.key.eq_ignore_ascii_case("Content-Type"))
            .map(|h| h.value.as_str());
        Some(match &r.body {
            Body::None => return None,
            Body::Graphql {
                query,
                variables,
                operation_name,
                ..
            } => json!({
                "mimeType": content_type.unwrap_or("application/json"),
                "text": graphql_json(query, variables, operation_name.as_deref()),
            }),
            Body::Raw { lang, text, .. } => {
                let mime = content_type.unwrap_or(match lang {
                    RawLang::Json => "application/json",
                    RawLang::Xml => "application/xml",
                    RawLang::Text => "text/plain",
                    RawLang::Html => "text/html",
                    RawLang::Javascript => "application/javascript",
                });
                json!({"mimeType": mime, "text": text})
            }
            Body::FormUrlencoded { fields, .. } => {
                let fields: Vec<&KeyValue> = enabled(fields).collect();
                let text: Vec<String> = fields
                    .iter()
                    .map(|f| format!("{}={}", f.key, f.value))
                    .collect();
                json!({
                    "mimeType": "application/x-www-form-urlencoded",
                    "params": fields.iter().map(|f| pair(&f.key, &f.value)).collect::<Vec<_>>(),
                    "text": text.join("&"),
                })
            }
            Body::Multipart { parts, .. } => {
                let mut params = vec![];
                for part in parts.iter().filter(|p| p.enabled) {
                    match &part.value {
                        PartValue::Text { value, .. } => params.push(pair(&part.name, value)),
                        PartValue::File {
                            path, content_type, ..
                        } => {
                            self.file_skipped(&format!("{location}.body.{}", part.name));
                            let mut p = Map::new();
                            p.insert("name".into(), part.name.as_str().into());
                            p.insert("fileName".into(), file_name(path).into());
                            if let Some(ct) = content_type {
                                p.insert("contentType".into(), ct.as_str().into());
                            }
                            params.push(Value::Object(p));
                        }
                    }
                }
                json!({"mimeType": "multipart/form-data", "params": params})
            }
            Body::Binary { .. } => {
                self.file_skipped(&format!("{location}.body"));
                json!({
                    "mimeType": content_type.unwrap_or("application/octet-stream"),
                    "text": "",
                })
            }
        })
    }

    fn file_skipped(&mut self, location: &str) {
        self.warn(
            "export.file_content_skipped",
            location,
            "file content not written",
        );
    }

    fn extra(&mut self, extra: &Extra, scripts: &Scripts, location: &str) {
        if !scripts.is_empty() {
            self.warnings.push(scripts_dropped(location, FORMAT, "HAR"));
        }
        for key in unmapped(extra) {
            self.warn(
                "export.field_dropped",
                &format!("{location}.{key}"),
                "not supported by HAR, left out",
            );
        }
    }

    fn warn(&mut self, code: &str, location: &str, message: &str) {
        let mut d =
            Diagnostic::new(code, format!("{location}: {message}")).arg("location", location);
        if code == "export.field_dropped" {
            d = d.arg("format", FORMAT);
        }
        self.warnings.push(d);
    }
}

/// The response of a saved example; its headers come already masked.
fn response(e: &ExampleIn<'_>) -> Value {
    let r = &e.example.response;
    let header = |name: &str| {
        r.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    };
    let body = e.body.unwrap_or_default();
    let mut content = Map::new();
    content.insert("size".into(), body.len().into());
    content.insert(
        "mimeType".into(),
        header("Content-Type").unwrap_or("x-unknown").into(),
    );
    if e.body.is_some() {
        content.insert("text".into(), body.into());
    }
    let version = match r.version {
        HttpVersion::Http11 => HTTP_1_1,
        HttpVersion::Http2 => "HTTP/2",
    };
    json!({
        "status": r.status,
        "statusText": r.reason,
        "httpVersion": version,
        "cookies": [],
        "headers": r.headers.iter().map(|(k, v)| pair(k, v)).collect::<Vec<_>>(),
        "content": content,
        "redirectURL": header("Location").unwrap_or_default(),
        "headersSize": -1,
        "bodySize": -1,
    })
}

/// The response of a request without examples.
fn empty_response() -> Value {
    json!({
        "status": 0,
        "statusText": "",
        "httpVersion": HTTP_1_1,
        "cookies": [],
        "headers": [],
        "content": {"size": 0, "mimeType": "x-unknown"},
        "redirectURL": "",
        "headersSize": -1,
        "bodySize": -1,
    })
}

fn enabled(rows: &[KeyValue]) -> impl Iterator<Item = &KeyValue> {
    rows.iter().filter(|r| r.enabled)
}

fn pair(name: &str, value: &str) -> Value {
    json!({"name": name, "value": value})
}

/// `url` with each `:name` path segment replaced by its non-empty path param value.
fn path_params(url: &str, params: &[KeyValue]) -> String {
    if params.is_empty() {
        return url.to_owned();
    }
    url.split('/')
        .map(|segment| {
            segment
                .strip_prefix(':')
                .and_then(|name| params.iter().find(|p| p.key == name))
                .filter(|p| !p.value.is_empty())
                .map_or(segment, |p| p.value.as_str())
        })
        .collect::<Vec<_>>()
        .join("/")
}

/// The last component of `path`.
fn file_name(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

/// The serde id of `auth`'s kind (`digest`, `aws_sigv4`…), the `auth` arg of
/// `export.auth_unsupported`.
pub(super) fn auth_id(auth: &Auth) -> &'static str {
    match auth {
        Auth::Inherit => "inherit",
        Auth::None => "none",
        Auth::Basic(_) => "basic",
        Auth::Bearer(_) => "bearer",
        Auth::ApiKey(_) => "api_key",
        Auth::Digest(_) => "digest",
        Auth::Oauth2(_) => "oauth2",
        Auth::AwsSigv4(_) => "aws_sigv4",
        Auth::Jwt(_) => "jwt",
        Auth::Oauth1(_) => "oauth1",
        Auth::Plugin(_) => "plugin",
    }
}

/// `export.field_dropped {field: "scripts"}` for the scripts of the node at `location`.
pub(super) fn scripts_dropped(location: &str, format: &str, label: &str) -> Diagnostic {
    let at = format!("{location}.scripts");
    Diagnostic::new(
        "export.field_dropped",
        format!("{at}: not supported by {label}, left out"),
    )
    .arg("location", at)
    .arg("format", format)
    .arg("field", "scripts")
}

/// The method on the wire: a GraphQL body always goes out as `POST`.
pub(super) fn wire_method(r: &Request) -> &str {
    match r.body {
        Body::Graphql { .. } => "POST",
        _ => &r.method,
    }
}

/// A GraphQL body as the JSON the transport sends: `query`, then `variables` (the text
/// parsed, kept as a string when it is not JSON; left out when blank), then
/// `operationName` (left out when empty). `{{…}}` references stay as written.
pub(super) fn graphql_json(query: &str, variables: &str, operation_name: Option<&str>) -> String {
    #[derive(serde::Serialize)]
    struct Wire<'a> {
        query: &'a str,
        #[serde(skip_serializing_if = "Option::is_none")]
        variables: Option<Value>,
        #[serde(rename = "operationName", skip_serializing_if = "Option::is_none")]
        operation_name: Option<&'a str>,
    }
    let variables = (!variables.trim().is_empty()).then(|| {
        serde_json::from_str(variables).unwrap_or_else(|_| Value::String(variables.into()))
    });
    let wire = Wire {
        query,
        variables,
        operation_name: operation_name.filter(|o| !o.is_empty()),
    };
    serde_json::to_string(&wire).unwrap_or_default()
}

/// WebSocket, SSE, gRPC, MCP, Socket.IO and MQTT requests have no place in a collection
/// export: left out with one `export.kind_skipped` each. `parent` is the location of the
/// node holding `r`.
pub(super) fn kind_skipped(r: &Request, parent: &str) -> Option<Diagnostic> {
    let kind = match r.kind {
        RequestKind::Websocket => "websocket",
        RequestKind::Sse => "sse",
        RequestKind::Grpc => "grpc",
        RequestKind::Mcp => "mcp",
        RequestKind::Socketio => "socketio",
        RequestKind::Mqtt => "mqtt",
        RequestKind::Http | RequestKind::Graphql | RequestKind::Soap => return None,
    };
    let location = format!("{parent} / {}", r.name);
    Some(
        Diagnostic::new(
            "export.kind_skipped",
            format!("{location}: {kind} requests are not exported, left out"),
        )
        .arg("location", location)
        .arg("kind", kind),
    )
}

/// A SOAP request as the plain `POST` it is on the wire: its rows plus each header of
/// [`SoapSpec::auto_headers`](sendrook_model::SoapSpec::auto_headers) the user has not
/// set (enabled row of the same name) or disabled. Other requests are returned as is.
pub(super) fn soap_as_http(r: &Request) -> Cow<'_, Request> {
    let Some(soap) = r.soap.as_ref().filter(|_| r.kind == RequestKind::Soap) else {
        return Cow::Borrowed(r);
    };
    let mut out = r.clone();
    for (name, value) in soap.auto_headers() {
        let taken = |n: &str| n.eq_ignore_ascii_case(name);
        if !(r.headers.iter()).any(|h| h.enabled && taken(&h.key))
            && !(r.disabled_auto_headers.iter()).any(|h| taken(h))
        {
            out.headers.push(KeyValue::new(name, value));
        }
    }
    Cow::Owned(out)
}

/// Assertion rows have no place in any export format; one warning per request,
/// disabled rows included.
pub(super) fn assertions_dropped(location: &str) -> Diagnostic {
    Diagnostic::new(
        "export.assertions_dropped",
        format!("{location}: assertions are not exported"),
    )
    .arg("location", location)
}

/// The `extra` keys holding something: none has a place in HAR or OpenAPI. `openapi`
/// is the link to a spec, not request data, so it is never reported as dropped.
pub(super) fn unmapped(extra: &Extra) -> impl Iterator<Item = &str> {
    extra
        .iter()
        .filter(|(k, _)| k.as_str() != "openapi")
        .filter(|(_, v)| match v {
            Value::Null => false,
            Value::String(s) => !s.is_empty(),
            Value::Array(a) => !a.is_empty(),
            Value::Object(o) => !o.is_empty(),
            Value::Bool(_) | Value::Number(_) => true,
        })
        .map(|(k, _)| k.as_str())
}

/// `url` with a literal userinfo password written as `***` (`user:***@host`), or `None`
/// when its authority holds no such password.
pub(super) fn mask_userinfo(url: &str) -> Option<String> {
    let scheme_end = url.find("://")?;
    if url[..scheme_end].contains(['/', '?', '#']) {
        return None;
    }
    let start = scheme_end + 3;
    let end = url[start..]
        .find(['/', '?', '#'])
        .map_or(url.len(), |i| start + i);
    let at = start + url[start..end].rfind('@')?;
    let colon = start + url[start..at].find(':')?;
    let password = &url[colon + 1..at];
    if password == MASK || !is_literal(password) {
        return None;
    }
    Some(format!("{}{MASK}{}", &url[..=colon], &url[at..]))
}

/// Non-empty and not exactly one `{{variable}}` reference.
fn is_literal(value: &str) -> bool {
    let v = value.trim();
    if v.is_empty() {
        return false;
    }
    let inner = v.strip_prefix("{{").and_then(|s| s.strip_suffix("}}"));
    !inner.is_some_and(|name| !name.is_empty() && !name.contains("{{") && !name.contains("}}"))
}
