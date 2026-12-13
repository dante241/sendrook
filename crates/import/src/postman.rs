//! Postman v2.0/v2.1 collections, environments and globals.
//!
//! `{{var}}` templates are kept as-is: Postman and Sendrook share the syntax.
//! Keys this importer does not map are kept in the target's `extra`; values it
//! cannot represent become a warning whose `location` is the ` / `-joined path.
//! Postman `id`s are dropped: every imported node gets a fresh id.

use sendrook_model::{
    ApiKeyAuth, Auth, AuthPlacement, AwsSigV4Auth, BasicAuth, BearerAuth, Body, Collection,
    Diagnostic, DigestAlgorithm, DigestAuth, Environment, Example, ExampleBody, ExampleResponse,
    Extra, Folder, HttpVersion, Id, Item, KeyValue, MultipartPart, OAuth1Auth, OAuth1Method,
    OAuth1Placement, OAuth2Auth, OAuth2ClientAuth, OAuth2Grant, PartValue, RawLang, Request,
    RequestSettings, Scripts, SecretScope, Variable,
};
use serde_json::{Map, Value};

use crate::{ImportError, Imported, ImportedExample, ImportedSecret, value};

type Object = Map<String, Value>;

/// A Postman v2.0/v2.1 collection.
pub fn parse(bytes: &[u8]) -> Result<Imported, ImportError> {
    let root = value::decode(bytes)?;
    let root = root
        .as_object()
        .ok_or_else(|| invalid("", "not a JSON object"))?;
    let info = root.get("info").and_then(Value::as_object);
    check_version(root, info)?;

    let name = info.map_or("", |i| str_of(i.get("name"))).to_owned();
    let mut extra = Extra::new();
    if let Some(info) = info {
        extra.extend(unknown(info, &["name", "schema", "description"]));
    }
    extra.extend(unknown(
        root,
        &["id", "info", "item", "event", "variable", "auth"],
    ));

    let mut p = Parser::default();
    let id = Id::new();
    let scripts = p.scripts(root, &name, &mut extra);
    let collection = Collection {
        id,
        auth: p.auth(root.get("auth"), &name),
        settings: RequestSettings::default(),
        description: description(info.and_then(|i| i.get("description"))),
        variables: p.variables(root.get("variable"), SecretScope::Collection { id }),
        headers: vec![],
        items: p.items(root.get("item"), &name)?,
        extra,
        name,
        scripts,
    };
    Ok(Imported {
        collections: vec![collection],
        examples: p.examples,
        secrets: p.secrets,
        warnings: p.warnings,
        ..Imported::default()
    })
}

/// A Postman environment or globals export.
pub fn parse_environment(bytes: &[u8]) -> Result<Imported, ImportError> {
    let root = value::decode(bytes)?;
    let root = root
        .as_object()
        .ok_or_else(|| invalid("", "not a JSON object"))?;
    let name = str_of(root.get("name")).to_owned();
    if !root.get("values").is_some_and(Value::is_array) {
        return Err(invalid(&name, "values is not an array"));
    }
    let mut p = Parser::default();
    if str_of(root.get("_postman_variable_scope")) == "globals" {
        let globals = p.variables(root.get("values"), SecretScope::Globals);
        return Ok(Imported {
            globals,
            secrets: p.secrets,
            ..Imported::default()
        });
    }
    let id = Id::new();
    let environment = Environment {
        id,
        variables: p.variables(root.get("values"), SecretScope::Environment { id }),
        extra: unknown(root, &["id", "name", "values", "_postman_variable_scope"]),
        name,
        color: None,
    };
    Ok(Imported {
        environments: vec![environment],
        secrets: p.secrets,
        ..Imported::default()
    })
}

/// Accepts schema v2.0/v2.1; a v1 collection (`requests`/`order`, no schema) or any
/// other schema version is `import.unsupported_version`.
fn check_version(root: &Object, info: Option<&Object>) -> Result<(), ImportError> {
    let unsupported = |version: &str| ImportError::UnsupportedVersion {
        format: "postman".into(),
        version: version.into(),
    };
    let Some(schema) = info.and_then(|i| i.get("schema")).and_then(Value::as_str) else {
        if root.contains_key("requests") || root.contains_key("order") {
            return Err(unsupported("1"));
        }
        return Err(invalid("info.schema", "missing collection schema"));
    };
    let version = schema
        .split('/')
        .find_map(|s| {
            s.strip_prefix('v')
                .filter(|v| v.starts_with(|c: char| c.is_ascii_digit()))
        })
        .unwrap_or(schema);
    if version.starts_with("2.0") || version.starts_with("2.1") {
        Ok(())
    } else {
        Err(unsupported(version))
    }
}

#[derive(Default)]
struct Parser {
    examples: Vec<ImportedExample>,
    secrets: Vec<ImportedSecret>,
    warnings: Vec<Diagnostic>,
}

impl Parser {
    fn warn(&mut self, code: &str, location: &str, message: String) -> &mut Diagnostic {
        self.warnings
            .push(Diagnostic::new(code, message).arg("location", location));
        let last = self.warnings.len() - 1;
        &mut self.warnings[last]
    }

    fn items(&mut self, items: Option<&Value>, location: &str) -> Result<Vec<Item>, ImportError> {
        let items = match items {
            None | Some(Value::Null) => return Ok(vec![]),
            Some(Value::Array(items)) => items,
            Some(_) => return Err(invalid(location, "item is not an array")),
        };
        items.iter().map(|item| self.item(item, location)).collect()
    }

    fn item(&mut self, item: &Value, parent: &str) -> Result<Item, ImportError> {
        let item = item
            .as_object()
            .ok_or_else(|| invalid(parent, "item entry is not an object"))?;
        let name = str_of(item.get("name")).to_owned();
        let location = format!("{parent} / {name}");
        if item.contains_key("item") {
            let id = Id::new();
            let mut extra = unknown(
                item,
                &[
                    "id",
                    "name",
                    "item",
                    "event",
                    "variable",
                    "auth",
                    "description",
                ],
            );
            let scripts = self.scripts(item, &location, &mut extra);
            return Ok(Item::Folder(Folder {
                id,
                auth: self.auth(item.get("auth"), &location),
                settings: RequestSettings::default(),
                description: description(item.get("description")),
                variables: self.variables(item.get("variable"), SecretScope::Folder { id }),
                headers: vec![],
                items: self.items(item.get("item"), &location)?,
                extra,
                name,
                scripts,
            }));
        }
        Ok(Item::Request(self.request(item, name, &location)))
    }

    fn request(&mut self, item: &Object, name: String, location: &str) -> Request {
        let mut extra = unknown(item, &["id", "name", "request", "response", "event"]);
        let scripts = self.scripts(item, location, &mut extra);
        let empty = Object::new();
        let (req, url) = match item.get("request") {
            Some(url @ Value::String(_)) => (&empty, Some(url)),
            Some(Value::Object(req)) => (req, req.get("url")),
            _ => (&empty, None),
        };
        extra.extend(unknown(
            req,
            &["method", "url", "header", "body", "auth", "description"],
        ));
        let (url, params, path_params) = split(url);
        let method = match str_of(req.get("method")) {
            "" => "GET".to_owned(),
            m => m.to_owned(),
        };
        let request = Request {
            kind: Default::default(),
            realtime: None,
            id: Id::new(),
            method,
            url,
            params,
            path_params,
            headers: headers(req.get("header")),
            disabled_auto_headers: vec![],
            body: self.body(req.get("body"), location),
            auth: self.auth(req.get("auth"), location),
            settings: RequestSettings::default(),
            description: description(req.get("description")),
            extra,
            name,
            scripts,
            assertions: vec![],
        };
        if let Some(Value::Array(responses)) = item.get("response") {
            for response in responses.iter().filter_map(Value::as_object) {
                self.examples.push(example(response, request.id));
            }
        }
        request
    }

    /// `event[]` as typed scripts; events of another kind stay in `postman_events` with
    /// one `import.script_kept` each. An `event` that is not an array of event objects is
    /// kept verbatim in `extra.event`, with one `import.script_kept`.
    fn scripts(&mut self, node: &Object, location: &str, extra: &mut Extra) -> Scripts {
        let events = match node.get("event") {
            None | Some(Value::Null) => return Scripts::default(),
            Some(events) => events,
        };
        let Some((mut scripts, kept)) = Scripts::from_postman_events(events) else {
            extra.insert("event".into(), events.clone());
            self.warn(
                "import.script_kept",
                location,
                format!("{location}: scripts kept but not run"),
            );
            return Scripts::default();
        };
        for event in &kept {
            let listen = str_of(event.get("listen")).to_owned();
            self.warn(
                "import.script_kept",
                location,
                format!("{location}: {listen} script kept but not run"),
            )
            .args
            .insert("listen".into(), listen);
        }
        scripts.postman_events = kept;
        scripts
    }

    /// Rows of `variable[]`/`values[]`; `type: secret` rows keep `value: ""` and
    /// hand their value to the secret store.
    fn variables(&mut self, rows: Option<&Value>, scope: SecretScope) -> Vec<Variable> {
        let Some(Value::Array(rows)) = rows else {
            return vec![];
        };
        rows.iter()
            .filter_map(Value::as_object)
            .map(|row| {
                let key = str_of(row.get("key")).to_owned();
                let mut value = text(row.get("value"));
                let secret = str_of(row.get("type")) == "secret";
                if secret {
                    let value = std::mem::take(&mut value);
                    if !value.is_empty() {
                        self.secrets.push(ImportedSecret {
                            scope: scope.clone(),
                            key: key.clone(),
                            value,
                        });
                    }
                }
                Variable {
                    key,
                    value,
                    enabled: enabled(row),
                    prompt: false,
                    secret,
                    description: description_opt(row.get("description")),
                    extra: unknown(
                        row,
                        &["key", "value", "type", "enabled", "disabled", "description"],
                    ),
                }
            })
            .collect()
    }

    fn body(&mut self, body: Option<&Value>, location: &str) -> Body {
        let Some(body) = body.and_then(Value::as_object) else {
            return Body::None;
        };
        let mode = str_of(body.get("mode"));
        if mode.is_empty() {
            return Body::None;
        }
        if body.get("disabled").and_then(Value::as_bool) == Some(true) {
            self.warn(
                "import.body_disabled",
                location,
                format!("{location}: disabled body dropped"),
            );
            return Body::None;
        }
        match mode {
            "raw" => {
                let lang = match body
                    .get("options")
                    .and_then(|o| o.get("raw"))
                    .and_then(|r| r.get("language"))
                    .and_then(Value::as_str)
                {
                    Some("json") => RawLang::Json,
                    Some("xml") => RawLang::Xml,
                    Some("html") => RawLang::Html,
                    Some("javascript") => RawLang::Javascript,
                    _ => RawLang::Text,
                };
                Body::raw(lang, text(body.get("raw")))
            }
            "urlencoded" => Body::form_urlencoded(rows(body.get("urlencoded"))),
            "formdata" => {
                let Some(Value::Array(fields)) = body.get("formdata") else {
                    return Body::multipart(vec![]);
                };
                let parts = fields
                    .iter()
                    .filter_map(Value::as_object)
                    .map(|field| self.part(field, location))
                    .collect();
                Body::multipart(parts)
            }
            "file" => {
                let path = src(body.get("file").and_then(|f| f.get("src")));
                self.check_path(&path, location);
                Body::binary(path)
            }
            "graphql" => {
                let graphql = body.get("graphql");
                let query = text(graphql.and_then(|g| g.get("query")));
                let variables = match graphql.and_then(|g| g.get("variables")) {
                    Some(Value::String(s)) if s.trim().is_empty() => Value::Object(Map::new()),
                    Some(Value::String(s)) => {
                        serde_json::from_str(s).unwrap_or_else(|_| Value::String(s.clone()))
                    }
                    None | Some(Value::Null) => Value::Object(Map::new()),
                    Some(other) => other.clone(),
                };
                let mut json = Map::new();
                json.insert("query".into(), Value::String(query));
                json.insert("variables".into(), variables);
                self.warn(
                    "import.graphql_as_raw",
                    location,
                    format!("{location}: GraphQL body imported as raw JSON"),
                );
                Body::raw(RawLang::Json, Value::Object(json).to_string())
            }
            other => {
                self.warn(
                    "import.resource_skipped",
                    location,
                    format!("{location}: body mode {other} skipped"),
                )
                .args
                .insert("kind".into(), other.into());
                Body::None
            }
        }
    }

    fn part(&mut self, field: &Object, location: &str) -> MultipartPart {
        let value = if str_of(field.get("type")) == "file" {
            let path = src(field.get("src"));
            self.check_path(&path, location);
            PartValue::file(
                path,
                field
                    .get("contentType")
                    .and_then(Value::as_str)
                    .filter(|c| !c.is_empty())
                    .map(str::to_owned),
            )
        } else {
            PartValue::text(text(field.get("value")))
        };
        MultipartPart {
            name: str_of(field.get("key")).to_owned(),
            enabled: enabled(field),
            value,
            extra: unknown(
                field,
                &[
                    "key",
                    "value",
                    "src",
                    "type",
                    "contentType",
                    "disabled",
                    "description",
                ],
            ),
        }
    }

    /// Workspace-relative paths only: absolute paths and `..` escape it.
    fn check_path(&mut self, path: &str, location: &str) {
        self.warnings
            .extend(crate::file_outside_workspace(path, location));
    }

    fn auth(&mut self, auth: Option<&Value>, location: &str) -> Auth {
        let Some(auth) = auth.and_then(Value::as_object) else {
            return Auth::Inherit;
        };
        let kind = str_of(auth.get("type"));
        let p = Params(auth.get(kind));
        let mapped = match kind {
            "" | "inherit" => Some(Auth::Inherit),
            "noauth" => Some(Auth::None),
            "basic" => Some(Auth::Basic(BasicAuth {
                username: p.get("username"),
                password: p.get("password"),
                extra: Extra::new(),
            })),
            "bearer" => Some(Auth::Bearer(BearerAuth {
                token: p.get("token"),
                prefix: None,
                extra: Extra::new(),
            })),
            "apikey" => Some(Auth::ApiKey(ApiKeyAuth {
                key: p.get("key"),
                value: p.get("value"),
                add_to: if p.get("in") == "query" {
                    AuthPlacement::Query
                } else {
                    AuthPlacement::Header
                },
                extra: Extra::new(),
            })),
            "digest" => Some(Auth::Digest(DigestAuth {
                username: p.get("username"),
                password: p.get("password"),
                algorithm: match p.get("algorithm").to_ascii_uppercase().as_str() {
                    "MD5" => Some(DigestAlgorithm::Md5),
                    "MD5-SESS" => Some(DigestAlgorithm::Md5Sess),
                    "SHA-256" => Some(DigestAlgorithm::Sha256),
                    "SHA-256-SESS" => Some(DigestAlgorithm::Sha256Sess),
                    _ => None,
                },
                qop: p.opt("qop"),
                extra: Extra::new(),
            })),
            "oauth1" => oauth1(&p),
            "oauth2" => oauth2(&p),
            "awsv4" => Some(Auth::AwsSigv4(AwsSigV4Auth {
                access_key: p.get("accessKey"),
                secret_key: p.get("secretKey"),
                session_token: p.opt("sessionToken"),
                region: p.get("region"),
                service: p.get("service"),
                add_to: if p.flag("addAuthDataToQuery") {
                    AuthPlacement::Query
                } else {
                    AuthPlacement::Header
                },
                extra: Extra::new(),
            })),
            _ => None,
        };
        if kind == "oauth2" && mapped.is_some() {
            for key in p.unmapped_oauth2() {
                let at = format!("{location}.auth.{key}");
                self.warn(
                    "import.auth_param_unmapped",
                    &at,
                    format!("{at}: OAuth2 parameter not supported, ignored"),
                )
                .args
                .insert("key".into(), key.into());
            }
        }
        mapped.unwrap_or_else(|| {
            self.warn(
                "import.auth_unsupported",
                location,
                format!("{location}: auth {kind} not supported, set to none"),
            )
            .args
            .insert("kind".into(), kind.into());
            Auth::None
        })
    }
}

fn oauth1(p: &Params<'_>) -> Option<Auth> {
    let signature_method = match p.get("signatureMethod").as_str() {
        "" | "HMAC-SHA1" => OAuth1Method::HmacSha1,
        "PLAINTEXT" => OAuth1Method::Plaintext,
        _ => return None,
    };
    Some(Auth::Oauth1(OAuth1Auth {
        signature_method,
        consumer_key: p.get("consumerKey"),
        consumer_secret: p.opt("consumerSecret"),
        token: p.opt("token"),
        token_secret: p.opt("tokenSecret"),
        callback: p.opt("callback"),
        verifier: p.opt("verifier"),
        realm: p.opt("realm"),
        add_to: if p.flag("addParamsToHeader") {
            OAuth1Placement::Header
        } else {
            OAuth1Placement::Query
        },
        include_body_hash: p.flag("includeBodyHash"),
        extra: Extra::new(),
    }))
}

/// Postman OAuth2 parameter keys `oauth2` reads, or that only hold Postman UI
/// state / a cached token.
const OAUTH2_KEYS: [&str; 18] = [
    "grant_type",
    "accessTokenUrl",
    "authUrl",
    "deviceAuthUrl",
    "clientId",
    "clientSecret",
    "scope",
    "username",
    "password",
    "redirect_uri",
    "client_authentication",
    "headerPrefix",
    "addTokenTo",
    "tokenRequestParams",
    "tokenName",
    "tokenType",
    "accessToken",
    "useBrowser",
];

fn oauth2(p: &Params<'_>) -> Option<Auth> {
    let (grant, pkce) = match p.get("grant_type").as_str() {
        "" | "authorization_code" => (OAuth2Grant::AuthorizationCode, false),
        "authorization_code_with_pkce" => (OAuth2Grant::AuthorizationCode, true),
        "client_credentials" => (OAuth2Grant::ClientCredentials, false),
        "password_credentials" | "password" => (OAuth2Grant::Password, false),
        "device_code" => (OAuth2Grant::DeviceCode, false),
        _ => return None,
    };
    // Enabled `tokenRequestParams`: `audience`, `resource`, the rest as `k=v&…`.
    let (mut audience, mut resource, mut extra) = (None, None, Vec::new());
    if let Some(Value::Array(rows)) = p.raw("tokenRequestParams") {
        let enabled = rows
            .iter()
            .filter_map(Value::as_object)
            .filter(|r| r.get("enabled").and_then(Value::as_bool) != Some(false));
        for row in enabled {
            let (key, value) = (str_of(row.get("key")), text(row.get("value")));
            match key {
                "" => {}
                "audience" if audience.is_none() => audience = Some(value),
                "resource" if resource.is_none() => resource = Some(value),
                _ => extra.push(format!("{key}={value}")),
            }
        }
    }
    Some(Auth::Oauth2(OAuth2Auth {
        grant,
        token_url: p.get("accessTokenUrl"),
        auth_url: p.opt("authUrl"),
        device_url: p.opt("deviceAuthUrl"),
        client_id: p.get("clientId"),
        client_secret: p.opt("clientSecret"),
        scope: p.opt("scope"),
        audience,
        resource,
        username: p.opt("username"),
        password: p.opt("password"),
        pkce,
        callback_url: p.opt("redirect_uri"),
        client_auth: if p.get("client_authentication") == "body" {
            OAuth2ClientAuth::Body
        } else {
            OAuth2ClientAuth::Basic
        },
        token_prefix: p.opt("headerPrefix"),
        add_to: if p.get("addTokenTo") == "queryParams" {
            AuthPlacement::Query
        } else {
            AuthPlacement::Header
        },
        auto_refresh: false,
        extra_params: (!extra.is_empty()).then(|| extra.join("&")),
        extra: Extra::new(),
    }))
}

/// Auth parameters: v2.1 `[{key, value}]` or v2.0 `{key: value}`.
struct Params<'a>(Option<&'a Value>);

impl Params<'_> {
    fn raw(&self, key: &str) -> Option<&Value> {
        match self.0? {
            Value::Array(rows) => rows
                .iter()
                .find(|r| r.get("key").and_then(Value::as_str) == Some(key))
                .and_then(|r| r.get("value")),
            Value::Object(map) => map.get(key),
            _ => None,
        }
    }

    fn get(&self, key: &str) -> String {
        text(self.raw(key))
    }

    fn opt(&self, key: &str) -> Option<String> {
        Some(self.get(key)).filter(|v| !v.is_empty())
    }

    /// Keys with a value (not empty, `null` or `false`) outside `OAUTH2_KEYS`;
    /// `challengeAlgorithm` only when it is not `S256` (the one Sendrook uses).
    fn unmapped_oauth2(&self) -> Vec<&str> {
        let entries: Vec<(&str, &Value)> = match self.0 {
            Some(Value::Array(rows)) => rows
                .iter()
                .filter_map(|r| Some((r.get("key")?.as_str()?, r.get("value")?)))
                .collect(),
            Some(Value::Object(map)) => map.iter().map(|(k, v)| (k.as_str(), v)).collect(),
            _ => vec![],
        };
        entries
            .into_iter()
            .filter(|(key, value)| {
                let empty = match value {
                    Value::Null | Value::Bool(false) => true,
                    Value::String(s) => {
                        s.is_empty() || (*key == "challengeAlgorithm" && s == "S256")
                    }
                    Value::Array(a) => a.is_empty(),
                    Value::Object(o) => o.is_empty(),
                    _ => false,
                };
                !empty && !OAUTH2_KEYS.contains(key)
            })
            .map(|(key, _)| key)
            .collect()
    }

    fn flag(&self, key: &str) -> bool {
        match self.raw(key) {
            Some(Value::Bool(b)) => *b,
            Some(Value::String(s)) => s == "true",
            _ => false,
        }
    }
}

/// `url` as base URL (no query), query rows and path variables.
fn split(url: Option<&Value>) -> (String, Vec<KeyValue>, Vec<KeyValue>) {
    let (raw, query, variables) = match url {
        Some(Value::String(raw)) => (raw.clone(), None, None),
        Some(Value::Object(url)) => {
            let raw = match url.get("raw").and_then(Value::as_str) {
                Some(raw) => raw.to_owned(),
                None => assemble(url),
            };
            (raw, url.get("query"), url.get("variable"))
        }
        _ => (String::new(), None, None),
    };
    let (base, raw_query) = match raw.split_once('?') {
        Some((base, query)) => (base.to_owned(), Some(query)),
        None => (raw.clone(), None),
    };
    let params = match query {
        Some(query) => rows(Some(query)),
        None => raw_query
            .into_iter()
            .flat_map(|q| q.split('&'))
            .filter(|pair| !pair.is_empty())
            .map(|pair| {
                let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
                KeyValue::new(k, v)
            })
            .collect(),
    };
    (base, params, rows(variables))
}

/// A URL from its `protocol`/`host`/`port`/`path` parts when `raw` is missing.
fn assemble(url: &Object) -> String {
    let join = |key: &str, sep: &str| match url.get(key) {
        Some(Value::Array(parts)) => parts
            .iter()
            .map(|p| match p {
                Value::Object(o) => text(o.get("value")),
                other => text(Some(other)),
            })
            .collect::<Vec<_>>()
            .join(sep),
        other => text(other),
    };
    let mut out = String::new();
    let protocol = str_of(url.get("protocol"));
    if !protocol.is_empty() {
        out.push_str(protocol);
        out.push_str("://");
    }
    out.push_str(&join("host", "."));
    let port = text(url.get("port"));
    if !port.is_empty() {
        out.push(':');
        out.push_str(&port);
    }
    let path = join("path", "/");
    if !path.is_empty() {
        if !path.starts_with('/') {
            out.push('/');
        }
        out.push_str(&path);
    }
    out
}

/// `header` as rows, or v2.0 `"Name: value\n…"` text.
fn headers(header: Option<&Value>) -> Vec<KeyValue> {
    match header {
        Some(Value::String(text)) => text
            .lines()
            .filter_map(|line| line.split_once(':'))
            .map(|(k, v)| KeyValue::new(k.trim(), v.trim()))
            .collect(),
        other => rows(other),
    }
}

/// `[{key, value, disabled, description}]` rows.
fn rows(rows: Option<&Value>) -> Vec<KeyValue> {
    let Some(Value::Array(rows)) = rows else {
        return vec![];
    };
    rows.iter()
        .filter_map(Value::as_object)
        .map(|row| KeyValue {
            key: str_of(row.get("key")).to_owned(),
            value: text(row.get("value")),
            enabled: enabled(row),
            description: description_opt(row.get("description")),
            extra: unknown(
                row,
                &["key", "value", "type", "disabled", "enabled", "description"],
            ),
        })
        .collect()
}

fn example(response: &Object, request_id: Id) -> ImportedExample {
    let headers = match response.get("header") {
        Some(Value::Array(rows)) => rows
            .iter()
            .filter_map(Value::as_object)
            .map(|h| (str_of(h.get("key")).to_owned(), text(h.get("value"))))
            .collect(),
        _ => vec![],
    };
    ImportedExample {
        example: Example {
            id: Id::new(),
            request_id,
            name: str_of(response.get("name")).to_owned(),
            response: ExampleResponse {
                status: response
                    .get("code")
                    .and_then(Value::as_u64)
                    .and_then(|c| u16::try_from(c).ok())
                    .unwrap_or(0),
                reason: str_of(response.get("status")).to_owned(),
                version: HttpVersion::Http11,
                headers,
                body: ExampleBody::File {
                    path: String::new(),
                },
                extra: Extra::new(),
            },
            extra: unknown(
                response,
                &["id", "name", "code", "status", "header", "body"],
            ),
        },
        body: text(response.get("body")).into_bytes(),
    }
}

/// `disabled: true` or `enabled: false` turns a row off.
fn enabled(row: &Object) -> bool {
    row.get("disabled").and_then(Value::as_bool) != Some(true)
        && row.get("enabled").and_then(Value::as_bool) != Some(false)
}

/// File `src`: a string, or the first of a list.
fn src(src: Option<&Value>) -> String {
    match src {
        Some(Value::Array(list)) => text(list.first()),
        other => text(other),
    }
}

/// `description` as a string or `{content}`.
fn description(value: Option<&Value>) -> String {
    match value {
        Some(Value::Object(o)) => text(o.get("content")),
        other => text(other),
    }
}

fn description_opt(value: Option<&Value>) -> Option<String> {
    Some(description(value)).filter(|d| !d.is_empty())
}

/// Every key of `object` not in `known`, verbatim.
fn unknown(object: &Object, known: &[&str]) -> Extra {
    object
        .iter()
        .filter(|(k, _)| !known.contains(&k.as_str()))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect()
}

fn str_of(value: Option<&Value>) -> &str {
    value.and_then(Value::as_str).unwrap_or_default()
}

/// A scalar as text; `null`/missing is empty, other JSON is serialized.
fn text(value: Option<&Value>) -> String {
    match value {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(other) => other.to_string(),
    }
}

fn invalid(location: &str, reason: &str) -> ImportError {
    ImportError::Invalid {
        location: location.into(),
        reason: reason.into(),
    }
}
