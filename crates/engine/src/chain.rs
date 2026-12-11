//! Request chaining: `{{response("<ref>"[, policy]).<selector>}}` refs, the session's
//! in-memory response cache (dropped with the session) and the dependencies a send
//! must make first.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

use sendrook_model::{Diagnostic, Id, Item, PromptField, Request, SendContext, Workspace};
use sendrook_template::{ChainValue, ResendPolicy, ResponseExpr, Selector};
use serde_json::Value;
use serde_json_path::JsonPath;

use crate::vars::{SendFiles, ancestry_of, effective_env, send_inputs};
use crate::{EngineError, Session};

/// Larger bodies are not cached.
pub(crate) const BODY_LIMIT: usize = 8 * 1024 * 1024;
/// Total cached body bytes; least recently used entries go first.
const TOTAL_LIMIT: usize = 64 * 1024 * 1024;

/// A completed response kept for chaining.
pub(crate) struct CachedResponse {
    status: u16,
    headers: Vec<(String, String)>,
    body: Arc<[u8]>,
    completed_at: Instant,
}

/// Cache key: request id and the environment it was sent under.
type Key = (Id, Option<Id>);

#[derive(Default)]
pub(crate) struct ChainCache {
    entries: HashMap<Key, (CachedResponse, u64)>,
    tick: u64,
    total: usize,
}

impl ChainCache {
    fn peek(&self, key: &Key) -> Option<&CachedResponse> {
        self.entries.get(key).map(|(r, _)| r)
    }

    fn get(&mut self, key: &Key) -> Option<&CachedResponse> {
        self.tick += 1;
        let tick = self.tick;
        self.entries.get_mut(key).map(|(r, used)| {
            *used = tick;
            &*r
        })
    }

    /// Stores the response of `key`; `body: None` (over [`BODY_LIMIT`]) drops the
    /// older one instead.
    pub(crate) fn insert(
        &mut self,
        key: Key,
        status: u16,
        headers: Vec<(String, String)>,
        body: Option<Arc<[u8]>>,
    ) {
        if let Some((old, _)) = self.entries.remove(&key) {
            self.total -= old.body.len();
        }
        let Some(body) = body.filter(|b| b.len() <= BODY_LIMIT) else {
            return;
        };
        self.total += body.len();
        self.tick += 1;
        self.entries.insert(
            key,
            (
                CachedResponse {
                    status,
                    headers,
                    body,
                    completed_at: Instant::now(),
                },
                self.tick,
            ),
        );
        while self.total > TOTAL_LIMIT {
            let Some(lru) = (self.entries.iter())
                .min_by_key(|(_, (_, used))| *used)
                .map(|(k, _)| *k)
            else {
                break;
            };
            if let Some((r, _)) = self.entries.remove(&lru) {
                self.total -= r.body.len();
            }
        }
    }
}

/// The `response(…)` references of one request, with their targets (`None` = unknown).
type Refs = Vec<(ResponseExpr, Option<Id>)>;

/// What a send of one request involves.
pub(crate) struct Plan {
    /// Environment the send runs under (part of the cache key).
    pub env: Option<Id>,
    /// Dependencies to send first, in order, each with the ref that asked for it.
    pub sends: Vec<(Id, String)>,
    /// Unanswered prompts of the request and of every dependency it sends.
    pub prompts: Vec<PromptField>,
    refs: HashMap<Id, Refs>,
}

/// Resolves the references of `root` and, through resend policies, of its
/// dependencies: ambiguous refs and cycles fail; dependencies whose policy asks for
/// a send (given the cache) are listed dependency-first, each once.
pub(crate) fn plan(
    session: &Session,
    root: Id,
    ctx: &SendContext,
    files: &SendFiles,
) -> Result<Plan, EngineError> {
    let ws = &session.workspace;
    let env = effective_env(ws, ctx, files);
    let mut p = Planner {
        session,
        ctx,
        files,
        refs: HashMap::new(),
        prompts: HashMap::new(),
        done: HashSet::new(),
    };
    p.visit(root, &mut Vec::new())?;
    let mut sends = Vec::new();
    let mut seen = HashSet::new();
    order(&p.refs, root, &session.chain, env, &mut seen, &mut sends);
    let mut prompts: Vec<PromptField> = Vec::new();
    for id in sends.iter().map(|(id, _)| id).chain([&root]) {
        for f in p.prompts.remove(id).unwrap_or_default() {
            if !prompts.iter().any(|x| x.key == f.key) {
                prompts.push(f);
            }
        }
    }
    Ok(Plan {
        env,
        sends,
        prompts,
        refs: p.refs,
    })
}

struct Planner<'a> {
    session: &'a Session,
    ctx: &'a SendContext,
    files: &'a SendFiles,
    refs: HashMap<Id, Refs>,
    prompts: HashMap<Id, Vec<PromptField>>,
    done: HashSet<Id>,
}

impl Planner<'_> {
    /// Loads `id` and, depth first, every request it may resend; `stack` detects cycles.
    fn visit(&mut self, id: Id, stack: &mut Vec<Id>) -> Result<(), EngineError> {
        if self.done.contains(&id) {
            return Ok(());
        }
        if let Some(at) = stack.iter().position(|x| *x == id) {
            let ws = &self.session.workspace;
            let path = stack[at..]
                .iter()
                .chain([&id])
                .map(|x| name_of(ws, *x))
                .collect::<Vec<_>>()
                .join(" → ");
            return Err(EngineError::ChainCycle { path });
        }
        let (exprs, prompts) = send_inputs(self.session, id, self.ctx, self.files)?;
        let mut refs = Refs::new();
        for e in exprs {
            let target = target(self.session, id, &e.target)?;
            refs.push((e, target));
        }
        let next: Vec<Id> = (refs.iter())
            .filter(|(e, _)| e.resend != ResendPolicy::Never)
            .filter_map(|(_, t)| *t)
            .collect();
        self.refs.insert(id, refs);
        self.prompts.insert(id, prompts);
        stack.push(id);
        for t in next {
            self.visit(t, stack)?;
        }
        stack.pop();
        self.done.insert(id);
        Ok(())
    }
}

/// Post-order: the dependencies of `id` its policies resend, theirs first.
fn order(
    refs: &HashMap<Id, Refs>,
    id: Id,
    cache: &ChainCache,
    env: Option<Id>,
    seen: &mut HashSet<Id>,
    out: &mut Vec<(Id, String)>,
) {
    for (e, t) in refs.get(&id).into_iter().flatten() {
        let Some(t) = *t else { continue };
        if seen.contains(&t) || !resend(e.resend, cache.peek(&(t, env))) {
            continue;
        }
        seen.insert(t);
        order(refs, t, cache, env, seen, out);
        out.push((t, e.target.clone()));
    }
}

fn resend(policy: ResendPolicy, cached: Option<&CachedResponse>) -> bool {
    match (policy, cached) {
        (ResendPolicy::Never, _) => false,
        (_, None) => true,
        (ResendPolicy::Missing, Some(_)) => false,
        (ResendPolicy::Expired { minutes }, Some(r)) => {
            r.completed_at.elapsed() >= Duration::from_secs(u64::from(minutes) * 60)
        }
    }
}

/// The request `reference` names, seen from request `from`: a name in the same
/// collection (for an unsaved draft, the collection it is attached to), then
/// `Collection/Folder/Name`, then an id.
fn target(s: &Session, from: Id, reference: &str) -> Result<Option<Id>, EngineError> {
    let mut all = Vec::new();
    for c in &s.workspace.collections {
        walk(&c.items, c.id, &c.name, &mut all);
    }
    let home = (all.iter().find(|r| r.id == from).map(|r| r.collection))
        .or_else(|| ancestry_of(s, from).map(|a| a.collection.id));
    let pick = |hits: Vec<Id>| match hits.as_slice() {
        [] => Ok(None),
        [one] => Ok(Some(*one)),
        _ => Err(EngineError::ChainAmbiguous {
            reference: reference.to_owned(),
        }),
    };
    let by_name = (all.iter())
        .filter(|r| Some(r.collection) == home && r.name == reference)
        .map(|r| r.id)
        .collect();
    if let Some(id) = pick(by_name)? {
        return Ok(Some(id));
    }
    let by_path = (all.iter())
        .filter(|r| r.path == reference)
        .map(|r| r.id)
        .collect();
    if let Some(id) = pick(by_path)? {
        return Ok(Some(id));
    }
    Ok(reference
        .parse::<Id>()
        .ok()
        .filter(|id| all.iter().any(|r| r.id == *id)))
}

struct Located<'a> {
    id: Id,
    collection: Id,
    name: &'a str,
    /// `Collection/Folder/…/Name`.
    path: String,
}

fn walk<'a>(items: &'a [Item], collection: Id, prefix: &str, out: &mut Vec<Located<'a>>) {
    for item in items {
        match item {
            Item::Request(r) => out.push(Located {
                id: r.id,
                collection,
                name: &r.name,
                path: format!("{prefix}/{}", r.name),
            }),
            Item::Folder(f) => walk(&f.items, collection, &format!("{prefix}/{}", f.name), out),
        }
    }
}

fn name_of(ws: &Workspace, id: Id) -> String {
    fn find(items: &[Item], id: Id) -> Option<&Request> {
        items.iter().find_map(|item| match item {
            Item::Request(r) => (r.id == id).then_some(r),
            Item::Folder(f) => find(&f.items, id),
        })
    }
    (ws.collections.iter())
        .find_map(|c| find(&c.items, id))
        .map_or_else(|| id.to_string(), |r| r.name.clone())
}

/// Parsed JSON bodies of one send, per cached snapshot.
#[derive(Default)]
pub(crate) struct Parsed(HashMap<Id, (Arc<[u8]>, Option<Value>)>);

impl Parsed {
    fn json(&mut self, id: Id, body: &Arc<[u8]>) -> Option<&Value> {
        let fresh = self.0.get(&id).is_none_or(|(b, _)| !Arc::ptr_eq(b, body));
        if fresh {
            let value = serde_json::from_slice(body).ok();
            self.0.insert(id, (body.clone(), value));
        }
        self.0.get(&id).and_then(|(_, v)| v.as_ref())
    }
}

impl Plan {
    /// Values of the `response(…)` refs of request `id` from the cache; refs to
    /// requests in `pending` (not sent yet) are left out (stay literal, no warning).
    pub(crate) fn values(
        &self,
        id: Id,
        cache: &mut ChainCache,
        pending: &[(Id, String)],
        parsed: &mut Parsed,
    ) -> BTreeMap<String, ChainValue> {
        let mut out = BTreeMap::new();
        for (e, t) in self.refs.get(&id).into_iter().flatten() {
            let value = match t {
                None => ChainValue::Missing(warn("template.chain_unknown", e)),
                Some(t) if pending.iter().any(|(p, _)| p == t) => continue,
                Some(t) => match cache.get(&(*t, self.env)) {
                    None => ChainValue::Missing(warn("template.chain_no_response", e)),
                    Some(r) => select(e, *t, r, parsed),
                },
            };
            out.insert(e.key.clone(), value);
        }
        out
    }
}

fn warn(code: &str, e: &ResponseExpr) -> Diagnostic {
    let message = match code {
        "template.chain_unknown" => format!("no request named {:?}", e.target),
        _ => format!("{:?} has no response yet", e.target),
    };
    Diagnostic::new(code, message).arg("ref", e.target.as_str())
}

fn select(e: &ResponseExpr, id: Id, r: &CachedResponse, parsed: &mut Parsed) -> ChainValue {
    let no_match = |path: &str| {
        ChainValue::Missing(
            Diagnostic::new(
                "template.chain_no_match",
                format!("nothing in the response of {:?} matches {path}", e.target),
            )
            .arg("ref", e.target.as_str())
            .arg("path", path),
        )
    };
    match &e.selector {
        Selector::Status => ChainValue::Value(r.status.to_string()),
        Selector::Header(name) => (r.headers.iter())
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map_or_else(|| no_match(name), |(_, v)| ChainValue::Value(v.clone())),
        Selector::Body => ChainValue::Value(String::from_utf8_lossy(&r.body).into_owned()),
        Selector::BodyPath(path) => {
            let Some(json) = parsed.json(id, &r.body) else {
                return ChainValue::Missing(
                    Diagnostic::new(
                        "template.chain_not_json",
                        format!("the response of {:?} is not JSON", e.target),
                    )
                    .arg("ref", e.target.as_str()),
                );
            };
            let Ok(query) = JsonPath::parse(path) else {
                return no_match(path);
            };
            match query.query(json).all().as_slice() {
                [] => no_match(path),
                [Value::String(s)] => ChainValue::Value(s.clone()),
                [v] => ChainValue::Value(v.to_string()),
                many => ChainValue::Missing(
                    Diagnostic::new(
                        "template.chain_multiple",
                        format!(
                            "{} values in the response of {:?} match {path}",
                            many.len(),
                            e.target
                        ),
                    )
                    .arg("ref", e.target.as_str())
                    .arg("path", path.as_str())
                    .arg("count", many.len().to_string()),
                ),
            }
        }
    }
}
