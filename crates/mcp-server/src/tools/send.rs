//! The `send_request` tool: asks the user, then sends and returns the masked exchange.

use std::path::PathBuf;

use sendrook_engine::{Engine, EngineError, MaskedSend};
use sendrook_mcp::server::CallCx;
use sendrook_model::{
    EnvironmentSelection, Id, McpOutcome, NodeKind, SendContext, SnippetLang, TreeNode,
};
use serde_json::{Value, json};

use super::{Answer, Decision, PermissionAsk, Toolbox, environment, kind_name, kind_supported};
use crate::BODY_CAP;

/// `send_request {workspace, request_id, environment?}`: the current draft of the
/// request, sent once the user allows it, as its masked exchange. Nothing goes out
/// before the answer; an unknown request or environment and an unsupported kind are
/// refused before asking.
pub(super) async fn send_request(
    toolbox: &Toolbox,
    engine: &Engine,
    args: &Value,
    cx: &CallCx,
) -> Result<Answer, EngineError> {
    let given = args["request_id"].as_str().unwrap_or_default();
    let not_found = || EngineError::McpServerNotFound {
        id: given.to_owned(),
    };
    let id: Id = given.parse().map_err(|_| not_found())?;
    let tree = engine.tree().await?;
    let unsupported = |kind: String| EngineError::McpServerKindUnsupported { kind };
    match find(&tree.nodes, id).ok_or_else(not_found)?.kind {
        NodeKind::Collection => return Err(unsupported("collection".to_owned())),
        NodeKind::Folder => return Err(unsupported("folder".to_owned())),
        NodeKind::Request => {}
    }
    let draft = engine.request(id).await?;
    let request = draft.request;
    if !kind_supported(request.kind) {
        return Err(unsupported(kind_name(request.kind)));
    }
    let env = environment(engine, args.get("environment").and_then(Value::as_str)).await?;
    let selection = env.as_ref().map_or(EnvironmentSelection::None, |env| {
        EnvironmentSelection::Id(env.id)
    });
    let snippet = engine
        .export_snippet(id, SnippetLang::Curl, selection)
        .await?
        .text;

    let name = request.name;
    let ask = PermissionAsk {
        client: cx.client.clone(),
        workspace: PathBuf::from(args["workspace"].as_str().unwrap_or_default()),
        request_name: name.clone(),
        method: Some(request.method).filter(|m| !m.is_empty()),
        kind: request.kind,
        environment: env.map(|env| env.name),
        snippet,
        unsaved: draft.dirty,
        origin: cx.origin.clone(),
    };
    let decision = toolbox.asker.ask(ask, cx.cancel.clone()).await;
    if cx.cancel.is_cancelled() {
        return Ok(Answer::cancelled(name));
    }
    let refused = match decision {
        Decision::Allow => None,
        Decision::Deny => Some((
            EngineError::McpServerPermissionDenied {
                request: name.clone(),
            },
            McpOutcome::Denied,
        )),
        Decision::Timeout { seconds } => Some((
            EngineError::McpServerPermissionTimeout {
                request: name.clone(),
                seconds,
            },
            McpOutcome::Timeout,
        )),
        Decision::Unavailable => Some((
            EngineError::McpServerPermissionUnavailable,
            McpOutcome::Error,
        )),
        Decision::Busy => Some((EngineError::McpServerBusy, McpOutcome::Error)),
    };
    if let Some((e, outcome)) = refused {
        return Ok(Answer::refused(&e, name, outcome));
    }

    let ctx = SendContext {
        environment: selection,
        ..SendContext::default()
    };
    let sent = engine
        .send_json_masked(id, ctx, cx.cancel.clone(), BODY_CAP)
        .await;
    Ok(match sent {
        Ok(sent) if sent.cancelled => Answer::cancelled(name),
        Err(_) if cx.cancel.is_cancelled() => Answer::cancelled(name),
        Ok(sent) => answer(sent, name),
        Err(e) => Answer::refused(&e, name, McpOutcome::Error),
    })
}

/// The structured content of `sent`: the masked exchange without its `cancelled` flag.
fn answer(sent: MaskedSend, name: String) -> Answer {
    let MaskedSend {
        status,
        elapsed_ms,
        url,
        headers,
        body,
        body_size,
        truncated,
        binary,
        content_type,
        cancelled: _,
    } = sent;
    let mut structured = json!({
        "status": status,
        "elapsed_ms": elapsed_ms,
        "url": url,
        "headers": headers,
        "body_size": body_size,
        "truncated": truncated,
        "binary": binary,
        "content_type": content_type,
    });
    if let Some(body) = body {
        structured["body"] = json!(body);
    }
    Answer::sent(structured, name, status)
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

#[cfg(test)]
mod tests;
