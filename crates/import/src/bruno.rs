//! Bruno `.bru` request files and Bruno collection folders.
//!
//! `{{var}}` templates are kept as-is. Blocks with no Sendrook counterpart
//! (scripts, tests, assertions, docs, settings, request variables, unknown blocks)
//! are kept verbatim in `extra.bruno` with a warning whose `location` is the
//! ` / `-joined path. Rows written `~key` import disabled.

mod assert;
mod block;
mod map;

use std::collections::BTreeMap;

use sendrook_model::{Collection, Diagnostic, Environment, Folder, Id, Item, RequestSettings};
use serde_json::Value;

use crate::{ImportError, Imported, value};
use block::Block;
use map::{Blocks, Mapper};

/// A single `.bru` request file: one collection named after `meta.name`.
pub fn parse(bytes: &[u8]) -> Result<Imported, ImportError> {
    let blocks = block::parse(bytes, "")?;
    let (name, _) = map::meta(&blocks, "")?;
    let name = name.unwrap_or_default();
    let mut mapper = Mapper::default();
    let location = format!("{name} / {name}");
    let request = mapper.request(Blocks::new(&blocks, ""), name.clone(), &location)?;
    Ok(Imported {
        collections: vec![Collection {
            id: Id::new(),
            name,
            auth: Default::default(),
            settings: RequestSettings::default(),
            description: String::new(),
            variables: vec![],
            headers: vec![],
            items: vec![Item::Request(request)],
            extra: Default::default(),
            scripts: Default::default(),
        }],
        warnings: mapper.warnings,
        ..Imported::default()
    })
}

/// A Bruno collection folder as `(relative path, bytes)` pairs, `/`-separated,
/// including `bruno.json`. Hidden entries and `ignore`d paths are skipped
/// silently; other non-`.bru` files with `import.file_skipped`.
pub fn parse_collection(files: &[(String, Vec<u8>)]) -> Result<Imported, ImportError> {
    let config = files
        .iter()
        .find(|(path, _)| path == "bruno.json")
        .ok_or_else(|| ImportError::Invalid {
            location: "bruno.json".into(),
            reason: "not a Bruno collection folder: bruno.json is missing".into(),
        })?;
    let config = value::decode(&config.1)?;
    let name = config
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let ignore: Vec<&str> = match config.get("ignore").and_then(Value::as_array) {
        Some(list) => list.iter().filter_map(Value::as_str).collect(),
        None => vec!["node_modules", ".git"],
    };

    let mut sorted: Vec<&(String, Vec<u8>)> = files.iter().collect();
    sorted.sort_by(|a, b| a.0.cmp(&b.0));
    let mut skipped = Vec::new();
    let mut root = Dir::default();
    let mut collection_bru = None;
    let mut environments = Vec::new();
    for (path, bytes) in sorted {
        let path = path.as_str();
        if path == "bruno.json" || is_hidden(path) || is_ignored(path, &ignore) {
            continue;
        }
        let (dir, base) = path.rsplit_once('/').unwrap_or(("", path));
        if !base.ends_with(".bru") {
            skipped.push(
                Diagnostic::new(
                    "import.file_skipped",
                    format!("{path}: not a .bru file, skipped"),
                )
                .arg("file", path)
                .arg("reason", "not_bru"),
            );
            continue;
        }
        let blocks = block::parse(bytes, path)?;
        match (dir, base) {
            ("", "collection.bru") => collection_bru = Some(blocks),
            ("environments", _) => environments.push((base.trim_end_matches(".bru"), path, blocks)),
            (_, "folder.bru") => root.dir(dir).folder = Some((path, blocks)),
            _ => root.dir(dir).requests.push((base, path, blocks)),
        }
    }

    let mut mapper = Mapper::default();
    let node = match &collection_bru {
        Some(blocks) => Some(mapper.node(Blocks::new(blocks, "collection.bru"), &name)?),
        None => None,
    };
    let items = mapper.items(&root, &name)?;
    let mut imported = Imported::default();
    for (stem, path, blocks) in &environments {
        let (variables, extra) = mapper.environment(Blocks::new(blocks, path), stem)?;
        imported.environments.push(Environment {
            id: Id::new(),
            name: (*stem).to_owned(),
            color: None,
            variables,
            extra,
        });
    }
    let (headers, auth, variables, extra) = match node {
        Some(n) => (n.headers, n.auth, n.variables, n.extra),
        None => Default::default(),
    };
    imported.collections.push(Collection {
        id: Id::new(),
        name,
        auth,
        settings: RequestSettings::default(),
        description: String::new(),
        variables,
        headers,
        items,
        extra,
        scripts: Default::default(),
    });
    imported.warnings = mapper.warnings;
    imported.warnings.extend(skipped);
    Ok(imported)
}

fn is_hidden(path: &str) -> bool {
    path.split('/').any(|part| part.starts_with('.'))
}

/// `path` equals or lies below an `ignore` entry (relative to the collection root).
fn is_ignored(path: &str, ignore: &[&str]) -> bool {
    ignore.iter().any(|entry| {
        let entry = entry.trim_matches('/');
        !entry.is_empty()
            && (path == entry
                || path
                    .strip_prefix(entry)
                    .is_some_and(|rest| rest.starts_with('/')))
    })
}

/// A directory of the collection folder.
#[derive(Default)]
struct Dir<'a> {
    folder: Option<(&'a str, Vec<Block>)>,
    dirs: BTreeMap<&'a str, Dir<'a>>,
    /// `(file name, relative path, blocks)`.
    requests: Vec<(&'a str, &'a str, Vec<Block>)>,
}

impl<'a> Dir<'a> {
    /// The directory at `path` (`/`-separated, `""` = self), created on demand.
    fn dir(&mut self, path: &'a str) -> &mut Dir<'a> {
        if path.is_empty() {
            return self;
        }
        let (head, rest) = path.split_once('/').unwrap_or((path, ""));
        self.dirs.entry(head).or_default().dir(rest)
    }
}

/// Sort key: entries with `seq` first by `seq`, then the rest; ties by file name.
fn order(a: &(Option<f64>, &str), b: &(Option<f64>, &str)) -> std::cmp::Ordering {
    match (a.0, b.0) {
        (Some(x), Some(y)) => x.total_cmp(&y),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => std::cmp::Ordering::Equal,
    }
    .then_with(|| a.1.cmp(b.1))
}

impl Mapper {
    /// Folders (by `folder.bru` `seq`, then directory name) before requests (by
    /// `seq`, then file name).
    fn items(&mut self, dir: &Dir<'_>, location: &str) -> Result<Vec<Item>, ImportError> {
        let mut folders = Vec::new();
        for (dir_name, sub) in &dir.dirs {
            let (name, seq) = match &sub.folder {
                Some((path, blocks)) => map::meta(blocks, path)?,
                None => (None, None),
            };
            folders.push((
                (seq, *dir_name),
                sub,
                name.unwrap_or_else(|| (*dir_name).to_owned()),
            ));
        }
        folders.sort_by(|a, b| order(&a.0, &b.0));
        let mut requests = Vec::new();
        for (file_name, path, blocks) in &dir.requests {
            let (name, seq) = map::meta(blocks, path)?;
            requests.push(((seq, *file_name), *path, blocks, name));
        }
        requests.sort_by(|a, b| order(&a.0, &b.0));

        let mut items = Vec::new();
        for (_, sub, name) in folders {
            let location = format!("{location} / {name}");
            let node = match &sub.folder {
                Some((path, blocks)) => Some(self.node(Blocks::new(blocks, path), &location)?),
                None => None,
            };
            let children = self.items(sub, &location)?;
            let (headers, auth, variables, extra) = match node {
                Some(n) => (n.headers, n.auth, n.variables, n.extra),
                None => Default::default(),
            };
            items.push(Item::Folder(Folder {
                id: Id::new(),
                name,
                auth,
                settings: RequestSettings::default(),
                description: String::new(),
                variables,
                headers,
                items: children,
                extra,
                scripts: Default::default(),
            }));
        }
        for ((_, file_name), path, blocks, name) in requests {
            let name = name.unwrap_or_else(|| file_name.trim_end_matches(".bru").to_owned());
            let location = format!("{location} / {name}");
            let request = self.request(Blocks::new(blocks, path), name, &location)?;
            items.push(Item::Request(request));
        }
        Ok(items)
    }
}
