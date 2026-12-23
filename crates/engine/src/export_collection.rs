//! Collections and folders exported in foreign formats.

use std::fs;
use std::path::{Path, PathBuf};

use sendrook_import::export::postman::{self, ExampleIn};
use sendrook_import::export::{har, openapi};
use sendrook_model::{
    Collection, Diagnostic, Example, ExportFormat, ExportSaved, Exported, Folder, Id, Item,
    KeyValue,
};
use sendrook_workspace::MANIFEST;
use serde_json::Value;

use crate::examples::body_file;
use crate::{Engine, EngineError, Session, sensitive};

/// Example bodies larger than this are left out of an export.
const EXAMPLE_BODY_LIMIT: u64 = 1024 * 1024;
const MASK: &str = "***";

impl Engine {
    /// The collection or folder `id` rendered in `format`.
    pub async fn export_items(
        &self,
        id: Id,
        format: ExportFormat,
    ) -> Result<Exported, EngineError> {
        let (root, collection, examples) = {
            let s = self.session().await?;
            let collection = container(&s.workspace.collections, id, format)?;
            let mut requests = Vec::new();
            request_ids(&collection.items, &mut requests);
            let mut examples: Vec<Example> = s
                .workspace
                .examples
                .values()
                .filter(|e| requests.contains(&e.request_id))
                .cloned()
                .collect();
            examples.sort_by(|a, b| a.name.cmp(&b.name).then(a.id.cmp(&b.id)));
            (s.root.clone(), collection, examples)
        };
        self.blocking(move || render(&root, collection, &examples, format))
            .await
    }

    /// [`Engine::export_items`] written to `path`.
    pub async fn export_items_to(
        &self,
        id: Id,
        format: ExportFormat,
        path: PathBuf,
    ) -> Result<ExportSaved, EngineError> {
        let exported = self.export_items(id, format).await?;
        self.blocking(move || {
            let write_err = || EngineError::ExportWrite {
                path: path.display().to_string(),
            };
            sendrook_workspace::write_atomic(&path, exported.text.as_bytes())
                .map_err(|_| write_err())?;
            let path = dunce::canonicalize(&path).map_err(|_| write_err())?;
            Ok(ExportSaved {
                path: path.display().to_string(),
                bytes: exported.text.len() as u64,
                warnings: exported.warnings,
            })
        })
        .await?
    }

    /// The item `path` holds: a `*.req.yaml` file → its request (as
    /// [`Engine::open_request_file`]); a directory with `_collection.yaml` or
    /// `_folder.yaml` → that collection or folder.
    pub fn open_item_path(&self, path: &Path) -> Result<Id, EngineError> {
        let not_an_item = || EngineError::ExportNotAnItem {
            path: path.display().to_string(),
        };
        if path.is_file() && path.to_string_lossy().ends_with(".req.yaml") {
            return self.open_request_file(path);
        }
        let dir = dunce::canonicalize(path).map_err(|_| not_an_item())?;
        let meta = ["_collection.yaml", "_folder.yaml"]
            .into_iter()
            .map(|m| dir.join(m))
            .find(|m| m.is_file())
            .ok_or_else(not_an_item)?;
        let root = dir
            .ancestors()
            .find(|d| d.join(MANIFEST).is_file())
            .ok_or_else(not_an_item)?;
        let opened = sendrook_workspace::open(root)?;
        let mut ids = Vec::new();
        for c in &opened.workspace.collections {
            ids.push(c.id);
            container_ids(&c.items, &mut ids);
        }
        let id =
            ids.into_iter()
                .find(|&id| {
                    opened.file_index.path(id).is_some_and(|rel| {
                        dunce::canonicalize(root.join(rel)).is_ok_and(|p| p == meta)
                    })
                })
                .ok_or_else(not_an_item)?;
        self.set_session(
            &mut *self.session_slot_sync()?,
            Session::new(root.to_path_buf(), opened, None),
        );
        Ok(id)
    }
}

/// A clone of collection or folder `id`; a folder becomes a collection of the same name.
/// For HAR and OpenAPI that collection also carries what the folder inherits (headers,
/// auth, variables); Postman gets the folder's own fields only.
fn container(
    collections: &[Collection],
    id: Id,
    format: ExportFormat,
) -> Result<Collection, EngineError> {
    if let Some(c) = collections.iter().find(|c| c.id == id) {
        return Ok(c.clone());
    }
    for c in collections {
        let mut chain = Vec::new();
        if let Some(found) = folder_chain(&c.items, id, &mut chain) {
            let folder = found?;
            return Ok(match format {
                ExportFormat::Postman => folder_collection(folder),
                ExportFormat::Har | ExportFormat::Openapi3 => folded(c, folder, &chain),
            });
        }
    }
    Err(EngineError::NotFound(id))
}

/// Folder `id` under `items`, with `chain` holding the folders from the top down to it;
/// an error when `id` is a request.
fn folder_chain<'a>(
    items: &'a [Item],
    id: Id,
    chain: &mut Vec<&'a Folder>,
) -> Option<Result<&'a Folder, EngineError>> {
    for item in items {
        match item {
            Item::Folder(f) => {
                chain.push(f);
                if f.id == id {
                    return Some(Ok(f));
                }
                if let Some(found) = folder_chain(&f.items, id, chain) {
                    return Some(found);
                }
                chain.pop();
            }
            Item::Request(r) if r.id == id => return Some(Err(EngineError::ExportNotAContainer)),
            Item::Request(_) => {}
        }
    }
    None
}

fn folder_collection(f: &Folder) -> Collection {
    Collection {
        id: f.id,
        name: f.name.clone(),
        auth: f.auth.clone(),
        settings: f.settings.clone(),
        description: f.description.clone(),
        variables: f.variables.clone(),
        headers: f.headers.clone(),
        items: f.items.clone(),
        extra: f.extra.clone(),
        scripts: Default::default(),
    }
}

/// `folder` (the last of `chain`) as a collection with headers of `collection` → `chain`
/// (outer first), the nearest auth that is not `Inherit`, and the variables of
/// `collection` → `chain` (an inner variable replaces an outer one of the same key).
fn folded(collection: &Collection, folder: &Folder, chain: &[&Folder]) -> Collection {
    let mut out = folder_collection(folder);
    out.headers = collection
        .headers
        .iter()
        .chain(chain.iter().flat_map(|f| &f.headers))
        .cloned()
        .collect();
    out.auth = chain
        .iter()
        .rev()
        .map(|f| &f.auth)
        .chain([&collection.auth])
        .find(|a| !a.is_inherit())
        .cloned()
        .unwrap_or_default();
    let mut variables = collection.variables.clone();
    for v in chain.iter().flat_map(|f| &f.variables) {
        match variables.iter_mut().find(|x| x.key == v.key) {
            Some(outer) => *outer = v.clone(),
            None => variables.push(v.clone()),
        }
    }
    out.variables = variables;
    out
}

fn request_ids(items: &[Item], out: &mut Vec<Id>) {
    for item in items {
        match item {
            Item::Folder(f) => request_ids(&f.items, out),
            Item::Request(r) => out.push(r.id),
        }
    }
}

fn container_ids(items: &[Item], out: &mut Vec<Id>) {
    for item in items {
        if let Item::Folder(f) = item {
            out.push(f.id);
            container_ids(&f.items, out);
        }
    }
}

/// `collection` with its sensitive literals masked and `examples` read from under
/// `root`, in `format`. Does file IO. Collection and folder headers are masked for
/// HAR and OpenAPI only: Postman v2.1 has no place for them, its exporter leaves
/// them out.
fn render(
    root: &Path,
    mut collection: Collection,
    examples: &[Example],
    format: ExportFormat,
) -> Exported {
    let mut warnings = Vec::new();
    let mut locations = Vec::new();
    let location = collection.name.clone();
    let node_headers = format != ExportFormat::Postman;
    if node_headers {
        mask_rows(&mut collection.headers, &location, &mut warnings);
    }
    mask_items(
        &mut collection.items,
        &location,
        node_headers,
        &mut warnings,
        &mut locations,
    );

    let mut examples = examples.to_vec();
    let bodies: Vec<Option<String>> = examples
        .iter_mut()
        .map(|e| {
            let request = locations
                .iter()
                .find(|(id, _)| *id == e.request_id)
                .map_or("", |(_, l)| l.as_str());
            let location = format!("{request} / {}", e.name);
            mask_example(e, &location, &mut warnings);
            example_body(root, e, &location, &mut warnings)
        })
        .collect();
    let examples: Vec<ExampleIn<'_>> = examples
        .iter()
        .zip(&bodies)
        .map(|(example, body)| ExampleIn {
            example,
            body: body.as_deref(),
        })
        .collect();

    let mut exported = match format {
        ExportFormat::Postman => postman::export(&collection, &examples),
        ExportFormat::Har => har::export(&collection, &examples),
        ExportFormat::Openapi3 => openapi::export(&collection, &examples),
    };
    warnings.append(&mut exported.warnings);
    exported.warnings = warnings;
    exported
}

/// Masks the sensitive response headers of `e` and the sensitive headers and
/// query parameters of the request it was saved from (`extra.originalRequest`).
fn mask_example(e: &mut Example, location: &str, warnings: &mut Vec<Diagnostic>) {
    for (key, value) in &mut e.response.headers {
        if is_sensitive(&sensitive::HEADERS, key) {
            mask_value(
                value,
                &format!("{location}.response.header.{key}"),
                warnings,
            );
        }
    }
    let Some(Value::Object(original)) = e.extra.get_mut("originalRequest") else {
        return;
    };
    let location = format!("{location}.originalRequest");
    if let Some(Value::Array(headers)) = original.get_mut("header") {
        mask_json_rows(
            headers,
            &sensitive::HEADERS,
            &format!("{location}.header"),
            warnings,
        );
    }
    match original.get_mut("url") {
        Some(Value::String(raw)) => mask_raw_query(raw, &location, warnings),
        Some(Value::Object(url)) => {
            if let Some(Value::Array(query)) = url.get_mut("query") {
                mask_json_rows(
                    query,
                    &sensitive::QUERY,
                    &format!("{location}.query"),
                    warnings,
                );
            }
            if let Some(Value::String(raw)) = url.get_mut("raw") {
                mask_raw_query(raw, &location, warnings);
            }
        }
        _ => {}
    }
}

/// Postman `[{key, value}]` rows whose key is in `names`, masked.
fn mask_json_rows(
    rows: &mut [Value],
    names: &[&str],
    location: &str,
    warnings: &mut Vec<Diagnostic>,
) {
    for row in rows.iter_mut().filter_map(Value::as_object_mut) {
        let key = row
            .get("key")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        if let (true, Some(Value::String(value))) =
            (is_sensitive(names, &key), row.get_mut("value"))
        {
            mask_value(value, &format!("{location}.{key}"), warnings);
        }
    }
}

/// The sensitive query parameters of a raw URL, masked.
fn mask_raw_query(raw: &mut String, location: &str, warnings: &mut Vec<Diagnostic>) {
    let Some((base, query)) = raw.split_once('?') else {
        return;
    };
    let pairs: Vec<String> = query
        .split('&')
        .map(|pair| match pair.split_once('=') {
            Some((key, value)) if is_sensitive(&sensitive::QUERY, key) => {
                let mut value = value.to_owned();
                mask_value(&mut value, &format!("{location}.query.{key}"), warnings);
                format!("{key}={value}")
            }
            _ => pair.to_owned(),
        })
        .collect();
    *raw = format!("{base}?{}", pairs.join("&"));
}

fn is_sensitive(names: &[&str], key: &str) -> bool {
    names.iter().any(|name| name.eq_ignore_ascii_case(key))
}

/// Masks the headers and query parameters of every request under `items` (and the
/// headers of every folder when `node_headers`); records each request's location.
fn mask_items(
    items: &mut [Item],
    parent: &str,
    node_headers: bool,
    warnings: &mut Vec<Diagnostic>,
    locations: &mut Vec<(Id, String)>,
) {
    for item in items {
        match item {
            Item::Folder(f) => {
                let location = format!("{parent} / {}", f.name);
                if node_headers {
                    mask_rows(&mut f.headers, &location, warnings);
                }
                mask_items(&mut f.items, &location, node_headers, warnings, locations);
            }
            Item::Request(r) => {
                let location = format!("{parent} / {}", r.name);
                mask_rows(&mut r.headers, &location, warnings);
                mask_query(&mut r.params, &location, warnings);
                locations.push((r.id, location));
            }
        }
    }
}

fn mask_rows(headers: &mut [KeyValue], location: &str, warnings: &mut Vec<Diagnostic>) {
    for h in headers {
        if is_sensitive(&sensitive::HEADERS, &h.key) {
            mask_value(
                &mut h.value,
                &format!("{location}.header.{}", h.key),
                warnings,
            );
        }
    }
}

fn mask_query(params: &mut [KeyValue], location: &str, warnings: &mut Vec<Diagnostic>) {
    for p in params {
        if is_sensitive(&sensitive::QUERY, &p.key) {
            mask_value(
                &mut p.value,
                &format!("{location}.query.{}", p.key),
                warnings,
            );
        }
    }
}

/// `value` as `***` unless it is empty, already masked or holds a `{{variable}}`.
fn mask_value(value: &mut String, location: &str, warnings: &mut Vec<Diagnostic>) {
    if value.is_empty() || value.contains(MASK) || value.contains("{{") {
        return;
    }
    *value = MASK.into();
    warnings.push(
        Diagnostic::new(
            "export.credential_masked",
            format!("{location}: literal credential written as ***"),
        )
        .arg("location", location),
    );
}

/// The body text of `e`; `None` (with a warning) when missing, unreadable or over
/// the limit.
fn example_body(
    root: &Path,
    e: &Example,
    location: &str,
    warnings: &mut Vec<Diagnostic>,
) -> Option<String> {
    let read = body_file(root, e)
        .map_err(|e| e.to_string())
        .and_then(|path| {
            let len = fs::metadata(&path).map_err(|e| e.to_string())?.len();
            if len > EXAMPLE_BODY_LIMIT {
                return Err(format!("over {EXAMPLE_BODY_LIMIT} bytes"));
            }
            fs::read(&path).map_err(|e| e.to_string())
        });
    match read {
        Ok(bytes) => Some(String::from_utf8_lossy(&bytes).into_owned()),
        Err(why) => {
            warnings.push(
                Diagnostic::new(
                    "export.example_body_skipped",
                    format!("{location}: example body left out ({why})"),
                )
                .arg("location", location),
            );
            None
        }
    }
}
