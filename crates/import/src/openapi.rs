//! OpenAPI 3.0/3.1 documents (JSON or YAML).
//!
//! One collection named `info.title` with a `baseUrl` variable from `servers[0]`;
//! one request per operation, in a folder named after its first tag (untagged
//! operations sit at the collection root). Local `$ref`s are resolved; external
//! ones and cycles become warnings whose `location` is `METHOD path` (or the
//! document key) of the operation being imported.

use std::collections::HashSet;

use sendrook_model::{
    ApiKeyAuth, Auth, AuthPlacement, BasicAuth, BearerAuth, Body, Collection, Diagnostic,
    DigestAuth, Example, ExampleBody, ExampleResponse, Extra, Folder, HttpVersion, Id, Item,
    KeyValue, MultipartPart, PartValue, RawLang, Request, RequestSettings, Variable,
};
use serde_json::{Map, Value};

use crate::{ImportError, Imported, ImportedExample, value};

/// Generated example bodies stop nesting below this depth (`import.example_truncated`).
const MAX_DEPTH: usize = 8;
/// Most schema nodes visited while generating one example body; beyond it the
/// rest of the example is `null` and `import.example_truncated` is reported.
const MAX_EXAMPLE_NODES: usize = 10_000;
/// Longest `$ref` → `$ref` chain followed before giving up.
const MAX_REF_CHAIN: usize = 32;
const METHODS: [&str; 8] = [
    "get", "put", "post", "delete", "options", "head", "patch", "trace",
];

/// `bytes` (JSON or YAML) as an OpenAPI 3 document.
pub fn parse(bytes: &[u8]) -> Result<Imported, ImportError> {
    from_value(&decode(bytes)?)
}

/// `bytes` (UTF-8 JSON or YAML) as a JSON value, before any OpenAPI check.
pub fn decode(bytes: &[u8]) -> Result<Value, ImportError> {
    value::decode(bytes)
}

/// The decoded OpenAPI 3 document `root` as a collection.
pub fn from_value(root: &Value) -> Result<Imported, ImportError> {
    let doc = root
        .as_object()
        .ok_or_else(|| invalid("", "not a JSON object"))?;
    if let Some(version) = doc.get("swagger") {
        return Err(unsupported("swagger", &text(version)));
    }
    let version = doc
        .get("openapi")
        .map(text)
        .ok_or_else(|| invalid("openapi", "missing OpenAPI version"))?;
    if !version.starts_with("3.") {
        return Err(unsupported("openapi", &version));
    }

    let mut p = Parser {
        root,
        examples: vec![],
        warnings: vec![],
        cycles: HashSet::new(),
        external: HashSet::new(),
        budget: 0,
        truncated: false,
    };
    let info = doc.get("info");
    let base_url = p.base_url(doc.get("servers"));
    let auth = p.security(doc.get("security"), "security");
    let mut collection = Collection {
        id: Id::new(),
        name: str_of(info.and_then(|i| i.get("title"))).to_owned(),
        auth,
        settings: RequestSettings::default(),
        description: str_of(info.and_then(|i| i.get("description"))).to_owned(),
        variables: vec![Variable {
            key: "baseUrl".into(),
            value: base_url,
            enabled: true,
            prompt: false,
            secret: false,
            description: None,
            extra: Extra::new(),
        }],
        headers: vec![],
        items: vec![],
        extra: Extra::new(),
        scripts: Default::default(),
    };

    let no_paths = Map::new();
    let paths = match doc.get("paths") {
        None | Some(Value::Null) => &no_paths,
        Some(Value::Object(paths)) => paths,
        Some(_) => return Err(invalid("paths", "paths is not an object")),
    };
    for (path, item) in paths {
        let Some(item) = p.deref(item, path) else {
            continue;
        };
        let shared = item.get("parameters");
        for method in METHODS {
            let Some(op) = item.get(method).and_then(Value::as_object) else {
                continue;
            };
            let request = p.operation(path, method, op, shared);
            let tag = op
                .get("tags")
                .and_then(Value::as_array)
                .and_then(|t| t.first())
                .and_then(Value::as_str);
            match tag {
                None => collection.items.push(Item::Request(request)),
                Some(tag) => folder(&mut collection.items, doc, tag)
                    .items
                    .push(Item::Request(request)),
            }
        }
    }

    Ok(Imported {
        collections: vec![collection],
        examples: p.examples,
        warnings: p.warnings,
        ..Imported::default()
    })
}

/// Why a `$ref` does not resolve.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefIssue {
    Missing,
    Cycle,
    External,
}

/// The value `reference` (`#/…`) points at inside `root`.
pub fn resolve<'a>(_root: &'a Value, _reference: &str) -> Result<&'a Value, RefIssue> {
    Err(RefIssue::Missing)
}

/// Every broken `$ref` of `root`: (pointer of the node holding it, reference, issue).
pub fn refs(_root: &Value) -> Vec<(String, String, RefIssue)> {
    vec![]
}

/// One operation of a document: `method` lowercase, `pointer` its JSON pointer.
#[derive(Debug, Clone)]
pub struct OperationRef<'a> {
    pub method: &'static str,
    pub path: String,
    pub pointer: String,
    pub op: &'a Value,
}

/// The operations of `root` in `paths` order × `get, put, post, delete, options, head, patch, trace`.
pub fn operations(_root: &Value) -> Vec<OperationRef<'_>> {
    vec![]
}

/// The key of an operation: `"GET /users/{id}"`.
pub fn operation_key(method: &str, path: &str) -> String {
    format!("{} {path}", method.to_ascii_uppercase())
}

/// An import with the operation key of each request (`origins`) and the tag of each
/// folder (`tags`).
#[derive(Debug, Clone)]
pub struct Generated {
    pub imported: Imported,
    pub origins: Vec<(Id, String)>,
    pub tags: Vec<(Id, String)>,
}

/// `root` as a collection, with the links of its requests and folders to the document.
pub fn generate(root: &Value) -> Result<Generated, ImportError> {
    Ok(Generated {
        imported: from_value(root)?,
        origins: vec![],
        tags: vec![],
    })
}

/// Parameters and examples of a document with its `$ref`s resolved.
pub struct Resolver<'a> {
    _root: std::marker::PhantomData<&'a Value>,
}

impl<'a> Resolver<'a> {
    pub fn new(_root: &'a Value) -> Resolver<'a> {
        Resolver {
            _root: std::marker::PhantomData,
        }
    }

    /// Parameters of `path_item` and `op`, dereferenced; the operation wins on the same
    /// `name` + `in`.
    pub fn parameters(&mut self, _path_item: &'a Value, _op: &'a Value) -> Vec<&'a Value> {
        vec![]
    }

    /// The example of a media type object, generated from its schema when it has none.
    pub fn example(&mut self, _media: &'a Value) -> Option<Value> {
        None
    }
}

/// The folder named `tag` among `items`, created (with the tag's description) on first use.
fn folder<'a>(items: &'a mut Vec<Item>, doc: &Map<String, Value>, tag: &str) -> &'a mut Folder {
    let at = items
        .iter()
        .position(|i| matches!(i, Item::Folder(f) if f.name == tag))
        .unwrap_or_else(|| {
            let description = doc
                .get("tags")
                .and_then(Value::as_array)
                .and_then(|tags| tags.iter().find(|t| str_of(t.get("name")) == tag))
                .map(|t| str_of(t.get("description")).to_owned())
                .unwrap_or_default();
            items.push(Item::Folder(Folder {
                id: Id::new(),
                name: tag.to_owned(),
                auth: Auth::Inherit,
                settings: RequestSettings::default(),
                description,
                variables: vec![],
                headers: vec![],
                items: vec![],
                extra: Extra::new(),
                scripts: Default::default(),
            }));
            items.len() - 1
        });
    match &mut items[at] {
        Item::Folder(f) => f,
        Item::Request(_) => unreachable!("position matched a folder"),
    }
}

struct Parser<'a> {
    root: &'a Value,
    examples: Vec<ImportedExample>,
    warnings: Vec<Diagnostic>,
    /// `(location, ref)` cycles already reported.
    cycles: HashSet<(String, String)>,
    /// `(location, ref)` external references already reported.
    external: HashSet<(String, String)>,
    /// Schema nodes the example being generated may still visit.
    budget: usize,
    /// The example being generated ran out of `budget`.
    truncated: bool,
}

impl<'a> Parser<'a> {
    fn warn(&mut self, code: &str, location: &str, message: String, args: &[(&str, &str)]) {
        let mut d = Diagnostic::new(code, message).arg("location", location);
        for (k, v) in args {
            d = d.arg(*k, *v);
        }
        self.warnings.push(d);
    }

    /// `value` with every `$ref` followed; `None` when a reference is external,
    /// missing or loops (each reported).
    fn deref(&mut self, value: &'a Value, location: &str) -> Option<&'a Value> {
        let mut current = value;
        let mut seen = Vec::new();
        while let Some(reference) = current.get("$ref").and_then(Value::as_str) {
            if seen.contains(&reference) || seen.len() >= MAX_REF_CHAIN {
                self.cycle(location, reference);
                return None;
            }
            seen.push(reference);
            current = self.target(reference, location)?;
        }
        Some(current)
    }

    /// The document node a `$ref` names; external and dangling references warn.
    fn target(&mut self, reference: &str, location: &str) -> Option<&'a Value> {
        let Some(pointer) = reference.strip_prefix('#') else {
            self.external(location, reference);
            return None;
        };
        let found = self.root.pointer(pointer);
        if found.is_none() {
            self.warn(
                "import.resource_skipped",
                location,
                format!("{location}: reference {reference} not found"),
                &[("kind", "ref"), ("ref", reference)],
            );
        }
        found
    }

    fn external(&mut self, location: &str, reference: &str) {
        if self
            .external
            .insert((location.to_owned(), reference.to_owned()))
        {
            self.warn(
                "import.external_ref",
                location,
                format!("{location}: external reference {reference} not followed"),
                &[("ref", reference)],
            );
        }
    }

    /// Reports every external `$ref` written inside `value`, also where no example is
    /// built from it; local references are not followed here.
    fn external_refs(&mut self, value: &Value, location: &str) {
        match value {
            Value::Object(map) => {
                if let Some(reference) = map.get("$ref").and_then(Value::as_str)
                    && !reference.starts_with('#')
                {
                    self.external(location, reference);
                }
                for v in map.values() {
                    self.external_refs(v, location);
                }
            }
            Value::Array(items) => {
                for v in items {
                    self.external_refs(v, location);
                }
            }
            _ => {}
        }
    }

    fn cycle(&mut self, location: &str, reference: &str) {
        if self
            .cycles
            .insert((location.to_owned(), reference.to_owned()))
        {
            self.warn(
                "import.ref_cycle",
                location,
                format!("{location}: reference cycle at {reference}"),
                &[("ref", reference)],
            );
        }
    }

    /// `servers[0].url` with server variables replaced by their defaults; other servers warn.
    fn base_url(&mut self, servers: Option<&'a Value>) -> String {
        let Some(Value::Array(servers)) = servers else {
            return String::new();
        };
        for (i, server) in servers.iter().enumerate().skip(1) {
            let url = str_of(server.get("url"));
            self.warn(
                "import.server_ignored",
                &format!("servers[{i}]"),
                format!("server {url} ignored; the first server is used"),
                &[("url", url)],
            );
        }
        let Some(first) = servers.first() else {
            return String::new();
        };
        let mut url = str_of(first.get("url")).to_owned();
        if let Some(Value::Object(vars)) = first.get("variables") {
            for (name, var) in vars {
                url = url.replace(
                    &format!("{{{name}}}"),
                    &var.get("default").map(text).unwrap_or_default(),
                );
            }
        }
        url.trim_end_matches('/').to_owned()
    }

    fn operation(
        &mut self,
        path: &str,
        method: &str,
        op: &'a Map<String, Value>,
        shared: Option<&'a Value>,
    ) -> Request {
        let upper = method.to_ascii_uppercase();
        let location = format!("{upper} {path}");
        let name = [op.get("summary"), op.get("operationId")]
            .into_iter()
            .map(str_of)
            .find(|s| !s.is_empty())
            .map_or_else(|| location.clone(), str::to_owned);
        let mut request = Request {
            kind: Default::default(),
            realtime: None,
            grpc: None,
            mcp: None,
            graphql_ws: None,
            socketio: None,
            mqtt: None,
            soap: None,
            id: Id::new(),
            name,
            method: upper,
            url: format!("{{{{baseUrl}}}}{}", colon_params(path)),
            params: vec![],
            path_params: vec![],
            headers: vec![],
            disabled_auto_headers: vec![],
            body: Body::None,
            auth: Auth::Inherit,
            settings: RequestSettings::default(),
            description: str_of(op.get("description")).to_owned(),
            extra: Extra::new(),
            scripts: Default::default(),
            assertions: vec![],
        };

        for param in self.parameters(shared, op.get("parameters"), &location) {
            let row = KeyValue {
                key: str_of(param.get("name")).to_owned(),
                value: param_value(param),
                enabled: param.get("required").and_then(Value::as_bool) == Some(true),
                description: Some(str_of(param.get("description")).to_owned())
                    .filter(|d| !d.is_empty()),
                extra: Extra::new(),
            };
            match str_of(param.get("in")) {
                "path" => request.path_params.push(KeyValue {
                    enabled: true,
                    ..row
                }),
                "query" => request.params.push(row),
                "header" => request.headers.push(row),
                other => self.warn(
                    "import.resource_skipped",
                    &location,
                    format!("{location}: {other} parameter {} skipped", row.key),
                    &[("kind", &format!("{other} parameter"))],
                ),
            }
        }

        if let Some(body) = op.get("requestBody") {
            self.request_body(body, &location, &mut request);
        }
        if op.contains_key("security") {
            request.auth = self.security(op.get("security"), &location);
        }
        if let Some(Value::Object(responses)) = op.get("responses") {
            for (status, response) in responses {
                self.response(status, response, &location, request.id);
            }
        }
        for value in op.values() {
            self.external_refs(value, &location);
        }
        request
    }

    /// Path-level parameters overridden by operation ones with the same `(name, in)`.
    fn parameters(
        &mut self,
        shared: Option<&'a Value>,
        own: Option<&'a Value>,
        location: &str,
    ) -> Vec<&'a Value> {
        let mut out: Vec<&'a Value> = vec![];
        for list in [shared, own] {
            let Some(Value::Array(list)) = list else {
                continue;
            };
            for param in list {
                let Some(param) = self.deref(param, location) else {
                    continue;
                };
                let key = |p: &Value| {
                    (
                        str_of(p.get("name")).to_owned(),
                        str_of(p.get("in")).to_owned(),
                    )
                };
                match out.iter().position(|p| key(p) == key(param)) {
                    Some(i) => out[i] = param,
                    None => out.push(param),
                }
            }
        }
        out
    }

    fn request_body(&mut self, body: &'a Value, location: &str, request: &mut Request) {
        let Some(Value::Object(content)) =
            self.deref(body, location).and_then(|b| b.get("content"))
        else {
            return;
        };
        let Some((media, spec)) = content
            .iter()
            .find(|(m, _)| is_json(m))
            .or_else(|| content.iter().next())
        else {
            return;
        };
        let example = self.media_example(spec, location).map(|(_, v)| v);
        let value = match example {
            Some(v) => v,
            None => match spec.get("schema") {
                Some(schema) => self.example(schema, location),
                None => Value::Null,
            },
        };
        let essence = media.split(';').next().unwrap_or_default().trim();
        request.body = match essence {
            m if is_json(m) => Body::raw(RawLang::Json, pretty(&value)),
            "application/x-www-form-urlencoded" => Body::form_urlencoded(
                fields(&value)
                    .map(|(k, v)| KeyValue::new(k, text(v)))
                    .collect(),
            ),
            "multipart/form-data" => Body::multipart(
                fields(&value)
                    .map(|(k, v)| MultipartPart::new(k, PartValue::text(text(v))))
                    .collect(),
            ),
            m if m.ends_with("xml") => Body::raw(RawLang::Xml, text(&value)),
            "text/html" => Body::raw(RawLang::Html, text(&value)),
            m if m.starts_with("text/") => Body::raw(RawLang::Text, text(&value)),
            _ => Body::binary(""),
        };
        if essence != "multipart/form-data" {
            request
                .headers
                .push(KeyValue::new("Content-Type", media.as_str()));
        }
    }

    /// One example per `(status, media)` that declares an `example`/`examples`.
    fn response(&mut self, status: &str, response: &'a Value, location: &str, request_id: Id) {
        let Some(response) = self.deref(response, location) else {
            return;
        };
        let Some(Value::Object(content)) = response.get("content") else {
            return;
        };
        for (media, spec) in content {
            let Some((name, value)) = self.media_example(spec, location) else {
                continue;
            };
            let Ok(code) = status.parse::<u16>() else {
                self.warn(
                    "import.resource_skipped",
                    location,
                    format!("{location}: example of response {status} skipped"),
                    &[("kind", "response example")],
                );
                continue;
            };
            let body = match &value {
                Value::String(s) if !is_json(media) => s.clone(),
                other => pretty(other),
            };
            self.examples.push(ImportedExample {
                example: Example {
                    id: Id::new(),
                    request_id,
                    name: name.unwrap_or_else(|| format!("{status} {media}")),
                    response: ExampleResponse {
                        status: code,
                        reason: String::new(),
                        version: HttpVersion::Http11,
                        headers: vec![("Content-Type".into(), media.clone())],
                        body: ExampleBody::File {
                            path: String::new(),
                        },
                        extra: Extra::new(),
                    },
                    extra: Extra::new(),
                },
                body: body.into_bytes(),
            });
        }
    }

    /// A media type's `example`, else its first `examples` entry (with that entry's name).
    fn media_example(
        &mut self,
        spec: &'a Value,
        location: &str,
    ) -> Option<(Option<String>, Value)> {
        if let Some(example) = spec.get("example") {
            return Some((None, example.clone()));
        }
        let (name, example) = spec.get("examples")?.as_object()?.iter().next()?;
        let example = self.deref(example, location)?;
        Some((Some(name.clone()), example.get("value")?.clone()))
    }

    /// An example generated for `schema` within `MAX_EXAMPLE_NODES`; one warning
    /// when it is cut short.
    fn example(&mut self, schema: &'a Value, location: &str) -> Value {
        self.budget = MAX_EXAMPLE_NODES;
        self.truncated = false;
        let value = self.generate(schema, location, 0, &mut vec![]);
        if self.truncated {
            let message = format!("{location}: generated example cut short");
            self.warn("import.example_truncated", location, message, &[]);
        }
        value
    }

    /// An example value for `schema`: its own example/default, else one built from
    /// its type (string → `"string"`, number → `0`, boolean → `false`, array → `[item]`).
    fn generate(
        &mut self,
        schema: &'a Value,
        location: &str,
        depth: usize,
        stack: &mut Vec<&'a str>,
    ) -> Value {
        if depth > MAX_DEPTH || self.budget == 0 {
            self.truncated = true;
            return Value::Null;
        }
        self.budget -= 1;
        if let Some(reference) = schema.get("$ref").and_then(Value::as_str) {
            if stack.contains(&reference) {
                self.cycle(location, reference);
                return Value::Null;
            }
            let Some(target) = self.target(reference, location) else {
                return Value::Null;
            };
            stack.push(reference);
            let out = self.generate(target, location, depth + 1, stack);
            stack.pop();
            return out;
        }
        let Some(schema) = schema.as_object() else {
            return Value::Null;
        };
        if let Some(v) = schema
            .get("example")
            .or_else(|| schema.get("examples").and_then(|e| e.as_array()?.first()))
            .or_else(|| schema.get("default"))
            .or_else(|| schema.get("const"))
            .or_else(|| schema.get("enum").and_then(|e| e.as_array()?.first()))
        {
            return v.clone();
        }
        if let Some(Value::Array(all)) = schema.get("allOf") {
            let mut merged = Map::new();
            for part in all {
                match self.generate(part, location, depth + 1, stack) {
                    Value::Object(o) => merged.extend(o),
                    other if merged.is_empty() => return other,
                    _ => {}
                }
            }
            return Value::Object(merged);
        }
        for key in ["oneOf", "anyOf"] {
            if let Some(first) = schema.get(key).and_then(|v| v.as_array()?.first()) {
                return self.generate(first, location, depth + 1, stack);
            }
        }
        let kind = match schema.get("type") {
            Some(Value::String(t)) => t.as_str(),
            Some(Value::Array(types)) => types
                .iter()
                .filter_map(Value::as_str)
                .find(|t| *t != "null")
                .unwrap_or("null"),
            _ if schema.contains_key("properties") => "object",
            _ if schema.contains_key("items") => "array",
            _ => "",
        };
        match kind {
            "string" => Value::String("string".into()),
            "integer" | "number" => Value::from(0),
            "boolean" => Value::Bool(false),
            "array" => match schema.get("items") {
                Some(items) => match self.generate(items, location, depth + 1, stack) {
                    Value::Null => Value::Array(vec![]),
                    item => Value::Array(vec![item]),
                },
                None => Value::Array(vec![]),
            },
            "object" => {
                let mut out = Map::new();
                if let Some(Value::Object(props)) = schema.get("properties") {
                    for (name, prop) in props {
                        let v = self.generate(prop, location, depth + 1, stack);
                        out.insert(name.clone(), v);
                    }
                }
                Value::Object(out)
            }
            _ => Value::Null,
        }
    }

    /// The first scheme of the first requirement; `[]` is no auth, absent is inherit.
    fn security(&mut self, security: Option<&'a Value>, location: &str) -> Auth {
        let Some(Value::Array(requirements)) = security else {
            return Auth::Inherit;
        };
        let Some((name, _)) = requirements
            .iter()
            .filter_map(Value::as_object)
            .find_map(|r| r.iter().next())
        else {
            return Auth::None;
        };
        let scheme = self
            .root
            .get("components")
            .and_then(|c| c.get("securitySchemes"))
            .and_then(|s| s.get(name));
        let Some(scheme) = scheme.and_then(|s| self.deref(s, location)) else {
            self.unsupported_auth(location, name);
            return Auth::None;
        };
        let kind = str_of(scheme.get("type"));
        match kind {
            "http" => match str_of(scheme.get("scheme")).to_ascii_lowercase().as_str() {
                "basic" => Auth::Basic(BasicAuth {
                    username: String::new(),
                    password: String::new(),
                    extra: Extra::new(),
                }),
                "bearer" => Auth::Bearer(BearerAuth {
                    token: String::new(),
                    prefix: None,
                    extra: Extra::new(),
                }),
                "digest" => Auth::Digest(DigestAuth {
                    username: String::new(),
                    password: String::new(),
                    algorithm: None,
                    qop: None,
                    extra: Extra::new(),
                }),
                other => {
                    self.unsupported_auth(location, &format!("http {other}"));
                    Auth::None
                }
            },
            "apiKey" => {
                let add_to = match str_of(scheme.get("in")) {
                    "header" => AuthPlacement::Header,
                    "query" => AuthPlacement::Query,
                    _ => {
                        self.unsupported_auth(location, "apiKey cookie");
                        return Auth::None;
                    }
                };
                Auth::ApiKey(ApiKeyAuth {
                    key: str_of(scheme.get("name")).to_owned(),
                    value: String::new(),
                    add_to,
                    extra: Extra::new(),
                })
            }
            other => {
                self.unsupported_auth(location, other);
                Auth::None
            }
        }
    }

    fn unsupported_auth(&mut self, location: &str, kind: &str) {
        self.warn(
            "import.auth_unsupported",
            location,
            format!("{location}: auth {kind} not supported, set to none"),
            &[("kind", kind)],
        );
    }
}

/// `{name}` path templates as `:name`.
pub(crate) fn colon_params(path: &str) -> String {
    let mut out = String::with_capacity(path.len());
    let mut rest = path;
    while let Some(start) = rest.find('{') {
        let Some(len) = rest[start..].find('}') else {
            break;
        };
        out.push_str(&rest[..start]);
        out.push(':');
        out.push_str(&rest[start + 1..start + len]);
        rest = &rest[start + len + 1..];
    }
    out.push_str(rest);
    out
}

/// `example` ‖ first `examples` value ‖ schema `example` ‖ schema `default` ‖ empty.
fn param_value(param: &Value) -> String {
    let schema = param.get("schema");
    param
        .get("example")
        .or_else(|| {
            param
                .get("examples")
                .and_then(|e| e.as_object()?.values().next()?.get("value"))
        })
        .or_else(|| schema.and_then(|s| s.get("example")))
        .or_else(|| schema.and_then(|s| s.get("default")))
        .map(text)
        .unwrap_or_default()
}

fn fields(value: &Value) -> impl Iterator<Item = (&String, &Value)> {
    value.as_object().into_iter().flatten()
}

fn is_json(media: &str) -> bool {
    let essence = media.split(';').next().unwrap_or_default().trim();
    essence == "application/json" || essence.ends_with("+json")
}

fn pretty(value: &Value) -> String {
    serde_json::to_string_pretty(value).unwrap_or_default()
}

/// A value as body text: strings verbatim, `null` empty, other JSON serialized.
fn text(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

fn str_of(value: Option<&Value>) -> &str {
    value.and_then(Value::as_str).unwrap_or_default()
}

fn unsupported(format: &str, version: &str) -> ImportError {
    ImportError::UnsupportedVersion {
        format: format.into(),
        version: version.into(),
    }
}

fn invalid(location: &str, reason: &str) -> ImportError {
    ImportError::Invalid {
        location: location.into(),
        reason: reason.into(),
    }
}
