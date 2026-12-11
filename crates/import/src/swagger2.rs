//! Swagger 2.0 documents (JSON or YAML).
//!
//! The document is rewritten as the equivalent OpenAPI 3.0 document and imported by
//! [`openapi::from_value`]: `schemes[0]` (default `https`), `host` and `basePath`
//! become `servers[0]`; root `consumes`/`produces` are the operations' defaults;
//! `in: body` and `in: formData` parameters become `requestBody`; inline parameter
//! types become `schema`; `responses.*.schema`/`examples` become `content`;
//! `definitions` and `securityDefinitions` move under `components`. A `type: file`
//! form field becomes a multipart file part with no file chosen
//! (`import.swagger_form_file`).

use sendrook_model::{Body, Diagnostic, Item, PartValue};
use serde_json::{Map, Value, json};

use crate::openapi::{self, colon_params};
use crate::{ImportError, Imported};

const METHODS: [&str; 7] = ["get", "put", "post", "delete", "options", "head", "patch"];
const JSON: &str = "application/json";
const FORM: &str = "application/x-www-form-urlencoded";
const MULTIPART: &str = "multipart/form-data";
/// Inline parameter keys that describe the value and move into `schema`.
const SCHEMA_KEYS: [&str; 16] = [
    "type",
    "format",
    "items",
    "enum",
    "default",
    "maximum",
    "exclusiveMaximum",
    "minimum",
    "exclusiveMinimum",
    "maxLength",
    "minLength",
    "pattern",
    "maxItems",
    "minItems",
    "uniqueItems",
    "multipleOf",
];

/// `bytes` as a Swagger 2.0 document (JSON or YAML).
pub fn parse(bytes: &[u8]) -> Result<Imported, ImportError> {
    let root = openapi::decode(bytes)?;
    let doc = root.as_object().ok_or_else(|| ImportError::Invalid {
        location: String::new(),
        reason: "not a JSON object".into(),
    })?;
    let version = doc.get("swagger").map(text).ok_or(ImportError::Invalid {
        location: "swagger".into(),
        reason: "missing Swagger version".into(),
    })?;
    if !version.starts_with("2.") {
        return Err(ImportError::UnsupportedVersion {
            format: "swagger".into(),
            version,
        });
    }
    let (converted, file_fields) = convert(doc);
    let mut imported = openapi::from_value(&converted)?;
    attach_file_fields(&mut imported, &file_fields);
    Ok(imported)
}

/// A `type: file` form field of the operation `METHOD path`.
struct FileField {
    method: String,
    path: String,
    name: String,
}

/// The OpenAPI 3.0 document for `doc`, with the file form fields it declares.
fn convert(doc: &Map<String, Value>) -> (Value, Vec<FileField>) {
    let mut out = Map::new();
    out.insert("openapi".into(), json!("3.0.3"));
    for key in ["info", "tags", "security", "externalDocs"] {
        if let Some(v) = doc.get(key) {
            out.insert(key.into(), v.clone());
        }
    }
    if let Some(host) = doc.get("host").and_then(Value::as_str) {
        let scheme = doc
            .get("schemes")
            .and_then(Value::as_array)
            .and_then(|s| s.first())
            .and_then(Value::as_str)
            .unwrap_or("https");
        let base = str_of(doc.get("basePath"));
        out.insert(
            "servers".into(),
            json!([{ "url": format!("{scheme}://{host}{base}") }]),
        );
    }

    let mut components = Map::new();
    if let Some(defs) = doc.get("definitions") {
        components.insert("schemas".into(), defs.clone());
    }
    if let Some(Value::Object(defs)) = doc.get("securityDefinitions") {
        let schemes = defs
            .iter()
            .map(|(name, def)| (name.clone(), security_scheme(def)))
            .collect();
        components.insert("securitySchemes".into(), Value::Object(schemes));
    }
    if !components.is_empty() {
        out.insert("components".into(), Value::Object(components));
    }

    let defaults = Defaults {
        root: doc,
        consumes: media_list(doc.get("consumes")),
        produces: media_list(doc.get("produces")),
    };
    let mut files = vec![];
    let mut paths = Map::new();
    if let Some(Value::Object(items)) = doc.get("paths") {
        for (path, item) in items {
            let item = defaults.resolve(item);
            let Some(item) = item.as_object() else {
                continue;
            };
            let shared = item.get("parameters");
            let mut converted = Map::new();
            for method in METHODS {
                if let Some(Value::Object(op)) = item.get(method) {
                    let (op, fields) = defaults.operation(op, shared);
                    files.extend(fields.into_iter().map(|name| FileField {
                        method: method.to_ascii_uppercase(),
                        path: path.clone(),
                        name,
                    }));
                    converted.insert(method.into(), op);
                }
            }
            paths.insert(path.clone(), Value::Object(converted));
        }
    }
    out.insert("paths".into(), Value::Object(paths));

    let mut out = Value::Object(out);
    rewrite_refs(&mut out);
    (out, files)
}

struct Defaults<'a> {
    root: &'a Map<String, Value>,
    consumes: Vec<String>,
    produces: Vec<String>,
}

impl Defaults<'_> {
    /// `value`, or the root `parameters`/`responses` entry its local `$ref` names.
    fn resolve<'v>(&'v self, value: &'v Value) -> &'v Value {
        let Some(target) = value.get("$ref").and_then(Value::as_str) else {
            return value;
        };
        let mut segments = target.strip_prefix("#/").unwrap_or_default().split('/');
        match (segments.next(), segments.next(), segments.next()) {
            (Some(section @ ("parameters" | "responses")), Some(name), None) => {
                let name = name.replace("~1", "/").replace("~0", "~");
                self.root
                    .get(section)
                    .and_then(|s| s.get(&name))
                    .unwrap_or(value)
            }
            _ => value,
        }
    }

    /// The OpenAPI operation for `op` (path-level `shared` parameters merged in) and
    /// the names of its file form fields.
    fn operation(&self, op: &Map<String, Value>, shared: Option<&Value>) -> (Value, Vec<String>) {
        let mut out = Map::new();
        for (key, v) in op {
            if !matches!(
                key.as_str(),
                "parameters" | "responses" | "consumes" | "produces" | "schemes"
            ) {
                out.insert(key.clone(), v.clone());
            }
        }
        let consumes = media_list(op.get("consumes"));
        let consumes = if consumes.is_empty() {
            &self.consumes
        } else {
            &consumes
        };
        let produces = media_list(op.get("produces"));
        let produces = if produces.is_empty() {
            &self.produces
        } else {
            &produces
        };

        let mut params: Vec<&Value> = vec![];
        for p in [shared, op.get("parameters")]
            .into_iter()
            .flatten()
            .filter_map(Value::as_array)
            .flatten()
        {
            let p = self.resolve(p);
            let same = |q: &&Value| q.get("name") == p.get("name") && q.get("in") == p.get("in");
            match params.iter().position(same) {
                Some(i) => params[i] = p,
                None => params.push(p),
            }
        }

        let mut parameters = vec![];
        let mut form = vec![];
        let mut body = None;
        for p in params {
            match str_of(p.get("in")) {
                "body" => body = Some(p),
                "formData" => form.push(p),
                _ => parameters.push(parameter(p)),
            }
        }
        if !parameters.is_empty() {
            out.insert("parameters".into(), Value::Array(parameters));
        }
        let mut files = vec![];
        if let Some(body) = body {
            let schema = body.get("schema").cloned().unwrap_or_else(|| json!({}));
            let media = if consumes.is_empty() {
                vec![JSON.to_owned()]
            } else {
                consumes.clone()
            };
            let content = media
                .into_iter()
                .map(|m| (m, json!({ "schema": schema })))
                .collect();
            out.insert("requestBody".into(), request_body(body, content));
        } else if !form.is_empty() {
            let mut properties = Map::new();
            let mut required = vec![];
            for p in &form {
                let name = str_of(p.get("name")).to_owned();
                let mut schema = inline_schema(p);
                if str_of(p.get("type")) == "file" {
                    schema = json!({ "type": "string", "format": "binary" });
                    files.push(name.clone());
                }
                if p.get("required").and_then(Value::as_bool) == Some(true) {
                    required.push(json!(name));
                }
                properties.insert(name, schema);
            }
            let multipart = !files.is_empty()
                || consumes
                    .iter()
                    .find(|m| *m == FORM || *m == MULTIPART)
                    .is_some_and(|m| m == MULTIPART);
            let mut schema = json!({ "type": "object", "properties": properties });
            if !required.is_empty() {
                schema["required"] = Value::Array(required);
            }
            let media = if multipart { MULTIPART } else { FORM };
            let mut content = Map::new();
            content.insert(media.into(), json!({ "schema": schema }));
            out.insert("requestBody".into(), json!({ "content": content }));
        }

        let mut responses = Map::new();
        if let Some(Value::Object(rs)) = op.get("responses") {
            for (status, r) in rs {
                responses.insert(status.clone(), response(self.resolve(r), produces));
            }
        }
        out.insert("responses".into(), Value::Object(responses));
        (Value::Object(out), files)
    }
}

/// An OpenAPI `requestBody` for the `in: body` parameter `body`.
fn request_body(body: &Value, content: Map<String, Value>) -> Value {
    let mut out = Map::new();
    for key in ["description", "required"] {
        if let Some(v) = body.get(key) {
            out.insert(key.into(), v.clone());
        }
    }
    out.insert("content".into(), Value::Object(content));
    Value::Object(out)
}

/// A query/path/header parameter with its inline type moved into `schema`.
fn parameter(p: &Value) -> Value {
    let Some(fields) = p.as_object() else {
        return p.clone();
    };
    let mut out: Map<String, Value> = fields
        .iter()
        .filter(|(k, _)| !SCHEMA_KEYS.contains(&k.as_str()) && *k != "collectionFormat")
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    out.insert("schema".into(), inline_schema(p));
    Value::Object(out)
}

/// The schema keys of an inline (non-body) parameter or header.
fn inline_schema(p: &Value) -> Value {
    let schema: Map<String, Value> = SCHEMA_KEYS
        .iter()
        .filter_map(|k| Some(((*k).to_owned(), p.get(*k)?.clone())))
        .collect();
    Value::Object(schema)
}

/// An OpenAPI response: `schema` under each `produces` media type, `examples.<mime>`
/// as that media type's `example`.
fn response(r: &Value, produces: &[String]) -> Value {
    let mut out = Map::new();
    out.insert(
        "description".into(),
        r.get("description").cloned().unwrap_or_else(|| json!("")),
    );
    if let Some(Value::Object(headers)) = r.get("headers") {
        let headers = headers
            .iter()
            .map(|(name, h)| {
                let mut header = Map::new();
                if let Some(d) = h.get("description") {
                    header.insert("description".into(), d.clone());
                }
                header.insert("schema".into(), inline_schema(h));
                (name.clone(), Value::Object(header))
            })
            .collect();
        out.insert("headers".into(), Value::Object(headers));
    }
    let mut content = Map::new();
    if let Some(schema) = r.get("schema") {
        let media: Vec<&str> = if produces.is_empty() {
            vec![JSON]
        } else {
            produces.iter().map(String::as_str).collect()
        };
        for m in media {
            content.insert(m.into(), json!({ "schema": schema }));
        }
    }
    if let Some(Value::Object(examples)) = r.get("examples") {
        for (m, example) in examples {
            let entry = content.entry(m.clone()).or_insert_with(|| json!({}));
            entry["example"] = example.clone();
        }
    }
    if !content.is_empty() {
        out.insert("content".into(), Value::Object(content));
    }
    Value::Object(out)
}

/// The OpenAPI security scheme for a Swagger `securityDefinitions` entry.
fn security_scheme(def: &Value) -> Value {
    match str_of(def.get("type")) {
        "basic" => {
            let mut out = json!({ "type": "http", "scheme": "basic" });
            if let Some(d) = def.get("description") {
                out["description"] = d.clone();
            }
            out
        }
        "oauth2" => {
            let flow = match str_of(def.get("flow")) {
                "implicit" => "implicit",
                "password" => "password",
                "application" => "clientCredentials",
                _ => "authorizationCode",
            };
            let mut spec = Map::new();
            for key in ["authorizationUrl", "tokenUrl", "scopes"] {
                if let Some(v) = def.get(key) {
                    spec.insert(key.into(), v.clone());
                }
            }
            json!({ "type": "oauth2", "flows": { flow: spec } })
        }
        _ => def.clone(),
    }
}

/// Every `#/definitions/X` reference as `#/components/schemas/X`.
fn rewrite_refs(value: &mut Value) {
    match value {
        Value::Object(map) => {
            for (key, v) in map.iter_mut() {
                match v {
                    Value::String(s) if key == "$ref" => {
                        if let Some(name) = s.strip_prefix("#/definitions/") {
                            *s = format!("#/components/schemas/{name}");
                        }
                    }
                    _ => rewrite_refs(v),
                }
            }
        }
        Value::Array(items) => items.iter_mut().for_each(rewrite_refs),
        _ => {}
    }
}

/// Turns the text part of each file form field into a file part with no file
/// chosen, and reports it.
fn attach_file_fields(imported: &mut Imported, fields: &[FileField]) {
    for field in fields {
        let url = format!("{{{{baseUrl}}}}{}", colon_params(&field.path));
        let location = format!("{} {}", field.method, field.path);
        let part = imported
            .collections
            .iter_mut()
            .find_map(|c| request_parts(&mut c.items, &field.method, &url))
            .and_then(|parts| parts.iter_mut().find(|p| p.name == field.name));
        if let Some(part) = part {
            part.value = PartValue::file("", None);
        }
        imported.warnings.push(
            Diagnostic::new(
                "import.swagger_form_file",
                format!(
                    "{location}: file form field {} has no file attached",
                    field.name
                ),
            )
            .arg("location", location),
        );
    }
}

/// The multipart parts of the request `method url` among `items`.
fn request_parts<'a>(
    items: &'a mut [Item],
    method: &str,
    url: &str,
) -> Option<&'a mut Vec<sendrook_model::MultipartPart>> {
    items.iter_mut().find_map(|item| match item {
        Item::Folder(f) => request_parts(&mut f.items, method, url),
        Item::Request(r) if r.method == method && r.url == url => match &mut r.body {
            Body::Multipart { parts, .. } => Some(parts),
            _ => None,
        },
        Item::Request(_) => None,
    })
}

fn media_list(value: Option<&Value>) -> Vec<String> {
    value
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect()
}

fn text(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

fn str_of(value: Option<&Value>) -> &str {
    value.and_then(Value::as_str).unwrap_or_default()
}
