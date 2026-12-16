//! Saved response examples of a request: `<request>.<name>.example.yaml` beside the
//! request file, its body in the `.example.body` sidecar.

use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use sendrook_model::cookie::parse_set_cookie;
use sendrook_model::{
    BodyInfo, Example, ExampleBody, ExampleDeleteReceipt, ExampleResponse, ExampleSaved,
    ExampleSummary, Extra, Id, ResponseBody, ResponseRef, ResponseSource, ResponseView, Size,
    UndoId, Workspace,
};
use sendrook_workspace::{BodySource, FileIndex, MANIFEST, WorkspaceError};

use crate::console_redact::Secrets;
use crate::paths::checked;
use crate::response::ResponseSnapshot;
use crate::send::find;
use crate::sensitive;
use crate::{Engine, EngineError, undo};

/// `path` relative to the root with `/` separators, as stored in YAML.
pub(crate) fn slash(path: &Path) -> String {
    path.components()
        .map(|c| c.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

fn valid_name(name: String) -> Result<String, EngineError> {
    let name = name.trim();
    if name.is_empty() {
        return Err(EngineError::ExampleInvalidName);
    }
    Ok(name.to_owned())
}

/// The body file of `e` under the canonical `root`: `workspace.path_outside` when it
/// resolves (symlinks included) outside the root, `example.asset_missing` when absent.
pub(crate) fn body_file(root: &Path, e: &Example) -> Result<PathBuf, EngineError> {
    let ExampleBody::File { path: rel } = &e.response.body;
    let mut path = root.join(rel);
    checked(root, &mut path)?;
    // An unresolvable path is kept as is by `checked`: refuse what may still climb out.
    if !path.starts_with(root) || path.components().any(|c| c == Component::ParentDir) {
        return Err(EngineError::PathOutside { path });
    }
    if !path.is_file() {
        return Err(EngineError::ExampleAssetMissing { path });
    }
    Ok(path)
}

/// A snapshot reading the body of `e` in place (never deleting it); does file IO.
fn snapshot_of(root: &Path, e: &Example) -> Result<ResponseSnapshot, EngineError> {
    let path = body_file(root, e)?;
    let r = &e.response;
    ResponseSnapshot::borrowing(
        e.request_id,
        r.status,
        r.reason.clone(),
        r.version,
        r.headers.clone(),
        path.clone(),
    )
    .map_err(|source| WorkspaceError::Io { path, source }.into())
}

pub(crate) fn body_info(snapshot: &ResponseSnapshot) -> BodyInfo {
    BodyInfo {
        len: snapshot.len(),
        mime: snapshot.mime.clone(),
        is_text: snapshot.is_text(),
        wire_len: None,
    }
}

/// Summary of `e`; a body that cannot be read shows as empty. Does file IO.
pub(crate) fn summary(root: &Path, e: &Example) -> ExampleSummary {
    let body = match snapshot_of(root, e) {
        Ok(s) => body_info(&s),
        Err(_) => BodyInfo {
            len: 0,
            mime: None,
            is_text: false,
            wire_len: None,
        },
    };
    ExampleSummary {
        id: e.id,
        request_id: e.request_id,
        name: e.name.clone(),
        status: e.response.status,
        body,
    }
}

/// Examples of `request`, by name.
pub(crate) fn of_request(ws: &Workspace, request: Id) -> Vec<Example> {
    let mut out: Vec<Example> = ws
        .examples
        .values()
        .filter(|e| e.request_id == request)
        .cloned()
        .collect();
    out.sort_by(|a, b| a.name.cmp(&b.name).then(a.id.cmp(&b.id)));
    out
}

/// After `ws` was saved under `root` with `index`: every written example's body is
/// the sidecar of its YAML file, as `save` wrote it.
pub(crate) fn follow_files(ws: &mut Workspace, root: &Path, index: &FileIndex) {
    for e in ws.examples.values_mut() {
        if index.path(e.id).is_none() {
            continue;
        }
        if let Some((_, body)) = sendrook_workspace::example_rel_paths(root, index, e) {
            e.response.body = ExampleBody::File { path: slash(&body) };
        }
    }
}

impl Engine {
    /// Saves the response `source` as an example of `request`; sensitive headers are
    /// dropped unless `keep_sensitive`, and the values its send hid (secrets) are
    /// masked in headers and body. The body is written before the YAML, so a failed
    /// body write leaves no example.
    pub async fn example_save(
        &self,
        request: Id,
        source: ResponseRef,
        name: String,
        keep_sensitive: bool,
    ) -> Result<ExampleSaved, EngineError> {
        let name = valid_name(name)?;
        let snapshot = self.resolve_source(&source).await?;
        let mut s = self.session().await?;
        if s.read_only {
            return Err(EngineError::ReadOnly);
        }
        if !s.root.join(MANIFEST).is_file() {
            return Err(EngineError::NoWorkspace);
        }
        self.refresh(&mut s).await?;
        find(&s.workspace, request).ok_or(EngineError::NotFound(request))?;

        let mask = Secrets::of(&snapshot.secrets);
        let (mut headers, mut stripped) = (vec![], Vec::<String>::new());
        for (k, v) in &snapshot.headers {
            // Response headers left out of a saved example unless kept on request.
            let sensitive = sensitive::HEADERS.iter().any(|h| k.eq_ignore_ascii_case(h));
            if sensitive && !keep_sensitive {
                if !stripped.iter().any(|h| h.eq_ignore_ascii_case(k)) {
                    stripped.push(k.clone());
                }
            } else {
                let v = mask.scrub(v).unwrap_or_else(|| v.clone());
                headers.push((k.clone(), v));
            }
        }
        let mut example = Example {
            id: Id::new(),
            request_id: request,
            name,
            response: ExampleResponse {
                status: snapshot.status,
                reason: snapshot.reason.clone(),
                version: snapshot.version,
                headers,
                body: ExampleBody::File {
                    path: String::new(),
                },
                extra: Extra::new(),
            },
            extra: Extra::new(),
        };
        let (_, body_rel) = sendrook_workspace::example_rel_paths(&s.root, &s.index, &example)
            .ok_or(EngineError::NotFound(request))?;
        example.response.body = ExampleBody::File {
            path: slash(&body_rel),
        };

        let (root, snap, rel) = (s.root.clone(), Arc::clone(&snapshot), body_rel.clone());
        self.blocking(move || {
            let masked = match &snap.body {
                _ if snap.secrets.is_empty() => None,
                ResponseBody::Memory(bytes) => mask.scrub_bytes(bytes),
                ResponseBody::File(path) => {
                    let bytes = std::fs::read(path).map_err(|source| WorkspaceError::Io {
                        path: path.clone(),
                        source,
                    })?;
                    mask.scrub_bytes(&bytes)
                }
            };
            let src = match (&masked, &snap.body) {
                (Some(bytes), _) => BodySource::Bytes(bytes),
                (None, ResponseBody::Memory(bytes)) => BodySource::Bytes(bytes),
                (None, ResponseBody::File(path)) => BodySource::File(path),
            };
            sendrook_workspace::write_example_body(&root, &rel, src)
        })
        .await??;
        let id = example.id;
        let written = self
            .write(&mut s, |ws| {
                ws.examples.insert(id, example);
                Ok(())
            })
            .await;
        if let Err(e) = written {
            let _ = std::fs::remove_file(s.root.join(&body_rel));
            return Err(e);
        }
        let summary = ExampleSummary {
            id,
            request_id: request,
            name: s.workspace.examples[&id].name.clone(),
            status: snapshot.status,
            body: body_info(&snapshot),
        };
        Ok(ExampleSaved {
            summary,
            stripped_headers: stripped,
        })
    }

    /// Examples of `request`, sorted by name.
    pub async fn example_list(&self, request: Id) -> Result<Vec<ExampleSummary>, EngineError> {
        let (root, examples) = {
            let s = self.session().await?;
            find(&s.workspace, request).ok_or(EngineError::NotFound(request))?;
            (s.root.clone(), of_request(&s.workspace, request))
        };
        self.blocking(move || examples.iter().map(|e| summary(&root, e)).collect())
            .await
    }

    /// Renames example `id`; its files follow the new name, its id stays.
    pub async fn example_rename(
        &self,
        id: Id,
        name: String,
    ) -> Result<ExampleSummary, EngineError> {
        let name = valid_name(name)?;
        let mut s = self.session().await?;
        self.commit(&mut s, |ws| {
            ws.examples
                .get_mut(&id)
                .ok_or(EngineError::ExampleNotFound { id })?
                .name = name;
            Ok(())
        })
        .await?;
        let (root, e) = (s.root.clone(), s.workspace.examples[&id].clone());
        drop(s);
        self.blocking(move || summary(&root, &e)).await
    }

    /// Deletes example `id` and its body file; the receipt's `undo` restores both.
    pub async fn example_delete(&self, id: Id) -> Result<ExampleDeleteReceipt, EngineError> {
        let mut s = self.session().await?;
        if s.read_only {
            return Err(EngineError::ReadOnly);
        }
        self.refresh(&mut s).await?;
        let example = s
            .workspace
            .examples
            .get(&id)
            .cloned()
            .ok_or(EngineError::ExampleNotFound { id })?;
        let (root, index, owned) = (s.root.clone(), s.index.clone(), [example.clone()]);
        let stash = self
            .blocking(move || undo::stash(&root, &index, &owned))
            .await??;
        // On error the stashed copy is dropped with `stash`.
        self.write(&mut s, |ws| {
            ws.examples.remove(&id);
            Ok(())
        })
        .await?;
        let undo = s.undo.push(
            &self.shared.undo_ids,
            undo::Entry::Example(undo::Deleted {
                nodes: vec![],
                examples: vec![example],
                stash,
            }),
        );
        Ok(ExampleDeleteReceipt {
            undo,
            warnings: std::mem::take(&mut s.untrashed),
        })
    }

    /// Puts the example of delete `undo` back with its body, same id and bytes.
    pub async fn restore_example(&self, undo: UndoId) -> Result<ExampleSummary, EngineError> {
        let mut s = self.session().await?;
        let id = s
            .undo
            .get(undo)
            .and_then(|e| e.files(true))
            .and_then(undo::Deleted::example_id)
            .ok_or(EngineError::UndoExpired)?;
        self.restore_files(&mut s, undo, true).await?;
        let e = s
            .workspace
            .examples
            .get(&id)
            .cloned()
            .ok_or(EngineError::ExampleNotFound { id })?;
        let root = s.root.clone();
        drop(s);
        self.blocking(move || summary(&root, &e)).await
    }

    /// Shows example `id` as the response of view `view_id` (read with `response_text`,
    /// released with `close_response`).
    pub async fn example_open(&self, view_id: &str, id: Id) -> Result<ResponseView, EngineError> {
        let (snapshot, e) = self.example_snapshot_with(id).await?;
        let url = {
            let s = self.session().await?;
            find(&s.workspace, e.request_id)
                .map(|(r, _)| r.url.clone())
                .unwrap_or_default()
        };
        let r = e.response;
        let view = ResponseView {
            snapshot_id: snapshot.id,
            previous_snapshot_id: None,
            history_id: None,
            source: ResponseSource::Example { example_id: id },
            status: r.status,
            reason: r.reason,
            version: r.version,
            url,
            cookies: r
                .headers
                .iter()
                .filter(|(k, _)| k.eq_ignore_ascii_case("set-cookie"))
                .filter_map(|(_, v)| parse_set_cookie(v))
                .collect(),
            headers: r.headers,
            size: Size {
                headers: 0,
                wire: snapshot.len(),
                body: snapshot.len(),
            },
            timing: None,
            redirects: vec![],
            tls: None,
            sent: None,
            encoding: None,
            body: body_info(&snapshot),
            warnings: vec![],
            script_logs: Vec::new(),
            tests: Vec::new(),
        };
        self.responses.install(view_id, snapshot, view.clone());
        Ok(view)
    }

    pub(crate) async fn example_snapshot(
        &self,
        id: Id,
    ) -> Result<Arc<ResponseSnapshot>, EngineError> {
        Ok(self.example_snapshot_with(id).await?.0)
    }

    /// A snapshot of example `id` reading its body in place, and the example.
    async fn example_snapshot_with(
        &self,
        id: Id,
    ) -> Result<(Arc<ResponseSnapshot>, Example), EngineError> {
        let (root, e) = {
            let s = self.session().await?;
            let e = s
                .workspace
                .examples
                .get(&id)
                .ok_or(EngineError::ExampleNotFound { id })?;
            (s.root.clone(), e.clone())
        };
        self.blocking(move || snapshot_of(&root, &e).map(|s| (Arc::new(s), e)))
            .await?
    }
}
