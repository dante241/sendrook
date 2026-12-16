//! Generating and syncing a collection from a spec: preview, commit, undo.

use std::collections::{BTreeMap, HashMap, HashSet};

use sendrook_model::{
    Collection, ConflictKind, Diagnostic, Id, Item, Request, SyncPlan, SyncReport, SyncUndone,
    UndoId, WorkspaceEvent,
};
use sendrook_spec::hash::fnv1a64;
use sendrook_spec::sync::{self, Applied, SpecSource};

use crate::config::vars_event;
use crate::import::request_paths;
use crate::leaks;
use crate::ops::{remove, request_mut};
use crate::send::find;
use crate::undo::{Entry, SyncUndo};
use crate::{Engine, EngineError, Session, tree_of};

/// The pending sync preview of the session (one slot: a newer preview replaces it).
pub(crate) struct Pending {
    id: Id,
    path: String,
    revision: String,
    collection: Option<Id>,
    planned: sync::Planned,
    /// Every request of the collection the plan touches, with the ids of the folders
    /// it sits in, as it was at the preview.
    touched: HashMap<Id, (Vec<Id>, Request)>,
}

impl Engine {
    /// Sync plan of the spec at `path` into `collection` (`None` = a new collection).
    pub async fn spec_sync_preview(
        &self,
        path: &str,
        collection: Option<Id>,
    ) -> Result<SyncPlan, EngineError> {
        let mut s = self.session().await?;
        self.refresh(&mut s).await?;
        let ours = match collection {
            Some(id) => Some(collection_of(&s, id)?.clone()),
            None => None,
        };
        let (root, owned) = (s.root.clone(), path.to_owned());
        let (planned, revision, ours) = self
            .blocking(move || {
                let (text, revision) = sendrook_workspace::read_spec(&root, &owned)?;
                let (value, _) = sendrook_spec::parse(&text)?;
                let source = SpecSource {
                    path: &owned,
                    hash: format!("{:016x}", fnv1a64(text.as_bytes())),
                };
                let planned = sync::plan(&value, &source, ours.as_ref())?;
                Ok::<_, EngineError>((planned, revision, ours))
            })
            .await??;
        let touched = match &ours {
            Some(c) => {
                let ids: HashSet<Id> = planned
                    .updated
                    .iter()
                    .filter_map(|u| u.request)
                    .chain(planned.conflicts.iter().filter_map(|c| c.request))
                    .chain(planned.moved.iter().map(|m| m.request))
                    .chain(planned.orphaned.iter().map(|o| o.request))
                    .collect();
                located(c)
                    .into_iter()
                    .filter(|(id, _)| ids.contains(id))
                    .map(|(id, (path, r))| (id, (path, r.clone())))
                    .collect()
            }
            None => HashMap::new(),
        };
        let collection_name = match ours {
            Some(c) => c.name,
            None => planned
                .generated
                .imported
                .collections
                .first()
                .map(|c| c.name.clone())
                .unwrap_or_default(),
        };
        let id = Id::new();
        let plan = SyncPlan {
            id,
            spec: path.to_owned(),
            spec_revision: revision.clone(),
            collection,
            collection_name,
            added: planned.added.clone(),
            updated: planned.updated.clone(),
            conflicts: planned.conflicts.clone(),
            moved: planned.moved.clone(),
            orphaned: planned.orphaned.clone(),
            unchanged: planned.unchanged,
            relink: planned.relink,
            warnings: planned.warnings.clone(),
        };
        s.spec_sync = Some(Pending {
            id,
            path: path.to_owned(),
            revision,
            collection,
            planned,
            touched,
        });
        Ok(plan)
    }

    /// Applies the preview `id` with the selected `include` keys and `theirs` conflicts:
    /// the collection (and its variables) in one write, the examples of the new
    /// requests, then the selected orphans to the trash. Nothing is written when the
    /// preview is not the pending one or its spec changed since, the variables
    /// revision is old, or a key is unknown or none is selected.
    pub async fn spec_sync_commit(
        &self,
        id: Id,
        include: Vec<String>,
        theirs: Vec<String>,
        expected_vars_revision: u64,
    ) -> Result<SyncReport, EngineError> {
        let mut s = self.session().await?;
        let (path, revision, target) = match &s.spec_sync {
            Some(p) if p.id == id => (p.path.clone(), p.revision.clone(), p.collection),
            _ => return Err(EngineError::SpecSyncExpired),
        };
        let root = s.root.clone();
        let now = self
            .blocking(move || sendrook_workspace::read_spec(&root, &path))
            .await?;
        if now.ok().is_none_or(|(_, r)| r != revision) {
            return Err(EngineError::SpecSyncExpired);
        }
        self.refresh(&mut s).await?;
        if expected_vars_revision != s.vars_revision {
            return Err(EngineError::StaleVarsRevision);
        }
        let ours = match target {
            Some(c) => Some(collection_of(&s, c)?),
            None => None,
        };
        let pending = s.spec_sync.as_ref().ok_or(EngineError::SpecSyncExpired)?;
        // A request edited, moved or removed since the preview would be overwritten.
        let now = ours.map(located).unwrap_or_default();
        if pending
            .touched
            .iter()
            .any(|(id, (path, r))| now.get(id).is_none_or(|(p, n)| p != path || *n != r))
        {
            return Err(EngineError::SpecSyncStale);
        }
        let Applied {
            collection,
            created,
            updated,
            delete,
            mut examples,
        } = sync::apply(ours, &pending.planned, &include, &theirs)?;
        // Examples drawn from the spec are no saved examples of a mock: the spec serves them.
        for e in &mut examples {
            (e.example.extra).insert("openapi".into(), serde_json::json!({"generated": true}));
        }
        let cid = collection.id;
        // Every request of the collection the commit changes (links included), as it was.
        let old: HashMap<Id, &Request> = ours
            .map(|c| requests(&c.items).into_iter().map(|r| (r.id, r)).collect())
            .unwrap_or_default();
        let before: Vec<Request> = requests(&collection.items)
            .into_iter()
            .filter_map(|r| old.get(&r.id).filter(|o| **o != r).map(|o| (*o).clone()))
            .collect();
        let collection_before = ours.map(fields);
        // Plaintext secrets the spec's examples put into the written requests, as import warns.
        let mut paths = BTreeMap::new();
        request_paths(&collection.items, &collection.name, &mut paths);
        let leaks: Vec<Diagnostic> = requests(&collection.items)
            .into_iter()
            .filter(|r| created.contains(&r.id) || updated.contains(&r.id))
            .flat_map(|r| {
                let location = paths.get(&r.id).cloned().unwrap_or_default();
                leaks::scan(r, &r.auth)
                    .into_iter()
                    .map(move |i| i.diagnostic.arg("location", &location))
            })
            .collect();

        self.write_vars(&mut s, expected_vars_revision, |ws| {
            match ws.collections.iter_mut().find(|c| c.id == cid) {
                Some(c) => *c = collection,
                None => ws.collections.push(collection),
            }
            Ok(())
        })
        .await?;
        s.spec_sync = None;
        let mut warnings = std::mem::take(&mut s.untrashed);
        // A new collection goes as a whole when its examples cannot be written.
        let written = if target.is_some() {
            &created
        } else {
            &vec![cid]
        };
        self.write_examples(&mut s, examples, written).await?;
        let mut delete_undo = None;
        if !delete.is_empty() {
            let receipt = self.delete_in(&mut s, &delete).await?;
            delete_undo = Some(receipt.undo);
            warnings.extend(receipt.warnings);
        }

        let after: Vec<Request> = before
            .iter()
            .filter_map(|b| find(&s.workspace, b.id).map(|(r, _)| r.clone()))
            .collect();
        let collection_after = fields(collection_of(&s, cid)?);
        warnings.extend(leaks);
        let mut changed: Vec<Id> = created.clone();
        changed.extend(before.iter().map(|r| r.id));
        changed.push(cid);
        let conflicts = mark_conflicts(&mut s, &before);
        let undo = s.undo.push(
            &self.shared.undo_ids,
            Entry::Sync(Box::new(SyncUndo {
                before,
                after,
                created: created.clone(),
                collection_before,
                collection_after,
                delete_undo,
            })),
        );
        // Nobody listening is fine.
        let _ = self.events.send(WorkspaceEvent {
            changed,
            removed: delete.clone(),
            conflicts,
            ..vars_event(&s)
        });
        Ok(SyncReport {
            collection: cid,
            created,
            updated,
            deleted: delete,
            undo,
            delete_undo,
            tree: tree_of(&s.root, &s.workspace, s.read_only),
            warnings,
        })
    }

    /// Undoes the sync recorded as `undo`, with the deletions of the same commit:
    /// each request still as the commit left it gets its earlier version back (the
    /// others are kept, with `spec.sync_undo_stale`), the created requests go to the
    /// trash (the whole collection when the commit created it), the collection's own
    /// fields return, and the deleted requests come back.
    pub async fn spec_sync_undo(&self, undo: UndoId) -> Result<SyncUndone, EngineError> {
        let mut s = self.session().await?;
        if s.read_only {
            return Err(EngineError::ReadOnly);
        }
        self.refresh(&mut s).await?;
        let u = s
            .undo
            .get(undo)
            .and_then(Entry::sync)
            .cloned()
            .ok_or(EngineError::UndoExpired)?;
        let cid = u.collection_after.id;
        let mut warnings = vec![];
        let mut restore = vec![];
        let mut bases = vec![];
        for (b, a) in u.before.into_iter().zip(&u.after) {
            match find(&s.workspace, a.id) {
                Some((r, _)) if r == a => {
                    bases.push(r.clone());
                    restore.push(b);
                }
                Some((r, _)) => warnings.push(stale(&r.name)),
                None => {}
            }
        }
        let current = s.workspace.collections.iter().find(|c| c.id == cid);
        let drop_collection = u.collection_before.is_none() && current.is_some();
        let back = match (u.collection_before, current) {
            (Some(b), Some(c)) if fields(c) == u.collection_after => Some(b),
            (Some(_), Some(c)) => {
                warnings.push(stale(&c.name));
                None
            }
            _ => None,
        };
        let removed: Vec<Id> = match current {
            Some(c) if drop_collection => requests(&c.items).iter().map(|r| r.id).collect(),
            _ => u
                .created
                .into_iter()
                .filter(|id| find(&s.workspace, *id).is_some())
                .collect(),
        };
        let mut changed: Vec<Id> = restore.iter().map(|r| r.id).collect();
        let rev = s.vars_revision;
        let gone: HashSet<Id> = removed.iter().copied().collect();
        self.write_vars(&mut s, rev, |ws| {
            for r in restore {
                if let Some(slot) = request_mut(ws, r.id) {
                    *slot = r;
                }
            }
            if drop_collection {
                remove(ws, cid)?;
            } else {
                removed
                    .iter()
                    .try_for_each(|id| remove(ws, *id).map(|_| ()))?;
            }
            if let Some(b) = back
                && let Some(c) = ws.collections.iter_mut().find(|c| c.id == cid)
            {
                let items = std::mem::take(&mut c.items);
                *c = Collection { items, ..b };
            }
            ws.examples.retain(|_, e| !gone.contains(&e.request_id));
            Ok(())
        })
        .await?;
        warnings.append(&mut s.untrashed);

        if let Some(d) = u.delete_undo {
            let had: HashSet<Id> = all_requests(&s).collect();
            match self.restore_files(&mut s, d, false).await {
                // Already restored by the user.
                Err(EngineError::UndoExpired) => {}
                r => r?,
            }
            let back: Vec<Id> = all_requests(&s).filter(|id| !had.contains(id)).collect();
            changed.extend(back);
        }
        s.undo.remove(undo);

        let mut removed: Vec<Id> = gone.into_iter().collect();
        if drop_collection {
            removed.push(cid);
        } else {
            changed.push(cid);
        }
        let conflicts = mark_conflicts(&mut s, &bases);
        // Nobody listening is fine.
        let _ = self.events.send(WorkspaceEvent {
            changed,
            removed,
            conflicts,
            ..vars_event(&s)
        });
        Ok(SyncUndone {
            tree: tree_of(&s.root, &s.workspace, s.read_only),
            warnings,
        })
    }
}

fn collection_of(s: &Session, id: Id) -> Result<&Collection, EngineError> {
    s.workspace
        .collections
        .iter()
        .find(|c| c.id == id)
        .ok_or(EngineError::NotFound(id))
}

/// The collection's own fields, without its items.
fn fields(c: &Collection) -> Collection {
    Collection {
        id: c.id,
        name: c.name.clone(),
        auth: c.auth.clone(),
        settings: c.settings.clone(),
        description: c.description.clone(),
        variables: c.variables.clone(),
        headers: c.headers.clone(),
        items: vec![],
        scripts: c.scripts.clone(),
        extra: c.extra.clone(),
    }
}

/// Every request of `c` by id, with the ids of the folders it sits in.
fn located(c: &Collection) -> HashMap<Id, (Vec<Id>, &Request)> {
    fn walk<'a>(
        items: &'a [Item],
        path: &mut Vec<Id>,
        out: &mut HashMap<Id, (Vec<Id>, &'a Request)>,
    ) {
        for item in items {
            match item {
                Item::Folder(f) => {
                    path.push(f.id);
                    walk(&f.items, path, out);
                    path.pop();
                }
                Item::Request(r) => {
                    out.insert(r.id, (path.clone(), r));
                }
            }
        }
    }
    let mut out = HashMap::new();
    walk(&c.items, &mut vec![], &mut out);
    out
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

fn all_requests(s: &Session) -> impl Iterator<Item = Id> + '_ {
    s.workspace
        .collections
        .iter()
        .flat_map(|c| requests(&c.items))
        .map(|r| r.id)
}

fn stale(name: &str) -> Diagnostic {
    Diagnostic::new(
        "spec.sync_undo_stale",
        format!("{name} changed after the sync and was not restored"),
    )
    .arg("name", name)
}

/// Marks the open drafts of the requests the sync rewrote as changed on disk, each
/// with `bases` (the request before the rewrite) as the version both sides started
/// from, as the watcher would; the conflicts for the event.
fn mark_conflicts(s: &mut Session, bases: &[Request]) -> Vec<(Id, ConflictKind)> {
    let mut out = vec![];
    for base in bases {
        let id = base.id;
        if let Some(draft) = s.drafts.0.get_mut(&id) {
            if draft.conflict.is_none() || !s.conflict_bases.contains_key(&id) {
                s.conflict_bases.insert(id, base.clone());
            }
            draft.conflict = Some(ConflictKind::ChangedOnDisk);
            out.push((id, ConflictKind::ChangedOnDisk));
        }
    }
    out
}
