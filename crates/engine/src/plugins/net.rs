//! `http` host requests of a plugin: checked against its grants, sent like
//! `pm.sendRequest`, with a console entry of their own, ended once the call's
//! secrets are all known ([`HostCtx::close`]).

use std::io::Read as _;

use sendrook_http::Outcome;
use sendrook_model::{
    EffectiveSettings, HeaderOrigin, HeaderOriginKind, RawLang, RequestSettings, ResolvedBody,
    ResolvedHeader, ResolvedRequest, Response, ResponseBody, WireAuth,
};
use serde_json::{Value, json};

use super::call::{Ended, HostCtx};
use super::{NETWORK_BODY_LIMIT, NETWORK_MAX_REQUESTS};
use crate::console::{CONSOLE_PREVIEW_MAX_BYTES, Origin};
use crate::send::check_cert;
use crate::vars::ancestry;
use crate::{CancellationToken, Engine, EngineError, network, path_str};

/// An `http` request of a plugin.
struct HttpRequest {
    method: String,
    url: String,
    headers: Vec<(String, String)>,
    body: Option<String>,
}

impl HttpRequest {
    /// `{"method", "url", "headers"?: [[k, v]], "body"?}`.
    fn parse(req: &[u8]) -> Option<HttpRequest> {
        let v: Value = serde_json::from_slice(req).ok()?;
        let text = |key: &str| v.get(key).and_then(Value::as_str).map(str::to_owned);
        let mut headers = Vec::new();
        for row in v
            .get("headers")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            match row.as_array()?.as_slice() {
                [Value::String(k), Value::String(v)] => headers.push((k.clone(), v.clone())),
                _ => return None,
            }
        }
        Some(HttpRequest {
            method: text("method")?,
            url: text("url")?,
            headers,
            body: text("body"),
        })
    }
}

/// The string `key` of the JSON object `req`.
pub(crate) fn key_of(req: &[u8]) -> Option<String> {
    let v: Value = serde_json::from_slice(req).ok()?;
    Some(v.get("key")?.as_str()?.to_owned())
}

/// The answer `{"error": {"code", "message"}}`.
pub(crate) fn error(code: &str, message: &str) -> Vec<u8> {
    serde_json::to_vec(&json!({"error": {"code": code, "message": message}})).unwrap_or_default()
}

/// Answers an `http` request (`{"method", "url", "headers", "body"?}`) with
/// `{"ok": …}` or `{"error": {"code", "message"}}`.
pub(crate) async fn http(
    engine: &Engine,
    ctx: &mut HostCtx,
    req: &[u8],
    cancel: &CancellationToken,
) -> Vec<u8> {
    let Some(req) = HttpRequest::parse(req) else {
        return error(
            "plugin.abi",
            "expected {\"method\", \"url\", \"headers\", \"body\"?}",
        );
    };
    let globs = (ctx.manifest.permissions.network.as_ref()).map_or(&[][..], |n| &n.hosts[..]);
    if !ctx.grants.network || !sendrook_plugin::host_allowed(globs, &req.url) {
        return super::vars::denied(ctx, "network", &req.url);
    }
    if ctx.requests >= NETWORK_MAX_REQUESTS {
        let message = format!("a plugin call sends at most {NETWORK_MAX_REQUESTS} requests");
        return error("plugin.network_limit", &message);
    }
    ctx.requests += 1;
    let answer = plugin_send(engine, ctx, req, cancel).await;
    // Without a send (importers) there is no entry to wait for.
    if ctx.request.is_none() {
        ctx.close(engine, &[], &[]);
    }
    answer
}

/// Sends `req` like `pm.sendRequest` (proxy, TLS and settings of the containers of the
/// request being sent), but literally: no template, auth, cookie jar, script, history
/// or redirect; records it as `"<plugin>: <METHOD> <host>"` of that request, an entry
/// left running in `ctx` until the call ends.
async fn plugin_send(
    engine: &Engine,
    ctx: &mut HostCtx,
    req: HttpRequest,
    cancel: &CancellationToken,
) -> Vec<u8> {
    let settings = match settings(engine, ctx).await {
        Ok(settings) => settings,
        Err(e) => return error(e.code(), &e.to_string()),
    };
    let host = url::Url::parse(&req.url)
        .ok()
        .and_then(|u| u.host_str().map(str::to_owned))
        .unwrap_or_default();
    let request = ResolvedRequest {
        method: req.method,
        url: req.url,
        params: vec![],
        headers: (req.headers.into_iter())
            .map(|(name, value)| ResolvedHeader {
                name,
                value,
                origin: HeaderOrigin {
                    kind: HeaderOriginKind::Request,
                    id: None,
                    name: None,
                },
            })
            .collect(),
        disabled_auto_headers: vec![],
        body: match req.body {
            Some(text) => ResolvedBody::Raw {
                lang: RawLang::Text,
                text,
            },
            None => ResolvedBody::None,
        },
        settings,
        auth: WireAuth::None,
    };
    let console = &engine.shared.console;
    let headers: Vec<(String, String)> = (request.headers.iter())
        .map(|h| (h.name.clone(), h.value.clone()))
        .collect();
    let name = format!("{}: {} {host}", ctx.plugin, request.method);
    let rec = match &ctx.request {
        Some((id, _)) => {
            let s = match engine.session().await {
                Ok(s) => s,
                Err(e) => return error(e.code(), &e.to_string()),
            };
            let origin = Origin {
                workspace_id: s.workspace.id,
                workspace_name: s.workspace.name.clone(),
                request_id: *id,
                request_name: name,
                tab_id: None,
            };
            drop(s);
            console.begin(
                origin,
                &request.method,
                &request.url,
                &headers,
                vec![],
                &ctx.secrets,
            )
        }
        None => console.unrecorded(&request.url, &headers, vec![], &ctx.secrets),
    };
    let sent = async {
        // No cookie jar: `send_options` leaves `cookies` empty.
        let opts = network::send_options(engine, &engine.user_settings()).await?;
        let cancel = cancel.child_token();
        let task = engine
            .handle
            .spawn(async move { sendrook_http::send(&request, &opts, cancel).await });
        task.await
            .map_err(|e| EngineError::Internal(e.to_string()))?
            .map_err(EngineError::from)
    }
    .await;
    let (mut response, sent) = match sent {
        Err(e) => {
            let answer = error(e.code(), &e.to_string());
            ctx.running.push((rec, Ended::Failed(e)));
            return answer;
        }
        Ok(Outcome::Cancelled) => {
            ctx.running.push((rec, Ended::Cancelled));
            return error("plugin.cancelled", "the send was cancelled");
        }
        Ok(Outcome::Completed { response, sent }) => (response, sent),
    };
    let mut body = head(engine, &response).await;
    let truncated = response.size.body > NETWORK_BODY_LIMIT as u64;
    // The entry counts what the plugin received.
    response.size.body = body.len() as u64;
    // Until the call ends the entry needs no body: the spilled file goes now.
    let spent = Response {
        body: std::mem::replace(&mut response.body, ResponseBody::Memory(Vec::new())),
        wire_body: response.wire_body.take(),
        ..response.clone()
    };
    engine.discard(spent).await;
    let headers: Vec<[&str; 2]> = (response.headers.iter())
        .map(|(k, v)| [k.as_str(), v.as_str()])
        .collect();
    let answer = json!({"ok": {
        "status": response.status,
        "truncated": truncated,
        "headers": headers,
        "body": String::from_utf8_lossy(&body),
    }});
    let answer = serde_json::to_vec(&answer).unwrap_or_default();
    body.truncate(PREVIEW_KEEP.max(rec.prefix_len() as usize));
    body.shrink_to_fit();
    let exchange = Box::new((sent, response, body));
    ctx.running.push((rec, Ended::Completed(exchange)));
    answer
}

/// How much of a plugin response body its running entry keeps for the preview: the
/// preview itself plus room for a secret, learned when the call ends, that starts
/// inside the preview and runs past it.
const PREVIEW_KEEP: usize = CONSOLE_PREVIEW_MAX_BYTES + 64 * 1024;

/// The settings of a plugin request: those the containers of the request being sent
/// give (none of its own), over the user defaults; never following redirects.
async fn settings(engine: &Engine, ctx: &HostCtx) -> Result<EffectiveSettings, EngineError> {
    let user = engine.user_settings();
    let (inherited, root) = match &ctx.request {
        Some((id, _)) => {
            let s = engine.session().await?;
            let anc = ancestry(&s.workspace, *id).ok_or(EngineError::NotFound(*id))?;
            let mut inherited = s.workspace.settings.overlay(&anc.collection.settings);
            for f in &anc.folders {
                inherited = inherited.overlay(&f.settings);
            }
            (inherited, Some(s.root.clone()))
        }
        None => (RequestSettings::default(), None),
    };
    let workspace_cert = inherited.client_cert.is_some();
    let mut settings = user.defaults.overlay(&inherited).effective();
    settings.decompress = user.http.decompress;
    settings.follow_redirects = false;
    let Some(root) = root else {
        settings.client_cert = None;
        return Ok(settings);
    };
    if workspace_cert && let Some(cert) = settings.client_cert.as_mut() {
        cert.cert_path = path_str(&root.join(&cert.cert_path));
        cert.key_path = path_str(&root.join(&cert.key_path));
    }
    let allow = user.allow_outside_workspace;
    engine
        .blocking(move || {
            check_cert(&mut settings, &root, workspace_cert, allow).map(|()| settings)
        })
        .await?
}

/// The first [`NETWORK_BODY_LIMIT`] bytes of the decoded body of `response` (none
/// when its file does not read).
async fn head(engine: &Engine, response: &Response) -> Vec<u8> {
    match &response.body {
        ResponseBody::Memory(bytes) => bytes[..bytes.len().min(NETWORK_BODY_LIMIT)].to_vec(),
        ResponseBody::File(path) => {
            let path = path.clone();
            let read = engine.blocking(move || {
                let mut out = Vec::new();
                std::fs::File::open(path)?
                    .take(NETWORK_BODY_LIMIT as u64)
                    .read_to_end(&mut out)?;
                Ok::<_, std::io::Error>(out)
            });
            read.await.ok().and_then(Result::ok).unwrap_or_default()
        }
    }
}

/// `{"ok": value}` for host answers.
pub(crate) fn ok(value: Value) -> Vec<u8> {
    serde_json::to_vec(&json!({ "ok": value })).unwrap_or_default()
}
