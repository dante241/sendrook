//! Request auth: the auth a request sends with (inheritance), applying it to the
//! wire request, and the preview of what it adds (through the injectable clock and entropy hooks).

use std::fmt::Write as _;
use std::path::PathBuf;
use std::sync::PoisonError;
use std::time::SystemTime;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use sendrook_auth::{AuthError, basic, jwt, oauth1};
use sendrook_model::{
    ApiKeyAuth, Auth, AuthPlacement, ConsoleScriptLog, Diagnostic, HeaderOrigin, HeaderOriginKind,
    Id, InheritedAuth, JwtAuth, KeyValue, OAuth1Auth, OAuth1Placement, Request, ResolvedBody,
    ResolvedHeader, ResolvedRequest, SendContext, WireAuth, Workspace,
};

use crate::drafts::current;
use crate::paths::{canonical_root, checked};
use crate::send::percent_encode;
use crate::vars::{Ancestry, SendFiles, ancestry};
use crate::{CancellationToken, Engine, EngineError, oauth2, plugins};

/// What applying auth to a send produced.
#[derive(Debug, Default)]
pub(crate) struct AuthApplied {
    /// Generated values the console must mask.
    pub secrets: Vec<String>,
    pub warnings: Vec<Diagnostic>,
    /// What a plugin auth logged, after the pre-request script logs of the send.
    pub script_logs: Vec<ConsoleScriptLog>,
}

fn origin(kind: HeaderOriginKind, id: Id, name: &str) -> HeaderOrigin {
    HeaderOrigin {
        kind,
        id: Some(id),
        name: Some(name.to_owned()),
    }
}

/// The first auth other than `Inherit` among the folders (inner → outer), then
/// the collection, with the item that holds it.
fn ancestors_auth(anc: &Ancestry) -> Option<(Auth, HeaderOrigin)> {
    let folders = anc
        .folders
        .iter()
        .rev()
        .map(|f| (&f.auth, origin(HeaderOriginKind::Folder, f.id, &f.name)));
    let c = anc.collection;
    let collection = (&c.auth, origin(HeaderOriginKind::Collection, c.id, &c.name));
    folders
        .chain([collection])
        .find(|(auth, _)| !auth.is_inherit())
        .map(|(auth, owner)| (auth.clone(), owner))
}

/// The auth request `req` under `anc` sends with, and the item it comes from
/// (no auth anywhere = `Auth::None`, owned by the request).
pub(crate) fn effective_auth(anc: &Ancestry, req: &Request) -> (Auth, HeaderOrigin) {
    let own = origin(HeaderOriginKind::Request, req.id, &req.name);
    if !req.auth.is_inherit() {
        return (req.auth.clone(), own);
    }
    ancestors_auth(anc).unwrap_or((Auth::None, own))
}

/// The header/query/form rows an auth adds.
#[derive(Default)]
struct Rows {
    headers: Vec<(String, String)>,
    query: Vec<(String, String)>,
    form: Vec<(String, String)>,
}

/// `<prefix> <credential>`; an empty prefix sends the credential alone.
fn prefixed(prefix: Option<&str>, default: &str, credential: &str) -> String {
    match prefix.map_or(default, str::trim) {
        "" => credential.to_owned(),
        p => format!("{p} {credential}"),
    }
}

fn now(engine: &Engine) -> SystemTime {
    engine
        .shared
        .options
        .auth_clock
        .as_ref()
        .map_or_else(SystemTime::now, |clock| clock())
}

/// A hex nonce of 16 bytes of auth entropy.
fn nonce(engine: &Engine) -> Result<String, EngineError> {
    let bytes = oauth2::entropy(engine, 16)?;
    Ok(bytes.iter().fold(String::new(), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    }))
}

fn user_has(req: &ResolvedRequest, name: &str) -> bool {
    req.headers
        .iter()
        .any(|h| h.name.eq_ignore_ascii_case(name))
}

fn overridden(name: &str) -> Diagnostic {
    Diagnostic::new(
        "auth.header_overridden",
        format!("auth.header_overridden: {name}"),
    )
    .arg("name", name)
}

/// The PEM of `key_path`, which must lie in the workspace unless the user allows
/// outside paths; outside, it is reported as `written` (before interpolation).
async fn read_key(engine: &Engine, key_path: &str, written: &str) -> Result<String, EngineError> {
    let root = {
        let paths = engine.paths.read().unwrap_or_else(PoisonError::into_inner);
        let (root, _) = paths.as_ref().ok_or(EngineError::NoWorkspace)?;
        root.clone()
    };
    let allow = engine.user_settings().allow_outside_workspace;
    let mut path = root.join(key_path);
    let written = PathBuf::from(written);
    engine
        .blocking(move || {
            if !allow {
                checked(&canonical_root(&root), &mut path)
                    .map_err(|_| EngineError::PathOutside { path: written })?;
            }
            std::fs::read_to_string(&path).map_err(|_| {
                EngineError::Auth(AuthError::JwtKeyInvalid("cannot read the key file".into()))
            })
        })
        .await?
}

/// `written` = `a.key_path` as written.
async fn sign_jwt(
    engine: &Engine,
    a: &JwtAuth,
    written: Option<&str>,
) -> Result<String, EngineError> {
    let secret = match &a.secret {
        Some(s) if a.secret_base64 => Some(
            STANDARD
                .decode(s.trim())
                .map_err(|_| AuthError::JwtKeyInvalid("the secret is not base64".into()))?,
        ),
        Some(s) => Some(s.clone().into_bytes()),
        None => None,
    };
    let private_key_pem = match a.key_path.as_deref().map(str::trim) {
        Some(path) if !path.is_empty() => {
            Some(read_key(engine, path, written.unwrap_or(path)).await?)
        }
        _ => a.private_key.clone(),
    };
    let input = jwt::JwtInput {
        algorithm: a.algorithm,
        secret,
        private_key_pem,
        header_json: a.header_json.clone(),
        payload_json: a.payload_json.clone(),
    };
    Ok(jwt::sign(&input, now(engine))?)
}

fn sign_oauth1(
    engine: &Engine,
    req: &ResolvedRequest,
    a: &OAuth1Auth,
) -> Result<oauth1::OAuth1Output, EngineError> {
    let invalid = |why: &str| EngineError::Auth(AuthError::Oauth1Invalid(why.into()));
    let form = match (&req.body, a.add_to) {
        (ResolvedBody::FormUrlencoded(fields), _) => fields.clone(),
        (ResolvedBody::None, _) | (_, OAuth1Placement::Header | OAuth1Placement::Query) => {
            vec![]
        }
        _ => return Err(invalid("the body is not form-urlencoded")),
    };
    let mut input = oauth1::OAuth1Input {
        method: req.method.clone(),
        url: req.url.parse().map_err(|_| invalid("invalid URL"))?,
        form,
        consumer_key: a.consumer_key.clone(),
        consumer_secret: a.consumer_secret.clone().unwrap_or_default(),
        token: a.token.clone().filter(|t| !t.is_empty()),
        token_secret: a.token_secret.clone(),
        method_sig: a.signature_method,
        callback: a.callback.clone(),
        verifier: a.verifier.clone(),
        realm: a.realm.clone(),
        add_to: a.add_to,
    };
    if !req.params.is_empty() {
        input.url.query_pairs_mut().extend_pairs(&req.params);
    }
    Ok(oauth1::sign(&input, now(engine), &nonce(engine)?)?)
}

/// Adds the headers/query/signature of `auth` (owned by `owner`) to `req`. A header
/// the request already sends wins over the auth's (`auth.header_overridden`).
/// `jwt_key` = the JWT key path as written, which errors name instead of its value.
/// `keep` = an OAuth2 token request gets its own console entry. `id` = the request
/// being sent, `secrets` its secret values (a plugin auth masks them first).
#[allow(clippy::too_many_arguments, reason = "crate-private; one caller")]
pub(crate) async fn apply_auth(
    engine: &Engine,
    id: Id,
    req: &mut ResolvedRequest,
    auth: Auth,
    owner: HeaderOrigin,
    jwt_key: Option<&str>,
    ctx: &SendContext,
    secrets: &[String],
    keep: bool,
    cancel: &CancellationToken,
) -> Result<AuthApplied, EngineError> {
    let mut out = AuthApplied::default();
    let mut rows = Rows::default();
    match auth {
        Auth::Inherit | Auth::None => return Ok(out),
        Auth::Basic(a) => {
            let value = basic::header_value(&a.username, &a.password);
            out.secrets
                .extend(value.split_once(' ').map(|(_, c)| c.to_owned()));
            rows.headers.push(("Authorization".into(), value));
        }
        Auth::Bearer(a) => {
            let value = prefixed(a.prefix.as_deref(), "Bearer", &a.token);
            out.secrets.push(a.token);
            rows.headers.push(("Authorization".into(), value));
        }
        Auth::ApiKey(ApiKeyAuth {
            key, value, add_to, ..
        }) => {
            if !key.is_empty() {
                out.secrets.push(value.clone());
                match add_to {
                    AuthPlacement::Header => rows.headers.push((key, value)),
                    AuthPlacement::Query => rows.query.push((key, value)),
                }
            }
        }
        Auth::Jwt(a) => {
            let token = sign_jwt(engine, &a, jwt_key).await?;
            out.secrets.push(token.clone());
            match a.add_to {
                AuthPlacement::Header => {
                    let value = prefixed(a.prefix.as_deref(), "Bearer", &token);
                    rows.headers.push(("Authorization".into(), value));
                }
                AuthPlacement::Query => {
                    let key = a.query_key.filter(|k| !k.is_empty());
                    rows.query
                        .push((key.unwrap_or_else(|| "token".into()), token));
                }
            }
        }
        Auth::Oauth1(a) => {
            let signed = sign_oauth1(engine, req, &a)?;
            let generated = signed.query.iter().chain(&signed.form);
            for (key, value) in generated {
                if key == "oauth_token" || key == "oauth_signature" {
                    out.secrets.push(value.clone());
                    out.secrets.push(percent_encode(value));
                }
            }
            if let Some(header) = signed.header {
                out.secrets.extend(a.token.filter(|t| !t.is_empty()));
                rows.headers.push(("Authorization".into(), header));
            }
            rows.query = signed.query;
            rows.form = signed.form;
        }
        Auth::Oauth2(a) => {
            let owner_id = owner
                .id
                .ok_or_else(|| EngineError::Internal("OAuth 2.0 auth without owner".into()))?;
            let (prefix, token) =
                oauth2::access_token(engine, owner_id, &a, &req.settings, ctx, keep, cancel)
                    .await?;
            out.secrets.push(token.clone());
            match a.add_to {
                AuthPlacement::Header => {
                    let prefix = a.token_prefix.as_deref().unwrap_or(&prefix);
                    let value = prefixed(Some(prefix), "Bearer", &token);
                    rows.headers.push(("Authorization".into(), value));
                }
                AuthPlacement::Query => rows.query.push(("access_token".into(), token)),
            }
        }
        Auth::Plugin(a) => {
            let applied = plugins::auth::apply(engine, id, req, &a, ctx, secrets, cancel).await?;
            out.secrets.extend(applied.secrets);
            out.warnings.extend(applied.warnings);
            out.script_logs = applied.logs;
            rows.headers = applied.headers;
            rows.query = applied.query;
        }
        Auth::Digest(_) | Auth::AwsSigv4(_) => {
            match wire_auth(auth, user_has(req, "Authorization")) {
                Some(wire) => {
                    if let WireAuth::AwsSigV4 {
                        session_token: Some(token),
                        ..
                    } = &wire
                    {
                        out.secrets.push(token.clone());
                    }
                    req.auth = wire;
                }
                None => out.warnings.push(overridden("Authorization")),
            }
        }
    }
    let wire_origin = HeaderOrigin {
        kind: HeaderOriginKind::Auth,
        ..owner
    };
    for (name, value) in rows.headers {
        if user_has(req, &name) {
            out.warnings.push(overridden(&name));
        } else {
            req.headers.push(ResolvedHeader {
                name,
                value,
                origin: wire_origin.clone(),
            });
        }
    }
    req.params.extend(rows.query);
    if !rows.form.is_empty() {
        match &mut req.body {
            ResolvedBody::FormUrlencoded(fields) => fields.extend(rows.form),
            body => *body = ResolvedBody::FormUrlencoded(rows.form),
        }
    }
    Ok(out)
}

/// The auth the transport applies per hop for `auth` (Digest, AWS SigV4); `None` for
/// the other kinds or when the typed `Authorization` header the request already sends
/// overrides it (SigV4 in the query is never overridden).
pub(crate) fn wire_auth(auth: Auth, typed_authorization: bool) -> Option<WireAuth> {
    match auth {
        Auth::Digest(a) if !typed_authorization => Some(WireAuth::Digest {
            username: a.username,
            password: a.password,
            algorithm: a.algorithm,
            qop: a.qop,
        }),
        Auth::AwsSigv4(a) if a.add_to == AuthPlacement::Query || !typed_authorization => {
            Some(WireAuth::AwsSigV4 {
                access_key: a.access_key,
                secret_key: a.secret_key,
                session_token: a.session_token,
                region: a.region,
                service: a.service,
                add_to: a.add_to,
            })
        }
        _ => None,
    }
}

/// [`wire_auth`] for a preview: password, secret key and session token show as `***`.
pub(crate) fn preview_wire_auth(auth: &Auth, req: &Request) -> WireAuth {
    const MASK: &str = "***";
    let typed = req
        .headers
        .iter()
        .any(|h| h.enabled && h.key.eq_ignore_ascii_case("Authorization"));
    match wire_auth(auth.clone(), typed) {
        Some(WireAuth::Digest {
            username,
            algorithm,
            qop,
            ..
        }) => WireAuth::Digest {
            username,
            password: MASK.into(),
            algorithm,
            qop,
        },
        Some(WireAuth::AwsSigV4 {
            access_key,
            session_token,
            region,
            service,
            add_to,
            ..
        }) => WireAuth::AwsSigV4 {
            access_key,
            secret_key: MASK.into(),
            session_token: session_token.map(|_| MASK.into()),
            region,
            service,
            add_to,
        },
        Some(WireAuth::None) | None => WireAuth::None,
    }
}

/// The `(header, value)` rows `auth` adds to a preview (cURL export, auto headers);
/// generated values show as `***`, query rows go to `req.params`. Never calls a
/// token provider or the secret store.
pub(crate) fn preview_auth(
    engine: &Engine,
    ws: &Workspace,
    files: &SendFiles,
    req: &mut Request,
    auth: &Auth,
    owner: &HeaderOrigin,
    ctx: &SendContext,
) -> Vec<(String, String)> {
    const MASK: &str = "***";
    let header = |name: &str, value: String| vec![(name.to_owned(), value)];
    let (headers, query) = match auth {
        Auth::Inherit | Auth::None | Auth::Digest(_) | Auth::AwsSigv4(_) => return vec![],
        Auth::Basic(_) => (header("Authorization", format!("Basic {MASK}")), None),
        Auth::Bearer(a) => (
            header(
                "Authorization",
                prefixed(a.prefix.as_deref(), "Bearer", MASK),
            ),
            None,
        ),
        Auth::ApiKey(a) if a.key.is_empty() => return vec![],
        Auth::ApiKey(a) => match a.add_to {
            AuthPlacement::Header => (header(&a.key, MASK.into()), None),
            AuthPlacement::Query => (vec![], Some(a.key.clone())),
        },
        Auth::Jwt(a) => match a.add_to {
            AuthPlacement::Header => (
                header(
                    "Authorization",
                    prefixed(a.prefix.as_deref(), "Bearer", MASK),
                ),
                None,
            ),
            AuthPlacement::Query => {
                let key = a.query_key.clone().filter(|k| !k.is_empty());
                (vec![], Some(key.unwrap_or_else(|| "token".into())))
            }
        },
        Auth::Oauth1(a) => match a.add_to {
            OAuth1Placement::Header => (header("Authorization", format!("OAuth {MASK}")), None),
            OAuth1Placement::Query | OAuth1Placement::Body => return vec![],
        },
        // What a plugin adds is known only once it runs.
        Auth::Plugin(_) => return vec![],
        Auth::Oauth2(a) => {
            let cached = owner
                .id
                .is_some_and(|id| oauth2::has_cached_token(engine, ws, files, id, ctx));
            if !cached {
                return vec![];
            }
            match a.add_to {
                AuthPlacement::Header => {
                    let value = prefixed(a.token_prefix.as_deref(), "Bearer", MASK);
                    (header("Authorization", value), None)
                }
                AuthPlacement::Query => (vec![], Some("access_token".to_owned())),
            }
        }
    };
    if let Some(key) = query {
        req.params.push(KeyValue::new(key, MASK));
    }
    let user = |name: &str| {
        req.headers
            .iter()
            .any(|h| h.enabled && h.key.eq_ignore_ascii_case(name))
    };
    headers
        .into_iter()
        .filter(|(name, _)| !user(name))
        .collect()
}

impl Engine {
    /// The auth request `id` inherits from its folders and collection; a request
    /// with its own auth returns it without an owner.
    pub async fn inherited_auth(&self, id: Id) -> Result<InheritedAuth, EngineError> {
        let s = self.session().await?;
        let anc = ancestry(&s.workspace, id).ok_or(EngineError::NotFound(id))?;
        let request = current(&s, id)?.request;
        if !request.auth.is_inherit() {
            return Ok(InheritedAuth {
                auth: request.auth,
                owner: None,
            });
        }
        Ok(match ancestors_auth(&anc) {
            Some((auth, owner)) => InheritedAuth {
                auth,
                owner: Some(owner),
            },
            None => InheritedAuth {
                auth: Auth::None,
                owner: None,
            },
        })
    }
}
