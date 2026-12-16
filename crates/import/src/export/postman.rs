//! Collections as Postman v2.1 collection JSON.
//!
//! Literal credentials in `Auth` (anything but a single `{{var}}`) are written as
//! `***` with an `export.credential_masked` warning; secret variables are written
//! with an empty value. `scripts` becomes `event` (the pre-request and post-response
//! blocks, then the kept Postman events), `extra` keys are written back on the same
//! node. Fields v2.1 has no place for (collection and folder headers, variable prompts,
//! some settings and auth fields) are left out with an `export.field_dropped` warning.

use sendrook_model::{
    Auth, AuthPlacement, Body, Collection, Diagnostic, DigestAlgorithm, Example, Exported, Extra,
    Folder, Item, KeyValue, OAuth1Method, OAuth1Placement, OAuth2Auth, OAuth2ClientAuth,
    OAuth2Grant, PartValue, RawLang, Request, RequestSettings, Scripts, Variable,
};
use serde_json::{Map, Value, json};

use super::har::{assertions_dropped, kind_skipped, soap_as_http};

const SCHEMA: &str = "https://schema.getpostman.com/json/collection/v2.1.0/collection.json";
const MASK: &str = "***";
/// Item / folder / collection key for request settings Postman understands.
const PROFILE: &str = "protocolProfileBehavior";

/// A saved example of a request in the exported collection, with its body text.
pub struct ExampleIn<'a> {
    pub example: &'a Example,
    pub body: Option<&'a str>,
}

/// `collection` (with `examples`) as a Postman v2.1 collection.
pub fn export(collection: &Collection, examples: &[ExampleIn<'_>]) -> Exported {
    let mut w = Writer {
        examples,
        warnings: vec![],
    };
    let location = collection.name.as_str();

    let mut info = Map::new();
    info.insert("_postman_id".into(), collection.id.to_string().into());
    info.insert("name".into(), collection.name.as_str().into());
    if !collection.description.is_empty() {
        info.insert("description".into(), collection.description.as_str().into());
    }
    info.insert("schema".into(), SCHEMA.into());

    let mut root = Map::new();
    root.insert("info".into(), Value::Object(info));
    root.insert("item".into(), w.items(&collection.items, location));
    w.node_common(
        &mut root,
        Node {
            auth: &collection.auth,
            variables: &collection.variables,
            headers: &collection.headers,
            settings: &collection.settings,
            scripts: &collection.scripts,
            extra: &collection.extra,
        },
        location,
    );

    let mut text = serde_json::to_string_pretty(&Value::Object(root)).unwrap_or_default();
    text.push('\n');
    Exported {
        text,
        warnings: w.warnings,
    }
}

struct Writer<'a> {
    examples: &'a [ExampleIn<'a>],
    warnings: Vec<Diagnostic>,
}

/// What collections and folders share.
struct Node<'a> {
    auth: &'a Auth,
    variables: &'a [Variable],
    headers: &'a [KeyValue],
    settings: &'a RequestSettings,
    scripts: &'a Scripts,
    extra: &'a Extra,
}

/// `scripts` as a Postman `event` array; `None` when there is no script.
fn events(scripts: &Scripts) -> Option<Value> {
    if scripts.is_empty() {
        return None;
    }
    let mut events = scripts.to_postman_events();
    events.extend(scripts.postman_events.iter().cloned());
    Some(Value::Array(events))
}

/// A field Postman v2.1 has no place for, left out; `location` names the field.
fn dropped(warnings: &mut Vec<Diagnostic>, location: &str) {
    warnings.push(
        Diagnostic::new(
            "export.field_dropped",
            format!("{location}: not supported by Postman v2.1, left out"),
        )
        .arg("location", location)
        .arg("format", "postman"),
    );
}

/// `protocolProfileBehavior` (merged over one kept in `extra`): redirects, TLS
/// verification and disabled auto headers; other settings warn.
fn protocol_profile(
    settings: &RequestSettings,
    disabled_auto_headers: &[String],
    extra: &Extra,
    location: &str,
    warnings: &mut Vec<Diagnostic>,
) -> Option<Value> {
    let mut out = extra
        .get(PROFILE)
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    if let Some(v) = settings.follow_redirects {
        out.insert("followRedirects".into(), v.into());
    }
    if let Some(v) = settings.max_redirects {
        out.insert("maxRedirects".into(), v.into());
    }
    if let Some(v) = settings.verify_tls {
        out.insert("strictSSL".into(), v.into());
    }
    if !disabled_auto_headers.is_empty() {
        let mut headers = out
            .get("disabledSystemHeaders")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        for h in disabled_auto_headers {
            headers.insert(h.to_ascii_lowercase(), true.into());
        }
        out.insert("disabledSystemHeaders".into(), Value::Object(headers));
    }
    let unsupported = [
        ("timeout_ms", settings.timeout_ms.is_some()),
        ("proxy", settings.proxy.is_some()),
        ("client_cert", settings.client_cert.is_some()),
        ("spill_bytes", settings.spill_bytes.is_some()),
    ];
    let extra_keys = settings.extra.keys().map(|k| (k.as_str(), true));
    for (field, set) in unsupported.into_iter().chain(extra_keys) {
        if set {
            dropped(warnings, &format!("{location}.settings.{field}"));
        }
    }
    (!out.is_empty()).then_some(Value::Object(out))
}

/// OAuth2 `audience`, `resource` and `extra_params` (`k=v&…`) as Postman
/// `tokenRequestParams` rows.
fn token_params(a: &OAuth2Auth) -> Vec<Value> {
    let named = [("audience", &a.audience), ("resource", &a.resource)]
        .into_iter()
        .filter_map(|(k, v)| Some((k, v.as_deref()?)));
    let extra = a
        .extra_params
        .as_deref()
        .unwrap_or_default()
        .split('&')
        .filter(|pair| !pair.is_empty())
        .map(|pair| pair.split_once('=').unwrap_or((pair, "")));
    named
        .chain(extra)
        .map(|(key, value)| {
            json!({"key": key, "value": value, "enabled": true, "send_as": "request_body"})
        })
        .collect()
}

impl Writer<'_> {
    fn items(&mut self, items: &[Item], parent: &str) -> Value {
        items
            .iter()
            .filter_map(|item| match item {
                Item::Folder(f) => Some(self.folder(f, parent)),
                Item::Request(r) => match kind_skipped(r, parent) {
                    Some(skipped) => {
                        self.warnings.push(skipped);
                        None
                    }
                    None => Some(self.request(r, parent)),
                },
            })
            .collect()
    }

    fn folder(&mut self, folder: &Folder, parent: &str) -> Value {
        let location = format!("{parent} / {}", folder.name);
        let mut out = Map::new();
        out.insert("name".into(), folder.name.as_str().into());
        if !folder.description.is_empty() {
            out.insert("description".into(), folder.description.as_str().into());
        }
        out.insert("item".into(), self.items(&folder.items, &location));
        self.node_common(
            &mut out,
            Node {
                auth: &folder.auth,
                variables: &folder.variables,
                headers: &folder.headers,
                settings: &folder.settings,
                scripts: &folder.scripts,
                extra: &folder.extra,
            },
            &location,
        );
        Value::Object(out)
    }

    /// `auth`, `event` (from `scripts`), `variable`, `protocolProfileBehavior`
    /// and the remaining `extra` keys; headers and variable prompts (no v2.1 slot) warn.
    fn node_common(&mut self, out: &mut Map<String, Value>, node: Node<'_>, location: &str) {
        if let Some(auth) = self.auth(node.auth, location) {
            out.insert("auth".into(), auth);
        }
        if let Some(events) = events(node.scripts) {
            out.insert("event".into(), events);
        }
        if !node.variables.is_empty() {
            out.insert(
                "variable".into(),
                node.variables.iter().map(variable).collect(),
            );
        }
        for v in node.variables.iter().filter(|v| v.prompt) {
            let at = format!("{location}.variable.{}.prompt", v.key);
            dropped(&mut self.warnings, &at);
        }
        if !node.headers.is_empty() {
            dropped(&mut self.warnings, &format!("{location}.headers"));
        }
        let behavior =
            protocol_profile(node.settings, &[], node.extra, location, &mut self.warnings);
        if let Some(behavior) = behavior {
            out.insert(PROFILE.into(), behavior);
        }
        extend(out, node.extra);
    }

    fn request(&mut self, request: &Request, parent: &str) -> Value {
        let request = &*soap_as_http(request);
        let location = format!("{parent} / {}", request.name);
        if !request.assertions.is_empty() {
            self.warnings.push(assertions_dropped(&location));
        }
        let mut req = Map::new();
        if let Some(auth) = self.auth(&request.auth, &location) {
            req.insert("auth".into(), auth);
        }
        req.insert("method".into(), request.method.as_str().into());
        req.insert(
            "header".into(),
            request.headers.iter().map(|h| row(h, None)).collect(),
        );
        if let Some(body) = body(&request.body) {
            req.insert("body".into(), body);
        }
        req.insert("url".into(), url(request));
        if !request.description.is_empty() {
            req.insert("description".into(), request.description.as_str().into());
        }

        let mut out = Map::new();
        out.insert("name".into(), request.name.as_str().into());
        if let Some(events) = events(&request.scripts) {
            out.insert("event".into(), events);
        }
        out.insert("request".into(), Value::Object(req));
        let examples = self.examples;
        let responses = examples
            .iter()
            .filter(|e| e.example.request_id == request.id)
            .map(|e| response(e, &location, &mut self.warnings))
            .collect();
        out.insert("response".into(), responses);
        let behavior = protocol_profile(
            &request.settings,
            &request.disabled_auto_headers,
            &request.extra,
            &location,
            &mut self.warnings,
        );
        if let Some(behavior) = behavior {
            out.insert(PROFILE.into(), behavior);
        }
        extend(&mut out, &request.extra);
        Value::Object(out)
    }

    /// v2.1 auth (`{type, <type>: [{key, value, type}]}`); `None` for `Inherit`;
    /// `noauth` for a plugin auth, which Postman cannot carry.
    fn auth(&mut self, auth: &Auth, location: &str) -> Option<Value> {
        let mut p = Params {
            rows: vec![],
            location,
            warnings: &mut self.warnings,
        };
        let kind = match auth {
            Auth::Inherit => return None,
            Auth::Plugin(_) => {
                p.warnings.push(
                    Diagnostic::new(
                        "export.auth_unsupported",
                        format!("{location}: auth not supported by Postman v2.1, left out"),
                    )
                    .arg("location", location)
                    .arg("lang", "postman")
                    .arg("auth", "plugin"),
                );
                // `noauth`, never inheritance: the parent's credentials must not apply.
                return Some(json!({"type": "noauth"}));
            }
            Auth::None => return Some(json!({"type": "noauth"})),
            Auth::Basic(a) => {
                p.text("username", &a.username);
                p.secret("password", "password", &a.password);
                "basic"
            }
            Auth::Bearer(a) => {
                p.secret("token", "token", &a.token);
                if a.prefix
                    .as_deref()
                    .is_some_and(|prefix| !prefix.trim().eq_ignore_ascii_case("Bearer"))
                {
                    p.dropped("prefix");
                }
                "bearer"
            }
            Auth::ApiKey(a) => {
                p.text("key", &a.key);
                p.secret("value", "value", &a.value);
                p.text("in", placement(a.add_to));
                "apikey"
            }
            Auth::Digest(a) => {
                p.text("username", &a.username);
                p.secret("password", "password", &a.password);
                if let Some(alg) = a.algorithm {
                    p.text("algorithm", digest_algorithm(alg));
                }
                if let Some(qop) = &a.qop {
                    p.text("qop", qop);
                }
                "digest"
            }
            Auth::Oauth2(a) => {
                let grant = match (a.grant, a.pkce) {
                    (OAuth2Grant::AuthorizationCode, true) => "authorization_code_with_pkce",
                    (OAuth2Grant::AuthorizationCode, false) => "authorization_code",
                    (OAuth2Grant::ClientCredentials, _) => "client_credentials",
                    (OAuth2Grant::Password, _) => "password_credentials",
                    (OAuth2Grant::DeviceCode, _) => "device_code",
                };
                p.text("grant_type", grant);
                p.text("accessTokenUrl", &a.token_url);
                p.opt("authUrl", a.auth_url.as_deref());
                p.opt("deviceAuthUrl", a.device_url.as_deref());
                p.text("clientId", &a.client_id);
                if let Some(s) = &a.client_secret {
                    p.secret("clientSecret", "client_secret", s);
                }
                p.opt("scope", a.scope.as_deref());
                p.opt("username", a.username.as_deref());
                if let Some(s) = &a.password {
                    p.secret("password", "password", s);
                }
                p.opt("redirect_uri", a.callback_url.as_deref());
                p.text(
                    "client_authentication",
                    match a.client_auth {
                        OAuth2ClientAuth::Basic => "header",
                        OAuth2ClientAuth::Body => "body",
                    },
                );
                p.opt("headerPrefix", a.token_prefix.as_deref());
                p.text(
                    "addTokenTo",
                    match a.add_to {
                        AuthPlacement::Header => "header",
                        AuthPlacement::Query => "queryParams",
                    },
                );
                let params = token_params(a);
                if !params.is_empty() {
                    p.push("tokenRequestParams", Value::Array(params));
                }
                if a.auto_refresh {
                    p.dropped("auto_refresh");
                }
                "oauth2"
            }
            Auth::AwsSigv4(a) => {
                p.text("accessKey", &a.access_key);
                p.secret("secretKey", "secret_key", &a.secret_key);
                if let Some(s) = &a.session_token {
                    p.secret("sessionToken", "session_token", s);
                }
                p.text("region", &a.region);
                p.text("service", &a.service);
                p.flag("addAuthDataToQuery", a.add_to == AuthPlacement::Query);
                "awsv4"
            }
            Auth::Oauth1(a) => {
                p.text(
                    "signatureMethod",
                    match a.signature_method {
                        OAuth1Method::HmacSha1 => "HMAC-SHA1",
                        OAuth1Method::Plaintext => "PLAINTEXT",
                    },
                );
                p.text("consumerKey", &a.consumer_key);
                if let Some(s) = &a.consumer_secret {
                    p.secret("consumerSecret", "consumer_secret", s);
                }
                p.opt("token", a.token.as_deref());
                if let Some(s) = &a.token_secret {
                    p.secret("tokenSecret", "token_secret", s);
                }
                p.opt("callback", a.callback.as_deref());
                p.opt("verifier", a.verifier.as_deref());
                p.opt("realm", a.realm.as_deref());
                p.flag("addParamsToHeader", a.add_to == OAuth1Placement::Header);
                p.flag("includeBodyHash", a.include_body_hash);
                "oauth1"
            }
            Auth::Jwt(a) => {
                p.text(
                    "algorithm",
                    serde_json::to_value(a.algorithm)
                        .ok()
                        .as_ref()
                        .and_then(Value::as_str)
                        .unwrap_or_default(),
                );
                if let Some(s) = &a.secret {
                    p.secret("secret", "secret", s);
                }
                p.flag("isSecretBase64Encoded", a.secret_base64);
                if let Some(s) = &a.private_key {
                    p.secret("privateKey", "private_key", s);
                }
                p.text("payload", &a.payload_json);
                if a.key_path.is_some() {
                    p.dropped("key_path");
                }
                p.opt("header", a.header_json.as_deref());
                p.text(
                    "addTokenTo",
                    match a.add_to {
                        AuthPlacement::Header => "header",
                        AuthPlacement::Query => "queryParam",
                    },
                );
                p.opt("headerPrefix", a.prefix.as_deref());
                p.opt("queryParamKey", a.query_key.as_deref());
                "jwt"
            }
        };
        let mut out = Map::new();
        out.insert("type".into(), kind.into());
        out.insert(kind.into(), Value::Array(p.rows));
        Some(Value::Object(out))
    }
}

/// Auth parameter rows under construction; literal credentials are masked.
struct Params<'a> {
    rows: Vec<Value>,
    location: &'a str,
    warnings: &'a mut Vec<Diagnostic>,
}

impl Params<'_> {
    fn push(&mut self, key: &str, value: Value) {
        let kind = match value {
            Value::Bool(_) => "boolean",
            Value::Array(_) | Value::Object(_) => "any",
            _ => "string",
        };
        self.rows
            .push(json!({"key": key, "value": value, "type": kind}));
    }

    /// An auth field with no place in v2.1: left out with a warning.
    fn dropped(&mut self, field: &str) {
        dropped(self.warnings, &format!("{}.auth.{field}", self.location));
    }

    fn text(&mut self, key: &str, value: &str) {
        self.push(key, value.into());
    }

    fn opt(&mut self, key: &str, value: Option<&str>) {
        if let Some(value) = value {
            self.text(key, value);
        }
    }

    fn flag(&mut self, key: &str, value: bool) {
        self.push(key, value.into());
    }

    /// `value` unless it is a literal credential: then `***` and a warning naming `field`.
    fn secret(&mut self, key: &str, field: &str, value: &str) {
        let location = format!("{}.auth.{field}", self.location);
        let value = credential(value, &location, self.warnings);
        self.text(key, &value);
    }
}

/// `value`, or `***` with an `export.credential_masked` warning when it is a literal.
fn credential(value: &str, location: &str, warnings: &mut Vec<Diagnostic>) -> String {
    if !is_literal(value) {
        return value.to_owned();
    }
    warnings.push(
        Diagnostic::new(
            "export.credential_masked",
            format!("{location}: literal credential written as ***"),
        )
        .arg("location", location),
    );
    MASK.into()
}

/// Postman auth parameter keys that hold credentials, per auth type.
fn secret_keys(kind: &str) -> &'static [&'static str] {
    match kind {
        "basic" | "digest" | "ntlm" => &["password"],
        "bearer" => &["token"],
        "apikey" => &["value"],
        "oauth2" => &["clientSecret", "password", "accessToken", "refreshToken"],
        "awsv4" => &["secretKey", "sessionToken"],
        "oauth1" => &["consumerSecret", "tokenSecret"],
        "jwt" => &["secret", "privateKey"],
        "hawk" => &["authKey"],
        "edgegrid" => &["accessToken", "clientToken", "clientSecret"],
        _ => &[],
    }
}

/// The credentials of a Postman auth block (v2.1 rows or v2.0 map), masked.
fn mask_auth_json(auth: &mut Value, location: &str, warnings: &mut Vec<Diagnostic>) {
    let Some(auth) = auth.as_object_mut() else {
        return;
    };
    let kind = auth
        .get("type")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let keys = secret_keys(&kind);
    let mut mask = |key: &str, value: &mut Value| {
        if let (true, Value::String(v)) = (keys.contains(&key), value) {
            *v = credential(v, &format!("{location}.{key}"), warnings);
        }
    };
    match auth.get_mut(&kind) {
        Some(Value::Array(rows)) => {
            for row in rows.iter_mut().filter_map(Value::as_object_mut) {
                let key = row
                    .get("key")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned();
                if let Some(value) = row.get_mut("value") {
                    mask(&key, value);
                }
            }
        }
        Some(Value::Object(map)) => {
            for (key, value) in map.iter_mut() {
                mask(key, value);
            }
        }
        _ => {}
    }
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

fn placement(p: AuthPlacement) -> &'static str {
    match p {
        AuthPlacement::Header => "header",
        AuthPlacement::Query => "query",
    }
}

fn digest_algorithm(alg: DigestAlgorithm) -> &'static str {
    match alg {
        DigestAlgorithm::Md5 => "MD5",
        DigestAlgorithm::Md5Sess => "MD5-sess",
        DigestAlgorithm::Sha256 => "SHA-256",
        DigestAlgorithm::Sha256Sess => "SHA-256-sess",
    }
}

/// Collection/folder variable; secret values are never written.
fn variable(v: &Variable) -> Value {
    let mut out = Map::new();
    out.insert("key".into(), v.key.as_str().into());
    let value = if v.secret { "" } else { v.value.as_str() };
    out.insert("value".into(), value.into());
    out.insert(
        "type".into(),
        if v.secret { "secret" } else { "string" }.into(),
    );
    if !v.enabled {
        out.insert("disabled".into(), true.into());
    }
    if let Some(d) = &v.description {
        out.insert("description".into(), d.as_str().into());
    }
    extend(&mut out, &v.extra);
    Value::Object(out)
}

/// `{key, value[, type], disabled?, description?}` plus the row's extra keys.
fn row(kv: &KeyValue, kind: Option<&str>) -> Value {
    let mut out = Map::new();
    out.insert("key".into(), kv.key.as_str().into());
    out.insert("value".into(), kv.value.as_str().into());
    if let Some(kind) = kind {
        out.insert("type".into(), kind.into());
    }
    if !kv.enabled {
        out.insert("disabled".into(), true.into());
    }
    if let Some(d) = &kv.description {
        out.insert("description".into(), d.as_str().into());
    }
    extend(&mut out, &kv.extra);
    Value::Object(out)
}

fn body(body: &Body) -> Option<Value> {
    let (mut out, extra) = match body {
        Body::None => return None,
        Body::Graphql {
            query,
            variables,
            operation_name,
            extra,
        } => {
            // postman-collection's RequestBody and postman-runtime both carry
            // `graphql.operationName` and send it on the wire.
            let mut graphql = json!({"query": query, "variables": variables});
            if let Some(name) = operation_name.as_deref().filter(|n| !n.is_empty()) {
                graphql["operationName"] = name.into();
            }
            (json!({"mode": "graphql", "graphql": graphql}), extra)
        }
        Body::Raw { lang, text, extra } => {
            let language = match lang {
                RawLang::Json => "json",
                RawLang::Xml => "xml",
                RawLang::Text => "text",
                RawLang::Html => "html",
                RawLang::Javascript => "javascript",
            };
            (
                json!({
                    "mode": "raw",
                    "raw": text,
                    "options": {"raw": {"language": language}},
                }),
                extra,
            )
        }
        Body::FormUrlencoded { fields, extra } => (
            json!({
                "mode": "urlencoded",
                "urlencoded": fields.iter().map(|f| row(f, Some("text"))).collect::<Vec<_>>(),
            }),
            extra,
        ),
        Body::Multipart { parts, extra } => {
            let parts: Vec<Value> = parts
                .iter()
                .map(|part| {
                    let mut out = Map::new();
                    out.insert("key".into(), part.name.as_str().into());
                    match &part.value {
                        PartValue::Text { value, .. } => {
                            out.insert("value".into(), value.as_str().into());
                            out.insert("type".into(), "text".into());
                        }
                        PartValue::File {
                            path, content_type, ..
                        } => {
                            out.insert("type".into(), "file".into());
                            out.insert("src".into(), path.as_str().into());
                            if let Some(ct) = content_type {
                                out.insert("contentType".into(), ct.as_str().into());
                            }
                        }
                    }
                    if !part.enabled {
                        out.insert("disabled".into(), true.into());
                    }
                    extend(&mut out, &part.extra);
                    Value::Object(out)
                })
                .collect();
            (json!({"mode": "formdata", "formdata": parts}), extra)
        }
        Body::Binary { path, extra } => (json!({"mode": "file", "file": {"src": path}}), extra),
    };
    if let Value::Object(map) = &mut out {
        extend(map, extra);
    }
    Some(out)
}

/// `{raw, protocol?, host, port?, path, query?, variable?}`; `raw` holds enabled params only.
fn url(request: &Request) -> Value {
    let mut raw = request.url.clone();
    let enabled: Vec<String> = request
        .params
        .iter()
        .filter(|p| p.enabled)
        .map(|p| format!("{}={}", p.key, p.value))
        .collect();
    if !enabled.is_empty() {
        raw.push('?');
        raw.push_str(&enabled.join("&"));
    }

    let mut out = Map::new();
    out.insert("raw".into(), raw.into());
    let (protocol, rest) = match request.url.split_once("://") {
        Some((protocol, rest)) => (Some(protocol), rest),
        None => (None, request.url.as_str()),
    };
    if let Some(protocol) = protocol {
        out.insert("protocol".into(), protocol.into());
    }
    let (authority, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i + 1..]),
        None => (rest, ""),
    };
    let (host, port) = match authority.rsplit_once(':') {
        Some((host, port)) if !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()) => {
            (host, Some(port))
        }
        _ => (authority, None),
    };
    let host: Vec<&str> = if host.starts_with("{{") {
        vec![host]
    } else {
        host.split('.').collect()
    };
    out.insert("host".into(), host.into());
    if let Some(port) = port {
        out.insert("port".into(), port.into());
    }
    let path: Vec<&str> = if path.is_empty() {
        vec![]
    } else {
        path.split('/').collect()
    };
    out.insert("path".into(), path.into());
    if !request.params.is_empty() {
        out.insert(
            "query".into(),
            request.params.iter().map(|p| row(p, None)).collect(),
        );
    }
    if !request.path_params.is_empty() {
        out.insert(
            "variable".into(),
            request.path_params.iter().map(|p| row(p, None)).collect(),
        );
    }
    Value::Object(out)
}

/// A `response[]` entry; `body` is left out when the caller skipped it. Credentials
/// in the saved `originalRequest.auth` are masked.
fn response(e: &ExampleIn<'_>, request: &str, warnings: &mut Vec<Diagnostic>) -> Value {
    let r = &e.example.response;
    let mut out = Map::new();
    out.insert("name".into(), e.example.name.as_str().into());
    out.insert("status".into(), r.reason.as_str().into());
    out.insert("code".into(), r.status.into());
    out.insert(
        "header".into(),
        r.headers
            .iter()
            .map(|(k, v)| json!({"key": k, "value": v}))
            .collect(),
    );
    if let Some(body) = e.body {
        out.insert("body".into(), body.into());
    }
    extend(&mut out, &e.example.extra);
    if let Some(auth) = out
        .get_mut("originalRequest")
        .and_then(|r| r.get_mut("auth"))
    {
        let location = format!("{request} / {}.originalRequest.auth", e.example.name);
        mask_auth_json(auth, &location, warnings);
    }
    // Imported example cookies (`cookie[]`, kept in `extra`) carry session values.
    if let Some(Value::Array(cookies)) = out.get_mut("cookie") {
        for cookie in cookies.iter_mut().filter_map(Value::as_object_mut) {
            let name = ["key", "name"]
                .iter()
                .find_map(|k| cookie.get(*k).and_then(Value::as_str))
                .unwrap_or_default()
                .to_owned();
            if let Some(Value::String(v)) = cookie.get_mut("value") {
                let location = format!("{request} / {}.cookie.{name}", e.example.name);
                *v = credential(v, &location, warnings);
            }
        }
    }
    Value::Object(out)
}

/// `extra` keys not already written, except an imported `_postman_id` (the collection
/// id is written instead).
fn extend(out: &mut Map<String, Value>, extra: &Extra) {
    for (k, v) in extra {
        if k != "_postman_id" && !out.contains_key(k) {
            out.insert(k.clone(), v.clone());
        }
    }
}
