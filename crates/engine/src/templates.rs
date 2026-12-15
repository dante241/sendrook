//! Request templates and snippets of the open workspace (`templates/`).

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::PoisonError;

use sendrook_model::{
    Auth, Body, Diagnostic, Id, Item, KeyValue, ParentRef, Request, RequestDraft, RequestEdit,
    SnippetDef, TemplateContent, TemplateInfo, TemplateKind, TemplateList, TemplateSaved,
    TemplatesChanged, WorkspaceTree, url,
};
use sendrook_workspace::WorkspaceError;
use tokio::sync::broadcast;

use crate::leaks::{AUTH_KEYS, auth_secret_mut};
use crate::ops::{Node, renew};
use crate::{Engine, EngineError, sensitive};

/// The list entry of the template at `path`.
fn info(path: String, content: &TemplateContent) -> TemplateInfo {
    match content {
        TemplateContent::Request { request: r } => TemplateInfo {
            path,
            name: r.name.clone(),
            kind: TemplateKind::Request,
            method: Some(r.method.clone()),
            url: Some(url::compose_url(&r.url, &r.params)),
            request_kind: Some(r.kind),
            headers: r.headers.len() as u32,
            has_body: !matches!(r.body, Body::None),
            description: Some(r.description.clone()).filter(|d| !d.is_empty()),
        },
        TemplateContent::Snippet { snippet: s } => TemplateInfo {
            path,
            name: s.name.clone(),
            kind: TemplateKind::Snippet,
            method: None,
            url: None,
            request_kind: None,
            headers: s.headers.len() as u32,
            has_body: s.body.as_deref().is_some_and(|b| !b.is_empty()),
            description: s.description.clone(),
        },
    }
}

/// Empties a literal credential `value` (a `{{…}}` reference stays); one
/// `request_template.credential_dropped` warning at `location` when it did.
fn drop_value(value: &mut String, location: String, warnings: &mut Vec<Diagnostic>) {
    if value.is_empty() || value.contains("{{") {
        return;
    }
    value.clear();
    warnings.push(
        Diagnostic::new(
            "request_template.credential_dropped",
            format!("{location}: value left out of the template"),
        )
        .arg("location", location),
    );
}

fn listed(list: &[&str], name: &str) -> bool {
    list.iter().any(|n| n.eq_ignore_ascii_case(name))
}

/// Empties the values of sensitive header rows.
fn drop_headers(rows: &mut [KeyValue], warnings: &mut Vec<Diagnostic>) {
    for h in rows
        .iter_mut()
        .filter(|h| listed(&sensitive::HEADERS, &h.key))
    {
        drop_value(&mut h.value, format!("header {}", h.key), warnings);
    }
}

/// Empties the credentials of `r`: sensitive headers and query parameters and the
/// secret fields of its auth. For a plugin auth `plugin_secrets` holds the keys of the
/// `secret` fields of its installed type; `None` (not installed) empties every field.
fn drop_credentials(r: &mut Request, plugin_secrets: Option<Vec<String>>) -> Vec<Diagnostic> {
    let mut warnings = vec![];
    drop_headers(&mut r.headers, &mut warnings);
    for p in r
        .params
        .iter_mut()
        .filter(|p| listed(&sensitive::QUERY, &p.key))
    {
        drop_value(&mut p.value, format!("query {}", p.key), &mut warnings);
    }
    for key in AUTH_KEYS {
        if let Some(value) = auth_secret_mut(&mut r.auth, key) {
            drop_value(value, format!("auth {key}"), &mut warnings);
        }
    }
    if let Auth::Plugin(a) = &mut r.auth {
        for (key, value) in &mut a.fields {
            if plugin_secrets.as_ref().is_none_or(|s| s.contains(key)) {
                drop_value(value, format!("auth {key}"), &mut warnings);
            }
        }
    }
    warnings
}

/// Revision of the template file at `path` as now on disk; `None` once gone.
fn revision(root: &Path, path: &str) -> Option<String> {
    fs::read(root.join(path))
        .ok()
        .map(|b| sendrook_workspace::template_revision(&b))
}

/// Writes `content` as template `name`; its path and list entry.
fn write(
    root: &Path,
    name: &str,
    content: TemplateContent,
    replace: bool,
) -> Result<(String, Option<String>, TemplateInfo), WorkspaceError> {
    let path = sendrook_workspace::write_template(root, name, &content, replace)?;
    let content = sendrook_workspace::read_template(root, &path)?;
    let rev = revision(root, &path);
    let info = info(path.clone(), &content);
    Ok((path, rev, info))
}

impl Engine {
    /// Every template of the open workspace; nothing without one.
    pub async fn templates(&self) -> Result<TemplateList, EngineError> {
        let (root, workspace) = match &*self.session.lock().await {
            Some(s) => (s.root.clone(), s.workspace.name.clone()),
            None => {
                return Ok(TemplateList {
                    workspace: None,
                    items: vec![],
                    warnings: vec![],
                });
            }
        };
        let (files, warnings) = self
            .blocking(move || sendrook_workspace::list_templates(&root))
            .await??;
        let mut items: Vec<TemplateInfo> = files
            .into_iter()
            .map(|(path, content)| info(path, &content))
            .collect();
        // Paths are unique, so the key orders every pair.
        items.sort_by_cached_key(|i| (i.name.to_lowercase(), i.path.clone()));
        Ok(TemplateList {
            workspace: Some(workspace),
            items,
            warnings,
        })
    }

    /// The template at `path`.
    pub async fn template_read(&self, path: &str) -> Result<TemplateContent, EngineError> {
        let root = self.template_root().await?;
        let path = path.to_owned();
        Ok(self
            .blocking(move || sendrook_workspace::read_template(&root, &path))
            .await??)
    }

    /// Saves the current draft of `request_id` as request template `name`, without
    /// its credentials.
    pub async fn template_save_from_request(
        &self,
        request_id: Id,
        name: &str,
        replace: bool,
    ) -> Result<TemplateSaved, EngineError> {
        let root = self.template_root().await?;
        let mut request = self.request(request_id).await?.request;
        request.id = Id::new();
        let plugin_secrets = match &request.auth {
            Auth::Plugin(a) => self.shared.plugins.installed(&a.plugin).and_then(|e| {
                let kind =
                    (e.manifest.provides.auth.into_iter()).find(|t| t.auth_type == a.auth_type)?;
                Some(
                    kind.fields
                        .into_iter()
                        .filter(|f| f.secret)
                        .map(|f| f.key)
                        .collect(),
                )
            }),
            _ => None,
        };
        let warnings = drop_credentials(&mut request, plugin_secrets);
        let info = self
            .save_template(root, name, TemplateContent::Request { request }, replace)
            .await?;
        Ok(TemplateSaved { info, warnings })
    }

    /// Saves `snippet` as snippet `name`, without the values of sensitive headers.
    pub async fn snippet_save(
        &self,
        name: &str,
        mut snippet: SnippetDef,
        replace: bool,
    ) -> Result<TemplateSaved, EngineError> {
        let root = self.template_root().await?;
        if snippet.headers.is_empty() && snippet.body.as_deref().is_none_or(str::is_empty) {
            return Err(WorkspaceError::TemplateSnippetEmpty { name: name.into() }.into());
        }
        let mut warnings = vec![];
        drop_headers(&mut snippet.headers, &mut warnings);
        let info = self
            .save_template(root, name, TemplateContent::Snippet { snippet }, replace)
            .await?;
        Ok(TemplateSaved { info, warnings })
    }

    /// Renames the template at `path` to `name`.
    pub async fn template_rename(
        &self,
        path: &str,
        name: &str,
    ) -> Result<TemplateInfo, EngineError> {
        let root = self.template_root().await?;
        let (old, name) = (path.to_owned(), name.to_owned());
        let (new, rev, info) = self
            .blocking(move || {
                let new = sendrook_workspace::rename_template(&root, &old, &name)?;
                let content = sendrook_workspace::read_template(&root, &new)?;
                let rev = revision(&root, &new);
                let info = info(new.clone(), &content);
                Ok::<_, WorkspaceError>((new, rev, info))
            })
            .await??;
        let mut paths = vec![];
        if new != path {
            self.note_template_write(path, None);
            paths.push(path.to_owned());
        }
        self.note_template_write(&new, rev);
        paths.push(new);
        self.templates_changed(paths);
        Ok(info)
    }

    /// Moves the template at `path` to the trash.
    pub async fn template_delete(&self, path: &str) -> Result<(), EngineError> {
        let root = self.template_root().await?;
        let bin = self
            .shared
            .trash
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        let owned = path.to_owned();
        self.blocking(move || sendrook_workspace::trash_template(&root, &owned, bin.as_deref()))
            .await??;
        self.note_template_write(path, None);
        self.templates_changed(vec![path.to_owned()]);
        Ok(())
    }

    /// A new request under `parent` from the request template at `path`, named
    /// `name` (the template's name when `None`).
    pub async fn create_request_from_template(
        &self,
        parent: ParentRef,
        path: &str,
        name: Option<&str>,
        index: Option<usize>,
    ) -> Result<(Id, WorkspaceTree), EngineError> {
        let request = match self.template_read(path).await? {
            TemplateContent::Request { request } => request,
            TemplateContent::Snippet { .. } => {
                return Err(EngineError::TemplateNotRequest { path: path.into() });
            }
        };
        let name = name.unwrap_or(&request.name).to_owned();
        let mut node = Node::Item(Item::Request(request));
        let id = renew(&mut node, &name, &mut vec![]);
        let tree = self.insert_node(parent, index, node).await?;
        Ok((id, tree))
    }

    /// Merges the headers of the snippet at `path` into the draft of `request_id`:
    /// each replaces the first enabled row of the same name (any case) in place,
    /// the others go last; disabled rows stay.
    pub async fn insert_snippet(
        &self,
        request_id: Id,
        path: &str,
    ) -> Result<RequestDraft, EngineError> {
        let mut headers = self.request(request_id).await?.request.headers;
        let snippet = match self.template_read(path).await? {
            TemplateContent::Snippet { snippet } => snippet,
            TemplateContent::Request { .. } => {
                return Err(WorkspaceError::TemplatePathInvalid { path: path.into() }.into());
            }
        };
        if snippet.headers.is_empty() {
            return Err(EngineError::TemplateNoHeaders { path: path.into() });
        }
        let mut replaced = HashSet::new();
        for h in snippet.headers {
            let at = headers.iter().enumerate().position(|(i, row)| {
                row.enabled && row.key.eq_ignore_ascii_case(&h.key) && !replaced.contains(&i)
            });
            match at {
                Some(i) => {
                    replaced.insert(i);
                    headers[i] = h;
                }
                None => headers.push(h),
            }
        }
        self.edit_request(request_id, RequestEdit::Headers(headers))
            .await
    }

    /// Every later change of the template files.
    pub fn subscribe_templates(&self) -> broadcast::Receiver<TemplatesChanged> {
        self.template_events.subscribe()
    }

    /// Root of the open workspace.
    async fn template_root(&self) -> Result<PathBuf, EngineError> {
        Ok(self.session().await?.root.clone())
    }

    /// Writes `content` as template `name` and reports the write.
    async fn save_template(
        &self,
        root: PathBuf,
        name: &str,
        content: TemplateContent,
        replace: bool,
    ) -> Result<TemplateInfo, EngineError> {
        let name = name.to_owned();
        let (path, rev, info) = self
            .blocking(move || write(&root, &name, content, replace))
            .await??;
        self.note_template_write(&path, rev);
        self.templates_changed(vec![path]);
        Ok(info)
    }

    fn templates_changed(&self, paths: Vec<String>) {
        // No subscriber is not an error.
        let _ = self.template_events.send(TemplatesChanged { paths });
    }
}
