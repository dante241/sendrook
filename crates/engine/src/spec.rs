//! OpenAPI spec files of the workspace: list, read, save, create, rename, delete,
//! lint and docs preview.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::PoisonError;

use sendrook_model::{SpecChanged, SpecDoc, SpecEntry, SpecLink, SpecLint, SpecText};
use sendrook_spec::hash::fnv1a64;
use sendrook_spec::link::{collection_link, set_collection_link};
use sendrook_workspace::{SPEC_FILE_LIMIT, spec_revision};
use tokio::sync::broadcast;

use crate::{Engine, EngineError};

/// The text a new spec named `name` starts with.
fn starter(name: &str) -> String {
    // A JSON string is a YAML double-quoted scalar.
    let title = serde_json::Value::from(name.trim()).to_string();
    format!(
        "openapi: 3.1.0\ninfo:\n  title: {title}\n  version: 1.0.0\nservers:\n  - url: http://localhost:8080\npaths: {{}}\n"
    )
}

/// The list entry of the spec file at `path` (no links yet), from its bytes:
/// files over the size limit are not linted, non-UTF-8 files count one error.
/// Also returns the `fnv1a64` hash of the bytes; `None` once the file is gone.
fn entry(root: &Path, path: String, bytes: u64) -> Option<(SpecEntry, String)> {
    let data = fs::read(root.join(&path)).ok()?;
    let hash = format!("{:016x}", fnv1a64(&data));
    let revision = spec_revision(&data);
    let (version, errors, warnings) = if bytes > SPEC_FILE_LIMIT {
        (None, 0, 0)
    } else {
        match std::str::from_utf8(&data) {
            Ok(text) => {
                let lint = sendrook_spec::lint(text);
                (lint.version, lint.errors, lint.warnings)
            }
            Err(_) => (None, 1, 0),
        }
    };
    let name = path.rsplit('/').next().unwrap_or(&path).to_owned();
    let entry = SpecEntry {
        path,
        name,
        version,
        errors,
        warnings,
        revision,
        collections: vec![],
    };
    Some((entry, hash))
}

impl Engine {
    /// Spec files under `specs/`, sorted by path, with their lint counts and links.
    pub async fn spec_list(&self) -> Result<Vec<SpecEntry>, EngineError> {
        let (root, links) = {
            let s = self.session().await?;
            let links: Vec<_> = s
                .workspace
                .collections
                .iter()
                .filter_map(|c| collection_link(c).map(|l| (c.id, c.name.clone(), l)))
                .collect();
            (s.root.clone(), links)
        };
        self.blocking(move || {
            let mut out = vec![];
            for file in sendrook_workspace::list_specs(&root)? {
                let Some((mut entry, hash)) = entry(&root, file.path, file.bytes) else {
                    continue;
                };
                entry.collections = links
                    .iter()
                    .filter(|(_, _, l)| l.spec == entry.path)
                    .map(|(id, name, l)| SpecLink {
                        collection: *id,
                        name: name.clone(),
                        stale: l.spec_hash != hash,
                    })
                    .collect();
                out.push(entry);
            }
            Ok::<_, EngineError>(out)
        })
        .await?
    }

    /// Text and revision of the spec at `path`.
    pub async fn spec_read(&self, path: &str) -> Result<SpecText, EngineError> {
        let root = self.spec_root().await?;
        let path = path.to_owned();
        self.blocking(move || {
            let (text, revision) = sendrook_workspace::read_spec(&root, &path)?;
            Ok(SpecText {
                path,
                text,
                revision,
            })
        })
        .await?
    }

    /// Writes `text` to the spec at `path` when it still has `expected_revision`
    /// (`None` overwrites); the new revision.
    pub async fn spec_save(
        &self,
        path: &str,
        text: &str,
        expected_revision: Option<&str>,
    ) -> Result<String, EngineError> {
        let root = self.spec_root().await?;
        // Known before the write lands, so the watcher never reports it.
        let own = spec_revision(text.as_bytes());
        self.spec_seen_lock().insert(path.to_owned(), own.clone());
        let (rel, text) = (path.to_owned(), text.to_owned());
        let expected = expected_revision.map(str::to_owned);
        let saved = self
            .blocking(move || {
                Ok(sendrook_workspace::write_spec(
                    &root,
                    &rel,
                    &text,
                    expected.as_deref(),
                )?)
            })
            .await?;
        // A refused save wrote nothing: its revision must not hide a later change.
        if saved.is_err() {
            let mut seen = self.spec_seen_lock();
            if seen.get(path) == Some(&own) {
                seen.remove(path);
            }
        } else if let Some(hook) = self.own_writes() {
            hook.spec_saved(path);
        }
        saved
    }

    /// Creates `specs/<slug of name>.yaml` from the starter text.
    pub async fn spec_create(&self, name: &str) -> Result<SpecText, EngineError> {
        let root = self.spec_root().await?;
        let (name, text) = (name.to_owned(), starter(name));
        let created = self
            .blocking(move || {
                let path = sendrook_workspace::create_spec(&root, &name, &text)?;
                let revision = spec_revision(text.as_bytes());
                Ok::<_, EngineError>(SpecText {
                    path,
                    text,
                    revision,
                })
            })
            .await??;
        self.spec_seen_lock()
            .insert(created.path.clone(), created.revision.clone());
        Ok(created)
    }

    /// Renames the spec at `path` to `name` and points the collections linked to
    /// `path` at the new one; the new path.
    pub async fn spec_rename(&self, path: &str, name: &str) -> Result<String, EngineError> {
        let mut s = self.session().await?;
        let root = s.root.clone();
        let (old, name) = (path.to_owned(), name.to_owned());
        let new = self
            .blocking(move || sendrook_workspace::rename_spec(&root, &old, &name))
            .await??;
        let linked = |c: &sendrook_model::Collection| {
            collection_link(c).filter(|l| l.spec == path && new != path)
        };
        if s.workspace.collections.iter().any(|c| linked(c).is_some()) {
            self.write(&mut s, |ws| {
                for c in &mut ws.collections {
                    if let Some(mut link) = linked(c) {
                        link.spec.clone_from(&new);
                        set_collection_link(c, &link);
                    }
                }
                Ok(())
            })
            .await?;
        }
        Ok(new)
    }

    /// Moves the spec at `path` to the trash.
    pub async fn spec_delete(&self, path: &str) -> Result<(), EngineError> {
        let root = self.spec_root().await?;
        let bin = self
            .shared
            .trash
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        let path = path.to_owned();
        self.blocking(move || {
            Ok(sendrook_workspace::trash_spec(
                &root,
                &path,
                bin.as_deref(),
            )?)
        })
        .await?
    }

    /// Lint of `text`, on the blocking pool.
    pub async fn spec_lint(&self, text: String) -> Result<SpecLint, EngineError> {
        self.blocking(move || sendrook_spec::lint(&text)).await
    }

    /// Docs preview of `text`, on the blocking pool.
    pub async fn spec_doc(&self, text: String) -> Result<SpecDoc, EngineError> {
        Ok(self.blocking(move || sendrook_spec::doc(&text)).await??)
    }

    /// Every later change of a spec file on disk.
    pub fn subscribe_specs(&self) -> broadcast::Receiver<SpecChanged> {
        self.spec_events.subscribe()
    }

    /// Root of the open workspace.
    async fn spec_root(&self) -> Result<PathBuf, EngineError> {
        Ok(self.session().await?.root.clone())
    }

    /// Path → revision of the spec files this engine wrote last.
    fn spec_seen_lock(
        &self,
    ) -> std::sync::MutexGuard<'_, std::collections::BTreeMap<String, String>> {
        self.spec_seen
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
}
