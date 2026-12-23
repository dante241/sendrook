//! Workspace structure operations: tree, create/rename/delete/move items.
//! Every mutation is written to disk before it returns.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::PoisonError;

use sendrook_model::{
    ApiKeyAuth, Auth, AuthPlacement, BasicAuth, BearerAuth, Body, CURRENT_FORMAT_VERSION,
    Collection, ConflictKind, DeleteReceipt, DigestAuth, Environment, Example, ExampleBody, Extra,
    Folder, Id, Item, KeyValue, MultipartPart, NewItem, ParentRef, PartValue, RawLang, Request,
    RequestKind, RequestSettings, UndoId, Variable, Workspace, WorkspaceTemplate, WorkspaceTree,
};
use sendrook_spec::link::strip;
use sendrook_workspace::{BodySource, FileIndex, MANIFEST, Opened};

use crate::paths::{canonical_root, checked};
use crate::send::find;
use crate::{Engine, EngineError, Session, examples, publish, tree_of, undo, watch};

/// A collection or an item, as removed from (or inserted into) its parent.
// One value per removed node; boxing would only complicate matching.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone)]
pub(crate) enum Node {
    Collection(Collection),
    Item(Item),
}

/// A deleted node and where it was, for restoring it.
#[derive(Debug, Clone)]
pub(crate) struct Removed {
    parent: ParentRef,
    index: usize,
    node: Node,
}

/// Removes `files` (best effort): bodies written for examples never saved.
pub(crate) fn remove_files(files: &[PathBuf]) {
    for f in files {
        let _ = std::fs::remove_file(f);
    }
}

/// Fills a just-created workspace at `dir` with the content of `template`.
pub(crate) fn apply_template(
    dir: &Path,
    opened: &mut Opened,
    template: WorkspaceTemplate,
) -> Result<(), EngineError> {
    match template {
        WorkspaceTemplate::Empty => Ok(()),
        WorkspaceTemplate::Demo => {
            let ws = &mut opened.workspace;
            let development = demo_environment();
            ws.default_env = Some(development.id);
            ws.environments.push(development);
            ws.collections.push(demo_collection());
            ws.collections.push(auth_collection());
            sendrook_workspace::save(&opened.workspace, dir, &mut opened.file_index)?;
            Ok(())
        }
    }
}

/// `Development`, holding the `baseUrl` every demo request starts with.
fn demo_environment() -> Environment {
    Environment {
        id: Id::new(),
        name: "Development".into(),
        color: None,
        variables: vec![Variable {
            key: "baseUrl".into(),
            value: "https://httpbin.org".into(),
            enabled: true,
            prompt: false,
            secret: false,
            description: None,
            extra: Extra::new(),
        }],
        extra: Extra::new(),
    }
}

/// A request to httpbin: `method` on `{{baseUrl}}` + `path`.
fn demo_request(name: &str, method: &str, path: &str) -> Request {
    let mut r = Request::new_of_kind(name, RequestKind::Http);
    r.method = method.into();
    r.url = format!("{{{{baseUrl}}}}{path}");
    r
}

fn demo_collection_named(name: &str, requests: Vec<Request>) -> Collection {
    Collection {
        variables: vec![],
        headers: vec![],
        id: Id::new(),
        name: name.into(),
        auth: Auth::Inherit,
        settings: RequestSettings::default(),
        description: String::new(),
        items: requests.into_iter().map(Item::Request).collect(),
        extra: Extra::new(),
        scripts: Default::default(),
    }
}

/// `Demo`: one request per method and body type.
fn demo_collection() -> Collection {
    let json = |text: &str| Body::raw(RawLang::Json, text);
    let mut get = demo_request("Get JSON", "GET", "/get");
    get.params = vec![KeyValue::new("page", "1")];
    let mut post = demo_request("Post JSON", "POST", "/post");
    post.body = json("{\n  \"name\": \"Sendrook\"\n}");
    let mut path = demo_request("Path parameter", "GET", "/anything/:id");
    path.path_params = vec![KeyValue::new("id", "42")];
    let mut form = demo_request("Post form", "POST", "/post");
    form.body = Body::form_urlencoded(vec![
        KeyValue::new("name", "Sendrook"),
        KeyValue::new("plan", "free"),
    ]);
    let mut multipart = demo_request("Post multipart", "POST", "/post");
    multipart.body = Body::multipart(vec![
        MultipartPart::new("name", PartValue::text("Sendrook")),
        MultipartPart::new("note", PartValue::text("a text part")),
    ]);
    let mut xml = demo_request("Post XML", "POST", "/post");
    xml.body = Body::raw(RawLang::Xml, "<user>\n  <name>Sendrook</name>\n</user>");
    let mut text = demo_request("Post text", "POST", "/post");
    text.body = Body::raw(RawLang::Text, "Hello from Sendrook");
    let mut put = demo_request("Put JSON", "PUT", "/put");
    put.body = json("{\n  \"name\": \"Sendrook\"\n}");
    let mut patch = demo_request("Patch JSON", "PATCH", "/patch");
    patch.body = json("{\n  \"plan\": \"pro\"\n}");
    let delete = demo_request("Delete", "DELETE", "/delete");
    let mut status = demo_request("Status code", "GET", "/status/:code");
    status.path_params = vec![KeyValue::new("code", "418")];
    let mut headers = demo_request("Response headers", "GET", "/response-headers");
    headers.params = vec![KeyValue::new("X-Demo", "Sendrook")];
    demo_collection_named(
        "Demo",
        vec![
            get, post, path, form, multipart, xml, text, put, patch, delete, status, headers,
        ],
    )
}

/// `Auth`: one request per common scheme, with httpbin's demo credentials.
fn auth_collection() -> Collection {
    let mut basic = demo_request("Basic auth", "GET", "/basic-auth/user/passwd");
    basic.auth = Auth::Basic(BasicAuth {
        username: "user".into(),
        password: "passwd".into(),
        extra: Extra::new(),
    });
    let mut digest = demo_request("Digest auth", "GET", "/digest-auth/auth/user/passwd");
    digest.auth = Auth::Digest(DigestAuth {
        username: "user".into(),
        password: "passwd".into(),
        algorithm: None,
        qop: None,
        extra: Extra::new(),
    });
    let mut bearer = demo_request("Bearer token", "GET", "/bearer");
    bearer.auth = Auth::Bearer(BearerAuth {
        token: "demo-token".into(),
        prefix: None,
        extra: Extra::new(),
    });
    let mut api_key = demo_request("API key", "GET", "/headers");
    api_key.auth = Auth::ApiKey(ApiKeyAuth {
        key: "X-API-Key".into(),
        value: "demo-key".into(),
        add_to: AuthPlacement::Header,
        extra: Extra::new(),
    });
    demo_collection_named("Auth", vec![basic, digest, bearer, api_key])
}

fn new_node(kind: NewItem, id: Id, name: &str) -> Node {
    match kind {
        NewItem::Collection => Node::Collection(Collection {
            variables: vec![],
            headers: vec![],
            id,
            name: name.into(),
            auth: Auth::Inherit,
            settings: RequestSettings::default(),
            description: String::new(),
            items: vec![],
            extra: Extra::new(),
            scripts: Default::default(),
        }),
        NewItem::Folder => Node::Item(Item::Folder(Folder {
            variables: vec![],
            headers: vec![],
            id,
            name: name.into(),
            auth: Auth::Inherit,
            settings: RequestSettings::default(),
            description: String::new(),
            items: vec![],
            extra: Extra::new(),
            scripts: Default::default(),
        })),
        NewItem::Request => Node::Item(Item::Request(Request {
            id,
            ..Request::new_of_kind(name, RequestKind::Http)
        })),
    }
}

fn item_id(item: &Item) -> Id {
    match item {
        Item::Folder(f) => f.id,
        Item::Request(r) => r.id,
    }
}

fn container_id(parent: ParentRef) -> Option<Id> {
    match parent {
        ParentRef::Workspace => None,
        ParentRef::Collection(id) | ParentRef::Folder(id) => Some(id),
    }
}

/// Children of the collection or folder `id`.
pub(crate) fn items_mut(ws: &mut Workspace, id: Id) -> Option<&mut Vec<Item>> {
    ws.collections.iter_mut().find_map(|c| {
        if c.id == id {
            Some(&mut c.items)
        } else {
            items_in_mut(&mut c.items, id)
        }
    })
}

fn items_in_mut(items: &mut [Item], id: Id) -> Option<&mut Vec<Item>> {
    items.iter_mut().find_map(|item| match item {
        Item::Folder(f) => {
            if f.id == id {
                Some(&mut f.items)
            } else {
                items_in_mut(&mut f.items, id)
            }
        }
        Item::Request(_) => None,
    })
}

/// Parent and position of node `id`.
fn locate(ws: &Workspace, id: Id) -> Option<(ParentRef, usize)> {
    if let Some(i) = ws.collections.iter().position(|c| c.id == id) {
        return Some((ParentRef::Workspace, i));
    }
    ws.collections
        .iter()
        .find_map(|c| locate_in(&c.items, ParentRef::Collection(c.id), id))
}

fn locate_in(items: &[Item], parent: ParentRef, id: Id) -> Option<(ParentRef, usize)> {
    items.iter().enumerate().find_map(|(i, item)| match item {
        _ if item_id(item) == id => Some((parent, i)),
        Item::Folder(f) => locate_in(&f.items, ParentRef::Folder(f.id), id),
        Item::Request(_) => None,
    })
}

/// Name and settings of node `id`.
pub(crate) fn node_fields(
    ws: &mut Workspace,
    id: Id,
) -> Option<(&mut String, &mut RequestSettings)> {
    ws.collections.iter_mut().find_map(|c| {
        if c.id == id {
            Some((&mut c.name, &mut c.settings))
        } else {
            fields_in(&mut c.items, id)
        }
    })
}

fn fields_in(items: &mut [Item], id: Id) -> Option<(&mut String, &mut RequestSettings)> {
    items.iter_mut().find_map(|item| match item {
        Item::Folder(f) => {
            if f.id == id {
                Some((&mut f.name, &mut f.settings))
            } else {
                fields_in(&mut f.items, id)
            }
        }
        Item::Request(r) => (r.id == id).then_some((&mut r.name, &mut r.settings)),
    })
}

pub(crate) fn request_mut(ws: &mut Workspace, id: Id) -> Option<&mut Request> {
    ws.collections
        .iter_mut()
        .find_map(|c| request_in_mut(&mut c.items, id))
}

fn request_in_mut(items: &mut [Item], id: Id) -> Option<&mut Request> {
    items.iter_mut().find_map(|item| match item {
        Item::Request(r) if r.id == id => Some(r),
        Item::Request(_) => None,
        Item::Folder(f) => request_in_mut(&mut f.items, id),
    })
}

pub(crate) fn remove(ws: &mut Workspace, id: Id) -> Result<Removed, EngineError> {
    let (parent, index) = locate(ws, id).ok_or(EngineError::NotFound(id))?;
    let node = match container_id(parent) {
        None => Node::Collection(ws.collections.remove(index)),
        Some(p) => Node::Item(
            items_mut(ws, p)
                .ok_or(EngineError::NotFound(p))?
                .remove(index),
        ),
    };
    Ok(Removed {
        parent,
        index,
        node,
    })
}

/// Inserts `node` under `parent` at `index` (clamped to the end). Collections
/// go only under the workspace, items only under a collection or folder.
fn insert(
    ws: &mut Workspace,
    parent: ParentRef,
    index: usize,
    node: Node,
) -> Result<(), EngineError> {
    match (container_id(parent), node) {
        (None, Node::Collection(c)) => {
            let i = index.min(ws.collections.len());
            ws.collections.insert(i, c);
        }
        (Some(p), Node::Item(item)) => {
            let items = items_mut(ws, p).ok_or(EngineError::NotFound(p))?;
            items.insert(index.min(items.len()), item);
        }
        _ => return Err(EngineError::InvalidMove),
    }
    Ok(())
}

/// Gives the node and everything under it fresh ids; the node is renamed `name`.
/// Each request's (old, new) id is added to `renewed`. The copies drop their spec
/// links: a copy is not synced with the spec.
pub(crate) fn renew(node: &mut Node, name: &str, renewed: &mut Vec<(Id, Id)>) -> Id {
    let id = Id::new();
    match node {
        Node::Collection(c) => {
            (c.id, c.name) = (id, name.into());
            strip(&mut c.extra);
            c.items.iter_mut().for_each(|i| renew_item(i, renewed));
        }
        Node::Item(Item::Folder(f)) => {
            (f.id, f.name) = (id, name.into());
            strip(&mut f.extra);
            f.items.iter_mut().for_each(|i| renew_item(i, renewed));
        }
        Node::Item(Item::Request(r)) => {
            renewed.push((r.id, id));
            (r.id, r.name) = (id, name.into());
            strip(&mut r.extra);
        }
    }
    id
}

fn renew_item(item: &mut Item, renewed: &mut Vec<(Id, Id)>) {
    match item {
        Item::Folder(f) => {
            f.id = Id::new();
            strip(&mut f.extra);
            f.items.iter_mut().for_each(|i| renew_item(i, renewed));
        }
        Item::Request(r) => {
            let id = Id::new();
            renewed.push((r.id, id));
            r.id = id;
            strip(&mut r.extra);
        }
    }
}

/// Ids of the requests at or under node `id`.
fn requests_under(ws: &Workspace, id: Id) -> Vec<Id> {
    fn all(items: &[Item], out: &mut Vec<Id>) {
        for item in items {
            match item {
                Item::Request(r) => out.push(r.id),
                Item::Folder(f) => all(&f.items, out),
            }
        }
    }
    fn under(items: &[Item], id: Id, out: &mut Vec<Id>) -> bool {
        items.iter().any(|item| match item {
            Item::Request(r) => {
                let hit = r.id == id;
                if hit {
                    out.push(id);
                }
                hit
            }
            Item::Folder(f) if f.id == id => {
                all(&f.items, out);
                true
            }
            Item::Folder(f) => under(&f.items, id, out),
        })
    }
    let mut out = vec![];
    for c in &ws.collections {
        if c.id == id {
            all(&c.items, &mut out);
            break;
        }
        if under(&c.items, id, &mut out) {
            break;
        }
    }
    out
}

fn tree(s: &Session) -> WorkspaceTree {
    tree_of(&s.root, &s.workspace, s.read_only)
}

impl Engine {
    /// Reloads `s` from disk first when another process changed its files since
    /// they were read or written, then applies `f` to a copy of the model,
    /// writes it and makes it the session's model; on any error memory and disk
    /// stay as they were.
    pub(crate) async fn commit<T>(
        &self,
        s: &mut Session,
        f: impl FnOnce(&mut Workspace) -> Result<T, EngineError>,
    ) -> Result<T, EngineError> {
        self.refresh(s).await?;
        self.write(s, f).await
    }

    /// Reloads `s` from disk (as the watcher would) if a file it read or wrote
    /// has been changed or removed since, so writing next loses no change made
    /// outside the app. Returns the conflicts it raised.
    pub(crate) async fn refresh(
        &self,
        s: &mut Session,
    ) -> Result<Vec<(Id, ConflictKind)>, EngineError> {
        let (root, index) = (s.root.clone(), s.index.clone());
        let opened = self
            .blocking(move || {
                sendrook_workspace::changed_on_disk(&root, &index)
                    .then(|| sendrook_workspace::open(&root))
                    .transpose()
            })
            .await??;
        Ok(match opened {
            Some(opened) => {
                let user = self.shared.file_change();
                // Read only because a file changed on disk.
                watch::merge(s, opened, &self.paths, &self.events, user, true)
            }
            None => vec![],
        })
    }

    /// [`Engine::commit`] without the refresh.
    // ponytail: clones the whole model per mutation; patch in place and roll back
    // if very large workspaces make that measurable.
    pub(crate) async fn write<T>(
        &self,
        s: &mut Session,
        f: impl FnOnce(&mut Workspace) -> Result<T, EngineError>,
    ) -> Result<T, EngineError> {
        if s.read_only {
            return Err(EngineError::ReadOnly);
        }
        // A standalone request file has no workspace on disk to write into.
        if !s.root.join(MANIFEST).is_file() {
            return Err(EngineError::NoWorkspace);
        }
        let mut ws = s.workspace.clone();
        let out = f(&mut ws)?;
        // A request kept in memory while its file changed (reloading off) is written
        // as on disk unless `f` changed it; the model keeps showing the loaded one.
        let mut loaded = vec![];
        for (id, disk) in &s.kept {
            let same = find(&ws, *id).map(|(r, _)| r) == find(&s.workspace, *id).map(|(r, _)| r);
            if same && let Some(r) = request_mut(&mut ws, *id) {
                loaded.push(std::mem::replace(r, disk.clone()));
            }
        }
        let (root, mut index) = (s.root.clone(), s.index.clone());
        let bin = self
            .shared
            .trash
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        let (mut ws, index, untrashed) = self
            .blocking(move || {
                let untrashed =
                    sendrook_workspace::save_with(&ws, &root, &mut index, bin.as_deref())?;
                examples::follow_files(&mut ws, &root, &index);
                // The save raises the version for the features used; the model
                // says what is on disk, so a reload finds nothing changed.
                ws.format_version = index.format_version();
                Ok::<_, EngineError>((ws, index, untrashed))
            })
            .await??;
        s.untrashed = untrashed;
        s.kept.retain(|id, _| loaded.iter().any(|r| r.id == *id));
        for r in loaded {
            if let Some(slot) = request_mut(&mut ws, r.id) {
                *slot = r;
            }
        }
        s.workspace = ws;
        s.index = index;
        publish(&self.paths, s);
        if let Some(hook) = self.own_writes() {
            hook.workspace_written();
        }
        self.git.request_refresh();
        Ok(out)
    }

    /// Opens the workspace containing `path` (nearest `sendrook.yaml` upwards) when
    /// that workspace loads this very file; otherwise the file alone, with its
    /// directory as root. Returns the request id.
    pub fn open_request_file(&self, path: &Path) -> Result<Id, EngineError> {
        let request = sendrook_workspace::read_request_file(path)?;
        let id = request.id;
        // Just read, so it exists; canonical form makes the workspace lookup exact.
        let path = dunce::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        let dir = path.parent().unwrap_or(Path::new("/")).to_path_buf();
        if let Some(root) = dir.ancestors().find(|d| d.join(MANIFEST).is_file()) {
            let opened = sendrook_workspace::open(root)?;
            let loads_this_file = opened
                .file_index
                .path(id)
                .is_some_and(|rel| dunce::canonicalize(root.join(rel)).is_ok_and(|p| p == path));
            if loads_this_file && find(&opened.workspace, id).is_some() {
                self.set_session(
                    &mut *self.session_slot_sync()?,
                    Session::new(root.to_path_buf(), opened, None),
                );
                return Ok(id);
            }
        }
        let workspace = Workspace {
            default_env: None,
            variables: vec![],
            environments: vec![],
            id: Id::new(),
            name: request.name.clone(),
            format_version: CURRENT_FORMAT_VERSION,
            settings: RequestSettings::default(),
            examples: Default::default(),
            collections: vec![Collection {
                variables: vec![],
                headers: vec![],
                id: Id::new(),
                name: request.name.clone(),
                auth: Auth::Inherit,
                settings: RequestSettings::default(),
                description: String::new(),
                items: vec![Item::Request(request)],
                extra: Extra::new(),
                scripts: Default::default(),
            }],
            extra: Extra::new(),
        };
        let opened = Opened {
            workspace,
            file_index: FileIndex::default(),
            read_only: false,
            warnings: vec![],
        };
        self.set_session(
            &mut *self.session_slot_sync()?,
            Session::new(dir, opened, None),
        );
        Ok(id)
    }

    pub async fn tree(&self) -> Result<WorkspaceTree, EngineError> {
        Ok(tree(&*self.session().await?))
    }

    /// Creates `kind` named `name` under `parent` at `index` (default: last).
    /// A new request is `GET` with an empty URL.
    pub async fn create_item(
        &self,
        parent: ParentRef,
        kind: NewItem,
        name: &str,
        index: Option<usize>,
    ) -> Result<(Id, WorkspaceTree), EngineError> {
        let id = Id::new();
        self.insert_node(parent, index, new_node(kind, id, name))
            .await
            .map(|tree| (id, tree))
    }

    /// Creates a request of `kind` (see [`Request::new_of_kind`]) under `parent`.
    pub async fn create_request(
        &self,
        parent: ParentRef,
        name: &str,
        index: Option<usize>,
        kind: RequestKind,
    ) -> Result<(Id, WorkspaceTree), EngineError> {
        let request = Request::new_of_kind(name, kind);
        let id = request.id;
        self.insert_node(parent, index, Node::Item(Item::Request(request)))
            .await
            .map(|tree| (id, tree))
    }

    pub(crate) async fn insert_node(
        &self,
        parent: ParentRef,
        index: Option<usize>,
        node: Node,
    ) -> Result<WorkspaceTree, EngineError> {
        let mut s = self.session().await?;
        self.commit(&mut s, |ws| {
            insert(ws, parent, index.unwrap_or(usize::MAX), node)
        })
        .await?;
        Ok(tree(&s))
    }

    pub async fn rename_item(&self, id: Id, name: &str) -> Result<WorkspaceTree, EngineError> {
        let mut s = self.session().await?;
        self.commit(&mut s, |ws| {
            *node_fields(ws, id).ok_or(EngineError::NotFound(id))?.0 = name.into();
            Ok(())
        })
        .await?;
        if let Some(d) = s.drafts.0.get_mut(&id) {
            d.request.name = name.into();
        }
        Ok(tree(&s))
    }

    /// Deletes `ids` (ids already gone with an earlier one are skipped); the
    /// receipt's `undo` restores them all.
    pub async fn delete_items(&self, ids: &[Id]) -> Result<DeleteReceipt, EngineError> {
        let mut s = self.session().await?;
        self.delete_in(&mut s, ids).await
    }

    /// [`Engine::delete_items`] in a session already held.
    pub(crate) async fn delete_in(
        &self,
        s: &mut Session,
        ids: &[Id],
    ) -> Result<DeleteReceipt, EngineError> {
        if s.read_only {
            return Err(EngineError::ReadOnly);
        }
        self.refresh(s).await?;
        let gone: HashSet<Id> = ids
            .iter()
            .flat_map(|id| requests_under(&s.workspace, *id))
            .collect();
        let examples: Vec<Example> = s
            .workspace
            .examples
            .values()
            .filter(|e| gone.contains(&e.request_id))
            .cloned()
            .collect();
        // Copies of their bodies wait in the session's undo store.
        let (root, index, owned) = (s.root.clone(), s.index.clone(), examples.clone());
        let stash = self
            .blocking(move || undo::stash(&root, &index, &owned))
            .await??;
        let removed = self
            .write(s, |ws| {
                let mut removed = vec![];
                for id in ids {
                    if locate(ws, *id).is_some() {
                        removed.push(remove(ws, *id)?);
                    }
                }
                ws.examples.retain(|_, e| !gone.contains(&e.request_id));
                Ok(removed)
            })
            .await;
        // On error the stashed copies are dropped with `stash`.
        let removed = removed?;
        let undo = s.undo.push(
            &self.shared.undo_ids,
            undo::Entry::Items(undo::Deleted {
                nodes: removed,
                examples,
                stash,
            }),
        );
        Ok(DeleteReceipt {
            undo,
            tree: tree(s),
            warnings: std::mem::take(&mut s.untrashed),
        })
    }

    /// Puts the items of one delete back where they were, with the same ids,
    /// their examples and example bodies included.
    pub async fn restore_deleted(&self, undo: UndoId) -> Result<WorkspaceTree, EngineError> {
        let mut s = self.session().await?;
        self.restore_files(&mut s, undo, false).await?;
        Ok(tree(&s))
    }

    /// Restores delete `undo` of items (`example` false) or of one example: the
    /// model first (saving it recreates the directories the delete removed, and
    /// assigns the paths the bodies return to), then the stashed bodies.
    /// Another kind of entry is `engine.undo_expired`.
    pub(crate) async fn restore_files(
        &self,
        s: &mut Session,
        undo: UndoId,
        example: bool,
    ) -> Result<(), EngineError> {
        if s.read_only {
            return Err(EngineError::ReadOnly);
        }
        self.refresh(s).await?;
        let d = s
            .undo
            .get(undo)
            .and_then(|e| e.files(example))
            .ok_or(EngineError::UndoExpired)?;
        let (removed, examples) = (d.nodes.clone(), d.examples.clone());
        self.write(s, |ws| {
            removed
                .into_iter()
                .rev()
                .try_for_each(|r| insert(ws, r.parent, r.index, r.node))?;
            ws.examples.extend(examples.into_iter().map(|e| (e.id, e)));
            Ok(())
        })
        .await?;
        // The items are back: the entry keeps only the bodies still to move, so a
        // failed move leaves them stashed and a retry finishes the restore.
        let mut moves = vec![];
        if let Some(d) = s.undo.get_mut(undo).and_then(|e| e.files_mut(example)) {
            d.nodes.clear();
            d.examples.clear();
            moves = d.moves(&s.root, &s.workspace);
        }
        self.blocking(move || undo::put_back(&moves)).await??;
        s.undo.remove(undo);
        Ok(())
    }

    /// Copies the saved `id` (with fresh ids throughout) right after it, named `name`.
    /// Example bodies are copied before the example files that point at them are
    /// written; on failure the copy is removed again.
    pub async fn duplicate_item(
        &self,
        id: Id,
        name: &str,
    ) -> Result<(Id, WorkspaceTree), EngineError> {
        let mut s = self.session().await?;
        let mut renewed = vec![];
        let copy = self
            .commit(&mut s, |ws| {
                let (parent, index) = locate(ws, id).ok_or(EngineError::NotFound(id))?;
                let mut node = match container_id(parent) {
                    None => Node::Collection(ws.collections[index].clone()),
                    Some(p) => {
                        Node::Item(items_mut(ws, p).ok_or(EngineError::NotFound(p))?[index].clone())
                    }
                };
                let copy = renew(&mut node, name, &mut renewed);
                insert(ws, parent, index + 1, node)?;
                Ok(copy)
            })
            .await?;
        // Examples of the copied requests, under fresh ids, with their source.
        let copies: Vec<(Example, Example)> = renewed
            .iter()
            .flat_map(|(old, new)| {
                examples::of_request(&s.workspace, *old)
                    .into_iter()
                    .map(|source| {
                        let mut e = source.clone();
                        (e.id, e.request_id) = (Id::new(), *new);
                        (source, e)
                    })
            })
            .collect();
        // Each copy's body goes where the save will put its YAML (the copied
        // requests are saved now); one written body makes the next copy's slug
        // move on. A copy whose source body is missing keeps pointing at it.
        let (root, index) = (s.root.clone(), s.index.clone());
        let copied = self
            .blocking(move || {
                let mut bodies: Vec<PathBuf> = vec![];
                let mut out: Vec<Example> = vec![];
                for (source, mut e) in copies {
                    let target = sendrook_workspace::example_rel_paths(&root, &index, &e);
                    if let (Ok(from), Some((_, rel))) =
                        (examples::body_file(&root, &source), target)
                    {
                        let written = sendrook_workspace::write_example_body(
                            &root,
                            &rel,
                            BodySource::File(&from),
                        );
                        if let Err(err) = written {
                            remove_files(&bodies);
                            return Err(err);
                        }
                        bodies.push(root.join(&rel));
                        e.response.body = ExampleBody::File {
                            path: examples::slash(&rel),
                        };
                    }
                    out.push(e);
                }
                Ok((out, bodies))
            })
            .await?;
        let written = match copied {
            Ok((copied, bodies)) => {
                let written = self
                    .write(&mut s, |ws| {
                        ws.examples.extend(copied.into_iter().map(|e| (e.id, e)));
                        Ok(())
                    })
                    .await;
                if written.is_err() {
                    remove_files(&bodies);
                }
                written
            }
            Err(err) => Err(err.into()),
        };
        if let Err(err) = written {
            let _ = self.write(&mut s, |ws| remove(ws, copy).map(|_| ())).await;
            return Err(err);
        }
        Ok((copy, tree(&s)))
    }

    /// Moves `ids` (in that order) under `parent`, starting at `index`.
    /// A container cannot move into itself or its descendants, a request not
    /// under the workspace (`engine.invalid_move`).
    pub async fn move_items(
        &self,
        ids: &[Id],
        parent: ParentRef,
        index: usize,
    ) -> Result<WorkspaceTree, EngineError> {
        let mut s = self.session().await?;
        self.commit(&mut s, |ws| {
            let mut target = container_id(parent);
            while let Some(t) = target {
                if ids.contains(&t) {
                    return Err(EngineError::InvalidMove);
                }
                target = locate(ws, t).and_then(|(p, _)| container_id(p));
            }
            let nodes = ids
                .iter()
                .map(|id| remove(ws, *id).map(|r| r.node))
                .collect::<Result<Vec<_>, _>>()?;
            nodes
                .into_iter()
                .enumerate()
                .try_for_each(|(k, node)| insert(ws, parent, index.saturating_add(k), node))
        })
        .await?;
        Ok(tree(&s))
    }

    /// Absolute path of the file holding `id`; never waits on a save or reload.
    pub fn item_file(&self, id: Id) -> Result<PathBuf, EngineError> {
        let paths = self.paths.read().unwrap_or_else(PoisonError::into_inner);
        let (root, index) = paths.as_ref().ok_or(EngineError::NoWorkspace)?;
        let rel = index.path(id).ok_or(EngineError::NotFound(id))?;
        Ok(root.join(rel))
    }

    pub fn bulk_to_text(rows: &[KeyValue]) -> String {
        sendrook_model::bulk::to_text(rows)
    }

    pub fn bulk_from_text(t: &str) -> Vec<KeyValue> {
        sendrook_model::bulk::from_text(t)
    }

    /// Pretty-prints JSON and XML; other languages are returned unchanged.
    pub async fn format_body(&self, lang: RawLang, text: String) -> Result<String, EngineError> {
        use sendrook_import::format::{pretty_json, pretty_xml};
        let pretty = match lang {
            RawLang::Json => pretty_json,
            RawLang::Xml => pretty_xml,
            RawLang::Text | RawLang::Html | RawLang::Javascript => return Ok(text),
        };
        Ok(self.blocking(move || pretty(&text)).await??)
    }

    /// Size in bytes of the file at `path` (relative to the workspace root, as a body
    /// file is stored); like a send, it must resolve under the root unless the user
    /// allows files outside it.
    pub async fn file_size(&self, path: &Path) -> Result<u64, EngineError> {
        let root = self.session().await?.root.clone();
        let allow = self.user_settings().allow_outside_workspace;
        let mut path = root.join(path);
        self.blocking(move || {
            if !allow {
                checked(&canonical_root(&root), &mut path)?;
            }
            let meta = std::fs::metadata(&path)
                .map_err(|source| sendrook_workspace::WorkspaceError::Io { path, source })?;
            Ok(meta.len())
        })
        .await?
    }
}
