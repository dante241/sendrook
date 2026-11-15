//! Sendrook workspace files (YAML on disk).
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod slug;

use std::cmp::Reverse;
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use sendrook_model::{
    Auth, CURRENT_FORMAT_VERSION, Collection, Diagnostic, Extra, Folder, Id, Item, ModelError,
    Request, RequestSettings, Workspace, from_yaml, to_yaml,
};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

pub const MANIFEST: &str = "sendrook.yaml";
const COLLECTIONS: &str = "collections";
const COLLECTION_META: &str = "_collection.yaml";
const FOLDER_META: &str = "_folder.yaml";
const REQ_EXT: &str = ".req.yaml";
const GITIGNORE_LINE: &str = ".sendrook/";

#[derive(Debug, thiserror::Error)]
pub enum WorkspaceError {
    #[error("{}:{line}:{column}: {message}", path.display())]
    Parse {
        path: PathBuf,
        line: u64,
        column: u64,
        message: String,
    },
    #[error("{}: {source}", path.display())]
    Io { path: PathBuf, source: io::Error },
    #[error(
        "workspace format_version {found} is newer than supported {supported}; opened read-only"
    )]
    FormatTooNew { found: u32, supported: u32 },
    #[error("{} not found", path.display())]
    NotFound { path: PathBuf },
}

impl WorkspaceError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::Parse { .. } => "workspace.parse",
            Self::Io { .. } => "workspace.io",
            Self::FormatTooNew { .. } => "workspace.format_too_new",
            Self::NotFound { .. } => "workspace.not_found",
        }
    }
}

/// Id → path (relative to the workspace root) of the file that holds it:
/// `*.req.yaml` for requests, `_folder.yaml` / `_collection.yaml` for containers.
#[derive(Debug, Clone, Default)]
pub struct FileIndex(BTreeMap<Id, PathBuf>);

#[derive(Debug, Clone)]
pub struct Opened {
    pub workspace: Workspace,
    pub file_index: FileIndex,
    pub read_only: bool,
    pub warnings: Vec<Diagnostic>,
}

/// `sendrook.yaml`: workspace meta + collection order.
#[derive(Serialize, Deserialize)]
struct ManifestFile {
    id: Id,
    name: String,
    format_version: u32,
    #[serde(default, skip_serializing_if = "is_default")]
    settings: RequestSettings,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    order: Vec<String>,
    #[serde(flatten)]
    extra: Extra,
}

/// `_collection.yaml` / `_folder.yaml`: container meta + child order.
#[derive(Serialize, Deserialize)]
struct NodeFile {
    id: Id,
    name: String,
    #[serde(default, skip_serializing_if = "is_default")]
    auth: Auth,
    #[serde(default, skip_serializing_if = "is_default")]
    settings: RequestSettings,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    order: Vec<String>,
    #[serde(flatten)]
    extra: Extra,
}

fn is_default<T: Default + PartialEq>(v: &T) -> bool {
    *v == T::default()
}

pub fn create(dir: &Path, name: &str) -> Result<Opened, WorkspaceError> {
    fs::create_dir_all(dir).map_err(|e| io_err(dir, e))?;
    let manifest = dir.join(MANIFEST);
    if manifest.exists() {
        return Err(io_err(&manifest, io::ErrorKind::AlreadyExists.into()));
    }
    let workspace = Workspace {
        id: Id::new(),
        name: name.into(),
        format_version: CURRENT_FORMAT_VERSION,
        settings: RequestSettings::default(),
        collections: vec![],
        extra: Extra::new(),
    };
    let mut file_index = FileIndex::default();
    save(&workspace, dir, &mut file_index)?;
    Ok(Opened {
        workspace,
        file_index,
        read_only: false,
        warnings: vec![],
    })
}

pub fn open(dir: &Path) -> Result<Opened, WorkspaceError> {
    let m: ManifestFile = read_yaml(&dir.join(MANIFEST))?;
    let mut l = Loader {
        root: dir,
        index: FileIndex::default(),
        seen: HashSet::new(),
        warnings: vec![],
    };
    let read_only = m.format_version > CURRENT_FORMAT_VERSION;
    if read_only {
        l.warnings.push(
            Diagnostic::new(
                "workspace.format_too_new",
                format!(
                    "format_version {} is newer than supported {CURRENT_FORMAT_VERSION}; opened read-only",
                    m.format_version
                ),
            )
            .arg("found", m.format_version.to_string()),
        );
    }
    let mut collections = vec![];
    for rel in l.children(Path::new(COLLECTIONS), &m.order, true)? {
        let n: NodeFile = read_yaml(&dir.join(&rel))?;
        if !l.claim(n.id, &rel) {
            continue;
        }
        let items = l.items(parent(&rel), &n.order)?;
        collections.push(Collection {
            id: n.id,
            name: n.name,
            auth: n.auth,
            settings: n.settings,
            items,
            extra: n.extra,
        });
    }
    Ok(Opened {
        workspace: Workspace {
            id: m.id,
            name: m.name,
            format_version: m.format_version,
            settings: m.settings,
            collections,
            extra: m.extra,
        },
        file_index: l.index,
        read_only,
        warnings: l.warnings,
    })
}

/// Reads one standalone `*.req.yaml`.
pub fn read_request_file(path: &Path) -> Result<Request, WorkspaceError> {
    read_yaml(path)
}

/// Writes `ws` under `dir`: only files whose bytes change, atomically; renames
/// and deletes only files `index` knows about. `index` is updated on success.
pub fn save(ws: &Workspace, dir: &Path, index: &mut FileIndex) -> Result<(), WorkspaceError> {
    if ws.format_version > CURRENT_FORMAT_VERSION {
        return Err(WorkspaceError::FormatTooNew {
            found: ws.format_version,
            supported: CURRENT_FORMAT_VERSION,
        });
    }
    let known: HashSet<String> = index.0.values().map(|p| lower(p)).collect();
    let mut plan = Plan {
        root: dir,
        old: index,
        known_dirs: index
            .0
            .values()
            .filter(|p| is_meta(p))
            .map(|p| lower(parent(p)))
            .collect(),
        known,
        new: FileIndex::default(),
        files: BTreeMap::new(),
    };
    let cdir = Path::new(COLLECTIONS);
    let order = plan.assign(
        cdir,
        ws.collections.iter().map(|c| (c.id, c.name.as_str(), true)),
    );
    for (c, slug) in ws.collections.iter().zip(&order) {
        let node = NodeFile {
            id: c.id,
            name: c.name.clone(),
            auth: c.auth.clone(),
            settings: c.settings.clone(),
            order: vec![],
            extra: c.extra.clone(),
        };
        plan.node(&cdir.join(slug), COLLECTION_META, node, &c.items)?;
    }
    let manifest = ManifestFile {
        id: ws.id,
        name: ws.name.clone(),
        format_version: ws.format_version,
        settings: ws.settings.clone(),
        order,
        extra: ws.extra.clone(),
    };
    plan.put(PathBuf::from(MANIFEST), &manifest)?;
    let (files, new) = (plan.files, plan.new);

    for (rel, text) in &files {
        write_if_changed(&dir.join(rel), text.as_bytes())?;
    }
    ensure_gitignore(dir)?;

    let keep: HashSet<String> = files.keys().map(|p| lower(p)).collect();
    let mut stale: Vec<&PathBuf> = index
        .0
        .values()
        .filter(|p| !keep.contains(&lower(p)))
        .collect();
    stale.sort_by_key(|p| (Reverse(p.components().count()), is_meta(p)));
    for rel in stale {
        let path = dir.join(rel);
        match fs::remove_file(&path) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(io_err(&path, e)),
        }
        if is_meta(rel) {
            // Only succeeds when empty: unknown user files are never removed.
            let _ = fs::remove_dir(parent(&path));
        }
    }
    *index = new;
    Ok(())
}

struct Plan<'a> {
    root: &'a Path,
    old: &'a FileIndex,
    known: HashSet<String>,
    known_dirs: HashSet<String>,
    new: FileIndex,
    files: BTreeMap<PathBuf, String>,
}

impl Plan<'_> {
    /// Container at directory `d`: children first, then its meta file with `order`.
    fn node(
        &mut self,
        d: &Path,
        meta: &str,
        mut node: NodeFile,
        items: &[Item],
    ) -> Result<(), WorkspaceError> {
        let order = self.assign(
            d,
            items.iter().map(|i| match i {
                Item::Folder(f) => (f.id, f.name.as_str(), true),
                Item::Request(r) => (r.id, r.name.as_str(), false),
            }),
        );
        for (item, slug) in items.iter().zip(&order) {
            match item {
                Item::Folder(f) => {
                    let child = NodeFile {
                        id: f.id,
                        name: f.name.clone(),
                        auth: f.auth.clone(),
                        settings: f.settings.clone(),
                        order: vec![],
                        extra: f.extra.clone(),
                    };
                    self.node(&d.join(slug), FOLDER_META, child, &f.items)?;
                }
                Item::Request(r) => {
                    let rel = d.join(format!("{slug}{REQ_EXT}"));
                    self.new.0.insert(r.id, rel.clone());
                    self.put(rel, r)?;
                }
            }
        }
        node.order = order;
        let rel = d.join(meta);
        self.new.0.insert(node.id, rel.clone());
        self.put(rel, &node)
    }

    fn put<T: Serialize>(&mut self, rel: PathBuf, v: &T) -> Result<(), WorkspaceError> {
        let text = to_yaml(v).map_err(|e| io_err(&self.root.join(&rel), io::Error::other(e)))?;
        self.files.insert(rel, text);
        Ok(())
    }

    /// Unique slugs for the children of `parent` (folders and requests share one
    /// namespace). Known items keep their file while its name still fits.
    fn assign<'n>(
        &self,
        parent_dir: &Path,
        children: impl Iterator<Item = (Id, &'n str, bool)>,
    ) -> Vec<String> {
        let children: Vec<_> = children.collect();
        let mut out: Vec<Option<String>> = vec![None; children.len()];
        let mut taken = HashSet::new();
        for (slot, (id, name, is_dir)) in out.iter_mut().zip(&children) {
            let Some(old) = self.old.0.get(id) else {
                continue;
            };
            let (old_parent, stem) = if *is_dir && is_meta(old) {
                let d = parent(old);
                (parent(d), d.file_name())
            } else if !*is_dir && !is_meta(old) {
                (parent(old), old.file_name())
            } else {
                continue;
            };
            let Some(stem) = stem.and_then(|s| s.to_str()) else {
                continue;
            };
            let stem = stem.strip_suffix(REQ_EXT).unwrap_or(stem);
            if old_parent == parent_dir
                && slug::is_variant(stem, &slug::slugify(name))
                && taken.insert(stem.to_string())
            {
                *slot = Some(stem.to_string());
            }
        }
        out.into_iter()
            .zip(&children)
            .map(|(slot, (_, name, _))| {
                slot.unwrap_or_else(|| {
                    let base = slug::slugify(name);
                    let mut s = base.clone();
                    let mut n = 1;
                    while taken.contains(&s) || self.occupied(parent_dir, &s) {
                        n += 1;
                        s = format!("{base}-{n}");
                    }
                    taken.insert(s.clone());
                    s
                })
            })
            .collect()
    }

    /// A file or directory with this slug exists on disk and is not ours.
    fn occupied(&self, parent_dir: &Path, slug: &str) -> bool {
        let file = parent_dir.join(format!("{slug}{REQ_EXT}"));
        let d = parent_dir.join(slug);
        (self.root.join(&file).exists() && !self.known.contains(&lower(&file)))
            || (self.root.join(&d).exists() && !self.known_dirs.contains(&lower(&d)))
    }
}

struct Loader<'a> {
    root: &'a Path,
    index: FileIndex,
    seen: HashSet<Id>,
    warnings: Vec<Diagnostic>,
}

impl Loader<'_> {
    fn items(&mut self, d: &Path, order: &[String]) -> Result<Vec<Item>, WorkspaceError> {
        let mut items = vec![];
        for rel in self.children(d, order, false)? {
            let path = self.root.join(&rel);
            if is_meta(&rel) {
                let n: NodeFile = read_yaml(&path)?;
                if !self.claim(n.id, &rel) {
                    continue;
                }
                let children = self.items(parent(&rel), &n.order)?;
                items.push(Item::Folder(Folder {
                    id: n.id,
                    name: n.name,
                    auth: n.auth,
                    settings: n.settings,
                    items: children,
                    extra: n.extra,
                }));
            } else {
                let r: Request = read_yaml(&path)?;
                if self.claim(r.id, &rel) {
                    items.push(Item::Request(r));
                }
            }
        }
        Ok(items)
    }

    /// Child files of `d` (meta files of sub-containers, request files): those in
    /// `order` first, then the rest sorted by name.
    fn children(
        &mut self,
        d: &Path,
        order: &[String],
        top: bool,
    ) -> Result<Vec<PathBuf>, WorkspaceError> {
        let abs = self.root.join(d);
        let meta = if top { COLLECTION_META } else { FOLDER_META };
        let mut found: BTreeMap<String, Vec<PathBuf>> = BTreeMap::new();
        let entries = match fs::read_dir(&abs) {
            Ok(rd) => rd,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(vec![]),
            Err(e) => return Err(io_err(&abs, e)),
        };
        for entry in entries {
            let entry = entry.map_err(|e| io_err(&abs, e))?;
            let Ok(name) = entry.file_name().into_string() else {
                continue;
            };
            if entry.path().join(meta).is_file() {
                found
                    .entry(name.clone())
                    .or_default()
                    .push(d.join(&name).join(meta));
            } else if let Some(stem) = name.strip_suffix(REQ_EXT).filter(|s| !top && !s.is_empty())
            {
                found
                    .entry(stem.to_string())
                    .or_default()
                    .push(d.join(&name));
            }
        }
        let mut out = vec![];
        for slug in order {
            match found.remove(slug) {
                Some(mut v) => {
                    v.sort();
                    out.extend(v);
                }
                None => self.warnings.push(
                    Diagnostic::new(
                        "workspace.order_missing_file",
                        format!("{}: order entry `{slug}` has no file", abs.display()),
                    )
                    .arg("path", abs.display().to_string())
                    .arg("entry", slug.clone()),
                ),
            }
        }
        for (_, mut v) in found {
            v.sort();
            out.extend(v);
        }
        Ok(out)
    }

    /// First file with an id wins; later duplicates are skipped with a warning.
    fn claim(&mut self, id: Id, rel: &Path) -> bool {
        if self.seen.insert(id) {
            self.index.0.insert(id, rel.to_path_buf());
            return true;
        }
        let path = self.root.join(rel);
        self.warnings.push(
            Diagnostic::new(
                "workspace.duplicate_id",
                format!("{}: duplicate id {id}, file ignored", path.display()),
            )
            .arg("path", path.display().to_string())
            .arg("id", id.to_string()),
        );
        false
    }
}

fn read_yaml<T: DeserializeOwned>(path: &Path) -> Result<T, WorkspaceError> {
    let text = fs::read_to_string(path).map_err(|e| io_err(path, e))?;
    from_yaml(&text).map_err(|e| match e {
        ModelError::Yaml {
            line,
            column,
            message,
        } => WorkspaceError::Parse {
            path: path.to_path_buf(),
            line,
            column,
            message,
        },
        other => WorkspaceError::Parse {
            path: path.to_path_buf(),
            line: 0,
            column: 0,
            message: other.to_string(),
        },
    })
}

fn write_if_changed(path: &Path, bytes: &[u8]) -> Result<(), WorkspaceError> {
    if fs::read(path).is_ok_and(|old| old == bytes) {
        return Ok(());
    }
    let dir = parent(path);
    fs::create_dir_all(dir).map_err(|e| io_err(dir, e))?;
    let mut tmp = tempfile::NamedTempFile::new_in(dir).map_err(|e| io_err(dir, e))?;
    tmp.write_all(bytes).map_err(|e| io_err(path, e))?;
    tmp.as_file().sync_all().map_err(|e| io_err(path, e))?;
    tmp.persist(path).map_err(|e| io_err(path, e.error))?;
    Ok(())
}

fn ensure_gitignore(dir: &Path) -> Result<(), WorkspaceError> {
    let path = dir.join(".gitignore");
    let mut text = match fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(io_err(&path, e)),
    };
    if text.lines().any(|l| l.trim() == GITIGNORE_LINE) {
        return Ok(());
    }
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    text.push_str(GITIGNORE_LINE);
    text.push('\n');
    write_if_changed(&path, text.as_bytes())
}

fn io_err(path: &Path, e: io::Error) -> WorkspaceError {
    let path = path.to_path_buf();
    if e.kind() == io::ErrorKind::NotFound {
        WorkspaceError::NotFound { path }
    } else {
        WorkspaceError::Io { path, source: e }
    }
}

fn is_meta(p: &Path) -> bool {
    p.file_name()
        .is_some_and(|n| n == FOLDER_META || n == COLLECTION_META)
}

fn parent(p: &Path) -> &Path {
    p.parent().unwrap_or(Path::new(""))
}

fn lower(p: &Path) -> String {
    p.to_string_lossy().to_lowercase()
}
