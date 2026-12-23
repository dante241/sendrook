//! Sendrook workspace files (YAML on disk).
#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

pub mod conflict;
mod slug;
pub mod specs;
pub mod templates;
mod trash;
mod watch;

pub use slug::slugify;
pub use specs::{
    SPEC_FILE_LIMIT, SPECS_DIR, SpecFile, create_spec, is_spec_file, list_specs, read_spec,
    rename_spec, spec_revision, trash_spec, write_spec,
};
pub use templates::{
    REQUEST_TEMPLATE_EXT, SNIPPET_EXT, TEMPLATES_DIR, is_template_file, list_templates,
    read_template, rename_template, template_revision, trash_template, write_template,
};
pub use trash::{OsTrash, TrashBin};
pub use watch::{WatchHandle, watch};

#[cfg(any(test, feature = "fault-injection"))]
use std::cell::Cell;
use std::cmp::Reverse;
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::hash::{DefaultHasher, Hasher};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use sendrook_model::{
    Auth, Body, CREATE_FORMAT_VERSION, CURRENT_FORMAT_VERSION, Collection, Diagnostic, Environment,
    Example, ExampleBody, Extra, Folder, Id, Item, KeyValue, LocalState, ModelError, Request,
    RequestKind, RequestSettings, Scripts, Variable, Workspace, from_yaml, to_yaml,
};
use serde::de::{DeserializeOwned, IgnoredAny};
use serde::{Deserialize, Serialize};

pub const MANIFEST: &str = "sendrook.yaml";
const COLLECTIONS: &str = "collections";
const COLLECTION_META: &str = "_collection.yaml";
const FOLDER_META: &str = "_folder.yaml";
const REQ_EXT: &str = ".req.yaml";
const EXAMPLE_EXT: &str = ".example.yaml";
const BODY_EXT: &str = ".example.body";
/// Manifest format version a workspace with saved examples needs.
const EXAMPLE_FORMAT_VERSION: u32 = 2;
/// Manifest format version a workspace with variables, container headers or
/// environments needs.
const VARS_FORMAT_VERSION: u32 = 3;
/// Manifest format version a workspace with secret variables or an auth other
/// than `Inherit`/`None` needs.
pub const AUTH_FORMAT_VERSION: u32 = 4;
/// Manifest format version a workspace with a non-empty script block needs.
const SCRIPTS_FORMAT_VERSION: u32 = 5;
/// Manifest format version a workspace with a request assertion row needs.
const ASSERTIONS_FORMAT_VERSION: u32 = 6;
/// Manifest format version a workspace with a non-HTTP request or a GraphQL
/// body needs.
pub const PROTOCOLS_FORMAT_VERSION: u32 = 7;
/// Manifest format version a workspace with a gRPC or MCP request needs
/// (the `min_format_version` of those kinds).
pub const RPC_FORMAT_VERSION: u32 = 8;
/// Manifest format version a workspace with a Socket.IO request or a request with a
/// `graphql_ws` block needs.
pub const WS_DIALECTS_FORMAT_VERSION: u32 = 9;
/// Manifest format version a workspace with an MQTT or SOAP request needs (the
/// `min_format_version` of those kinds).
pub const MQTT_SOAP_FORMAT_VERSION: u32 = 10;
/// Manifest format version a workspace with a plugin auth (`type: plugin`) needs.
pub const PLUGIN_FORMAT_VERSION: u32 = 11;
/// Directory of `<slug>.env.yaml` environment files, under the root.
pub const ENVIRONMENTS_DIR: &str = "environments";
pub const ENV_EXT: &str = ".env.yaml";
const LOCAL_DIR: &str = ".sendrook";
const LOCAL_FILE: &str = "local.yaml";
/// Lines `.gitignore` must hold: local UI state and the workspace `.env` secrets.
const GITIGNORE_LINES: [&str; 2] = [".sendrook/", ".env"];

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
    #[error("refusing to write format_version {found} (supported {supported})")]
    FormatTooNew { found: u32, supported: u32 },
    #[error("{} not found", path.display())]
    NotFound { path: PathBuf },
    #[error("{}: cannot serialize: {message}", path.display())]
    Serialize { path: PathBuf, message: String },
    #[error("spec {path} not found")]
    SpecNotFound { path: String },
    #[error("{path} is not a file inside the specs folder")]
    SpecPathInvalid { path: String },
    #[error("a spec named {path} already exists")]
    SpecExists { path: String },
    #[error("{path} changed on disk")]
    SpecChangedOnDisk { path: String },
    #[error("the spec is too large ({bytes} bytes, limit {max})")]
    SpecTooLarge { bytes: u64, max: u64 },
    #[error("{path} is not UTF-8 text")]
    SpecNotUtf8 { path: String },
    #[error("Template {path} does not exist.")]
    TemplateNotFound { path: String },
    #[error("{path} is not a template file in this workspace.")]
    TemplatePathInvalid { path: String },
    #[error("A template named “{name}” already exists.")]
    TemplateExists { name: String },
    #[error("“{name}” cannot be used as a template name.")]
    TemplateNameInvalid { name: String },
    #[error("Snippet “{name}” has no headers and no body.")]
    TemplateSnippetEmpty { name: String },
    #[error("Template {path} could not be read.")]
    TemplateParse { path: String },
}

impl WorkspaceError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::Parse { .. } => "workspace.parse",
            Self::Io { .. } => "workspace.io",
            Self::FormatTooNew { .. } => "workspace.format_too_new",
            Self::NotFound { .. } => "workspace.not_found",
            Self::Serialize { .. } => "workspace.serialize",
            Self::SpecNotFound { .. } => "spec.not_found",
            Self::SpecPathInvalid { .. } => "spec.path_invalid",
            Self::SpecExists { .. } => "spec.exists",
            Self::SpecChangedOnDisk { .. } => "spec.changed_on_disk",
            Self::SpecTooLarge { .. } => "spec.too_large",
            Self::SpecNotUtf8 { .. } => "spec.not_utf8",
            Self::TemplateNotFound { .. } => "request_template.not_found",
            Self::TemplatePathInvalid { .. } => "request_template.path_invalid",
            Self::TemplateExists { .. } => "request_template.exists",
            Self::TemplateNameInvalid { .. } => "request_template.name_invalid",
            Self::TemplateSnippetEmpty { .. } => "request_template.snippet_empty",
            Self::TemplateParse { .. } => "request_template.parse",
        }
    }

    /// Values the localized message interpolates.
    pub fn args(&self) -> BTreeMap<String, String> {
        let pairs: Vec<(&str, String)> = match self {
            Self::Parse {
                path,
                line,
                column,
                message,
            } => vec![
                ("path", path.display().to_string()),
                ("line", line.to_string()),
                ("column", column.to_string()),
                ("message", message.clone()),
            ],
            Self::Io { path, source } => vec![
                ("path", path.display().to_string()),
                ("message", source.to_string()),
            ],
            Self::FormatTooNew { found, supported } => vec![
                ("found", found.to_string()),
                ("supported", supported.to_string()),
            ],
            Self::NotFound { path } => vec![("path", path.display().to_string())],
            Self::Serialize { path, message } => vec![
                ("path", path.display().to_string()),
                ("message", message.clone()),
            ],
            Self::SpecNotFound { path }
            | Self::SpecPathInvalid { path }
            | Self::SpecExists { path }
            | Self::SpecChangedOnDisk { path }
            | Self::SpecNotUtf8 { path }
            | Self::TemplateNotFound { path }
            | Self::TemplatePathInvalid { path }
            | Self::TemplateParse { path } => vec![("path", path.clone())],
            Self::TemplateExists { name }
            | Self::TemplateNameInvalid { name }
            | Self::TemplateSnippetEmpty { name } => vec![("name", name.clone())],
            Self::SpecTooLarge { bytes, max } => {
                vec![("bytes", bytes.to_string()), ("max", max.to_string())]
            }
        };
        pairs.into_iter().map(|(k, v)| (k.to_owned(), v)).collect()
    }
}

/// Id → path (relative to the workspace root) of the file that holds it:
/// `*.req.yaml` for requests, `_folder.yaml` / `_collection.yaml` for containers,
/// `*.example.yaml` for examples, `environments/*.env.yaml` for environments;
/// then example id → body file it owns.
/// Also keeps a fingerprint of every file as last read or written, to tell
/// when someone else changed it ([`changed_on_disk`]), and the manifest's
/// `format_version` as last read or written.
#[derive(Debug, Clone, Default)]
pub struct FileIndex(
    BTreeMap<Id, PathBuf>,
    BTreeMap<PathBuf, u64>,
    BTreeMap<Id, PathBuf>,
    u32,
);

impl FileIndex {
    /// `format_version` of the manifest as last read or written.
    pub fn format_version(&self) -> u32 {
        self.3
    }

    /// Path of the item's file, relative to the workspace root.
    pub fn path(&self, id: Id) -> Option<&Path> {
        self.0.get(&id).map(PathBuf::as_path)
    }

    /// Every YAML file as last read or written, relative to the workspace root.
    pub fn files(&self) -> impl Iterator<Item = &Path> {
        self.1.keys().map(PathBuf::as_path)
    }
}

/// Whether a file `index` read or wrote under `dir` has since been changed or
/// removed by someone else, so writing the model now would lose that change.
pub fn changed_on_disk(dir: &Path, index: &FileIndex) -> bool {
    index
        .1
        .iter()
        .any(|(rel, seen)| fs::read(dir.join(rel)).map_or(true, |b| fingerprint(&b) != *seen))
}

fn fingerprint(bytes: &[u8]) -> u64 {
    let mut h = DefaultHasher::new();
    h.write(bytes);
    h.finish()
}

#[derive(Debug, Clone)]
pub struct Opened {
    pub workspace: Workspace,
    pub file_index: FileIndex,
    pub read_only: bool,
    pub warnings: Vec<Diagnostic>,
}

/// `sendrook.yaml`: workspace meta, global variables + collection order.
#[derive(Serialize, Deserialize)]
struct ManifestFile {
    id: Id,
    name: String,
    format_version: u32,
    #[serde(default, skip_serializing_if = "RequestSettings::is_empty")]
    settings: RequestSettings,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    default_env: Option<Id>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    variables: Vec<Variable>,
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
    #[serde(default, skip_serializing_if = "Auth::is_inherit")]
    auth: Auth,
    #[serde(default, skip_serializing_if = "RequestSettings::is_empty")]
    settings: RequestSettings,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    variables: Vec<Variable>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    headers: Vec<KeyValue>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    description: String,
    #[serde(default, skip_serializing_if = "Scripts::is_empty")]
    scripts: Scripts,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    order: Vec<String>,
    #[serde(flatten)]
    extra: Extra,
}

pub fn create(dir: &Path, name: &str) -> Result<Opened, WorkspaceError> {
    fs::create_dir_all(dir).map_err(|e| io_err(dir, e))?;
    let manifest = dir.join(MANIFEST);
    if manifest.exists() {
        return Err(io_err(&manifest, io::ErrorKind::AlreadyExists.into()));
    }
    let workspace = Workspace {
        variables: vec![],
        environments: vec![],
        id: Id::new(),
        name: name.into(),
        format_version: CREATE_FORMAT_VERSION,
        settings: RequestSettings::default(),
        default_env: None,
        collections: vec![],
        examples: Default::default(),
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
    let mut l = Loader {
        root: dir,
        index: FileIndex::default(),
        seen: HashSet::new(),
        warnings: vec![],
        examples: vec![],
    };
    // A missing manifest means "no workspace at `dir`": report the directory.
    let mut m: ManifestFile = match l.read(Path::new(MANIFEST)) {
        Err(WorkspaceError::NotFound { .. }) => {
            return Err(WorkspaceError::NotFound {
                path: dir.to_path_buf(),
            });
        }
        r => r?,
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
            .arg("found", m.format_version.to_string())
            .arg("supported", CURRENT_FORMAT_VERSION.to_string()),
        );
    }
    l.scrub_secrets(&mut m.variables, Path::new(MANIFEST));
    let mut collections = vec![];
    for rel in l.children(Path::new(COLLECTIONS), &m.order, true)? {
        let mut n: NodeFile = l.read(&rel)?;
        if !l.claim(n.id, &rel) {
            continue;
        }
        l.scrub_secrets(&mut n.variables, &rel);
        l.warn_kept(&n.scripts, &rel);
        let items = l.items(parent(&rel), &n.order)?;
        collections.push(Collection {
            variables: n.variables,
            headers: n.headers,
            id: n.id,
            name: n.name,
            auth: n.auth,
            settings: n.settings,
            description: n.description,
            items,
            extra: n.extra,
            scripts: n.scripts,
        });
    }
    let examples = l.examples()?;
    let environments = l.environments()?;
    l.index.3 = m.format_version;
    Ok(Opened {
        workspace: Workspace {
            variables: m.variables,
            environments,
            id: m.id,
            name: m.name,
            format_version: m.format_version,
            settings: m.settings,
            default_env: m.default_env,
            collections,
            examples,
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
/// Dropped files are deleted directly; see [`save_with`] for a Trash.
pub fn save(ws: &Workspace, dir: &Path, index: &mut FileIndex) -> Result<(), WorkspaceError> {
    save_with(ws, dir, index, None).map(|_| ())
}

/// [`save`] handing the known files it drops to `bin` once the new state is
/// written. A failing bin falls back to deleting them, with one
/// `workspace.trash_unavailable` warning per file deleted that way (returned);
/// when a file cannot be deleted either, the files already handed over are
/// written back before the error is returned.
pub fn save_with(
    ws: &Workspace,
    dir: &Path,
    index: &mut FileIndex,
    bin: Option<&dyn TrashBin>,
) -> Result<Vec<Diagnostic>, WorkspaceError> {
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
        same: HashSet::new(),
    };
    let cdir = Path::new(COLLECTIONS);
    let order = plan.assign(
        cdir,
        REQ_EXT,
        ws.collections.iter().map(|c| (c.id, c.name.as_str(), true)),
    );
    for (c, slug) in ws.collections.iter().zip(&order) {
        let node = NodeFile {
            id: c.id,
            name: c.name.clone(),
            auth: c.auth.clone(),
            settings: c.settings.clone(),
            variables: on_disk(&c.variables),
            headers: c.headers.clone(),
            description: c.description.clone(),
            scripts: c.scripts.clone(),
            order: vec![],
            extra: c.extra.clone(),
        };
        plan.node(&cdir.join(slug), COLLECTION_META, node, &c.items)?;
    }
    plan.examples(&ws.examples)?;
    plan.environments(&ws.environments)?;
    // A build that ignores example or variable files must not write this workspace.
    let mut format_version = ws.format_version.max(index.3);
    if !ws.examples.is_empty() {
        format_version = format_version.max(EXAMPLE_FORMAT_VERSION);
    }
    if uses_vars(ws) {
        format_version = format_version.max(VARS_FORMAT_VERSION);
    }
    if uses_auth(ws) || uses_secrets(ws) {
        format_version = format_version.max(AUTH_FORMAT_VERSION);
    }
    if uses_scripts(ws) {
        format_version = format_version.max(SCRIPTS_FORMAT_VERSION);
    }
    if uses_assertions(ws) {
        format_version = format_version.max(ASSERTIONS_FORMAT_VERSION);
    }
    if uses_protocols(ws) {
        format_version = format_version.max(PROTOCOLS_FORMAT_VERSION);
    }
    if let Some(v) = kinds_format_version(ws) {
        format_version = format_version.max(v);
    }
    if uses_graphql_ws(ws) {
        format_version = format_version.max(WS_DIALECTS_FORMAT_VERSION);
    }
    if uses_plugin_auth(ws) {
        format_version = format_version.max(PLUGIN_FORMAT_VERSION);
    }
    let manifest = ManifestFile {
        id: ws.id,
        name: ws.name.clone(),
        format_version,
        settings: ws.settings.clone(),
        default_env: ws.default_env,
        variables: on_disk(&ws.variables),
        order,
        extra: ws.extra.clone(),
    };
    plan.put(PathBuf::from(MANIFEST), &manifest)?;
    let (files, same, mut new) = (plan.files, plan.same, plan.new);
    new.3 = format_version;

    // Containers whose meta file left them; removed at the end if empty.
    let mut vacated: Vec<PathBuf> = vec![];
    // Moves (renames, including case-only ones) first, so git sees a move. A move
    // never lands on the current file of another item that has not moved yet.
    // When only such moves are left (a cycle), one source steps aside to a temp
    // name that `open` still loads, so a save interrupted here loses no file.
    // An environment moving to a path no indexed file holds is written there
    // first and its old file removed last, so every path keeps old or new bytes.
    let owned: HashSet<String> = index.0.values().map(|p| lower(p)).collect();
    let (mut moves, env_moves): (Vec<(Id, PathBuf, &PathBuf)>, Vec<_>) =
        [(&index.0, &new.0), (&index.2, &new.2)]
            .into_iter()
            .flat_map(|(old_map, new_map)| {
                old_map.iter().filter_map(|(id, old)| {
                    new_map
                        .get(id)
                        .filter(|p| *p != old)
                        .map(|to| (*id, old.clone(), to))
                })
            })
            .filter(|(_, old, _)| dir.join(old).is_file())
            .partition(|(_, old, to)| !is_env(old) || owned.contains(&lower(to)));
    let mut pending: HashSet<String> = moves.iter().map(|(_, old, _)| lower(old)).collect();
    while !moves.is_empty() {
        let before = moves.len();
        let mut blocked = vec![];
        for (id, old, to) in moves {
            pending.remove(&lower(&old));
            if pending.contains(&lower(to)) {
                pending.insert(lower(&old));
                blocked.push((id, old, to));
                continue;
            }
            move_file(dir, &old, to, &mut vacated)?;
        }
        if blocked.len() == before
            && let Some((id, old, _)) = blocked.first_mut()
        {
            let tmp = aside(old, *id);
            move_file(dir, old, &tmp, &mut vacated)?;
            pending.remove(&lower(old));
            *old = tmp;
        }
        moves = blocked;
    }
    // Files of items no longer in the tree (paths about to be rewritten are kept),
    // then bodies of examples no longer saved.
    let new_bodies: HashSet<&PathBuf> = new.2.values().collect();
    let mut stale: Vec<&PathBuf> = index
        .0
        .iter()
        .filter(|(id, p)| !new.0.contains_key(id) && !files.contains_key(*p))
        .chain(
            index
                .2
                .iter()
                .filter(|(id, p)| !new.2.contains_key(id) && !new_bodies.contains(p)),
        )
        .map(|(_, p)| p)
        .collect();
    stale.sort_by_key(|p| (Reverse(p.components().count()), is_meta(p)));

    for (rel, text) in files.iter().filter(|(rel, _)| !same.contains(*rel)) {
        write_if_changed(&dir.join(rel), text.as_bytes())?;
    }
    for (_, old, _) in env_moves {
        if files.contains_key(&old) {
            continue;
        }
        let path = dir.join(&old);
        #[cfg(any(test, feature = "fault-injection"))]
        count_write(&path)?;
        match fs::remove_file(&path) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(io_err(&path, e)),
        }
    }
    ensure_gitignore(dir)?;

    // The new state is on disk: drop the stale files. One that only differs in
    // case from a file just written may be that very file (case-insensitive
    // file system): it stays.
    let written: HashSet<String> = files.keys().map(|p| lower(p)).collect();
    let mut dropped: Vec<PathBuf> = vec![];
    for rel in stale {
        let path = dir.join(rel);
        if is_meta(rel) {
            vacated.push(parent(&path).to_path_buf());
        }
        if written.contains(&lower(rel)) && !files.contains_key(rel) {
            let twin = files.keys().find(|f| lower(f) == lower(rel));
            if twin.is_some_and(|t| same_file(&path, &dir.join(t))) {
                continue;
            }
        }
        dropped.push(path);
    }
    let warnings = drop_files(&dropped, bin)?;

    vacated.sort_by_key(|d| Reverse(d.components().count()));
    for d in vacated {
        // Only succeeds when empty: unknown user files are never removed.
        let _ = fs::remove_dir(d);
    }
    new.1 = files
        .iter()
        .map(|(rel, text)| (rel.clone(), fingerprint(text.as_bytes())))
        .collect();
    *index = new;
    Ok(warnings)
}

/// Whether `a` and `b` name the same file on disk.
fn same_file(a: &Path, b: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        match (fs::metadata(a), fs::metadata(b)) {
            (Ok(x), Ok(y)) => x.dev() == y.dev() && x.ino() == y.ino(),
            _ => false,
        }
    }
    #[cfg(not(unix))]
    {
        // Windows file systems ignore case.
        a.exists() && lower(a) == lower(b)
    }
}

/// Deletes the regular files among `paths` (gone ones and anything else, such as a
/// directory now in a file's place, skipped), through `bin` when there is one; see
/// [`save_with`].
fn drop_files(
    paths: &[PathBuf],
    bin: Option<&dyn TrashBin>,
) -> Result<Vec<Diagnostic>, WorkspaceError> {
    let paths: Vec<PathBuf> = paths
        .iter()
        .filter(|p| p.symlink_metadata().is_ok_and(|m| m.is_file()))
        .cloned()
        .collect();
    #[cfg(any(test, feature = "fault-injection"))]
    for p in &paths {
        count_write(p)?;
    }
    let Some(bin) = bin.filter(|_| !paths.is_empty()) else {
        remove_files(&paths)?;
        return Ok(vec![]);
    };
    // What to write back should a file the bin leaves behind not go either.
    let kept: Vec<(&PathBuf, Vec<u8>)> = paths
        .iter()
        .filter_map(|p| fs::read(p).ok().map(|b| (p, b)))
        .collect();
    let Err(cause) = bin.trash(&paths) else {
        return Ok(vec![]);
    };
    let left: Vec<&PathBuf> = paths
        .iter()
        .filter(|p| p.symlink_metadata().is_ok())
        .collect();
    if let Err(e) = remove_files(left.iter().copied()) {
        for (p, bytes) in kept {
            if p.symlink_metadata().is_err() {
                // Best effort: the delete's error is the one reported.
                let _ = write_atomic(p, &bytes);
            }
        }
        return Err(e);
    }
    Ok(left
        .iter()
        .map(|p| {
            Diagnostic::new(
                "workspace.trash_unavailable",
                format!(
                    "{}: the Trash is unavailable ({cause}); the file was deleted",
                    p.display()
                ),
            )
            .arg("path", p.display().to_string())
        })
        .collect())
}

fn remove_files<'a>(paths: impl IntoIterator<Item = &'a PathBuf>) -> Result<(), WorkspaceError> {
    for p in paths {
        match fs::remove_file(p) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(io_err(p, e)),
        }
    }
    Ok(())
}

struct Plan<'a> {
    root: &'a Path,
    old: &'a FileIndex,
    known: HashSet<String>,
    known_dirs: HashSet<String>,
    new: FileIndex,
    files: BTreeMap<PathBuf, String>,
    /// Files of `files` whose bytes are already on disk.
    same: HashSet<PathBuf>,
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
            REQ_EXT,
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
                        variables: on_disk(&f.variables),
                        headers: f.headers.clone(),
                        description: f.description.clone(),
                        scripts: f.scripts.clone(),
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

    /// Example YAML files next to their (new) request file: examples whose file
    /// still fits keep it, the others get the first free slug that no file on
    /// disk unknown to the index (an orphan example) holds. Examples of requests
    /// not in the tree are not written.
    fn examples(&mut self, examples: &BTreeMap<Id, Example>) -> Result<(), WorkspaceError> {
        let reqs: Vec<(&Example, PathBuf)> = examples
            .values()
            .filter_map(|e| {
                let req = self.new.0.get(&e.request_id).filter(|p| is_request(p))?;
                Some((e, req.clone()))
            })
            .collect();
        let mut slots: Vec<Option<PathBuf>> = reqs
            .iter()
            .map(|(e, req)| {
                self.old
                    .0
                    .get(&e.id)
                    .filter(|old| example_fits(req, old, &e.name))
                    .cloned()
            })
            .collect();
        let mut taken: HashSet<String> = slots.iter().flatten().map(|p| lower(p)).collect();
        let known_bodies: HashSet<String> = self.old.2.values().map(|p| lower(p)).collect();
        for ((e, req), slot) in reqs.iter().zip(&mut slots) {
            if slot.is_none() {
                *slot = example_fresh(req, &e.name, |p| {
                    !taken.contains(&lower(p))
                        && unclaimed(self.root, p, &self.known, &known_bodies, e)
                });
                taken.extend(slot.as_deref().map(lower));
            }
        }
        for ((e, _), slot) in reqs.into_iter().zip(slots) {
            let Some(yaml) = slot else { continue };
            let body = body_of(&yaml);
            let mut e = e.clone();
            e.response.body = ExampleBody::File { path: slash(&body) };
            self.new.0.insert(e.id, yaml.clone());
            self.new.2.insert(e.id, body);
            self.put(yaml, &e)?;
        }
        Ok(())
    }

    fn put<T: Serialize + DeserializeOwned>(
        &mut self,
        rel: PathBuf,
        v: &T,
    ) -> Result<(), WorkspaceError> {
        let mut text = to_yaml(v).map_err(|e| model_err(&self.root.join(&rel), e))?;
        if let Some(disk) = self.on_disk::<T>(&rel, &text) {
            text = disk;
            self.same.insert(rel.clone());
        }
        self.files.insert(rel, text);
        Ok(())
    }

    /// The file at `rel` when it is as last read or written and already holds
    /// `text`, or the same content in another form (e.g. a Postman script array of
    /// an older version): such a file is kept byte for byte, so a save only
    /// rewrites files whose content changed.
    fn on_disk<T: Serialize + DeserializeOwned>(&self, rel: &Path, text: &str) -> Option<String> {
        let seen = self.old.1.get(rel)?;
        let disk = fs::read_to_string(self.root.join(rel)).ok()?;
        if fingerprint(disk.as_bytes()) != *seen {
            return None;
        }
        if disk == text {
            return Some(disk);
        }
        let read: T = from_yaml(&disk).ok()?;
        (to_yaml(&read).ok()? == text).then_some(disk)
    }

    /// Unique slugs for the children of `parent` (folders and `<slug><ext>` files
    /// share one namespace). Known items keep their file while its name still fits.
    fn assign<'n>(
        &self,
        parent_dir: &Path,
        ext: &str,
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
            let stem = stem.strip_suffix(ext).unwrap_or(stem);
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
                    while taken.contains(&s) || self.occupied(parent_dir, &s, ext) {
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
    fn occupied(&self, parent_dir: &Path, slug: &str, ext: &str) -> bool {
        let file = parent_dir.join(format!("{slug}{ext}"));
        let d = parent_dir.join(slug);
        (self.root.join(&file).exists() && !self.known.contains(&lower(&file)))
            || (self.root.join(&d).exists() && !self.known_dirs.contains(&lower(&d)))
    }

    /// `environments/<slug>.env.yaml` per environment; a renamed one moves.
    fn environments(&mut self, envs: &[Environment]) -> Result<(), WorkspaceError> {
        let d = Path::new(ENVIRONMENTS_DIR);
        let slugs = self.assign(
            d,
            ENV_EXT,
            envs.iter().map(|e| (e.id, e.name.as_str(), false)),
        );
        for (e, slug) in envs.iter().zip(slugs) {
            let rel = d.join(format!("{slug}{ENV_EXT}"));
            self.new.0.insert(e.id, rel.clone());
            let e = Environment {
                variables: on_disk(&e.variables),
                ..e.clone()
            };
            self.put(rel, &e)?;
        }
        Ok(())
    }
}

struct Loader<'a> {
    root: &'a Path,
    index: FileIndex,
    seen: HashSet<Id>,
    warnings: Vec<Diagnostic>,
    /// `*.example.yaml` files seen by [`Loader::children`], loaded last.
    examples: Vec<PathBuf>,
}

impl Loader<'_> {
    /// A secret row's value lives in the secret store: a value found in the file
    /// (hand edit) is dropped with `vars.secret_in_file`; the next save clears it.
    fn scrub_secrets(&mut self, vars: &mut [Variable], rel: &Path) {
        let path = self.root.join(rel);
        for v in vars.iter_mut().filter(|v| v.secret && !v.value.is_empty()) {
            v.value.clear();
            self.warnings.push(
                Diagnostic::new(
                    "vars.secret_in_file",
                    format!(
                        "{}: secret variable `{}` has a value in the file; ignored",
                        path.display(),
                        v.key
                    ),
                )
                .arg("name", v.key.clone())
                .arg("path", path.display().to_string()),
            );
        }
    }

    /// One `workspace.script_kept` per Postman event of a kind Sendrook does not run.
    fn warn_kept(&mut self, scripts: &Scripts, rel: &Path) {
        let location = rel.display().to_string();
        for event in &scripts.postman_events {
            let listen = event
                .get("listen")
                .and_then(serde_json::Value::as_str)
                .unwrap_or_default();
            self.warnings.push(
                Diagnostic::new(
                    "workspace.script_kept",
                    format!("{location}: Postman {listen} script kept but not run"),
                )
                .arg("location", location.clone())
                .arg("listen", listen),
            );
        }
    }

    /// Parses the file at `rel` (relative to the root), noting its fingerprint.
    /// A file that does not parse but has git conflict markers is read from its
    /// "ours" side with a `workspace.git_conflict` warning; the next save
    /// rewrites it without markers.
    fn read<T: DeserializeOwned>(&mut self, rel: &Path) -> Result<T, WorkspaceError> {
        let path = self.root.join(rel);
        let text = fs::read_to_string(&path).map_err(|e| io_err(&path, e))?;
        self.index
            .1
            .insert(rel.to_path_buf(), fingerprint(text.as_bytes()));
        let err = match from_yaml(&text) {
            Ok(v) => return Ok(v),
            Err(e) => model_err(&path, e),
        };
        let Some(v) = conflict::ours(&text).and_then(|t| from_yaml(&t).ok()) else {
            return Err(err);
        };
        let rel = slash(rel);
        self.warnings.push(
            Diagnostic::new(
                "workspace.git_conflict",
                format!("{rel}: git conflict markers; loaded our side"),
            )
            .arg("path", rel),
        );
        Ok(v)
    }

    fn items(&mut self, d: &Path, order: &[String]) -> Result<Vec<Item>, WorkspaceError> {
        let mut items = vec![];
        for rel in self.children(d, order, false)? {
            if is_meta(&rel) {
                let mut n: NodeFile = self.read(&rel)?;
                if !self.claim(n.id, &rel) {
                    continue;
                }
                self.scrub_secrets(&mut n.variables, &rel);
                self.warn_kept(&n.scripts, &rel);
                let children = self.items(parent(&rel), &n.order)?;
                items.push(Item::Folder(Folder {
                    variables: n.variables,
                    headers: n.headers,
                    id: n.id,
                    name: n.name,
                    auth: n.auth,
                    settings: n.settings,
                    description: n.description,
                    items: children,
                    extra: n.extra,
                    scripts: n.scripts,
                }));
            } else {
                let r: Request = match self.read(&rel) {
                    Ok(r) => r,
                    Err(err @ WorkspaceError::Parse { .. })
                        if self.bad_scripts(&rel) || self.bad_protocol(&rel) =>
                    {
                        self.unparsed(&rel, &err);
                        continue;
                    }
                    Err(err) => return Err(err),
                };
                if self.claim(r.id, &rel) {
                    self.warn_kept(&r.scripts, &rel);
                    items.push(Item::Request(r));
                }
            }
        }
        Ok(items)
    }

    /// Whether the file at `rel` is valid YAML whose `scripts` value is not
    /// [`Scripts`].
    fn bad_scripts(&self, rel: &Path) -> bool {
        #[derive(Deserialize)]
        struct ScriptsOnly {
            #[serde(default, rename = "scripts")]
            _scripts: Option<Scripts>,
        }
        fs::read_to_string(self.root.join(rel)).is_ok_and(|text| {
            from_yaml::<IgnoredAny>(&text).is_ok() && from_yaml::<ScriptsOnly>(&text).is_err()
        })
    }

    /// Whether the file at `rel` is valid YAML whose `kind` is not a
    /// [`RequestKind`] or whose `body` is not a [`Body`] (e.g. an unknown
    /// `body.type`).
    fn bad_protocol(&self, rel: &Path) -> bool {
        #[derive(Deserialize)]
        struct KindAndBody {
            #[serde(default, rename = "kind")]
            _kind: Option<RequestKind>,
            #[serde(default, rename = "body")]
            _body: Option<Body>,
        }
        fs::read_to_string(self.root.join(rel)).is_ok_and(|text| {
            from_yaml::<IgnoredAny>(&text).is_ok() && from_yaml::<KindAndBody>(&text).is_err()
        })
    }

    /// A file that does not parse: a `workspace.parse` warning, left on disk and
    /// not owned.
    fn unparsed(&mut self, rel: &Path, err: &WorkspaceError) {
        self.index.1.remove(rel);
        let mut w = Diagnostic::new(err.code(), err.to_string());
        w.args = err.args();
        self.warnings.push(w);
    }

    /// Examples found next to loaded requests. One whose request is not in the
    /// tree is an orphan: warned about, left on disk and not owned.
    fn examples(&mut self) -> Result<BTreeMap<Id, Example>, WorkspaceError> {
        let mut paths = std::mem::take(&mut self.examples);
        paths.sort();
        let mut out = BTreeMap::new();
        for rel in paths {
            let e: Example = self.read(&rel)?;
            if !self
                .index
                .0
                .get(&e.request_id)
                .is_some_and(|p| is_request(p))
            {
                self.index.1.remove(&rel);
                let path = self.root.join(&rel);
                self.warnings.push(
                    Diagnostic::new(
                        "workspace.example_orphan",
                        format!(
                            "{}: request {} not found, example ignored",
                            path.display(),
                            e.request_id
                        ),
                    )
                    .arg("path", path.display().to_string())
                    .arg("request_id", e.request_id.to_string()),
                );
                continue;
            }
            if !self.claim(e.id, &rel) {
                continue;
            }
            let ExampleBody::File { path: body } = &e.response.body;
            // Only the sidecar body next to the YAML is ours to move or delete.
            let sidecar = body_of(&rel);
            if slash(&sidecar) == *body {
                self.index.2.insert(e.id, sidecar);
            }
            let body_path = self.root.join(body);
            if !body_path.is_file() {
                self.warnings.push(
                    Diagnostic::new(
                        "workspace.example_asset_missing",
                        format!("{}: example body missing", body_path.display()),
                    )
                    .arg("path", body_path.display().to_string()),
                );
            }
            out.insert(e.id, e);
        }
        Ok(out)
    }

    /// Child files of `d` (meta files of sub-containers, request files): those in
    /// `order` first, then the rest sorted by name. Example files are noted in
    /// `self.examples`.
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
            } else if !top
                && name
                    .strip_suffix(EXAMPLE_EXT)
                    .is_some_and(|s| !s.is_empty())
            {
                self.examples.push(d.join(&name));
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

    /// `environments/*.env.yaml` in file-name order; one that does not parse is
    /// [`Loader::unparsed`].
    fn environments(&mut self) -> Result<Vec<Environment>, WorkspaceError> {
        let d = Path::new(ENVIRONMENTS_DIR);
        let abs = self.root.join(d);
        let entries = match fs::read_dir(&abs) {
            Ok(rd) => rd,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(vec![]),
            Err(e) => return Err(io_err(&abs, e)),
        };
        let mut names = vec![];
        for entry in entries {
            let entry = entry.map_err(|e| io_err(&abs, e))?;
            if let Ok(name) = entry.file_name().into_string()
                && name.strip_suffix(ENV_EXT).is_some_and(|s| !s.is_empty())
                && entry.path().is_file()
            {
                names.push(name);
            }
        }
        names.sort();
        let mut out = vec![];
        for name in names {
            let rel = d.join(name);
            let mut e: Environment = match self.read(&rel) {
                Ok(e) => e,
                Err(err @ WorkspaceError::Parse { .. }) => {
                    self.unparsed(&rel, &err);
                    continue;
                }
                Err(err) => return Err(err),
            };
            if self.claim(e.id, &rel) {
                self.scrub_secrets(&mut e.variables, &rel);
                out.push(e);
            }
        }
        Ok(out)
    }
}

fn read_yaml<T: DeserializeOwned>(path: &Path) -> Result<T, WorkspaceError> {
    let text = fs::read_to_string(path).map_err(|e| io_err(path, e))?;
    from_yaml(&text).map_err(|e| model_err(path, e))
}

fn model_err(path: &Path, e: ModelError) -> WorkspaceError {
    let path = path.to_path_buf();
    match e {
        ModelError::Yaml {
            line,
            column,
            message,
        } => WorkspaceError::Parse {
            path,
            line,
            column,
            message,
        },
        ModelError::Serialize(message) => WorkspaceError::Serialize { path, message },
    }
}

/// Per-checkout UI state from `<root>/.sendrook/local.yaml`; no file → default.
pub fn read_local(root: &Path) -> Result<LocalState, WorkspaceError> {
    match read_yaml(&local_path(root)) {
        Err(WorkspaceError::NotFound { .. }) => Ok(LocalState::default()),
        r => r,
    }
}

/// Writes `<root>/.sendrook/local.yaml`; unknown fields in `s.extra` are kept.
pub fn write_local(root: &Path, s: &LocalState) -> Result<(), WorkspaceError> {
    let path = local_path(root);
    let text = to_yaml(s).map_err(|e| model_err(&path, e))?;
    write_if_changed(&path, text.as_bytes())
}

fn local_path(root: &Path) -> PathBuf {
    root.join(LOCAL_DIR).join(LOCAL_FILE)
}

#[cfg(any(test, feature = "fault-injection"))]
thread_local! {
    static FAIL_AFTER: Cell<Option<usize>> = const { Cell::new(None) };
}

/// Test hook: on this thread, the write after the next `n` file writes (writes,
/// renames, deletes) and every one after it fail with `workspace.io`; `None`
/// turns failures off.
#[cfg(any(test, feature = "fault-injection"))]
#[doc(hidden)]
pub fn fail_after_writes(n: Option<usize>) {
    FAIL_AFTER.set(n);
}

#[cfg(any(test, feature = "fault-injection"))]
fn count_write(path: &Path) -> Result<(), WorkspaceError> {
    match FAIL_AFTER.get() {
        Some(0) => Err(io_err(path, io::Error::other("injected write failure"))),
        Some(n) => {
            FAIL_AFTER.set(Some(n - 1));
            Ok(())
        }
        None => Ok(()),
    }
}

fn move_file(
    dir: &Path,
    from_rel: &Path,
    to_rel: &Path,
    vacated: &mut Vec<PathBuf>,
) -> Result<(), WorkspaceError> {
    let (from, to) = (dir.join(from_rel), dir.join(to_rel));
    fs::create_dir_all(parent(&to)).map_err(|e| io_err(parent(&to), e))?;
    #[cfg(any(test, feature = "fault-injection"))]
    count_write(&from)?;
    fs::rename(&from, &to).map_err(|e| io_err(&from, e))?;
    if is_meta(from_rel) {
        vacated.push(parent(&from).to_path_buf());
    }
    Ok(())
}

/// Temp path for the file of `id` (relative to the root), still loadable by
/// `open`: a `.tmp-<id>.req.yaml` next to a request, a `.tmp-<id>/` container
/// directory next to a container, `.tmp-<id>.example.{yaml,body}` next to an
/// example file, `.tmp-<id>.env.yaml` next to an environment file.
fn aside(rel: &Path, id: Id) -> PathBuf {
    if is_meta(rel) {
        parent(parent(rel))
            .join(format!(".tmp-{id}"))
            .join(rel.file_name().unwrap_or_default())
    } else {
        let name = rel.to_string_lossy();
        let ext = [EXAMPLE_EXT, BODY_EXT, ENV_EXT]
            .into_iter()
            .find(|x| name.ends_with(x))
            .unwrap_or(REQ_EXT);
        parent(rel).join(format!(".tmp-{id}{ext}"))
    }
}

/// Where an example body comes from: bytes in memory or a file (e.g. a spilled
/// response), copied as is.
pub enum BodySource<'a> {
    Bytes(&'a [u8]),
    File(&'a Path),
}

/// Writes an example body at `rel` under `root` atomically (see [`write_atomic`]).
/// Write it before saving the example YAML that points at it.
pub fn write_example_body(
    root: &Path,
    rel: &Path,
    src: BodySource<'_>,
) -> Result<(), WorkspaceError> {
    let path = root.join(rel);
    match src {
        BodySource::Bytes(b) => write_atomic(&path, b),
        BodySource::File(from) => write_atomic_with(&path, |f| {
            let mut src = fs::File::open(from).map_err(|e| io_err(from, e))?;
            io::copy(&mut src, f).map_err(|e| io_err(&path, e))?;
            Ok(())
        }),
    }
}

/// (YAML, body) paths relative to `root` that `save` gives `example`:
/// `<req-stem>.<name-slug>.example.{yaml,body}` next to its request file, with
/// `-2`, `-3`… when another example, indexed or orphan, already has that name.
/// `None` when the request is not in `index`.
pub fn example_rel_paths(
    root: &Path,
    index: &FileIndex,
    example: &Example,
) -> Option<(PathBuf, PathBuf)> {
    let req = index.0.get(&example.request_id).filter(|p| is_request(p))?;
    let yaml = match index.0.get(&example.id) {
        Some(old) if example_fits(req, old, &example.name) => old.clone(),
        _ => {
            let taken: HashSet<String> = index
                .0
                .iter()
                .filter(|(id, p)| **id != example.id && is_example(p))
                .map(|(_, p)| lower(p))
                .collect();
            let known: HashSet<String> = index.0.values().map(|p| lower(p)).collect();
            let known_bodies: HashSet<String> = index.2.values().map(|p| lower(p)).collect();
            example_fresh(req, &example.name, |p| {
                !taken.contains(&lower(p)) && unclaimed(root, p, &known, &known_bodies, example)
            })?
        }
    };
    let body = body_of(&yaml);
    Some((yaml, body))
}

/// Directory and stem of the request file `req`.
fn request_stem(req: &Path) -> Option<(&Path, &str)> {
    let stem = req.file_name()?.to_str()?.strip_suffix(REQ_EXT)?;
    Some((parent(req), stem))
}

/// Example file `old` still fits an example named `name` of the request at `req`.
fn example_fits(req: &Path, old: &Path, name: &str) -> bool {
    let Some((d, stem)) = request_stem(req) else {
        return false;
    };
    parent(old) == d
        && old
            .file_name()
            .and_then(|n| n.to_str())
            .and_then(|n| n.strip_suffix(EXAMPLE_EXT))
            .and_then(|n| n.strip_prefix(stem))
            .and_then(|n| n.strip_prefix('.'))
            .is_some_and(|s| slug::is_variant(s, &slug::slugify(name)))
}

/// First `<req-stem>.<name-slug>[-n].example.yaml` next to `req` that is `free`.
fn example_fresh(req: &Path, name: &str, free: impl Fn(&Path) -> bool) -> Option<PathBuf> {
    let (d, stem) = request_stem(req)?;
    let base = slug::slugify(name);
    let mut s = base.clone();
    let mut n = 1;
    loop {
        let p = d.join(format!("{stem}.{s}{EXAMPLE_EXT}"));
        if free(&p) {
            return Some(p);
        }
        n += 1;
        s = format!("{base}-{n}");
    }
}

/// Neither example file `yaml` nor its body sidecar exists on disk unless the
/// index knows it (lowercased `known` YAML / `known_bodies` paths) or it is the
/// body already written for `example`: an orphan example's files are never
/// overwritten.
fn unclaimed(
    root: &Path,
    yaml: &Path,
    known: &HashSet<String>,
    known_bodies: &HashSet<String>,
    example: &Example,
) -> bool {
    let stray = |p: &Path, known: &HashSet<String>| {
        !known.contains(&lower(p)) && root.join(p).symlink_metadata().is_ok()
    };
    let body = body_of(yaml);
    let ExampleBody::File { path: own } = &example.response.body;
    !stray(yaml, known) && (Path::new(own) == body || !stray(&body, known_bodies))
}

/// Body sidecar of the example file `yaml`.
fn body_of(yaml: &Path) -> PathBuf {
    let name = yaml
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default();
    let stem = name.strip_suffix(EXAMPLE_EXT).unwrap_or(name);
    yaml.with_file_name(format!("{stem}{BODY_EXT}"))
}

/// Relative path with `/` separators, as stored in YAML.
fn slash(p: &Path) -> String {
    p.components()
        .map(|c| c.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

fn write_if_changed(path: &Path, bytes: &[u8]) -> Result<(), WorkspaceError> {
    if fs::read(path).is_ok_and(|old| old == bytes) {
        return Ok(());
    }
    write_atomic(path, bytes)
}

/// Replaces `path` with `bytes` through a temp file in the same directory, so
/// readers see the old or the new content, never a mix. An existing file keeps
/// its permissions.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), WorkspaceError> {
    write_atomic_with(path, |f| f.write_all(bytes).map_err(|e| io_err(path, e)))
}

/// [`write_atomic`] with the temp file's content written by `fill`.
fn write_atomic_with(
    path: &Path,
    fill: impl FnOnce(&mut fs::File) -> Result<(), WorkspaceError>,
) -> Result<(), WorkspaceError> {
    #[cfg(any(test, feature = "fault-injection"))]
    count_write(path)?;
    let existing = fs::metadata(path).ok().map(|m| m.permissions());
    let dir = parent(path);
    fs::create_dir_all(dir).map_err(|e| io_err(dir, e))?;
    let mut tmp = temp_file_in(dir).map_err(|e| io_err(dir, e))?;
    fill(tmp.as_file_mut())?;
    if let Some(perms) = existing {
        tmp.as_file()
            .set_permissions(perms)
            .map_err(|e| io_err(path, e))?;
    }
    tmp.as_file().sync_all().map_err(|e| io_err(path, e))?;
    persist(tmp, path).map_err(|e| io_err(path, e))
}

/// Moves `tmp` over `path`.
#[cfg(not(windows))]
fn persist(tmp: tempfile::NamedTempFile, path: &Path) -> io::Result<()> {
    tmp.persist(path).map(drop).map_err(|e| e.error)
}

/// Moves `tmp` over `path`. Windows refuses to replace a file with "access denied" for
/// a moment while another process (a second `sendrook`, the app, a virus scanner) is
/// replacing or holding it, so the replace is retried for up to about a second.
#[cfg(windows)]
fn persist(mut tmp: tempfile::NamedTempFile, path: &Path) -> io::Result<()> {
    let mut wait = std::time::Duration::from_millis(5);
    for _ in 0..8 {
        match tmp.persist(path) {
            Ok(_) => return Ok(()),
            Err(e) if e.error.kind() == io::ErrorKind::PermissionDenied => {
                tmp = e.file;
                std::thread::sleep(wait);
                wait *= 2;
            }
            Err(e) => return Err(e.error),
        }
    }
    tmp.persist(path).map(drop).map_err(|e| e.error)
}

/// Temp file created 0o666 so the process umask applies, like any new file.
#[cfg(unix)]
fn temp_file_in(dir: &Path) -> io::Result<tempfile::NamedTempFile> {
    use std::os::unix::fs::PermissionsExt;
    tempfile::Builder::new()
        .permissions(fs::Permissions::from_mode(0o666))
        .tempfile_in(dir)
}

#[cfg(not(unix))]
fn temp_file_in(dir: &Path) -> io::Result<tempfile::NamedTempFile> {
    tempfile::NamedTempFile::new_in(dir)
}

/// Adds each of [`GITIGNORE_LINES`] that `.gitignore` lacks, once.
fn ensure_gitignore(dir: &Path) -> Result<(), WorkspaceError> {
    add_gitignore_lines(dir, &GITIGNORE_LINES)
}

/// Appends to `dir/.gitignore` (created when missing) each of `lines` it lacks, once.
pub fn add_gitignore_lines(dir: &Path, lines: &[&str]) -> Result<(), WorkspaceError> {
    let path = dir.join(".gitignore");
    let mut text = match fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(io_err(&path, e)),
    };
    let missing: Vec<&str> = lines
        .iter()
        .copied()
        .filter(|want| !text.lines().any(|l| l.trim() == *want))
        .collect();
    if missing.is_empty() {
        return Ok(());
    }
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    for line in missing {
        text.push_str(line);
        text.push('\n');
    }
    write_if_changed(&path, text.as_bytes())
}

/// The workspace has a field only format 3 knows: variables, container headers
/// or environments.
fn uses_vars(ws: &Workspace) -> bool {
    fn nested(items: &[Item]) -> bool {
        items.iter().any(|i| match i {
            Item::Folder(f) => !f.variables.is_empty() || !f.headers.is_empty() || nested(&f.items),
            Item::Request(_) => false,
        })
    }
    !ws.variables.is_empty()
        || !ws.environments.is_empty()
        || ws
            .collections
            .iter()
            .any(|c| !c.variables.is_empty() || !c.headers.is_empty() || nested(&c.items))
}

/// The workspace has a field only format 4 knows: an auth other than
/// `Inherit`/`None` on a collection, folder or request.
fn uses_auth(ws: &Workspace) -> bool {
    fn nested(items: &[Item]) -> bool {
        items.iter().any(|i| match i {
            Item::Folder(f) => !f.auth.is_basic_or_none() || nested(&f.items),
            Item::Request(r) => !r.auth.is_basic_or_none(),
        })
    }
    ws.collections
        .iter()
        .any(|c| !c.auth.is_basic_or_none() || nested(&c.items))
}

/// The workspace has a non-empty pre-request or post-response block (format 5).
fn uses_scripts(ws: &Workspace) -> bool {
    fn has(s: &Scripts) -> bool {
        !s.pre_request.is_empty() || !s.post_response.is_empty()
    }
    fn nested(items: &[Item]) -> bool {
        items.iter().any(|i| match i {
            Item::Folder(f) => has(&f.scripts) || nested(&f.items),
            Item::Request(r) => has(&r.scripts),
        })
    }
    ws.collections
        .iter()
        .any(|c| has(&c.scripts) || nested(&c.items))
}

/// Some request is not HTTP or has a GraphQL body (format 7).
pub fn uses_protocols(ws: &Workspace) -> bool {
    fn nested(items: &[Item]) -> bool {
        items.iter().any(|i| match i {
            Item::Folder(f) => nested(&f.items),
            Item::Request(r) => !r.kind.is_http() || matches!(r.body, Body::Graphql { .. }),
        })
    }
    ws.collections.iter().any(|c| nested(&c.items))
}

/// Some request, whatever its kind, has a `graphql_ws` block (format 9).
pub fn uses_graphql_ws(ws: &Workspace) -> bool {
    fn nested(items: &[Item]) -> bool {
        items.iter().any(|i| match i {
            Item::Folder(f) => nested(&f.items),
            Item::Request(r) => r.graphql_ws.is_some(),
        })
    }
    ws.collections.iter().any(|c| nested(&c.items))
}

/// Some collection, folder or request uses a plugin auth (format 11).
pub fn uses_plugin_auth(ws: &Workspace) -> bool {
    fn plugin(a: &Auth) -> bool {
        matches!(a, Auth::Plugin(_))
    }
    fn nested(items: &[Item]) -> bool {
        items.iter().any(|i| match i {
            Item::Folder(f) => plugin(&f.auth) || nested(&f.items),
            Item::Request(r) => plugin(&r.auth),
        })
    }
    ws.collections
        .iter()
        .any(|c| plugin(&c.auth) || nested(&c.items))
}

/// Highest `min_format_version` of any request's `kind`.
fn kinds_format_version(ws: &Workspace) -> Option<u32> {
    fn nested(items: &[Item]) -> Option<u32> {
        items
            .iter()
            .filter_map(|i| match i {
                Item::Folder(f) => nested(&f.items),
                Item::Request(r) => r.kind.min_format_version(),
            })
            .max()
    }
    ws.collections.iter().filter_map(|c| nested(&c.items)).max()
}

/// Some request has at least one assertion row (format 6).
fn uses_assertions(ws: &Workspace) -> bool {
    fn nested(items: &[Item]) -> bool {
        items.iter().any(|i| match i {
            Item::Folder(f) => nested(&f.items),
            Item::Request(r) => !r.assertions.is_empty(),
        })
    }
    ws.collections.iter().any(|c| nested(&c.items))
}

/// The workspace has a secret variable row at any scope (format 4).
fn uses_secrets(ws: &Workspace) -> bool {
    fn any(vars: &[Variable]) -> bool {
        vars.iter().any(|v| v.secret)
    }
    fn nested(items: &[Item]) -> bool {
        items.iter().any(|i| match i {
            Item::Folder(f) => any(&f.variables) || nested(&f.items),
            Item::Request(_) => false,
        })
    }
    any(&ws.variables)
        || ws.environments.iter().any(|e| any(&e.variables))
        || ws
            .collections
            .iter()
            .any(|c| any(&c.variables) || nested(&c.items))
}

/// Rows as written to disk: a secret row's value lives in the secret store, so
/// the file holds `value: ""`.
fn on_disk(vars: &[Variable]) -> Vec<Variable> {
    vars.iter()
        .map(|v| {
            let mut v = v.clone();
            if v.secret {
                v.value.clear();
            }
            v
        })
        .collect()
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

fn is_request(p: &Path) -> bool {
    p.to_string_lossy().ends_with(REQ_EXT)
}

fn is_env(p: &Path) -> bool {
    p.to_string_lossy().ends_with(ENV_EXT)
}

fn is_example(p: &Path) -> bool {
    p.to_string_lossy().ends_with(EXAMPLE_EXT)
}

fn parent(p: &Path) -> &Path {
    p.parent().unwrap_or(Path::new(""))
}

fn lower(p: &Path) -> String {
    p.to_string_lossy().to_lowercase()
}
