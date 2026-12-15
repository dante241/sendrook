//! Collections as OpenAPI 3.0.3.
//!
//! One operation per request at `paths.<path>.<method>`. A URL prefix `{{name}}`
//! becomes the server `{name}` (default: the collection variable, empty when secret
//! or missing), a literal origin becomes `scheme://host[:port]` (a literal userinfo
//! password written as `user:***@` with `export.credential_masked`); the first server
//! met is the document's, others go on the operation. `:p` and whole `{{p}}`
//! segments become `{p}` path parameters. Top-level folders are tags. Bodies and
//! saved examples are written as `example`s; no schema is inferred from them.
//! Basic, Bearer, API key and OAuth 2 auth become security schemes; other auth
//! kinds, settings, scripts and every non-empty `extra` key are left out with a warning. A second request with
//! the same method and path is skipped with `export.duplicate_operation`.

use sendrook_model::{
    ApiKeyAuth, Auth, AuthPlacement, Body, Collection, Diagnostic, Exported, Extra, Item, KeyValue,
    OAuth2Auth, OAuth2Grant, PartValue, RawLang, Request, RequestSettings, Scripts, Variable,
    to_yaml,
};
use serde_json::{Map, Value, json};

use super::har::{
    assertions_dropped, auth_id, graphql_json, kind_skipped, mask_userinfo, scripts_dropped,
    soap_as_http, unmapped, wire_method,
};
use super::postman::ExampleIn;

const FORMAT: &str = "openapi3";
const METHODS: [&str; 8] = [
    "get", "put", "post", "delete", "options", "head", "patch", "trace",
];

/// `collection` (with `examples`) as an OpenAPI 3.0.3 document.
pub fn export(collection: &Collection, examples: &[ExampleIn<'_>]) -> Exported {
    let mut w = Writer {
        variables: &collection.variables,
        examples,
        servers: vec![],
        paths: Map::new(),
        schemes: Map::new(),
        warnings: vec![],
    };
    let location = collection.name.as_str();
    w.dropped_fields(
        &collection.extra,
        &collection.scripts,
        &collection.settings,
        location,
    );
    let scope = Scope {
        tag: None,
        headers: collection.headers.iter().collect(),
        auth: &collection.auth,
    };
    w.items(&collection.items, &scope, location);

    let mut info = Map::new();
    info.insert("title".into(), collection.name.as_str().into());
    if !collection.description.is_empty() {
        info.insert("description".into(), collection.description.as_str().into());
    }
    info.insert("version".into(), "1.0.0".into());

    let mut root = Map::new();
    root.insert("info".into(), Value::Object(info));
    if let Some(server) = w.servers.first() {
        root.insert("servers".into(), json!([server]));
    }
    root.insert("paths".into(), Value::Object(w.paths));
    if !w.schemes.is_empty() {
        root.insert(
            "components".into(),
            json!({ "securitySchemes": Value::Object(w.schemes) }),
        );
    }
    Exported {
        // Written by hand: the serializer quotes "3.0.3".
        text: format!(
            "openapi: 3.0.3\n{}",
            to_yaml(&Value::Object(root)).unwrap_or_default()
        ),
        warnings: w.warnings,
    }
}

/// What a request inherits from the folders and collection above it.
struct Scope<'a> {
    tag: Option<&'a str>,
    headers: Vec<&'a KeyValue>,
    auth: &'a Auth,
}

struct Writer<'a> {
    variables: &'a [Variable],
    examples: &'a [ExampleIn<'a>],
    /// Every server met, in order; the first is the document's.
    servers: Vec<Value>,
    paths: Map<String, Value>,
    schemes: Map<String, Value>,
    warnings: Vec<Diagnostic>,
}

impl<'a> Writer<'a> {
    fn items(&mut self, items: &'a [Item], scope: &Scope<'a>, location: &str) {
        for item in items {
            match item {
                Item::Request(r) => match kind_skipped(r, location) {
                    Some(skipped) => self.warnings.push(skipped),
                    None => self.request(r, scope, &format!("{location} / {}", r.name)),
                },
                Item::Folder(f) => {
                    let location = format!("{location} / {}", f.name);
                    self.dropped_fields(&f.extra, &f.scripts, &f.settings, &location);
                    let mut headers = scope.headers.clone();
                    headers.extend(&f.headers);
                    let inner = Scope {
                        tag: Some(scope.tag.unwrap_or(f.name.as_str())),
                        headers,
                        auth: if f.auth.is_inherit() {
                            scope.auth
                        } else {
                            &f.auth
                        },
                    };
                    self.items(&f.items, &inner, &location);
                }
            }
        }
    }

    fn request(&mut self, request: &Request, scope: &Scope<'_>, location: &str) {
        let request = &*soap_as_http(request);
        if !request.assertions.is_empty() {
            self.warnings.push(assertions_dropped(location));
        }
        let method = wire_method(request).to_ascii_lowercase();
        if !METHODS.contains(&method.as_str()) {
            self.dropped(&format!("{location}.method"));
            return;
        }
        let (server, path, path_names) = split_url(&request.url);
        if self
            .paths
            .get(&path)
            .is_some_and(|ops| ops.get(&method).is_some())
        {
            self.warnings.push(
                Diagnostic::new(
                    "export.duplicate_operation",
                    format!(
                        "{location}: {} {path} is already exported, left out",
                        method.to_ascii_uppercase()
                    ),
                )
                .arg("location", location)
                .arg("method", method.to_ascii_uppercase())
                .arg("path", path.as_str()),
            );
            return;
        }
        self.dropped_fields(
            &request.extra,
            &request.scripts,
            &request.settings,
            location,
        );

        let mut op = Map::new();
        if let Some(tag) = scope.tag {
            op.insert("tags".into(), json!([tag]));
        }
        op.insert("summary".into(), request.name.as_str().into());
        if !request.description.is_empty() {
            op.insert("description".into(), request.description.as_str().into());
        }
        if let Some(server) = server.map(|s| self.server(s, location)) {
            if !self.servers.contains(&server) {
                self.servers.push(server.clone());
            }
            if self.servers.first() != Some(&server) {
                op.insert("servers".into(), json!([server]));
            }
        }

        let mut headers = scope.headers.clone();
        headers.extend(&request.headers);
        let headers: Vec<&KeyValue> = headers.into_iter().filter(|h| h.enabled).collect();
        let content_type = headers
            .iter()
            .rev()
            .find(|h| h.key.eq_ignore_ascii_case("content-type"))
            .map(|h| media_type(&h.value));

        let parameters = parameters(request, &path_names, &headers);
        if !parameters.is_empty() {
            op.insert("parameters".into(), Value::Array(parameters));
        }
        if let Some(body) = request_body(&request.body, content_type) {
            op.insert("requestBody".into(), body);
        }
        op.insert("responses".into(), self.responses(request));
        let auth = if request.auth.is_inherit() {
            scope.auth
        } else {
            &request.auth
        };
        if let Some(security) = self.security(auth, location) {
            op.insert("security".into(), security);
        }

        if let Value::Object(ops) = self
            .paths
            .entry(path)
            .or_insert_with(|| Value::Object(Map::new()))
        {
            ops.insert(method, Value::Object(op));
        }
    }

    /// The server object for a URL base: `{{name}}` or a literal origin.
    fn server(&mut self, base: Base<'_>, location: &str) -> Value {
        match base {
            Base::Variable(name) => {
                let default = self
                    .variables
                    .iter()
                    .find(|v| v.key == name && !v.secret)
                    .map_or("", |v| v.value.as_str());
                json!({
                    "url": format!("{{{name}}}"),
                    "variables": { name: { "default": default } },
                })
            }
            Base::Origin(origin) => match mask_userinfo(origin) {
                Some(masked) => {
                    self.warnings.push(
                        Diagnostic::new(
                            "export.credential_masked",
                            format!("{location}: credential written as ***"),
                        )
                        .arg("location", location),
                    );
                    json!({ "url": masked })
                }
                None => json!({ "url": origin }),
            },
        }
    }

    /// One response per saved example (first per status), else `default`.
    fn responses(&self, request: &Request) -> Value {
        let mut out = Map::new();
        for ex in self
            .examples
            .iter()
            .filter(|e| e.example.request_id == request.id)
        {
            let response = &ex.example.response;
            let status = response.status.to_string();
            if out.contains_key(&status) {
                continue;
            }
            let mut entry = Map::new();
            let description = if response.reason.is_empty() {
                ex.example.name.as_str()
            } else {
                response.reason.as_str()
            };
            entry.insert("description".into(), description.into());
            if let Some(body) = ex.body {
                let mime = response
                    .headers
                    .iter()
                    .find(|(k, _)| k.eq_ignore_ascii_case("content-type"))
                    .map_or("application/octet-stream", |(_, v)| media_type(v));
                entry.insert(
                    "content".into(),
                    json!({ mime: { "example": example_value(mime, body) } }),
                );
            }
            out.insert(status, Value::Object(entry));
        }
        if out.is_empty() {
            out.insert(
                "default".into(),
                json!({ "description": "Default response" }),
            );
        }
        Value::Object(out)
    }

    /// The operation's `security` for `auth`, registering its scheme.
    fn security(&mut self, auth: &Auth, location: &str) -> Option<Value> {
        let (name, scheme, scopes) = match auth {
            Auth::Inherit | Auth::None => return None,
            Auth::Basic(_) => (
                "basicAuth".to_owned(),
                json!({"type": "http", "scheme": "basic"}),
                vec![],
            ),
            Auth::Bearer(_) => (
                "bearerAuth".to_owned(),
                json!({"type": "http", "scheme": "bearer"}),
                vec![],
            ),
            Auth::ApiKey(key) => {
                let scheme = api_key_scheme(key);
                (self.api_key_name(&scheme), scheme, vec![])
            }
            Auth::Oauth2(oauth) => match oauth2_scheme(oauth) {
                Some(scheme) => (
                    "oauth2Auth".to_owned(),
                    scheme,
                    oauth
                        .scope
                        .as_deref()
                        .map_or(vec![], |s| s.split_whitespace().map(Value::from).collect()),
                ),
                None => return self.unsupported(auth, location),
            },
            Auth::Digest(_)
            | Auth::AwsSigv4(_)
            | Auth::Jwt(_)
            | Auth::Oauth1(_)
            | Auth::Plugin(_) => {
                return self.unsupported(auth, location);
            }
        };
        self.schemes.entry(name.clone()).or_insert(scheme);
        Some(json!([{ name: scopes }]))
    }

    /// `apiKeyAuth`, or `apiKeyAuth2`… when another key name or place is taken.
    fn api_key_name(&self, scheme: &Value) -> String {
        let mut n = 1;
        loop {
            let name = if n == 1 {
                "apiKeyAuth".to_owned()
            } else {
                format!("apiKeyAuth{n}")
            };
            match self.schemes.get(&name) {
                Some(taken) if taken != scheme => n += 1,
                _ => return name,
            }
        }
    }

    fn unsupported(&mut self, auth: &Auth, location: &str) -> Option<Value> {
        self.warnings.push(
            Diagnostic::new(
                "export.auth_unsupported",
                format!("{location}: auth not supported by OpenAPI 3, left out"),
            )
            .arg("location", location)
            .arg("lang", FORMAT)
            .arg("auth", auth_id(auth)),
        );
        None
    }

    fn dropped_fields(
        &mut self,
        extra: &Extra,
        scripts: &Scripts,
        settings: &RequestSettings,
        location: &str,
    ) {
        if !scripts.is_empty() {
            self.warnings
                .push(scripts_dropped(location, FORMAT, "OpenAPI 3"));
        }
        for key in unmapped(extra) {
            self.dropped(&format!("{location}.{key}"));
        }
        if !settings.is_empty() {
            self.dropped(&format!("{location}.settings"));
        }
    }

    fn dropped(&mut self, location: &str) {
        self.warnings.push(
            Diagnostic::new(
                "export.field_dropped",
                format!("{location}: not supported by OpenAPI 3, left out"),
            )
            .arg("location", location)
            .arg("format", FORMAT),
        );
    }
}

enum Base<'a> {
    Variable(&'a str),
    Origin(&'a str),
}

/// `url` as its base, its OpenAPI path and the path parameter names in order.
fn split_url(url: &str) -> (Option<Base<'_>>, String, Vec<&str>) {
    let url = url.split(['?', '#']).next().unwrap_or("");
    let (base, rest) = if let Some(inner) = url.strip_prefix("{{")
        && let Some((name, rest)) = inner.split_once("}}")
    {
        (Some(Base::Variable(name)), rest)
    } else if let Some((scheme, after)) = url.split_once("://") {
        let end = after.find('/').unwrap_or(after.len());
        let origin = &url[..scheme.len() + 3 + end];
        (Some(Base::Origin(origin)), &after[end..])
    } else {
        (None, url)
    };
    let mut names = vec![];
    let mut path = String::new();
    for segment in rest.split('/').filter(|s| !s.is_empty()) {
        let name = segment
            .strip_prefix(':')
            .filter(|n| !n.is_empty())
            .or_else(|| {
                segment
                    .strip_prefix("{{")
                    .and_then(|s| s.strip_suffix("}}"))
                    .filter(|n| !n.is_empty() && !n.contains(['{', '}']))
            });
        path.push('/');
        match name {
            Some(name) => {
                path.push('{');
                path.push_str(name);
                path.push('}');
                names.push(name);
            }
            None => path.push_str(segment),
        }
    }
    if path.is_empty() {
        path.push('/');
    }
    (base, path, names)
}

/// Path, enabled query and header parameters (`Content-Type`/`Authorization` left to
/// `requestBody`/`security`); a later header of the same name wins.
fn parameters(request: &Request, path_names: &[&str], headers: &[&KeyValue]) -> Vec<Value> {
    let mut out = vec![];
    for name in path_names {
        let example = request
            .path_params
            .iter()
            .find(|p| p.key == *name)
            .map_or("", |p| p.value.as_str());
        out.push(json!({
            "name": name, "in": "path", "required": true,
            "schema": {"type": "string"}, "example": example,
        }));
    }
    for p in request.params.iter().filter(|p| p.enabled) {
        out.push(parameter(p, "query"));
    }
    let mut kept: Vec<&KeyValue> = vec![];
    for h in headers {
        if h.key.eq_ignore_ascii_case("content-type") || h.key.eq_ignore_ascii_case("authorization")
        {
            continue;
        }
        match kept.iter_mut().find(|k| k.key.eq_ignore_ascii_case(&h.key)) {
            Some(slot) => *slot = h,
            None => kept.push(h),
        }
    }
    out.extend(kept.into_iter().map(|h| parameter(h, "header")));
    out
}

fn parameter(kv: &KeyValue, place: &str) -> Value {
    let mut p = Map::new();
    p.insert("name".into(), kv.key.as_str().into());
    p.insert("in".into(), place.into());
    if let Some(d) = kv.description.as_deref().filter(|d| !d.is_empty()) {
        p.insert("description".into(), d.into());
    }
    p.insert("schema".into(), json!({"type": "string"}));
    p.insert("example".into(), kv.value.as_str().into());
    Value::Object(p)
}

fn request_body(body: &Body, content_type: Option<&str>) -> Option<Value> {
    let (mime, media) = match body {
        Body::None => return None,
        Body::Graphql {
            query,
            variables,
            operation_name,
            ..
        } => {
            let mime = content_type.unwrap_or("application/json");
            let text = graphql_json(query, variables, operation_name.as_deref());
            (mime, json!({ "example": example_value(mime, &text) }))
        }
        Body::Raw { lang, text, .. } => {
            let mime = content_type.unwrap_or(match lang {
                RawLang::Json => "application/json",
                RawLang::Xml => "application/xml",
                RawLang::Text => "text/plain",
                RawLang::Html => "text/html",
                RawLang::Javascript => "application/javascript",
            });
            (mime, json!({ "example": example_value(mime, text) }))
        }
        Body::FormUrlencoded { fields, .. } => {
            let fields: Vec<&KeyValue> = fields.iter().filter(|f| f.enabled).collect();
            let properties: Map<String, Value> = fields
                .iter()
                .map(|f| (f.key.clone(), json!({"type": "string"})))
                .collect();
            let example: Map<String, Value> = fields
                .iter()
                .map(|f| (f.key.clone(), f.value.as_str().into()))
                .collect();
            (
                "application/x-www-form-urlencoded",
                json!({
                    "schema": {"type": "object", "properties": properties},
                    "example": example,
                }),
            )
        }
        Body::Multipart { parts, .. } => {
            let properties: Map<String, Value> = parts
                .iter()
                .filter(|p| p.enabled)
                .map(|p| {
                    let schema = match p.value {
                        PartValue::Text { .. } => json!({"type": "string"}),
                        PartValue::File { .. } => json!({"type": "string", "format": "binary"}),
                    };
                    (p.name.clone(), schema)
                })
                .collect();
            (
                "multipart/form-data",
                json!({"schema": {"type": "object", "properties": properties}}),
            )
        }
        Body::Binary { .. } => (
            content_type.unwrap_or("application/octet-stream"),
            json!({"schema": {"type": "string", "format": "binary"}}),
        ),
    };
    Some(json!({ "content": { mime: media } }))
}

fn api_key_scheme(key: &ApiKeyAuth) -> Value {
    let place = match key.add_to {
        AuthPlacement::Header => "header",
        AuthPlacement::Query => "query",
    };
    json!({"type": "apiKey", "in": place, "name": key.key})
}

/// `None` for the device code grant, which OpenAPI 3.0 has no flow for.
fn oauth2_scheme(oauth: &OAuth2Auth) -> Option<Value> {
    let scopes: Map<String, Value> = oauth
        .scope
        .as_deref()
        .unwrap_or("")
        .split_whitespace()
        .map(|s| (s.to_owned(), "".into()))
        .collect();
    let flow = match oauth.grant {
        OAuth2Grant::ClientCredentials => json!({
            "clientCredentials": {"tokenUrl": oauth.token_url, "scopes": scopes},
        }),
        OAuth2Grant::Password => json!({
            "password": {"tokenUrl": oauth.token_url, "scopes": scopes},
        }),
        OAuth2Grant::AuthorizationCode => json!({
            "authorizationCode": {
                "authorizationUrl": oauth.auth_url.as_deref().unwrap_or(""),
                "tokenUrl": oauth.token_url,
                "scopes": scopes,
            },
        }),
        OAuth2Grant::DeviceCode => return None,
    };
    Some(json!({"type": "oauth2", "flows": flow}))
}

/// `Content-Type` without parameters.
fn media_type(value: &str) -> &str {
    value.split(';').next().unwrap_or("").trim()
}

/// A JSON media type's body as JSON when it parses, else the text itself.
fn example_value(mime: &str, text: &str) -> Value {
    if mime.contains("json")
        && let Ok(v) = serde_json::from_str(text)
    {
        return v;
    }
    text.into()
}
