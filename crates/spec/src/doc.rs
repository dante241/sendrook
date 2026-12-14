//! Docs preview of a spec.

use sendrook_import::openapi::{Resolver, operation_key, operations, resolve};
use sendrook_model::{DocBody, DocOperation, DocParam, DocResponse, DocServer, DocTag, SpecDoc};
use serde_json::Value;

use crate::SpecError;
use crate::map::LineMap;

/// Docs preview of `text`: operations grouped by their first tag, in the order of the
/// spec's `tags`, then unknown tags in encounter order, then untagged ones (`name ""`).
pub fn doc(text: &str) -> Result<SpecDoc, SpecError> {
    let (root, _) = crate::parse(text)?;
    let lines = LineMap::new(text);
    let mut resolver = Resolver::new(&root);
    let info = root.get("info");

    let declared = root.get("tags").and_then(Value::as_array);
    let mut tags: Vec<DocTag> = declared
        .into_iter()
        .flatten()
        .map(|t| DocTag {
            name: str_of(t.get("name")).to_owned(),
            description: str_of(t.get("description")).to_owned(),
            operations: vec![],
        })
        .collect();
    let mut untagged = vec![];
    for o in operations(&root) {
        let item = deref(
            &root,
            root.pointer(parent(&o.pointer)).unwrap_or(&Value::Null),
        );
        let operation = DocOperation {
            key: operation_key(o.method, &o.path),
            method: o.method.to_ascii_uppercase(),
            path: o.path.clone(),
            summary: str_of(o.op.get("summary")).to_owned(),
            description: str_of(o.op.get("description")).to_owned(),
            operation_id: str_of(o.op.get("operationId")).to_owned(),
            deprecated: o.op.get("deprecated").and_then(Value::as_bool) == Some(true),
            line: lines.position(&o.pointer).line,
            params: resolver
                .parameters(item, o.op)
                .into_iter()
                .map(|p| DocParam {
                    name: str_of(p.get("name")).to_owned(),
                    location: str_of(p.get("in")).to_owned(),
                    required: p.get("required").and_then(Value::as_bool) == Some(true),
                    schema: p.get("schema").map(label).unwrap_or_default(),
                    description: str_of(p.get("description")).to_owned(),
                })
                .collect(),
            body: o.op.get("requestBody").and_then(|b| {
                let (media, example) = content(&root, &mut resolver, deref(&root, b))?;
                Some(DocBody { media, example })
            }),
            responses: o
                .op
                .get("responses")
                .and_then(Value::as_object)
                .into_iter()
                .flatten()
                .map(|(status, r)| {
                    let r = deref(&root, r);
                    let (media, example) = content(&root, &mut resolver, r).unwrap_or_default();
                    DocResponse {
                        status: status.clone(),
                        description: str_of(r.get("description")).to_owned(),
                        media,
                        example,
                    }
                })
                .collect(),
        };
        let first =
            o.op.get("tags")
                .and_then(Value::as_array)
                .and_then(|t| t.first())
                .and_then(Value::as_str);
        match first {
            Some(name) => match tags.iter_mut().find(|t| t.name == name) {
                Some(tag) => tag.operations.push(operation),
                None => tags.push(DocTag {
                    name: name.to_owned(),
                    description: String::new(),
                    operations: vec![operation],
                }),
            },
            None => untagged.push(operation),
        }
    }
    tags.retain(|t| !t.operations.is_empty());
    if !untagged.is_empty() {
        tags.push(DocTag {
            name: String::new(),
            description: String::new(),
            operations: untagged,
        });
    }

    Ok(SpecDoc {
        title: str_of(info.and_then(|i| i.get("title"))).to_owned(),
        version: str_of(info.and_then(|i| i.get("version"))).to_owned(),
        description: str_of(info.and_then(|i| i.get("description"))).to_owned(),
        servers: root
            .get("servers")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .map(|s| DocServer {
                url: str_of(s.get("url")).to_owned(),
                description: str_of(s.get("description")).to_owned(),
            })
            .collect(),
        tags,
    })
}

/// The first media type of an object with `content` and its example as pretty JSON.
fn content<'a>(
    root: &'a Value,
    resolver: &mut Resolver<'a>,
    holder: &'a Value,
) -> Option<(String, String)> {
    let (media, object) = holder.get("content")?.as_object()?.iter().next()?;
    let example = resolver
        .example(deref(root, object))
        .and_then(|v| serde_json::to_string_pretty(&v).ok())
        .unwrap_or_default();
    Some((media.clone(), example))
}

/// Type label of a schema: its component name for a `$ref`, `array<item>` for an array.
fn label(schema: &Value) -> String {
    if let Some(reference) = schema.get("$ref").and_then(Value::as_str) {
        return reference.rsplit('/').next().unwrap_or(reference).to_owned();
    }
    let ty = match schema.get("type") {
        Some(Value::String(t)) => t.as_str(),
        // OpenAPI 3.1 `type: [string, "null"]`.
        Some(Value::Array(types)) => types
            .iter()
            .filter_map(Value::as_str)
            .find(|t| *t != "null")
            .unwrap_or_default(),
        _ if schema.get("properties").is_some() => "object",
        _ => "",
    };
    match (ty, schema.get("items")) {
        ("array", Some(items)) => format!("array<{}>", label(items)),
        _ => ty.to_owned(),
    }
}

/// `value`, or the node its `$ref` points at (unchanged when the reference is broken).
fn deref<'a>(root: &'a Value, value: &'a Value) -> &'a Value {
    match value.get("$ref").and_then(Value::as_str) {
        Some(reference) => resolve(root, reference).unwrap_or(value),
        None => value,
    }
}

/// `pointer` without its last segment.
fn parent(pointer: &str) -> &str {
    pointer.rsplit_once('/').map_or("", |(p, _)| p)
}

fn str_of(value: Option<&Value>) -> &str {
    value.and_then(Value::as_str).unwrap_or_default()
}

#[cfg(test)]
mod tests;
