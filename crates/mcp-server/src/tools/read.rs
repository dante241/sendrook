//! The read tools: `list_workspaces`, `list_collections` and `get_request`.

use std::collections::HashMap;

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use sendrook_engine::console_redact::{self, Secrets};
use sendrook_engine::{Engine, EngineError, MaskedHeader};
use sendrook_model::url::compose_url;
use sendrook_model::{Id, KeyValue, NodeKind, RequestKind, TreeNode};
use serde_json::{Value, json};

use super::{Answer, Toolbox, environment, kind_name, kind_supported};
use crate::PAGE_SIZE;

/// `list_workspaces {}`: every trusted root whose workspace opens and is trusted now.
pub(super) async fn list_workspaces(toolbox: &Toolbox) -> Result<Answer, EngineError> {
    let mut workspaces = Vec::new();
    for root in toolbox.workspaces.trusted() {
        let Ok(engine) = toolbox.workspaces.open(&root).await else {
            continue;
        };
        if engine.trusted_gate().await.is_err() {
            continue;
        }
        let name = engine.tree().await?.name;
        let snapshot = engine.environments().await?;
        let environments: Vec<Value> = (snapshot.environments.iter())
            .map(|env| {
                json!({
                    "id": env.id.to_string(),
                    "name": env.name,
                    "active": snapshot.active == Some(env.id),
                })
            })
            .collect();
        workspaces.push(json!({
            "workspace": root.display().to_string(),
            "name": name,
            "environments": environments,
        }));
    }
    Ok(Answer::ok(json!({ "workspaces": workspaces }), None))
}

/// `list_collections {workspace, query?, cursor?}`: one page of the tree, `PAGE_SIZE`
/// requests in tree order with their collection and folders.
pub(super) async fn list_collections(engine: &Engine, args: &Value) -> Result<Answer, EngineError> {
    let query = (args.get("query").and_then(Value::as_str))
        .map(str::to_lowercase)
        .filter(|q| !q.is_empty());
    let tree = engine.tree().await?;
    let mut matching = Vec::new();
    collect(&tree.nodes, query.as_deref(), &mut matching);
    let total = matching.len();
    let start = match args.get("cursor").and_then(Value::as_str) {
        Some(cursor) => offset(cursor, total)?,
        None => 0,
    };
    let end = start + PAGE_SIZE;
    let mut shown = HashMap::new();
    for &id in &matching[start..end.min(total)] {
        let request = engine.request(id).await?.request;
        let url = shown_url(&request.url, &request.params);
        shown.insert(id, (request.kind, request.method, url));
    }
    let mut page = Page {
        query: query.as_deref(),
        shown: &shown,
        seen: 0,
        start,
        end,
        last: end >= total,
    };
    let mut structured = json!({ "nodes": page.nodes(&tree.nodes) });
    if end < total {
        structured["nextCursor"] = json!(URL_SAFE_NO_PAD.encode(format!("p{end}")));
    }
    Ok(Answer::ok(structured, None))
}

/// `get_request {workspace, request_id, environment?}`: the masked current draft.
pub(super) async fn get_request(engine: &Engine, args: &Value) -> Result<Answer, EngineError> {
    let given = args["request_id"].as_str().unwrap_or_default();
    let not_found = || EngineError::McpServerNotFound {
        id: given.to_owned(),
    };
    let id: Id = given.parse().map_err(|_| not_found())?;
    let tree = engine.tree().await?;
    let node = find(&tree.nodes, id).ok_or_else(not_found)?;
    let unsupported = |kind: String| EngineError::McpServerKindUnsupported { kind };
    match (node.kind, node.request_kind) {
        (NodeKind::Collection, _) => return Err(unsupported("collection".to_owned())),
        (NodeKind::Folder, _) => return Err(unsupported("folder".to_owned())),
        (NodeKind::Request, Some(kind)) if !kind_supported(kind) => {
            return Err(unsupported(kind_name(kind)));
        }
        (NodeKind::Request, _) => {}
    }
    environment(engine, args.get("environment").and_then(Value::as_str)).await?;
    let masked = engine.request_masked(id).await?;
    let r = masked.request;
    let structured = json!({
        "request_id": id.to_string(),
        "name": r.name,
        "request_kind": kind_name(r.kind),
        "method": r.method,
        "url": shown_url(&r.url, &r.params),
        "headers": pairs(&r.headers),
        "params": pairs(&r.params),
        "auth": r.auth,
        "body": r.body,
        "unsaved": masked.unsaved,
    });
    Ok(Answer::ok(structured, Some(r.name)))
}

/// `url` with `params` as its query, user info and sensitive query values masked.
fn shown_url(url: &str, params: &[KeyValue]) -> String {
    console_redact::url(&compose_url(url, params), &mut Secrets::default()).0
}

/// The enabled rows of `rows` as `{name, value}`.
fn pairs(rows: &[KeyValue]) -> Vec<MaskedHeader> {
    (rows.iter().filter(|kv| kv.enabled))
        .map(|kv| MaskedHeader {
            name: kv.key.clone(),
            value: kv.value.clone(),
        })
        .collect()
}

/// Whether request node `node` passes `query` (lowercase): its name or its masked URL
/// contains it, ignoring case.
fn matches(node: &TreeNode, query: Option<&str>) -> bool {
    let Some(query) = query else {
        return true;
    };
    let url = node.url.as_deref().unwrap_or_default();
    node.name.to_lowercase().contains(query)
        || console_redact::url(url, &mut Secrets::default())
            .0
            .to_lowercase()
            .contains(query)
}

/// Ids of the requests of `nodes` that pass `query`, in tree order.
fn collect(nodes: &[TreeNode], query: Option<&str>, out: &mut Vec<Id>) {
    for node in nodes {
        match node.kind {
            NodeKind::Request if matches(node, query) => out.push(node.id),
            NodeKind::Request => {}
            NodeKind::Collection | NodeKind::Folder => collect(&node.children, query, out),
        }
    }
}

/// The request offset `cursor` stands for; a cursor of no page of `total` requests is
/// `mcp_server.invalid_arguments`.
fn offset(cursor: &str, total: usize) -> Result<usize, EngineError> {
    (URL_SAFE_NO_PAD.decode(cursor).ok())
        .and_then(|bytes| String::from_utf8(bytes).ok())
        .and_then(|text| text.strip_prefix('p')?.parse::<usize>().ok())
        .filter(|&offset| offset > 0 && offset < total)
        .ok_or_else(|| EngineError::McpServerInvalidArguments {
            detail: "unknown cursor".to_owned(),
        })
}

/// The node `id` anywhere in `nodes`.
fn find(nodes: &[TreeNode], id: Id) -> Option<&TreeNode> {
    nodes.iter().find_map(|node| {
        if node.id == id {
            Some(node)
        } else {
            find(&node.children, id)
        }
    })
}

/// Whether `nodes` hold a request at any depth.
fn has_requests(nodes: &[TreeNode]) -> bool {
    (nodes.iter()).any(|n| n.kind == NodeKind::Request || has_requests(&n.children))
}

/// One page of the tree: the requests of `shown` with their parents. A container
/// without any request is on the page holding the matching request that follows it
/// (the last page when none follows), and only when nothing filters the list.
struct Page<'a> {
    query: Option<&'a str>,
    /// Requests on this page: kind, method and masked URL.
    shown: &'a HashMap<Id, (RequestKind, String, String)>,
    /// Matching requests walked so far.
    seen: usize,
    start: usize,
    end: usize,
    /// This is the last page.
    last: bool,
}

impl Page<'_> {
    fn nodes(&mut self, nodes: &[TreeNode]) -> Vec<Value> {
        let mut out = Vec::new();
        for node in nodes {
            let kind = match node.kind {
                NodeKind::Request => {
                    if !matches(node, self.query) {
                        continue;
                    }
                    self.seen += 1;
                    if let Some((kind, method, url)) = self.shown.get(&node.id) {
                        out.push(json!({
                            "id": node.id.to_string(),
                            "kind": "request",
                            "name": node.name,
                            "request_kind": kind_name(*kind),
                            "method": method,
                            "url": url,
                        }));
                    }
                    continue;
                }
                NodeKind::Collection => "collection",
                NodeKind::Folder => "folder",
            };
            let at = self.seen;
            let children = self.nodes(&node.children);
            let empty_here = self.query.is_none()
                && !has_requests(&node.children)
                && at >= self.start
                && (at < self.end || self.last);
            if !children.is_empty() || empty_here {
                out.push(json!({
                    "id": node.id.to_string(),
                    "kind": kind,
                    "name": node.name,
                    "children": children,
                }));
            }
        }
        out
    }
}

#[cfg(test)]
mod tests;
