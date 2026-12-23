//! Reloads the open workspace when its files change outside the app.
//!
//! Each batch of changed paths reloads the whole workspace and compares it node
//! by node with the model in memory, so the app's own writes (which leave both
//! equal) raise no event. Requests with a draft keep it and are marked in
//! conflict; a drafted request deleted on disk stays in the model so saving it
//! writes its file again (dropping its draft with `TakeDisk` removes it).
//! A write of the app first does the same reload when a file changed since it
//! was read, so a change not seen by the watcher yet is never overwritten.
//! With `reload_on_change` off (`local.yaml`), loaded requests keep their
//! in-memory version and only new and removed files change the tree; a write
//! leaves the file of such a request as it is unless it changed the request.
//! Spec files under `specs/` are not part of the model: their changes are
//! reported as `SpecChanged` and reload nothing. Nothing under `templates/` reloads
//! either: the template files of a batch that changed are reported together as one
//! `TemplatesChanged`. Every batch refreshes the source control status; changes
//! under `.git/` only do that.

use std::collections::BTreeMap;
use std::fs::{File, OpenOptions};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;
use std::sync::{Arc, PoisonError};
use std::thread;

use sendrook_model::{
    Auth, ConflictKind, Extra, FileChangePolicy, Id, Item, Request, RequestSettings, SpecChanged,
    TemplatesChanged, Workspace, WorkspaceEvent,
};
use sendrook_workspace::{
    Opened, SPEC_FILE_LIMIT, SPECS_DIR, TEMPLATES_DIR, is_spec_file, is_template_file,
    spec_revision, template_revision,
};
use tokio::sync::{Mutex, broadcast};

use crate::config::{vars_changed, vars_event};
use crate::send::find;
use crate::{Engine, Paths, Session, publish};

/// Keeps the watcher of the open workspace alive; dropping it stops watching.
pub(crate) struct WatchHandle {
    _watcher: sendrook_workspace::WatchHandle,
}

/// A watcher on the files of a workspace whose batches nothing reloads yet.
pub(crate) struct Watching {
    watcher: sendrook_workspace::WatchHandle,
    batches: Receiver<Vec<PathBuf>>,
    /// Path → revision of each readable spec file when watching started.
    specs: BTreeMap<String, Option<String>>,
    /// Path → revision of each readable template file when watching started.
    templates: BTreeMap<String, Option<String>>,
}

/// Watches `root`; `None` when watching is unavailable. Setting the watcher up
/// walks the workspace tree, so call it off the async threads.
pub(crate) fn watch(root: &Path) -> Option<Watching> {
    // Read before the watcher starts: a change after this point has other bytes
    // and is still reported, while a late event for a file left as it was is not.
    let specs = spec_revisions(root);
    let templates = template_revisions(root);
    let (watcher, batches) = sendrook_workspace::watch(root).ok()?;
    Some(Watching {
        watcher,
        batches,
        specs,
        templates,
    })
}

/// The revision of every template file under `<root>/templates/` that can be read now.
fn template_revisions(root: &Path) -> BTreeMap<String, Option<String>> {
    let canon = crate::root_of(root);
    let Ok(entries) = std::fs::read_dir(canon.join(TEMPLATES_DIR)) else {
        return BTreeMap::new();
    };
    entries
        .flatten()
        .filter_map(|e| {
            let path = format!("{TEMPLATES_DIR}/{}", e.file_name().to_str()?);
            if !is_template_file(&path) {
                return None;
            }
            let revision = file_revision(&canon, &e.path())?;
            Some((path, Some(revision)))
        })
        .collect()
}

/// The workspace path (`templates/…`) of `p` under the canonical `root`, when it
/// names a template file.
fn template_path(root: &Path, p: &Path) -> Option<String> {
    let rel = p.strip_prefix(root).ok()?;
    let mut parts = vec![];
    for c in rel.components() {
        parts.push(c.as_os_str().to_str()?);
    }
    let path = parts.join("/");
    is_template_file(&path).then_some(path)
}

/// Revision of the regular file at `p` (in the canonical `root`) now; `None` when
/// it cannot be read or is a symlink leaving the root.
fn file_revision(root: &Path, p: &Path) -> Option<String> {
    let real = dunce::canonicalize(p).ok()?;
    if !real.starts_with(root) {
        return None;
    }
    let file = open_nonblocking(&real).ok()?;
    // Checked on the open handle: a folder, FIFO or device is never read.
    if !file.metadata().ok()?.is_file() {
        return None;
    }
    // As for specs: one byte past the limit is enough to tell a file over it.
    let mut bytes = Vec::new();
    file.take(SPEC_FILE_LIMIT + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    Some(template_revision(&bytes))
}

/// The revision of every spec file under `<root>/specs/` that can be read now.
fn spec_revisions(root: &Path) -> BTreeMap<String, Option<String>> {
    let canon = crate::root_of(root);
    let specs = canon.join(SPECS_DIR);
    let files = sendrook_workspace::list_specs(&canon).unwrap_or_default();
    files
        .into_iter()
        .filter_map(|f| spec_changed(&canon, &specs, &canon.join(&f.path)))
        .filter(|c| c.revision.is_some())
        .map(|c| (c.path, c.revision))
        .collect()
}

/// On each batch of `watching`: reports the spec files under `<root>/specs/` that
/// changed on `spec_events` and the template files under `<root>/templates/` on
/// `template_events` (skipping, once, each revision the engine wrote itself), and
/// reloads the session at `root` when any other file changed.
pub(crate) fn start(engine: &Engine, root: &Path, watching: Watching) -> WatchHandle {
    let Watching {
        watcher,
        batches,
        specs: started,
        templates: templates_started,
    } = watching;
    let session = Arc::downgrade(&engine.session);
    let shared = Arc::downgrade(&engine.shared);
    let paths = Arc::clone(&engine.paths);
    let (root, events) = (root.to_path_buf(), engine.events.clone());
    let (spec_events, spec_seen) = (engine.spec_events.clone(), Arc::clone(&engine.spec_seen));
    let template_events = engine.template_events.clone();
    let template_seen = Arc::clone(&engine.template_seen);
    let git = Arc::clone(&engine.git);
    // Batches carry paths under the canonical root.
    let canon = crate::root_of(&root);
    let specs = canon.join(SPECS_DIR);
    let templates = canon.join(TEMPLATES_DIR);
    // Ends once the handle is dropped with its session, or the engine is gone.
    thread::spawn(move || {
        // Path → revision last reported or skipped as the app's own (at first, the
        // one when watching started): one burst may come as several batches with
        // the same bytes.
        let mut reported = started;
        let mut templates_reported = templates_started;
        while let Ok(batch) = batches.recv() {
            let (Some(session), Some(shared)) = (session.upgrade(), shared.upgrade()) else {
                return;
            };
            let (spec_paths, rest): (Vec<_>, Vec<_>) =
                batch.into_iter().partition(|p| p.starts_with(&specs));
            // Every path under `templates/` (folders, temporary files of a write,
            // `.DS_Store`) stays out of the reload; only template files are reported.
            let (template_paths, rest): (Vec<_>, Vec<_>) =
                rest.into_iter().partition(|p| p.starts_with(&templates));
            let mut changed_templates = vec![];
            for p in template_paths {
                let Some(path) = template_path(&canon, &p) else {
                    continue;
                };
                if changed_templates.contains(&path) {
                    continue;
                }
                let revision = file_revision(&canon, &p);
                // As for specs: the app's own write is skipped once.
                let seen = template_seen
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .remove(&path);
                let own = seen.as_ref() == Some(&revision);
                let last = templates_reported.insert(path.clone(), revision.clone());
                if own || last.unwrap_or(None) == revision {
                    continue;
                }
                changed_templates.push(path);
            }
            if !changed_templates.is_empty() {
                // No subscriber is not an error.
                let _ = template_events.send(TemplatesChanged {
                    paths: changed_templates,
                });
            }
            for p in spec_paths {
                let Some(changed) = spec_changed(&canon, &specs, &p) else {
                    continue;
                };
                // The app's own write is skipped once, and other bytes seen since
                // supersede it: the same bytes coming back later from outside are a
                // change again.
                let seen = spec_seen
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .remove(&changed.path);
                let own = seen.is_some() && seen == changed.revision;
                let last = reported.insert(changed.path.clone(), changed.revision.clone());
                if own || last.as_ref() == Some(&changed.revision) {
                    continue;
                }
                // No subscriber is not an error.
                let _ = spec_events.send(changed);
            }
            let in_git = |p: &PathBuf| {
                p.strip_prefix(&canon)
                    .unwrap_or(p)
                    .components()
                    .any(|c| c.as_os_str() == ".git")
            };
            if rest.iter().any(|p| !in_git(p)) {
                reload(&session, &paths, &root, &events, shared.file_change());
            }
            git.request_refresh();
        }
    });
    WatchHandle { _watcher: watcher }
}

/// The change of spec file `p` (under `specs`, in the canonical `root`): its
/// workspace path and the revision of its bytes now (`None` once gone). `None`
/// for names that are not specs, symlinks leaving the root, and anything but a
/// regular file (a folder, FIFO or device is never read).
fn spec_changed(root: &Path, specs: &Path, p: &Path) -> Option<SpecChanged> {
    let rel = p.strip_prefix(specs).ok()?;
    let mut path = SPECS_DIR.to_owned();
    for c in rel.components() {
        path.push('/');
        path.push_str(c.as_os_str().to_str()?);
    }
    if !is_spec_file(&path) {
        return None;
    }
    let gone = || SpecChanged {
        path: path.clone(),
        revision: None,
    };
    let Ok(real) = dunce::canonicalize(p) else {
        return Some(gone());
    };
    if !real.starts_with(root) {
        return None;
    }
    let Ok(file) = open_nonblocking(&real) else {
        return Some(gone());
    };
    // Checked on the open handle, so a swap after the path test reads nothing else.
    if !file.metadata().ok()?.is_file() {
        return None;
    }
    // One byte past the limit is enough to tell a file over it: its revision then
    // matches no text the app can open, and reading it says it is too large.
    let mut bytes = Vec::new();
    if file
        .take(SPEC_FILE_LIMIT + 1)
        .read_to_end(&mut bytes)
        .is_err()
    {
        return Some(gone());
    }
    let revision = Some(spec_revision(&bytes));
    Some(SpecChanged { path, revision })
}

/// Opens `p` for reading without waiting for a writer (a FIFO) or following a
/// last-part symlink put there after `p` was resolved.
fn open_nonblocking(p: &Path) -> std::io::Result<File> {
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW);
    }
    options.open(p)
}

/// Reloads the session at `root` from disk and broadcasts what differs.
fn reload(
    session: &Mutex<Option<Session>>,
    paths: &Paths,
    root: &Path,
    events: &broadcast::Sender<WorkspaceEvent>,
    user: FileChangePolicy,
) {
    // Held while reading, so no save of the app is half-written on disk.
    let mut slot = session.blocking_lock();
    let Some(s) = slot.as_mut().filter(|s| s.root == root) else {
        return;
    };
    // The app's own writes leave the files as last read or written.
    let disk_changed = sendrook_workspace::changed_on_disk(root, &s.index);
    // A file caught mid-write fails to parse; the write completing it is seen next.
    let Ok(opened) = sendrook_workspace::open(root) else {
        return;
    };
    merge(s, opened, paths, events, user, disk_changed);
}

/// Makes `opened` (just read from the disk of `s`) the model of `s`, keeping
/// drafts as the file change policy says (the workspace's own, else `user`), and
/// broadcasts what differs. A file changed outside the app (`disk_changed`) is
/// broadcast even when the model it loads is equal (a pull that left conflict
/// markers around the app's own version). Returns the conflicts it raised.
pub(crate) fn merge(
    s: &mut Session,
    opened: Opened,
    paths: &Paths,
    events: &broadcast::Sender<WorkspaceEvent>,
    user: FileChangePolicy,
    disk_changed: bool,
) -> Vec<(Id, ConflictKind)> {
    let mut ws = opened.workspace;
    let policy = s.file_change.unwrap_or(user);
    let mut kept = BTreeMap::new();
    if !s.reload_on_change {
        // Reloading is off: requests already loaded keep their in-memory version
        // (what is on disk is kept aside for writes); new and removed files still
        // change the tree.
        let loaded = nodes(&s.workspace);
        for c in &mut ws.collections {
            keep_loaded(&loaded, &mut c.items, &mut kept);
        }
    }
    s.kept = kept;
    if policy == FileChangePolicy::ReloadIfClean {
        // A draft still equal to the saved request holds no edit: the disk wins.
        let old = &s.workspace;
        s.drafts.0.retain(|id, draft| {
            let saved = find(old, *id).map(|(r, _)| r);
            saved != Some(&draft.request) || find(&ws, *id).map(|(r, _)| r) == saved
        });
    }

    let missing: Vec<Id> = s
        .drafts
        .0
        .keys()
        .copied()
        .filter(|id| find(&s.workspace, *id).is_some() && find(&ws, *id).is_none())
        .collect();
    // Only a file that was there is newly deleted; re-inserted ones never were.
    let deleted: Vec<Id> = missing
        .iter()
        .copied()
        .filter(|id| s.index.path(*id).is_some())
        .collect();
    for id in &missing {
        reinsert(&s.workspace, &mut ws, *id);
    }
    // Even with an equal model, the files read are now the ones to compare against.
    s.index = opened.file_index;
    s.read_only = opened.read_only;
    publish(paths, s);
    if ws == s.workspace && deleted.is_empty() && !disk_changed {
        return vec![];
    }

    let (old, new) = (nodes(&s.workspace), nodes(&ws));
    let changed: Vec<Id> = new
        .iter()
        .filter(|(id, node)| old.get(*id) != Some(*node))
        .map(|(id, _)| *id)
        .collect();
    let removed: Vec<Id> = old
        .keys()
        .filter(|id| !new.contains_key(*id))
        .copied()
        .collect();
    let mut conflicts: Vec<(Id, ConflictKind)> = changed
        .iter()
        .filter(|id| s.drafts.0.contains_key(*id))
        .map(|id| (*id, ConflictKind::ChangedOnDisk))
        .collect();
    conflicts.extend(deleted.iter().map(|id| (*id, ConflictKind::DeletedOnDisk)));
    if policy == FileChangePolicy::KeepMine {
        // The edits stay as they are; the next save writes them over the disk.
        conflicts.clear();
    }
    for (id, kind) in &conflicts {
        if let Some(draft) = s.drafts.0.get_mut(id) {
            // The version both sides started from: the model before this change, unless
            // the draft was already in conflict with an earlier one.
            if (draft.conflict.is_none() || !s.conflict_bases.contains_key(id))
                && let Some((base, _)) = find(&s.workspace, *id)
            {
                s.conflict_bases.insert(*id, base.clone());
            }
            draft.conflict = Some(*kind);
        }
    }

    if vars_changed(&s.workspace, &ws) {
        s.vars_revision += 1;
    }
    s.workspace = ws;
    // Nobody listening is fine: the model is reloaded either way.
    let _ = events.send(WorkspaceEvent {
        changed,
        removed,
        conflicts: conflicts.clone(),
        ..vars_event(s)
    });
    conflicts
}

/// A node as compared between loads: a request, or a container's own fields
/// and the ids of its children (their content is compared as their own nodes).
#[derive(PartialEq)]
enum Node<'a> {
    Request(&'a Request),
    Container {
        name: &'a str,
        description: &'a str,
        auth: &'a Auth,
        settings: &'a RequestSettings,
        extra: &'a Extra,
        children: Vec<Id>,
    },
}

fn nodes(ws: &Workspace) -> BTreeMap<Id, Node<'_>> {
    let mut out = BTreeMap::new();
    for c in &ws.collections {
        out.insert(
            c.id,
            container(
                &c.name,
                &c.description,
                &c.auth,
                &c.settings,
                &c.extra,
                &c.items,
            ),
        );
        item_nodes(&c.items, &mut out);
    }
    out
}

fn item_nodes<'a>(items: &'a [Item], out: &mut BTreeMap<Id, Node<'a>>) {
    for item in items {
        match item {
            Item::Request(r) => {
                out.insert(r.id, Node::Request(r));
            }
            Item::Folder(f) => {
                out.insert(
                    f.id,
                    container(
                        &f.name,
                        &f.description,
                        &f.auth,
                        &f.settings,
                        &f.extra,
                        &f.items,
                    ),
                );
                item_nodes(&f.items, out);
            }
        }
    }
}

fn container<'a>(
    name: &'a str,
    description: &'a str,
    auth: &'a Auth,
    settings: &'a RequestSettings,
    extra: &'a Extra,
    items: &[Item],
) -> Node<'a> {
    Node::Container {
        name,
        description,
        auth,
        settings,
        extra,
        children: items
            .iter()
            .map(|item| match item {
                Item::Request(r) => r.id,
                Item::Folder(f) => f.id,
            })
            .collect(),
    }
}

/// Replaces every request under `items` that `loaded` has with that version,
/// putting the replaced one (as on disk) in `kept` when they differ.
fn keep_loaded(
    loaded: &BTreeMap<Id, Node<'_>>,
    items: &mut [Item],
    kept: &mut BTreeMap<Id, Request>,
) {
    for item in items {
        match item {
            Item::Request(r) => {
                if let Some(Node::Request(old)) = loaded.get(&r.id)
                    && **old != *r
                {
                    let disk = std::mem::replace(r, (*old).clone());
                    kept.insert(disk.id, disk);
                }
            }
            Item::Folder(f) => keep_loaded(loaded, &mut f.items, kept),
        }
    }
}

/// Puts request `id` of `old` back into `ws` at its old place, if that parent
/// still exists there.
fn reinsert(old: &Workspace, ws: &mut Workspace, id: Id) {
    let Some((parent, index, request)) = old
        .collections
        .iter()
        .find_map(|c| place(&c.items, c.id, id))
    else {
        return;
    };
    let items = ws.collections.iter_mut().find_map(|c| {
        if c.id == parent {
            Some(&mut c.items)
        } else {
            items_mut(&mut c.items, parent)
        }
    });
    if let Some(items) = items {
        items.insert(index.min(items.len()), Item::Request(request.clone()));
    }
}

/// Parent id, position and value of request `id` under `items` (children of `parent`).
fn place(items: &[Item], parent: Id, id: Id) -> Option<(Id, usize, &Request)> {
    items.iter().enumerate().find_map(|(i, item)| match item {
        Item::Request(r) if r.id == id => Some((parent, i, r)),
        Item::Request(_) => None,
        Item::Folder(f) => place(&f.items, f.id, id),
    })
}

/// Children of folder `id` somewhere under `items`.
fn items_mut(items: &mut [Item], id: Id) -> Option<&mut Vec<Item>> {
    items.iter_mut().find_map(|item| match item {
        Item::Folder(f) => {
            if f.id == id {
                Some(&mut f.items)
            } else {
                items_mut(&mut f.items, id)
            }
        }
        Item::Request(_) => None,
    })
}

impl Engine {
    /// Workspace changes detected on disk.
    pub fn subscribe(&self) -> broadcast::Receiver<WorkspaceEvent> {
        self.events.subscribe()
    }
}
