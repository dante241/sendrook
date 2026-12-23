//! Merge conflicts: the two sides of a file, their resolution and aborting the merge.
//!
//! The fields of a conflicted request are compared on its JSON form: top-level keys
//! in the order of `Request` (but `id`, `headers` and `settings`), then each setting
//! (`settings.timeout` for `timeout_ms`), then each header entry, keyed by name and
//! by position among the entries of that name (`headers.<Name>#2`, …) and compared
//! whole, `enabled` included.

use std::collections::BTreeMap;
use std::path::Path;

use sendrook_model::{
    ExampleBody, GitConflict, GitConflictField, GitResolution, GitSide, Id, KeyValue, Request,
    Workspace, from_yaml,
};
use sendrook_workspace::FileIndex;
use serde_json::{Map, Value};

use super::rel_path;
use crate::examples::slash;
use crate::ops::request_mut;
use crate::{Engine, EngineError};

const REQ_EXT: &str = ".req.yaml";
/// Top-level keys compared on their own terms, not as one field.
const OWN_KEYS: [&str; 3] = ["id", "headers", "settings"];

/// Files on disk under `root` of the examples of request `id`: each YAML file and
/// its body file, relative to `root` and `/`-separated as Git names them.
fn example_files(ws: &Workspace, index: &FileIndex, root: &Path, id: Id) -> Vec<String> {
    ws.examples
        .values()
        .filter(|e| e.request_id == id)
        .flat_map(|e| {
            let yaml = index.path(e.id).map(slash);
            let ExampleBody::File { path: body } = &e.response.body;
            yaml.into_iter().chain([body.clone()])
        })
        .filter(|p| root.join(p).is_file())
        .collect()
}

impl Engine {
    /// Base, ours and theirs of conflicted `path` (relative to the workspace root).
    pub async fn git_conflict(&self, path: String) -> Result<GitConflict, EngineError> {
        let (root, repo) = self.git_repo().await?;
        let rel = rel_path(&root, &path)?;
        let read = rel.clone();
        let Some(blobs) = self.blocking(move || repo.conflict(&read)).await?? else {
            return Err(EngineError::GitNotConflicted { path: rel });
        };
        let text = |b: &Option<Vec<u8>>| {
            b.as_deref()
                .map(|b| String::from_utf8_lossy(b).into_owned())
        };
        let (base_text, ours_text, theirs_text) =
            (text(&blobs.base), text(&blobs.ours), text(&blobs.theirs));
        let request = |t: &Option<String>| {
            t.as_deref()
                .filter(|_| rel.ends_with(REQ_EXT))
                .and_then(|t| from_yaml::<Request>(t).ok())
        };
        let (base, ours, theirs) = (
            request(&base_text),
            request(&ours_text),
            request(&theirs_text),
        );
        let fields = match (&ours, &theirs) {
            (Some(o), Some(t)) => diffs(o, t)?
                .into_iter()
                .map(|d| GitConflictField {
                    key: d.key,
                    ours: d.ours,
                    theirs: d.theirs,
                })
                .collect(),
            _ => vec![],
        };
        let item = self
            .git_status()
            .await?
            .files
            .into_iter()
            .find(|f| f.path == rel)
            .and_then(|f| f.item);
        Ok(GitConflict {
            path: rel,
            item,
            base,
            ours,
            theirs,
            fields,
            ours_text,
            theirs_text,
        })
    }

    /// Resolves conflicted `path` as `resolution` says and marks it resolved: a whole
    /// side is checked out (or the file removed when that side deleted it); fields
    /// are merged into the request, saved like any edit and staged. A kept name that
    /// moves the request to another file stages the move: the old file's removal,
    /// the new file, its container's meta file with the new child order and the
    /// example files that moved with it.
    pub async fn git_resolve(
        &self,
        path: String,
        resolution: GitResolution,
    ) -> Result<(), EngineError> {
        let (root, repo) = self.git_repo().await?;
        let rel = rel_path(&root, &path)?;
        let _op = self.git.ops.lock().await;
        let (read, reader) = (rel.clone(), repo.clone());
        let Some(blobs) = self.blocking(move || reader.conflict(&read)).await?? else {
            return Err(EngineError::GitNotConflicted { path: rel });
        };
        let mut stage = vec![rel.clone()];
        let side = match resolution {
            GitResolution::Ours => Some((GitSide::Ours, blobs.ours.is_some())),
            GitResolution::Theirs => Some((GitSide::Theirs, blobs.theirs.is_some())),
            GitResolution::Fields { keep } => {
                let parse = |b: &Option<Vec<u8>>| {
                    b.as_deref()
                        .filter(|_| rel.ends_with(REQ_EXT))
                        .and_then(|b| from_yaml::<Request>(&String::from_utf8_lossy(b)).ok())
                };
                let (Some(ours), Some(theirs)) = (parse(&blobs.ours), parse(&blobs.theirs)) else {
                    return Err(EngineError::GitReadFailed {
                        message: format!("{rel} is not a request on both sides"),
                    });
                };
                let merged = merge(&ours, &theirs, &keep)?;
                let id = merged.id;
                let mut s = self.session().await?;
                if s.index.path(id) != Some(Path::new(&rel)) {
                    return Err(EngineError::NotFound(id));
                }
                let examples_before = example_files(&s.workspace, &s.index, &root, id);
                self.commit(&mut s, |ws| {
                    *request_mut(ws, id).ok_or(EngineError::NotFound(id))? = merged;
                    Ok(())
                })
                .await?;
                if let Some(moved) = s.index.path(id).filter(|p| *p != Path::new(&rel)) {
                    let dir = moved.parent();
                    let meta = s.index.files().filter(|f| {
                        f.parent() == dir
                            && f.file_name()
                                .is_some_and(|n| n == "_folder.yaml" || n == "_collection.yaml")
                    });
                    // `/`-separated: a removed path is kept only when Git's status
                    // lists it, and Git names paths with `/` on every platform.
                    stage.extend(std::iter::once(moved).chain(meta).map(slash));
                    stage.extend(examples_before);
                    stage.extend(example_files(&s.workspace, &s.index, &root, id));
                    stage.sort();
                    stage.dedup();
                }
                None
            }
        };
        let this = self.share();
        self.blocking(move || {
            let cli = this.git_cli()?;
            if side.is_none() && stage.iter().any(|p| !root.join(p).exists()) {
                // A removed file Git never tracked has nothing to stage.
                let known = repo.status()?.1;
                stage.retain(|p| root.join(p).exists() || known.iter().any(|f| f.path == *p));
            }
            match side {
                Some((side, true)) => cli.take(&root, &rel, side),
                Some((_, false)) => cli.remove(&root, &rel),
                None => cli.stage(&root, &stage),
            }
            .map_err(EngineError::from)
        })
        .await??;
        self.git.request_refresh();
        Ok(())
    }

    /// Aborts the merge in progress.
    pub async fn git_merge_abort(&self) -> Result<(), EngineError> {
        let (root, _) = self.git_repo().await?;
        let _op = self.git.ops.lock().await;
        let this = self.share();
        self.blocking(move || {
            this.git_cli()?
                .merge_abort(&root)
                .map_err(EngineError::from)
        })
        .await??;
        self.git.request_refresh();
        // The restored files are the model before this returns, as after a pull.
        let mut s = self.session().await?;
        self.refresh(&mut s).await?;
        Ok(())
    }
}

/// Where a differing field lives in the request.
enum Place {
    /// Top-level key.
    Top(String),
    /// Key of `settings`, as written (`timeout_ms`).
    Setting(String),
    /// Index of the header entry on each side.
    Header(Option<usize>, Option<usize>),
}

/// A field ours and theirs set differently, with the text each side shows.
struct Diff {
    key: String,
    ours: Option<String>,
    theirs: Option<String>,
    place: Place,
}

/// The fields `ours` and `theirs` set differently, in display order.
fn diffs(ours: &Request, theirs: &Request) -> Result<Vec<Diff>, EngineError> {
    let (o, t) = (object(ours)?, object(theirs)?);
    let mut out = vec![];
    for k in union(o.keys(), t.keys()) {
        if OWN_KEYS.contains(&k.as_str()) || o.get(&k) == t.get(&k) {
            continue;
        }
        out.push(Diff {
            key: k.clone(),
            ours: o.get(&k).map(text),
            theirs: t.get(&k).map(text),
            place: Place::Top(k),
        });
    }
    let empty = Map::new();
    let settings = |m: &Map<String, Value>| match m.get("settings") {
        Some(Value::Object(s)) => s.clone(),
        _ => empty.clone(),
    };
    let (os, ts) = (settings(&o), settings(&t));
    for k in union(os.keys(), ts.keys()) {
        if os.get(&k) == ts.get(&k) {
            continue;
        }
        out.push(Diff {
            key: format!("settings.{}", k.strip_suffix("_ms").unwrap_or(&k)),
            ours: os.get(&k).map(text),
            theirs: ts.get(&k).map(text),
            place: Place::Setting(k),
        });
    }
    let (oh, th) = (header_keys(&ours.headers), header_keys(&theirs.headers));
    let pos = |keys: &[String], k: &str| keys.iter().position(|x| x == k);
    for k in union(oh.iter(), th.iter()) {
        let (oi, ti) = (pos(&oh, &k), pos(&th, &k));
        let (oe, te) = (oi.map(|i| &ours.headers[i]), ti.map(|i| &theirs.headers[i]));
        if oe == te {
            continue;
        }
        out.push(Diff {
            key: k,
            ours: oe.map(header_text).transpose()?,
            theirs: te.map(header_text).transpose()?,
            place: Place::Header(oi, ti),
        });
    }
    Ok(out)
}

/// `ours` with every differing field `keep` gives to `Theirs` taken from `theirs`
/// (dropped where theirs has none); `git.resolve_incomplete` when a differing
/// field has no side in `keep`. Keys of no differing field are ignored.
fn merge(
    ours: &Request,
    theirs: &Request,
    keep: &BTreeMap<String, GitSide>,
) -> Result<Request, EngineError> {
    let diffs = diffs(ours, theirs)?;
    let missing = diffs.iter().filter(|d| !keep.contains_key(&d.key)).count();
    if missing > 0 {
        return Err(EngineError::GitResolveIncomplete { missing });
    }
    let (mut o, t) = (object(ours)?, object(theirs)?);
    let mut headers: Vec<Option<KeyValue>> = ours.headers.iter().cloned().map(Some).collect();
    let mut added = vec![];
    for d in diffs.iter().filter(|d| keep[&d.key] == GitSide::Theirs) {
        match &d.place {
            Place::Top(k) => set(&mut o, k, t.get(k)),
            Place::Setting(k) => {
                let theirs = t.get("settings").and_then(|s| s.get(k));
                let settings = o
                    .entry("settings")
                    .or_insert_with(|| Value::Object(Map::new()));
                if let Value::Object(s) = settings {
                    set(s, k, theirs);
                }
            }
            Place::Header(oi, ti) => {
                let entry = ti.map(|i| theirs.headers[i].clone());
                match oi {
                    Some(i) => headers[*i] = entry,
                    None => added.extend(entry),
                }
            }
        }
    }
    let mut merged: Request = serde_json::from_value(Value::Object(o))
        .map_err(|e| EngineError::Internal(e.to_string()))?;
    merged.headers = headers.into_iter().flatten().chain(added).collect();
    Ok(merged)
}

/// Sets `key` of `m` to `v`, or removes it when `v` is `None`.
fn set(m: &mut Map<String, Value>, key: &str, v: Option<&Value>) {
    match v {
        Some(v) => {
            m.insert(key.to_owned(), v.clone());
        }
        None => {
            m.remove(key);
        }
    }
}

fn object(r: &Request) -> Result<Map<String, Value>, EngineError> {
    match serde_json::to_value(r).map_err(|e| EngineError::Internal(e.to_string()))? {
        Value::Object(m) => Ok(m),
        other => Err(EngineError::Internal(format!(
            "request is not an object: {other}"
        ))),
    }
}

/// `a` in order, then what only `b` has.
fn union<'a>(
    a: impl Iterator<Item = &'a String>,
    b: impl Iterator<Item = &'a String>,
) -> Vec<String> {
    let mut out: Vec<String> = a.cloned().collect();
    for k in b {
        if !out.contains(k) {
            out.push(k.clone());
        }
    }
    out
}

/// `headers.<Name>` for the first entry of each name, `headers.<Name>#<n>` for the
/// n-th.
fn header_keys(headers: &[KeyValue]) -> Vec<String> {
    let mut seen: BTreeMap<&str, usize> = BTreeMap::new();
    headers
        .iter()
        .map(|h| {
            let n = seen.entry(h.key.as_str()).or_default();
            *n += 1;
            if *n == 1 {
                format!("headers.{}", h.key)
            } else {
                format!("headers.{}#{n}", h.key)
            }
        })
        .collect()
}

/// A string as is, anything else as compact JSON.
fn text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

/// An enabled header shows its value, a disabled one the whole entry as compact JSON.
fn header_text(h: &KeyValue) -> Result<String, EngineError> {
    if h.enabled {
        Ok(h.value.clone())
    } else {
        serde_json::to_string(h).map_err(|e| EngineError::Internal(e.to_string()))
    }
}
