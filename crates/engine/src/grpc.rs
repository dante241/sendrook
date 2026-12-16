//! gRPC requests: services, message skeletons, one-shot calls (CLI) and live sessions.

mod run;

use std::collections::HashMap;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use prost_reflect::{DescriptorPool, DynamicMessage, MethodDescriptor};
use sendrook_grpc::channel::Channel;
use sendrook_grpc::error::GrpcError;
use sendrook_grpc::{json, proto, reflection, services, skeleton};
use sendrook_http::HttpError;
use sendrook_model::{
    Diagnostic, GrpcServices, GrpcSource, GrpcSpec, GrpcStatus, HeaderOrigin, HttpVersion, Id,
    ResolvedHeader, SendContext, SentHeader, SentRequest, SessionEvent, SessionHandshake, Timing,
    TlsInfo, WireAuth,
};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use crate::chain::{self, Parsed};
use crate::console::Finish;
use crate::drafts::current;
use crate::history_mask::scrub_error;
use crate::paths::{canonical_root, checked};
use crate::scripts::Blocks;
use crate::send::{Prepare, Prepared, ScopeScripts, SendScope};
use crate::session::Live;
use crate::trust::ScriptGate;
use crate::vars::ancestry_of;
use crate::{Engine, EngineError, SessionHandle};

/// Headers gRPC sets itself: a user row of one of these is not sent.
const RESERVED: [&str; 3] = ["content-type", "te", "grpc-timeout"];
/// `user-agent` a call sends unless the request sets one.
const USER_AGENT: &str = concat!("sendrook/", env!("CARGO_PKG_VERSION"));

/// Descriptor pools fetched by server reflection, by request, with when they were fetched.
#[derive(Default)]
pub(crate) struct PoolCache {
    pools: Mutex<HashMap<Id, (DescriptorPool, u64)>>,
}

impl PoolCache {
    /// Drops every pool (another workspace was opened).
    pub(crate) fn clear(&self) {
        self.map().clear();
    }

    fn map(&self) -> std::sync::MutexGuard<'_, HashMap<Id, (DescriptorPool, u64)>> {
        self.pools.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn get(&self, id: Id) -> Option<(DescriptorPool, u64)> {
        self.map().get(&id).cloned()
    }

    fn put(&self, id: Id, pool: DescriptorPool) -> u64 {
        let at = now_ms();
        self.map().insert(id, (pool, at));
        at
    }
}

/// The outcome of a one-shot call ([`Engine::grpc_call`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GrpcReply {
    pub handshake: SessionHandshake,
    /// Each received message as one-line JSON.
    pub messages: Vec<String>,
    pub status: GrpcStatus,
    pub elapsed_ms: u64,
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

/// Method `path` (`package.Service/Method`) of `pool`.
fn method_of(pool: &DescriptorPool, path: &str) -> Result<MethodDescriptor, GrpcError> {
    path.split_once('/')
        .and_then(|(service, method)| {
            pool.get_service_by_name(service)?
                .methods()
                .find(|m| m.name() == method)
        })
        .ok_or_else(|| GrpcError::MethodNotFound {
            method: path.to_owned(),
        })
}

/// Method `path` of `pool` and the first message of a call to it, parsed from `text`:
/// none for a client stream with no text, `{}` for a blank one otherwise.
fn first_message(
    pool: &DescriptorPool,
    path: &str,
    text: &str,
) -> Result<(MethodDescriptor, Option<DynamicMessage>), GrpcError> {
    let method = method_of(pool, path)?;
    let first = match text.trim().is_empty() && method.is_client_streaming() {
        true => None,
        false => {
            let text = Some(text).filter(|t| !t.trim().is_empty()).unwrap_or("{}");
            Some(json::to_message(method.input(), text)?)
        }
    };
    Ok((method, first))
}

/// `work` raced with `cancel` and bounded by `deadline` (none: unbounded).
async fn bounded<T>(
    work: impl Future<Output = Result<T, GrpcError>>,
    deadline: Option<Duration>,
    cancel: &CancellationToken,
) -> Result<T, EngineError> {
    let timed = async {
        match deadline {
            Some(deadline) => match tokio::time::timeout(deadline, work).await {
                Ok(done) => done.map_err(EngineError::from),
                Err(_) => {
                    let ms = u64::try_from(deadline.as_millis()).unwrap_or(u64::MAX);
                    Err(EngineError::from(HttpError::Timeout(ms)))
                }
            },
            None => work.await.map_err(EngineError::from),
        }
    };
    tokio::select! {
        done = timed => done,
        () = cancel.cancelled() => Err(EngineError::from(HttpError::Cancelled)),
    }
}

/// The metadata of a call: the request's headers but the reserved ones, each of those
/// warned about, as are auth types gRPC cannot apply.
fn metadata(p: &Prepared, warnings: &mut Vec<Diagnostic>) -> Vec<ResolvedHeader> {
    let mut rows = Vec::with_capacity(p.request.headers.len());
    for h in &p.request.headers {
        if RESERVED.iter().any(|r| h.name.eq_ignore_ascii_case(r)) {
            let warning = Diagnostic::new(
                "grpc.header_reserved",
                format!(
                    "header {} is set by gRPC; the request's value is not sent",
                    h.name
                ),
            );
            warnings.push(warning.arg("name", h.name.clone()));
        } else {
            rows.push(h.clone());
        }
    }
    let unsupported = match &p.request.auth {
        WireAuth::None => None,
        WireAuth::Digest { .. } => Some("digest"),
        WireAuth::AwsSigV4 { .. } => Some("aws_sigv4"),
    };
    if let Some(kind) = unsupported {
        let warning = Diagnostic::new(
            "grpc.auth_unsupported",
            format!("{kind} auth does not apply to gRPC calls; the call goes without it"),
        );
        warnings.push(warning.arg("type", kind));
    }
    rows
}

fn pairs(rows: &[ResolvedHeader]) -> Vec<(String, String)> {
    (rows.iter())
        .map(|h| (h.name.clone(), h.value.clone()))
        .collect()
}

/// `grpc-timeout` of `deadline`: milliseconds while they fit 8 digits, then seconds.
fn grpc_timeout(deadline: Duration) -> String {
    match deadline.as_millis() {
        ms @ ..=99_999_999 => format!("{ms}m"),
        _ => format!("{}S", deadline.as_secs().min(99_999_999)),
    }
}

/// The request as it goes on the wire: `POST` of the method path with the metadata
/// and the headers gRPC adds.
fn wire_request(url: &str, rows: &[ResolvedHeader], deadline: Option<Duration>) -> SentRequest {
    let mut headers: Vec<SentHeader> = (rows.iter())
        .map(|h| SentHeader {
            name: h.name.clone(),
            value: h.value.clone(),
            origin: h.origin.clone(),
        })
        .collect();
    let auto = |name: &str, value: String| SentHeader {
        name: name.into(),
        value,
        origin: HeaderOrigin::auto(),
    };
    headers.push(auto("content-type", "application/grpc".into()));
    headers.push(auto("te", "trailers".into()));
    if !rows
        .iter()
        .any(|h| h.name.eq_ignore_ascii_case("user-agent"))
    {
        headers.push(auto("user-agent", USER_AGENT.into()));
    }
    if let Some(deadline) = deadline {
        headers.push(auto("grpc-timeout", grpc_timeout(deadline)));
    }
    SentRequest {
        method: "POST".into(),
        url: url.to_owned(),
        version: HttpVersion::Http2,
        headers,
        body_size: 0,
    }
}

/// A call ready to start: its request prepared (console entry begun), the connection
/// open, the method and first message known.
pub(crate) struct Ready {
    p: Prepared,
    channel: Channel,
    method: MethodDescriptor,
    first: Option<DynamicMessage>,
    metadata: Vec<(String, String)>,
    deadline: Option<Duration>,
    sent: SentRequest,
    warnings: Vec<Diagnostic>,
    timing: Timing,
    tls: Option<TlsInfo>,
}

/// The connection of a prepared request.
struct Conn {
    channel: Channel,
    timing: Timing,
    tls: Option<TlsInfo>,
}

impl Engine {
    /// The services of request `id`'s server or `.proto` files, cached unless `refresh`.
    pub async fn grpc_services(
        &self,
        id: Id,
        ctx: &SendContext,
        refresh: bool,
    ) -> Result<GrpcServices, EngineError> {
        let (pool, fetched_unix_ms) = self.grpc_pool(id, ctx, refresh).await?;
        Ok(GrpcServices {
            fetched_unix_ms,
            services: services::services(&pool),
        })
    }

    /// Example JSON message of the input type of `method` (`pkg.Service/Method`).
    pub async fn grpc_skeleton(
        &self,
        id: Id,
        ctx: &SendContext,
        method: &str,
    ) -> Result<String, EngineError> {
        let (pool, _) = self.grpc_pool(id, ctx, false).await?;
        Ok(skeleton::of(&pool, method)?)
    }

    /// Calls request `id` once and waits for its final status.
    pub async fn grpc_call(
        &self,
        id: Id,
        ctx: SendContext,
        cancel: CancellationToken,
    ) -> Result<GrpcReply, EngineError> {
        let started = Instant::now();
        let ready = self.grpc_ready(id, &ctx, &cancel, None).await?;
        run::once(self, ready, cancel, started).await
    }

    /// The gRPC spec of request `id` (its draft if any).
    async fn grpc_spec(&self, id: Id) -> Result<GrpcSpec, EngineError> {
        let s = self.session().await?;
        Ok(current(&s, id)?.request.grpc.unwrap_or_default())
    }

    /// The descriptors of request `id`: its `.proto` files compiled afresh, or the
    /// server's reflection, cached per request unless `refresh`.
    async fn grpc_pool(
        &self,
        id: Id,
        ctx: &SendContext,
        refresh: bool,
    ) -> Result<(DescriptorPool, u64), EngineError> {
        if let GrpcSource::Proto {
            files,
            import_paths,
        } = self.grpc_spec(id).await?.source
        {
            let pool = self.compile_protos(files, import_paths).await?;
            return Ok((pool, now_ms()));
        }
        if !refresh && let Some(cached) = self.grpc_pools.get(id) {
            return Ok(cached);
        }
        let cancel = CancellationToken::new();
        let p = self.grpc_prepared(id, ctx, &cancel, None, false).await?;
        let fetched = async {
            let rows = metadata(&p, &mut Vec::new());
            let conn = self.grpc_connect(&p, &cancel).await?;
            let deadline = Some(p.request.settings.timeout_ms)
                .filter(|ms| *ms > 0)
                .map(Duration::from_millis);
            let metadata = pairs(&rows);
            bounded(
                reflection::fetch(&conn.channel, &metadata),
                deadline,
                &cancel,
            )
            .await
        };
        let pool = fetched.await.map_err(|e| scrub_error(e, p.rec.secrets()))?;
        let at = self.grpc_pools.put(id, pool.clone());
        Ok((pool, at))
    }

    /// `files` compiled with `import_paths`, all relative to the workspace root, which
    /// they must not leave unless the user allows it.
    async fn compile_protos(
        &self,
        files: Vec<String>,
        import_paths: Vec<String>,
    ) -> Result<DescriptorPool, EngineError> {
        let root = self.session().await?.root.clone();
        let allow = self.user_settings().allow_outside_workspace;
        let compiled = self.blocking(move || {
            let files: Vec<PathBuf> = files.iter().map(PathBuf::from).collect();
            let imports: Vec<PathBuf> = import_paths.iter().map(|p| root.join(p)).collect();
            let confine = (!allow).then(|| canonical_root(&root));
            if let Some(real_root) = &confine {
                for path in files.iter().map(|f| root.join(f)).chain(imports.clone()) {
                    checked(real_root, &mut path.clone())?;
                }
            }
            let compiled = proto::compile(Path::new(&root), &files, &imports, confine.as_deref());
            compiled.map_err(|e| match e {
                GrpcError::PathOutside { path } => EngineError::PathOutside { path },
                e => e.into(),
            })
        });
        compiled.await?
    }

    /// The send steps of request `id` up to the transport (console entry begun when
    /// `console`); its scripts run behind the trust gate only for a call.
    async fn grpc_prepared(
        &self,
        id: Id,
        ctx: &SendContext,
        cancel: &CancellationToken,
        tab: Option<&str>,
        console: bool,
    ) -> Result<Prepared, EngineError> {
        let files = self.send_files().await?;
        let (plan, gate) = {
            let s = self.session().await?;
            let plan = chain::plan(&s, id, ctx, &files)?;
            if !plan.prompts.is_empty() {
                return Err(EngineError::PromptRequired(plan.prompts));
            }
            let gate = match console {
                true => {
                    let request = current(&s, id)?.request;
                    let anc = ancestry_of(&s, id).ok_or(EngineError::NotFound(id))?;
                    let blocks = Blocks::of(&anc, &request).count();
                    self.gate(&s, blocks, ctx.untrusted_scripts)?
                }
                false => ScriptGate::None,
            };
            (plan, gate)
        };
        let scope = SendScope {
            console,
            scripts: match console {
                true => ScopeScripts::Gate,
                false => ScopeScripts::Skip,
            },
            ..SendScope::default()
        };
        let mut parsed = Parsed::default();
        let prepared = self.prepare(
            id,
            ctx,
            &files,
            cancel,
            tab,
            &plan,
            &mut parsed,
            gate,
            &scope,
        );
        match prepared.await? {
            Prepare::Ready(p) => Ok(*p),
            Prepare::Cancelled(_) => Err(EngineError::from(HttpError::Cancelled)),
        }
    }

    /// The HTTP/2 connection of `p`.
    async fn grpc_connect(
        &self,
        p: &Prepared,
        cancel: &CancellationToken,
    ) -> Result<Conn, EngineError> {
        let url = url::Url::parse(&p.request.url).map_err(|e| {
            p.hide(HttpError::InvalidUrl {
                url: p.request.url.clone(),
                reason: e.to_string(),
            })
        })?;
        let settings = &p.request.settings;
        let conn = sendrook_http::h2_connect(&url, settings, &p.opts, cancel.clone()).await;
        let conn = conn.map_err(|e| p.hide(e))?;
        let (timing, tls) = (conn.timing.clone(), conn.tls_info.clone());
        Ok(Conn {
            channel: Channel::new(conn),
            timing,
            tls,
        })
    }

    /// Everything before the call starts: prepare, connect, descriptors, method and
    /// message. A failure ends the console entry begun by the prepare.
    async fn grpc_ready(
        &self,
        id: Id,
        ctx: &SendContext,
        cancel: &CancellationToken,
        tab: Option<&str>,
    ) -> Result<Ready, EngineError> {
        let spec = self.grpc_spec(id).await?;
        let p = self.grpc_prepared(id, ctx, cancel, tab, true).await?;
        match self.grpc_connected(id, &spec, &p, cancel).await {
            Ok(parts) => Ok(parts.into_ready(p)),
            Err(e) => {
                let e = scrub_error(e, p.rec.secrets());
                let console = &self.shared.console;
                match cancel.is_cancelled() {
                    true => console.finish(p.rec, Finish::Cancelled),
                    false => console.finish(p.rec, Finish::Failed(&e)),
                }
                Err(e)
            }
        }
    }

    async fn grpc_connected(
        &self,
        id: Id,
        spec: &GrpcSpec,
        p: &Prepared,
        cancel: &CancellationToken,
    ) -> Result<Parts, EngineError> {
        let mut warnings = p.warnings.clone();
        let rows = metadata(p, &mut warnings);
        let metadata = pairs(&rows);
        let text = p.grpc_message.as_deref().unwrap_or_default();
        // A message that is not JSON at all fails before any network.
        if !text.trim().is_empty()
            && let Err(e) = serde_json::from_str::<serde_json::Value>(text)
        {
            return Err(GrpcError::MessageInvalid {
                line: u32::try_from(e.line()).unwrap_or(u32::MAX),
                column: u32::try_from(e.column()).unwrap_or(u32::MAX),
                message: e.to_string(),
            }
            .into());
        }
        let deadline = Some(p.request.settings.timeout_ms)
            .filter(|ms| *ms > 0)
            .map(Duration::from_millis);
        // Descriptors known without the server: the message is checked against them
        // before connecting too.
        let known = match &spec.source {
            GrpcSource::Proto {
                files,
                import_paths,
            } => Some((self.compile_protos(files.clone(), import_paths.clone())).await?),
            GrpcSource::Reflection => self.grpc_pools.get(id).map(|(pool, _)| pool),
        };
        let checked = match &known {
            Some(pool) => Some(first_message(pool, &spec.method, text)?),
            None => None,
        };
        let conn = self.grpc_connect(p, cancel).await?;
        let (method, first) = match checked {
            Some(checked) => checked,
            None => {
                let fetch = reflection::fetch(&conn.channel, &metadata);
                let pool = bounded(fetch, deadline, cancel).await?;
                self.grpc_pools.put(id, pool.clone());
                first_message(&pool, &spec.method, text)?
            }
        };
        let sent = wire_request(&p.request.url, &rows, deadline);
        Ok(Parts {
            conn,
            method,
            first,
            metadata,
            deadline,
            sent,
            warnings,
        })
    }
}

/// What [`Engine::grpc_connected`] found, before it joins the prepared request.
struct Parts {
    conn: Conn,
    method: MethodDescriptor,
    first: Option<DynamicMessage>,
    metadata: Vec<(String, String)>,
    deadline: Option<Duration>,
    sent: SentRequest,
    warnings: Vec<Diagnostic>,
}

impl Parts {
    fn into_ready(self, p: Prepared) -> Ready {
        Ready {
            p,
            channel: self.conn.channel,
            method: self.method,
            first: self.first,
            metadata: self.metadata,
            deadline: self.deadline,
            sent: self.sent,
            warnings: self.warnings,
            timing: self.conn.timing,
            tls: self.conn.tls,
        }
    }
}

/// Opens the live call of gRPC request `id` in tab `tab`.
pub(crate) async fn open(
    engine: &Engine,
    tab: &str,
    id: Id,
    ctx: SendContext,
    events: mpsc::Sender<SessionEvent>,
    cancel: CancellationToken,
) -> Result<SessionHandle, EngineError> {
    let stop = cancel.child_token();
    let (cmds, inbox) = mpsc::channel(16);
    let live = Live {
        cmds,
        stop: stop.clone(),
        request: id,
        mcp: None,
    };
    let registry = &engine.live_sessions;
    let generation = registry.claim(tab, live)?;
    let ready = match engine.grpc_ready(id, &ctx, &stop, Some(tab)).await {
        Ok(ready) => ready,
        Err(e) => {
            registry.release(tab, generation);
            return Err(e);
        }
    };
    let session = run::Session {
        engine: engine.share(),
        tab: tab.to_owned(),
        generation,
        events,
        stop,
    };
    engine.handle.spawn(session.drive(ready, inbox));
    Ok(SessionHandle::new(
        registry.clone(),
        tab.to_owned(),
        generation,
    ))
}
