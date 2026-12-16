//! Variables of a send: scopes, `.env`/`process.env`, prompts, dynamic values and the
//! editor's variable context. Every path (send, previews, editor) interpolates here.

use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::Path;
use std::sync::{Arc, LazyLock, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use sendrook_model::{
    Auth, Body, Collection, Diagnostic, EnvironmentSelection, Extra, Folder, HeaderOrigin,
    HeaderOriginKind, Id, Item, KvPart, PartValue, PromptField, Request, RequestSettings,
    SecretScope, SendContext, TemplateField, TemplateIssue, VarLayer, VarScopes, Variable,
    VariableContext, VariableInfo, Variables, Workspace, utf16_span,
};
use sendrook_script::ScriptVars;
use sendrook_template::{
    ChainValue, DynamicVar, FunctionValue, ResponseExpr, TemplateValues, analyze, references,
    resolve,
};

use crate::auth::effective_auth;
use crate::drafts::current;
use crate::headers::{MergedHeaders, merge_headers};
use crate::leaks::scan;
use crate::{Engine, EngineError, Session, path_str, plugins};
use sendrook_storage::{SecretError, secret_key};

/// Produces the value of a dynamic variable (`$uuid`, `$timestamp`, `$randomInt`).
pub type DynamicSource = Arc<dyn Fn(DynamicVar) -> String + Send + Sync>;

/// Dynamic values of one send: the injected source, else the real generators.
pub(crate) type Dynamic<'a> = &'a mut dyn FnMut(DynamicVar) -> String;

/// Reads the `KEY=value` pairs of a `.env` file; the first invalid line fails.
pub fn read_env_file(path: &Path) -> Result<Variables, EngineError> {
    let invalid = |line| EngineError::EnvFileInvalid {
        path: path_str(path),
        line,
    };
    let text = fs::read_to_string(path).map_err(|_| invalid(None))?;
    let (vars, bad) = parse_env(&text);
    match bad.first() {
        Some(&line) => Err(invalid(Some(line))),
        None => Ok(vars),
    }
}

/// dotenv pairs of `text` and the 1-based numbers of its invalid lines. One parser
/// reads the whole file, so `${A}` sees an earlier `A` and quoted values may span
/// lines. An invalid entry is reported at the line it starts on and parsing resumes
/// on the next line, so a stray quote loses only its own entry.
fn parse_env(text: &str) -> (Variables, Vec<u32>) {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let cursor = LineCursor {
        text: text.as_bytes(),
        pos: Cell::new(0),
        line: Cell::new(0),
        at_line_start: Cell::new(true),
    };
    let mut vars = Variables::new();
    let mut bad = Vec::new();
    for entry in dotenvy::from_read_iter(LineReader(&cursor)) {
        match entry {
            Ok((k, v)) => {
                vars.insert(k, v);
            }
            // The entry ends on the last line read; only its final newline is not a line.
            Err(dotenvy::Error::LineParse(entry, _)) => {
                let entry = entry.strip_suffix('\n').unwrap_or(&entry);
                let start = cursor.line.get() - entry.matches('\n').count() as u32;
                bad.push(start);
                cursor.resume_after(start);
            }
            Err(_) => bad.push(cursor.line.get()),
        }
    }
    (vars, bad)
}

/// Position of a [`LineReader`] in the text; `line` is the line last handed out.
struct LineCursor<'a> {
    text: &'a [u8],
    pos: Cell<usize>,
    line: Cell<u32>,
    at_line_start: Cell<bool>,
}

impl LineCursor<'_> {
    /// Moves to the start of the line after `line` (1-based).
    fn resume_after(&self, line: u32) {
        let pos = self
            .text
            .iter()
            .enumerate()
            .filter(|&(_, &b)| b == b'\n')
            .nth(line as usize - 1)
            .map_or(self.text.len(), |(i, _)| i + 1);
        self.pos.set(pos);
        self.line.set(line);
        self.at_line_start.set(true);
    }
}

/// Hands out at most one line per `read`, so the dotenv parser never buffers past
/// the entry it returns and can be moved back by [`LineCursor::resume_after`].
struct LineReader<'a>(&'a LineCursor<'a>);

impl io::Read for LineReader<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let c = self.0;
        let rest = &c.text[c.pos.get()..];
        if rest.is_empty() || buf.is_empty() {
            return Ok(0);
        }
        let line_len = rest
            .iter()
            .position(|&b| b == b'\n')
            .map_or(rest.len(), |i| i + 1);
        let n = line_len.min(buf.len());
        buf[..n].copy_from_slice(&rest[..n]);
        c.pos.set(c.pos.get() + n);
        if c.at_line_start.get() {
            c.line.set(c.line.get() + 1);
        }
        c.at_line_start.set(rest[n - 1] == b'\n');
        Ok(n)
    }
}

/// Files a resolve reads, loaded off the session lock: the active environment and
/// local environment values of `.sendrook/local.yaml` and `<root>/.env` (read again
/// on every call).
pub(crate) struct SendFiles {
    active_env: Option<Id>,
    env_values: BTreeMap<Id, Variables>,
    dotenv: Variables,
    /// Reported only by a request that uses `{{process.env.*}}`.
    dotenv_warnings: Vec<Diagnostic>,
}

impl SendFiles {
    /// Blocking. Never fails: an unparsable `local.yaml` means no active environment
    /// and no local values (as on open) and an unreadable `.env` is empty plus a warning.
    pub(crate) fn read(root: &Path) -> SendFiles {
        let local = sendrook_workspace::read_local(root).unwrap_or_default();
        let (dotenv, dotenv_warnings) = read_dotenv(root);
        SendFiles {
            active_env: local.active_env,
            env_values: local.env_values,
            dotenv,
            dotenv_warnings,
        }
    }
}

/// The pairs of `<root>/.env` and the warnings of its invalid lines (blocking).
pub(crate) fn read_dotenv(root: &Path) -> (Variables, Vec<Diagnostic>) {
    let path = root.join(".env");
    match fs::read_to_string(&path) {
        Ok(text) => {
            let (vars, bad) = parse_env(&text);
            let warnings = bad
                .into_iter()
                .map(|line| env_line_invalid(&path, line))
                .collect();
            (vars, warnings)
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => (Variables::new(), Vec::new()),
        Err(_) => (Variables::new(), vec![env_file_unreadable(&path)]),
    }
}

fn env_line_invalid(path: &Path, line: u32) -> Diagnostic {
    Diagnostic::new(
        "vars.env_line_invalid",
        format!("{}:{line}: invalid line skipped", path.display()),
    )
    .arg("path", path_str(path))
    .arg("line", line.to_string())
}

fn env_file_unreadable(path: &Path) -> Diagnostic {
    Diagnostic::new(
        "vars.env_file_unreadable",
        format!("{}: cannot read as UTF-8 text, ignored", path.display()),
    )
    .arg("path", path_str(path))
}

/// The collection and folders (outer → inner) holding request `id`.
pub(crate) struct Ancestry<'a> {
    pub collection: &'a Collection,
    pub folders: Vec<&'a Folder>,
}

/// The collection or folder holding request `id` (for a request that exists only in
/// the session, the one it is attached to).
pub(crate) fn parent_of(s: &Session, id: Id) -> Option<Id> {
    if let Some(unsaved) = s.drafts.1.get(&id) {
        return unsaved.parent;
    }
    let anc = ancestry(&s.workspace, id)?;
    Some(anc.folders.last().map_or(anc.collection.id, |f| f.id))
}

pub(crate) fn ancestry(ws: &Workspace, id: Id) -> Option<Ancestry<'_>> {
    fn walk<'a>(items: &'a [Item], id: Id, path: &mut Vec<&'a Folder>) -> bool {
        items.iter().any(|item| match item {
            Item::Request(r) => r.id == id,
            Item::Folder(f) => {
                path.push(f);
                let found = walk(&f.items, id, path);
                if !found {
                    path.pop();
                }
                found
            }
        })
    }
    ws.collections.iter().find_map(|collection| {
        let mut folders = Vec::new();
        walk(&collection.items, id, &mut folders).then_some(Ancestry {
            collection,
            folders,
        })
    })
}

/// The ancestry of request `id` in the session: its place in the workspace or, for a
/// request that exists only in the session, the collection or folder it is attached
/// to (with nothing above it when that is `None` or gone: the workspace root).
pub(crate) fn ancestry_of(s: &Session, id: Id) -> Option<Ancestry<'_>> {
    if let Some(anc) = ancestry(&s.workspace, id) {
        return Some(anc);
    }
    let parent = s.drafts.1.get(&id)?.parent;
    Some(
        parent
            .and_then(|p| container_ancestry(&s.workspace, p))
            .unwrap_or_else(|| Ancestry {
                collection: &ROOT,
                folders: Vec::new(),
            }),
    )
}

/// Stands for the workspace root above a request attached to no collection.
static ROOT: LazyLock<Collection> = LazyLock::new(|| Collection {
    id: Id::new(),
    name: String::new(),
    auth: Auth::None,
    settings: RequestSettings::default(),
    description: String::new(),
    variables: Vec::new(),
    headers: Vec::new(),
    items: Vec::new(),
    extra: Extra::new(),
    scripts: Default::default(),
});

/// The collection `id`, or the folder `id` with the collection and folders above it.
pub(crate) fn container_ancestry(ws: &Workspace, id: Id) -> Option<Ancestry<'_>> {
    fn walk<'a>(items: &'a [Item], id: Id, path: &mut Vec<&'a Folder>) -> bool {
        items.iter().any(|item| match item {
            Item::Request(_) => false,
            Item::Folder(f) => {
                path.push(f);
                let found = f.id == id || walk(&f.items, id, path);
                if !found {
                    path.pop();
                }
                found
            }
        })
    }
    ws.collections.iter().find_map(|collection| {
        let mut folders = Vec::new();
        (collection.id == id || walk(&collection.items, id, &mut folders)).then_some(Ancestry {
            collection,
            folders,
        })
    })
}

/// Every variable layer of a send of a request under `anc`, lowest precedence first,
/// and the store key of each name whose winning row is `secret: true` (see
/// [`secret_rows`]). Secret rows keep their file value here: senders replace them
/// with [`fill_secrets`]. Other environment rows take their local value, if any.
fn scopes(
    session: &Session,
    anc: &Ancestry,
    ctx: &SendContext,
    files: &SendFiles,
) -> Result<(VarScopes, BTreeMap<String, String>), EngineError> {
    let ws = &session.workspace;
    let overlay = &session.script_vars;
    let env = match &ctx.environment {
        EnvironmentSelection::None => None,
        EnvironmentSelection::Active => files
            .active_env
            .and_then(|id| ws.environments.iter().find(|e| e.id == id)),
        EnvironmentSelection::Id(id) => Some(
            ws.environments
                .iter()
                .find(|e| e.id == *id)
                .ok_or_else(|| EngineError::EnvNotFound(id.to_string()))?,
        ),
    };
    let mut global = overlaid(&ws.variables, &overlay.globals);
    // What a plugin set is secret wherever it is used.
    for row in global.iter_mut() {
        row.secret |= overlay.plugin_keys.contains(&row.key);
    }
    let scopes = VarScopes {
        global,
        collection: overlaid(
            &anc.collection.variables,
            overlay
                .collections
                .get(&anc.collection.id)
                .unwrap_or(&BTreeMap::new()),
        ),
        folders: anc.folders.iter().map(|f| f.variables.clone()).collect(),
        environment: env
            .map(|e| {
                let rows = with_local(&e.variables, files.env_values.get(&e.id));
                match overlay.environments.get(&e.id) {
                    Some(values) => overlaid(&rows, values),
                    None => rows,
                }
            })
            .unwrap_or_default(),
        env_file: ctx.env_file_vars.clone(),
        prompt: ctx.prompt_answers.clone(),
        overrides: ctx.overrides.clone(),
        data: ctx.data.clone(),
        local: Variables::new(),
    };
    let secrets = secret_rows(ws.id, anc, env.map(|e| e.id), &scopes);
    Ok((scopes, secrets))
}

/// `rows` with the value of every non-secret row named in `local` replaced by it, and
/// a machine-only row (enabled, not secret) for every name of `local` no row has.
fn with_local(rows: &[Variable], local: Option<&Variables>) -> Vec<Variable> {
    let mut rows = rows.to_vec();
    if let Some(local) = local {
        for row in rows.iter_mut().filter(|r| !r.secret) {
            if let Some(v) = local.get(&row.key) {
                row.value.clone_from(v);
            }
        }
        let fresh: Vec<Variable> = (local.iter())
            .filter(|(k, _)| !rows.iter().any(|r| &r.key == *k))
            .map(|(k, v)| plain_row(k, v))
            .collect();
        rows.extend(fresh);
    }
    rows
}

/// An enabled, non-secret row.
fn plain_row(key: &str, value: &str) -> Variable {
    Variable {
        key: key.to_owned(),
        value: value.to_owned(),
        enabled: true,
        prompt: false,
        secret: false,
        description: None,
        extra: Extra::new(),
    }
}

/// Values `pm.collectionVariables` (per collection) and `pm.globals` set in this
/// session (`None` = unset), above the file rows until the session ends: they are
/// never written to the workspace files. `environments` (per environment) holds the
/// `pm.environment` values of an engine that keeps script writes in memory.
/// `plugin_keys` names the globals a plugin set (`<prefix>.*`): secret when resolved.
#[derive(Debug, Default)]
pub(crate) struct ScriptOverlay {
    pub(crate) globals: BTreeMap<String, Option<String>>,
    pub(crate) plugin_keys: BTreeSet<String>,
    pub(crate) collections: BTreeMap<Id, BTreeMap<String, Option<String>>>,
    pub(crate) environments: BTreeMap<Id, BTreeMap<String, Option<String>>>,
}

/// `rows` with every name of `overlay` replaced by its session value (or removed). A
/// name with a secret row stays secret: its value is filled from the overlay (see
/// [`script_set`]), never shown as a plain value.
fn overlaid(rows: &[Variable], overlay: &BTreeMap<String, Option<String>>) -> Vec<Variable> {
    let mut rows = rows.to_vec();
    for (key, value) in overlay {
        let secret = rows.iter().any(|r| &r.key == key && r.secret);
        rows.retain(|r| &r.key != key);
        if let Some(value) = value {
            rows.push(Variable {
                secret,
                ..plain_row(key, value)
            });
        }
    }
    rows
}

/// The value a script set this session on the secret row `name` whose store key is
/// `key` (global, collection of `anc`, or environment `env` when script writes stay in
/// memory); `None` for a stored secret.
fn script_set(
    session: &Session,
    anc: &Ancestry,
    env: Option<Id>,
    name: &str,
    key: &str,
) -> Option<String> {
    let ws = session.workspace.id;
    let overlay = &session.script_vars;
    let collection = anc.collection.id;
    [
        (SecretScope::Globals, Some(&overlay.globals)),
        (
            SecretScope::Collection { id: collection },
            overlay.collections.get(&collection),
        ),
    ]
    .into_iter()
    .chain(env.map(|id| {
        (
            SecretScope::Environment { id },
            overlay.environments.get(&id),
        )
    }))
    .find(|(scope, _)| key == secret_key(&ws, scope, name))
    .and_then(|(_, values)| values?.get(name)?.clone())
}

/// Name → store key of every name whose winning enabled row is `secret: true` and
/// that no `.env` file, prompt answer or override replaces.
fn secret_rows(ws: Id, anc: &Ancestry, env: Option<Id>, s: &VarScopes) -> BTreeMap<String, String> {
    let mut layers = vec![
        (SecretScope::Globals, s.global.as_slice()),
        (
            SecretScope::Collection {
                id: anc.collection.id,
            },
            s.collection.as_slice(),
        ),
    ];
    layers.extend(
        (anc.folders.iter().zip(&s.folders))
            .map(|(f, rows)| (SecretScope::Folder { id: f.id }, rows.as_slice())),
    );
    if let Some(id) = env {
        layers.push((SecretScope::Environment { id }, s.environment.as_slice()));
    }
    let mut out = BTreeMap::new();
    for (scope, rows) in layers {
        for row in rows.iter().filter(|r| r.enabled) {
            if row.secret {
                out.insert(row.key.clone(), secret_key(&ws, &scope, &row.key));
            } else {
                out.remove(&row.key);
            }
        }
    }
    out.retain(|k, _| {
        ![&s.env_file, &s.prompt, &s.overrides, &s.data]
            .iter()
            .any(|l| l.contains_key(k))
    });
    out
}

/// Removes every row named `name` from the row layers.
fn strip(s: &mut VarScopes, name: &str) {
    let layers = [&mut s.global, &mut s.collection, &mut s.environment];
    for rows in layers.into_iter().chain(s.folders.iter_mut()) {
        rows.retain(|r| r.key != name);
    }
}

/// A secret value read for a send.
#[derive(Debug, Clone)]
pub(crate) enum SecretFill {
    Value(String),
    /// The store has no value: the variable counts as undefined.
    Unset,
    /// The store failed: the token stays literal with `vars.secret_unavailable`.
    Unavailable,
}

/// Store key → value of the secrets one send references.
pub(crate) type SecretFills = BTreeMap<String, SecretFill>;

fn fill(stored: Option<String>) -> SecretFill {
    stored.map_or(SecretFill::Unset, SecretFill::Value)
}

/// Store reads of the session, valid while `vars_revision` stays the same.
#[derive(Debug, Default)]
pub(crate) struct SecretCache {
    revision: u64,
    values: BTreeMap<String, Option<String>>,
}

impl SecretCache {
    fn at(&mut self, revision: u64) -> &mut BTreeMap<String, Option<String>> {
        if self.revision != revision {
            self.values.clear();
            self.revision = revision;
        }
        &mut self.values
    }

    /// Records `value` stored under `key` by a write that moved `vars_revision`
    /// from `before` to `after`.
    pub(crate) fn stored(&mut self, before: u64, after: u64, key: String, value: String) {
        self.at(before);
        self.revision = after;
        self.values.insert(key, Some(value));
    }

    /// Records what the store holds under `key` (`None` = nothing) at `revision`.
    pub(crate) fn put(&mut self, revision: u64, key: String, value: Option<String>) {
        self.at(revision).insert(key, value);
    }
}

/// Replaces the secret rows of `scopes` with `fills`: a read value becomes the
/// winning row, anything else (unset, unavailable, not read: a preview) leaves the
/// name undefined so its tokens stay literal. Returns the inserted values and the
/// unavailable names.
fn fill_secrets(
    scopes: &mut VarScopes,
    rows: &BTreeMap<String, String>,
    fills: &SecretFills,
) -> (Vec<String>, BTreeSet<String>) {
    let (mut values, mut unavailable) = (Vec::new(), BTreeSet::new());
    for (name, key) in rows {
        strip(scopes, name);
        match fills.get(key) {
            Some(SecretFill::Value(v)) => {
                scopes.environment.push(Variable {
                    key: name.clone(),
                    value: v.clone(),
                    enabled: true,
                    prompt: false,
                    secret: true,
                    description: None,
                    extra: Extra::new(),
                });
                values.push(v.clone());
            }
            Some(SecretFill::Unavailable) => {
                unavailable.insert(name.clone());
            }
            Some(SecretFill::Unset) | None => {}
        }
    }
    (values, unavailable)
}

/// Store keys of the secrets a send of request `id` references (auth fields and
/// nested values included); with `all`, of every secret in its scopes (its scripts
/// may read any of them). Each comes with the value a script set on it this session,
/// which wins over the store (see [`script_set`]).
fn secret_needs(
    session: &Session,
    id: Id,
    ctx: &SendContext,
    files: &SendFiles,
    all: bool,
) -> Result<Vec<(String, Option<String>)>, EngineError> {
    let anc = ancestry_of(session, id).ok_or(EngineError::NotFound(id))?;
    let (mut scopes, rows) = scopes(session, &anc, ctx, files)?;
    let env = effective_env(&session.workspace, ctx, files);
    let need = |(name, key): (String, String)| {
        let set = script_set(session, &anc, env, &name, &key);
        (key, set)
    };
    if rows.is_empty() || all {
        return Ok(rows.into_iter().map(need).collect());
    }
    let mut request = current(session, id)?.request;
    request.headers = request_headers(&anc, &request).headers;
    // The Expected of its assertion rows is interpolated with the send's secrets too.
    let probe = crate::assertions::probe_headers(&request.assertions);
    request.headers.extend(probe.collect::<Vec<_>>());
    request.auth = effective_auth(&anc, &request).0;
    for name in rows.keys() {
        strip(&mut scopes, name);
    }
    let used: BTreeSet<String> = analyze(&request, &scopes)
        .into_iter()
        .filter(|i| i.diagnostic.code == "template.undefined")
        .filter_map(|i| i.diagnostic.args.get("name").cloned())
        .collect();
    Ok((rows.into_iter())
        .filter(|(name, _)| used.contains(name))
        .map(need)
        .collect())
}

/// Row layers lowest precedence first.
fn row_layers(s: &VarScopes) -> impl Iterator<Item = (VarLayer, &[Variable])> {
    [(VarLayer::Global, s.global.as_slice())]
        .into_iter()
        .chain([(VarLayer::Collection, s.collection.as_slice())])
        .chain(s.folders.iter().map(|f| (VarLayer::Folder, f.as_slice())))
        .chain([(VarLayer::Environment, s.environment.as_slice())])
}

/// The winning enabled row of each name among the row layers.
fn winning_rows(s: &VarScopes) -> BTreeMap<&str, (VarLayer, &Variable)> {
    let mut out = BTreeMap::new();
    for (layer, rows) in row_layers(s) {
        for row in rows.iter().filter(|r| r.enabled) {
            out.insert(row.key.as_str(), (layer, row));
        }
    }
    out
}

/// What the pre-request scripts of a send leave for its interpolation: the working
/// copy of the request they changed and the `pm.variables` they set.
pub(crate) struct Working {
    pub request: Request,
    pub local: Variables,
}

/// The variables the scripts of a send of request `id` see, secret values `fills`
/// included; `local` starts empty.
pub(crate) fn script_vars(
    session: &Session,
    id: Id,
    ctx: &SendContext,
    files: &SendFiles,
    fills: &SecretFills,
) -> Result<ScriptVars, EngineError> {
    let ws = &session.workspace;
    let anc = ancestry_of(session, id).ok_or(EngineError::NotFound(id))?;
    let (mut scopes, rows) = scopes(session, &anc, ctx, files)?;
    fill_secrets(&mut scopes, &rows, fills);
    let plain = |rows: &[Variable]| -> Variables {
        (rows.iter().filter(|r| r.enabled))
            .map(|r| (r.key.clone(), r.value.clone()))
            .collect()
    };
    let mut resolved: Variables = (winning_rows(&scopes).into_iter())
        .map(|(k, (_, row))| (k.to_owned(), row.value.clone()))
        .collect();
    for layer in [
        &scopes.env_file,
        &scopes.prompt,
        &scopes.overrides,
        &scopes.data,
    ] {
        resolved.extend(layer.iter().map(|(k, v)| (k.clone(), v.clone())));
    }
    Ok(ScriptVars {
        global: plain(&scopes.global),
        collection: plain(&scopes.collection),
        environment: plain(&scopes.environment),
        resolved,
        local: Variables::new(),
        environment_active: effective_env(ws, ctx, files).is_some(),
        data: scopes.data,
    })
}

/// A request interpolated against its scopes.
pub(crate) struct Interpolated {
    pub request: Request,
    /// Parallel to `request.headers` (all enabled, inheritance applied).
    pub origins: Vec<HeaderOrigin>,
    /// `index` args of header warnings = position in the merged wire header list.
    pub warnings: Vec<Diagnostic>,
    /// Values that must not show in the console entry of this send.
    pub secrets: Vec<String>,
    /// The item the auth of `request.auth` comes from (see [`effective_auth`]).
    pub auth_owner: HeaderOrigin,
}

/// Interpolates request `id` (its draft if any, or the `work`ing copy its pre-request
/// scripts left, with their locals) with the chained `responses` and the
/// secret values `fills` (see [`Engine::secret_fills`]; empty for a preview: secret
/// tokens stay literal). `dynamic` = a real send: prompts must be answered, strict
/// applies and dynamic tokens get values; `None` = preview.
#[allow(clippy::too_many_arguments)]
pub(crate) fn interpolate(
    session: &Session,
    id: Id,
    ctx: &SendContext,
    files: &SendFiles,
    dynamic: Option<Dynamic>,
    responses: &BTreeMap<String, ChainValue>,
    fills: &SecretFills,
    work: Option<&Working>,
) -> Result<Interpolated, EngineError> {
    interpolate_with(
        session, id, ctx, files, dynamic, responses, fills, work, None,
    )
}

/// [`interpolate`] with the values of plugin template functions (see
/// [`function_calls`]); `None` keeps their tokens literal.
#[allow(clippy::too_many_arguments)]
pub(crate) fn interpolate_with(
    session: &Session,
    id: Id,
    ctx: &SendContext,
    files: &SendFiles,
    dynamic: Option<Dynamic>,
    responses: &BTreeMap<String, ChainValue>,
    fills: &SecretFills,
    work: Option<&Working>,
    functions: Option<FunctionValue>,
) -> Result<Interpolated, EngineError> {
    let anc = ancestry_of(session, id).ok_or(EngineError::NotFound(id))?;
    let mut request = match work {
        Some(w) => w.request.clone(),
        None => current(session, id)?.request,
    };
    let (mut scopes, secret_rows) = scopes(session, &anc, ctx, files)?;
    if let Some(w) = work {
        scopes.local.clone_from(&w.local);
    }
    let (secret_values, unavailable) = fill_secrets(&mut scopes, &secret_rows, fills);

    let merged = request_headers(&anc, &request);
    request.headers = merged.headers;
    let auth_owner;
    (request.auth, auth_owner) = effective_auth(&anc, &request);

    let refs = references(&request, &scopes);
    let sending = dynamic.is_some();
    if sending && !refs.prompts.is_empty() {
        return Err(EngineError::PromptRequired(prompt_fields(
            &scopes,
            refs.prompts.iter(),
        )));
    }
    let process_env: Variables = refs
        .process_env
        .iter()
        .filter_map(|k| {
            let v = files
                .dotenv
                .get(k)
                .cloned()
                .or_else(|| std::env::var(k).ok());
            v.map(|v| (k.clone(), v))
        })
        .collect();
    let out = resolve(
        &request,
        &scopes,
        &mut TemplateValues {
            dynamic: dynamic.map(|d| -> &mut dyn FnMut(DynamicVar) -> String { d }),
            process_env: &process_env,
            responses,
            functions: functions.map(|f| -> &mut dyn FnMut(&str) -> Option<String> { f }),
        },
    );
    let mut warnings: Vec<Diagnostic> = out.issues.into_iter().map(|i| i.diagnostic).collect();
    if !unavailable.is_empty() {
        let mut missing = BTreeSet::new();
        warnings.retain(|d| match d.args.get("name") {
            Some(name) if d.code == "template.undefined" && unavailable.contains(name) => {
                missing.insert(name.clone());
                false
            }
            _ => true,
        });
        warnings.extend(missing.into_iter().map(|name| {
            Diagnostic::new(
                "vars.secret_unavailable",
                format!("the value of secret variable {name} is unavailable"),
            )
            .arg("name", name)
        }));
    }
    if !refs.process_env.is_empty() {
        warnings.extend(files.dotenv_warnings.iter().cloned());
    }
    if sending && ctx.strict && !warnings.is_empty() {
        return Err(EngineError::Strict { warnings });
    }
    let secrets = process_env
        .into_values()
        .chain(ctx.prompt_answers.values().cloned())
        .chain(secret_values)
        .collect();
    Ok(Interpolated {
        request: out.request,
        origins: merged.origins,
        warnings,
        secrets,
        auth_owner,
    })
}

/// Request `id` (its draft if any) with its inherited headers and auth, every `{{…}}`
/// token kept as written: nothing is looked up, so no value (secret or not) shows.
pub(crate) fn uninterpolated(session: &Session, id: Id) -> Result<Interpolated, EngineError> {
    let anc = ancestry_of(session, id).ok_or(EngineError::NotFound(id))?;
    let mut request = current(session, id)?.request;
    let merged = request_headers(&anc, &request);
    request.headers = merged.headers;
    let auth_owner;
    (request.auth, auth_owner) = effective_auth(&anc, &request);
    Ok(Interpolated {
        request,
        origins: merged.origins,
        warnings: Vec::new(),
        secrets: Vec::new(),
        auth_owner,
    })
}

/// The headers of `request` merged with those of its ancestors `anc` (see
/// [`merge_headers`](crate::headers::merge_headers)).
pub(crate) fn request_headers(anc: &Ancestry, request: &Request) -> MergedHeaders {
    let c = anc.collection;
    let mut ancestors = vec![(
        origin(HeaderOriginKind::Collection, c.id, &c.name),
        c.headers.as_slice(),
    )];
    ancestors.extend(anc.folders.iter().map(|f| {
        (
            origin(HeaderOriginKind::Folder, f.id, &f.name),
            f.headers.as_slice(),
        )
    }));
    let own = origin(HeaderOriginKind::Request, request.id, &request.name);
    merge_headers(&ancestors, &own, &request.headers)
}

/// The merged headers of request `id` (its draft if any).
pub(crate) fn merged_headers(session: &Session, id: Id) -> Result<MergedHeaders, EngineError> {
    let anc = ancestry_of(session, id).ok_or(EngineError::NotFound(id))?;
    let request = current(session, id)?.request;
    Ok(request_headers(&anc, &request))
}

/// The plugin template functions a send of request `id` (the `work`ing copy if any)
/// calls, without `$`, once per token in resolve order.
pub(crate) fn function_calls(
    session: &Session,
    id: Id,
    ctx: &SendContext,
    files: &SendFiles,
    fills: &SecretFills,
    work: Option<&Working>,
) -> Result<Vec<String>, EngineError> {
    let anc = ancestry_of(session, id).ok_or(EngineError::NotFound(id))?;
    let mut request = match work {
        Some(w) => w.request.clone(),
        None => current(session, id)?.request,
    };
    let (mut scopes, secret_rows) = scopes(session, &anc, ctx, files)?;
    if let Some(w) = work {
        scopes.local.clone_from(&w.local);
    }
    fill_secrets(&mut scopes, &secret_rows, fills);
    request.headers = request_headers(&anc, &request).headers;
    request.auth = effective_auth(&anc, &request).0;
    Ok(references(&request, &scopes).functions)
}

/// What a send of request `id` needs beyond its own templates: its `response(…)`
/// references and the prompts `ctx` leaves unanswered.
pub(crate) fn send_inputs(
    session: &Session,
    id: Id,
    ctx: &SendContext,
    files: &SendFiles,
) -> Result<(Vec<ResponseExpr>, Vec<PromptField>), EngineError> {
    let anc = ancestry_of(session, id).ok_or(EngineError::NotFound(id))?;
    let mut request = current(session, id)?.request;
    let (scopes, _) = scopes(session, &anc, ctx, files)?;
    request.headers = request_headers(&anc, &request).headers;
    request.auth = effective_auth(&anc, &request).0;
    let refs = references(&request, &scopes);
    Ok((refs.responses, prompt_fields(&scopes, refs.prompts.iter())))
}

/// The environment `ctx` sends under (`Active` = the one in `local.yaml`, if it exists).
pub(crate) fn effective_env(ws: &Workspace, ctx: &SendContext, files: &SendFiles) -> Option<Id> {
    match ctx.environment {
        EnvironmentSelection::None => None,
        EnvironmentSelection::Active => files
            .active_env
            .filter(|id| ws.environments.iter().any(|e| e.id == *id)),
        EnvironmentSelection::Id(id) => Some(id),
    }
}

fn origin(kind: HeaderOriginKind, id: Id, name: &str) -> HeaderOrigin {
    HeaderOrigin {
        kind,
        id: Some(id),
        name: Some(name.to_owned()),
    }
}

/// The prompt rows (winning definitions) of `keys`.
fn prompt_fields<'a>(
    scopes: &VarScopes,
    keys: impl Iterator<Item = &'a String>,
) -> Vec<PromptField> {
    let rows = winning_rows(scopes);
    keys.map(|key| {
        let row = rows.get(key.as_str()).map(|(_, r)| *r);
        PromptField {
            key: key.clone(),
            default: row.map(|r| r.value.clone()).unwrap_or_default(),
            description: row.and_then(|r| r.description.clone()),
        }
    })
    .collect()
}

/// Real dynamic values: uuid v4, Unix seconds, an integer in 0..=1000.
fn real_dynamic(v: DynamicVar) -> String {
    match v {
        DynamicVar::Uuid => uuid::Uuid::new_v4().to_string(),
        DynamicVar::Timestamp => SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs())
            .to_string(),
        DynamicVar::RandomInt => fastrand::u32(0..=1000).to_string(),
    }
}

/// The text of `field` in `request`, where its issue spans point.
fn field_text(request: &Request, field: TemplateField) -> Option<&str> {
    fn kv(rows: &[sendrook_model::KeyValue], index: u32, part: KvPart) -> Option<&str> {
        rows.get(index as usize).map(|r| match part {
            KvPart::Key => r.key.as_str(),
            KvPart::Value | KvPart::Path => r.value.as_str(),
        })
    }
    match (field, &request.body) {
        (TemplateField::Url, _) => Some(&request.url),
        (TemplateField::Param { index, part }, _) => kv(&request.params, index, part),
        (TemplateField::Header { index, part }, _) => kv(&request.headers, index, part),
        (TemplateField::Body, Body::Raw { text, .. }) => Some(text),
        (TemplateField::Form { index, part }, Body::FormUrlencoded { fields, .. }) => {
            kv(fields, index, part)
        }
        (TemplateField::Multipart { index, part }, Body::Multipart { parts, .. }) => {
            let p = parts.get(index as usize)?;
            Some(match (part, &p.value) {
                (KvPart::Key, _) => &p.name,
                (_, PartValue::Text { value, .. }) => value,
                (_, PartValue::File { path, .. }) => path,
            })
        }
        (TemplateField::BinaryPath, Body::Binary { path, .. }) => Some(path),
        (TemplateField::GraphqlQuery, Body::Graphql { query, .. }) => Some(query),
        (TemplateField::GraphqlVariables, Body::Graphql { variables, .. }) => Some(variables),
        (TemplateField::GraphqlInitPayload, _) => {
            request.graphql_ws.as_ref().map(|w| w.init_payload.as_str())
        }
        (TemplateField::SocketioAuth, _) => request.socketio.as_ref().map(|s| s.auth.as_str()),
        (TemplateField::MqttClientId, _) => request.mqtt.as_ref().map(|m| m.client_id.as_str()),
        (TemplateField::MqttWillTopic, _) => {
            let will = request.mqtt.as_ref()?.will.as_ref()?;
            Some(will.topic.as_str())
        }
        (TemplateField::MqttWillPayload, _) => {
            let will = request.mqtt.as_ref()?.will.as_ref()?;
            Some(will.payload.as_str())
        }
        (TemplateField::SoapWsdl, _) => request.soap.as_ref().map(|s| s.wsdl.as_str()),
        _ => None,
    }
}

/// `issue` with its span in UTF-16 code units of the field text.
fn to_utf16(request: &Request, mut issue: TemplateIssue) -> TemplateIssue {
    if let Some(text) = field_text(request, issue.field.clone()) {
        (issue.start, issue.end) = utf16_span(text, issue.start, issue.end);
    }
    issue
}

/// `Name` for requests of `collection`, `Collection/Folder/Name` for the others.
fn request_names(ws: &Workspace, collection: Id, except: Id) -> Vec<String> {
    fn walk(items: &[Item], prefix: &str, out: &mut Vec<String>, except: Id) {
        for item in items {
            match item {
                Item::Request(r) if r.id != except => out.push(format!("{prefix}{}", r.name)),
                Item::Request(_) => {}
                Item::Folder(f) => {
                    let inner = if prefix.is_empty() {
                        String::new()
                    } else {
                        format!("{prefix}{}/", f.name)
                    };
                    walk(&f.items, &inner, out, except);
                }
            }
        }
    }
    let mut out = Vec::new();
    for c in &ws.collections {
        if c.id == collection {
            walk(&c.items, "", &mut out, except);
        } else {
            walk(&c.items, &format!("{}/", c.name), &mut out, except);
        }
    }
    out
}

impl Engine {
    /// `.sendrook/local.yaml` and `.env` of the open session, read off the lock.
    pub(crate) async fn send_files(&self) -> Result<SendFiles, EngineError> {
        let root = self.session().await?.root.clone();
        self.blocking(move || SendFiles::read(&root)).await
    }

    /// The values of the secrets a send of `id` references: a value a script set this
    /// session, else the session cache, else the store (read off the lock). A locked
    /// store fails with `secret.locked`; any other store failure leaves the name
    /// [`SecretFill::Unavailable`].
    pub(crate) async fn secret_fills(
        &self,
        id: Id,
        ctx: &SendContext,
        files: &SendFiles,
        all: bool,
    ) -> Result<SecretFills, EngineError> {
        let mut fills = SecretFills::new();
        let (missing, store, revision) = {
            let mut s = self.session().await?;
            let keys = secret_needs(&s, id, ctx, files, all)?;
            if keys.is_empty() {
                return Ok(fills);
            }
            let revision = s.vars_revision;
            let cache = s.secrets.at(revision);
            let mut missing = Vec::new();
            for (key, set) in keys {
                if let Some(v) = set {
                    fills.insert(key, SecretFill::Value(v));
                    continue;
                }
                match cache.get(&key) {
                    Some(v) => {
                        fills.insert(key, fill(v.clone()));
                    }
                    None => missing.push(key),
                }
            }
            (missing, self.secret_store(&s.root), revision)
        };
        if missing.is_empty() {
            return Ok(fills);
        }
        let read = self
            .blocking(move || {
                let mut out = Vec::with_capacity(missing.len());
                for key in missing {
                    let value = store.get(&key);
                    let locked = value == Err(SecretError::Locked);
                    out.push((key, value));
                    if locked {
                        break;
                    }
                }
                out
            })
            .await?;
        let mut s = self.session().await?;
        for (key, value) in read {
            match value {
                Ok(value) => {
                    if s.vars_revision == revision {
                        s.secrets.at(revision).insert(key.clone(), value.clone());
                    }
                    fills.insert(key, fill(value));
                }
                Err(SecretError::Locked) => return Err(SecretError::Locked.into()),
                Err(_) => {
                    fills.insert(key, SecretFill::Unavailable);
                }
            }
        }
        Ok(fills)
    }

    /// The dynamic value source of a send.
    pub(crate) fn dynamic_source(&self) -> Box<dyn FnMut(DynamicVar) -> String + Send + Sync> {
        match self.shared.options.dynamic_values.clone() {
            Some(source) => Box::new(move |v| source(v)),
            None => Box::new(real_dynamic),
        }
    }

    /// Prompt variables of `id` that `ctx` does not answer.
    pub async fn missing_prompts(
        &self,
        id: Id,
        ctx: &SendContext,
    ) -> Result<Vec<PromptField>, EngineError> {
        let files = self.send_files().await?;
        let s = self.session().await?;
        Ok(crate::chain::plan(&s, id, ctx, &files)?.prompts)
    }

    /// `answers` completed with the prompt answers remembered for this workspace (an
    /// answer given now wins). With `remember`, `answers` are kept for the next sends
    /// of the workspace until the app quits.
    pub async fn prompt_answers(
        &self,
        mut answers: Variables,
        remember: bool,
    ) -> Result<Variables, EngineError> {
        let ws = self.session().await?.workspace.id;
        let mut kept = self
            .shared
            .prompts
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if remember {
            for (name, value) in &answers {
                kept.insert((ws, name.clone()), value.clone());
            }
        }
        for ((id, name), value) in kept.iter() {
            if *id == ws && !answers.contains_key(name) {
                answers.insert(name.clone(), value.clone());
            }
        }
        Ok(answers)
    }

    /// Variables, request names and template issues (UTF-16 spans) of request `id`
    /// as the editor sees it; never `.env`/OS values or prompt answers.
    /// Header issue `index` = position in the request's own header rows.
    pub async fn variable_context(&self, id: Id) -> Result<VariableContext, EngineError> {
        let files = self.send_files().await?;
        let s = self.session().await?;
        let ws = &s.workspace;
        let anc = ancestry_of(&s, id).ok_or(EngineError::NotFound(id))?;
        let request = current(&s, id)?.request;
        let (scopes, _) = scopes(&s, &anc, &SendContext::default(), &files)?;
        let variables = winning_rows(&scopes)
            .into_iter()
            .map(|(name, (layer, row))| VariableInfo {
                name: name.to_owned(),
                layer,
                value: (!row.prompt && !row.secret).then(|| row.value.clone()),
                prompt: row.prompt,
                secret: row.secret,
            })
            .collect();
        let refs = references(&request, &scopes);
        let process_env: Variables = refs
            .process_env
            .iter()
            .filter(|k| files.dotenv.contains_key(*k) || std::env::var_os(k).is_some())
            .map(|k| (k.clone(), String::new()))
            .collect();
        let responses = BTreeMap::new();
        let mut values = TemplateValues {
            dynamic: None,
            process_env: &process_env,
            responses: &responses,
            functions: None,
        };
        let mut issues: Vec<TemplateIssue> = resolve(&request, &scopes, &mut values).issues;
        issues.extend(scan(&request, &request.auth));
        let issues = issues.into_iter().map(|i| to_utf16(&request, i)).collect();
        Ok(VariableContext {
            request_id: id,
            revision: s.vars_revision,
            variables,
            requests: request_names(ws, anc.collection.id, id),
            issues,
            functions: plugins::functions::names(self),
        })
    }
}
