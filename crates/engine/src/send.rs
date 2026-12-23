//! The one send pipeline: resolve a request against the session, then transport it.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs::File;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use sendrook_http::{CookieJar, HttpError, Outcome, SendOptions};
use sendrook_model::{
    Auth, AutoHeader, Body, ConsoleScriptLog, Diagnostic, EffectiveSettings, ErrorInfo,
    GraphqlWsSpec, HeaderOrigin, HeaderOriginKind, Id, Item, KeyValue, McpSpec, McpTransport,
    PartValue, RawLang, Request, RequestDraft, RequestEdit, RequestKind, RequestSettings,
    ResolvedBody, ResolvedHeader, ResolvedPart, ResolvedPartValue, ResolvedRequest, Response,
    ResponseBody, Scripts, SendContext, SentRequest, SoapSpec, SocketioSpec, TestResult,
    UserSettings, Variables, WireAuth, Workspace, url,
};
use sendrook_script::{
    Phase, ScriptInfo, ScriptJob, ScriptRequest, ScriptResponse, ScriptVars, SendRequestSpec,
    VarScope,
};
use sendrook_template::{ChainValue, DynamicVar, FunctionValue};
use sendrook_workspace::WorkspaceError;
use serde::Serialize;
use tokio::runtime::Handle;

use crate::assertions;
use crate::auth::{apply_auth, effective_auth, preview_auth, preview_wire_auth};
use crate::chain::{self, Parsed, Plan};
use crate::console::{Finish, Origin, Recording, cut_at, scrub_warnings};
use crate::console_redact::{self, Secrets};
use crate::drafts::current;
use crate::error::{SUBSCRIPTION_KIND, kind_name};
use crate::graphql::{OperationType, operation_type};
use crate::history::{Ended, Seen, Sending};
use crate::history_mask::response_body;
use crate::leaks::mask_text;
use crate::paths::{canonical_root, checked};
use crate::response::{is_text_mime, mime_of, sniff_text};
use crate::scripts::{self, Blocks, script_request, script_response};
use crate::trust::ScriptGate;
use crate::vars::{
    Ancestry, Dynamic, Interpolated, SecretFill, SecretFills, SendFiles, Working, ancestry_of,
    function_calls, interpolate, interpolate_with, merged_headers, parent_of, request_headers,
    script_vars, uninterpolated,
};
use crate::{CancellationToken, Engine, EngineError, Session, path_str, plugins};
use crate::{cookies, network, oauth2};
use sendrook_storage::SecretError;

/// One header of a masked output.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MaskedHeader {
    pub name: String,
    pub value: String,
}

/// A send as it may leave the machine: URL and headers redacted, the body (text only)
/// scrubbed of the send's secrets and known secret shapes and cut to a cap.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MaskedSend {
    pub status: u16,
    pub elapsed_ms: u64,
    pub url: String,
    pub headers: Vec<MaskedHeader>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub body: Option<String>,
    /// Decoded body bytes received.
    pub body_size: u64,
    pub truncated: bool,
    pub binary: bool,
    pub content_type: Option<String>,
    pub cancelled: bool,
}

impl MaskedSend {
    fn cancelled() -> Self {
        Self {
            status: 0,
            elapsed_ms: 0,
            url: String::new(),
            headers: Vec::new(),
            body: None,
            body_size: 0,
            truncated: false,
            binary: false,
            content_type: None,
            cancelled: true,
        }
    }
}

/// How far past the cap a masked send body is read, at least: longer than any secret
/// shape [`mask_text`] finds, so one across the cut is still matched whole.
const LEAK_REACH: usize = 8 * 1024;

/// The text of a body prefix masked with `secrets` and the secret shapes, at most `cap`
/// bytes; a character cut by the prefix end is dropped. The whole prefix is masked
/// before the cut, so a secret across the cut leaves none of its head behind.
fn masked_body_text(prefix: &[u8], secrets: &Secrets, cap: usize) -> String {
    let (bytes, _) = response_body(prefix, secrets, usize::MAX);
    let valid = match std::str::from_utf8(&bytes) {
        Err(e) if e.error_len().is_none() => &bytes[..e.valid_up_to()],
        _ => &bytes[..],
    };
    let (mut text, _) = mask_text(&String::from_utf8_lossy(valid));
    cut_at(&mut text, cap);
    text
}

/// A GraphQL request whose operation is a subscription: it opens a session, a single
/// send refuses it and runs skip it. A document `operation_type` cannot read is no
/// subscription (sent over HTTP).
pub(crate) fn is_subscription(request: &Request) -> bool {
    let Body::Graphql {
        query,
        operation_name,
        ..
    } = &request.body
    else {
        return false;
    };
    request.kind == RequestKind::Graphql
        && matches!(
            operation_type(query, operation_name.as_deref()),
            Ok(OperationType::Subscription)
        )
}

/// The `kind` arg under which runs, load tests and monitors skip `request`; `None` for
/// the HTTP, GraphQL and SOAP requests they send.
pub(crate) fn skipped_kind(request: &Request) -> Option<&'static str> {
    match request.kind {
        RequestKind::Http | RequestKind::Soap => None,
        RequestKind::Graphql => is_subscription(request).then_some(SUBSCRIPTION_KIND),
        kind => Some(kind_name(kind)),
    }
}

/// What a send may touch besides the network: the console, the user's cookie jar and
/// the scripts. The default is what every interactive send and run does.
pub(crate) struct SendScope {
    /// Sends get console entries.
    pub(crate) console: bool,
    /// `Some`: sends use this jar, never saved nor announced; `None`: the user's jar.
    pub(crate) jar: Option<Arc<CookieJar>>,
    pub(crate) scripts: ScopeScripts,
    /// `Some`: sent with this body instead of the request's, as `POST`.
    pub(crate) body: Option<Body>,
    /// `Some`: a `GET` of this URL instead of the request's, without a body.
    pub(crate) get: Option<String>,
    /// `false`: sent without the auth of the request and its parents, and without the
    /// header rows a redirect drops on another origin (typed or inherited).
    pub(crate) auth: bool,
}

/// Whether the scripts of a send run behind the trust gate or not at all.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ScopeScripts {
    Gate,
    /// No script runs and the trust gate is not asked; assertion rows still run.
    Skip,
}

impl Default for SendScope {
    fn default() -> Self {
        SendScope {
            console: true,
            jar: None,
            scripts: ScopeScripts::Gate,
            body: None,
            get: None,
            auth: true,
        }
    }
}

/// What a send of a request leaves besides its result: the values its console entry
/// hides and the history entry it is recorded as, if any.
#[derive(Default)]
pub(crate) struct Ran {
    pub(crate) secrets: Vec<String>,
    pub(crate) history_id: Option<Id>,
}

/// What [`Engine::prepare`] ends with.
pub(crate) enum Prepare {
    Ready(Box<Prepared>),
    /// The pre-request scripts were cancelled; the secret values read so far.
    Cancelled(Vec<String>),
}

/// A request ready for the transport, its console entry begun.
pub(crate) struct Prepared {
    pub(crate) request: ResolvedRequest,
    /// Send options with the cookie jar of the send.
    pub(crate) opts: SendOptions,
    pub(crate) rec: Recording,
    pub(crate) warnings: Vec<Diagnostic>,
    pub(crate) secrets: Vec<String>,
    user: UserSettings,
    dynamic: Box<dyn FnMut(DynamicVar) -> String + Send + Sync>,
    fills: SecretFills,
    /// The send files re-read after the pre-request scripts wrote variables.
    files: Option<SendFiles>,
    scripted: Option<Scripted>,
    /// What a plugin auth logged; after the pre-request script logs.
    auth_logs: Vec<ConsoleScriptLog>,
    sending: Option<Sending>,
    template: Template,
    pub(crate) jar: Option<Arc<CookieJar>>,
    /// The interpolated message of a gRPC request.
    pub(crate) grpc_message: Option<String>,
    /// The interpolated spec of an MCP request.
    pub(crate) mcp: Option<McpSpec>,
    /// The interpolated GraphQL-over-WebSocket spec (`url`, `init_payload`), for the
    /// dialect sessions.
    pub(crate) graphql_ws: Option<GraphqlWsSpec>,
    /// The interpolated Socket.IO spec (`auth`), for the dialect sessions.
    pub(crate) socketio: Option<SocketioSpec>,
    /// The interpolated request, for a registry protocol (the MQTT client id and will);
    /// the specs read above are taken out of it.
    pub(crate) spec: Request,
    /// The interpolated SOAP spec (`wsdl`).
    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "interpolated for parity with the other specs; the WSDL loader reads Resolved.soap"
        )
    )]
    pub(crate) soap: Option<SoapSpec>,
    /// A SOAP request sending its envelope: a Fault response is reported.
    envelope: bool,
}

impl Prepared {
    /// Post-response scripts would run after the response.
    pub(crate) fn has_post_scripts(&self) -> bool {
        (self.scripted.as_ref()).is_some_and(|r| !r.blocks.post.is_empty())
    }

    /// What history needs of this send, when it records one.
    pub(crate) fn take_sending(&mut self) -> Option<Sending> {
        self.sending.take()
    }

    /// A transport error naming the request as written, not its resolved values.
    pub(crate) fn hide(&self, e: HttpError) -> EngineError {
        EngineError::from(self.template.hide_values(e, &self.request))
    }
}

// One value per execution; boxing would only complicate pattern matching.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq)]
pub enum ExecutionResult {
    Completed {
        response: Response,
        sent: SentRequest,
        warnings: Vec<Diagnostic>,
        /// Tests of the request's own post-response scripts, in run order.
        tests: Vec<TestResult>,
        /// Console output of the request's own scripts (pre-request, then post-response).
        script_logs: Vec<ConsoleScriptLog>,
    },
    Cancelled,
}

/// The scripts of a send after its pre-request phase: the post-response blocks still
/// to run, the variables and working request they see, and what the pre-request
/// scripts logged and warned.
struct Scripted {
    blocks: Blocks,
    vars: ScriptVars,
    info: ScriptInfo,
    work: Working,
    logs: Vec<ConsoleScriptLog>,
    warnings: Vec<Diagnostic>,
    /// The pre-request scripts wrote non-local variables.
    wrote: bool,
}

/// The secret values read for a send.
fn fill_values(fills: &SecretFills) -> Vec<String> {
    (fills.values())
        .filter_map(|f| match f {
            SecretFill::Value(v) => Some(v.clone()),
            _ => None,
        })
        .collect()
}

/// A request ready for the transport, before the workspace-root file check.
pub(crate) struct Resolved {
    pub(crate) request: ResolvedRequest,
    warnings: Vec<Diagnostic>,
    /// The client certificate comes from the workspace (checked), not the user layer.
    workspace_cert: bool,
    name: String,
    /// Values of `.env`/`process.env` and prompt answers this send inserted.
    secrets: Vec<String>,
    template: Template,
    /// The effective auth (interpolated) and the item it comes from.
    auth: Auth,
    auth_owner: HeaderOrigin,
    /// The interpolated message of a gRPC request.
    grpc_message: Option<String>,
    /// The interpolated spec of an MCP request.
    mcp: Option<McpSpec>,
    graphql_ws: Option<GraphqlWsSpec>,
    socketio: Option<SocketioSpec>,
    pub(crate) soap: Option<SoapSpec>,
    /// The interpolated request (see [`Prepared`]).
    spec: Request,
    /// A SOAP request sending its envelope (see [`Prepared`]); it got the SOAP auto
    /// headers.
    envelope: bool,
}

/// What the errors of a send name instead of the resolved values, which may hold
/// secrets: the URL, header names and body file paths as written, before interpolation.
struct Template {
    url: String,
    /// The names of the merged headers, in wire order.
    headers: Vec<String>,
    /// The binary body path or the enabled multipart file paths, in order.
    files: Vec<String>,
    /// The key file path of the effective JWT auth.
    jwt_key: Option<String>,
}

impl Template {
    fn of(request: &Request, headers: Vec<KeyValue>, anc: &Ancestry) -> Self {
        let files = match &request.body {
            Body::Binary { path, .. } => vec![path.clone()],
            Body::Multipart { parts, .. } => (parts.iter().filter(|p| p.enabled))
                .filter_map(|p| match &p.value {
                    PartValue::File { path, .. } => Some(path.clone()),
                    PartValue::Text { .. } => None,
                })
                .collect(),
            _ => vec![],
        };
        let jwt_key = match effective_auth(anc, request).0 {
            Auth::Jwt(a) => a.key_path,
            _ => None,
        };
        Self {
            url: request.url.clone(),
            headers: headers.into_iter().map(|h| h.key).collect(),
            files,
            jwt_key,
        }
    }

    /// `e` naming the request's own URL, host, header names or body files as written
    /// instead of with their values. Errors about another host (a redirect target)
    /// stay as they are, as does a host written literally in the URL.
    fn hide_values(&self, e: HttpError, request: &ResolvedRequest) -> HttpError {
        let host = sendrook_http::request_host(request).filter(|h| !self.url.contains(h.as_str()));
        let written = authority(&self.url);
        match (e, host.as_deref()) {
            (HttpError::InvalidUrl { url, reason }, _) if url == request.url => {
                HttpError::InvalidUrl {
                    url: self.url.clone(),
                    reason,
                }
            }
            // Validation names the offending header quoted, e.g. `header name "X-a b"`.
            (HttpError::InvalidRequest { mut reason }, _) => {
                for (sent, written) in request.headers.iter().zip(&self.headers) {
                    if sent.name != *written {
                        let (sent, written) = (format!("{:?}", sent.name), format!("{written:?}"));
                        reason = reason.replace(&sent, &written);
                    }
                }
                HttpError::InvalidRequest { reason }
            }
            // A literal path holds no value: it keeps the resolved path it was read as.
            (HttpError::ReadFile { path, source }, _) => {
                let template = (body_files(&request.body).iter())
                    .position(|p| *p == path)
                    .and_then(|i| self.files.get(i))
                    .filter(|t| t.contains("{{"));
                HttpError::ReadFile {
                    path: template.map_or(path, PathBuf::from),
                    source,
                }
            }
            (HttpError::Dns { host, message }, Some(own)) if host == own => HttpError::Dns {
                host: written.to_owned(),
                message,
            },
            // Only an IP literal host is in the address; a resolved one is not a value.
            (HttpError::Connect { addr, source }, Some(own))
                if addr.rsplit_once(':').is_some_and(|(ip, _)| ip == own) =>
            {
                HttpError::Connect {
                    addr: written.to_owned(),
                    source,
                }
            }
            // e.g. "certificate not valid for name \"<host>\"".
            (HttpError::Tls(message), Some(own)) if message.contains(own) => {
                HttpError::Tls(message.replace(own, written))
            }
            (e, _) => e,
        }
    }
}

/// The authority of a URL as written, without userinfo: `{{host}}:8080` in
/// `http://{{host}}:8080/x`, `{{base}}` in `{{base}}/x`.
fn authority(url: &str) -> &str {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    let rest = &rest[..rest.find(['/', '?', '#']).unwrap_or(rest.len())];
    rest.rsplit_once('@').map_or(rest, |(_, host)| host)
}

/// The binary body file or the multipart file paths, in order.
fn body_files(body: &ResolvedBody) -> Vec<&Path> {
    match body {
        ResolvedBody::Binary(path) => vec![path],
        ResolvedBody::Multipart(parts) => (parts.iter())
            .filter_map(|p| match &p.value {
                ResolvedPartValue::File { path, .. } => Some(path.as_path()),
                ResolvedPartValue::Text(_) => None,
            })
            .collect(),
        _ => vec![],
    }
}

impl Engine {
    pub async fn execute(
        &self,
        id: Id,
        ctx: SendContext,
        cancel: CancellationToken,
    ) -> Result<ExecutionResult, EngineError> {
        self.run(id, ctx, cancel, None, &mut Ran::default()).await
    }

    /// [`Engine::run_scoped`] with the default scope.
    pub(crate) async fn run(
        &self,
        id: Id,
        ctx: SendContext,
        cancel: CancellationToken,
        tab: Option<&str>,
        ran: &mut Ran,
    ) -> Result<ExecutionResult, EngineError> {
        let scope = SendScope::default();
        self.run_scoped(id, ctx, cancel, tab, &scope, ran).await
    }

    /// Sends `id` and its dependencies on `jar` alone, without console entries nor
    /// scripts (assertion rows still run); with the secret values the send of `id` read.
    pub async fn send_isolated(
        &self,
        id: Id,
        ctx: &SendContext,
        cancel: CancellationToken,
        jar: Arc<CookieJar>,
    ) -> (Result<ExecutionResult, EngineError>, Vec<String>) {
        let scope = SendScope {
            console: false,
            jar: Some(jar),
            scripts: ScopeScripts::Skip,
            ..SendScope::default()
        };
        let mut ran = Ran::default();
        let result = self
            .run_scoped(id, ctx.clone(), cancel, None, &scope, &mut ran)
            .await;
        (result, ran.secrets)
    }

    /// The one execution path (`execute`, `send_for_tab`, runs, load tests): sends the
    /// dependencies the `response(…)` refs of `id` ask for (each once, same context and
    /// scope, child cancel token), then `id` itself, recording each send in the console
    /// when `scope` keeps one (`id` attributed to `tab` when given). `ran` gets what the
    /// send of `id` leaves (see [`Ran`]).
    pub(crate) async fn run_scoped(
        &self,
        id: Id,
        ctx: SendContext,
        cancel: CancellationToken,
        tab: Option<&str>,
        scope: &SendScope,
        ran: &mut Ran,
    ) -> Result<ExecutionResult, EngineError> {
        let files = self.send_files().await?;
        let (plan, gate, pre_scripted) = {
            let s = self.session().await?;
            let request = current(&s, id)?.request;
            let kind = request.kind;
            if !kind.capabilities().one_shot_send {
                return Err(EngineError::SendKindUnsupported { kind });
            }
            if is_subscription(&request) {
                return Err(EngineError::SendSubscriptionUnsupported);
            }
            let plan = chain::plan(&s, id, &ctx, &files)?;
            if !plan.prompts.is_empty() {
                return Err(EngineError::PromptRequired(plan.prompts));
            }
            // Before any network: the scripts of every request the chain sends.
            let (mut blocks, mut scripted) = (0, Vec::new());
            for node in plan.sends.iter().map(|(d, _)| *d).chain([id]) {
                let anc = ancestry_of(&s, node).ok_or(EngineError::NotFound(node))?;
                let of = Blocks::of(&anc, &current(&s, node)?.request);
                blocks += of.count();
                if !of.pre.is_empty() {
                    scripted.push(node);
                }
            }
            let gate = match scope.scripts {
                ScopeScripts::Gate => self.gate(&s, blocks, ctx.untrusted_scripts)?,
                ScopeScripts::Skip => ScriptGate::None,
            };
            if !matches!(gate, ScriptGate::Run) {
                scripted.clear();
            }
            (plan, gate, scripted)
        };
        // Only the request itself reports the skipped scripts.
        let dep_gate = match gate {
            ScriptGate::Skip { .. } => ScriptGate::Skip { count: 0 },
            other => other,
        };
        let mut parsed = Parsed::default();
        if ctx.strict && !plan.sends.is_empty() {
            // Strict: warnings known before any network fail the whole send. A request
            // whose pre-request scripts run is checked after them, when it is sent.
            let mut none = |_: DynamicVar| String::new();
            let nodes = plan.sends.iter().map(|(d, _)| *d).chain([id]);
            for node in nodes.filter(|n| !pre_scripted.contains(n)) {
                let fills = self.secret_fills(node, &ctx, &files, false).await?;
                let mut s = self.session().await?;
                let values = plan.values(node, &mut s.chain, &plan.sends, &mut parsed);
                interpolate(
                    &s,
                    node,
                    &ctx,
                    &files,
                    Some(&mut none),
                    &values,
                    &fills,
                    None,
                )?;
            }
        }
        for (dep, reference) in &plan.sends {
            if cancel.is_cancelled() {
                return Ok(ExecutionResult::Cancelled);
            }
            let child = cancel.child_token();
            let sent = self.send_one(
                *dep,
                &ctx,
                &files,
                child,
                None,
                &plan,
                &mut parsed,
                dep_gate,
                scope,
            );
            match sent.await {
                Ok((ExecutionResult::Completed { response, .. }, _)) => {
                    self.discard(response).await
                }
                Ok((ExecutionResult::Cancelled, _)) => return Ok(ExecutionResult::Cancelled),
                Err(
                    e @ (EngineError::Strict { .. }
                    | EngineError::PromptRequired(_)
                    | EngineError::Secret(SecretError::Locked)
                    | EngineError::Script { .. }
                    | EngineError::TrustRequired { .. }),
                ) => {
                    return Err(e);
                }
                Err(e) => {
                    return Err(EngineError::ChainFailed {
                        reference: reference.clone(),
                        code: e.code().to_owned(),
                    });
                }
            }
        }
        let sent = self.send_one(
            id,
            &ctx,
            &files,
            cancel,
            tab,
            &plan,
            &mut parsed,
            gate,
            scope,
        );
        let (result, left) = sent.await?;
        *ran = left;
        Ok(result)
    }

    /// The steps of a send before the transport (trust gate → secrets → pre-request
    /// scripts → resolve → workspace-root check → auth → console entry → send options
    /// and cookie jar), shared by [`Engine::send_one`] and live sessions. A websocket or
    /// SSE request resolves as `GET` without a body; the file keeps its method and body.
    #[allow(clippy::too_many_arguments)]
    pub(crate) async fn prepare(
        &self,
        id: Id,
        ctx: &SendContext,
        files: &SendFiles,
        cancel: &CancellationToken,
        tab: Option<&str>,
        plan: &Plan,
        parsed: &mut Parsed,
        gate: ScriptGate,
        scope: &SendScope,
    ) -> Result<Prepare, EngineError> {
        let user = self.user_settings();
        let mut dynamic = self.dynamic_source();
        let blocks = match gate {
            ScriptGate::Run => {
                let s = self.session().await?;
                let anc = ancestry_of(&s, id).ok_or(EngineError::NotFound(id))?;
                let request = current(&s, id)?.request;
                Some((Blocks::of(&anc, &request), request)).filter(|(b, _)| !b.is_empty())
            }
            ScriptGate::None | ScriptGate::Skip { .. } => None,
        };
        // Scripts may read any secret of their scopes.
        let mut fills = self.secret_fills(id, ctx, files, blocks.is_some()).await?;
        let mut scripted = match blocks {
            Some((blocks, request)) => {
                let pre = self
                    .pre_request(id, ctx, files, &fills, tab, blocks, request, cancel)
                    .await?;
                match pre {
                    Some(scripted) => Some(scripted),
                    None => return Ok(Prepare::Cancelled(fill_values(&fills))),
                }
            }
            None => None,
        };
        // The pre-request scripts wrote variables: the send sees the new values.
        let refreshed = match scripted.as_mut().filter(|r| r.wrote) {
            Some(r) => {
                let refreshed = self.send_files().await?;
                fills = self.secret_fills(id, ctx, &refreshed, true).await?;
                let s = self.session().await?;
                r.vars = script_vars(&s, id, ctx, &refreshed, &fills)?;
                Some(refreshed)
            }
            None => None,
        };
        let files = refreshed.as_ref().unwrap_or(files);
        // Template functions run in their plugins before the send resolves, outside
        // the session lock.
        let (scoped, calls) = {
            let s = self.session().await?;
            let scoped = scoped_work(&s, id, scripted.as_ref().map(|r| &r.work), scope)?;
            let work = scoped.as_ref().or(scripted.as_ref().map(|r| &r.work));
            let calls = function_calls(&s, id, ctx, files, &fills, work)?;
            (scoped, calls)
        };
        let known = fill_values(&fills);
        let computed = plugins::functions::compute(self, id, ctx, calls, &known, cancel).await;
        let mut computed = match computed {
            Ok(computed) => computed,
            Err(EngineError::PluginCancelled { .. }) => {
                return Ok(Prepare::Cancelled(fill_values(&fills)));
            }
            Err(e) => return Err(e),
        };
        let (resolved, root, origin, recording) = {
            let mut s = self.session().await?;
            let values = plan.values(id, &mut s.chain, &[], parsed);
            let dynamic: Option<Dynamic> = Some(&mut *dynamic);
            let work = scoped.as_ref().or(scripted.as_ref().map(|r| &r.work));
            let mut function = |name: &str| computed.next(name);
            let resolved = resolve(
                self,
                &s,
                id,
                &user,
                ctx,
                files,
                dynamic,
                &values,
                &fills,
                false,
                work,
                Some(&mut function),
            )?;
            let origin = Origin {
                workspace_id: s.workspace.id,
                workspace_name: s.workspace.name.clone(),
                request_id: id,
                request_name: resolved.name.clone(),
                tab_id: tab.map(str::to_owned),
            };
            // Only sends from a tab go to history: not dependencies, not the CLI.
            let recording = match tab.and_then(|_| self.shared.history_state()) {
                Some(state) => {
                    let environment = (plan.env)
                        .and_then(|e| s.workspace.environments.iter().find(|v| v.id == e))
                        .map(|v| (v.id, v.name.clone()));
                    let parent = parent_of(&s, id);
                    Some((state, current(&s, id)?.request, environment, parent))
                }
                None => None,
            };
            (resolved, s.root.clone(), origin, recording)
        };
        let Resolved {
            mut request,
            mut warnings,
            workspace_cert,
            mut secrets,
            mut template,
            auth,
            auth_owner,
            grpc_message,
            mcp,
            graphql_ws,
            socketio,
            spec,
            soap,
            envelope,
            ..
        } = resolved;
        if !scope.auth {
            // Positions stay paired with the written header names of the template.
            let kept: Vec<bool> = (request.headers.iter())
                .map(sendrook_http::cross_origin_kept)
                .collect();
            let mut flags = kept.iter();
            request.headers.retain(|_| flags.next() == Some(&true));
            let mut flags = kept.iter();
            template.headers.retain(|_| flags.next() != Some(&false));
        }
        // A stdio server is named by its command line (secrets masked like any URL).
        if let Some(McpTransport::Stdio { command, .. }) = mcp.as_ref().map(|m| &m.transport) {
            request.url = format!("stdio:{command}");
        }
        if let Some(r) = &scripted {
            warnings.extend(r.warnings.iter().cloned());
        }
        warnings.append(&mut computed.warnings);
        secrets.append(&mut computed.secrets);
        if let ScriptGate::Skip { count } = gate
            && count > 0
        {
            warnings.push(scripts::skipped(count));
        }
        let allow = user.allow_outside_workspace;
        let (workspace_id, request_name) = (origin.workspace_id, origin.request_name.clone());
        let console = &self.shared.console;
        let keep = scope.console;
        let begin = move |request: &ResolvedRequest, warnings, secrets: &[String]| {
            let headers = (request.headers.iter())
                .map(|h| (h.name.clone(), h.value.clone()))
                .collect::<Vec<_>>();
            let url = full_url(request);
            match keep {
                true => console.begin(origin, &request.method, &url, &headers, warnings, secrets),
                false => console.unrecorded(&url, &headers, warnings, secrets),
            }
        };
        // Before the auth: an OAuth2 token request presents the same client certificate.
        let (mut request, template, checked) = self
            .blocking(move || {
                let files = match allow {
                    true => Ok(()),
                    false => check_files(&mut request, &root, &template.files),
                };
                let checked = files
                    .and_then(|()| check_cert(&mut request.settings, &root, workspace_cert, allow));
                (request, template, checked)
            })
            .await?;
        if let Err(e) = checked {
            // Exactly one console entry per send, even when it stops before the auth.
            console.finish(begin(&request, warnings, &secrets), Finish::Failed(&e));
            return Err(e);
        }
        let jwt_key = template.jwt_key.as_deref();
        let applied = apply_auth(
            self,
            id,
            &mut request,
            auth,
            auth_owner,
            jwt_key,
            ctx,
            &secrets,
            keep,
            cancel,
        )
        .await;
        let applied = match applied {
            Ok(applied) => applied,
            // A plugin auth cancelled with the send: the send is cancelled, not failed.
            Err(EngineError::PluginCancelled { .. }) => {
                console.finish(begin(&request, warnings, &secrets), Finish::Cancelled);
                return Ok(Prepare::Cancelled(secrets));
            }
            Err(e) => return Err(e),
        };
        secrets.extend(applied.secrets);
        warnings.extend(applied.warnings);
        let mut auth_logs = computed.logs;
        auth_logs.extend(applied.script_logs);
        let rec = begin(&request, warnings.clone(), &secrets);
        // The pre-request output again, with what the console learned of this send.
        scrub_warnings(&mut warnings, rec.secrets());
        if let Some(r) = &mut scripted {
            for log in &mut r.logs {
                rec.secrets().scrub_in_place(&mut log.text);
            }
            console.scripts(rec.id(), &r.logs);
        }
        for log in &mut auth_logs {
            rec.secrets().scrub_in_place(&mut log.text);
        }
        console.scripts(rec.id(), &auth_logs);
        let sending = recording.map(|(state, mut template, environment, parent_id)| {
            // Which plugin fields are secret only its manifest knows: masked by value.
            if let Auth::Plugin(a) = &mut template.auth {
                for value in a.fields.values_mut() {
                    rec.secrets().scrub_in_place(value);
                }
            }
            Sending {
                state,
                workspace_id,
                request_id: id,
                request_name,
                environment,
                parent_id,
                template,
                limits: user.history.clone(),
                entry_id: self.shared.ids.next(),
                method: request.method.clone(),
                url: full_url(&request),
                body: request.body.clone(),
            }
        });
        let mut opts = match network::send_options(self, &user).await {
            Ok(opts) => opts,
            Err(e) => {
                console.finish(rec, Finish::Failed(&e));
                return Err(e);
            }
        };
        let jar = match &scope.jar {
            Some(own) => Some(Arc::clone(own)),
            None => cookies::jar(self).await,
        };
        opts.cookies = jar.clone();
        Ok(Prepare::Ready(Box::new(Prepared {
            request,
            opts,
            rec,
            warnings,
            secrets,
            user,
            dynamic,
            fills,
            files: refreshed,
            scripted,
            auth_logs,
            sending,
            template,
            jar,
            grpc_message,
            mcp,
            graphql_ws,
            socketio,
            spec,
            soap,
            envelope,
        })))
    }

    /// One send of `id` with the chained values of `plan`; caches its response.
    /// Also returns what the send leaves (see [`Ran`]).
    #[allow(clippy::too_many_arguments)]
    async fn send_one(
        &self,
        id: Id,
        ctx: &SendContext,
        files: &SendFiles,
        cancel: CancellationToken,
        tab: Option<&str>,
        plan: &Plan,
        parsed: &mut Parsed,
        gate: ScriptGate,
        scope: &SendScope,
    ) -> Result<(ExecutionResult, Ran), EngineError> {
        let limits = self.shared.options.script_limits;
        let script_cancel = cancel.clone();
        // Boxed: inline, this ~30 KB future is copied into every frame up the send
        // chain, which overflows a debug thread's 2 MiB stack.
        let prepared =
            Box::pin(self.prepare(id, ctx, files, &cancel, tab, plan, parsed, gate, scope)).await?;
        let Prepared {
            request,
            opts,
            rec,
            mut warnings,
            secrets,
            user,
            mut dynamic,
            fills,
            files: refreshed,
            mut scripted,
            auth_logs,
            sending,
            template,
            jar,
            envelope,
            ..
        } = match prepared {
            Prepare::Ready(p) => *p,
            Prepare::Cancelled(secrets) => {
                let ran = Ran {
                    secrets,
                    history_id: None,
                };
                return Ok((ExecutionResult::Cancelled, ran));
            }
        };
        let files = refreshed.as_ref().unwrap_or(files);
        let console = &self.shared.console;
        let result = async {
            let task = self.handle.spawn(async move {
                let out = sendrook_http::send(&request, &opts, cancel).await;
                out.map_err(|e| template.hide_values(e, &request))
            });
            let out = task.await;
            if scope.jar.is_none() {
                cookies::after_send(self, jar.as_ref()).await;
            }
            out.map_err(|e| EngineError::Internal(e.to_string()))
        }
        .await;
        match result {
            Err(e) => {
                console.finish(rec, Finish::Failed(&e));
                Err(e)
            }
            Ok(Err(e)) => {
                // An unreadable body file stops the send before anything is on the wire.
                let on_wire = !matches!(e, HttpError::ReadFile { .. });
                let e = EngineError::from(e);
                let ended = sending.filter(|_| on_wire).map(|s| (s, Seen::of(&rec)));
                console.finish(rec, Finish::Failed(&e));
                if let Some((s, seen)) = ended {
                    let error_code = e.code().to_owned();
                    s.record(&self.handle, seen, warnings, Ended::Failed { error_code });
                }
                Err(e)
            }
            Ok(Ok(Outcome::Cancelled)) => {
                console.finish(rec, Finish::Cancelled);
                let ran = Ran {
                    secrets,
                    history_id: None,
                };
                Ok((ExecutionResult::Cancelled, ran))
            }
            Ok(Ok(Outcome::Completed { response, sent })) => {
                let want = rec.prefix_len();
                let keep = sending.as_ref().map_or(0, |s| s.body_bytes(rec.secrets()));
                let read_len = want.max(keep);
                let read;
                let prefix: &[u8] = match &response.body {
                    ResponseBody::Memory(bytes) => &bytes[..bytes.len().min(read_len as usize)],
                    ResponseBody::File(path) => {
                        let path = path.clone();
                        read = self
                            .blocking(move || {
                                let mut out = Vec::new();
                                File::open(path)?.take(read_len).read_to_end(&mut out)?;
                                Ok::<_, io::Error>(out)
                            })
                            .await
                            .ok()
                            .and_then(Result::ok)
                            .unwrap_or_default();
                        &read
                    }
                };
                let ended = sending.map(|s| {
                    let body = prefix[..prefix.len().min(keep as usize)].to_vec();
                    (s, Seen::of(&rec), body)
                });
                let (entry_id, mut known) = (rec.id(), rec.secrets().clone());
                console.finish(
                    rec,
                    Finish::Completed {
                        sent: &sent,
                        response: &response,
                        prefix: &prefix[..prefix.len().min(want as usize)],
                    },
                );
                let body = self.chain_body(&response.body).await;
                let head = body.clone();
                let locals = scripted.as_ref().map(|r| r.work.local.clone());
                if let Ok(mut s) = self.session().await {
                    let key = (id, plan.env);
                    (s.chain).insert(key, response.status, response.headers.clone(), body);
                }
                let mut tests = Vec::new();
                let mut script_logs = (scripted.as_mut())
                    .map(|r| std::mem::take(&mut r.logs))
                    .unwrap_or_default();
                script_logs.extend(auth_logs);
                if let Some(r) = scripted
                    && !r.blocks.post.is_empty()
                {
                    let head = match &head {
                        Some(head) => head.to_vec(),
                        None => self.read_head(&response.body, chain::BODY_LIMIT).await,
                    };
                    let mut vars = r.vars;
                    vars.local = r.work.local;
                    let location = (r.blocks.post.last())
                        .map(|b| b.owner.clone())
                        .unwrap_or_default();
                    let job = ScriptJob {
                        phase: Phase::Test,
                        scripts: r.blocks.post,
                        request: script_request(&r.work.request),
                        response: Some(script_response(&response, head)),
                        vars,
                        info: r.info,
                    };
                    let mut out = self.run_job(job, id, ctx, &script_cancel).await;
                    // Without the session, which rows are secret is unknown: every
                    // written value is masked.
                    let written = (self.secret_writes(id, ctx, files, &out.writes).await)
                        .unwrap_or_else(|_| {
                            (out.writes.iter())
                                .filter(|w| w.scope != VarScope::Local)
                                .filter_map(|w| w.value.clone())
                                .collect()
                        });
                    written.iter().for_each(|v| known.add_value(v));
                    scripts::redact(&mut out, &known);
                    console.scripts(entry_id, &out.logs);
                    let error = out.error.as_ref().map(|e| scripts::warning(e, &limits));
                    let written = self.apply_writes(id, ctx, &out.writes, &location).await;
                    let written =
                        written.unwrap_or_else(|e| Some(Diagnostic::new(e.code(), e.to_string())));
                    for w in out.warnings.into_iter().chain(error).chain(written) {
                        console.warn(entry_id, w.clone());
                        warnings.push(w);
                    }
                    tests = out.tests;
                    script_logs.extend(out.logs);
                }
                // A dependency's rows do not run: only the request asked for is checked.
                if !plan.sends.iter().any(|(d, _)| *d == id) {
                    let (mut rows, secrets) = self
                        .assertion_tests(
                            id,
                            ctx,
                            files,
                            &fills,
                            (plan, parsed),
                            &mut *dynamic,
                            locals,
                            &response,
                            head.as_deref(),
                        )
                        .await;
                    if !rows.is_empty() {
                        secrets.iter().for_each(|v| known.add_value(v));
                        console_redact::learn_headers(&response.headers, &mut known);
                        // The HTTP layer adds headers (a jar `Cookie`) after `known` was
                        // taken, and a row may echo them back from the response.
                        let sent_pairs: Vec<_> = (sent.headers.iter())
                            .map(|h| (h.name.clone(), h.value.clone()))
                            .collect();
                        console_redact::learn_headers(&sent_pairs, &mut known);
                        rows.iter_mut()
                            .for_each(|t| assertions::mask_test(t, &known));
                        tests.extend(rows);
                    }
                }
                if !user.http.decompress
                    && let Some(coding) = undecoded_coding(&response)
                {
                    warnings.push(
                        Diagnostic::new(
                            "response.not_decompressed",
                            format!("the {coding} body was kept compressed, as received"),
                        )
                        .arg("encoding", coding),
                    );
                }
                if envelope
                    && let Some(fault) = head.as_deref().and_then(|b| soap_fault(&response, b))
                {
                    warnings.push(fault);
                }
                let history_id = ended.as_ref().map(|(s, ..)| s.entry_id);
                if let Some((s, seen, body)) = ended {
                    let ended = Ended::Completed {
                        sent: sent.clone(),
                        status: response.status,
                        reason: response.reason.clone(),
                        version: response.version,
                        headers: response.headers.clone(),
                        size: response.size.clone(),
                        timing: response.timing.clone(),
                        body,
                        tests: tests.clone(),
                        script_logs: script_logs.clone(),
                    };
                    s.record(&self.handle, seen, warnings.clone(), ended);
                }
                let completed = ExecutionResult::Completed {
                    response,
                    sent,
                    warnings,
                    tests,
                    script_logs,
                };
                let ran = Ran {
                    secrets,
                    history_id,
                };
                Ok((completed, ran))
            }
        }
    }

    /// The results of the assertion rows of `id` (its draft if any) against `response`,
    /// whose body is `head` (`None` past the body limit), with the secret values their
    /// Expected took. Each Expected is interpolated the way the send was (`plan`'s
    /// chained values, the pre-request `locals`); one that does not interpolate is
    /// compared as written.
    #[allow(clippy::too_many_arguments)]
    async fn assertion_tests(
        &self,
        id: Id,
        ctx: &SendContext,
        files: &SendFiles,
        fills: &SecretFills,
        (plan, parsed): (&Plan, &mut Parsed),
        dynamic: &mut (dyn FnMut(DynamicVar) -> String + Send),
        locals: Option<Variables>,
        response: &Response,
        head: Option<&[u8]>,
    ) -> (Vec<TestResult>, Vec<String>) {
        let Ok(mut s) = self.session().await else {
            return Default::default();
        };
        let Ok(request) = current(&s, id).map(|c| c.request) else {
            return Default::default();
        };
        let Some(anc) =
            ancestry_of(&s, id).filter(|_| request.assertions.iter().any(|a| a.enabled))
        else {
            return Default::default();
        };
        let root = s.root.clone();
        let owner = assertions::owner(&anc, &request.name);
        let values = plan.values(id, &mut s.chain, &[], parsed);
        let work = Working {
            request: assertions::probe(&request),
            local: locals.unwrap_or_default(),
        };
        // Rows never fail the send: no strict check, no prompt.
        let quiet = SendContext {
            strict: false,
            ..ctx.clone()
        };
        let probed = interpolate(
            &s,
            id,
            &quiet,
            files,
            Some(dynamic),
            &values,
            fills,
            Some(&work),
        );
        drop(s);
        let (probe, secrets) = match probed {
            Ok(i) => (Some(i.request), i.secrets),
            Err(_) => (None, Vec::new()),
        };
        let expected = |i: usize| {
            (probe.as_ref())
                .and_then(|p| assertions::probed(p, i))
                .unwrap_or(&request.assertions[i].expected)
                .to_owned()
        };
        let files =
            (self.file_rows(&root, &request.assertions, &request.method, response, head)).await;
        let tests =
            assertions::evaluate(&request.assertions, expected, response, head, &owner, files);
        (tests, secrets)
    }

    /// Sends `spec` of a `pm.sendRequest` in the scripts of a send of `id`, the way a
    /// send goes (variables, settings of its containers, cookie jar, proxy, TLS) with
    /// its own console entry, but no auth, no inherited headers, no scripts and no
    /// history; stops with `cancel`. Failures are what the callback gets as `err`.
    pub(crate) async fn script_send(
        &self,
        id: Id,
        ctx: &SendContext,
        spec: SendRequestSpec,
        cancel: &CancellationToken,
    ) -> Result<ScriptResponse, ErrorInfo> {
        let info = |e: EngineError| ErrorInfo {
            code: e.code().into(),
            message: e.to_string(),
            detail: e.args(),
        };
        let user = self.user_settings();
        let ctx = SendContext {
            strict: false,
            ..ctx.clone()
        };
        let files = self.send_files().await.map_err(info)?;
        // The script could put any secret of the scopes into the request.
        let fills = self
            .secret_fills(id, &ctx, &files, true)
            .await
            .map_err(info)?;
        let (resolved, root, origin) = {
            let s = self.session().await.map_err(info)?;
            let mut request = current(&s, id).map_err(info)?.request;
            request.url.clear();
            request.params.clear();
            request.path_params.clear();
            request.headers.clear();
            request.disabled_auto_headers.clear();
            request.body = Body::None;
            request.auth = Auth::None;
            request.settings = RequestSettings::default();
            request.scripts = Scripts::default();
            let before = script_request(&request);
            let after = ScriptRequest {
                url: spec.url,
                method: spec.method,
                headers: spec.headers,
                body_raw: spec.body_raw,
            };
            scripts::apply_request(&mut request, &before, after);
            let work = Working {
                request,
                local: Default::default(),
            };
            let mut dynamic = self.dynamic_source();
            let dynamic: Option<Dynamic> = Some(&mut *dynamic);
            let resolved = resolve(
                self,
                &s,
                id,
                &user,
                &ctx,
                &files,
                dynamic,
                &BTreeMap::new(),
                &fills,
                false,
                Some(&work),
                None,
            )
            .map_err(info)?;
            let origin = Origin {
                workspace_id: s.workspace.id,
                workspace_name: s.workspace.name.clone(),
                request_id: id,
                request_name: resolved.name.clone(),
                tab_id: None,
            };
            (resolved, s.root.clone(), origin)
        };
        let Resolved {
            mut request,
            warnings,
            workspace_cert,
            secrets,
            ..
        } = resolved;
        request.headers.retain(|h| {
            !matches!(
                h.origin.kind,
                HeaderOriginKind::Collection | HeaderOriginKind::Folder
            )
        });
        let allow = user.allow_outside_workspace;
        let (request, checked) = self
            .blocking(move || {
                let checked = check_cert(&mut request.settings, &root, workspace_cert, allow);
                (request, checked)
            })
            .await
            .map_err(info)?;
        let console = &self.shared.console;
        let headers = (request.headers.iter())
            .map(|h| (h.name.clone(), h.value.clone()))
            .collect::<Vec<_>>();
        let url = full_url(&request);
        let rec = console.begin(origin, &request.method, &url, &headers, warnings, &secrets);
        if let Err(e) = checked {
            console.finish(rec, Finish::Failed(&e));
            return Err(info(e));
        }
        let result = async {
            let mut opts = network::send_options(self, &user).await?;
            let jar = cookies::jar(self).await;
            opts.cookies = jar.clone();
            let cancel = cancel.child_token();
            let task = self
                .handle
                .spawn(async move { sendrook_http::send(&request, &opts, cancel).await });
            let out = task.await;
            cookies::after_send(self, jar.as_ref()).await;
            out.map_err(|e| EngineError::Internal(e.to_string()))
        }
        .await;
        match result {
            Err(e) => {
                console.finish(rec, Finish::Failed(&e));
                Err(info(e))
            }
            Ok(Err(e)) => {
                let refused = matches!(&e, HttpError::Connect { source, .. }
                    if source.kind() == io::ErrorKind::ConnectionRefused);
                let e = EngineError::from(e);
                console.finish(rec, Finish::Failed(&e));
                let mut error = info(e);
                if refused {
                    error.code = "http.connect_refused".into();
                }
                Err(error)
            }
            Ok(Ok(Outcome::Cancelled)) => {
                console.finish(rec, Finish::Cancelled);
                Err(ErrorInfo {
                    code: "script.cancelled".into(),
                    message: "the send was cancelled".into(),
                    detail: Default::default(),
                })
            }
            Ok(Ok(Outcome::Completed { response, sent })) => {
                let body = self.read_head(&response.body, chain::BODY_LIMIT).await;
                let want = (rec.prefix_len() as usize).min(body.len());
                console.finish(
                    rec,
                    Finish::Completed {
                        sent: &sent,
                        response: &response,
                        prefix: &body[..want],
                    },
                );
                let out = script_response(&response, body);
                self.discard(response).await;
                Ok(out)
            }
        }
    }

    /// The first `limit` bytes of `body` (none when its file does not read).
    async fn read_head(&self, body: &ResponseBody, limit: usize) -> Vec<u8> {
        match body {
            ResponseBody::Memory(bytes) => bytes[..bytes.len().min(limit)].to_vec(),
            ResponseBody::File(path) => {
                let path = path.clone();
                self.blocking(move || {
                    let mut out = Vec::new();
                    File::open(path)?.take(limit as u64).read_to_end(&mut out)?;
                    Ok::<_, io::Error>(out)
                })
                .await
                .ok()
                .and_then(Result::ok)
                .unwrap_or_default()
            }
        }
    }

    /// Runs the pre-request `blocks` of `id` on the working copy `request`. A script
    /// error fails the send with a `Failed` console entry (nothing is sent); `None` =
    /// cancelled while the scripts ran.
    #[allow(clippy::too_many_arguments)]
    async fn pre_request(
        &self,
        id: Id,
        ctx: &SendContext,
        files: &SendFiles,
        fills: &SecretFills,
        tab: Option<&str>,
        blocks: Blocks,
        request: Request,
        cancel: &CancellationToken,
    ) -> Result<Option<Scripted>, EngineError> {
        let limits = self.shared.options.script_limits;
        // What the console entry of the send masks, the way `interpolate` does.
        let mut values = fill_values(fills);
        values.extend(ctx.prompt_answers.values().cloned());
        let (vars, origin) = {
            let s = self.session().await?;
            let origin = Origin {
                workspace_id: s.workspace.id,
                workspace_name: s.workspace.name.clone(),
                request_id: id,
                request_name: request.name.clone(),
                tab_id: tab.map(str::to_owned),
            };
            (script_vars(&s, id, ctx, files, fills)?, origin)
        };
        let info = ScriptInfo {
            request_name: request.name.clone(),
            request_id: id.to_string(),
            iteration: ctx.iteration.map_or(0, |i| i.index),
            iteration_count: ctx.iteration.map_or(1, |i| i.count),
        };
        let mut work = Working {
            request,
            local: Default::default(),
        };
        if blocks.pre.is_empty() {
            return Ok(Some(Scripted {
                blocks,
                vars,
                info,
                work,
                logs: Vec::new(),
                warnings: Vec::new(),
                wrote: false,
            }));
        }
        let before = script_request(&work.request);
        let job = ScriptJob {
            phase: Phase::PreRequest,
            scripts: blocks.pre.clone(),
            request: before.clone(),
            response: None,
            vars: vars.clone(),
            info: info.clone(),
        };
        let mut out = self.run_job(job, id, ctx, cancel).await;
        values.extend(self.secret_writes(id, ctx, files, &out.writes).await?);
        scripts::redact(&mut out, &Secrets::of(&values));
        if let Some(error) = out.error {
            let console = &self.shared.console;
            let r = &work.request;
            let url = url::compose_url(&r.url, &r.params);
            let rec = console.begin(origin, &r.method, &url, &[], out.warnings, &values);
            console.scripts(rec.id(), &out.logs);
            if cancel.is_cancelled() {
                console.finish(rec, Finish::Cancelled);
                return Ok(None);
            }
            let e = EngineError::Script {
                error,
                phase: Phase::PreRequest,
                limits,
            };
            console.finish(rec, Finish::Failed(&e));
            return Err(e);
        }
        if let Some(after) = out.request {
            scripts::apply_request(&mut work.request, &before, after);
        }
        scripts::apply_locals(&mut work.local, &out.writes);
        let location = (blocks.pre.last())
            .map(|b| b.owner.clone())
            .unwrap_or_default();
        let mut warnings = out.warnings;
        warnings.extend(self.apply_writes(id, ctx, &out.writes, &location).await?);
        Ok(Some(Scripted {
            blocks,
            vars,
            info,
            work,
            logs: out.logs,
            warnings,
            wrote: out.writes.iter().any(|w| w.scope != VarScope::Local),
        }))
    }

    /// A copy of `body` for the chain cache; `None` past [`chain::BODY_LIMIT`].
    async fn chain_body(&self, body: &ResponseBody) -> Option<Arc<[u8]>> {
        let limit = chain::BODY_LIMIT;
        let bytes = match body {
            ResponseBody::Memory(bytes) if bytes.len() <= limit => return Some(bytes[..].into()),
            ResponseBody::Memory(_) => return None,
            ResponseBody::File(path) => {
                let path = path.clone();
                self.blocking(move || {
                    let mut out = Vec::new();
                    File::open(path)?
                        .take(limit as u64 + 1)
                        .read_to_end(&mut out)?;
                    Ok::<_, io::Error>(out)
                })
                .await
                .ok()?
                .ok()?
            }
        };
        (bytes.len() <= limit).then(|| bytes.into())
    }

    /// Deletes the body files of a response nobody keeps (a dependency's, a run item's,
    /// one already copied into a JSON result): nobody else owns them.
    pub async fn discard(&self, response: Response) {
        let files: Vec<PathBuf> = [Some(response.body), response.wire_body]
            .into_iter()
            .flatten()
            .filter_map(|b| match b {
                ResponseBody::File(path) => Some(path),
                ResponseBody::Memory(_) => None,
            })
            .collect();
        if !files.is_empty() {
            let _ = (self.blocking(move || {
                for path in files {
                    let _ = std::fs::remove_file(path);
                }
            }))
            .await;
        }
    }

    /// Sends request `id` like [`Engine::send_json`] and returns what may leave the
    /// machine: URL and response headers redacted, a text body masked with the secrets
    /// of this send and the secret shapes, cut to `body_cap` bytes; a binary body is left
    /// out. A cancelled send is `cancelled: true`; a failed one is the error.
    pub async fn send_json_masked(
        &self,
        id: Id,
        ctx: SendContext,
        cancel: CancellationToken,
        body_cap: usize,
    ) -> Result<MaskedSend, EngineError> {
        let mut ran = Ran::default();
        let (response, sent) = match self.run(id, ctx, cancel, None, &mut ran).await? {
            ExecutionResult::Cancelled => return Ok(MaskedSend::cancelled()),
            ExecutionResult::Completed { response, sent, .. } => (response, sent),
        };
        let mut secrets = Secrets::of(&ran.secrets);
        let exchange = console_redact::redact_exchange(&mut secrets, &sent, &response.headers);
        // Read past the cap by the longest secret or secret shape, so one across the cut
        // is still found whole.
        let reach = body_cap.saturating_add(secrets.longest().max(LEAK_REACH));
        let prefix = match self.body_prefix(&response, reach).await {
            Ok(prefix) => prefix,
            Err(e) => {
                self.discard(response).await;
                return Err(e);
            }
        };
        let content_type = mime_of(&response.headers);
        let text = match &content_type {
            Some(mime) => is_text_mime(mime),
            None => sniff_text(&prefix[..prefix.len().min(1024)]),
        };
        let body_size = response.size.body;
        let masked = MaskedSend {
            status: response.status,
            elapsed_ms: response.timing.total,
            url: exchange.sent.url,
            headers: (exchange.response_headers.into_iter())
                .map(|(name, value)| MaskedHeader { name, value })
                .collect(),
            body: text.then(|| masked_body_text(&prefix, &secrets, body_cap)),
            body_size,
            truncated: text && body_size > body_cap as u64,
            binary: !text,
            content_type,
            cancelled: false,
        };
        self.discard(response).await;
        Ok(masked)
    }

    /// The first `max` bytes of the body of `response`, read from its spill file if any.
    async fn body_prefix(&self, response: &Response, max: usize) -> Result<Vec<u8>, EngineError> {
        match &response.body {
            ResponseBody::Memory(bytes) => Ok(bytes[..bytes.len().min(max)].to_vec()),
            ResponseBody::File(path) => {
                let path = path.clone();
                let read = self.blocking(move || -> io::Result<Vec<u8>> {
                    let mut bytes = Vec::new();
                    File::open(path)?.take(max as u64).read_to_end(&mut bytes)?;
                    Ok(bytes)
                });
                read.await?
                    .map_err(|e| EngineError::Internal(e.to_string()))
            }
        }
    }

    /// Sync wrapper over [`Engine::execute`]; refuses to run inside an async runtime.
    pub fn execute_blocking(
        &self,
        id: Id,
        ctx: SendContext,
        cancel: CancellationToken,
    ) -> Result<ExecutionResult, EngineError> {
        if Handle::try_current().is_ok() {
            return Err(EngineError::BlockingInAsync);
        }
        self.handle.block_on(self.execute(id, ctx, cancel))
    }

    /// Headers the transport adds to request `id` (previewed: no dynamic values); a
    /// SOAP request shows its own `Content-Type` (and `SOAPAction`) rows.
    pub async fn auto_headers(&self, id: Id) -> Result<Vec<AutoHeader>, EngineError> {
        let resolved = self.preview(id, &SendContext::default()).await?;
        let req = &resolved.request;
        let mut rows = sendrook_http::auto_headers(req);
        if let (true, Some(soap)) = (resolved.envelope, &resolved.soap) {
            for (name, value) in soap.auto_headers() {
                let row = AutoHeader {
                    name: name.to_owned(),
                    value: Some(value),
                    disabled: (req.disabled_auto_headers.iter())
                        .any(|d| d.eq_ignore_ascii_case(name)),
                    overridden: (req.headers.iter()).any(|h| {
                        h.origin.kind != HeaderOriginKind::Auto && h.name.eq_ignore_ascii_case(name)
                    }),
                };
                match rows.iter_mut().find(|r| r.name.eq_ignore_ascii_case(name)) {
                    Some(r) => *r = row,
                    None => rows.push(row),
                }
            }
        }
        Ok(rows)
    }

    /// Request `id` resolved for display with the environment `ctx` selects: dynamic
    /// and unanswered prompt tokens stay literal.
    pub(crate) async fn preview(&self, id: Id, ctx: &SendContext) -> Result<Resolved, EngineError> {
        let user = self.user_settings();
        let files = self.send_files().await?;
        oauth2::warm_preview(self, id, ctx, &files).await?;
        let s = self.session().await?;
        resolve(
            self,
            &s,
            id,
            &user,
            ctx,
            &files,
            None,
            &BTreeMap::new(),
            &SecretFills::new(),
            false,
            None,
            None,
        )
    }

    /// The URL a send of `id` with `ctx` would go to, interpolated without sending and
    /// without strict checks (dynamic tokens stay literal), and the secret values it
    /// read for that.
    pub async fn preview_url(
        &self,
        id: Id,
        ctx: &SendContext,
    ) -> Result<(String, Vec<String>), EngineError> {
        let files = self.send_files().await?;
        self.preview_url_in(id, ctx, &files).await
    }

    /// [`Self::preview_url`] with the send files already read.
    pub(crate) async fn preview_url_in(
        &self,
        id: Id,
        ctx: &SendContext,
        files: &SendFiles,
    ) -> Result<(String, Vec<String>), EngineError> {
        let (resolved, secrets) = self.preview_resolved(id, ctx, files).await?;
        Ok((full_url(&resolved.request), secrets))
    }

    /// Request `id` resolved as [`Self::preview_url`] resolves it, and the secret values
    /// it read for that.
    pub(crate) async fn preview_resolved(
        &self,
        id: Id,
        ctx: &SendContext,
        files: &SendFiles,
    ) -> Result<(Resolved, Vec<String>), EngineError> {
        let user = self.user_settings();
        let fills = self.secret_fills(id, ctx, files, false).await?;
        let loose = SendContext {
            strict: false,
            ..ctx.clone()
        };
        let s = self.session().await?;
        let resolved = resolve(
            self,
            &s,
            id,
            &user,
            &loose,
            files,
            None,
            &BTreeMap::new(),
            &fills,
            false,
            None,
            None,
        )?;
        Ok((resolved, fill_values(&fills)))
    }

    /// Request `id` as written: inheritance applied, every `{{…}}` token kept as is.
    pub(crate) async fn preview_unresolved(&self, id: Id) -> Result<Resolved, EngineError> {
        let user = self.user_settings();
        let files = self.send_files().await?;
        let s = self.session().await?;
        resolve(
            self,
            &s,
            id,
            &user,
            &SendContext::default(),
            &files,
            None,
            &BTreeMap::new(),
            &SecretFills::new(),
            true,
            None,
            None,
        )
    }

    /// Replaces the draft of `id` with the parsed command, keeping its id and name.
    pub async fn import_curl(
        &self,
        id: Id,
        text: &str,
    ) -> Result<(RequestDraft, Vec<Diagnostic>), EngineError> {
        let (mut request, warnings) = sendrook_import::curl::parse_request(text)?;
        let mut s = self.session().await?;
        let before = current(&s, id)?;
        request.id = id;
        request.name = before.request.name;
        let draft = RequestDraft {
            request,
            dirty: true,
            conflict: before.conflict,
        };
        s.drafts.0.insert(id, draft.clone());
        Ok((draft, warnings))
    }

    /// `abs` relative to the workspace root (`/`-separated); outside the root only
    /// when the user allows it (then `abs` itself).
    pub async fn workspace_relative_path(&self, abs: &Path) -> Result<String, EngineError> {
        let root = self.session().await?.root.clone();
        let allow = self.user_settings().allow_outside_workspace;
        let abs = abs.to_path_buf();
        self.blocking(move || {
            let (real, rel) =
                under_root(&canonical_root(&root), &abs).map_err(|source| WorkspaceError::Io {
                    path: abs.clone(),
                    source,
                })?;
            match rel {
                Some(rel) => Ok(rel
                    .components()
                    .map(|c| c.as_os_str().to_string_lossy())
                    .collect::<Vec<_>>()
                    .join("/")),
                None if allow => Ok(path_str(&abs)),
                None => Err(EngineError::PathOutside { path: real }),
            }
        })
        .await?
    }
}

/// The content coding of `response` when its body is not empty: with decompressing
/// off, the body is still in that coding.
fn undecoded_coding(response: &Response) -> Option<String> {
    if response.size.wire == 0 {
        return None;
    }
    let (_, value) = (response.headers.iter().rev())
        .find(|(n, _)| n.eq_ignore_ascii_case("content-encoding"))?;
    let coding = value.trim().to_ascii_lowercase();
    (!coding.is_empty() && coding != "identity").then_some(coding)
}

/// The request a send of `id` resolves when `scope` or its kind changes it (from the
/// `work`ing copy if any, else its draft): the scope's body, GET URL and auth, live
/// kinds as `GET` without a body, a gRPC call or MCP message as a `POST`. `None` = as is.
fn scoped_work(
    session: &Session,
    id: Id,
    work: Option<&Working>,
    scope: &SendScope,
) -> Result<Option<Working>, EngineError> {
    let kind = current(session, id)?.request.kind;
    let live = kind.capabilities().live_session;
    let grpc = kind == RequestKind::Grpc;
    let mcp = kind == RequestKind::Mcp;
    let rescoped = scope.body.is_some() || scope.get.is_some() || !scope.auth;
    if !(rescoped || live || grpc || mcp) {
        return Ok(None);
    }
    let mut request = match work {
        Some(w) => w.request.clone(),
        None => current(session, id)?.request,
    };
    if let Some(body) = &scope.body {
        request.body = body.clone();
        request.method = "POST".into();
    }
    if let Some(url) = &scope.get {
        request.params.clear();
        request.apply(RequestEdit::Url(url.clone()));
        request.body = Body::None;
        request.method = "GET".into();
    }
    if !scope.auth {
        request.auth = Auth::None;
    }
    if live {
        request.body = Body::None;
        request.method = "GET".into();
    }
    // A call is a `POST` of the method path on the server URL.
    if grpc {
        let method = (request.grpc.as_ref()).map_or("", |g| g.method.as_str());
        request.url = format!("{}/{method}", request.url.trim_end_matches('/'));
        request.body = Body::None;
        request.method = "POST".into();
    }
    // Each JSON-RPC message is a `POST` of its own body (HTTP).
    if mcp {
        request.body = Body::None;
        request.method = "POST".into();
    }
    let local = work.map(|w| w.local.clone()).unwrap_or_default();
    Ok(Some(Working { request, local }))
}

/// Request `id` (its draft if any) interpolated (see [`interpolate`]; with `literal`
/// its tokens are kept as written), with settings merged user defaults → workspace →
/// collection → folders → request → defaults, path params filled and relative paths
/// resolved against the root. A preview (no `dynamic`) also shows the rows
/// [`preview_auth`] adds.
#[allow(clippy::too_many_arguments)]
fn resolve(
    engine: &Engine,
    session: &Session,
    id: Id,
    user: &UserSettings,
    ctx: &SendContext,
    files: &SendFiles,
    dynamic: Option<Dynamic>,
    responses: &BTreeMap<String, ChainValue>,
    fills: &SecretFills,
    literal: bool,
    work: Option<&Working>,
    functions: Option<FunctionValue>,
) -> Result<Resolved, EngineError> {
    let (saved, inherited) = located(session, id).ok_or(EngineError::NotFound(id))?;
    let anc = ancestry_of(session, id).ok_or(EngineError::NotFound(id))?;
    let template = match work {
        Some(w) => Template::of(&w.request, request_headers(&anc, &w.request).headers, &anc),
        None => Template::of(
            session.drafts.0.get(&id).map_or(saved, |d| &d.request),
            merged_headers(session, id)?.headers,
            &anc,
        ),
    };
    let previewing = dynamic.is_none();
    let Interpolated {
        mut request,
        mut origins,
        mut warnings,
        secrets,
        auth_owner,
    } = match literal {
        true => uninterpolated(session, id)?,
        false => interpolate_with(
            session, id, ctx, files, dynamic, responses, fills, work, functions,
        )?,
    };
    let auth = request.auth.clone();
    let mut wire_auth = WireAuth::None;
    if previewing {
        wire_auth = preview_wire_auth(&auth, &request);
        let ws = &session.workspace;
        for (key, value) in preview_auth(engine, ws, files, &mut request, &auth, &auth_owner, ctx) {
            request.headers.push(KeyValue::new(key, value));
            origins.push(auth_owner.clone());
        }
    }
    let layered = inherited.overlay(&request.settings);
    let workspace_cert = layered.client_cert.is_some();
    let root = &session.root;
    let mut settings = user.defaults.overlay(&layered).effective();
    settings.decompress = user.http.decompress;
    if workspace_cert && let Some(cert) = settings.client_cert.as_mut() {
        cert.cert_path = path_str(&root.join(&cert.cert_path));
        cert.key_path = path_str(&root.join(&cert.key_path));
    }
    let graphql = matches!(request.body, Body::Graphql { .. });
    if graphql
        && !(request.headers.iter()).any(|h| h.enabled && h.key.eq_ignore_ascii_case("accept"))
        && !(request.disabled_auto_headers.iter()).any(|h| h.eq_ignore_ascii_case("accept"))
    {
        request
            .headers
            .push(KeyValue::new("Accept", GRAPHQL_ACCEPT));
        origins.push(HeaderOrigin::auto());
    }
    // A scoped GET of the request (its WSDL) carries no envelope.
    let envelope = request.kind == RequestKind::Soap && !matches!(request.body, Body::None);
    if envelope && let Some(soap) = &request.soap {
        for (name, value) in soap.auto_headers() {
            let taken = |n: &str| n.eq_ignore_ascii_case(name);
            if !(request.headers.iter()).any(|h| h.enabled && taken(&h.key))
                && !(request.disabled_auto_headers.iter()).any(|h| taken(h))
            {
                request.headers.push(KeyValue::new(name, value));
                origins.push(HeaderOrigin::auto());
            }
        }
    }
    let body = match &request.body {
        Body::None => ResolvedBody::None,
        Body::Graphql {
            query,
            variables,
            operation_name,
            ..
        } => ResolvedBody::Raw {
            lang: RawLang::Json,
            text: graphql_text(
                query,
                variables,
                operation_name.as_deref(),
                previewing || literal,
            )?,
        },
        Body::Raw { lang, text, .. } => ResolvedBody::Raw {
            lang: *lang,
            text: text.clone(),
        },
        Body::FormUrlencoded { fields, .. } => ResolvedBody::FormUrlencoded(
            fields
                .iter()
                .filter(|f| f.enabled)
                .map(|f| (f.key.clone(), f.value.clone()))
                .collect(),
        ),
        Body::Multipart { parts, .. } => ResolvedBody::Multipart(
            parts
                .iter()
                .filter(|p| p.enabled)
                .map(|p| ResolvedPart {
                    name: p.name.clone(),
                    value: match &p.value {
                        PartValue::Text { value, .. } => ResolvedPartValue::Text(value.clone()),
                        PartValue::File {
                            path, content_type, ..
                        } => {
                            let path = root.join(path);
                            ResolvedPartValue::File {
                                file_name: path
                                    .file_name()
                                    .map(|n| n.to_string_lossy().into_owned())
                                    .unwrap_or_default(),
                                path,
                                content_type: content_type.clone(),
                            }
                        }
                    },
                })
                .collect(),
        ),
        Body::Binary { path, .. } => ResolvedBody::Binary(root.join(path)),
    };
    let enabled = |rows: &[KeyValue]| {
        rows.iter()
            .filter(|r| r.enabled)
            .map(|r| (r.key.clone(), r.value.clone()))
            .collect()
    };
    let (url, path_warnings) = fill_path_params(&request);
    warnings.extend(path_warnings);
    Ok(Resolved {
        request: ResolvedRequest {
            method: match graphql {
                true => "POST".into(),
                false => request.method.clone(),
            },
            url,
            params: enabled(&request.params),
            headers: (request.headers.iter().zip(origins))
                .map(|(r, origin)| ResolvedHeader {
                    name: r.key.clone(),
                    value: r.value.clone(),
                    origin,
                })
                .collect(),
            disabled_auto_headers: request.disabled_auto_headers.clone(),
            body,
            settings,
            auth: wire_auth,
        },
        warnings,
        workspace_cert,
        name: request.name.clone(),
        secrets,
        template,
        auth,
        auth_owner,
        grpc_message: request.grpc.take().map(|g| g.message),
        mcp: request.mcp.take(),
        // Interpolated with the rest of the request (`sendrook_template`: `url` like the
        // request URL, `init_payload`, `auth`, the MQTT client id and will, the WSDL
        // location); their secret values are in `secrets`.
        graphql_ws: request.graphql_ws.take(),
        socketio: request.socketio.take(),
        soap: request.soap.take(),
        spec: request,
        envelope,
    })
}

/// The largest response body a SOAP send reads for a Fault.
const FAULT_BODY_MAX: usize = 2 * 1024 * 1024;

/// The `soap.fault` warning of a SOAP response whose XML `body` (the whole body)
/// holds a Fault.
fn soap_fault(response: &Response, body: &[u8]) -> Option<Diagnostic> {
    let xml = (response.headers.iter()).any(|(n, v)| {
        n.eq_ignore_ascii_case("content-type") && v.to_ascii_lowercase().contains("xml")
    }) || body.trim_ascii_start().starts_with(b"<");
    if !xml || body.len() > FAULT_BODY_MAX {
        return None;
    }
    let fault = sendrook_soap::fault::parse(body)?;
    let message = format!("SOAP fault {}: {}", fault.code, fault.reason);
    Some(
        Diagnostic::new("soap.fault", message)
            .arg("code", fault.code)
            .arg("reason", fault.reason)
            .arg("detail", fault.detail.unwrap_or_default()),
    )
}

/// The `Accept` row a GraphQL request gets unless the user writes or disables one.
const GRAPHQL_ACCEPT: &str = "application/graphql-response+json, application/json";

/// The JSON body of a GraphQL request: `query`, then `variables` (the interpolated
/// text parsed; left out when blank), then `operationName` (left out when empty).
/// A `preview` keeps variables that are not JSON (yet) as a string, as an export does.
fn graphql_text(
    query: &str,
    variables: &str,
    operation_name: Option<&str>,
    preview: bool,
) -> Result<String, EngineError> {
    let mut body = serde_json::Map::new();
    body.insert("query".into(), query.into());
    if !variables.trim().is_empty() {
        let parsed = match serde_json::from_str(variables) {
            Ok(parsed) => parsed,
            Err(_) if preview => serde_json::Value::String(variables.into()),
            Err(e) => {
                return Err(EngineError::GraphqlVariablesInvalid {
                    line: e.line(),
                    column: e.column(),
                });
            }
        };
        body.insert("variables".into(), parsed);
    }
    if let Some(name) = operation_name.filter(|n| !n.is_empty()) {
        body.insert("operationName".into(), name.into());
    }
    Ok(serde_json::Value::Object(body).to_string())
}

/// The URL with every `:name` segment replaced by its percent-encoded value; an
/// empty or missing value keeps `:name` and yields a `request.path_param_empty` warning.
fn fill_path_params(request: &Request) -> (String, Vec<Diagnostic>) {
    let names = url::path_params(&request.url);
    let mut warnings = Vec::new();
    let url = request
        .url
        .split('/')
        .map(|segment| {
            let Some(name) = segment
                .strip_prefix(':')
                .filter(|n| names.iter().any(|x| x == n))
            else {
                return segment.to_owned();
            };
            match request
                .path_params
                .iter()
                .find(|p| p.key == name && !p.value.is_empty())
            {
                Some(p) => percent_encode(&p.value),
                None => {
                    warnings.push(
                        Diagnostic::new(
                            "request.path_param_empty",
                            format!("path parameter :{name} is empty; sent as is"),
                        )
                        .arg("name", name),
                    );
                    segment.to_owned()
                }
            }
        })
        .collect::<Vec<_>>()
        .join("/");
    (url, warnings)
}

/// Every byte except RFC 3986 unreserved characters as `%XX`.
pub(crate) fn percent_encode(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for b in value.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            out.push(char::from(b));
        } else {
            let _ = write!(out, "%{b:02X}");
        }
    }
    out
}

/// The URL as sent: `req.url` with the enabled params appended, as the transport does.
pub(crate) fn full_url(req: &ResolvedRequest) -> String {
    let mut url = req.url.split('#').next().unwrap_or_default().to_owned();
    for (i, (key, value)) in req.params.iter().enumerate() {
        url.push(if i == 0 && !url.contains('?') {
            '?'
        } else {
            '&'
        });
        url.push_str(&percent_encode(key));
        url.push('=');
        url.push_str(&percent_encode(value));
    }
    url
}

/// Body files (binary, multipart) must resolve under `root`, dangling symlinks
/// included; each is replaced by the resolved path it was checked as, so the transport
/// reads that file and not whatever a link points to by then. A missing file inside the
/// root is left to the transport (`http.read_file`). A file outside is reported by its
/// path in `templates` (the body files as written, in order), not the resolved one.
fn check_files(
    req: &mut ResolvedRequest,
    root: &Path,
    templates: &[String],
) -> Result<(), EngineError> {
    let root = canonical_root(root);
    let body_file = |i: usize, path: &mut PathBuf| {
        checked(&root, path).map_err(|e| match templates.get(i) {
            Some(t) => EngineError::PathOutside { path: t.into() },
            None => e,
        })
    };
    match &mut req.body {
        ResolvedBody::Binary(path) => body_file(0, path)?,
        ResolvedBody::Multipart(parts) => {
            let files = parts.iter_mut().filter_map(|p| match &mut p.value {
                ResolvedPartValue::File { path, .. } => Some(path),
                ResolvedPartValue::Text(_) => None,
            });
            for (i, path) in files.enumerate() {
                body_file(i, path)?;
            }
        }
        _ => {}
    }
    Ok(())
}

/// The client certificate of `settings` as the main and the token requests present it.
/// One from the workspace (`workspace_cert`) must resolve under `root` unless `allow`
/// outside paths, and is replaced by its resolved paths; a user default one is dropped,
/// as it goes as `SendOptions.default_client_cert`, below the host rules.
pub(crate) fn check_cert(
    settings: &mut EffectiveSettings,
    root: &Path,
    workspace_cert: bool,
    allow: bool,
) -> Result<(), EngineError> {
    if !workspace_cert {
        settings.client_cert = None;
        return Ok(());
    }
    if let Some(cert) = settings.client_cert.as_mut().filter(|_| !allow) {
        let root = canonical_root(root);
        for file in [&mut cert.cert_path, &mut cert.key_path] {
            let mut path = PathBuf::from(&*file);
            checked(&root, &mut path)?;
            *file = path_str(&path);
        }
    }
    Ok(())
}

/// `path` with symlinks resolved, and its part below the canonical `root`
/// (`None` = outside the root).
fn under_root(root: &Path, path: &Path) -> io::Result<(PathBuf, Option<PathBuf>)> {
    let real = dunce::canonicalize(path)?;
    let rel = real.strip_prefix(root).ok().map(Path::to_path_buf);
    Ok((real, rel))
}

/// Request `id` and its merged (not yet defaulted) settings.
pub(crate) fn find(ws: &Workspace, id: Id) -> Option<(&Request, RequestSettings)> {
    locate(ws, id).map(|(r, inherited)| (r, inherited.overlay(&r.settings)))
}

/// Request `id` and the settings it inherits (without its own).
fn locate(ws: &Workspace, id: Id) -> Option<(&Request, RequestSettings)> {
    ws.collections
        .iter()
        .find_map(|c| find_in(&c.items, id, ws.settings.overlay(&c.settings)))
}

/// [`locate`], or for a request that exists only in the session, the settings of the
/// collection and folders it is attached to.
fn located(s: &Session, id: Id) -> Option<(&Request, RequestSettings)> {
    if let Some(found) = locate(&s.workspace, id) {
        return Some(found);
    }
    let request = &s.drafts.1.get(&id)?.request;
    let anc = ancestry_of(s, id)?;
    let mut inherited = s.workspace.settings.overlay(&anc.collection.settings);
    for f in &anc.folders {
        inherited = inherited.overlay(&f.settings);
    }
    Some((request, inherited))
}

fn find_in(
    items: &[Item],
    id: Id,
    inherited: RequestSettings,
) -> Option<(&Request, RequestSettings)> {
    items.iter().find_map(|item| match item {
        Item::Request(r) if r.id == id => Some((r, inherited.clone())),
        Item::Request(_) => None,
        Item::Folder(f) => find_in(&f.items, id, inherited.overlay(&f.settings)),
    })
}

#[cfg(test)]
mod tests {
    use sendrook_model::{MqttSpec, NewItem, ParentRef, WorkspaceTemplate};

    use super::*;

    /// `graphql_ws.url` and `init_payload`, `socketio.auth`, the MQTT client id and
    /// will and `soap.wsdl` come out of `prepare` interpolated in the request's scope,
    /// and their secret values are in `secrets`.
    #[tokio::test(flavor = "multi_thread")]
    async fn prepare_interpolates_dialect_specs_and_keeps_their_secrets() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("ws");
        let engine = Engine::new(crate::SharedOptions::new(
            sendrook_test_support::memory_stores(),
        ))
        .unwrap();
        (engine.create_workspace(&root, "ws", WorkspaceTemplate::Empty))
            .await
            .unwrap();
        std::fs::write(root.join(".env"), "TOKEN=s3cret-7\nHOST=127.0.0.1:9\n").unwrap();
        let (rt, _) = engine
            .create_item(ParentRef::Workspace, NewItem::Collection, "rt", None)
            .await
            .unwrap();
        let parent = ParentRef::Collection(rt);
        let (id, _) = (engine.create_request(parent, "SIO", None, RequestKind::Socketio))
            .await
            .unwrap();
        let sio = SocketioSpec {
            auth: "{\"token\": \"{{process.env.TOKEN}}\"}".into(),
            ..SocketioSpec::default()
        };
        let gql = GraphqlWsSpec {
            url: "ws://{{process.env.HOST}}/graphql".into(),
            init_payload: "{\"t\": \"{{process.env.TOKEN}}\"}".into(),
            ..GraphqlWsSpec::default()
        };
        let mqtt = MqttSpec {
            client_id: "dev-{{process.env.TOKEN}}".into(),
            will: Some(sendrook_model::MqttWill {
                topic: "devices/{{process.env.TOKEN}}/status".into(),
                payload: "off {{process.env.TOKEN}}".into(),
                qos: 0,
                retain: false,
            }),
            ..MqttSpec::default()
        };
        let soap = SoapSpec {
            wsdl: "http://{{process.env.HOST}}/currency.wsdl".into(),
            ..SoapSpec::default()
        };
        let edits = [
            RequestEdit::Url("http://{{process.env.HOST}}/admin".into()),
            RequestEdit::Socketio(Some(sio)),
            RequestEdit::GraphqlWs(Some(gql)),
            RequestEdit::Mqtt(Some(mqtt)),
            RequestEdit::Soap(Some(soap)),
        ];
        for edit in edits {
            engine.edit_request(id, edit).await.unwrap();
        }

        let ctx = SendContext::default();
        let files = engine.send_files().await.unwrap();
        let plan = chain::plan(&engine.session().await.unwrap(), id, &ctx, &files).unwrap();
        let (cancel, scope) = (CancellationToken::new(), SendScope::default());
        let mut parsed = Parsed::default();
        let prepared = engine.prepare(
            id,
            &ctx,
            &files,
            &cancel,
            None,
            &plan,
            &mut parsed,
            ScriptGate::None,
            &scope,
        );
        let Prepare::Ready(p) = prepared.await.unwrap() else {
            panic!("prepare was cancelled")
        };
        assert_eq!(p.socketio.unwrap().auth, "{\"token\": \"s3cret-7\"}");
        let gql = p.graphql_ws.unwrap();
        assert_eq!(gql.url, "ws://127.0.0.1:9/graphql");
        assert_eq!(gql.init_payload, "{\"t\": \"s3cret-7\"}");
        let mqtt = p.spec.mqtt.unwrap();
        assert_eq!(mqtt.client_id, "dev-s3cret-7");
        let will = mqtt.will.unwrap();
        assert_eq!(
            (will.topic.as_str(), will.payload.as_str()),
            ("devices/s3cret-7/status", "off s3cret-7")
        );
        assert_eq!(p.soap.unwrap().wsdl, "http://127.0.0.1:9/currency.wsdl");
        assert!(p.secrets.iter().any(|s| s == "s3cret-7"), "{:?}", p.secrets);
    }

    /// `SendScope.get` sends a `GET` of its URL without the request's body or query;
    /// `SendScope.auth: false` leaves the request's auth off.
    #[tokio::test(flavor = "multi_thread")]
    async fn prepare_scope_get_replaces_url_and_auth_false_drops_auth() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("ws");
        let engine = Engine::new(crate::SharedOptions::new(
            sendrook_test_support::memory_stores(),
        ))
        .unwrap();
        (engine.create_workspace(&root, "ws", WorkspaceTemplate::Empty))
            .await
            .unwrap();
        let (c, _) = engine
            .create_item(ParentRef::Workspace, NewItem::Collection, "c", None)
            .await
            .unwrap();
        let parent = ParentRef::Collection(c);
        let (id, _) = (engine.create_request(parent, "Soap", None, RequestKind::Soap))
            .await
            .unwrap();
        let basic = Auth::Basic(sendrook_model::BasicAuth {
            username: "sensor".into(),
            password: "pw".into(),
            extra: Default::default(),
        });
        let edits = [
            RequestEdit::Url("http://127.0.0.1:9/currency.asmx?op=1".into()),
            RequestEdit::Auth(basic),
        ];
        for edit in edits {
            engine.edit_request(id, edit).await.unwrap();
        }
        let prepared = |scope: SendScope| {
            let engine = &engine;
            async move {
                let ctx = SendContext::default();
                let files = engine.send_files().await.unwrap();
                let s = engine.session().await.unwrap();
                let plan = chain::plan(&s, id, &ctx, &files).unwrap();
                drop(s);
                let mut parsed = Parsed::default();
                let cancel = CancellationToken::new();
                let ready = engine
                    .prepare(
                        id,
                        &ctx,
                        &files,
                        &cancel,
                        None,
                        &plan,
                        &mut parsed,
                        ScriptGate::None,
                        &scope,
                    )
                    .await
                    .unwrap();
                let Prepare::Ready(p) = ready else {
                    panic!("prepare was cancelled")
                };
                p
            }
        };
        let has_auth = |p: &Prepared| {
            (p.request.headers.iter()).any(|h| h.name.eq_ignore_ascii_case("authorization"))
        };

        let p = prepared(SendScope::default()).await;
        assert_eq!(p.request.method, "POST");
        assert!(has_auth(&p), "{:?}", p.request.headers);

        let url = "http://127.0.0.1:9/currency.wsdl";
        let p = prepared(SendScope {
            get: Some(url.into()),
            auth: false,
            ..SendScope::default()
        })
        .await;
        assert_eq!(
            (p.request.method.as_str(), full_url(&p.request).as_str()),
            ("GET", url)
        );
        assert!(
            matches!(p.request.body, ResolvedBody::None),
            "{:?}",
            p.request.body
        );
        assert!(!has_auth(&p), "{:?}", p.request.headers);
    }
}
