//! OAuth 2.0: access tokens of auth owners (cache + secret store) and the
//! interactive sign-in flows.
//!
//! A token belongs to the item owning the effective auth and lives in memory
//! plus the secret store under `sendrook/<ws>/oauth2/<owner_id>/<env_id|none>`, never
//! in workspace files. Token requests go through `sendrook_http::send` with the
//! settings of the request they serve and get their own (masked) console entry.

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use ring::rand::SecureRandom as _;
use sendrook_auth::oauth2::{
    self as sans, DeviceAuthorization, FormRequest, OAuth2Error, PollOutcome, TokenGrant, TokenSet,
};
use sendrook_auth::{AuthError, pkce};
use sendrook_http::Outcome;
use sendrook_model::{
    Auth, EffectiveSettings, HeaderOrigin, HeaderOriginKind, Id, Item, OAuth2Auth, OAuth2Flow,
    OAuth2Grant, ResolvedBody, ResolvedHeader, ResolvedRequest, ResponseBody, SendContext,
    TokenInfo, WireAuth, Workspace,
};
use serde_json::{Map, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::time::{Instant, timeout_at};

use crate::auth::effective_auth;
use crate::console::{Finish, Origin};
use crate::drafts::current;
use crate::send::check_cert;
use crate::vars::{SecretFills, SendFiles, ancestry, effective_env, interpolate};
use crate::{CancellationToken, Engine, EngineError, EngineEvent, network, path_str};

/// A token this close to expiry is refreshed before use.
const REFRESH_MARGIN: Duration = Duration::from_secs(60);
/// How long the loopback listener waits for the browser.
const CALLBACK_TIMEOUT: Duration = Duration::from_secs(5 * 60);
/// Longest callback request head read.
const CALLBACK_HEAD_MAX: usize = 16 * 1024;
/// Form fields of a token request the console never shows.
const MASKED_FIELDS: [&str; 6] = [
    "client_secret",
    "password",
    "refresh_token",
    "code",
    "code_verifier",
    "device_code",
];
/// Fields of a token reply the console never shows.
const MASKED_REPLY: [&str; 4] = ["access_token", "refresh_token", "id_token", "device_code"];

/// Per-engine OAuth2 state. The std mutexes guard map lookups only; none is held
/// across an await.
#[derive(Default)]
pub(crate) struct OAuth2State {
    /// Tokens by secret-store key.
    tokens: Mutex<HashMap<String, Stored>>,
    /// One token request at a time per key.
    locks: Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>,
    flows: Mutex<HashMap<String, Flow>>,
}

fn guard<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl OAuth2State {
    fn lock_for(&self, key: &str) -> Arc<tokio::sync::Mutex<()>> {
        guard(&self.locks)
            .entry(key.to_owned())
            .or_default()
            .clone()
    }
}

/// A held token; never `Debug` (it carries the token values).
#[derive(Clone)]
struct Stored {
    access_token: String,
    refresh_token: Option<String>,
    token_type: String,
    scope: Option<String>,
    expires_at: Option<SystemTime>,
    fingerprint: String,
}

impl Stored {
    fn to_json(&self) -> String {
        let mut m = Map::new();
        m.insert("access_token".into(), self.access_token.clone().into());
        if let Some(r) = &self.refresh_token {
            m.insert("refresh_token".into(), r.clone().into());
        }
        m.insert("token_type".into(), self.token_type.clone().into());
        if let Some(s) = &self.scope {
            m.insert("scope".into(), s.clone().into());
        }
        if let Some(t) = self.expires_at {
            m.insert("expires_at".into(), rfc3339(t).into());
        }
        m.insert("fingerprint".into(), self.fingerprint.clone().into());
        Value::Object(m).to_string()
    }

    fn from_json(text: &str) -> Option<Stored> {
        let json: Map<String, Value> = serde_json::from_str(text).ok()?;
        let s = |k: &str| json.get(k).and_then(Value::as_str).map(str::to_owned);
        Some(Stored {
            access_token: s("access_token")?,
            refresh_token: s("refresh_token"),
            token_type: s("token_type").unwrap_or_else(|| "Bearer".into()),
            scope: s("scope"),
            expires_at: s("expires_at").and_then(|t| parse_rfc3339(&t)),
            fingerprint: s("fingerprint").unwrap_or_default(),
        })
    }

    fn info(&self) -> TokenInfo {
        TokenInfo {
            token_type: self.token_type.clone(),
            scope: self.scope.clone(),
            expires_at: self.expires_at.map(rfc3339),
            has_refresh: self.refresh_token.is_some(),
        }
    }

    /// Usable at `now`: no expiry, or more than [`REFRESH_MARGIN`] left.
    fn fresh(&self, now: SystemTime) -> bool {
        self.expires_at.is_none_or(|exp| now + REFRESH_MARGIN < exp)
    }
}

/// Where a token of an owner goes and how its token requests are sent.
#[derive(Clone)]
struct Target {
    key: String,
    fingerprint: String,
    settings: EffectiveSettings,
    workspace_id: Id,
    workspace_name: String,
    owner: Id,
}

struct Flow {
    cancel: CancellationToken,
    /// Taken by the one `oauth2_wait` that runs the flow.
    run: Option<FlowRun>,
}

enum FlowRun {
    Code {
        listener: std::net::TcpListener,
        state: String,
        verifier: Option<String>,
        cfg: OAuth2Auth,
        target: Target,
    },
    Device {
        device: DeviceAuthorization,
        cfg: OAuth2Auth,
        target: Target,
    },
    /// Client credentials / password: one token request, nothing to open.
    Direct {
        grant: TokenGrant,
        cfg: OAuth2Auth,
        target: Target,
    },
}

fn now(engine: &Engine) -> SystemTime {
    engine
        .shared
        .options
        .auth_clock
        .as_ref()
        .map_or_else(SystemTime::now, |clock| clock())
}

/// `n` bytes of auth entropy: injected, else the system CSPRNG.
pub(crate) fn entropy(engine: &Engine, n: usize) -> Result<Vec<u8>, EngineError> {
    if let Some(entropy) = &engine.shared.options.auth_entropy {
        return Ok(entropy(n));
    }
    let mut bytes = vec![0u8; n];
    ring::rand::SystemRandom::new()
        .fill(&mut bytes)
        .map_err(|_| EngineError::Internal("no system randomness for auth".into()))?;
    Ok(bytes)
}

fn store_key(ws: Id, owner: Id, env: Option<Id>) -> String {
    let env = env.map_or_else(|| "none".to_owned(), |e| e.to_string());
    format!("sendrook/{ws}/oauth2/{owner}/{env}")
}

/// Identity of the token a config asks for: a change of any of these fields makes a
/// held token stale. Hashed so the stored value holds no config values.
fn fingerprint(cfg: &OAuth2Auth) -> String {
    let parts = [
        format!("{:?}", cfg.grant),
        cfg.token_url.clone(),
        cfg.auth_url.clone().unwrap_or_default(),
        cfg.device_url.clone().unwrap_or_default(),
        cfg.client_id.clone(),
        cfg.scope.clone().unwrap_or_default(),
        cfg.audience.clone().unwrap_or_default(),
        cfg.resource.clone().unwrap_or_default(),
        cfg.username.clone().unwrap_or_default(),
    ];
    pkce::challenge_s256(&parts.join("\n"))
}

fn root(engine: &Engine) -> Result<PathBuf, EngineError> {
    let paths = engine.paths.read().unwrap_or_else(PoisonError::into_inner);
    let (root, _) = paths.as_ref().ok_or(EngineError::NoWorkspace)?;
    Ok(root.clone())
}

/// `(workspace id, workspace name, store key)` of `owner` under `ctx`.
async fn key_of(
    engine: &Engine,
    owner: Id,
    ctx: &SendContext,
) -> Result<(Id, String, String), EngineError> {
    let files = engine.send_files().await?;
    let s = engine.session().await?;
    let env = effective_env(&s.workspace, ctx, &files);
    let ws = &s.workspace;
    Ok((ws.id, ws.name.clone(), store_key(ws.id, owner, env)))
}

async fn target_of(
    engine: &Engine,
    owner: Id,
    ctx: &SendContext,
    cfg: &OAuth2Auth,
    settings: &EffectiveSettings,
) -> Result<Target, EngineError> {
    let (workspace_id, workspace_name, key) = key_of(engine, owner, ctx).await?;
    Ok(Target {
        key,
        fingerprint: fingerprint(cfg),
        settings: settings.clone(),
        workspace_id,
        workspace_name,
        owner,
    })
}

/// The token under `key`: memory, else the secret store (an unreadable store = none).
async fn load(engine: &Engine, key: &str) -> Result<Option<Stored>, EngineError> {
    if let Some(t) = guard(&engine.oauth2.tokens).get(key).cloned() {
        return Ok(Some(t));
    }
    let store = engine.secret_store(&root(engine)?);
    let k = key.to_owned();
    let raw = engine.blocking(move || store.get(&k)).await?;
    let found = raw.ok().flatten().and_then(|r| Stored::from_json(&r));
    if let Some(t) = &found {
        guard(&engine.oauth2.tokens).insert(key.to_owned(), t.clone());
    }
    Ok(found)
}

/// Keeps `set` for `target` (memory + secret store); a refresh without a new
/// refresh token keeps `old_refresh`.
async fn save(
    engine: &Engine,
    target: &Target,
    set: TokenSet,
    old_refresh: Option<String>,
) -> Result<Stored, EngineError> {
    let stored = Stored {
        access_token: set.access_token,
        refresh_token: set.refresh_token.or(old_refresh),
        token_type: set.token_type,
        scope: set.scope,
        expires_at: set.expires_at,
        fingerprint: target.fingerprint.clone(),
    };
    guard(&engine.oauth2.tokens).insert(target.key.clone(), stored.clone());
    let store = engine.secret_store(&root(engine)?);
    let (k, v) = (target.key.clone(), stored.to_json());
    // Memory keeps the token for this session when the store refuses it.
    let _ = engine.blocking(move || store.set(&k, &v)).await?;
    Ok(stored)
}

fn token_failed(e: OAuth2Error) -> EngineError {
    EngineError::OAuth2TokenFailed {
        status: e.status,
        error: e.error,
    }
}

enum Fetched {
    Token(TokenSet),
    Refused(OAuth2Error),
    Cancelled,
}

async fn request_token(
    engine: &Engine,
    target: &Target,
    cfg: &OAuth2Auth,
    grant: TokenGrant,
    keep: bool,
    cancel: &CancellationToken,
) -> Result<Fetched, EngineError> {
    let form = sans::token_request(&grant, cfg);
    Ok(match post_form(engine, target, form, keep, cancel).await? {
        None => Fetched::Cancelled,
        Some((status, body)) => match sans::parse_token_response(status, &body, now(engine)) {
            Ok(set) => Fetched::Token(set),
            Err(e) => Fetched::Refused(e),
        },
    })
}

/// POSTs `form` with the settings of `target`, recorded as its own console entry
/// when `keep` (else its secrets are only learned); `None` when cancelled.
async fn post_form(
    engine: &Engine,
    target: &Target,
    form: FormRequest,
    keep: bool,
    cancel: &CancellationToken,
) -> Result<Option<(u16, Vec<u8>)>, EngineError> {
    let hidden: Vec<String> = (form.form.iter())
        .filter(|(k, v)| MASKED_FIELDS.contains(&k.as_str()) && !v.is_empty())
        .map(|(_, v)| v.clone())
        .collect();
    let origin = HeaderOrigin {
        kind: HeaderOriginKind::Auth,
        id: Some(target.owner),
        name: None,
    };
    let request = ResolvedRequest {
        method: "POST".into(),
        url: form.url,
        params: vec![],
        headers: (form.headers.into_iter())
            .map(|(name, value)| ResolvedHeader {
                name,
                value,
                origin: origin.clone(),
            })
            .collect(),
        disabled_auto_headers: vec![],
        body: ResolvedBody::FormUrlencoded(form.form),
        settings: target.settings.clone(),
        auth: WireAuth::None,
    };
    let console = &engine.shared.console;
    let headers = (request.headers.iter())
        .map(|h| (h.name.clone(), h.value.clone()))
        .collect::<Vec<_>>();
    let rec = match keep {
        true => console.begin(
            Origin {
                workspace_id: target.workspace_id,
                workspace_name: target.workspace_name.clone(),
                request_id: target.owner,
                request_name: "OAuth 2.0 token".into(),
                tab_id: None,
            },
            &request.method,
            &request.url,
            &headers,
            vec![],
            &hidden,
        ),
        false => console.unrecorded(&request.url, &headers, vec![], &hidden),
    };
    // Not earlier than the entry's own start stamp.
    let started_ms = unix_ms();
    let opts = match network::send_options(engine, &engine.user_settings()).await {
        Ok(o) => o,
        Err(e) => {
            console.finish(rec, Finish::Failed(&e));
            return Err(e);
        }
    };
    let cancel = cancel.clone();
    let task = engine
        .handle
        .spawn(async move { sendrook_http::send(&request, &opts, cancel).await });
    let out = match task.await {
        Ok(Ok(out)) => out,
        Ok(Err(e)) => {
            let e = EngineError::from(e);
            console.finish(rec, Finish::Failed(&e));
            return Err(e);
        }
        Err(e) => {
            let e = EngineError::Internal(e.to_string());
            console.finish(rec, Finish::Failed(&e));
            return Err(e);
        }
    };
    let (response, sent) = match out {
        Outcome::Cancelled => {
            console.finish(rec, Finish::Cancelled);
            return Ok(None);
        }
        Outcome::Completed { response, sent } => (response, sent),
    };
    let body = body_of(engine, &response.body).await?;
    let masked = mask_reply(&body);
    console.finish(
        rec,
        Finish::Completed {
            sent: &sent,
            response: &response,
            prefix: &masked,
        },
    );
    // The console orders entries by start millisecond: the entry of the send this
    // token serves must start in a later one, or it may list before this one.
    let wait = (started_ms + 1).saturating_sub(unix_ms());
    if keep && wait > 0 {
        engine
            .blocking(move || std::thread::sleep(Duration::from_millis(wait)))
            .await?;
    }
    Ok(Some((response.status, body)))
}

/// Wall-clock milliseconds, as console entries stamp their start.
fn unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

/// The bytes of a token reply; a spilled body file is read and deleted (nobody
/// else owns it).
async fn body_of(engine: &Engine, body: &ResponseBody) -> Result<Vec<u8>, EngineError> {
    match body {
        ResponseBody::Memory(bytes) => Ok(bytes[..].to_vec()),
        ResponseBody::File(path) => {
            let path = path.clone();
            engine
                .blocking(move || {
                    let out = std::fs::read(&path);
                    let _ = std::fs::remove_file(&path);
                    out
                })
                .await?
                .map_err(|e| EngineError::Internal(e.to_string()))
        }
    }
}

/// A JSON token reply with its token fields as `***`; other bodies unchanged.
fn mask_reply(body: &[u8]) -> Vec<u8> {
    match serde_json::from_slice::<Value>(body) {
        Ok(Value::Object(mut m)) => {
            for k in MASKED_REPLY {
                if let Some(v) = m.get_mut(k) {
                    *v = Value::String("***".into());
                }
            }
            Value::Object(m).to_string().into_bytes()
        }
        _ => body.to_vec(),
    }
}

/// `(token_type, token)` for the OAuth2 auth `cfg` of `owner_id`: the held token,
/// refreshed within [`REFRESH_MARGIN`] of expiry, else a new one for the
/// non-interactive grants. One token request per key at a time; `keep` = the token
/// request gets a console entry.
pub(crate) async fn access_token(
    engine: &Engine,
    owner_id: Id,
    cfg: &OAuth2Auth,
    settings: &EffectiveSettings,
    ctx: &SendContext,
    keep: bool,
    cancel: &CancellationToken,
) -> Result<(String, String), EngineError> {
    let target = target_of(engine, owner_id, ctx, cfg, settings).await?;
    let lock = engine.oauth2.lock_for(&target.key);
    let _one = lock.lock().await;
    let held = load(engine, &target.key)
        .await?
        .filter(|t| t.fingerprint == target.fingerprint);
    if let Some(t) = &held
        && t.fresh(now(engine))
    {
        return Ok((t.token_type.clone(), t.access_token.clone()));
    }
    let interactive = matches!(
        cfg.grant,
        OAuth2Grant::AuthorizationCode | OAuth2Grant::DeviceCode
    );
    // A cancelled token request leaves the send to the transport, which reports
    // the cancel without touching the network.
    let cancelled = || ("Bearer".to_owned(), String::new());
    let refresh = held
        .and_then(|t| t.refresh_token)
        .filter(|_| cfg.auto_refresh);
    if let Some(rt) = refresh {
        let grant = TokenGrant::Refresh {
            refresh_token: rt.clone(),
        };
        match request_token(engine, &target, cfg, grant, keep, cancel).await? {
            Fetched::Cancelled => return Ok(cancelled()),
            Fetched::Token(set) => {
                let t = save(engine, &target, set, Some(rt)).await?;
                return Ok((t.token_type, t.access_token));
            }
            Fetched::Refused(e) if e.error == "invalid_grant" => {
                guard(&engine.oauth2.tokens).remove(&target.key);
                let store = engine.secret_store(&root(engine)?);
                let k = target.key.clone();
                // A store that cannot delete still loses the token from memory; the
                // next fetch overwrites the stored one.
                let _ = engine.blocking(move || store.delete(&k)).await?;
                if interactive {
                    return Err(EngineError::OAuth2LoginRequired);
                }
            }
            Fetched::Refused(e) => return Err(token_failed(e)),
        }
    }
    let grant = match cfg.grant {
        OAuth2Grant::ClientCredentials => TokenGrant::ClientCredentials,
        OAuth2Grant::Password => TokenGrant::Password,
        OAuth2Grant::AuthorizationCode | OAuth2Grant::DeviceCode => {
            return Err(EngineError::OAuth2LoginRequired);
        }
    };
    match request_token(engine, &target, cfg, grant, keep, cancel).await? {
        Fetched::Cancelled => Ok(cancelled()),
        Fetched::Token(set) => {
            let t = save(engine, &target, set, None).await?;
            Ok((t.token_type, t.access_token))
        }
        Fetched::Refused(e) => Err(token_failed(e)),
    }
}

/// Whether a token of `owner_id` is held in memory under the exact key of the
/// environment of `ctx`; no network, no store read.
pub(crate) fn has_cached_token(
    engine: &Engine,
    ws: &Workspace,
    files: &SendFiles,
    owner_id: Id,
    ctx: &SendContext,
) -> bool {
    let key = store_key(ws.id, owner_id, effective_env(ws, ctx, files));
    guard(&engine.oauth2.tokens).contains_key(&key)
}

/// Copies the stored token of the OAuth2 auth request `id` sends with (if any) into
/// memory, reading the secret store outside the session lock, so a preview of `id`
/// sees a token kept by an earlier run.
pub(crate) async fn warm_preview(
    engine: &Engine,
    id: Id,
    ctx: &SendContext,
    files: &SendFiles,
) -> Result<(), EngineError> {
    let key = {
        let s = engine.session().await?;
        let Some(anc) = ancestry(&s.workspace, id) else {
            return Ok(());
        };
        let req = current(&s, id)?.request;
        let (auth, owner) = effective_auth(&anc, &req);
        let (Auth::Oauth2(_), Some(owner)) = (auth, owner.id) else {
            return Ok(());
        };
        store_key(
            s.workspace.id,
            owner,
            effective_env(&s.workspace, ctx, files),
        )
    };
    load(engine, &key).await.map(drop)
}

/// The requests whose auth may come from `owner`: the request itself, or every
/// request under the collection/folder `owner`.
fn owner_requests(ws: &Workspace, owner: Id) -> Vec<Id> {
    fn all(items: &[Item], out: &mut Vec<Id>) {
        for item in items {
            match item {
                Item::Request(r) => out.push(r.id),
                Item::Folder(f) => all(&f.items, out),
            }
        }
    }
    fn find(items: &[Item], owner: Id, out: &mut Vec<Id>) -> bool {
        items.iter().any(|item| match item {
            Item::Request(r) if r.id == owner => {
                out.push(r.id);
                true
            }
            Item::Request(_) => false,
            Item::Folder(f) if f.id == owner => {
                all(&f.items, out);
                true
            }
            Item::Folder(f) => find(&f.items, owner, out),
        })
    }
    let mut out = Vec::new();
    for c in &ws.collections {
        if c.id == owner {
            all(&c.items, &mut out);
            break;
        }
        if find(&c.items, owner, &mut out) {
            break;
        }
    }
    out
}

/// A loopback listener for the redirect and its `redirect_uri`: `127.0.0.1` on a
/// free port with path `/callback`, or the configured loopback http URL.
fn loopback(callback_url: Option<&str>) -> Result<(std::net::TcpListener, String), EngineError> {
    let io = |e: std::io::Error| EngineError::Internal(e.to_string());
    let (port, redirect) = match callback_url.map(str::trim).filter(|u| !u.is_empty()) {
        None => (0, None),
        Some(url) => {
            let rest = url
                .strip_prefix("http://")
                .ok_or(EngineError::OAuth2CallbackUnsupported)?;
            let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
            let (host, port) = match authority.rsplit_once(':') {
                Some((h, p)) => (
                    h,
                    p.parse::<u16>()
                        .map_err(|_| EngineError::OAuth2CallbackUnsupported)?,
                ),
                None => (authority, 80),
            };
            if host != "127.0.0.1" && !host.eq_ignore_ascii_case("localhost") {
                return Err(EngineError::OAuth2CallbackUnsupported);
            }
            (port, Some(url.to_owned()))
        }
    };
    let listener = std::net::TcpListener::bind(("127.0.0.1", port)).map_err(io)?;
    listener.set_nonblocking(true).map_err(io)?;
    let redirect = match redirect {
        Some(r) => r,
        None => format!(
            "http://127.0.0.1:{}/callback",
            listener.local_addr().map_err(io)?.port()
        ),
    };
    Ok((listener, redirect))
}

/// The request target of the callback request head.
async fn read_target(tcp: &mut tokio::net::TcpStream) -> Result<String, EngineError> {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 2048];
    while !buf.windows(4).any(|w| w == b"\r\n\r\n") && buf.len() < CALLBACK_HEAD_MAX {
        match tcp.read(&mut chunk).await {
            Ok(0) => break,
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
            Err(e) => return Err(EngineError::Internal(e.to_string())),
        }
    }
    let head = String::from_utf8_lossy(&buf);
    let line = head.lines().next().unwrap_or_default();
    Ok(line.split(' ').nth(1).unwrap_or_default().to_owned())
}

/// The page the browser shows after the callback, in `lang`.
fn page(ok: bool, lang: &str) -> Vec<u8> {
    let tr = sendrook_i18n::Translator::new(lang);
    let lang = sendrook_i18n::negotiate(&[lang]);
    let (status, id) = if ok {
        ("200 OK", "auth-oauth2-callback-ok")
    } else {
        ("400 Bad Request", "auth-oauth2-callback-failed")
    };
    let text = tr.message(id, &BTreeMap::new());
    let body = format!(
        "<!doctype html><html lang=\"{lang}\"><head><meta charset=\"utf-8\"><title>Sendrook</title></head><body><p>{text}</p></body></html>"
    );
    format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
    .into_bytes()
}

impl Engine {
    fn progress(&self, flow_id: &str, status: &str) {
        // No subscriber is fine.
        let _ = self.engine_events.send(EngineEvent::OAuth2Progress {
            flow_id: flow_id.to_owned(),
            status: status.to_owned(),
        });
    }

    /// The interpolated OAuth2 config of `owner` and the settings its token
    /// requests use (those of a request it serves).
    async fn owner_config(
        &self,
        owner: Id,
        ctx: &SendContext,
    ) -> Result<(OAuth2Auth, EffectiveSettings), EngineError> {
        let user = self.user_settings();
        let files = self.send_files().await?;
        let none = BTreeMap::new();
        let id = {
            let s = self.session().await?;
            let mut found = None;
            for id in owner_requests(&s.workspace, owner) {
                let i = interpolate(&s, id, ctx, &files, None, &none, &SecretFills::new(), None)?;
                if i.auth_owner.id == Some(owner) {
                    found = Some(id);
                    break;
                }
            }
            found.ok_or(EngineError::NotFound(owner))?
        };
        // Secret values the config references, read off the session lock.
        let fills = self.secret_fills(id, ctx, &files, false).await?;
        let s = self.session().await?;
        let i = interpolate(&s, id, ctx, &files, None, &none, &fills, None)?;
        let Auth::Oauth2(cfg) = i.request.auth else {
            return Err(EngineError::Auth(AuthError::Unsupported));
        };
        let anc = ancestry(&s.workspace, id).ok_or(EngineError::NotFound(id))?;
        let mut inherited = s.workspace.settings.overlay(&anc.collection.settings);
        for f in &anc.folders {
            inherited = inherited.overlay(&f.settings);
        }
        let layered = inherited.overlay(&i.request.settings);
        let workspace_cert = layered.client_cert.is_some();
        let mut settings = user.defaults.overlay(&layered).effective();
        if workspace_cert && let Some(cert) = settings.client_cert.as_mut() {
            cert.cert_path = path_str(&s.root.join(&cert.cert_path));
            cert.key_path = path_str(&s.root.join(&cert.key_path));
        }
        let root = s.root.clone();
        drop(s);
        let allow = user.allow_outside_workspace;
        let settings = self
            .blocking(move || {
                check_cert(&mut settings, &root, workspace_cert, allow).map(|()| settings)
            })
            .await??;
        Ok((cfg, settings))
    }

    /// Starts getting a new token for the OAuth2 auth of `owner_id`: the interactive
    /// sign-in, or for client credentials / password a flow with nothing to open whose
    /// [`Engine::oauth2_wait`] runs the token request.
    pub async fn oauth2_authorize(
        &self,
        owner_id: Id,
        ctx: SendContext,
    ) -> Result<OAuth2Flow, EngineError> {
        let (mut cfg, settings) = self.owner_config(owner_id, &ctx).await?;
        let target = target_of(self, owner_id, &ctx, &cfg, &settings).await?;
        let flow_id = uuid::Uuid::new_v4().to_string();
        let (run, flow) = match cfg.grant {
            OAuth2Grant::AuthorizationCode => {
                let (listener, redirect) = loopback(cfg.callback_url.as_deref())?;
                let state = URL_SAFE_NO_PAD.encode(entropy(self, 16)?);
                let verifier = if cfg.pkce {
                    Some(pkce::verifier(&entropy(self, 32)?))
                } else {
                    None
                };
                let challenge = verifier.as_deref().map(pkce::challenge_s256);
                cfg.callback_url = Some(redirect);
                let url = sans::authorize_url(&cfg, &state, challenge.as_deref());
                let run = FlowRun::Code {
                    listener,
                    state,
                    verifier,
                    cfg,
                    target,
                };
                let flow = OAuth2Flow {
                    flow_id: flow_id.clone(),
                    authorize_url: Some(url),
                    user_code: None,
                    verification_uri: None,
                    interval_secs: None,
                };
                (run, flow)
            }
            OAuth2Grant::DeviceCode => {
                let url = (cfg.device_url.clone())
                    .filter(|u| !u.trim().is_empty())
                    .ok_or(EngineError::Auth(AuthError::Unsupported))?;
                let mut form = vec![("client_id".to_owned(), cfg.client_id.clone())];
                form.extend(cfg.scope.clone().map(|s| ("scope".to_owned(), s)));
                let request = FormRequest {
                    url,
                    headers: vec![("Accept".into(), "application/json".into())],
                    form,
                };
                let never = CancellationToken::new();
                let (status, body) = post_form(self, &target, request, true, &never)
                    .await?
                    .ok_or_else(|| EngineError::Internal("device request cancelled".into()))?;
                let device = sans::parse_device_response(status, &body).map_err(token_failed)?;
                let flow = OAuth2Flow {
                    flow_id: flow_id.clone(),
                    authorize_url: None,
                    user_code: Some(device.user_code.clone()),
                    verification_uri: Some(
                        (device.verification_uri_complete.clone())
                            .unwrap_or_else(|| device.verification_uri.clone()),
                    ),
                    interval_secs: Some(device.interval.as_secs() as u32),
                };
                (
                    FlowRun::Device {
                        device,
                        cfg,
                        target,
                    },
                    flow,
                )
            }
            OAuth2Grant::ClientCredentials | OAuth2Grant::Password => {
                let grant = if cfg.grant == OAuth2Grant::Password {
                    TokenGrant::Password
                } else {
                    TokenGrant::ClientCredentials
                };
                let flow = OAuth2Flow {
                    flow_id: flow_id.clone(),
                    authorize_url: None,
                    user_code: None,
                    verification_uri: None,
                    interval_secs: None,
                };
                (FlowRun::Direct { grant, cfg, target }, flow)
            }
        };
        guard(&self.oauth2.flows).insert(
            flow_id.clone(),
            Flow {
                cancel: CancellationToken::new(),
                run: Some(run),
            },
        );
        self.progress(&flow_id, "pending");
        Ok(flow)
    }

    /// Waits for sign-in flow `flow_id` to give a token. The flow ends either way;
    /// a cancelled flow (or `cancel`) ends it with `auth.flow_unknown`.
    pub async fn oauth2_wait(
        &self,
        flow_id: String,
        cancel: CancellationToken,
    ) -> Result<TokenInfo, EngineError> {
        let (run, stop) = {
            let mut flows = guard(&self.oauth2.flows);
            let flow = flows.get_mut(&flow_id).ok_or(EngineError::FlowUnknown)?;
            let run = flow.run.take().ok_or(EngineError::FlowUnknown)?;
            (run, flow.cancel.clone())
        };
        let result = tokio::select! {
            r = self.run_flow(&flow_id, run, &stop) => r,
            () = stop.cancelled() => Err(EngineError::FlowUnknown),
            () = cancel.cancelled() => Err(EngineError::FlowUnknown),
        };
        guard(&self.oauth2.flows).remove(&flow_id);
        self.progress(&flow_id, if result.is_ok() { "done" } else { "error" });
        result
    }

    /// Runs flow `run`; its token requests stop on `cancel` (the flow's own token).
    async fn run_flow(
        &self,
        flow_id: &str,
        run: FlowRun,
        cancel: &CancellationToken,
    ) -> Result<TokenInfo, EngineError> {
        match run {
            FlowRun::Code {
                listener,
                state,
                verifier,
                cfg,
                target,
            } => {
                let deadline = Instant::now() + CALLBACK_TIMEOUT;
                let io = |e: std::io::Error| EngineError::Internal(e.to_string());
                let listener = tokio::net::TcpListener::from_std(listener).map_err(io)?;
                let (mut tcp, _) = timeout_at(deadline, listener.accept())
                    .await
                    .map_err(|_| EngineError::OAuth2Timeout)?
                    .map_err(io)?;
                drop(listener);
                let path = timeout_at(deadline, read_target(&mut tcp))
                    .await
                    .map_err(|_| EngineError::OAuth2Timeout)??;
                let query = path.split_once('?').map_or("", |(_, q)| q);
                let code = sans::parse_callback(query, &state);
                let _ = tcp
                    .write_all(&page(code.is_ok(), &crate::settings::user_lang(self)))
                    .await;
                let _ = tcp.shutdown().await;
                let code = code.map_err(|e| {
                    let denied =
                        url_pairs(query).any(|(k, v)| k == "error" && v == "access_denied");
                    match e {
                        AuthError::Unsupported if denied => EngineError::OAuth2Denied,
                        e => EngineError::Auth(e),
                    }
                })?;
                let grant = TokenGrant::AuthorizationCode { code, verifier };
                self.flow_token(&target, &cfg, grant, cancel).await
            }
            FlowRun::Direct { grant, cfg, target } => {
                self.flow_token(&target, &cfg, grant, cancel).await
            }
            FlowRun::Device {
                device,
                cfg,
                target,
            } => {
                let deadline = Instant::now() + device.expires_in;
                let mut interval = device.interval;
                loop {
                    tokio::time::sleep(interval).await;
                    if Instant::now() >= deadline {
                        return Err(EngineError::OAuth2Expired);
                    }
                    let grant = TokenGrant::DeviceCode {
                        device_code: device.device_code.clone(),
                    };
                    let form = sans::token_request(&grant, &cfg);
                    let (status, body) = post_form(self, &target, form, true, cancel)
                        .await?
                        .ok_or(EngineError::FlowUnknown)?;
                    match sans::poll_outcome(status, &body, now(self), interval) {
                        PollOutcome::Pending => self.progress(flow_id, "pending"),
                        PollOutcome::SlowDown { interval: next } => {
                            interval = next;
                            self.progress(flow_id, "slow_down");
                        }
                        PollOutcome::Denied => return Err(EngineError::OAuth2Denied),
                        PollOutcome::Expired => return Err(EngineError::OAuth2Expired),
                        PollOutcome::Failed(e) => return Err(token_failed(e)),
                        PollOutcome::Token(set) => {
                            return Ok(save(self, &target, set, None).await?.info());
                        }
                    }
                }
            }
        }
    }

    /// One token request of a flow, saved on success; a cancel ends it as an unknown flow.
    /// Shares the per-key single flight of [`access_token`].
    async fn flow_token(
        &self,
        target: &Target,
        cfg: &OAuth2Auth,
        grant: TokenGrant,
        cancel: &CancellationToken,
    ) -> Result<TokenInfo, EngineError> {
        let lock = self.oauth2.lock_for(&target.key);
        let _one = lock.lock().await;
        match request_token(self, target, cfg, grant, true, cancel).await? {
            Fetched::Token(set) => Ok(save(self, target, set, None).await?.info()),
            Fetched::Refused(e) => Err(token_failed(e)),
            Fetched::Cancelled => Err(EngineError::FlowUnknown),
        }
    }

    /// Stops sign-in flow `flow_id`; its listener closes.
    pub async fn oauth2_cancel(&self, flow_id: String) -> Result<(), EngineError> {
        let flow = guard(&self.oauth2.flows)
            .remove(&flow_id)
            .ok_or(EngineError::FlowUnknown)?;
        flow.cancel.cancel();
        Ok(())
    }

    /// The token state of the OAuth2 auth of `owner_id` (active environment), if a
    /// token is held.
    pub async fn oauth2_token_info(&self, owner_id: Id) -> Result<Option<TokenInfo>, EngineError> {
        let (_, _, key) = key_of(self, owner_id, &SendContext::default()).await?;
        Ok(load(self, &key).await?.map(|t| t.info()))
    }

    /// Forgets the tokens of the OAuth2 auth of `owner_id` in every environment.
    pub async fn oauth2_token_clear(&self, owner_id: Id) -> Result<(), EngineError> {
        let keys: Vec<String> = {
            let s = self.session().await?;
            let ws = &s.workspace;
            (ws.environments.iter().map(|e| Some(e.id)))
                .chain([None])
                .map(|env| store_key(ws.id, owner_id, env))
                .collect()
        };
        {
            let mut tokens = guard(&self.oauth2.tokens);
            for k in &keys {
                tokens.remove(k);
            }
        }
        let store = self.secret_store(&root(self)?);
        self.blocking(move || keys.iter().try_for_each(|k| store.delete(k)))
            .await??;
        Ok(())
    }
}

fn url_pairs(query: &str) -> impl Iterator<Item = (String, String)> + '_ {
    query.split('&').filter_map(|pair| {
        let (k, v) = pair.split_once('=')?;
        Some((k.to_owned(), v.to_owned()))
    })
}

// ---------------------------------------------------------------- RFC 3339 (UTC)

/// `YYYY-MM-DDTHH:MM:SSZ`.
fn rfc3339(t: SystemTime) -> String {
    let secs = t.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs()) as i64;
    let (days, rem) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    let (y, m, d) = civil_from_days(days);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

/// Reads what [`rfc3339`] writes (fraction and offset ignored: always UTC).
fn parse_rfc3339(s: &str) -> Option<SystemTime> {
    let n = |r: std::ops::Range<usize>| s.get(r)?.parse::<i64>().ok();
    let (y, mo, d) = (n(0..4)?, n(5..7)?, n(8..10)?);
    let (h, mi, se) = (n(11..13)?, n(14..16)?, n(17..19)?);
    let secs = days_from_civil(y, mo, d) * 86_400 + h * 3600 + mi * 60 + se;
    Some(UNIX_EPOCH + Duration::from_secs(u64::try_from(secs).ok()?))
}

/// H. Hinnant's `civil_from_days`.
fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

/// H. Hinnant's `days_from_civil`.
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let mp = if m > 2 { m - 3 } else { m + 9 };
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rfc3339_round_trip() {
        let t = UNIX_EPOCH + Duration::from_secs(1_700_003_600);
        assert_eq!(rfc3339(t), "2023-11-14T23:13:20Z");
        assert_eq!(parse_rfc3339(&rfc3339(t)), Some(t));
        let leap = UNIX_EPOCH + Duration::from_secs(951_782_400);
        assert_eq!(rfc3339(leap), "2000-02-29T00:00:00Z");
        assert_eq!(parse_rfc3339(&rfc3339(leap)), Some(leap));
    }
}
