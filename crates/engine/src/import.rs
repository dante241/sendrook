//! Foreign files imported into the workspace: preview a batch of sources, then
//! commit the items picked by key.

mod walk;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use sendrook_import::{Imported, ImportedExample};
use sendrook_model::{
    Collection, Diagnostic, Example, ExampleBody, Folder, Id, ImportBatch, ImportFormat,
    ImportItem, ImportItemKind, ImportReport, ImportSource, Item, ParentRef, Request, SecretScope,
    Workspace,
};
use sendrook_workspace::BodySource;

use crate::console_redact::MASK;
use crate::ops::{items_mut, remove, remove_files};
use crate::trust::census_of;
use crate::{Engine, EngineError, Session, examples, leaks, plugins, sensitive, tree_of};
use sendrook_storage::secret_key;

use walk::Loaded;

/// The parsed batch waiting for its commit.
pub(crate) struct Pending {
    id: Id,
    sources: Vec<PendingSource>,
}

/// A parsed source and the key of each item it offers.
struct PendingSource {
    imported: Imported,
    keys: Vec<(String, Pick)>,
}

/// What an item key stands for inside its source.
#[derive(Clone, Copy, PartialEq)]
enum Pick {
    Collection(usize),
    Environment(usize),
    Globals,
}

impl Engine {
    /// Reads every path (folders walked, see [`walk`]) into one pending batch that
    /// replaces the previous one. Too many files or bytes fail before any file is read
    /// and keep the previous batch; a source that cannot be read or parsed is listed
    /// with its error.
    pub async fn import_preview_paths(
        &self,
        paths: Vec<PathBuf>,
    ) -> Result<ImportBatch, EngineError> {
        if paths.is_empty() {
            return Err(EngineError::ImportNoSources);
        }
        let inputs = count(paths.len());
        let importers = plugins::import::importers(self);
        let engine = self.share();
        let (loaded, warnings) = self
            .blocking(move || {
                let ask = |bytes: &[u8], name: &str| {
                    let read = plugins::import::read(&engine, &importers, bytes, name);
                    engine.handle.block_on(read)
                };
                walk::load(&paths, &ask)
            })
            .await??;
        self.pend(inputs, loaded, warnings).await
    }

    /// Parses `bytes` (format detected, `file_name` breaks ties; bytes no built-in
    /// format detects go to the enabled importer plugins) into a one-source pending
    /// batch; a parse error fails the call.
    pub async fn import_preview(
        &self,
        bytes: Vec<u8>,
        file_name: String,
    ) -> Result<ImportBatch, EngineError> {
        let name = file_name.clone();
        let (bytes, detected) = self
            .blocking(move || {
                let detected = sendrook_import::detect(&bytes, &file_name).map(|format| {
                    let imported = sendrook_import::parse_file(format, &bytes, &file_name);
                    imported.map(|imported| (format, imported))
                });
                (bytes, detected)
            })
            .await?;
        let (parsed, plugin) = match detected {
            Ok(parsed) => (parsed?, None),
            Err(e) => {
                let importers = plugins::import::importers(self);
                match plugins::import::read(self, &importers, &bytes, &name).await {
                    Some(read) => {
                        let (plugin, imported) = read?;
                        ((ImportFormat::Plugin, imported), Some(plugin))
                    }
                    None => return Err(e.into()),
                }
            }
        };
        let files = u32::from(!name.is_empty());
        let loaded = Loaded {
            path: String::new(),
            name,
            files,
            result: Ok(parsed),
            plugin,
        };
        self.pend(1, vec![loaded], vec![]).await
    }

    /// [`Engine::import_preview`] of pasted `text`.
    pub async fn import_preview_text(&self, text: String) -> Result<ImportBatch, EngineError> {
        self.import_preview(text.into_bytes(), String::new()).await
    }

    /// Turns read sources into the batch shown to the user and keeps it pending.
    async fn pend(
        &self,
        inputs: u32,
        loaded: Vec<Loaded>,
        warnings: Vec<Diagnostic>,
    ) -> Result<ImportBatch, EngineError> {
        let mut s = self.session().await?;
        let mut env_names: Vec<String> = s
            .workspace
            .environments
            .iter()
            .map(|e| e.name.clone())
            .collect();
        let id = Id::new();
        let mut batch = ImportBatch {
            id,
            inputs,
            sources: vec![],
            secret_names: vec![],
            warnings,
        };
        let mut pending = Pending {
            id,
            sources: vec![],
        };
        for (index, l) in loaded.into_iter().enumerate() {
            let (format, imported) = match l.result {
                Ok(parsed) => parsed,
                Err(error) => {
                    batch.sources.push(ImportSource {
                        path: l.path,
                        name: l.name,
                        files: l.files,
                        format: None,
                        error: Some(error),
                        items: vec![],
                        examples: 0,
                        scripts: 0,
                        secrets: 0,
                        warnings: vec![],
                        plugin: None,
                    });
                    continue;
                }
            };
            let (source, kept) = offer(index, format, imported, &mut env_names);
            for secret in &kept.imported.secrets {
                if !secret.value.is_empty() && !batch.secret_names.contains(&secret.key) {
                    batch.secret_names.push(secret.key.clone());
                }
            }
            batch.sources.push(ImportSource {
                path: l.path,
                name: l.name,
                files: l.files,
                plugin: l.plugin,
                ..source
            });
            pending.sources.push(kept);
        }
        s.import = Some(pending);
        Ok(batch)
    }

    /// Writes the items of the pending batch `id` whose keys are in `include` under
    /// `parent`: collections with their examples, environments and globals in one
    /// variables write, then the secret values of those items into the store and the
    /// example bodies. Nothing is written when the batch is stale, a key is unknown or
    /// none is given, the revision is old or the store cannot be opened.
    pub async fn import_commit(
        &self,
        id: Id,
        parent: ParentRef,
        include: Vec<String>,
        expected_vars_revision: u64,
    ) -> Result<ImportReport, EngineError> {
        let mut s = self.session().await?;
        let imported = match &s.import {
            Some(p) if p.id == id => p.select(&include)?,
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
            let mut paths = BTreeMap::new();
            request_paths(&c.items, &c.name, &mut paths);
            for r in requests(&c.items) {
                let location = paths.get(&r.id).cloned().unwrap_or_default();
                let found = leaks::scan(r, &r.auth).into_iter();
                leaks.extend(found.map(|i| i.diagnostic.arg("location", &location)));
            }
        }

        // Imported scripts are not vouched for: the next send with scripts asks again.
        // Before any file is written, so a failed settings write imports nothing.
        if census_of(&collections).total > 0 {
            self.untrust(&s)?;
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

        self.write_examples(&mut s, examples, &created).await?;

        warnings.extend(leaks);
        Ok(ImportReport {
            created,
            environments: created_envs,
            tree: tree_of(&s.root, &s.workspace, s.read_only),
            warnings,
        })
    }

    /// Writes the bodies of `examples` next to their requests, then the examples.
    /// On error the bodies written are removed and so are the `written` nodes the
    /// examples belong to (their write is rolled back).
    pub(crate) async fn write_examples(
        &self,
        s: &mut Session,
        examples: Vec<ImportedExample>,
        written: &[Id],
    ) -> Result<(), EngineError> {
        if examples.is_empty() {
            return Ok(());
        }
        let (root, index) = (s.root.clone(), s.index.clone());
        let bodies = self
            .blocking(move || write_bodies(&root, &index, examples))
            .await?;
        let saved = match bodies {
            Ok((saved, bodies)) => {
                let result = self
                    .write(s, |ws| {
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
                .write(s, |ws| {
                    written
                        .iter()
                        .try_for_each(|id| remove(ws, *id).map(|_| ()))
                })
                .await;
            return Err(err);
        }
        Ok(())
    }
}

fn count(len: usize) -> u32 {
    u32::try_from(len).unwrap_or(u32::MAX)
}

/// The items source `index` offers (keys unique in the batch), with HAR example
/// headers masked and environments renamed away from `env_names` (which grows).
fn offer(
    index: usize,
    format: ImportFormat,
    mut imported: Imported,
    env_names: &mut Vec<String>,
) -> (ImportSource, PendingSource) {
    if format == ImportFormat::Har {
        mask_examples(&mut imported);
    }
    let mut items = vec![];
    let mut keys = vec![];
    let mut offered = |key: String, pick: Pick, item: ImportItem| {
        keys.push((key, pick));
        items.push(item);
    };
    for (j, c) in imported.collections.iter().enumerate() {
        let (mut folders, mut requests) = (0, 0);
        tally(&c.items, &mut folders, &mut requests);
        let key = format!("{index}.c{j}");
        offered(
            key.clone(),
            Pick::Collection(j),
            ImportItem {
                key,
                kind: ImportItemKind::Collection,
                name: c.name.clone(),
                rename: None,
                folders,
                requests,
                variables: count(c.variables.len()),
                included_default: format != ImportFormat::Har,
            },
        );
    }
    for (j, env) in imported.environments.iter().enumerate() {
        let name = free_name(env_names, &env.name);
        let rename = (name != env.name).then(|| name.clone());
        if let Some(to) = &rename {
            imported.warnings.push(renamed(&env.name, to));
        }
        env_names.push(name);
        let key = format!("{index}.e{j}");
        offered(
            key.clone(),
            Pick::Environment(j),
            ImportItem {
                key,
                kind: ImportItemKind::Environment,
                name: env.name.clone(),
                rename,
                folders: 0,
                requests: 0,
                variables: count(env.variables.len()),
                included_default: true,
            },
        );
    }
    if !imported.globals.is_empty() {
        let key = format!("{index}.g");
        offered(
            key.clone(),
            Pick::Globals,
            ImportItem {
                key,
                kind: ImportItemKind::Globals,
                name: "Globals".into(),
                rename: None,
                folders: 0,
                requests: 0,
                variables: count(imported.globals.len()),
                included_default: true,
            },
        );
    }
    let source = ImportSource {
        path: String::new(),
        name: String::new(),
        files: 0,
        format: Some(format),
        error: None,
        items,
        examples: count(imported.examples.len()),
        scripts: census_of(&imported.collections).total,
        secrets: count(imported.secrets.len()),
        warnings: imported.warnings.clone(),
        plugin: None,
    };
    (source, PendingSource { imported, keys })
}

fn tally(items: &[Item], folders: &mut u32, requests: &mut u32) {
    for item in items {
        match item {
            Item::Folder(f) => {
                *folders += 1;
                tally(&f.items, folders, requests);
            }
            Item::Request(_) => *requests += 1,
        }
    }
}

fn renamed(from: &str, to: &str) -> Diagnostic {
    Diagnostic::new(
        "import.env_renamed",
        format!("environment {from} imported as {to}"),
    )
    .arg("from", from)
    .arg("to", to)
}

/// Replaces literal values of sensitive response headers in the examples of a HAR
/// import with `***`, one `import.credential_masked` each (browser captures hold
/// live session cookies).
fn mask_examples(imported: &mut Imported) {
    let mut paths = BTreeMap::new();
    for c in &imported.collections {
        request_paths(&c.items, &c.name, &mut paths);
    }
    for ImportedExample { example, .. } in &mut imported.examples {
        let Some(path) = paths.get(&example.request_id) else {
            continue;
        };
        let location = format!("{path} / {}", example.name);
        for (name, value) in &mut example.response.headers {
            let sensitive = sensitive::HEADERS
                .iter()
                .any(|h| h.eq_ignore_ascii_case(name));
            if !sensitive || value.is_empty() || value.contains(MASK) || value.contains("{{") {
                continue;
            }
            *value = MASK.into();
            imported.warnings.push(
                Diagnostic::new(
                    "import.credential_masked",
                    format!("{location}: header {name} written as ***"),
                )
                .arg("location", &location)
                .arg("header", name.as_str()),
            );
        }
    }
}

/// `<collection> / <folder>… / <request>` of every request under `items`.
pub(crate) fn request_paths(items: &[Item], prefix: &str, out: &mut BTreeMap<Id, String>) {
    for item in items {
        match item {
            Item::Folder(f) => request_paths(&f.items, &format!("{prefix} / {}", f.name), out),
            Item::Request(r) => {
                out.insert(r.id, format!("{prefix} / {}", r.name));
            }
        }
    }
}

impl Pending {
    /// The items of `include` (with their examples and the secrets of their scopes)
    /// as one import; fails when `include` is empty or names an unknown key.
    fn select(&self, include: &[String]) -> Result<Imported, EngineError> {
        if include.is_empty() {
            return Err(EngineError::ImportNothingSelected);
        }
        let known = |key: &String| {
            self.sources
                .iter()
                .any(|s| s.keys.iter().any(|k| &k.0 == key))
        };
        if let Some(key) = include.iter().find(|k| !known(k)) {
            return Err(EngineError::ImportUnknownItem { key: key.clone() });
        }
        let mut out = Imported::default();
        for source in &self.sources {
            let picks: Vec<Pick> = source
                .keys
                .iter()
                .filter(|(key, _)| include.contains(key))
                .map(|(_, pick)| *pick)
                .collect();
            if !picks.is_empty() {
                source.select_into(&picks, &mut out);
            }
        }
        Ok(out)
    }
}

impl PendingSource {
    fn select_into(&self, picks: &[Pick], out: &mut Imported) {
        let src = &self.imported;
        // Ids of the picked collections and everything inside them.
        let mut ids = BTreeSet::new();
        for (j, c) in src.collections.iter().enumerate() {
            if picks.contains(&Pick::Collection(j)) {
                ids.insert(c.id);
                item_ids(&c.items, &mut ids);
                out.collections.push(c.clone());
            }
        }
        let mut env_ids = BTreeSet::new();
        for (j, env) in src.environments.iter().enumerate() {
            if picks.contains(&Pick::Environment(j)) {
                env_ids.insert(env.id);
                out.environments.push(env.clone());
            }
        }
        let globals = picks.contains(&Pick::Globals);
        if globals {
            out.globals.extend(src.globals.iter().cloned());
        }
        out.examples.extend(
            src.examples
                .iter()
                .filter(|e| ids.contains(&e.example.request_id))
                .cloned(),
        );
        out.secrets.extend(
            src.secrets
                .iter()
                .filter(|s| !s.value.is_empty())
                .filter(|s| match &s.scope {
                    SecretScope::Globals => globals,
                    SecretScope::Environment { id } => env_ids.contains(id),
                    SecretScope::Collection { id } | SecretScope::Folder { id } => ids.contains(id),
                    SecretScope::ClientCert { .. }
                    | SecretScope::Proxy { .. }
                    | SecretScope::Ai { .. }
                    | SecretScope::McpServer => true,
                })
                .cloned(),
        );
    }
}

fn item_ids(items: &[Item], ids: &mut BTreeSet<Id>) {
    for item in items {
        match item {
            Item::Folder(f) => {
                ids.insert(f.id);
                item_ids(&f.items, ids);
            }
            Item::Request(r) => {
                ids.insert(r.id);
            }
        }
    }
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
        scripts: Default::default(),
    }
}

/// A free name for an environment of `ws` (see [`free_name`]).
fn free_env_name(ws: &Workspace, name: &str) -> String {
    let names: Vec<String> = ws.environments.iter().map(|e| e.name.clone()).collect();
    free_name(&names, name)
}

/// `name`, or `name (n)` with the smallest `n ≥ 2` not in `names` (names compare
/// case-insensitively).
fn free_name(names: &[String], name: &str) -> String {
    let taken = |candidate: &str| {
        let lower = candidate.to_lowercase();
        names.iter().any(|n| n.to_lowercase() == lower)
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
