//! Collections and folders exported in foreign formats.

use std::fs;
use std::path::{Path, PathBuf};

use sendrook_import::export::postman::{self, ExampleIn};
use sendrook_model::{
    Collection, Diagnostic, Example, ExportFormat, ExportSaved, Exported, Id, Item, KeyValue,
};
use sendrook_workspace::MANIFEST;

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
            let collection = container(&s.workspace.collections, id)?;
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
            let path = path.canonicalize().map_err(|_| write_err())?;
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
        let dir = path.canonicalize().map_err(|_| not_an_item())?;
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
        let id = ids
            .into_iter()
            .find(|&id| {
                opened
                    .file_index
                    .path(id)
                    .is_some_and(|rel| root.join(rel).canonicalize().is_ok_and(|p| p == meta))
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
fn container(collections: &[Collection], id: Id) -> Result<Collection, EngineError> {
    if let Some(c) = collections.iter().find(|c| c.id == id) {
        return Ok(c.clone());
    }
    collections
        .iter()
        .find_map(|c| container_in(&c.items, id))
        .unwrap_or(Err(EngineError::NotFound(id)))
}

fn container_in(items: &[Item], id: Id) -> Option<Result<Collection, EngineError>> {
    items.iter().find_map(|item| match item {
        Item::Folder(f) if f.id == id => Some(Ok(Collection {
            id: f.id,
            name: f.name.clone(),
            auth: f.auth.clone(),
            settings: f.settings.clone(),
            description: f.description.clone(),
            variables: f.variables.clone(),
            headers: f.headers.clone(),
            items: f.items.clone(),
            extra: f.extra.clone(),
        })),
        Item::Folder(f) => container_in(&f.items, id),
        Item::Request(r) if r.id == id => Some(Err(EngineError::ExportNotAContainer)),
        Item::Request(_) => None,
    })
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
/// `root`, in `format`. Does file IO.
fn render(
    root: &Path,
    mut collection: Collection,
    examples: &[Example],
    format: ExportFormat,
) -> Exported {
    let mut warnings = Vec::new();
    let mut locations = Vec::new();
    let location = collection.name.clone();
    mask_rows(&mut collection.headers, &location, &mut warnings);
    mask_items(
        &mut collection.items,
        &location,
        &mut warnings,
        &mut locations,
    );

    let bodies: Vec<Option<String>> = examples
        .iter()
        .map(|e| {
            let request = locations
                .iter()
                .find(|(id, _)| *id == e.request_id)
                .map_or("", |(_, l)| l.as_str());
            example_body(root, e, &format!("{request} / {}", e.name), &mut warnings)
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
    };
    warnings.append(&mut exported.warnings);
    exported.warnings = warnings;
    exported
}

/// Masks the headers and query parameters of every node under `items`; records
/// each request's location.
fn mask_items(
    items: &mut [Item],
    parent: &str,
    warnings: &mut Vec<Diagnostic>,
    locations: &mut Vec<(Id, String)>,
) {
    for item in items {
        match item {
            Item::Folder(f) => {
                let location = format!("{parent} / {}", f.name);
                mask_rows(&mut f.headers, &location, warnings);
                mask_items(&mut f.items, &location, warnings, locations);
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
        if sensitive::HEADERS
            .iter()
            .any(|name| name.eq_ignore_ascii_case(&h.key))
        {
            mask(h, &format!("{location}.header.{}", h.key), warnings);
        }
    }
}

fn mask_query(params: &mut [KeyValue], location: &str, warnings: &mut Vec<Diagnostic>) {
    for p in params {
        if sensitive::QUERY
            .iter()
            .any(|name| name.eq_ignore_ascii_case(&p.key))
        {
            mask(p, &format!("{location}.query.{}", p.key), warnings);
        }
    }
}

/// `row`'s value as `***` unless it is empty, already masked or holds a `{{variable}}`.
fn mask(row: &mut KeyValue, location: &str, warnings: &mut Vec<Diagnostic>) {
    if row.value.is_empty() || row.value.contains(MASK) || row.value.contains("{{") {
        return;
    }
    row.value = MASK.into();
    warnings.push(
        Diagnostic::new(
            "export.credential_masked",
            format!("{location}: literal credential written as ***"),
        )
        .arg("location", location),
    );
}

/// The body text of `e`; `None` when unreadable, or over the limit (with a warning).
fn example_body(
    root: &Path,
    e: &Example,
    location: &str,
    warnings: &mut Vec<Diagnostic>,
) -> Option<String> {
    let path = body_file(root, e).ok()?;
    let len = fs::metadata(&path).ok()?.len();
    if len > EXAMPLE_BODY_LIMIT {
        warnings.push(
            Diagnostic::new(
                "export.example_body_skipped",
                format!("{location}: example body over {EXAMPLE_BODY_LIMIT} bytes left out"),
            )
            .arg("location", location),
        );
        return None;
    }
    let bytes = fs::read(&path).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}
