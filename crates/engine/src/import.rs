//! Foreign files imported into the workspace: preview, then commit.

use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

use sendrook_import::{Imported, ImportedExample};
use sendrook_model::{
    Collection, Diagnostic, Example, ExampleBody, Folder, Id, ImportFormat, ImportPreview,
    ImportReport, Item, ParentRef, Request, SecretScope, Workspace,
};
use sendrook_workspace::BodySource;

use crate::ops::{items_mut, remove, remove_files};
use crate::secrets::secret_key;
use crate::{Engine, EngineError, examples, leaks, tree_of};

/// Largest file `import_preview_file` reads (50 MiB).
const LIMIT: u64 = 52_428_800;

/// The parsed import waiting for its commit.
pub(crate) struct Pending {
    id: Id,
    imported: Imported,
}

impl Engine {
    /// Parses `bytes` (format detected, `file_name` breaks ties) and keeps the
    /// result pending under the returned preview id.
    pub async fn import_preview(
        &self,
        bytes: Vec<u8>,
        file_name: String,
    ) -> Result<ImportPreview, EngineError> {
        let (format, imported) = self
            .blocking(move || {
                let format = sendrook_import::detect(&bytes, &file_name)?;
                Ok::<_, EngineError>((format, sendrook_import::parse(format, &bytes)?))
            })
            .await??;
        let preview = preview_of(Id::new(), format, &imported);
        self.session().await?.import = Some(Pending {
            id: preview.id,
            imported,
        });
        Ok(preview)
    }

    /// [`Engine::import_preview`] of the file at `path`.
    pub async fn import_preview_file(&self, path: PathBuf) -> Result<ImportPreview, EngineError> {
        let file_name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let bytes = self.blocking(move || read_limited(&path)).await??;
        self.import_preview(bytes, file_name).await
    }

    /// [`Engine::import_preview`] of pasted `text`.
    pub async fn import_preview_text(&self, text: String) -> Result<ImportPreview, EngineError> {
        self.import_preview(text.into_bytes(), String::new()).await
    }

    /// Writes the pending preview `id` under `parent`: the tree, environments and
    /// globals in one variables write, then secret values into the store and
    /// example bodies. Nothing is written when the preview is stale, the revision
    /// is old or the store cannot be opened.
    pub async fn import_commit(
        &self,
        id: Id,
        parent: ParentRef,
        expected_vars_revision: u64,
    ) -> Result<ImportReport, EngineError> {
        let mut s = self.session().await?;
        let imported = match &s.import {
            Some(p) if p.id == id => p.imported.clone(),
            _ => return Err(EngineError::ImportPreviewExpired),
        };
        self.refresh(&mut s).await?;
        if expected_vars_revision != s.vars_revision {
            return Err(EngineError::StaleVarsRevision);
        }
        let Imported {
            collections,
            environments,
            globals,
            examples,
            secrets,
            mut warnings,
        } = imported;

        // Existing globals win, and so do their secret values.
        let ws_id = s.workspace.id;
        let kept = |scope: &SecretScope, key: &str| {
            matches!(scope, SecretScope::Globals)
                && s.workspace.variables.iter().any(|v| v.key == key)
        };
        let secrets: Vec<(String, String)> = secrets
            .into_iter()
            .filter(|x| !kept(&x.scope, &x.key))
            .map(|x| (secret_key(&ws_id, &x.scope, &x.key), x.value))
            .collect();
        let store = self.secret_store(&s.root);
        if let Some((key, _)) = secrets.first() {
            let (store, key) = (store.clone(), key.clone());
            self.blocking(move || store.get(&key).map(|_| ())).await??;
        }

        let mut leaks = vec![];
        for c in &collections {
            for r in requests(&c.items) {
                leaks.extend(leaks::scan(r, &r.auth).into_iter().map(|i| i.diagnostic));
            }
        }

        let mut created = vec![];
        let mut created_envs = vec![];
        self.write_vars(&mut s, expected_vars_revision, |ws| {
            for c in collections {
                created.push(c.id);
                match parent {
                    ParentRef::Workspace => ws.collections.push(c),
                    ParentRef::Collection(p) | ParentRef::Folder(p) => items_mut(ws, p)
                        .ok_or(EngineError::NotFound(p))?
                        .push(Item::Folder(folder_of(c))),
                }
            }
            for mut env in environments {
                let name = free_env_name(ws, &env.name);
                if name != env.name {
                    warnings.push(
                        Diagnostic::new(
                            "import.env_renamed",
                            format!("environment {} imported as {name}", env.name),
                        )
                        .arg("from", &env.name)
                        .arg("to", &name),
                    );
                    env.name = name;
                }
                created_envs.push(env.id);
                ws.environments.push(env);
            }
            for g in globals {
                if ws.variables.iter().any(|v| v.key == g.key) {
                    warnings.push(
                        Diagnostic::new(
                            "import.global_exists",
                            format!("global {} already exists; kept", g.key),
                        )
                        .arg("key", &g.key),
                    );
                } else {
                    ws.variables.push(g);
                }
            }
            Ok(())
        })
        .await?;
        s.import = None;
        self.publish_vars(&s);

        if !secrets.is_empty() {
            self.blocking(move || secrets.iter().try_for_each(|(k, v)| store.set(k, v)))
                .await??;
        }

        if !examples.is_empty() {
            let (root, index) = (s.root.clone(), s.index.clone());
            let written = self
                .blocking(move || write_bodies(&root, &index, examples))
                .await?;
            let saved = match written {
                Ok((saved, bodies)) => {
                    let result = self
                        .write(&mut s, |ws| {
                            ws.examples.extend(saved.into_iter().map(|e| (e.id, e)));
                            Ok(())
                        })
                        .await;
                    if result.is_err() {
                        remove_files(&bodies);
                    }
                    result
                }
                Err(e) => Err(e.into()),
            };
            if let Err(err) = saved {
                let _ = self
                    .write(&mut s, |ws| {
                        created
                            .iter()
                            .try_for_each(|id| remove(ws, *id).map(|_| ()))
                    })
                    .await;
                return Err(err);
            }
        }

        warnings.extend(leaks);
        Ok(ImportReport {
            created,
            environments: created_envs,
            tree: tree_of(&s.root, &s.workspace, s.read_only),
            warnings,
        })
    }
}

/// The counts of `imported`.
fn preview_of(id: Id, format: ImportFormat, imported: &Imported) -> ImportPreview {
    fn count(items: &[Item], folders: &mut u32, requests: &mut u32) {
        for item in items {
            match item {
                Item::Folder(f) => {
                    *folders += 1;
                    count(&f.items, folders, requests);
                }
                Item::Request(_) => *requests += 1,
            }
        }
    }
    let (mut folders, mut requests) = (0, 0);
    for c in &imported.collections {
        count(&c.items, &mut folders, &mut requests);
    }
    let n = |len: usize| u32::try_from(len).unwrap_or(u32::MAX);
    ImportPreview {
        id,
        format,
        collections: n(imported.collections.len()),
        folders,
        requests,
        environments: n(imported.environments.len()),
        globals: n(imported.globals.len()),
        examples: n(imported.examples.len()),
        secrets: n(imported.secrets.len()),
        warnings: imported.warnings.clone(),
    }
}

/// The bytes of the file at `path`, at most [`LIMIT`].
fn read_limited(path: &Path) -> Result<Vec<u8>, EngineError> {
    let unreadable = || EngineError::ImportUnreadable {
        path: path.display().to_string(),
    };
    let file = File::open(path).map_err(|_| unreadable())?;
    let too_large = EngineError::ImportTooLarge { limit: LIMIT };
    if file.metadata().map_err(|_| unreadable())?.len() > LIMIT {
        return Err(too_large);
    }
    let mut bytes = Vec::new();
    file.take(LIMIT + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| unreadable())?;
    if bytes.len() as u64 > LIMIT {
        return Err(too_large);
    }
    Ok(bytes)
}

/// Collection `c` as a folder (D12: under a collection or folder).
fn folder_of(c: Collection) -> Folder {
    Folder {
        id: c.id,
        name: c.name,
        auth: c.auth,
        settings: c.settings,
        description: c.description,
        variables: c.variables,
        headers: c.headers,
        items: c.items,
        extra: c.extra,
    }
}

/// `name`, or `name (n)` with the smallest `n ≥ 2` no environment uses
/// (names compare case-insensitively).
fn free_env_name(ws: &Workspace, name: &str) -> String {
    let taken = |candidate: &str| {
        let lower = candidate.to_lowercase();
        ws.environments
            .iter()
            .any(|e| e.name.to_lowercase() == lower)
    };
    if !taken(name) {
        return name.to_owned();
    }
    (2..)
        .map(|n| format!("{name} ({n})"))
        .find(|c| !taken(c))
        .unwrap_or_else(|| name.to_owned())
}

fn requests(items: &[Item]) -> Vec<&Request> {
    let mut out = vec![];
    for item in items {
        match item {
            Item::Folder(f) => out.extend(requests(&f.items)),
            Item::Request(r) => out.push(r),
        }
    }
    out
}

/// Writes each example body where its request's examples live; returns the
/// examples pointing at them and the files written.
fn write_bodies(
    root: &Path,
    index: &sendrook_workspace::FileIndex,
    imported: Vec<ImportedExample>,
) -> Result<(Vec<Example>, Vec<PathBuf>), sendrook_workspace::WorkspaceError> {
    let (mut saved, mut bodies) = (vec![], vec![]);
    for ImportedExample { mut example, body } in imported {
        let Some((_, rel)) = sendrook_workspace::example_rel_paths(root, index, &example) else {
            continue;
        };
        if let Err(e) = sendrook_workspace::write_example_body(root, &rel, BodySource::Bytes(&body))
        {
            remove_files(&bodies);
            return Err(e);
        }
        bodies.push(root.join(&rel));
        example.response.body = ExampleBody::File {
            path: examples::slash(&rel),
        };
        saved.push(example);
    }
    Ok((saved, bodies))
}
