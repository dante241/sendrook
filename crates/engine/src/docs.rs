//! Markdown descriptions of items and the docs pages of a collection.

use std::fs::File;
use std::io::Read;
use std::path::Path;
use std::time::UNIX_EPOCH;

use sendrook_model::{
    Collection, DescriptionView, DocsEntry, DocsExample, DocsPage, Example, Id, Item, NodeKind,
    Workspace,
};
use sendrook_workspace::FileIndex;

use crate::examples::{body_file, of_request, summary};
use crate::{Engine, EngineError};

/// Most JSON bytes in one docs page.
const MAX_PAGE_BYTES: usize = 1024 * 1024;
/// Room kept in a page for its envelope (`collection_id`, `next`, brackets).
const ENVELOPE_BYTES: usize = 256;
/// Most body bytes an example preview holds.
const PREVIEW_BYTES: u64 = 1024;

/// The description of collection, folder or request `id`.
fn description_mut(ws: &mut Workspace, id: Id) -> Option<&mut String> {
    fn in_items(items: &mut [Item], id: Id) -> Option<&mut String> {
        items.iter_mut().find_map(|item| match item {
            Item::Request(r) => (r.id == id).then_some(&mut r.description),
            Item::Folder(f) => {
                if f.id == id {
                    Some(&mut f.description)
                } else {
                    in_items(&mut f.items, id)
                }
            }
        })
    }
    ws.collections.iter_mut().find_map(|c| {
        if c.id == id {
            Some(&mut c.description)
        } else {
            in_items(&mut c.items, id)
        }
    })
}

/// Collection `c` then every item under it, depth first, each with its parent.
fn tree_order(c: &Collection) -> Vec<(Option<Id>, Option<&Item>)> {
    fn walk<'a>(items: &'a [Item], parent: Id, out: &mut Vec<(Option<Id>, Option<&'a Item>)>) {
        for item in items {
            out.push((Some(parent), Some(item)));
            if let Item::Folder(f) = item {
                walk(&f.items, f.id, out);
            }
        }
    }
    let mut out = vec![(None, None)];
    walk(&c.items, c.id, &mut out);
    out
}

/// The docs entry of `item` (`None` = the collection `c`) and, for a request, its
/// examples with their YAML file (summarized later, off the session lock).
fn entry(
    ws: &Workspace,
    index: &FileIndex,
    c: &Collection,
    parent: Option<Id>,
    item: Option<&Item>,
) -> (DocsEntry, Vec<(Example, String)>) {
    let (id, kind, name, description) = match item {
        None => (c.id, NodeKind::Collection, &c.name, &c.description),
        Some(Item::Folder(f)) => (f.id, NodeKind::Folder, &f.name, &f.description),
        Some(Item::Request(r)) => (r.id, NodeKind::Request, &r.name, &r.description),
    };
    let request = match item {
        Some(Item::Request(r)) => Some(r),
        _ => None,
    };
    let entry = DocsEntry {
        id,
        parent,
        kind,
        name: name.clone(),
        description: description.clone(),
        method: request.map(|r| r.method.clone()),
        url: request.map(|r| r.url.clone()),
        examples: vec![],
    };
    let examples = request.map_or_else(Vec::new, |r| {
        of_request(ws, r.id)
            .into_iter()
            .map(|e| {
                let file = index
                    .path(e.id)
                    .map(|p| p.to_string_lossy().replace('\\', "/"))
                    .unwrap_or_default();
                (e, file)
            })
            .collect()
    });
    (entry, examples)
}

/// Example `e` (YAML file `file`) as the docs show it; reads the start of its body.
fn docs_example(root: &Path, e: &Example, file: String) -> DocsExample {
    let body = body_file(root, e).ok();
    let preview = match &body {
        Some(path) if summary(root, e).body.is_text => preview(path),
        _ => String::new(),
    };
    let saved_unix_ms = body
        .as_deref()
        .and_then(|p| p.metadata().ok()?.modified().ok())
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX));
    DocsExample {
        id: e.id,
        request_id: e.request_id,
        name: e.name.clone(),
        status: e.response.status,
        reason: e.response.reason.clone(),
        preview,
        file,
        saved_unix_ms,
    }
}

/// Up to `PREVIEW_BYTES` of text file `path`, cut at a character boundary.
fn preview(path: &Path) -> String {
    let mut buf = Vec::new();
    let read = File::open(path).and_then(|f| f.take(PREVIEW_BYTES).read_to_end(&mut buf));
    if read.is_err() {
        return String::new();
    }
    let end = std::str::from_utf8(&buf).map_or_else(|e| e.valid_up_to(), str::len);
    buf.truncate(end);
    String::from_utf8(buf).unwrap_or_default()
}

impl Engine {
    pub async fn item_description(&self, id: Id) -> Result<DescriptionView, EngineError> {
        let mut s = self.session().await?;
        let description = description_mut(&mut s.workspace, id)
            .ok_or(EngineError::NotFound(id))?
            .clone();
        Ok(DescriptionView { id, description })
    }

    /// Writes the description of item `id` now; the last write wins.
    pub async fn item_set_description(
        &self,
        id: Id,
        value: String,
    ) -> Result<DescriptionView, EngineError> {
        let mut s = self.session().await?;
        let description = value.clone();
        self.commit(&mut s, |ws| {
            *description_mut(ws, id).ok_or(EngineError::NotFound(id))? = value;
            Ok(())
        })
        .await?;
        if let Some(d) = s.drafts.0.get_mut(&id) {
            d.request.description = description.clone();
        }
        Ok(DescriptionView { id, description })
    }

    /// Up to `count` entries (and at most 1 MiB of JSON) of collection `id` in tree
    /// order, from `cursor`.
    pub async fn collection_docs(
        &self,
        id: Id,
        cursor: Option<u64>,
        count: u32,
    ) -> Result<DocsPage, EngineError> {
        let start = cursor.unwrap_or(0);
        let (root, page, total) = {
            let s = self.session().await?;
            let c = s
                .workspace
                .collections
                .iter()
                .find(|c| c.id == id)
                .ok_or(EngineError::NotFound(id))?;
            let order = tree_order(c);
            let total = order.len() as u64;
            let page: Vec<_> = order
                .into_iter()
                .skip(usize::try_from(start).unwrap_or(usize::MAX))
                .take(count.max(1) as usize)
                .map(|(parent, item)| entry(&s.workspace, &s.index, c, parent, item))
                .collect();
            (s.root.clone(), page, total)
        };
        self.blocking(move || {
            let mut entries = vec![];
            let mut bytes = ENVELOPE_BYTES;
            for (mut entry, examples) in page {
                entry.examples = examples
                    .into_iter()
                    .map(|(e, file)| docs_example(&root, &e, file))
                    .collect();
                let size = serde_json::to_vec(&entry).map_or(0, |v| v.len()) + 1;
                // A page holds at least one entry, so paging always moves on.
                if !entries.is_empty() && bytes + size > MAX_PAGE_BYTES {
                    break;
                }
                bytes += size;
                entries.push(entry);
            }
            let end = start + entries.len() as u64;
            DocsPage {
                collection_id: id,
                entries,
                next: (end < total).then_some(end),
            }
        })
        .await
    }
}
