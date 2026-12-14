//! Insomnia v4 (JSON) and v5 (YAML) exports.
//!
//! v4 is a flat `resources[]` list linked by `parentId`; v5 nests `collection[]`/`children`.
//! Both share the node mapping below (same field names), so equal data gives equal output.

use std::collections::{HashMap, HashSet};

use sendrook_model::{
    ApiKeyAuth, Auth, AuthPlacement, BasicAuth, BearerAuth, Body, Collection, Diagnostic,
    DigestAuth, Environment, Extra, Folder, GrpcSource, GrpcSpec, Id, Item, KeyValue,
    MultipartPart, PartValue, RawLang, RealtimeSpec, Request, RequestKind, SavedEmit, SocketioSpec,
    Variable,
};
use serde_json::{Map, Value};

use crate::{ImportError, Imported, value};

type Object = Map<String, Value>;

const V5_TYPE: &str = "collection.insomnia.rest/";
/// Deepest v4 folder nesting imported; deeper folders are skipped with a warning.
const MAX_NESTING: usize = 64;

pub fn parse(bytes: &[u8]) -> Result<Imported, ImportError> {
    let root = value::decode(bytes)?;
    let root = root.as_object().ok_or(ImportError::UnknownFormat)?;
    let mut parser = Parser::default();
    if let Some(kind) = root.get("type").and_then(Value::as_str) {
        let version = kind
            .strip_prefix(V5_TYPE)
            .ok_or(ImportError::UnknownFormat)?;
        if version.split('.').next() != Some("5") {
            return Err(unsupported(version.to_owned()));
        }
        parser.v5(root)?;
    } else if str_of(root.get("_type")) == "export" {
        match root.get("__export_format") {
            Some(Value::Number(n)) if n.as_u64() == Some(4) => {}
            Some(Value::String(s)) if s == "4" => {}
            other => return Err(unsupported(text(other))),
        }
        parser.v4(root)?;
    } else {
        return Err(ImportError::UnknownFormat);
    }
    if parser.imported.collections.is_empty() {
        return Err(ImportError::Empty);
    }
    Ok(parser.imported)
}

fn unsupported(version: String) -> ImportError {
    ImportError::UnsupportedVersion {
        format: "insomnia".into(),
        version,
    }
}

#[derive(Default)]
struct Parser {
    imported: Imported,
}

impl Parser {
    fn warn(&mut self, code: &str, location: &str, message: String, key: &str, value: &str) {
        self.imported.warnings.push(
            Diagnostic::new(code, message)
                .arg("location", location)
                .arg(key, value),
        );
    }

    fn skip(&mut self, location: &str, kind: &str) {
        let message = format!("{location}: Insomnia {kind} is not supported, skipped");
        self.warn("import.resource_skipped", location, message, "kind", kind);
    }

    // ---- v4 ----

    fn v4(&mut self, root: &Object) -> Result<(), ImportError> {
        let resources = objects(root.get("resources"), "resources")?;
        let mut tree = V4::default();
        for r in &resources {
            if let Some(parent) = r.get("parentId").and_then(Value::as_str) {
                tree.children.entry(parent).or_default().push(r);
            }
        }
        for ws in resources
            .iter()
            .filter(|r| str_of(r.get("_type")) == "workspace")
        {
            self.v4_workspace(&mut tree, ws);
        }
        self.v4_cycles(&tree, &resources);
        Ok(())
    }

    fn v4_workspace<'a>(&mut self, tree: &mut V4<'a>, ws: &'a Object) {
        let name = text(ws.get("name"));
        let mut base = None;
        let mut nodes = Vec::new();
        for child in tree.of(ws) {
            match str_of(child.get("_type")) {
                "environment" if base.is_none() => base = Some(child),
                // A second base environment has no collection to live in.
                "environment" => self.environment(child, &format!("{name} / {}", label(child))),
                _ => nodes.push(child),
            }
        }
        let mut variables = Vec::new();
        if let Some(base) = base {
            variables = self.variables(base.get("data"), &format!("{name} / {}", label(base)));
            let mut subs = tree.of(base);
            sort(&mut subs, |e| e.get("metaSortKey"));
            for sub in subs {
                self.environment(sub, &format!("{name} / {}", label(sub)));
            }
        }
        let items = self.v4_items(tree, nodes, &name, 0);
        self.collection(ws, name, variables, items);
    }

    /// `nodes` as items; each `_id` is placed once (later duplicates warn) and
    /// folders nest at most `MAX_NESTING` deep.
    fn v4_items<'a>(
        &mut self,
        tree: &mut V4<'a>,
        mut nodes: Vec<&'a Object>,
        parent: &str,
        depth: usize,
    ) -> Vec<Item> {
        sort(&mut nodes, |n| n.get("metaSortKey"));
        let mut items = Vec::new();
        for node in nodes {
            let location = format!("{parent} / {}", label(node));
            tree.handled.insert(std::ptr::from_ref(node));
            let id = str_of(node.get("_id"));
            if !id.is_empty() && !tree.placed.insert(id) {
                let message = format!("{location}: id {id} is used more than once, skipped");
                self.warn("import.duplicate_id", &location, message, "id", id);
                continue;
            }
            if id.starts_with("socketio-req_") {
                items.push(Item::Request(self.socketio(node, &location)));
                continue;
            }
            match str_of(node.get("_type")) {
                "request_group" if depth >= MAX_NESTING => {
                    let limit = MAX_NESTING.to_string();
                    let message = format!("{location}: folders nested deeper than {limit} skipped");
                    self.warn("import.too_deep", &location, message, "limit", &limit);
                }
                "request_group" => {
                    let mut folder = self.folder(node, &location);
                    folder.items = self.v4_items(tree, tree.of(node), &location, depth + 1);
                    items.push(Item::Folder(folder));
                }
                "request" => items.push(Item::Request(self.request(node, &location))),
                "websocket_request" => items.push(Item::Request(self.websocket(node, &location))),
                "grpc_request" => items.push(Item::Request(self.grpc(node, &location))),
                kind => self.skip(&location, kind),
            }
        }
        items
    }

    /// Requests and folders never placed because their `parentId` chain loops warn.
    fn v4_cycles(&mut self, tree: &V4<'_>, resources: &[&Object]) {
        let unplaced: Vec<&Object> = resources
            .iter()
            .copied()
            .filter(|r| !tree.handled.contains(&std::ptr::from_ref(*r)))
            .filter(|r| matches!(str_of(r.get("_type")), "request" | "request_group"))
            .collect();
        let mut parents = HashMap::new();
        for r in &unplaced {
            if let Some(parent) = r.get("parentId").and_then(Value::as_str) {
                parents.entry(str_of(r.get("_id"))).or_insert(parent);
            }
        }
        let members = cycle_members(&parents);
        for r in unplaced {
            let id = str_of(r.get("_id"));
            if members.contains(id) {
                let location = label(r);
                let message = format!("{location}: {id} is part of a parent cycle, skipped");
                self.warn("import.parent_cycle", location, message, "id", id);
            }
        }
    }

    // ---- v5 ----

    fn v5(&mut self, root: &Object) -> Result<(), ImportError> {
        let name = text(root.get("name"));
        let mut variables = Vec::new();
        if let Some(base) = root.get("environments").and_then(Value::as_object) {
            variables = self.variables(base.get("data"), &format!("{name} / {}", label(base)));
            let mut subs = objects(base.get("subEnvironments"), "environments.subEnvironments")?;
            sort(&mut subs, |e| meta(e, "sortKey"));
            for sub in subs {
                self.environment(sub, &format!("{name} / {}", label(sub)));
            }
        }
        if let Some(jar) = root.get("cookieJar").and_then(Value::as_object) {
            self.skip(&format!("{name} / {}", label(jar)), "cookie_jar");
        }
        let items = self.v5_items(objects(root.get("collection"), "collection")?, &name)?;
        self.collection(root, name, variables, items);
        Ok(())
    }

    fn v5_items(
        &mut self,
        mut nodes: Vec<&Object>,
        parent: &str,
    ) -> Result<Vec<Item>, ImportError> {
        sort(&mut nodes, |n| meta(n, "sortKey"));
        let mut items = Vec::new();
        for node in nodes {
            let location = format!("{parent} / {}", label(node));
            let id = str_of(meta(node, "id"));
            if node.contains_key("children") {
                let mut folder = self.folder(node, &location);
                folder.items =
                    self.v5_items(objects(node.get("children"), &location)?, &location)?;
                items.push(Item::Folder(folder));
            } else if id.starts_with("greq_") {
                items.push(Item::Request(self.grpc(node, &location)));
            } else if id.starts_with("socketio-req_") {
                items.push(Item::Request(self.socketio(node, &location)));
            } else if id.starts_with("ws-req_") {
                items.push(Item::Request(self.websocket(node, &location)));
            } else {
                items.push(Item::Request(self.request(node, &location)));
            }
        }
        Ok(items)
    }

    // ---- shared ----

    fn collection(
        &mut self,
        node: &Object,
        name: String,
        variables: Vec<Variable>,
        items: Vec<Item>,
    ) {
        self.imported.collections.push(Collection {
            id: Id::new(),
            name,
            auth: Auth::Inherit,
            settings: Default::default(),
            description: description(node),
            variables,
            headers: Vec::new(),
            items,
            extra: Extra::new(),
            scripts: Default::default(),
        });
    }

    /// The folder without its items.
    fn folder(&mut self, node: &Object, location: &str) -> Folder {
        Folder {
            id: Id::new(),
            name: text(node.get("name")),
            auth: self.auth(node.get("authentication"), location),
            settings: Default::default(),
            description: description(node),
            variables: self.variables(node.get("environment"), location),
            headers: self.rows(node.get("headers"), location),
            items: Vec::new(),
            extra: Extra::new(),
            scripts: Default::default(),
        }
    }

    fn request(&mut self, node: &Object, location: &str) -> Request {
        let method = match str_of(node.get("method")) {
            "" => "GET",
            m => m,
        };
        let body = self.body(node.get("body"), location);
        Request {
            kind: crate::kind_of(&body),
            realtime: None,
            grpc: None,
            mcp: None,
            graphql_ws: None,
            socketio: None,
            mqtt: None,
            soap: None,
            id: Id::new(),
            name: text(node.get("name")),
            method: method.to_owned(),
            url: self.template(str_of(node.get("url")), location),
            params: self.rows(node.get("parameters"), location),
            path_params: Vec::new(),
            headers: self.rows(node.get("headers"), location),
            disabled_auto_headers: Vec::new(),
            body,
            auth: self.auth(node.get("authentication"), location),
            settings: Default::default(),
            description: description(node),
            extra: Extra::new(),
            scripts: Default::default(),
            assertions: vec![],
        }
    }

    /// The GraphQL body text `{query, variables, operationName}`; variables as JSON text.
    fn graphql(&mut self, doc: &Object, location: &str) -> Body {
        let variables = match doc.get("variables") {
            None | Some(Value::Null) => String::new(),
            Some(Value::String(s)) => s.clone(),
            Some(v) => serde_json::to_string_pretty(v).unwrap_or_default(),
        };
        Body::Graphql {
            query: self.template(str_of(doc.get("query")), location),
            variables: self.template(&variables, location),
            operation_name: doc
                .get("operationName")
                .and_then(Value::as_str)
                .filter(|o| !o.is_empty())
                .map(str::to_owned),
            extra: Extra::new(),
        }
    }

    /// A WebSocket request: name, url, headers and auth as for HTTP, no body.
    fn websocket(&mut self, node: &Object, location: &str) -> Request {
        let mut request = self.request(node, location);
        request.kind = RequestKind::Websocket;
        request.method = "GET".into();
        request.body = Body::None;
        request.realtime = Some(RealtimeSpec::default());
        request
    }

    /// A gRPC request: name, url and auth as for HTTP, `protoMethodName` as the method,
    /// `body.text` as the message, metadata as headers; the server's reflection as the
    /// source, since `.proto` files are not imported (a `protoFileId` warns).
    /// Insomnia stores a plaintext target as a bare `host:port` and marks TLS only by a
    /// `grpcs://` prefix, so a URL without `scheme://` gets `grpc://`; one starting with
    /// a `{{variable}}` is left as is, the variable may carry the scheme.
    fn grpc(&mut self, node: &Object, location: &str) -> Request {
        let mut request = Request::new_of_kind(&text(node.get("name")), RequestKind::Grpc);
        request.url = self.template(str_of(node.get("url")), location);
        if !request.url.is_empty() && !request.url.starts_with("{{") && !request.url.contains("://")
        {
            request.url.insert_str(0, "grpc://");
        }
        request.headers = self.rows(node.get("metadata"), location);
        request.auth = self.auth(node.get("authentication"), location);
        request.description = description(node);
        let message = node.get("body").and_then(Value::as_object);
        let message = message.map_or("", |b| str_of(b.get("text")));
        request.grpc = Some(GrpcSpec {
            source: GrpcSource::Reflection,
            method: str_of(node.get("protoMethodName"))
                .trim_start_matches('/')
                .to_owned(),
            message: self.template(message, location),
            extra: Extra::new(),
        });
        if !str_of(node.get("protoFileId")).is_empty() {
            let message = format!(
                "{location}: the .proto files of this gRPC request were not imported, \
                 add them in the request"
            );
            self.imported.warnings.push(
                Diagnostic::new("import.grpc_proto_not_imported", message)
                    .arg("location", location),
            );
        }
        request
    }

    /// A Socket.IO request: name, url, params, headers and auth as for HTTP;
    /// `settings.path` as the Engine.IO path, `eventListeners[].eventName` as listeners
    /// and `body` as one saved emit.
    fn socketio(&mut self, node: &Object, location: &str) -> Request {
        let mut request = Request::new_of_kind(&text(node.get("name")), RequestKind::Socketio);
        request.url = self.template(str_of(node.get("url")), location);
        request.params = self.rows(node.get("parameters"), location);
        request.headers = self.rows(node.get("headers"), location);
        request.auth = self.auth(node.get("authentication"), location);
        request.description = description(node);
        let listeners = node.get("eventListeners").and_then(Value::as_array);
        let listeners = (listeners.into_iter().flatten())
            .map(|l| str_of(l.get("eventName")))
            .filter(|e| !e.is_empty())
            .map(str::to_owned)
            .collect();
        let path = node.get("settings").and_then(|s| s.get("path"));
        let messages = node.get("body").and_then(Value::as_object);
        request.socketio = Some(SocketioSpec {
            path: str_of(path).to_owned(),
            listeners,
            messages: messages
                .map(|b| self.emit(b, location))
                .into_iter()
                .collect(),
            ..SocketioSpec::default()
        });
        request
    }

    /// `{eventName, ack, args: [{value, mode}]}` as a saved emit: `application/json` args
    /// as JSON, others (and invalid JSON, with a warning) as JSON strings.
    fn emit(&mut self, body: &Object, location: &str) -> SavedEmit {
        let event = str_of(body.get("eventName")).to_owned();
        let args = body.get("args").and_then(Value::as_array);
        let args: Vec<Value> = (args.into_iter().flatten())
            .map(|arg| {
                let value = text(arg.get("value"));
                if str_of(arg.get("mode")) != "application/json" {
                    return Value::String(value);
                }
                serde_json::from_str(&value).unwrap_or_else(|_| {
                    let message =
                        format!("{location}: Socket.IO argument is not valid JSON, kept as text");
                    self.imported.warnings.push(
                        Diagnostic::new("import.value_coerced", message).arg("location", location),
                    );
                    Value::String(value)
                })
            })
            .collect();
        SavedEmit {
            name: event.clone(),
            event,
            args: Value::Array(args).to_string(),
            ack: flag(body, "ack"),
        }
    }

    /// `{name, value, disabled}` rows (params, headers, form fields).
    fn rows(&mut self, rows: Option<&Value>, location: &str) -> Vec<KeyValue> {
        let Some(rows) = rows.and_then(Value::as_array) else {
            return Vec::new();
        };
        rows.iter()
            .filter_map(Value::as_object)
            .map(|row| KeyValue {
                key: self.template(str_of(row.get("name")), location),
                value: self.template(&text(row.get("value")), location),
                enabled: !flag(row, "disabled"),
                description: Some(str_of(row.get("description")))
                    .filter(|d| !d.is_empty())
                    .map(str::to_owned),
                extra: Extra::new(),
            })
            .collect()
    }

    fn body(&mut self, body: Option<&Value>, location: &str) -> Body {
        let Some(body) = body.and_then(Value::as_object) else {
            return Body::None;
        };
        let mime = str_of(body.get("mimeType"));
        let mime = mime.split(';').next().unwrap_or_default().trim();
        let mime = mime.to_ascii_lowercase();
        match mime.as_str() {
            "application/x-www-form-urlencoded" => {
                Body::form_urlencoded(self.rows(body.get("params"), location))
            }
            "multipart/form-data" => {
                let params = body.get("params").and_then(Value::as_array);
                let parts = params
                    .into_iter()
                    .flatten()
                    .filter_map(Value::as_object)
                    .map(|p| self.part(p, location))
                    .collect();
                Body::multipart(parts)
            }
            _ if body.contains_key("fileName") && !body.contains_key("text") => {
                Body::binary(str_of(body.get("fileName")))
            }
            _ if mime.contains("graphql") => {
                let text = str_of(body.get("text"));
                match serde_json::from_str::<Value>(text) {
                    Ok(Value::Object(doc)) => self.graphql(&doc, location),
                    _ => Body::raw(raw_lang(&mime), self.template(text, location)),
                }
            }
            _ => match body.get("text").and_then(Value::as_str) {
                Some(text) => Body::raw(raw_lang(&mime), self.template(text, location)),
                None => Body::None,
            },
        }
    }

    fn part(&mut self, p: &Object, location: &str) -> MultipartPart {
        let value = if str_of(p.get("type")) == "file" {
            let content_type = Some(str_of(p.get("contentType")))
                .filter(|c| !c.is_empty())
                .map(str::to_owned);
            PartValue::file(str_of(p.get("fileName")), content_type)
        } else {
            PartValue::text(self.template(&text(p.get("value")), location))
        };
        MultipartPart {
            enabled: !flag(p, "disabled"),
            ..MultipartPart::new(self.template(str_of(p.get("name")), location), value)
        }
    }

    fn auth(&mut self, auth: Option<&Value>, location: &str) -> Auth {
        let Some(auth) = auth.and_then(Value::as_object) else {
            return Auth::Inherit;
        };
        let kind = str_of(auth.get("type"));
        if kind.is_empty() {
            return Auth::Inherit;
        }
        if kind == "none" || flag(auth, "disabled") {
            return Auth::None;
        }
        let mut get = |key: &str| self.template(&text(auth.get(key)), location);
        let mapped = match kind {
            "basic" => Some(Auth::Basic(BasicAuth {
                username: get("username"),
                password: get("password"),
                extra: Extra::new(),
            })),
            "bearer" => {
                let prefix = get("prefix");
                Some(Auth::Bearer(BearerAuth {
                    token: get("token"),
                    prefix: (!prefix.is_empty()).then_some(prefix),
                    extra: Extra::new(),
                }))
            }
            "digest" => Some(Auth::Digest(DigestAuth {
                username: get("username"),
                password: get("password"),
                algorithm: None,
                qop: None,
                extra: Extra::new(),
            })),
            "apikey" => {
                let add_to = match str_of(auth.get("addTo")) {
                    "" | "header" => Some(AuthPlacement::Header),
                    "queryParams" => Some(AuthPlacement::Query),
                    _ => None,
                };
                add_to.map(|add_to| {
                    Auth::ApiKey(ApiKeyAuth {
                        key: get("key"),
                        value: get("value"),
                        add_to,
                        extra: Extra::new(),
                    })
                })
            }
            _ => None,
        };
        mapped.unwrap_or_else(|| {
            let message = format!("{location}: auth {kind} is not supported, set to none");
            self.warn("import.auth_unsupported", location, message, "kind", kind);
            Auth::None
        })
    }

    fn environment(&mut self, env: &Object, location: &str) {
        let variables = self.variables(env.get("data"), location);
        self.imported.environments.push(Environment {
            id: Id::new(),
            name: text(env.get("name")),
            color: None,
            variables,
            extra: Extra::new(),
        });
    }

    /// Environment `data`; nested objects become dotted keys (`db.host`).
    fn variables(&mut self, data: Option<&Value>, location: &str) -> Vec<Variable> {
        let mut out = Vec::new();
        if let Some(data) = data.and_then(Value::as_object) {
            self.flatten(data, "", location, &mut out);
        }
        out
    }

    fn flatten(&mut self, data: &Object, prefix: &str, location: &str, out: &mut Vec<Variable>) {
        for (key, value) in data {
            let key = format!("{prefix}{key}");
            if let Value::Object(nested) = value {
                self.flatten(nested, &format!("{key}."), location, out);
                continue;
            }
            if !prefix.is_empty() {
                let message = format!("{location}: nested variable flattened to {key}");
                self.warn("import.var_flattened", location, message, "key", &key);
            }
            out.push(Variable {
                value: self.template(&text(Some(value)), location),
                key,
                enabled: true,
                prompt: false,
                secret: false,
                description: None,
                extra: Extra::new(),
            });
        }
    }

    /// `{{ _.x }}` → `{{x}}`; `{% tag … %}` kept verbatim with one warning each.
    fn template(&mut self, s: &str, location: &str) -> String {
        let mut out = String::with_capacity(s.len());
        let mut rest = s;
        while let Some(start) = rest.find('{') {
            let (before, from) = rest.split_at(start);
            out.push_str(before);
            if let Some(inner) = from.strip_prefix("{{")
                && let Some(end) = inner.find("}}")
                && let Some(name) = inner[..end].trim().strip_prefix("_.")
            {
                out.push_str("{{");
                out.push_str(name.trim());
                out.push_str("}}");
                rest = &inner[end + 2..];
            } else if let Some(inner) = from.strip_prefix("{%")
                && let Some(end) = inner.find("%}")
            {
                let tag = inner[..end].split_whitespace().next().unwrap_or_default();
                let message = format!("{location}: Insomnia template tag {tag} kept as text");
                self.warn("import.template_tag", location, message, "tag", tag);
                let (kept, after) = from.split_at(end + 4);
                out.push_str(kept);
                rest = after;
            } else {
                out.push('{');
                rest = &from[1..];
            }
        }
        out.push_str(rest);
        out
    }
}

/// v4 resources grouped by `parentId`, in export order, plus what the tree build
/// has already visited.
#[derive(Default)]
struct V4<'a> {
    children: HashMap<&'a str, Vec<&'a Object>>,
    /// `_id`s placed as items.
    placed: HashSet<&'a str>,
    /// Resources visited as items (placed or skipped).
    handled: HashSet<*const Object>,
}

impl<'a> V4<'a> {
    fn of(&self, parent: &Object) -> Vec<&'a Object> {
        let id = str_of(parent.get("_id"));
        self.children.get(id).cloned().unwrap_or_default()
    }
}

/// Ids lying on a cycle of the `id → parentId` map.
fn cycle_members<'a>(parents: &HashMap<&'a str, &'a str>) -> HashSet<&'a str> {
    let mut members = HashSet::new();
    let mut done = HashSet::new();
    for &start in parents.keys() {
        // id → its index in `order`, the chain walked from `start`.
        let mut path: HashMap<&str, usize> = HashMap::new();
        let mut order = Vec::new();
        let mut current = start;
        while !done.contains(current) {
            if let Some(&at) = path.get(current) {
                members.extend(&order[at..]);
                break;
            }
            path.insert(current, order.len());
            order.push(current);
            match parents.get(current) {
                Some(&parent) => current = parent,
                None => break,
            }
        }
        done.extend(order);
    }
    members
}

/// Stable sort by a numeric sort key; nodes without one sort as 0.
fn sort<'a>(nodes: &mut [&'a Object], key: impl Fn(&'a Object) -> Option<&'a Value>) {
    let k = |n| key(n).and_then(Value::as_f64).unwrap_or(0.0);
    nodes.sort_by(|a, b| k(a).total_cmp(&k(b)));
}

fn meta<'a>(node: &'a Object, key: &str) -> Option<&'a Value> {
    node.get("meta").and_then(|m| m.get(key))
}

fn objects<'a>(list: Option<&'a Value>, location: &str) -> Result<Vec<&'a Object>, ImportError> {
    match list {
        None | Some(Value::Null) => Ok(Vec::new()),
        Some(Value::Array(list)) => Ok(list.iter().filter_map(Value::as_object).collect()),
        Some(_) => Err(ImportError::Invalid {
            location: location.into(),
            reason: "not an array".into(),
        }),
    }
}

/// Name for locations: `name`, else `fileName` (`api_spec`), else `_id`.
fn label(node: &Object) -> &str {
    ["name", "fileName", "_id"]
        .into_iter()
        .map(|k| str_of(node.get(k)))
        .find(|s| !s.is_empty())
        .unwrap_or_default()
}

/// v4 keeps `description` on the node, v5 under `meta`.
fn description(node: &Object) -> String {
    match str_of(node.get("description")) {
        "" => str_of(meta(node, "description")).to_owned(),
        d => d.to_owned(),
    }
}

fn raw_lang(mime: &str) -> RawLang {
    if mime.contains("json") || mime.contains("graphql") {
        RawLang::Json
    } else if mime.contains("xml") {
        RawLang::Xml
    } else if mime.contains("html") {
        RawLang::Html
    } else if mime.contains("javascript") {
        RawLang::Javascript
    } else {
        RawLang::Text
    }
}

fn flag(object: &Object, key: &str) -> bool {
    object.get(key).and_then(Value::as_bool).unwrap_or(false)
}

fn str_of(value: Option<&Value>) -> &str {
    value.and_then(Value::as_str).unwrap_or_default()
}

/// Scalars as text: `null`/missing → empty, numbers/bools/arrays as JSON.
fn text(value: Option<&Value>) -> String {
    match value {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(v) => v.to_string(),
    }
}
